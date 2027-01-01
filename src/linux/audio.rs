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
use tinyasr_gui::append;

#[derive(Debug)]
pub enum Update {
    Ready,
    Tick(usize, f32),
    Text(String, String),
    Done(Result<(), String>),
}
pub type Notify<'a> = &'a dyn Fn(Update);

pub fn file(
    path: &Path,
    model: &Models,
    lang: &str,
    stop: &AtomicBool,
    emit: Notify,
) -> Result<(), String> {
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
    let mut text = String::new();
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
                    append(&mut text, chunk);
                    emit(Update::Text(text.clone(), String::new()))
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
        append(&mut text, chunk)
    }
    if text.is_empty() {
        return Err("没有检测到语音".into());
    }
    emit(Update::Text(text, String::new()));
    Ok(())
}

pub fn live(
    model: &Models,
    lang: &str,
    stop: &AtomicBool,
    emit: Notify,
    mut read: impl FnMut(&mut [i16]) -> Result<bool, String>,
) -> Result<(), String> {
    let mut session = Session::new(model, lang, Default::default())?;
    let mut buf = [0i16; 1280];
    let mut fixed = String::new();
    let mut draft = String::new();
    let mut count = 0;
    emit(Update::Ready);
    loop {
        let end = stop.load(Relaxed) || !read(&mut buf)?;
        let events = if end {
            session.finish()
        } else {
            let pcm = buf.map(|v| v as f32 / 32768.);
            count += pcm.len();
            emit(Update::Tick(
                count,
                pcm.iter().map(|v| v.abs()).fold(0., f32::max),
            ));
            session.push(&pcm)
        };
        for event in events {
            match event {
                Event::Commit(words) => {
                    append(&mut fixed, words);
                    draft.clear()
                }
                Event::Replace(words) => {
                    fixed.clear();
                    append(&mut fixed, words);
                    draft.clear()
                }
                Event::Partial { open, tail } => {
                    draft.clear();
                    append(&mut draft, open);
                    append(&mut draft, tail)
                }
                Event::Eou { .. } => continue,
            }
            emit(Update::Text(fixed.clone(), draft.clone()));
        }
        if end {
            break;
        }
    }
    if fixed.is_empty() {
        return Err("没有检测到语音，请检查麦克风".into());
    }
    emit(Update::Text(fixed, String::new()));
    Ok(())
}

// PulseAudio simple API also works through pipewire-pulse. Keep the library
// loaded until the recording stream has been freed, including on early return.
pub fn mic(model: &Models, lang: &str, stop: &AtomicBool, emit: Notify) -> Result<(), String> {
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
            frag: 2560,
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
        live(model, lang, stop, emit, |buf| {
            if read(
                stream.0,
                buf.as_mut_ptr().cast(),
                std::mem::size_of_val(buf),
                &mut error,
            ) < 0
            {
                Err("麦克风连接中断".into())
            } else {
                Ok(true)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    #[test]
    #[ignore = "requires MODEL_DIR, TEST_AUDIO and TEST_PCM"]
    fn speech() {
        let model = tinyasr_gui::load(Path::new(&std::env::var("MODEL_DIR").unwrap())).unwrap();
        let stop = AtomicBool::new(false);
        let results = RefCell::new(Vec::new());
        let emit = |e| {
            if let Update::Text(a, b) = e {
                results.borrow_mut().push((a, b))
            }
        };
        file(
            Path::new(&std::env::var("TEST_AUDIO").unwrap()),
            &model,
            "zh-Hans",
            &stop,
            &emit,
        )
        .unwrap();
        let expected = results.borrow().last().unwrap().0.clone();
        println!("File: {expected}");
        assert!(!expected.is_empty());
        results.borrow_mut().clear();
        let bytes = std::fs::read(std::env::var("TEST_PCM").unwrap()).unwrap();
        let mut samples = bytes
            .chunks_exact(2)
            .map(|s| i16::from_le_bytes([s[0], s[1]]))
            .peekable();
        live(&model, "zh-Hans", &stop, &emit, |buf| {
            if samples.peek().is_none() {
                return Ok(false);
            }
            for x in buf {
                *x = samples.next().unwrap_or(0)
            }
            Ok(true)
        })
        .unwrap();
        let res = results.borrow();
        println!("Live: {:?}", res.last());
        assert!(res.iter().any(|(_, b)| !b.is_empty()));
        let (fixed, draft) = res.last().unwrap();
        assert!(!fixed.is_empty() && draft.is_empty());
        assert!(fixed.len() < 2 * expected.len());
    }
}
