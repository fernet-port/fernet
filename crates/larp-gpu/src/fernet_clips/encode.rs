//! The recorder's thread: a D3D11 device on the game's card, Media
//! Foundation's sink writers (the card's H.264 encoder, AAC sound), the
//! replay buffer's segments, recordings and screenshots.
//!
//! Frames arrive as a slot of the shared textures and a fence value
//! ([`Msg::Frame`]); once the card has drawn it, the slot is copied into a
//! sample of the writer's own (from a sample allocator on our device) and
//! freed for the next present. The replay buffer writes segments of
//! [`SEGMENT`] to the temporary folder: the next writer is made by a thread
//! of its own ahead of time, so that the switch loses no frame, and the old
//! one is finished by another once its sound is in. A clip cuts the
//! segment at the next frame and joins what it needs (`super::remux`).

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE, HMODULE, LUID};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Direct3D12::ID3D12Fence;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter, IDXGIFactory4};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::{GUID, HSTRING, Interface};

use super::{RECORDING, RECORDING_SINCE, note, settings};

/// A replay buffer segment's length, in 100 ns.
const SEGMENT: i64 = 10 * 10_000_000;
/// The next segment's writer is made this long before it is needed.
const AHEAD: i64 = 4 * 10_000_000;
/// A frame's nominal length (the sink writer wants one).
const FRAME: i64 = 333_333;
/// The frame rate the encoder is told (frames come at most this often).
const RATE: u32 = 60;
/// Audio: 48 kHz, two channels, 16 bits.
pub(super) const SAMPLE_RATE: u32 = 48_000;

/// A COM object handed to another thread (Media Foundation's and D3D's
/// objects are free-threaded).
pub(super) struct Com<T>(pub(super) T);
// SAFETY: see above.
unsafe impl<T> Send for Com<T> {}

/// A shared texture's handle, closed by the recorder once opened.
pub(super) struct Handle(pub(super) HANDLE);
// SAFETY: a kernel handle.
unsafe impl Send for Handle {}

pub(super) struct Resize {
    pub(super) generation: u32,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) handles: Vec<Handle>,
    pub(super) busy: Vec<Arc<AtomicBool>>,
    pub(super) fence: Com<ID3D12Fence>,
    pub(super) luid: (u32, i32),
}

pub(super) enum Msg {
    Resize(Resize),
    Frame { generation: u32, slot: usize, value: u64, t: i64, shot: bool },
    /// 16-bit stereo samples at 48 kHz, the first at `t`.
    Audio { pcm: Vec<i16>, t: i64 },
    SaveClip,
    Record(bool),
    /// A segment's writer made ahead of time (or why not).
    Ready(Result<Box<Writer>, String>),
    /// A writer was finished: its file, the times it spans, and whether it
    /// was a segment of the buffer.
    Finished { path: PathBuf, start: i64, end: i64, ok: bool, segment: bool },
    /// A clip was joined (or not).
    Joined,
    Shutdown(mpsc::Sender<()>),
}

/// A sink writer and what it was given.
pub(super) struct Writer {
    sink: IMFSinkWriter,
    video: u32,
    audio: Option<u32>,
    path: PathBuf,
    /// The time of its first frame: its zero.
    start: Option<i64>,
    last_video: i64,
    /// Where its sound ends, relative to its start.
    audio_end: i64,
    /// The time of its last frame (absolute).
    last_t: i64,
}

// SAFETY: Media Foundation's objects are free-threaded.
unsafe impl Send for Writer {}

struct Device {
    context: ID3D11DeviceContext,
    manager: IMFDXGIDeviceManager,
    luid: (u32, i32),
    allocator: Option<IMFVideoSampleAllocatorEx>,
    query: ID3D11Query,
    event: HANDLE,
    staging: Option<ID3D11Texture2D>,
    // The shared textures and the frames' fence.
    slots: Vec<ID3D11Texture2D>,
    busy: Vec<Arc<AtomicBool>>,
    fence: Option<ID3D12Fence>,
    generation: u32,
    width: u32,
    height: u32,
}

/// A finished segment of the buffer.
struct Segment {
    path: PathBuf,
    start: i64,
    end: i64,
}

/// A clip asked for: up to `to`, waiting for the segment `path` to finish.
struct Ask {
    to: i64,
    path: PathBuf,
}

struct Recorder {
    tx: mpsc::Sender<Msg>,
    device: Option<Device>,
    /// The buffer's segment being written, and the next one made ahead.
    current: Option<Box<Writer>>,
    next: Option<Box<Writer>>,
    preparing: bool,
    /// Cut the segment at the next frame (a clip was asked for).
    cut: bool,
    /// Writers whose last frame is in, kept until their sound is: each
    /// with when to give up waiting.
    closing: Vec<(Box<Writer>, Instant, bool)>,
    segments: VecDeque<Segment>,
    asks: Vec<Ask>,
    recording: Option<Box<Writer>>,
    folder: PathBuf,
    counter: u32,
    /// The segments clips being joined read: kept until they are done.
    joining: Arc<std::sync::Mutex<Vec<PathBuf>>>,
    /// The audio thread runs.
    audio: bool,
    failed: bool,
    /// A recording asked for before the first frame: started with it.
    record_asked: bool,
    /// When a failed segment may be tried again.
    retry: Option<Instant>,
}

/// Starts the recorder's thread on `rx`; `tx` is its own sender (for the
/// threads it starts).
pub(super) fn start(rx: mpsc::Receiver<Msg>, tx: mpsc::Sender<Msg>) {
    let spawned = std::thread::Builder::new().name("fernet-clips".into()).spawn(move || {
        // SAFETY: plain initialization of this thread.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            if let Err(e) = MFStartup(MF_VERSION, MFSTARTUP_FULL) {
                super::give_up("Media Foundation did not start", e);
                return;
            }
        }
        let folder = std::env::temp_dir().join("fernet-clips").join(std::process::id().to_string());
        clean_stale(&folder);
        let _ = std::fs::create_dir_all(&folder);
        let mut r = Recorder {
            tx,
            device: None,
            current: None,
            next: None,
            preparing: false,
            cut: false,
            closing: Vec::new(),
            segments: VecDeque::new(),
            asks: Vec::new(),
            recording: None,
            folder,
            counter: 0,
            joining: Arc::new(std::sync::Mutex::new(Vec::new())),
            audio: false,
            failed: false,
            record_asked: false,
            retry: None,
        };
        loop {
            let msg = match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(msg) => msg,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    r.close_due(None);
                    continue;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            };
            if let Msg::Shutdown(ack) = msg {
                r.stop_recording(true);
                let _ = ack.send(());
                continue;
            }
            r.handle(msg);
            r.close_due(None);
        }
    });
    if let Err(e) = spawned {
        super::give_up("no thread for the recorder", e);
    }
}

/// Removes the buffers other runs of the game left behind.
fn clean_stale(ours: &Path) {
    let Some(root) = ours.parent() else { return };
    let Ok(entries) = std::fs::read_dir(root) else { return };
    for entry in entries.flatten() {
        if entry.path() != ours {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// Today's date and time for a file name: `2026-12-18 05-30-12`.
pub(super) fn stamp() -> String {
    let mut s = windows_sys::Win32::Foundation::SYSTEMTIME::default();
    // SAFETY: a plain query into a struct of ours.
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut s) };
    format!("{:04}-{:02}-{:02} {:02}-{:02}-{:02}", s.wYear, s.wMonth, s.wDay, s.wHour, s.wMinute, s.wSecond)
}

fn pack(high: u32, low: u32) -> u64 {
    (u64::from(high) << 32) | u64::from(low)
}

fn video_type(subtype: &GUID, width: u32, height: u32) -> windows::core::Result<IMFMediaType> {
    // SAFETY: plain attribute calls on a new media type.
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        t.SetGUID(&MF_MT_SUBTYPE, subtype)?;
        t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        t.SetUINT64(&MF_MT_FRAME_SIZE, pack(width, height))?;
        t.SetUINT64(&MF_MT_FRAME_RATE, pack(RATE, 1))?;
        t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack(1, 1))?;
        Ok(t)
    }
}

fn audio_type(subtype: &GUID) -> windows::core::Result<IMFMediaType> {
    // SAFETY: plain attribute calls on a new media type.
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        t.SetGUID(&MF_MT_SUBTYPE, subtype)?;
        t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, SAMPLE_RATE)?;
        t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
        t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        Ok(t)
    }
}

/// The input type the frames are given in (also the allocator's).
fn frame_type(width: u32, height: u32) -> windows::core::Result<IMFMediaType> {
    let t = video_type(&MFVideoFormat_ARGB32, width, height)?;
    // SAFETY: plain attribute calls.
    unsafe {
        t.SetUINT32(&MF_MT_DEFAULT_STRIDE, width * 4)?;
        t.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)?;
    }
    Ok(t)
}

/// Sets a codec property to a number, if the encoder takes it.
fn codec_u32(api: &ICodecAPI, key: &GUID, value: u32) {
    use windows::Win32::System::Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_UI4};
    let v = VARIANT {
        Anonymous: VARIANT_0 {
            Anonymous: std::mem::ManuallyDrop::new(VARIANT_0_0 {
                vt: VT_UI4,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: VARIANT_0_0_0 { ulVal: value },
            }),
        },
    };
    // SAFETY: a plain number variant, read during the call.
    let _ = unsafe { api.SetValue(key, &v) };
}

/// A sink writer to `path`: the card's H.264 encoder at `mbps`, and AAC
/// sound if `audio`, in a plain MP4 (its sample tables are made from the
/// frames' times, which come as the game draws them: a fragmented MP4 times
/// them by their nominal length instead, and its sound drifts from them).
/// Fails unless the encoder is the card's.
pub(super) fn make_writer(
    path: &Path,
    manager: &IMFDXGIDeviceManager,
    width: u32,
    height: u32,
    mbps: u32,
    audio: bool,
) -> Result<Box<Writer>, String> {
    let e = |what: &'static str| move |err: windows::core::Error| format!("{what}: {err}");
    // SAFETY: Media Foundation calls with live arguments; the writer owns
    // what it is given.
    unsafe {
        let mut attrs: Option<IMFAttributes> = None;
        MFCreateAttributes(&mut attrs, 6).map_err(e("attributes"))?;
        let attrs = attrs.ok_or("no attributes")?;
        attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1).map_err(e("hardware"))?;
        attrs.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, manager).map_err(e("device manager"))?;
        attrs.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1).map_err(e("throttling"))?;
        attrs.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4).map_err(e("container"))?;
        let sink = MFCreateSinkWriterFromURL(&HSTRING::from(path.as_os_str()), None, &attrs).map_err(e("sink writer"))?;

        let out = video_type(&MFVideoFormat_H264, width, height).map_err(e("video type"))?;
        out.SetUINT32(&MF_MT_AVG_BITRATE, mbps * 1_000_000).map_err(e("bit rate"))?;
        out.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32).map_err(e("profile"))?;
        let _ = out.SetUINT32(&MF_MT_MAX_KEYFRAME_SPACING, 2 * RATE);
        let video = sink.AddStream(&out).map_err(e("video stream"))?;
        let input = frame_type(width, height).map_err(e("frame type"))?;
        sink.SetInputMediaType(video, &input, None).map_err(e("video input"))?;

        let audio = if audio {
            let out = audio_type(&MFAudioFormat_AAC).map_err(e("sound type"))?;
            out.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 20_000).map_err(e("sound rate"))?;
            out.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, 0).map_err(e("aac payload"))?;
            let stream = sink.AddStream(&out).map_err(e("sound stream"))?;
            let input = audio_type(&MFAudioFormat_PCM).map_err(e("pcm type"))?;
            input.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4).map_err(e("pcm align"))?;
            input.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, SAMPLE_RATE * 4).map_err(e("pcm rate"))?;
            input.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1).map_err(e("pcm independent"))?;
            sink.SetInputMediaType(stream, &input, None).map_err(e("sound input"))?;
            Some(stream)
        } else {
            None
        };

        // The encoder must be the card's: never the processor's.
        let mut hardware = false;
        let mut chain = Vec::new();
        if let Ok(ex) = sink.cast::<IMFSinkWriterEx>() {
            for index in 0..8 {
                let mut category = GUID::zeroed();
                let mut transform: Option<IMFTransform> = None;
                if ex.GetTransformForStream(video, index, Some(&mut category), &mut transform).is_err() {
                    break;
                }
                let Some(transform) = transform else { break };
                let attributes = transform.GetAttributes().ok();
                let is_hardware = attributes
                    .as_ref()
                    .is_some_and(|a| a.GetStringLength(&MFT_ENUM_HARDWARE_URL_Attribute).is_ok());
                if category == MFT_CATEGORY_VIDEO_ENCODER {
                    hardware = is_hardware;
                    if let Ok(api) = transform.cast::<ICodecAPI>() {
                        codec_u32(&api, &CODECAPI_AVEncMPVGOPSize, 2 * RATE);
                    }
                    chain.push(if is_hardware { "encoder (card)" } else { "encoder (processor)" });
                } else if category == MFT_CATEGORY_VIDEO_PROCESSOR {
                    chain.push(if is_hardware { "converter (card)" } else { "converter" });
                } else {
                    chain.push("other");
                }
            }
        }
        // Refused only when the encoder found is the processor's: a chain
        // that could not be read is let through (and said in the log).
        if !hardware && chain.contains(&"encoder (processor)") {
            return Err(format!("no card encoder (transforms: {chain:?})"));
        }
        if chain.is_empty() {
            static UNREAD: AtomicBool = AtomicBool::new(false);
            if !UNREAD.swap(true, Ordering::Relaxed) {
                tracing::warn!("fernet: clips: the encoder could not be checked; recording anyway");
            }
        }
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Ordering::Relaxed) {
            tracing::info!(?chain, width, height, mbps, "fernet: clips: encoder ready");
        }
        sink.BeginWriting().map_err(e("begin"))?;
        Ok(Box::new(Writer {
            sink,
            video,
            audio,
            path: path.to_path_buf(),
            start: None,
            last_video: -1,
            audio_end: 0,
            last_t: 0,
        }))
    }
}

impl Writer {
    fn video(&mut self, sample: &IMFSample, t: i64) {
        let start = *self.start.get_or_insert(t);
        let rel = (t - start).max(self.last_video + 1);
        // SAFETY: a sample of ours with one buffer.
        let written = unsafe {
            sample.SetSampleTime(rel).and_then(|()| sample.SetSampleDuration(FRAME)).and_then(|()| self.sink.WriteSample(self.video, sample))
        };
        match written {
            Ok(()) => {
                self.last_video = rel;
                self.last_t = t;
            }
            Err(e) => tracing::debug!(error = %e, "fernet: clips: frame not written"),
        }
    }

    /// Writes the part of `pcm` (starting at `t`) that falls after its start
    /// and after the sound it has; `until` cuts it there (absolute).
    fn audio(&mut self, pcm: &[i16], t: i64, until: Option<i64>) {
        let (Some(stream), Some(start)) = (self.audio, self.start) else { return };
        let frames = pcm.len() / 2;
        let per = |n: usize| n as i64 * 10_000_000 / i64::from(SAMPLE_RATE);
        let mut rel = t - start;
        let mut from = 0usize;
        // Skip what is before its start or already written.
        let floor = self.audio_end.max(0);
        if rel < floor {
            let skip = ((floor - rel) * i64::from(SAMPLE_RATE) / 10_000_000) as usize;
            if skip >= frames {
                return;
            }
            from = skip;
            rel += per(skip);
        }
        let mut to = frames;
        if let Some(until) = until {
            let room = until - start - rel;
            if room <= 0 {
                return;
            }
            to = to.min(from + (room * i64::from(SAMPLE_RATE) / 10_000_000) as usize);
        }
        if to <= from {
            return;
        }
        let bytes = (to - from) * 4;
        // SAFETY: a buffer of ours, locked while filled.
        let written = unsafe {
            (|| -> windows::core::Result<()> {
                let buffer = MFCreateMemoryBuffer(bytes as u32)?;
                let mut data = std::ptr::null_mut();
                buffer.Lock(&mut data, None, None)?;
                std::ptr::copy_nonoverlapping(pcm[from * 2..to * 2].as_ptr().cast::<u8>(), data, bytes);
                buffer.Unlock()?;
                buffer.SetCurrentLength(bytes as u32)?;
                let sample = MFCreateSample()?;
                sample.AddBuffer(&buffer)?;
                sample.SetSampleTime(rel)?;
                sample.SetSampleDuration(per(to - from))?;
                self.sink.WriteSample(stream, &sample)
            })()
        };
        match written {
            Ok(()) => self.audio_end = rel + per(to - from),
            Err(e) => tracing::debug!(error = %e, "fernet: clips: sound not written"),
        }
    }
}

/// Finishes `writer` on a thread of its own and reports [`Msg::Finished`].
fn finish(tx: &mpsc::Sender<Msg>, writer: Box<Writer>, segment: bool) {
    let tx = tx.clone();
    let start = writer.start.unwrap_or(0);
    let end = writer.last_t + FRAME;
    let wrote = writer.start.is_some();
    let spawned = std::thread::Builder::new().name("fernet-clips-finish".into()).spawn(move || {
        // SAFETY: this thread's COM, and the writer's own call.
        let ok = unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            wrote && writer.sink.Finalize().map_err(|e| tracing::warn!(error = %e, "fernet: clips: file not finished")).is_ok()
        };
        let path = writer.path.clone();
        drop(writer);
        if !segment && ok {
            recorded(&path, start, end);
        }
        let _ = tx.send(Msg::Finished { path, start, end, ok, segment });
    });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "fernet: clips: no thread to finish a file");
    }
}

/// Logs a recording's length as a player reads it, beside how long it ran
/// (they differ when its frames are timed wrong).
fn recorded(path: &Path, start: i64, end: i64) {
    let ran = (end - start) as f64 / 10_000_000.0;
    match file_seconds(path) {
        Some(file) if (file - ran).abs() > 1.0 + ran * 0.02 => {
            tracing::warn!(path = %path.display(), ran, file, "fernet: clips: recording saved, but its length is off");
        }
        file => tracing::info!(path = %path.display(), ran, ?file, "fernet: clips: recording saved"),
    }
}

/// A file's length as Media Foundation reads it, in seconds.
fn file_seconds(path: &Path) -> Option<f64> {
    // SAFETY: a reader of ours, asked for one attribute.
    unsafe {
        let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), None).ok()?;
        let value = reader.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION).ok()?;
        let ticks = u64::try_from(&value).ok()?;
        Some(ticks as f64 / 10_000_000.0)
    }
}

impl Recorder {
    fn handle(&mut self, msg: Msg) {
        match msg {
            Msg::Resize(r) => self.resize(r),
            Msg::Frame { generation, slot, value, t, shot } => self.frame(generation, slot, value, t, shot),
            Msg::Audio { pcm, t } => self.sound(&pcm, t),
            Msg::SaveClip => self.ask_clip(),
            Msg::Record(on) => {
                if on {
                    self.start_recording();
                } else {
                    self.stop_recording(false);
                }
            }
            Msg::Ready(made) => {
                self.preparing = false;
                match made {
                    Ok(writer) => self.next = Some(writer),
                    Err(e) => tracing::warn!(error = %e, "fernet: clips: next segment not made"),
                }
            }
            Msg::Finished { path, start, end, ok, segment } => self.finished(path, start, end, ok, segment),
            Msg::Joined => self.prune(),
            Msg::Shutdown(_) => {}
        }
    }

    fn resize(&mut self, r: Resize) {
        if self.device.as_ref().is_none_or(|d| d.luid != r.luid) {
            match open_device(r.luid) {
                Ok(device) => self.device = Some(device),
                Err(e) => {
                    super::give_up("no D3D11 device for the encoder", e);
                    self.failed = true;
                    for h in &r.handles {
                        // SAFETY: handles of ours, not opened.
                        let _ = unsafe { CloseHandle(h.0) };
                    }
                    return;
                }
            }
        }
        let Some(d) = self.device.as_mut() else { return };
        let mut slots = Vec::new();
        for h in &r.handles {
            // SAFETY: a shared texture's handle; closed once opened.
            let opened = unsafe {
                let device1 = d.device1();
                let texture = device1.and_then(|dev| dev.OpenSharedResource1::<ID3D11Texture2D>(h.0));
                let _ = CloseHandle(h.0);
                texture
            };
            match opened {
                Ok(texture) => slots.push(texture),
                Err(e) => {
                    super::give_up("the shared frames could not be opened", e);
                    self.failed = true;
                    return;
                }
            }
        }
        let resized = (d.width, d.height) != (r.width, r.height);
        d.slots = slots;
        d.busy = r.busy;
        d.fence = Some(r.fence.0);
        d.generation = r.generation;
        d.width = r.width;
        d.height = r.height;
        if resized || d.allocator.is_none() {
            d.staging = None;
            d.allocator = match make_allocator(&d.manager, r.width, r.height) {
                Ok(a) => Some(a),
                Err(e) => {
                    super::give_up("no sample allocator", e);
                    self.failed = true;
                    return;
                }
            };
            // Files of another size cannot be joined: start over.
            if let Some(w) = self.current.take() {
                finish(&self.tx, w, false);
            }
            self.next = None;
            for s in self.segments.drain(..) {
                let _ = std::fs::remove_file(s.path);
            }
            if self.recording.is_some() {
                self.stop_recording(false);
                note(&["Grabacion cortada", "Cambio la resolucion del juego."], 4);
            }
        }
        if !self.audio && settings().audio != super::AudioFrom::None {
            self.audio = true;
            super::audio::start(self.tx.clone(), settings().audio);
        }
        if self.record_asked && RECORDING.load(Ordering::Acquire) {
            self.start_recording();
        }
    }

    fn frame(&mut self, generation: u32, slot: usize, value: u64, t: i64, shot: bool) {
        if self.failed {
            return;
        }
        let Some(d) = self.device.as_mut() else { return };
        if generation != d.generation || slot >= d.slots.len() {
            return;
        }
        let busy = d.busy[slot].clone();
        if !d.wait(value) {
            tracing::warn!("fernet: clips: a frame never arrived");
            busy.store(false, Ordering::Release);
            return;
        }
        let shared = d.slots[slot].clone();
        if shot {
            d.screenshot(&shared, &settings().folder);
        }
        let buffer = settings().buffer;
        // The buffer's segment: made, cut or switched at this frame.
        if buffer {
            if self.current.is_none() && self.retry.is_none_or(|at| Instant::now() >= at) {
                self.current = self.new_segment();
                self.retry = self.current.is_none().then(|| Instant::now() + Duration::from_secs(10));
            }
            let age = self.current.as_ref().and_then(|w| w.start).map_or(0, |s| t - s);
            if age >= SEGMENT - AHEAD && self.next.is_none() && !self.preparing {
                self.prepare();
            }
            if (age >= SEGMENT && self.next.is_some()) || self.cut {
                let next = self.next.take().or_else(|| self.new_segment());
                if let Some(old) = std::mem::replace(&mut self.current, next) {
                    let end = old.last_t + FRAME;
                    for ask in self.asks.iter_mut().filter(|a| a.path.as_os_str().is_empty()) {
                        ask.to = end;
                        ask.path = old.path.clone();
                    }
                    self.closing.push((old, Instant::now() + Duration::from_millis(600), true));
                }
                self.cut = false;
            }
        }
        let Some(d) = self.device.as_mut() else { return };
        let mut samples = Vec::new();
        let wants = [buffer && self.current.is_some(), self.recording.is_some()];
        for (n, want) in wants.into_iter().enumerate() {
            if !want {
                continue;
            }
            match d.sample_of(&shared) {
                Ok(sample) => samples.push((n, sample)),
                Err(e) => tracing::debug!(error = %e, "fernet: clips: no free sample, a frame is skipped"),
            }
        }
        d.settle();
        busy.store(false, Ordering::Release);
        for (n, sample) in samples {
            let writer = if n == 0 { self.current.as_mut() } else { self.recording.as_mut() };
            if let Some(writer) = writer {
                let first = writer.start.is_none();
                writer.video(&sample, t);
                if n == 1 && first {
                    RECORDING_SINCE.store(t as u64, Ordering::Release);
                }
            }
        }
    }

    fn sound(&mut self, pcm: &[i16], t: i64) {
        for (writer, _, _) in &mut self.closing {
            let until = writer.last_t + FRAME;
            writer.audio(pcm, t, Some(until));
        }
        if let Some(w) = self.current.as_mut() {
            w.audio(pcm, t, None);
        }
        if let Some(w) = self.recording.as_mut() {
            w.audio(pcm, t, None);
        }
        let heard = t + (pcm.len() / 2) as i64 * 10_000_000 / i64::from(SAMPLE_RATE);
        self.close_due(Some(heard));
    }

    /// Finishes the closing writers whose sound is in (`heard`: the end of
    /// the sound received) or that waited long enough.
    fn close_due(&mut self, heard: Option<i64>) {
        let now_i = Instant::now();
        let mut i = 0;
        while i < self.closing.len() {
            let (writer, deadline, _) = &self.closing[i];
            let end = writer.last_t + FRAME;
            if now_i >= *deadline || heard.is_some_and(|h| h >= end) || !self.audio {
                let (writer, _, segment) = self.closing.remove(i);
                finish(&self.tx, writer, segment);
            } else {
                i += 1;
            }
        }
    }

    fn new_segment(&mut self) -> Option<Box<Writer>> {
        let d = self.device.as_ref()?;
        self.counter += 1;
        let path = self.folder.join(format!("seg-{:05}.mp4", self.counter));
        let s = settings();
        match make_writer(&path, &d.manager, d.width, d.height, s.mbps, self.audio) {
            Ok(w) => Some(w),
            Err(e) => {
                tracing::warn!(error = %e, "fernet: clips: replay buffer off");
                if e.starts_with("no card encoder") {
                    super::give_up("the card has no encoder Windows can use", &e);
                    self.failed = true;
                    note(&["No se puede grabar en esta PC", "La placa no tiene un codificador de video que Windows pueda usar."], 6);
                }
                None
            }
        }
    }

    /// Makes the next segment's writer on a thread of its own.
    fn prepare(&mut self) {
        let Some(d) = self.device.as_ref() else { return };
        self.counter += 1;
        let path = self.folder.join(format!("seg-{:05}.mp4", self.counter));
        let manager = Com(d.manager.clone());
        let (w, h, audio, tx) = (d.width, d.height, self.audio, self.tx.clone());
        self.preparing = true;
        let spawned = std::thread::Builder::new().name("fernet-clips-next".into()).spawn(move || {
            // SAFETY: this thread's COM.
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            let manager = manager;
            let made = make_writer(&path, &manager.0, w, h, settings().mbps, audio);
            let _ = tx.send(Msg::Ready(made));
        });
        if spawned.is_err() {
            self.preparing = false;
        }
    }

    fn ask_clip(&mut self) {
        if self.failed || self.current.as_ref().and_then(|w| w.start).is_none() {
            note(&["Todavia no hay nada para guardar", "El clip se arma con lo que ya se grabo."], 3);
            return;
        }
        // The segment is cut at the next frame; the ask waits for it.
        self.asks.push(Ask { to: 0, path: PathBuf::new() });
        self.cut = true;
        note(&["Guardando clip...", ""], 2);
    }

    fn finished(&mut self, path: PathBuf, start: i64, end: i64, ok: bool, segment: bool) {
        if !segment {
            return;
        }
        if ok {
            self.segments.push_back(Segment { path: path.clone(), start, end });
        } else {
            let _ = std::fs::remove_file(&path);
        }
        let mut i = 0;
        while i < self.asks.len() {
            if self.asks[i].path != path {
                i += 1;
                continue;
            }
            let ask = self.asks.remove(i);
            self.join(ask.to);
        }
        self.prune();
    }

    /// Joins the segments covering the last seconds up to `to` into a clip.
    fn join(&mut self, to: i64) {
        let s = settings();
        let from = to - i64::from(s.seconds) * 10_000_000;
        let parts: Vec<(PathBuf, i64, i64)> = self
            .segments
            .iter()
            .filter(|seg| seg.end > from && seg.start < to)
            .map(|seg| (seg.path.clone(), seg.start, seg.end))
            .collect();
        if parts.is_empty() {
            note(&["No se pudo guardar el clip", "Todavia no hay nada grabado."], 4);
            return;
        }
        let _ = std::fs::create_dir_all(&s.folder);
        let out = s.folder.join(format!("FERNET Clip {}.mp4", stamp()));
        let joining = self.joining.clone();
        joining.lock().unwrap_or_else(|e| e.into_inner()).extend(parts.iter().map(|p| p.0.clone()));
        let used: Vec<PathBuf> = parts.iter().map(|p| p.0.clone()).collect();
        let used_here = used.clone();
        let tx = self.tx.clone();
        let spawned = std::thread::Builder::new().name("fernet-clips-join".into()).spawn(move || {
            // SAFETY: this thread's COM.
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            match super::remux::join(&parts, from, to, &out) {
                Ok(seconds) => {
                    tracing::info!(path = %out.display(), seconds, "fernet: clips: clip saved");
                    let line = format!("Clip guardado: {:.0} s", seconds);
                    note(&[&line, "En Videos\\FERNET (o la carpeta del launcher)"], 4);
                }
                Err(e) => {
                    tracing::warn!(error = %e, "fernet: clips: clip not saved");
                    let _ = std::fs::remove_file(&out);
                    note(&["No se pudo guardar el clip", "El motivo quedo en el registro."], 4);
                }
            }
            release(&joining, &used);
            let _ = tx.send(Msg::Joined);
        });
        if spawned.is_err() {
            release(&self.joining, &used_here);
        }
    }

    /// Deletes segments too old for any clip, but not those a clip being
    /// joined reads.
    fn prune(&mut self) {
        let Some(newest) = self.segments.back().map(|s| s.end) else { return };
        let keep = i64::from(settings().seconds) * 10_000_000 + SEGMENT + 2 * 10_000_000;
        let busy = self.joining.lock().unwrap_or_else(|e| e.into_inner()).clone();
        self.segments.retain(|s| {
            let old = s.end < newest - keep;
            if old && !busy.contains(&s.path) {
                let _ = std::fs::remove_file(&s.path);
                return false;
            }
            true
        });
    }

    fn start_recording(&mut self) {
        if self.recording.is_some() {
            return;
        }
        let Some(d) = self.device.as_ref() else {
            // No frame yet (with the buffer off, none are copied until a
            // recording is asked for): it starts with the first.
            self.record_asked = true;
            return;
        };
        self.record_asked = false;
        let s = settings();
        let _ = std::fs::create_dir_all(&s.folder);
        let path = s.folder.join(format!("FERNET Grabacion {}.mp4", stamp()));
        match make_writer(&path, &d.manager, d.width, d.height, s.mbps, self.audio) {
            Ok(w) => {
                self.recording = Some(w);
                RECORDING.store(true, Ordering::Release);
                RECORDING_SINCE.store(0, Ordering::Release);
                tracing::info!(path = %path.display(), "fernet: clips: recording");
                note(&["Grabando", "View + LB (o Alt + F7) para terminar"], 3);
            }
            Err(e) => {
                RECORDING.store(false, Ordering::Release);
                tracing::warn!(error = %e, "fernet: clips: recording not started");
                note(&["No se pudo empezar a grabar", "El motivo quedo en el registro."], 4);
            }
        }
    }

    /// Stops the recording; `now` finishes it on this thread (on the way out).
    fn stop_recording(&mut self, now_here: bool) {
        RECORDING.store(false, Ordering::Release);
        self.record_asked = false;
        let Some(writer) = self.recording.take() else { return };
        let seconds = writer.start.map_or(0, |s| (writer.last_t - s) / 10_000_000);
        RECORDING_SINCE.store(0, Ordering::Release);
        if now_here {
            // SAFETY: the writer's own call.
            let finished = unsafe { writer.sink.Finalize() };
            match finished {
                Ok(()) => {
                    if let Some(start) = writer.start {
                        recorded(&writer.path, start, writer.last_t + FRAME);
                    }
                }
                Err(e) => tracing::warn!(error = %e, "fernet: clips: recording not finished"),
            }
            return;
        }
        let line = format!("Grabacion guardada ({}:{:02})", seconds / 60, seconds % 60);
        note(&[&line, "En Videos\\FERNET (o la carpeta del launcher)"], 4);
        self.closing.push((writer, Instant::now() + Duration::from_millis(600), false));
    }
}

fn open_device(luid: (u32, i32)) -> windows::core::Result<Device> {
    // SAFETY: plain device creation on the game's adapter and queries of it.
    unsafe {
        let factory: IDXGIFactory4 = CreateDXGIFactory1()?;
        let adapter: IDXGIAdapter = factory.EnumAdapterByLuid(LUID { LowPart: luid.0, HighPart: luid.1 })?;
        let mut device: Option<ID3D11Device> = None;
        let mut context: Option<ID3D11DeviceContext> = None;
        D3D11CreateDevice(
            &adapter,
            D3D_DRIVER_TYPE_UNKNOWN,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
            Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0]),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
        let device = device.ok_or_else(windows::core::Error::empty)?;
        let context = context.ok_or_else(windows::core::Error::empty)?;
        // Media Foundation uses the device from its own threads.
        if let Ok(mt) = device.cast::<ID3D11Multithread>() {
            let _ = mt.SetMultithreadProtected(true);
        }
        let mut token = 0u32;
        let mut manager: Option<IMFDXGIDeviceManager> = None;
        MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
        let manager = manager.ok_or_else(windows::core::Error::empty)?;
        manager.ResetDevice(&device, token)?;
        let mut query: Option<ID3D11Query> = None;
        device.CreateQuery(&D3D11_QUERY_DESC { Query: D3D11_QUERY_EVENT, MiscFlags: 0 }, Some(&mut query))?;
        let query = query.ok_or_else(windows::core::Error::empty)?;
        let event = CreateEventW(None, false, false, None)?;
        Ok(Device {
            context,
            manager,
            luid,
            allocator: None,
            query,
            event,
            staging: None,
            slots: Vec::new(),
            busy: Vec::new(),
            fence: None,
            generation: 0,
            width: 0,
            height: 0,
        })
    }
}

fn make_allocator(manager: &IMFDXGIDeviceManager, width: u32, height: u32) -> windows::core::Result<IMFVideoSampleAllocatorEx> {
    // SAFETY: plain creation and setup of an allocator of ours.
    unsafe {
        let mut raw = std::ptr::null_mut();
        MFCreateVideoSampleAllocatorEx(&IMFVideoSampleAllocatorEx::IID, &mut raw)?;
        let allocator = IMFVideoSampleAllocatorEx::from_raw(raw);
        allocator.SetDirectXManager(manager)?;
        let mut attrs: Option<IMFAttributes> = None;
        MFCreateAttributes(&mut attrs, 2)?;
        let attrs = attrs.ok_or_else(windows::core::Error::empty)?;
        attrs.SetUINT32(&MF_SA_D3D11_BINDFLAGS, (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32)?;
        allocator.InitializeSampleAllocatorEx(4, 24, &attrs, &frame_type(width, height)?)?;
        Ok(allocator)
    }
}

impl Device {
    fn device(&self) -> windows::core::Result<ID3D11Device> {
        // SAFETY: a plain query.
        unsafe { self.context.GetDevice() }
    }

    fn device1(&self) -> windows::core::Result<ID3D11Device1> {
        self.device()?.cast()
    }

    /// Waits for the frames' fence to reach `value` (the shared copy drawn).
    fn wait(&self, value: u64) -> bool {
        let Some(fence) = self.fence.as_ref() else { return false };
        // SAFETY: our fence and event.
        unsafe {
            if fence.GetCompletedValue() >= value {
                return true;
            }
            if fence.SetEventOnCompletion(value, self.event).is_err() {
                return false;
            }
            WaitForSingleObject(self.event, 2000);
            fence.GetCompletedValue() >= value
        }
    }

    /// A sample of the allocator's with `shared` copied into it.
    fn sample_of(&self, shared: &ID3D11Texture2D) -> windows::core::Result<IMFSample> {
        let allocator = self.allocator.as_ref().ok_or_else(windows::core::Error::empty)?;
        // SAFETY: a sample of the allocator's: its buffer is one of our
        // device's textures, written by a copy on our context.
        unsafe {
            let sample = allocator.AllocateSample()?;
            let buffer = sample.GetBufferByIndex(0)?;
            let dxgi: IMFDXGIBuffer = buffer.cast()?;
            let mut raw = std::ptr::null_mut();
            dxgi.GetResource(&ID3D11Texture2D::IID, &mut raw)?;
            let texture = ID3D11Texture2D::from_raw(raw);
            self.context.CopyResource(&texture, shared);
            let _ = buffer.SetCurrentLength(self.width * self.height * 4);
            Ok(sample)
        }
    }

    /// Waits until the copies made so far have run (the shared texture can
    /// be drawn again).
    fn settle(&self) {
        // SAFETY: our query on our context.
        unsafe {
            self.context.End(&self.query);
            self.context.Flush();
            let end = Instant::now() + Duration::from_millis(100);
            loop {
                let mut done = 0u32;
                let _ = self.context.GetData(&self.query, Some((&mut done as *mut u32).cast()), 4, 0);
                if done != 0 || Instant::now() > end {
                    break;
                }
                std::thread::yield_now();
            }
        }
    }

    /// Saves `shared` as a PNG in `folder`.
    fn screenshot(&mut self, shared: &ID3D11Texture2D, folder: &Path) {
        let (width, height) = (self.width, self.height);
        // SAFETY: a staging texture of ours, mapped while read.
        let rows = unsafe {
            (|| -> windows::core::Result<Vec<u8>> {
                if self.staging.is_none() {
                    let desc = D3D11_TEXTURE2D_DESC {
                        Width: width,
                        Height: height,
                        MipLevels: 1,
                        ArraySize: 1,
                        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                        Usage: D3D11_USAGE_STAGING,
                        BindFlags: 0,
                        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                        MiscFlags: 0,
                    };
                    let mut made = None;
                    self.device()?.CreateTexture2D(&desc, None, Some(&mut made))?;
                    self.staging = made;
                }
                let staging = self.staging.as_ref().ok_or_else(windows::core::Error::empty)?;
                self.context.CopyResource(staging, shared);
                let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
                self.context.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
                let mut rows = Vec::with_capacity((width * height * 3) as usize);
                for y in 0..height as usize {
                    let row = std::slice::from_raw_parts(mapped.pData.cast::<u8>().add(y * mapped.RowPitch as usize), width as usize * 4);
                    for px in row.chunks_exact(4) {
                        rows.extend_from_slice(&[px[2], px[1], px[0]]);
                    }
                }
                self.context.Unmap(staging, 0);
                Ok(rows)
            })()
        };
        let rows = match rows {
            Ok(rows) => rows,
            Err(e) => {
                tracing::warn!(error = %e, "fernet: clips: screenshot not taken");
                note(&["No se pudo sacar la captura", "El motivo quedo en el registro."], 3);
                return;
            }
        };
        let _ = std::fs::create_dir_all(folder);
        let path = folder.join(format!("FERNET Captura {}.png", stamp()));
        let _ = std::thread::Builder::new().name("fernet-clips-png".into()).spawn(move || {
            match std::fs::write(&path, png(width, height, &rows)) {
                Ok(()) => {
                    tracing::info!(path = %path.display(), "fernet: clips: screenshot saved");
                    note(&["Captura guardada", "En Videos\\FERNET (o la carpeta del launcher)"], 3);
                }
                Err(e) => {
                    tracing::warn!(error = %e, "fernet: clips: screenshot not saved");
                    note(&["No se pudo guardar la captura", "El motivo quedo en el registro."], 3);
                }
            }
        });
    }
}

/// An 8-bit RGB PNG of `rgb` rows.
fn png(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity(rgb.len() + height as usize);
    for row in rgb.chunks_exact(width as usize * 3) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = Vec::new();
    header.extend(width.to_be_bytes());
    header.extend(height.to_be_bytes());
    header.extend([8, 2, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &header);
    let mut compressed = vec![0u8; zlib_rs::compress_bound(raw.len())];
    let (idat, _) = zlib_rs::compress_slice(&mut compressed, &raw, zlib_rs::DeflateConfig::new(6));
    chunk(&mut out, b"IDAT", idat);
    chunk(&mut out, b"IEND", &[]);
    out
}

fn chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    png.extend((data.len() as u32).to_be_bytes());
    let start = png.len();
    png.extend(kind);
    png.extend(data);
    let mut crc = !0u32;
    for &b in &png[start..] {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
        }
    }
    png.extend((!crc).to_be_bytes());
}

/// Lets the segments of a finished join go.
fn release(joining: &std::sync::Mutex<Vec<PathBuf>>, used: &[PathBuf]) {
    let mut list = joining.lock().unwrap_or_else(|e| e.into_inner());
    for path in used {
        if let Some(i) = list.iter().position(|p| p == path) {
            list.remove(i);
        }
    }
}
