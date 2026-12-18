//! FERNET: clips, recordings and screenshots of the game, encoded by the
//! card's own video encoder (the part of the chip ShadowPlay uses, apart
//! from what draws the game).
//!
//! At each present (at most 60 a second), before the layer's panels are
//! drawn over it, the back buffer is copied and drawn, scaled to fit
//! 1920 x 1080, into one of three BGRA textures shared with a D3D11 device
//! of ours on the same card ([`record`]; a copy and one draw: about a tenth
//! of a millisecond of the card). The recorder's thread (`encode`) waits for
//! the copy, copies it into a sample of its own and hands it to Media
//! Foundation's sink writer, which converts and encodes it with the card's
//! H.264 encoder; the game's sound (`audio`: what this process plays, or
//! with `FERNET_CLIPS_AUDIO=todo` everything the PC plays) goes in as AAC.
//!
//! - The replay buffer: the last few seconds always written to short MP4
//!   files in the temporary folder ([`encode`]'s segments). A clip
//!   (View + RB, Alt + F8) joins the last `FERNET_CLIP_SECONDS` of them
//!   into one file (`remux`, no new encoding).
//! - A recording (View + LB, Alt + F7) writes to its own MP4 until it is
//!   stopped. Its file is closed on the way out, and also when the game
//!   crashes ([`on_crash`]): an MP4 left open does not play.
//! - A screenshot (View + Y, Alt + F6): the next frame as a PNG.
//!
//! Everything goes to `FERNET_CLIPS_DIR` (the launcher's choice; Videos\FERNET
//! by default). `FERNET_CLIPS=0` turns the replay buffer off: nothing is
//! copied or encoded until a recording or a screenshot is asked for. If the
//! card has no encoder Media Foundation can use, nothing is recorded (never
//! the processor's encoder) and a note says so.

mod audio;
mod encode;
mod remux;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};

use windows::Win32::Foundation::{GENERIC_ALL, HANDLE, RECT};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use crate::overlay::{self, Band, Panel, Row, Span, Tone};

/// Largest size recorded; larger outputs are scaled down to fit.
const MAX_W: u32 = 1920;
const MAX_H: u32 = 1080;
/// Shared textures: one being drawn, one being copied, one spare.
const SLOTS: usize = 3;
/// At most one frame per this many 100 ns (60 a second, with slack).
const MIN_GAP: i64 = 150_000;

/// Where the sound of the clips comes from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum AudioFrom {
    /// What this process plays (Windows 10 2004 and later; else everything).
    Game,
    /// Everything the default output device plays.
    All,
    /// No sound.
    None,
}

/// The settings the launcher passes, read once.
pub(crate) struct Settings {
    /// The replay buffer is kept (`FERNET_CLIPS`, on by default).
    pub(crate) buffer: bool,
    /// A clip's length in seconds (`FERNET_CLIP_SECONDS`, 10 to 300).
    pub(crate) seconds: u32,
    /// The video's bit rate in megabits a second (`FERNET_CLIP_MBPS`).
    pub(crate) mbps: u32,
    /// Where clips, recordings and screenshots go (`FERNET_CLIPS_DIR`).
    pub(crate) folder: PathBuf,
    /// `FERNET_CLIPS_AUDIO`: `juego`, `todo` or `no`.
    pub(crate) audio: AudioFrom,
}

pub(crate) fn settings() -> &'static Settings {
    static SETTINGS: OnceLock<Settings> = OnceLock::new();
    SETTINGS.get_or_init(|| {
        let var = |name: &str| std::env::var(name).ok().map(|v| v.trim().to_ascii_lowercase()).filter(|v| !v.is_empty());
        let buffer = !matches!(var("FERNET_CLIPS").as_deref(), Some("0" | "off" | "no" | "false"));
        let seconds = var("FERNET_CLIP_SECONDS").and_then(|v| v.parse().ok()).unwrap_or(30u32).clamp(10, 300);
        let mbps = var("FERNET_CLIP_MBPS").and_then(|v| v.parse().ok()).unwrap_or(16u32).clamp(4, 60);
        let audio = match var("FERNET_CLIPS_AUDIO").as_deref() {
            Some("todo" | "all" | "pc") => AudioFrom::All,
            Some("no" | "0" | "off" | "none") => AudioFrom::None,
            _ => AudioFrom::Game,
        };
        let folder = std::env::var_os("FERNET_CLIPS_DIR")
            .map(PathBuf::from)
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(default_folder);
        tracing::info!(
            buffer,
            seconds,
            mbps,
            ?audio,
            folder = %folder.display(),
            "fernet: clips (FERNET_CLIPS, FERNET_CLIP_SECONDS, FERNET_CLIP_MBPS, FERNET_CLIPS_AUDIO, FERNET_CLIPS_DIR)"
        );
        Settings { buffer, seconds, mbps, folder, audio }
    })
}

/// Videos\FERNET of the user.
fn default_folder() -> PathBuf {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Videos, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    // SAFETY: a plain query; the string it returns is freed once read.
    let videos = unsafe {
        SHGetKnownFolderPath(&FOLDERID_Videos, KF_FLAG_DEFAULT, None).ok().and_then(|p| {
            let path = p.to_string().ok().map(PathBuf::from);
            CoTaskMemFree(Some(p.0 as *const _));
            path
        })
    };
    videos
        .or_else(|| std::env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join("Videos")))
        .unwrap_or_else(std::env::temp_dir)
        .join("FERNET")
}

/// The time now, in 100 ns units of the performance counter (the clock the
/// audio packets are stamped with).
pub(crate) fn now() -> i64 {
    use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
    static FREQ: OnceLock<i64> = OnceLock::new();
    let freq = *FREQ.get_or_init(|| {
        let mut f = 0i64;
        // SAFETY: a plain query.
        let _ = unsafe { QueryPerformanceFrequency(&mut f) };
        f.max(1)
    });
    let mut count = 0i64;
    // SAFETY: a plain query.
    let _ = unsafe { QueryPerformanceCounter(&mut count) };
    (i128::from(count) * 10_000_000 / i128::from(freq)) as i64
}

// ── Asks from the input (larp_hle) ──────────────────────────────────────

/// A recording is on (or asked for).
static RECORDING: AtomicBool = AtomicBool::new(false);
/// When the recording started ([`now`]), 0 for none.
static RECORDING_SINCE: AtomicU64 = AtomicU64::new(0);
/// Screenshots asked for and not yet taken.
static SHOTS: AtomicU32 = AtomicU32::new(0);
/// The recorder gave up (no encoder, no device): nothing is copied.
static BROKEN: AtomicBool = AtomicBool::new(false);

/// Saves the last `FERNET_CLIP_SECONDS` as a clip.
pub fn save_clip() {
    if !settings().buffer {
        note(&["Los clips estan apagados", "Prendelos en el launcher: Ajustes > FERNET"], 4);
        return;
    }
    if broken_note() {
        return;
    }
    send(encode::Msg::SaveClip);
}

/// Starts or stops a recording.
pub fn toggle_recording() {
    if broken_note() {
        return;
    }
    let on = !RECORDING.load(Ordering::Acquire);
    RECORDING.store(on, Ordering::Release);
    send(encode::Msg::Record(on));
}

/// Saves the next frame as a PNG.
pub fn screenshot() {
    if broken_note() {
        return;
    }
    // The next present copies its frame; the recorder saves it.
    SHOTS.fetch_add(1, Ordering::AcqRel);
}

/// Seconds the recording has run, if one is on: for the frame counter.
pub fn recording_seconds() -> Option<u32> {
    let since = RECORDING_SINCE.load(Ordering::Acquire);
    (RECORDING.load(Ordering::Acquire) && since != 0).then(|| ((now() - since as i64).max(0) / 10_000_000) as u32)
}

/// Closes a recording on the way out, so that its file ends cleanly. Waits
/// at most `wait`.
pub fn shutdown(wait: std::time::Duration) {
    if !RECORDING.load(Ordering::Acquire) || SENDER.get().is_none() {
        return;
    }
    let (tx, rx) = mpsc::channel();
    send(encode::Msg::Shutdown(tx));
    let _ = rx.recv_timeout(wait);
}

/// The game is dying (an exception nothing handles, an abort): a recording
/// in progress is closed so that its file plays. Waits a few seconds at
/// most, and never for a lock another thread holds.
pub fn on_crash() {
    static ONCE: AtomicBool = AtomicBool::new(false);
    if !RECORDING.load(Ordering::Acquire) || ONCE.swap(true, Ordering::AcqRel) {
        return;
    }
    let Some(sender) = SENDER.get() else { return };
    let Ok(sender) = sender.try_lock() else { return };
    let (tx, rx) = mpsc::channel();
    if sender.send(encode::Msg::Shutdown(tx)).is_ok() {
        drop(sender);
        let _ = rx.recv_timeout(std::time::Duration::from_secs(4));
    }
}

fn broken_note() -> bool {
    if BROKEN.load(Ordering::Acquire) {
        note(&["No se puede grabar en esta PC", "La placa no tiene un codificador de video que Windows pueda usar."], 5);
        return true;
    }
    false
}

static SENDER: OnceLock<Mutex<mpsc::Sender<encode::Msg>>> = OnceLock::new();

/// Hands `msg` to the recorder's thread, starting it the first time.
fn send(msg: encode::Msg) {
    let sender = SENDER.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        encode::start(rx, tx.clone());
        Mutex::new(tx)
    });
    let _ = sender.lock().unwrap_or_else(|e| e.into_inner()).send(msg);
}

/// Whether presents copy their frame: the buffer is on, a recording runs or
/// a screenshot waits.
pub(crate) fn capturing() -> bool {
    !BROKEN.load(Ordering::Relaxed)
        && (settings().buffer || RECORDING.load(Ordering::Relaxed) || SHOTS.load(Ordering::Relaxed) != 0)
}

// ── Notes at the top of the screen ──────────────────────────────────────

/// Shows `lines` (the first as the heading; ASCII only: the overlay's font)
/// at the top for `seconds`, then takes them away unless something else
/// was shown there meanwhile.
pub fn note(lines: &[&str], seconds: u64) {
    let rows: Vec<Row> = lines
        .iter()
        .enumerate()
        .map(|(i, text)| Row {
            band: Band::Plain,
            spans: vec![Span { column: 1, text: (*text).to_string(), tone: if i == 0 { Tone::Heading } else { Tone::Dim } }],
        })
        .collect();
    let columns = lines.iter().map(|l| l.chars().count() + 3).max().unwrap_or(30).clamp(24, 64) as u16;
    overlay::show_note(Panel { columns, rows });
    let shown = overlay::notes_shown();
    let _ = std::thread::Builder::new().name("fernet-clips-note".into()).spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(seconds));
        if overlay::notes_shown() == shown {
            overlay::hide_note();
        }
    });
}

// ── The copy at the present ─────────────────────────────────────────────

const SOURCE: &str = r#"
Texture2D<float4> scene : register(t0);
SamplerState smooth : register(s0);
cbuffer Params : register(b0) {
    float4 size;   // 1 / the target's width and height
};
struct Corner {
    float4 at : SV_Position;
};
Corner corner(uint i : SV_VertexID) {
    Corner c;
    float2 uv = float2(float(i & 1), float(i >> 1)) * 2.0;
    c.at = float4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    return c;
}
float4 shrink(Corner c) : SV_Target {
    float3 rgb = scene.SampleLevel(smooth, c.at.xy * size.xy, 0).rgb;
    return float4(saturate(rgb), 1.0);
}
"#;

/// Views in a ring of ours, one a frame.
const VIEWS: u32 = 16;

struct Pass {
    views: ID3D12DescriptorHeap,
    cpu: usize,
    gpu: u64,
    step: u32,
    next: u32,
    root: ID3D12RootSignature,
    pipeline: ID3D12PipelineState,
}

/// A shared texture and whether the recorder still reads it.
struct Slot {
    texture: ID3D12Resource,
    busy: Arc<AtomicBool>,
}

struct Side {
    pass: Pass,
    fence: ID3D12Fence,
    signalled: u64,
    generation: u32,
    /// The back buffer's copy: typeless format, width, height.
    scratch: Option<(i32, u32, u32, ID3D12Resource)>,
    slots: Vec<Slot>,
    size: (u32, u32),
    /// Drawn into the open list, not yet sent: slot and time.
    pending: Option<(usize, i64)>,
    last: i64,
    warned: bool,
}

// SAFETY: D3D12 objects are free-threaded; the side is used under its lock.
unsafe impl Send for Side {}

static SIDE: Mutex<Option<Side>> = Mutex::new(None);

/// The typeless format of the back buffer's family and the view to read it
/// with, for the formats a copy is made of.
fn readable(format: DXGI_FORMAT) -> Option<(DXGI_FORMAT, DXGI_FORMAT)> {
    Some(match format {
        DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_R8G8B8A8_UNORM_SRGB | DXGI_FORMAT_R8G8B8A8_TYPELESS => {
            (DXGI_FORMAT_R8G8B8A8_TYPELESS, DXGI_FORMAT_R8G8B8A8_UNORM)
        }
        DXGI_FORMAT_B8G8R8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB | DXGI_FORMAT_B8G8R8A8_TYPELESS => {
            (DXGI_FORMAT_B8G8R8A8_TYPELESS, DXGI_FORMAT_B8G8R8A8_UNORM)
        }
        DXGI_FORMAT_R10G10B10A2_UNORM | DXGI_FORMAT_R10G10B10A2_TYPELESS => {
            (DXGI_FORMAT_R10G10B10A2_TYPELESS, DXGI_FORMAT_R10G10B10A2_UNORM)
        }
        DXGI_FORMAT_R16G16B16A16_FLOAT | DXGI_FORMAT_R16G16B16A16_TYPELESS => {
            (DXGI_FORMAT_R16G16B16A16_TYPELESS, DXGI_FORMAT_R16G16B16A16_FLOAT)
        }
        _ => return None,
    })
}

/// The recorded size of a `width` x `height` output: scaled down to fit
/// 1920 x 1080, even.
fn fit(width: u32, height: u32) -> (u32, u32) {
    let scale = (MAX_W as f64 / f64::from(width.max(1))).min(MAX_H as f64 / f64::from(height.max(1))).min(1.0);
    let even = |v: f64| ((v as u32) & !1).max(2);
    (even(f64::from(width) * scale), even(f64::from(height) * scale))
}

impl Pass {
    fn new(device: &ID3D12Device) -> windows::core::Result<Pass> {
        use windows::core::s;
        let kind = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
        let range = D3D12_DESCRIPTOR_RANGE {
            RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
            NumDescriptors: 1,
            BaseShaderRegister: 0,
            RegisterSpace: 0,
            OffsetInDescriptorsFromTableStart: D3D12_DESCRIPTOR_RANGE_OFFSET_APPEND,
        };
        let params = [
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE { NumDescriptorRanges: 1, pDescriptorRanges: &range },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
            },
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: 0, RegisterSpace: 0, Num32BitValues: 4 },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
            },
        ];
        let sampler = D3D12_STATIC_SAMPLER_DESC {
            Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            ComparisonFunc: D3D12_COMPARISON_FUNC_NEVER,
            MaxLOD: f32::MAX,
            ShaderRegister: 0,
            RegisterSpace: 0,
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
            ..Default::default()
        };
        let desc = D3D12_ROOT_SIGNATURE_DESC {
            NumParameters: params.len() as u32,
            pParameters: params.as_ptr(),
            NumStaticSamplers: 1,
            pStaticSamplers: &sampler,
            Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
        };
        let vs = crate::host::compile(SOURCE, s!("corner"), s!("vs_5_1"))?;
        let ps = crate::host::compile(SOURCE, s!("shrink"), s!("ps_5_1"))?;
        let code = |bytes: &[u8]| D3D12_SHADER_BYTECODE { pShaderBytecode: bytes.as_ptr().cast(), BytecodeLength: bytes.len() };
        // SAFETY: the descriptions point at live data through the calls; the
        // blob's bytes are used before it is dropped.
        unsafe {
            let mut blob: Option<windows::Win32::Graphics::Direct3D::ID3DBlob> = None;
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)?;
            let blob = blob.ok_or_else(windows::core::Error::empty)?;
            let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
            let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes)?;
            let mut blending = D3D12_BLEND_DESC::default();
            blending.RenderTarget[0].RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8;
            let mut targets = [DXGI_FORMAT_UNKNOWN; 8];
            targets[0] = DXGI_FORMAT_B8G8R8A8_UNORM;
            let state = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&root),
                VS: code(&vs[..]),
                PS: code(&ps[..]),
                BlendState: blending,
                SampleMask: u32::MAX,
                RasterizerState: D3D12_RASTERIZER_DESC {
                    FillMode: D3D12_FILL_MODE_SOLID,
                    CullMode: D3D12_CULL_MODE_NONE,
                    DepthClipEnable: true.into(),
                    ..Default::default()
                },
                PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                NumRenderTargets: 1,
                RTVFormats: targets,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                ..Default::default()
            };
            let pipeline: ID3D12PipelineState = device.CreateGraphicsPipelineState(&state)?;
            let views: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: kind,
                NumDescriptors: VIEWS,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })?;
            Ok(Pass {
                cpu: views.GetCPUDescriptorHandleForHeapStart().ptr,
                gpu: views.GetGPUDescriptorHandleForHeapStart().ptr,
                step: device.GetDescriptorHandleIncrementSize(kind),
                views,
                next: 0,
                root,
                pipeline,
            })
        }
    }
}

fn texture(
    device: &ID3D12Device,
    format: DXGI_FORMAT,
    width: u32,
    height: u32,
    shared: bool,
) -> windows::core::Result<ID3D12Resource> {
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: u64::from(width),
        Height: height,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
        Flags: if shared { D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET } else { D3D12_RESOURCE_FLAG_NONE },
        ..Default::default()
    };
    let (flags, state) = if shared {
        (D3D12_HEAP_FLAG_SHARED, D3D12_RESOURCE_STATE_COMMON)
    } else {
        (D3D12_HEAP_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST)
    };
    let mut out: Option<ID3D12Resource> = None;
    // SAFETY: plain resource creation with live descriptions.
    unsafe { device.CreateCommittedResource(&heap, flags, &desc, state, None, &mut out)? };
    out.ok_or_else(windows::core::Error::empty)
}

fn transition(resource: &ID3D12Resource, before: D3D12_RESOURCE_STATES, after: D3D12_RESOURCE_STATES) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                // SAFETY: a borrowed pointer the barrier never releases.
                pResource: unsafe { std::mem::transmute_copy(resource) },
                Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                StateBefore: before,
                StateAfter: after,
            }),
        },
    }
}

fn give_up(why: &str, error: impl std::fmt::Display) {
    if !BROKEN.swap(true, Ordering::AcqRel) {
        tracing::warn!(%error, "fernet: clips off: {why}");
    }
}

/// Makes the shared textures for `size` and tells the recorder.
fn share(side: &mut Side, device: &ID3D12Device, size: (u32, u32)) -> windows::core::Result<Vec<ID3D12Resource>> {
    let mut slots = Vec::with_capacity(SLOTS);
    let mut handles = Vec::with_capacity(SLOTS);
    for _ in 0..SLOTS {
        let texture = texture(device, DXGI_FORMAT_B8G8R8A8_UNORM, size.0, size.1, true)?;
        // SAFETY: a shared resource of ours; the recorder closes the handle.
        let handle: HANDLE = unsafe { device.CreateSharedHandle(&texture, None, GENERIC_ALL.0, None)? };
        handles.push(encode::Handle(handle));
        slots.push(Slot { texture, busy: Arc::new(AtomicBool::new(false)) });
    }
    let old = std::mem::replace(&mut side.slots, slots);
    side.generation += 1;
    side.size = size;
    // SAFETY: a plain query.
    let luid = unsafe { device.GetAdapterLuid() };
    send(encode::Msg::Resize(encode::Resize {
        generation: side.generation,
        width: size.0,
        height: size.1,
        handles,
        busy: side.slots.iter().map(|s| s.busy.clone()).collect(),
        fence: encode::Com(side.fence.clone()),
        luid: (luid.LowPart, luid.HighPart),
    }));
    tracing::info!(width = size.0, height = size.1, "fernet: clips: frames shared with the encoder");
    Ok(old.into_iter().map(|s| s.texture).collect())
}

/// Records the copy of the frame in `back` (a copy source on entry and on
/// return; `width` x `height` of `format`) into a free shared texture.
/// Returns what the list must keep until it has run.
pub(crate) fn record(
    host: &crate::host::Host,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
    format: DXGI_FORMAT,
    width: u32,
    height: u32,
) -> Option<Vec<ID3D12Resource>> {
    let t = now();
    let mut guard = SIDE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(side) = guard.as_ref()
        && (t - side.last < MIN_GAP || side.pending.is_some())
    {
        return None;
    }
    let device = &host.device;
    if guard.is_none() {
        let made = Pass::new(device).and_then(|pass| {
            // SAFETY: plain fence creation.
            let fence: ID3D12Fence = unsafe { device.CreateFence(0, D3D12_FENCE_FLAG_NONE)? };
            Ok(Side {
                pass,
                fence,
                signalled: 0,
                generation: 0,
                scratch: None,
                slots: Vec::new(),
                size: (0, 0),
                pending: None,
                last: 0,
                warned: false,
            })
        });
        match made {
            Ok(side) => *guard = Some(side),
            Err(e) => {
                give_up("the copy pass could not be made", e);
                return None;
            }
        }
    }
    let side = guard.as_mut()?;
    let Some((typeless, view_format)) = readable(format) else {
        if !side.warned {
            side.warned = true;
            tracing::warn!(format = format.0, "fernet: clips: this back buffer format is not recorded");
        }
        return None;
    };
    let mut kept = Vec::new();
    let size = fit(width, height);
    if side.size != size || side.slots.is_empty() {
        match share(side, device, size) {
            Ok(old) => kept.extend(old),
            Err(e) => {
                give_up("the shared textures could not be made", e);
                return None;
            }
        }
    }
    if !side.scratch.as_ref().is_some_and(|s| (s.0, s.1, s.2) == (typeless.0, width, height)) {
        match texture(device, typeless, width, height, false) {
            Ok(made) => {
                if let Some(old) = side.scratch.replace((typeless.0, width, height, made)) {
                    kept.push(old.3);
                }
            }
            Err(e) => {
                tracing::warn!(error = %e, "fernet: clips: no copy of the frame this time");
                return None;
            }
        }
    }
    let slot = side.slots.iter().position(|s| !s.busy.load(Ordering::Acquire))?;
    let scratch = side.scratch.as_ref()?.3.clone();
    let target = side.slots[slot].texture.clone();
    let pass = &mut side.pass;
    let index = pass.next % VIEWS;
    pass.next = pass.next.wrapping_add(1);
    let view = D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: view_format,
        ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
            Texture2D: D3D12_TEX2D_SRV { MostDetailedMip: 0, MipLevels: 1, ..Default::default() },
        },
    };
    let cpu = D3D12_CPU_DESCRIPTOR_HANDLE { ptr: pass.cpu + (index * pass.step) as usize };
    let gpu = D3D12_GPU_DESCRIPTOR_HANDLE { ptr: pass.gpu + u64::from(index * pass.step) };
    let rtv = host.rtv(0, Some(&target), None);
    let constants: [f32; 4] = [1.0 / size.0 as f32, 1.0 / size.1 as f32, 0.0, 0.0];
    let read = D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE;
    // SAFETY: an open list; `back` is a copy source on entry and return;
    // the scratch copy rests as a copy destination and the shared textures
    // in the common state; the caller keeps what is returned until the
    // list has run.
    unsafe {
        list.CopyResource(&scratch, back);
        list.ResourceBarrier(&[
            transition(&scratch, D3D12_RESOURCE_STATE_COPY_DEST, read),
            transition(&target, D3D12_RESOURCE_STATE_COMMON, D3D12_RESOURCE_STATE_RENDER_TARGET),
        ]);
        device.CreateShaderResourceView(&scratch, Some(&view), cpu);
        list.SetDescriptorHeaps(&[Some(pass.views.clone())]);
        list.SetGraphicsRootSignature(&pass.root);
        list.SetPipelineState(&pass.pipeline);
        list.SetGraphicsRootDescriptorTable(0, gpu);
        list.SetGraphicsRoot32BitConstants(1, constants.len() as u32, constants.as_ptr().cast(), 0);
        list.OMSetRenderTargets(1, Some(&rtv), false, None);
        list.RSSetViewports(&[D3D12_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: size.0 as f32,
            Height: size.1 as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        }]);
        list.RSSetScissorRects(&[RECT { left: 0, top: 0, right: size.0 as i32, bottom: size.1 as i32 }]);
        list.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY(4));
        list.DrawInstanced(3, 1, 0, 0);
        list.ResourceBarrier(&[
            transition(&target, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_COMMON),
            transition(&scratch, read, D3D12_RESOURCE_STATE_COPY_DEST),
        ]);
    }
    side.slots[slot].busy.store(true, Ordering::Release);
    side.pending = Some((slot, t));
    side.last = t;
    kept.push(scratch);
    kept.push(target);
    Some(kept)
}

/// After the present's list went to the graphics queue: a fence value
/// behind it, and the frame to the recorder.
pub(crate) fn sent(queue: &ID3D12CommandQueue) {
    let mut guard = SIDE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(side) = guard.as_mut() else { return };
    let Some((slot, t)) = side.pending.take() else { return };
    let value = side.signalled + 1;
    // SAFETY: our fence on the queue the list went to.
    if let Err(e) = unsafe { queue.Signal(&side.fence, value) } {
        tracing::warn!(error = %e, "fernet: clips: frame not signalled");
        side.slots[slot].busy.store(false, Ordering::Release);
        return;
    }
    side.signalled = value;
    let taken = SHOTS.swap(0, Ordering::AcqRel);
    send(encode::Msg::Frame { generation: side.generation, slot, value, t, shot: taken != 0 });
}
