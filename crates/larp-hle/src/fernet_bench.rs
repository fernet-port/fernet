//! FERNET: the performance test (F12). With the player standing still, it
//! changes one graphics option at a time for a few seconds, the way the F10
//! menu does but without saving it, measures the frame time against the
//! settings as they are just before and just after, and gives every option
//! its value back. The log gets one `fernet-bench` line per option and a
//! summary; the top of the picture shows the progress and the best savings.
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use larp_gpu::overlay::{self, Band, Panel, Row, Span, Tone};

use crate::settings::{BenchChange, bench_restore, bench_set};

static RUNNING: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);

/// Each option and the cheaper value tried. Options already at that value
/// are left out.
const PLAN: &[(&str, &str, &str)] = &[
    ("upscaler_mode", "performance", "DLSS en Rendimiento"),
    ("lighting_quality", "low", "Iluminacion baja"),
    ("global_illumination_quality", "low", "Iluminacion global baja"),
    ("volumetrics_quality", "low", "Volumetricos bajos"),
    ("volumetrics_lighting_quality", "low", "Luz volumetrica baja"),
    ("ssro_sample_count", "1", "Muestras reflejos/oclusion 1"),
    ("rt_local_shadows", "low", "Sombras RT locales bajas"),
    ("rt_directional_shadows", "low", "Sombras RT del sol bajas"),
    ("local_shadow_quality", "low", "Sombras locales bajas"),
    ("shadow_soft_shadows", "low", "Sombras suaves bajas"),
    ("directional_screen_space_shadow_quality", "0", "Sombras de pantalla del sol 0"),
    ("shadow_grass_shadows", "low", "Sombras del pasto bajas"),
    ("vrs_enabled", "on", "Sombreado variable (VRS) on"),
    ("async_compute_enabled", "on", "Computo asincrono on"),
    ("particle_quality", "low", "Particulas bajas"),
    ("alpha_transmission", "low", "Luz a traves de hojas baja"),
    ("subsurface_scatter_quality", "low", "Dispersion en piel baja"),
    ("tessellation", "low", "Teselado bajo"),
    ("pom_quality", "low", "Relieve (POM) bajo"),
    ("decal_quality", "low", "Calcomanias bajas"),
    ("tree_quality", "low", "Arboles bajos"),
    ("grass_lod", "0.5", "Distancia del pasto 0.5"),
    ("lod_scale", "0.75", "Distancia de detalle 0.75"),
    ("bvh_quality", "low", "Estructura RT baja"),
    ("timecycle_quality", "low", "Calidad hora del dia baja"),
    ("draw_scale", "60%", "Distancia de dibujado 60%"),
];

const SETTLE: Duration = Duration::from_millis(2500);
const SETTLE_RESET: Duration = Duration::from_millis(4000);
const MEASURE: Duration = Duration::from_millis(5000);

/// F12: starts the test, or stops it (every option gets its value back).
pub fn toggle() {
    if RUNNING.load(Ordering::Acquire) {
        STOP.store(true, Ordering::Release);
        return;
    }
    if RUNNING.swap(true, Ordering::AcqRel) {
        return;
    }
    STOP.store(false, Ordering::Release);
    let spawned = thread::Builder::new().name("fernet-bench".into()).spawn(|| {
        run();
        RUNNING.store(false, Ordering::Release);
    });
    if spawned.is_err() {
        RUNNING.store(false, Ordering::Release);
    }
}

fn row(text: impl Into<String>, tone: Tone) -> Row {
    Row { band: Band::Plain, spans: vec![Span { column: 1, text: text.into(), tone }] }
}

fn show(lines: Vec<Row>) {
    let columns = lines
        .iter()
        .flat_map(|r| r.spans.iter().map(|s| s.column as usize + s.text.chars().count() + 1))
        .max()
        .unwrap_or(30)
        .clamp(30, 64) as u16;
    overlay::show_note(Panel { columns, rows: lines });
}

/// Sleeps `d`, false if the test was stopped meanwhile.
fn wait(d: Duration) -> bool {
    let end = Instant::now() + d;
    while Instant::now() < end {
        if STOP.load(Ordering::Acquire) {
            return false;
        }
        thread::sleep(Duration::from_millis(50));
    }
    true
}

/// Milliseconds a frame over `MEASURE`, and the card's busy share at the
/// end; `None` if stopped.
fn measure() -> Option<(f64, f32)> {
    let p0 = overlay::perf::presents_total();
    let t0 = Instant::now();
    if !wait(MEASURE) {
        return None;
    }
    let frames = overlay::perf::presents_total().saturating_sub(p0).max(1);
    let ms = t0.elapsed().as_secs_f64() * 1000.0 / frames as f64;
    Some((ms, overlay::perf::card_busy().unwrap_or(f32::NAN)))
}

struct BenchResult {
    label: &'static str,
    change: String,
    saved_ms: f64,
    spread_ms: f64,
    base_ms: f64,
}

fn run() {
    println!("fernet-bench   start: quedate quieto; F12 cancela");
    let total = PLAN.len();
    let progress = |i: usize, what: &str| {
        show(vec![
            row("FERNET - prueba de rendimiento", Tone::Heading),
            row(format!("{}/{}  {}", i, total, what), Tone::Value),
            row("Quedate quieto. F12 cancela.", Tone::Dim),
        ])
    };
    progress(0, "midiendo como esta ahora");
    if !wait(SETTLE) {
        return finish(Vec::new(), true);
    }
    let Some((mut base, busy)) = measure() else { return finish(Vec::new(), true) };
    println!("fernet-bench   base {base:.1} ms ({:.1} fps), placa {busy:.0}%", 1000.0 / base);
    let mut results = Vec::new();
    for (i, (key, text, label)) in PLAN.iter().enumerate() {
        let change: BenchChange = match bench_set(key, text) {
            Ok(c) => c,
            Err(why) => {
                println!("fernet-bench   {key} -> {text}: no se prueba ({why})");
                continue;
            }
        };
        progress(i + 1, label);
        let settle = if change.resets { SETTLE_RESET } else { SETTLE };
        let tried = if wait(settle) { measure() } else { None };
        bench_restore(&change);
        let Some((ms, busy)) = tried else { return finish(results, true) };
        if !wait(settle) {
            return finish(results, true);
        }
        let Some((after, _)) = measure() else { return finish(results, true) };
        let base_ms = (base + after) / 2.0;
        let saved = base_ms - ms;
        println!(
            "fernet-bench   {} {} -> {}: {ms:.1} ms contra {base_ms:.1} ms (ahorra {saved:.2} ms, +-{:.2}), placa {busy:.0}%",
            change.key,
            change.from,
            change.to,
            (base - after).abs() / 2.0
        );
        results.push(BenchResult {
            label,
            change: format!("{} {} -> {}", change.key, change.from, change.to),
            saved_ms: saved,
            spread_ms: (base - after).abs() / 2.0,
            base_ms,
        });
        base = after;
    }
    finish(results, false);
}

fn finish(mut results: Vec<BenchResult>, stopped: bool) {
    results.sort_by(|a, b| b.saved_ms.total_cmp(&a.saved_ms));
    println!("fernet-bench   {}: {} opciones medidas", if stopped { "cancelada" } else { "terminada" }, results.len());
    for r in &results {
        let fps = 1000.0 / (r.base_ms - r.saved_ms) - 1000.0 / r.base_ms;
        println!("fernet-bench   resumen {:+.2} ms ({fps:+.1} fps, +-{:.2})  {}", -r.saved_ms, r.spread_ms, r.change);
    }
    let mut lines = vec![row(
        if stopped { "FERNET - prueba cancelada" } else { "FERNET - prueba terminada" },
        Tone::Heading,
    )];
    for r in results.iter().filter(|r| r.saved_ms > r.spread_ms.max(0.2)).take(8) {
        let fps = 1000.0 / (r.base_ms - r.saved_ms) - 1000.0 / r.base_ms;
        lines.push(row(format!("+{fps:.1} fps  {}", r.label), Tone::Value));
    }
    if lines.len() == 1 {
        lines.push(row("Nada ahorro tiempo de forma clara.", Tone::Dim));
    }
    lines.push(row("Todo quedo como estaba. Resultado en el log.", Tone::Dim));
    show(lines);
    // Leave the summary up for a while, unless a new test starts.
    let end = Instant::now() + Duration::from_secs(30);
    while Instant::now() < end && !(RUNNING.load(Ordering::Acquire) && STOP.load(Ordering::Acquire)) {
        thread::sleep(Duration::from_millis(200));
    }
    overlay::hide_note();
}
