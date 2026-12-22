//! What this computer plays, without this game's own sound, as mono samples.
//!
//! Windows' process loopback (Windows 10 2004 and later) records the mix of
//! every process outside one process tree: with ours left out, the music is
//! heard whichever app plays it and the game's explosions are not.
pub const RATE: u32 = 48_000;

#[cfg(not(windows))]
pub fn run(_stop: &std::sync::atomic::AtomicBool, _hear: impl FnMut(&[f32])) -> Result<(), String> {
    Err("hearing the computer's music works on Windows only so far".into())
}

#[cfg(windows)]
pub use windows_loopback::run;

#[cfg(windows)]
mod windows_loopback {
    use super::RATE;
    use std::mem::{ManuallyDrop, size_of};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;
    use std::time::Duration;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Media::Audio::*;
    use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0};
    use windows::Win32::System::Com::{BLOB, COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
    use windows::Win32::System::Threading::{CreateEventW, GetCurrentProcessId, WaitForSingleObject};
    use windows::Win32::System::Variant::VT_BLOB;
    use windows::core::{Interface, Ref, Result, implement};

    const FLOAT: u16 = 3;
    const CHANNELS: usize = 2;

    struct Com;
    impl Drop for Com {
        fn drop(&mut self) { unsafe { CoUninitialize() } }
    }

    struct Event(HANDLE);
    impl Drop for Event {
        fn drop(&mut self) { let _ = unsafe { CloseHandle(self.0) }; }
    }

    /// Tells the waiting thread that the activation finished.
    #[implement(IActivateAudioInterfaceCompletionHandler, windows::Win32::System::Com::IAgileObject)]
    struct Done(mpsc::Sender<()>);
    impl windows::Win32::System::Com::IAgileObject_Impl for Done_Impl {}
    impl IActivateAudioInterfaceCompletionHandler_Impl for Done_Impl {
        fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
            let _ = self.0.send(());
            Ok(())
        }
    }

    fn activate() -> std::result::Result<IAudioClient, String> {
        let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                    TargetProcessId: unsafe { GetCurrentProcessId() },
                    ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
                },
            },
        };
        // Points at `params`, so it must never be cleared: PROPVARIANT's own
        // drop would free that memory.
        let variant = ManuallyDrop::new(PROPVARIANT {
            Anonymous: PROPVARIANT_0 {
                Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                    vt: VT_BLOB,
                    wReserved1: 0,
                    wReserved2: 0,
                    wReserved3: 0,
                    Anonymous: PROPVARIANT_0_0_0 {
                        blob: BLOB { cbSize: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32, pBlobData: (&raw mut params).cast() },
                    },
                }),
            },
        });
        let (tx, rx) = mpsc::channel();
        let handler: IActivateAudioInterfaceCompletionHandler = Done(tx).into();
        let operation = unsafe {
            ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&raw const *variant), &handler)
        }.map_err(|e| format!("process loopback: {e}"))?;
        rx.recv_timeout(Duration::from_secs(5)).map_err(|_| "process loopback: no answer from Windows")?;
        let (mut result, mut client) = (windows::core::HRESULT(0), None);
        unsafe { operation.GetActivateResult(&mut result, &mut client) }.map_err(|e| format!("process loopback: {e}"))?;
        result.ok().map_err(|e| format!("process loopback: {e}"))?;
        client.ok_or("process loopback: no client")?.cast().map_err(|e| format!("process loopback: {e}"))
    }

    pub fn run(stop: &AtomicBool, mut hear: impl FnMut(&[f32])) -> std::result::Result<(), String> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok().map_err(|e| format!("COM: {e}"))?;
        let _com = Com;
        let client = activate()?;
        let err = |e: windows::core::Error| format!("loopback stream: {e}");
        let block = (CHANNELS * size_of::<f32>()) as u16;
        // Windows converts the mix to this; a loopback client has no format
        // of its own to ask for.
        let format = WAVEFORMATEX {
            wFormatTag: FLOAT,
            nChannels: CHANNELS as u16,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * block as u32,
            nBlockAlign: block,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        let flags = AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK;
        unsafe { client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 200_000, 0, &format, None) }.map_err(err)?;
        let event = Event(unsafe { CreateEventW(None, false, false, None) }.map_err(err)?);
        unsafe { client.SetEventHandle(event.0) }.map_err(err)?;
        let capture: IAudioCaptureClient = unsafe { client.GetService() }.map_err(err)?;
        unsafe { client.Start() }.map_err(err)?;
        let mut mono = Vec::new();
        while !stop.load(Ordering::Relaxed) {
            // Nothing playing sends no events: look at `stop` now and then.
            unsafe { WaitForSingleObject(event.0, 200) };
            mono.clear();
            while unsafe { capture.GetNextPacketSize() }.map_err(err)? > 0 {
                let (mut data, mut frames, mut state) = (std::ptr::null_mut(), 0, 0);
                unsafe { capture.GetBuffer(&mut data, &mut frames, &mut state, None, None) }.map_err(err)?;
                if state & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                    mono.resize(mono.len() + frames as usize, 0.0);
                } else {
                    let s = unsafe { std::slice::from_raw_parts(data.cast::<f32>(), frames as usize * CHANNELS) };
                    mono.extend(s.chunks_exact(CHANNELS).map(|c| (c[0] + c[1]) * 0.5));
                }
                unsafe { capture.ReleaseBuffer(frames) }.map_err(err)?;
            }
            // Empty too: the tracker notices the silence by the clock.
            hear(&mono);
        }
        let _ = unsafe { client.Stop() };
        Ok(())
    }
}
