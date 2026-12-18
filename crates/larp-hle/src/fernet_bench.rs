//! FERNET: the performance test (F12). With the player standing still, it
//! changes one graphics option at a time for a few seconds, the way the F10
//! menu does but without saving it, measures the frame time against the
//! settings as they are just before and just after, and gives every option
//! its value back. The log gets one `fernet-bench` line per option and a
//! summary; the top of the picture shows the progress and the best savings.
//! Then the player picks which of the clear savings to keep (arrows, Space,
//! Enter, Esc; on a pad A, X, B): those are saved to settings.ini and given
//! to the title the way the F10 menu does it.
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use larp_gpu::overlay::{self, Band, Panel, Row, Span, Tone};

use crate::settings::{BenchChange, bench_apply, bench_restore, bench_set};

static RUNNING: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);
/// The list of savings to keep is up, and takes the keys.
static CHOOSING: AtomicBool = AtomicBool::new(false);
/// Presses on the list not yet read (`PICK_*`).
static ACTIONS: AtomicU32 = AtomicU32::new(0);

pub const PICK_UP: u32 = 1;
pub const PICK_DOWN: u32 = 2;
pub const PICK_TOGGLE: u32 = 4;
pub const PICK_APPLY: u32 = 8;
pub const PICK_DISCARD: u32 = 16;

/// FERNET: on a PC where the test never ran (no `fernet-f12.json` beside
/// settings.ini), a note after three minutes of play suggests it, once.
pub fn suggest_first_time() {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if ONCE.swap(true, Ordering::AcqRel) {
        return;
    }
    let _ = thread::Builder::new().name("fernet-bench-hint".into()).spawn(|| {
        let start = Instant::now();
        // Three minutes of frames (the world, not the menus at the start).
        while overlay::perf::presents_total() < 5_400 || start.elapsed() < Duration::from_secs(180) {
            thread::sleep(Duration::from_secs(5));
        }
        let Some((ini, _)) = crate::settings::file_view() else { return };
        let tested = ini.parent().is_some_and(|dir| dir.join("fernet-f12.json").exists());
        if tested || RUNNING.load(Ordering::Acquire) {
            return;
        }
        println!("fernet-bench   primera vez en esta PC: se sugiere la prueba F12");
        larp_gpu::fernet_clips::note(
            &[
                "Primera vez con FERNET en esta PC",
                "Quedate quieto en una calle y apreta F12",
                "(o View + X): ajusta los graficos a tu placa.",
            ],
            12,
        );
    });
}

/// FERNET: with a player of their own chosen in the launcher, a note once
/// the game draws says whose game it is (each player has their own saves).
pub fn announce_player() {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if ONCE.swap(true, Ordering::AcqRel) {
        return;
    }
    let saves = crate::runtime::title().saves();
    match crate::runtime::player() {
        Some(slug) => tracing::info!(player = slug, saves = %saves.display(), "fernet: player with saves of their own (FERNET_JUGADOR)"),
        None => return,
    }
    let name = ascii(&crate::runtime::player_name().unwrap_or_else(|| "otro jugador".into()));
    let _ = thread::Builder::new().name("fernet-player-note".into()).spawn(move || {
        // Once the game draws (its first screens), for a while.
        let start = Instant::now();
        while overlay::perf::presents_total() < 300 && start.elapsed() < Duration::from_secs(120) {
            thread::sleep(Duration::from_millis(500));
        }
        let line = format!("Partida de {name}");
        larp_gpu::fernet_clips::note(&[&line, "Cada jugador tiene su propia partida guardada."], 8);
    });
}

/// `text` in the overlay's font (ASCII): accents dropped, the rest as `?`.
fn ascii(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'Á' | 'À' | 'Ä' | 'Â' => 'A',
            'É' | 'È' | 'Ë' | 'Ê' => 'E',
            'Í' | 'Ì' | 'Ï' | 'Î' => 'I',
            'Ó' | 'Ò' | 'Ö' | 'Ô' => 'O',
            'Ú' | 'Ù' | 'Ü' | 'Û' => 'U',
            'ñ' => 'n',
            'Ñ' => 'N',
            c if c.is_ascii() && !c.is_ascii_control() => c,
            _ => '?',
        })
        .collect()
}

/// Whether the performance test (or its list) is under way.
pub fn running() -> bool {
    RUNNING.load(Ordering::Acquire)
}

/// Whether the list of savings is up; it takes every key and button then.
pub fn choosing() -> bool {
    CHOOSING.load(Ordering::Acquire)
}

/// Presses on the list (`PICK_*`), from the input hooks.
pub fn choice_input(act: u32) {
    if act != 0 && choosing() {
        ACTIONS.fetch_or(act, Ordering::AcqRel);
    }
}

/// Whether a measurement can be trusted: the card was the limit (busy) while
/// the option was changed, or its share is unknown.
fn card_bound(busy: f32) -> bool {
    busy.is_nan() || busy >= 70.0
}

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
    key: &'static str,
    to: &'static str,
    change: String,
    saved_ms: f64,
    spread_ms: f64,
    base_ms: f64,
    busy: f32,
}

impl BenchResult {
    fn fps(&self) -> f64 {
        1000.0 / (self.base_ms - self.saved_ms) - 1000.0 / self.base_ms
    }

    /// A saving larger than what the frame time moves by itself, measured
    /// with the card as the limit.
    fn clear(&self) -> bool {
        self.saved_ms > self.spread_ms.max(0.2) && card_bound(self.busy)
    }
}

fn run() {
    println!("fernet-bench   start: quedate quieto; F12 cancela");
    // The 30 fps guard's lower distance goes back first: F12 measures yours.
    crate::fernet_guard::give_back();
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
            key,
            to: text,
            change: format!("{} {} -> {}", change.key, change.from, change.to),
            saved_ms: saved,
            spread_ms: (base - after).abs() / 2.0,
            base_ms,
            busy,
        });
        base = after;
    }
    finish(results, false);
}

fn finish(mut results: Vec<BenchResult>, stopped: bool) {
    results.sort_by(|a, b| b.saved_ms.total_cmp(&a.saved_ms));
    println!("fernet-bench   {}: {} opciones medidas", if stopped { "cancelada" } else { "terminada" }, results.len());
    for r in &results {
        println!(
            "fernet-bench   resumen {:+.2} ms ({:+.1} fps, +-{:.2}, placa {:.0}%{})  {}",
            -r.saved_ms,
            r.fps(),
            r.spread_ms,
            r.busy,
            if r.clear() { "" } else { ", no se recomienda" },
            r.change
        );
    }
    let heading = if stopped { "FERNET - prueba cancelada" } else { "FERNET - prueba terminada" };
    let picks: Vec<Pick> = results
        .iter()
        .filter(|r| r.clear())
        .take(8)
        .map(|r| Pick { label: r.label, key: r.key, to: r.to, fps: r.fps(), saved_ms: r.saved_ms, base_ms: r.base_ms, on: true })
        .collect();
    STOP.store(false, Ordering::Release);
    if !stopped {
        save_measurements(&results);
    }
    let closing = if picks.is_empty() {
        vec![
            row(heading, Tone::Heading),
            row("Nada ahorro tiempo de forma clara.", Tone::Dim),
            row("Todo quedo como estaba. Resultado en el log.", Tone::Dim),
        ]
    } else {
        choose(heading, picks)
    };
    show(closing);
    // Leave the last word up for a while, unless a new test starts.
    let end = Instant::now() + Duration::from_secs(8);
    while Instant::now() < end && !STOP.load(Ordering::Acquire) {
        thread::sleep(Duration::from_millis(100));
    }
    overlay::hide_note();
}

/// One of the clear savings, and whether it is ticked.
struct Pick {
    label: &'static str,
    key: &'static str,
    to: &'static str,
    fps: f64,
    saved_ms: f64,
    base_ms: f64,
    on: bool,
}

/// How long the list waits for an answer before leaving everything as it was.
const CHOICE_TIMEOUT: Duration = Duration::from_secs(120);

fn choice_panel(heading: &str, picks: &[Pick], cursor: usize) -> Vec<Row> {
    let mut lines = vec![
        Row { band: Band::Title, spans: vec![Span { column: 1, text: heading.into(), tone: Tone::Heading }] },
        row("Marca lo que quieras dejar puesto:", Tone::Text),
    ];
    for (i, p) in picks.iter().enumerate() {
        lines.push(Row {
            band: if i == cursor { Band::Selected } else { Band::Plain },
            spans: vec![
                Span { column: 1, text: if p.on { "[x]".into() } else { "[ ]".into() }, tone: Tone::Value },
                Span {
                    column: 5,
                    text: format!("+{:.1} fps", p.fps),
                    tone: if p.on { Tone::Now } else { Tone::Dim },
                },
                Span { column: 16, text: p.label.into(), tone: if p.on { Tone::Text } else { Tone::Dim } },
            ],
        });
    }
    // Savings add up in milliseconds a frame, at best.
    let base = picks.first().map_or(0.0, |p| p.base_ms);
    let saved: f64 = picks.iter().filter(|p| p.on).map(|p| p.saved_ms).sum();
    lines.push(Row { band: Band::Rule, spans: Vec::new() });
    if saved > 0.0 && base - saved > 1.0 {
        let total = 1000.0 / (base - saved) - 1000.0 / base;
        lines.push(row(format!("Todo junto: hasta +{total:.0} fps (aprox.)"), Tone::Dim));
    }
    lines.push(row("Flechas: mover   Espacio: marcar", Tone::Dim));
    lines.push(row("Enter: aplicar   Esc: dejar todo como estaba", Tone::Dim));
    lines.push(row("Mando: A marca, X aplica, B sale", Tone::Dim));
    lines
}

/// Shows the list until the player answers; returns the closing panel.
fn choose(heading: &str, mut picks: Vec<Pick>) -> Vec<Row> {
    ACTIONS.store(0, Ordering::Release);
    CHOOSING.store(true, Ordering::Release);
    let mut cursor = 0;
    let end = Instant::now() + CHOICE_TIMEOUT;
    let apply = loop {
        show(choice_panel(heading, &picks, cursor));
        let act = loop {
            let act = ACTIONS.swap(0, Ordering::AcqRel);
            if act != 0 || STOP.load(Ordering::Acquire) || Instant::now() >= end {
                break act;
            }
            thread::sleep(Duration::from_millis(30));
        };
        if STOP.swap(false, Ordering::AcqRel) || Instant::now() >= end || act & PICK_DISCARD != 0 {
            break false;
        }
        if act & PICK_APPLY != 0 {
            break true;
        }
        if act & PICK_UP != 0 {
            cursor = (cursor + picks.len() - 1) % picks.len();
        }
        if act & PICK_DOWN != 0 {
            cursor = (cursor + 1) % picks.len();
        }
        if act & PICK_TOGGLE != 0 {
            picks[cursor].on = !picks[cursor].on;
        }
    };
    CHOOSING.store(false, Ordering::Release);
    if !apply {
        println!("fernet-bench   eleccion: no se aplico nada");
        return vec![
            row(heading, Tone::Heading),
            row("No se aplico nada: todo quedo como estaba.", Tone::Dim),
        ];
    }
    let mut lines = vec![row("FERNET - ajustes aplicados", Tone::Heading)];
    let mut done = 0;
    let mut applied = Vec::new();
    for p in picks.iter().filter(|p| p.on) {
        match bench_apply(p.key, p.to) {
            Ok(()) => {
                done += 1;
                applied.push(p);
                println!("fernet-bench   aplicado {} -> {}", p.key, p.to);
                lines.push(row(format!("OK  {}", p.label), Tone::Now));
            }
            Err(why) => {
                println!("fernet-bench   no se aplico {} -> {}: {why}", p.key, p.to);
                lines.push(row(format!("No se pudo: {}", p.label), Tone::Later));
            }
        }
    }
    lines.push(row(
        if done == 0 { "No se guardo nada." } else { "Guardado en settings.ini (F10 los muestra)." },
        Tone::Dim,
    ));
    if done > 0 {
        save_my_pc(&applied);
        lines.push(row("El launcher lo guarda como perfil \"Mi PC\".", Tone::Dim));
    }
    lines
}

/// A JSON string.
fn json(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A number JSON can carry (no NaN or infinity).
fn finite(value: f64) -> f64 {
    if value.is_finite() { value } else { 0.0 }
}

/// Seconds since 1970, for the launcher to show the date.
fn now_unix() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Writes `name` beside settings.ini (all at once: a new file then a rename).
fn write_beside_settings(name: &str, body: &str) {
    let Some((settings, _)) = crate::settings::file_view() else { return };
    let Some(dir) = settings.parent() else { return };
    let path = dir.join(name);
    let tmp = dir.join(format!("{name}.tmp"));
    let result = std::fs::write(&tmp, body).and_then(|()| std::fs::rename(&tmp, &path));
    match result {
        Ok(()) => println!("fernet-bench   guardado {}", path.display()),
        Err(error) => println!("fernet-bench   no se pudo guardar {}: {error}", path.display()),
    }
}

/// Every measured option and what its change saved (`fernet-f12.json`):
/// the launcher shows it as the cost of each option.
fn save_measurements(results: &[BenchResult]) {
    let items: Vec<String> = results
        .iter()
        .map(|r| {
            format!(
                "{{\"key\":{},\"to\":{},\"label\":{},\"fps\":{:.2},\"ms\":{:.3},\"clear\":{}}}",
                json(r.key),
                json(r.to),
                json(r.label),
                finite(r.fps()),
                finite(r.saved_ms),
                r.clear()
            )
        })
        .collect();
    let base = results.first().map_or(0.0, |r| r.base_ms);
    let body = format!(
        "{{\"version\":1,\"when\":{},\"base_ms\":{:.3},\"results\":[{}]}}\n",
        now_unix(),
        finite(base),
        items.join(",")
    );
    write_beside_settings("fernet-f12.json", &body);
}

/// The player's own profile after applying (`fernet-mi-pc.json`): every
/// option settings.ini sets now, and what F12 changed.
fn save_my_pc(applied: &[&Pick]) {
    let Some((_, set)) = crate::settings::file_view() else { return };
    let settings: Vec<String> = set.iter().map(|(k, v)| format!("{}:{}", json(k), json(v))).collect();
    let changes: Vec<String> = applied
        .iter()
        .map(|p| format!("{{\"key\":{},\"to\":{},\"label\":{},\"fps\":{:.2}}}", json(p.key), json(p.to), json(p.label), finite(p.fps)))
        .collect();
    let base = applied.first().map_or(0.0, |p| p.base_ms);
    let saved: f64 = applied.iter().map(|p| p.saved_ms).sum();
    let gain = if base > 0.0 && base - saved > 1.0 { 1000.0 / (base - saved) - 1000.0 / base } else { 0.0 };
    let body = format!(
        "{{\"version\":1,\"when\":{},\"gain_fps\":{:.1},\"changes\":[{}],\"settings\":{{{}}}}}\n",
        now_unix(),
        finite(gain),
        changes.join(","),
        settings.join(",")
    );
    write_beside_settings("fernet-mi-pc.json", &body);
}
