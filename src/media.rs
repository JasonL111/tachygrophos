use super::{cancelled, progress};
use std::{os::windows::ffi::OsStrExt, path::Path};
use tinyasr_gui::{append, load};
use windows::{
    Win32::{Media::MediaFoundation::*, System::Com::*},
    core::PCWSTR,
};

pub fn run(path: &Path, lang: &str) -> Result<String, String> {
    let dir = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .with_file_name("models");
    let model = load(&dir)?;
    let mut tr = tinyasr::Transcription::new(&model, lang, 4)?;
    let name: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED)
            .ok()
            .map_err(|e| e.to_string())?;
        let result = MFStartup(MF_VERSION, MFSTARTUP_LITE).and_then(|_| {
            let output = decode(PCWSTR(name.as_ptr()), &mut tr);
            let _ = MFShutdown();
            output
        });
        CoUninitialize();
        result.map_err(|e| format!("无法解码，请尝试 WAV 格式。{e}"))
    }
}

unsafe fn decode(name: PCWSTR, tr: &mut tinyasr::Transcription) -> windows::core::Result<String> {
    unsafe {
        let reader = MFCreateSourceReaderFromURL(name, None)?;
        let audio = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
        reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
        reader.SetStreamSelection(audio, true)?;
        let ty = MFCreateMediaType()?;
        ty.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        ty.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
        for (key, value) in [
            (MF_MT_AUDIO_NUM_CHANNELS, 1),
            (MF_MT_AUDIO_SAMPLES_PER_SECOND, 16000),
            (MF_MT_AUDIO_BITS_PER_SAMPLE, 16),
            (MF_MT_AUDIO_BLOCK_ALIGNMENT, 2),
            (MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 32000),
        ] {
            ty.SetUINT32(&key, value)?;
        }
        reader.SetCurrentMediaType(audio, None, &ty)?;
        let mut text = String::new();
        let mut pcm = Vec::new();
        let mut frames = 0usize;
        while !cancelled() {
            let (mut flags, mut sample) = (0, None);
            reader.ReadSample(audio, 0, None, Some(&mut flags), None, Some(&mut sample))?;
            if let Some(sample) = sample {
                let buffer = sample.ConvertToContiguousBuffer()?;
                let (mut bytes, mut len) = (std::ptr::null_mut(), 0);
                buffer.Lock(&mut bytes, None, Some(&mut len))?;
                if len > 0 {
                    pcm.extend(
                        std::slice::from_raw_parts(bytes, len as usize)
                            .chunks_exact(2)
                            .map(|s| i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.),
                    );
                }
                buffer.Unlock()?;
                if pcm.len() >= 16000 {
                    frames += pcm.len();
                    tr.push(&pcm);
                    pcm.clear();
                    for words in tr.by_ref() {
                        append(&mut text, words)
                    }
                    progress(frames / 16000);
                }
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                break;
            }
        }
        if !cancelled() {
            tr.push(&pcm);
            tr.finish();
            for words in tr.by_ref() {
                append(&mut text, words)
            }
        }
        Ok(text)
    }
}
