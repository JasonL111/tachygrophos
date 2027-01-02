// All COM objects live on the capture thread. Stop the endpoint before
// draining so the last packet is finite, even with continuous speech.
use super::*;
use std::{
    sync::mpsc::{SyncSender, TrySendError},
    time::Duration,
};
use windows::Win32::{Media::Audio::*, System::Com::*};

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

pub(super) fn capture(stop: &AtomicBool, tx: Sender, ready: SyncSender<()>) -> Result<(), String> {
    let audio_error =
        |e: windows::core::Error| format!("无法使用默认麦克风，请检查设备和麦克风隐私权限 ({e})");
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED)
            .ok()
            .map_err(audio_error)?;
        let _apt = Apartment;
        let devices: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(audio_error)?;
        let device = devices
            .GetDefaultAudioEndpoint(eCapture, eConsole)
            .map_err(audio_error)?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None).map_err(audio_error)?;
        let format = WAVEFORMATEX {
            wFormatTag: 1,
            nChannels: 1,
            nSamplesPerSec: 16000,
            nAvgBytesPerSec: 32000,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        client
            .Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                1_000_000,
                0,
                &format,
                None,
            )
            .map_err(audio_error)?;
        let stream: IAudioCaptureClient = client.GetService().map_err(audio_error)?;
        client.Start().map_err(audio_error)?;
        let _ = ready.send(());
        let mut draining = false;
        let mut block = Vec::with_capacity(BLOCK);
        let send = |samples| match tx.try_send(samples) {
            Ok(()) => Ok(true),
            Err(TrySendError::Disconnected(_)) => Ok(false),
            Err(TrySendError::Full(_)) => Err("识别积压超过 30 秒，已停止录音".to_owned()),
        };
        loop {
            if !draining && stop.load(Relaxed) {
                client.Stop().map_err(audio_error)?;
                draining = true;
            }
            if stream.GetNextPacketSize().map_err(audio_error)? == 0 {
                if draining {
                    if !block.is_empty() {
                        send(block)?;
                    }
                    return Ok(());
                }
                std::thread::sleep(Duration::from_millis(5));
                continue;
            }
            let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
            stream
                .GetBuffer(&mut data, &mut frames, &mut flags, None, None)
                .map_err(audio_error)?;
            if frames == 0 {
                continue;
            }
            // WASAPI owns the pointer only until ReleaseBuffer, and may
            // return a null pointer for a silent packet.
            let samples = if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                vec![0i16; frames as usize]
            } else {
                std::slice::from_raw_parts(data.cast::<i16>(), frames as usize).to_vec()
            };
            stream.ReleaseBuffer(frames).map_err(audio_error)?;
            for sample in samples {
                block.push(sample);
                if block.len() == BLOCK
                    && !send(std::mem::replace(&mut block, Vec::with_capacity(BLOCK)))?
                {
                    return Ok(());
                }
            }
        }
    }
}
