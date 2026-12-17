//! FERNET: the panels over a frosted copy of the game ("glass").
//!
//! In place of copying a panel's picture straight into the back buffer, the
//! part of the frame under it (and a margin around it) is copied into a
//! scratch texture of ours, and one draw lays the panel over the back
//! buffer: a blur of that copy, darkened and tinted with the theme's base
//! colour, shows where the panel's picture is see-through (its alpha), the
//! picture's own colours elsewhere, inside a rectangle with rounded corners
//! and a thin light edge. Only eight-bit SDR back buffers take this path;
//! the others (HDR, ten-bit, float) keep the plain copy.
//!
//! `FERNET_OVERLAY_GLASS=0`, or a file `overlay-sin-glass.txt` next to the
//! executable, turns it off. If the pipeline cannot be made,
//! the plain copy is used.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

const SOURCE: &str = r#"
Texture2D<float4> scene : register(t0);
Texture2D<float4> panel : register(t1);
SamplerState smooth : register(s0);
cbuffer Params : register(b0) {
    float4 rect;   // the panel in the back buffer: x, y, width, height
    float4 src;    // the scene copy: where it starts in the back buffer, and its copied size
    float4 tint;   // the theme's base colour, and how much of it
    float4 look;   // corner radius, blur reach, edge strength, highlight
    float4 tex;    // the scene texture's whole size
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
float rounded(float2 p, float2 half_size, float r) {
    float2 q = abs(p) - half_size + r;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}
float4 glass(Corner c) : SV_Target {
    float2 pos = c.at.xy;
    float2 local = pos - rect.xy;
    float2 half_size = rect.zw * 0.5;
    float d = rounded(local - half_size, half_size, look.x);
    if (d > 0.5) {
        discard;
    }
    float inside = saturate(0.5 - d);

    // In the copy's pixels, kept inside what was copied.
    float2 at = pos - src.xy;
    float2 lo = float2(0.5, 0.5);
    float2 hi = src.zw - 0.5;
    // A 7 x 7 Gaussian of filtered taps over `reach` pixels each way.
    float step = look.y / 3.0;
    float3 acc = 0.0;
    float total = 0.0;
    [unroll] for (int j = -3; j <= 3; j++) {
        [unroll] for (int i = -3; i <= 3; i++) {
            float w = exp(-float(i * i + j * j) * 0.5 / 2.25);
            acc += scene.SampleLevel(smooth, clamp(at + float2(i, j) * step, lo, hi) / tex.xy, 0).rgb * w;
            total += w;
        }
    }
    acc /= total;
    float3 frosted = lerp(acc, tint.rgb, tint.a);
    // A soft light from the top edge, as on glass.
    frosted += look.w * (1.0 - saturate(local.y / 48.0));

    float4 own = panel.Load(int3(int2(local), 0));
    float3 colour = lerp(frosted, own.rgb, own.a);
    // A thin light edge just inside the rounded rectangle.
    float edge = saturate(1.0 - abs(d + 1.0)) * look.z;
    colour = lerp(colour, float3(1.0, 1.0, 1.0), edge);
    return float4(colour, inside);
}
"#;

/// Views in a ring of ours: two a draw (the scene copy and the panel).
const VIEWS: u32 = 64;
/// Pixels of the frame copied around a panel, for the blur to reach.
const MARGIN: u32 = 40;

struct Pass {
    views: ID3D12DescriptorHeap,
    cpu: usize,
    gpu: u64,
    step: u32,
    next: AtomicU32,
    root: ID3D12RootSignature,
    made: Mutex<Vec<(i32, Option<ID3D12PipelineState>)>>,
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Pass {}
// SAFETY: as above.
unsafe impl Sync for Pass {}

/// Whether glass is asked for: on unless `FERNET_OVERLAY_GLASS` is `0` or
/// `off`, or a file `overlay-sin-glass.txt` sits next to the executable.
pub(super) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let by_env = std::env::var("FERNET_OVERLAY_GLASS")
            .map(|v| !matches!(v.trim(), "0") && !v.trim().eq_ignore_ascii_case("off"))
            .unwrap_or(true);
        let by_file = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join("overlay-sin-glass.txt")))
            .is_some_and(|file| file.exists());
        let on = by_env && !by_file;
        tracing::info!(on, "fernet: overlay glass (FERNET_OVERLAY_GLASS)");
        on
    })
}

/// Whether a back buffer of `format` takes the glass path.
pub(super) fn usable(format: DXGI_FORMAT, hdr: bool) -> bool {
    enabled()
        && !hdr
        && matches!(format, DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM)
        && crate::host::host().is_some_and(|h| pass(&h.device).is_some())
}

fn pass(device: &ID3D12Device) -> Option<&'static Pass> {
    static PASS: OnceLock<Option<Pass>> = OnceLock::new();
    PASS.get_or_init(|| match Pass::new(device) {
        Ok(pass) => Some(pass),
        Err(e) => {
            tracing::warn!(error = %e, "fernet: overlay glass unavailable, panels are copied as before");
            None
        }
    })
    .as_ref()
}

impl Pass {
    fn new(device: &ID3D12Device) -> windows::core::Result<Pass> {
        let kind = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
        let range = D3D12_DESCRIPTOR_RANGE {
            RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
            NumDescriptors: 2,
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
                    Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: 0, RegisterSpace: 0, Num32BitValues: 20 },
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
        // SAFETY: the description points at live data; the blob's bytes are
        // used before it is dropped; plain object creation and queries.
        unsafe {
            let mut blob: Option<windows::Win32::Graphics::Direct3D::ID3DBlob> = None;
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)?;
            let blob = blob.ok_or_else(windows::core::Error::empty)?;
            let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
            let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes)?;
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
                next: AtomicU32::new(0),
                root,
                made: Mutex::default(),
            })
        }
    }

    fn pipeline(&self, device: &ID3D12Device, format: DXGI_FORMAT) -> Option<ID3D12PipelineState> {
        let mut made = self.made.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, pipeline)) = made.iter().find(|m| m.0 == format.0) {
            return pipeline.clone();
        }
        let pipeline = match self.make(device, format) {
            Ok(pipeline) => Some(pipeline),
            Err(e) => {
                tracing::warn!(error = %e, format = format.0, "fernet: overlay glass pipeline not made, panels are copied");
                None
            }
        };
        made.push((format.0, pipeline.clone()));
        pipeline
    }

    fn make(&self, device: &ID3D12Device, format: DXGI_FORMAT) -> windows::core::Result<ID3D12PipelineState> {
        use windows::core::s;
        let vs = crate::host::compile(SOURCE, s!("corner"), s!("vs_5_1"))?;
        let ps = crate::host::compile(SOURCE, s!("glass"), s!("ps_5_1"))?;
        let code = |bytes: &[u8]| D3D12_SHADER_BYTECODE { pShaderBytecode: bytes.as_ptr().cast(), BytecodeLength: bytes.len() };
        let mut blending = D3D12_BLEND_DESC::default();
        blending.RenderTarget[0] = D3D12_RENDER_TARGET_BLEND_DESC {
            BlendEnable: true.into(),
            SrcBlend: D3D12_BLEND_SRC_ALPHA,
            DestBlend: D3D12_BLEND_INV_SRC_ALPHA,
            BlendOp: D3D12_BLEND_OP_ADD,
            SrcBlendAlpha: D3D12_BLEND_ZERO,
            DestBlendAlpha: D3D12_BLEND_ONE,
            BlendOpAlpha: D3D12_BLEND_OP_ADD,
            LogicOp: D3D12_LOGIC_OP_NOOP,
            RenderTargetWriteMask: D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8,
            ..Default::default()
        };
        let mut targets = [DXGI_FORMAT_UNKNOWN; 8];
        targets[0] = format;
        // SAFETY: the description points at live data through the call.
        unsafe {
            let desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&self.root),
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
            device.CreateGraphicsPipelineState(&desc)
        }
    }
}

/// Our textures of one size and format, kept between presents: the scene
/// copy and the panel. At rest (between lists) both are copy destinations.
struct Scratch {
    format: i32,
    scene: (u32, u32, ID3D12Resource),
    panel: (u32, u32, ID3D12Resource),
}

/// One per place (the four of `super::PLACES`).
static SCRATCH: [Mutex<Option<Scratch>>; 4] = [const { Mutex::new(None) }; 4];

fn texture(device: &ID3D12Device, format: DXGI_FORMAT, width: u32, height: u32) -> Option<ID3D12Resource> {
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: u64::from(width.max(1)),
        Height: height.max(1),
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
        Flags: D3D12_RESOURCE_FLAG_NONE,
        ..Default::default()
    };
    let mut out: Option<ID3D12Resource> = None;
    // SAFETY: plain resource creation with live descriptions.
    let made = unsafe {
        device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut out)
    };
    if let Err(e) = made {
        tracing::warn!(error = %e, width, height, "fernet: overlay glass texture not made");
        return None;
    }
    out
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

/// Records the glass draw of the panel in `buffer` (laid out by
/// `footprint`, of the back buffer's format, with alpha) at `x`, `y` of
/// `back` (`width` x `height`, a copy destination before and after).
/// Returns the resources the list uses, for the caller to keep until it has
/// run; `None` if nothing was recorded (the caller then copies as before).
#[allow(clippy::too_many_arguments)]
pub(super) fn record(
    host: &crate::host::Host,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
    width: u32,
    height: u32,
    slot: usize,
    buffer: &ID3D12Resource,
    footprint: &D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
    x: u32,
    y: u32,
) -> Option<Vec<ID3D12Resource>> {
    let device = &host.device;
    let pass = pass(device)?;
    let format = footprint.Footprint.Format;
    let pipeline = pass.pipeline(device, format)?;
    let (pw, ph) = (footprint.Footprint.Width, footprint.Footprint.Height);
    // The frame around the panel, clamped to the back buffer.
    let (sx0, sy0) = (x.saturating_sub(MARGIN), y.saturating_sub(MARGIN));
    let (sx1, sy1) = ((x + pw + MARGIN).min(width), (y + ph + MARGIN).min(height));
    if sx1 <= sx0 || sy1 <= sy0 {
        return None;
    }
    let (sw, sh) = (sx1 - sx0, sy1 - sy0);

    let mut cache = SCRATCH.get(slot)?.lock().unwrap_or_else(|e| e.into_inner());
    let mut kept = Vec::new();
    let fits = cache.as_ref().is_some_and(|s| {
        s.format == format.0 && s.scene.0 >= sw && s.scene.1 >= sh && (s.panel.0, s.panel.1) == (pw, ph)
    });
    if !fits {
        if let Some(old) = cache.take() {
            // Lists recorded before may still read them.
            kept.push(old.scene.2);
            kept.push(old.panel.2);
        }
        let (gw, gh) = (sw.next_multiple_of(64), sh.next_multiple_of(64));
        let scene = texture(device, format, gw, gh)?;
        let panel = texture(device, format, pw, ph)?;
        *cache = Some(Scratch { format: format.0, scene: (gw, gh, scene), panel: (pw, ph, panel) });
    }
    let scratch = cache.as_ref()?;
    let (scene, panel) = (&scratch.scene.2, &scratch.panel.2);
    kept.push(scene.clone());
    kept.push(panel.clone());

    let views = (pass.next.fetch_add(1, Ordering::Relaxed) % (VIEWS / 2)) * 2;
    let view = D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: format,
        ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
            Texture2D: D3D12_TEX2D_SRV { MostDetailedMip: 0, MipLevels: 1, ..Default::default() },
        },
    };
    let cpu = |n: u32| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: pass.cpu + ((views + n) * pass.step) as usize };
    let gpu = D3D12_GPU_DESCRIPTOR_HANDLE { ptr: pass.gpu + u64::from(views * pass.step) };
    let target = host.rtv(0, Some(back), None);

    let p = super::palette();
    let f = |v: u8| f32::from(v) / 255.0;
    let scale = (height as f32 / 1080.0).max(0.75);
    let constants: [f32; 20] = [
        x as f32, y as f32, pw as f32, ph as f32,
        sx0 as f32, sy0 as f32, sw as f32, sh as f32,
        f(p.bg[0]), f(p.bg[1]), f(p.bg[2]), 0.62,
        (12.0 * scale).round(), 22.0 * scale, 0.16, 0.035,
        scratch.scene.0 as f32, scratch.scene.1 as f32, 0.0, 0.0,
    ];

    let from_back = D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: borrowed pointers the locations never release.
        pResource: unsafe { std::mem::transmute_copy(back) },
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
    };
    let to_scene = D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: as above.
        pResource: unsafe { std::mem::transmute_copy(scene) },
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
    };
    let from_buffer = D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: as above.
        pResource: unsafe { std::mem::transmute_copy(buffer) },
        Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: *footprint },
    };
    let to_panel = D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: as above.
        pResource: unsafe { std::mem::transmute_copy(panel) },
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
    };
    let region = D3D12_BOX { left: sx0, top: sy0, front: 0, right: sx1, bottom: sy1, back: 1 };
    let read = D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE;

    // SAFETY: an open list of ours; `back` is a copy destination on entry;
    // our textures are copy destinations at rest; the views are written
    // into a slot of our ring; the caller keeps what we return alive until
    // the list has run.
    unsafe {
        list.ResourceBarrier(&[transition(back, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
        list.CopyTextureRegion(&to_scene, 0, 0, 0, &from_back, Some(&region));
        list.CopyTextureRegion(&to_panel, 0, 0, 0, &from_buffer, None);
        list.ResourceBarrier(&[
            transition(back, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_RENDER_TARGET),
            transition(scene, D3D12_RESOURCE_STATE_COPY_DEST, read),
            transition(panel, D3D12_RESOURCE_STATE_COPY_DEST, read),
        ]);
        device.CreateShaderResourceView(scene, Some(&view), cpu(0));
        device.CreateShaderResourceView(panel, Some(&view), cpu(1));
        list.SetDescriptorHeaps(&[Some(pass.views.clone())]);
        list.SetGraphicsRootSignature(&pass.root);
        list.SetPipelineState(&pipeline);
        list.SetGraphicsRootDescriptorTable(0, gpu);
        list.SetGraphicsRoot32BitConstants(1, constants.len() as u32, constants.as_ptr().cast(), 0);
        list.OMSetRenderTargets(1, Some(&target), false, None);
        list.RSSetViewports(&[D3D12_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: width as f32,
            Height: height as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        }]);
        list.RSSetScissorRects(&[RECT { left: x as i32, top: y as i32, right: (x + pw) as i32, bottom: (y + ph) as i32 }]);
        list.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY(4));
        list.DrawInstanced(3, 1, 0, 0);
        list.ResourceBarrier(&[
            transition(back, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_COPY_DEST),
            transition(scene, read, D3D12_RESOURCE_STATE_COPY_DEST),
            transition(panel, read, D3D12_RESOURCE_STATE_COPY_DEST),
        ]);
    }
    Some(kept)
}
