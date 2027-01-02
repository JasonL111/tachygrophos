use rubato::{
    Resampler, SincFixedIn, SincInterpolationParameters, SincInterpolationType, WindowFunction,
};
use std::{
    fs::File,
    path::Path,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};
use symphonia::core::{audio::SampleBuffer, errors::Error, io::MediaSourceStream, probe::Hint};
use tinyasr::{Event, Models, Session, Transcription};

#[derive(Debug)]
pub enum Update {
    Ready,
    Tick(usize, f32),
    Commit(String),
    Draft(String),
    Replace(String),
    Done(Result<(), String>),
}
pub type Notify<'a> = &'a dyn Fn(Update);

// Join across commit boundaries without keeping a second transcript.
pub(super) fn segment(words: Vec<tinyasr::Word>, prior: bool) -> String {
    let mut text = String::new();
    for word in words {
        if !word.join && (prior || !text.is_empty()) {
            text.push(' ')
        }
        text.push_str(&word.text)
    }
    text
}
pub fn file(
    path: &Path,
    model: &Models,
    lang: &str,
    stop: &AtomicBool,
    emit: Notify,
) -> Result<(), String> {
    #[cfg(windows)]
    if path.extension().and_then(|x| x.to_str()).is_some_and(|x| {
        ["wma", "mp4", "aac"]
            .iter()
            .any(|v| x.eq_ignore_ascii_case(v))
    }) {
        return super::media::run(path, model, lang, stop, emit);
    }
    let mut tr = Transcription::new(model, lang, 4)?;
    let stream = MediaSourceStream::new(
        Box::new(File::open(path).map_err(|e| e.to_string())?),
        Default::default(),
    );
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
        hint.with_extension(ext);
    }
    let mut fmt = symphonia::default::get_probe()
        .format(&hint, stream, &Default::default(), &Default::default())
        .map_err(|_| "无法读取，请检查音频格式")?
        .format;
    let (id, mut decoder) = fmt
        .tracks()
        .iter()
        .find_map(|t| {
            symphonia::default::get_codecs()
                .make(&t.codec_params, &Default::default())
                .ok()
                .map(|d| (t.id, d))
        })
        .ok_or("没有可解码的音轨")?;
    let mut converter = None;
    let mut rate = 0;
    let mut input = Vec::with_capacity(2048);
    let mut any = false;
    let mut count = 0;
    emit(Update::Ready);
    while !stop.load(Relaxed) {
        let packet = match fmt.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e.to_string()),
        };
        if packet.track_id() != id {
            continue;
        }
        let data = decoder
            .decode(&packet)
            .map_err(|e| format!("音频解码失败 · {e}"))?;
        let spec = *data.spec();
        let channels = spec.channels.count();
        if channels == 0 || spec.rate < 4000 || spec.rate > 384000 {
            return Err("不支持该采样格式".into());
        }
        if rate == 0 {
            rate = spec.rate;
            if rate != 16000 {
                converter = Some(
                    SincFixedIn::<f32>::new(
                        16000. / rate as f64,
                        1.,
                        SincInterpolationParameters {
                            sinc_len: 128,
                            f_cutoff: 0.93,
                            interpolation: SincInterpolationType::Linear,
                            oversampling_factor: 128,
                            window: WindowFunction::BlackmanHarris2,
                        },
                        2048,
                        1,
                    )
                    .map_err(|e| e.to_string())?,
                );
            }
        }
        if rate != spec.rate {
            return Err("音频采样率中途变化".into());
        }
        let mut buf = SampleBuffer::<f32>::new(data.capacity() as u64, spec);
        buf.copy_interleaved_ref(data);
        for frame in buf.samples().chunks_exact(channels) {
            input.push(frame.iter().sum::<f32>() / channels as f32);
            if input.len() == 2048 {
                if let Some(r) = &mut converter {
                    tr.push(&r.process(&[&input], None).map_err(|e| e.to_string())?[0]);
                } else {
                    tr.push(&input)
                }
                input.clear();
                count += 2048;
                if count % 16384 == 0 {
                    emit(Update::Tick(count * 16000 / rate as usize, 0.))
                }
                for chunk in tr.by_ref() {
                    let delta = segment(chunk, any);
                    any |= !delta.is_empty();
                    emit(Update::Commit(delta))
                }
            }
        }
    }
    if stop.load(Relaxed) {
        return Ok(());
    }
    if let Some(r) = &mut converter {
        input.resize(input.len() + 256, 0.);
        for chunk in input.chunks(2048) {
            tr.push(
                &r.process_partial(Some(&[chunk]), None)
                    .map_err(|e| e.to_string())?[0],
            );
        }
    } else {
        tr.push(&input)
    }
    tr.finish();
    for chunk in tr {
        let delta = segment(chunk, any);
        any |= !delta.is_empty();
        emit(Update::Commit(delta))
    }
    if !any {
        return Err("没有检测到语音".into());
    }

    Ok(())
}

fn live(
    model: &Models,
    lang: &str,
    emit: Notify,
    audio: impl IntoIterator<Item = Vec<i16>>,
) -> Result<(), String> {
    let mut session = Session::new(model, lang, Default::default())?;
    let mut any = false;
    let mut count = 0;
    let mut report = |events: Vec<Event>| {
        for event in events {
            match event {
                Event::Commit(words) => {
                    let delta = segment(words, any);
                    any |= !delta.is_empty();
                    emit(Update::Commit(delta))
                }
                Event::Replace(words) => {
                    let text = segment(words, false);
                    any = !text.is_empty();
                    emit(Update::Replace(text))
                }
                Event::Partial { mut open, tail } => {
                    open.extend(tail);
                    emit(Update::Draft(segment(open, any)))
                }
                Event::Eou { .. } => {}
            }
        }
    };
    let mut pcm = Vec::new();
    let mut peak = 0f32;
    let mut last_tick = 0;
    for samples in audio {
        pcm.clear();
        pcm.extend(samples.iter().map(|&v| v as f32 / 32768.));
        count += pcm.len();
        peak = pcm.iter().map(|v| v.abs()).fold(peak, f32::max);
        if count - last_tick >= 1280 {
            emit(Update::Tick(count, peak));
            peak = 0.;
            last_tick = count;
        }
        report(session.push(&pcm));
    }
    report(session.finish());
    if !any {
        return Err("没有检测到语音，请检查麦克风".into());
    }
    Ok(())
}

// 30 seconds at 16 kHz mono, bounded even if inference stalls.
const BLOCK: usize = 320;
type Sender = std::sync::mpsc::SyncSender<Vec<i16>>;
pub fn mic(dir: &Path, lang: &str, stop: &AtomicBool, emit: Notify) -> Result<(), String> {
    std::thread::scope(|scope| {
        let (tx, rx) = std::sync::mpsc::sync_channel(1500);
        let (ready, opened) = std::sync::mpsc::sync_channel(1);
        let recording = scope.spawn(move || capture(stop, tx, ready));
        // The stream must already be reading before any model I/O begins.
        let result = if opened.recv().is_ok() {
            emit(Update::Ready);
            tinyasr_gui::load(dir).and_then(|model| live(&model, lang, emit, rx.iter()))
        } else {
            Ok(())
        };
        drop(rx);
        recording.join().map_err(|_| "录音线程异常")??;
        result
    })
}

// Sample the pending latency once. Repeatedly querying while draining
// would chase newly arriving audio indefinitely.
#[cfg(any(unix, test))]
fn pump(
    stop: &AtomicBool,
    tx: Sender,
    mut read: impl FnMut(&mut [i16]) -> Result<(), String>,
    latency_us: impl FnOnce() -> u64,
) -> Result<(), String> {
    let send = |data| match tx.try_send(data) {
        Ok(()) => Ok::<bool, String>(true),
        Err(std::sync::mpsc::TrySendError::Disconnected(_)) => Ok(false),
        Err(std::sync::mpsc::TrySendError::Full(_)) => {
            Err("识别积压超过 30 秒，已停止录音并保留已处理内容".into())
        }
    };
    while !stop.load(Relaxed) {
        let mut data = vec![0; BLOCK];
        read(&mut data)?;
        if !send(data)? {
            return Ok(());
        }
    }
    let delay = latency_us();
    if delay == u64::MAX {
        return Err("无法获取录音延迟，最后一段语音可能不完整".into());
    }
    let mut pending = (delay.min(2_000_000) * 16000).div_ceil(1_000_000) as usize;
    while pending > 0 {
        let n = pending.min(BLOCK);
        let mut data = vec![0; n];
        read(&mut data)?;
        if !send(data)? {
            break;
        }
        pending -= n;
    }
    if delay > 2_000_000 {
        return Err("录音设备延迟超过两秒，末尾可能不完整".into());
    }
    Ok(())
}

// PulseAudio simple API also works through pipewire-pulse. Keep the library
// loaded until the recording stream has been freed, including on early return.
#[cfg(windows)]
mod wasapi;
#[cfg(windows)]
use wasapi::capture;

#[cfg(unix)]
fn capture(
    stop: &AtomicBool,
    tx: Sender,
    ready: std::sync::mpsc::SyncSender<()>,
) -> Result<(), String> {
    use std::ffi::{c_char, c_int, c_void};
    use std::ptr::null;
    #[repr(C)]
    struct Spec {
        format: c_int,
        rate: u32,
        channels: u8,
    }
    #[repr(C)]
    struct Attr {
        max: u32,
        target: u32,
        pre: u32,
        min: u32,
        frag: u32,
    }
    type New = unsafe extern "C" fn(
        *const c_char,
        *const c_char,
        c_int,
        *const c_char,
        *const c_char,
        *const Spec,
        *const c_void,
        *const Attr,
        *mut c_int,
    ) -> *mut c_void;
    type Free = unsafe extern "C" fn(*mut c_void);
    type Read = unsafe extern "C" fn(*mut c_void, *mut c_void, usize, *mut c_int) -> c_int;
    struct Stream(*mut c_void, Free);
    impl Drop for Stream {
        fn drop(&mut self) {
            unsafe { (self.1)(self.0) }
        }
    }
    unsafe {
        let lib = libloading::Library::new("libpulse-simple.so.0")
            .map_err(|_| "请安装 libpulse0 以使用麦克风")?;
        let open = lib
            .get::<New>(b"pa_simple_new")
            .map_err(|e| e.to_string())?;
        let free = lib
            .get::<Free>(b"pa_simple_free")
            .map_err(|e| e.to_string())?;
        let read = lib
            .get::<Read>(b"pa_simple_read")
            .map_err(|e| e.to_string())?;
        let latency = lib
            .get::<unsafe extern "C" fn(*mut c_void, *mut c_int) -> u64>(b"pa_simple_get_latency")
            .map_err(|e| e.to_string())?;
        let mut error = 0;
        let spec = Spec {
            format: if cfg!(target_endian = "little") { 3 } else { 4 },
            rate: 16000,
            channels: 1,
        };
        let attrs = Attr {
            max: u32::MAX,
            target: u32::MAX,
            pre: u32::MAX,
            min: u32::MAX,
            frag: (BLOCK * 2) as u32,
        };
        if stop.load(Relaxed) {
            return Ok(());
        }
        let raw = open(
            null(),
            c"TinyASR".as_ptr(),
            2,
            null(),
            c"Dictation".as_ptr(),
            &spec,
            null(),
            &attrs,
            &mut error,
        );
        if raw.is_null() {
            return Err(format!(
                "无法打开麦克风，请检查系统输入设备和 PipeWire 或 PulseAudio（{error}）"
            ));
        }
        let stream = Stream(raw, *free);
        let _ = ready.send(());
        pump(
            stop,
            tx,
            |buf| {
                if read(
                    stream.0,
                    buf.as_mut_ptr().cast(),
                    std::mem::size_of_val(buf),
                    &mut error,
                ) < 0
                {
                    Err("麦克风连接中断".into())
                } else {
                    Ok(())
                }
            },
            || latency(stream.0, std::ptr::null_mut()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::cell::RefCell;
    #[test]
    fn drain_includes_short_final_fragment() {
        let stop = AtomicBool::new(false);
        let (tx, rx) = std::sync::mpsc::sync_channel(8);
        let mut n = 0;
        pump(
            &stop,
            tx,
            |buf| {
                for v in buf {
                    *v = n;
                    n += 1
                }
                stop.store(true, Relaxed);
                Ok(())
            },
            || 25_000,
        )
        .unwrap();
        assert_eq!(
            rx.into_iter().flatten().collect::<Vec<_>>(),
            (0..720).collect::<Vec<_>>()
        );
    }
    #[test]
    #[ignore = "requires MODEL_DIR, TEST_AUDIO and TEST_PCM"]
    fn speech() {
        let dir = std::env::var("MODEL_DIR").unwrap();
        let model = tinyasr_gui::load(Path::new(&dir)).unwrap();
        let stop = AtomicBool::new(false);
        let text = RefCell::new(String::new());
        let partial = std::cell::Cell::new(false);
        let emit = |e| match e {
            Update::Commit(s) => text.borrow_mut().push_str(&s),
            Update::Replace(s) => *text.borrow_mut() = s,
            Update::Draft(s) if !s.is_empty() => partial.set(true),
            _ => {}
        };
        file(
            Path::new(&std::env::var("TEST_AUDIO").unwrap()),
            &model,
            "zh-Hans",
            &stop,
            &emit,
        )
        .unwrap();
        let expected = text.take();
        println!("文件转写字符数 {}", expected.chars().count());
        assert!(!expected.is_empty());
        let bytes = std::fs::read(std::env::var("TEST_PCM").unwrap()).unwrap();
        let samples = bytes
            .chunks_exact(2)
            .map(|s| i16::from_le_bytes([s[0], s[1]]))
            .collect::<Vec<_>>();
        // Queue everything before loading the recognizer, including a short last block.
        let (tx, rx) = std::sync::mpsc::sync_channel(1500);
        for chunk in samples.chunks(BLOCK) {
            tx.try_send(chunk.to_vec()).unwrap()
        }
        drop(tx);
        let cold = tinyasr_gui::load(Path::new(&dir)).unwrap();
        live(&cold, "zh-Hans", &emit, rx).unwrap();
        let got = text.take();
        println!("听写字符数 {}", got.chars().count());
        assert!(partial.get() && !got.is_empty());
        live(&model, "zh-Hans", &emit, [samples]).unwrap();
        assert!(got == text.take(), "分块与整段识别结果不一致");
    }
}
