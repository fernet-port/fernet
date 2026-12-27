//! The sound of the clips: a WASAPI loopback capture, as 16-bit stereo at
//! 48 kHz (Windows converts), stamped with the performance counter's clock
//! that the frames use.
//!
//! [`AudioFrom::Game`]: only what this process (the game) plays, through
//! the process loopback of Windows 10 2004 and later; if Windows cannot,
//! everything the default output plays. Stretches with no packets (nothing
//! playing) are filled with silence, so that the sound keeps its place.

use std::sync::{Mutex, mpsc};
use std::time::Duration;

use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{BLOB, CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::Threading::{CreateEventW, GetCurrentProcessId, WaitForSingleObject};
use windows::Win32::System::Variant::VT_BLOB;
use windows::core::{HRESULT, IUnknown, Interface, implement};

use super::AudioFrom;
use super::encode::{Msg, SAMPLE_RATE};

/// 100 ns units in `n` frames.
fn span(n: usize) -> i64 {
    n as i64 * 10_000_000 / i64::from(SAMPLE_RATE)
}

pub(super) fn start(tx: mpsc::Sender<Msg>, from: AudioFrom) {
    let spawned = std::thread::Builder::new().name("fernet-clips-audio".into()).spawn(move || {
        // SAFETY: this thread's COM.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let client = match from {
            AudioFrom::None => return,
            AudioFrom::Game => process_loopback().or_else(|e| {
                tracing::info!(error = %e, "fernet: clips: no loopback of the game alone, recording all the PC's sound");
                device_loopback()
            }),
            AudioFrom::All => device_loopback(),
        };
        match client {
            Ok(client) => {
                if let Err(e) = run(&client, &tx) {
                    tracing::warn!(error = %e, "fernet: clips: sound capture stopped");
                }
            }
            Err(e) => tracing::warn!(error = %e, "fernet: clips: no sound in the clips"),
        }
    });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "fernet: clips: no thread for the sound");
    }
}

fn format() -> WAVEFORMATEX {
    WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: 2,
        nSamplesPerSec: SAMPLE_RATE,
        nAvgBytesPerSec: SAMPLE_RATE * 4,
        nBlockAlign: 4,
        wBitsPerSample: 16,
        cbSize: 0,
    }
}

const FLAGS: u32 = AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM;

/// Tells the activating thread that the asynchronous activation ended.
#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Activated(Mutex<Option<mpsc::Sender<()>>>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Activated_Impl {
    fn ActivateCompleted(&self, _operation: windows::core::Ref<IActivateAudioInterfaceAsyncOperation>) -> windows::core::Result<()> {
        if let Some(tx) = self.0.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = tx.send(());
        }
        Ok(())
    }
}

fn process_loopback() -> windows::core::Result<IAudioClient> {
    let params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                // SAFETY: a plain query.
                TargetProcessId: unsafe { GetCurrentProcessId() },
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
            },
        },
    };
    // Never dropped: a PROPVARIANT frees its blob when dropped
    // (PropVariantClear, CoTaskMemFree), and this blob is `params` on our
    // stack. Freeing it corrupted the process heap (0xc0000374) seconds later.
    let mut variant = std::mem::ManuallyDrop::new(PROPVARIANT::default());
    // SAFETY: the variant names `params` as a blob, both alive through the
    // activation; the variant is never dropped, so nothing frees the blob.
    unsafe {
        let inner = &mut *variant.Anonymous.Anonymous;
        inner.vt = VT_BLOB;
        inner.Anonymous.blob = BLOB {
            cbSize: std::mem::size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
            pBlobData: (&params as *const AUDIOCLIENT_ACTIVATION_PARAMS).cast_mut().cast(),
        };
    }
    let (tx, rx) = mpsc::channel();
    let handler: IActivateAudioInterfaceCompletionHandler = Activated(Mutex::new(Some(tx))).into();
    // SAFETY: as above; the operation and handler are ours.
    unsafe {
        let operation =
            ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&*variant), &handler)?;
        rx.recv_timeout(Duration::from_secs(5)).map_err(|_| windows::core::Error::from(HRESULT(0x8000_000Au32 as i32)))?;
        let mut result = HRESULT(0);
        let mut activated: Option<IUnknown> = None;
        operation.GetActivateResult(&mut result, &mut activated)?;
        result.ok()?;
        let client: IAudioClient = activated.ok_or_else(windows::core::Error::empty)?.cast()?;
        // The process loopback converts to the format asked for; some
        // Windows builds want the conversion flag as well.
        let plain = AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK;
        if let Err(e) = client.Initialize(AUDCLNT_SHAREMODE_SHARED, plain, 2_000_000, 0, &format(), None) {
            tracing::debug!(error = %e, "fernet: clips: process loopback asked again with conversion");
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, FLAGS, 2_000_000, 0, &format(), None)?;
        }
        tracing::info!("fernet: clips: recording the game's sound alone");
        Ok(client)
    }
}

fn device_loopback() -> windows::core::Result<IAudioClient> {
    // SAFETY: plain COM creation and setup.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            FLAGS | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            2_000_000,
            0,
            &format(),
            None,
        )?;
        tracing::info!("fernet: clips: recording the PC's sound");
        Ok(client)
    }
}

/// Captures until the recorder is gone, sending the sound in pieces.
fn run(client: &IAudioClient, tx: &mpsc::Sender<Msg>) -> windows::core::Result<()> {
    // SAFETY: our client, its service and our event.
    unsafe {
        let event = CreateEventW(None, false, false, None)?;
        client.SetEventHandle(event)?;
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        // The time of the next sample to send.
        let mut clock: Option<i64> = None;
        let mut pcm: Vec<i16> = Vec::with_capacity(SAMPLE_RATE as usize / 10);
        let mut piece_at = 0i64;
        let mut quiet = 0u32;
        loop {
            WaitForSingleObject(event, 20);
            let mut got = false;
            loop {
                let size = capture.GetNextPacketSize()?;
                if size == 0 {
                    break;
                }
                let mut data = std::ptr::null_mut();
                let mut frames = 0u32;
                let mut flags = 0u32;
                let mut position = 0u64;
                capture.GetBuffer(&mut data, &mut frames, &mut flags, None, Some(&mut position))?;
                let n = frames as usize;
                let stamped = if position != 0 { position as i64 } else { super::now() - span(n) };
                let at = *clock.get_or_insert(stamped);
                if pcm.is_empty() {
                    piece_at = at;
                }
                // A gap (nothing was playing): silence up to this packet.
                if stamped - at > 500_000 {
                    pcm.resize(pcm.len() + 2 * ((stamped - at) * i64::from(SAMPLE_RATE) / 10_000_000) as usize, 0);
                }
                if flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0 || data.is_null() {
                    pcm.resize(pcm.len() + 2 * n, 0);
                } else {
                    pcm.extend_from_slice(std::slice::from_raw_parts(data.cast::<i16>(), 2 * n));
                }
                capture.ReleaseBuffer(frames)?;
                clock = Some(piece_at + span(pcm.len() / 2));
                got = true;
            }
            // Nothing playing: keep the sound's place with silence, behind
            // the packets that may still come.
            if !got {
                quiet += 1;
                if let Some(at) = clock
                    && quiet >= 5
                {
                    let behind = super::now() - 600_000;
                    if behind > at {
                        if pcm.is_empty() {
                            piece_at = at;
                        }
                        pcm.resize(pcm.len() + 2 * ((behind - at) * i64::from(SAMPLE_RATE) / 10_000_000) as usize, 0);
                        clock = Some(piece_at + span(pcm.len() / 2));
                    }
                }
            } else {
                quiet = 0;
            }
            if pcm.len() >= 2 * (SAMPLE_RATE as usize / 50) {
                let piece = std::mem::replace(&mut pcm, Vec::with_capacity(SAMPLE_RATE as usize / 10));
                if tx.send(Msg::Audio { pcm: piece, t: piece_at }).is_err() {
                    let _ = client.Stop();
                    return Ok(());
                }
            }
        }
    }
}
