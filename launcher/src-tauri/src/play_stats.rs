//! FERNET: play time and the library cover.
//!
//! Every play session, from the launcher or from the game shortcut (quick
//! play), is added to `fernet-stats.json` beside the launcher config: total
//! time, sessions, the last one's start, length and average frame rate in
//! the world. The cover is an image the player picks, kept as `portada.*`.
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use tauri::{State, async_runtime};

use crate::{Launcher, Reply, reply};

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Stats {
    pub total_seconds: u64,
    pub sessions: u32,
    /// Seconds since 1970 at the start of the last session.
    pub last_start: Option<u64>,
    pub last_seconds: u64,
    pub last_avg_fps: Option<f32>,
    pub best_avg_fps: Option<f32>,
    /// The game's memory on the PC and on the card, averaged over the last
    /// session's memory lines (megabytes).
    pub last_avg_ram_mb: Option<u32>,
    pub last_avg_vram_mb: Option<u32>,
    /// FERNET 0.8: the last sessions, newest first.
    pub history: Vec<Session>,
}

/// One session's summary, for the launcher's "Ultima partida".
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Session {
    /// Seconds since 1970 at its start, and its length.
    pub start: u64,
    pub seconds: u64,
    /// The world's frames: average, the slowest twentieth (5th percentile),
    /// and the city's median (frames with many draws).
    pub avg_fps: Option<f32>,
    pub low_fps: Option<f32>,
    pub city_fps: Option<f32>,
    /// The share of the world's time at 28.5 fps or more, and in the city.
    pub held30: Option<f32>,
    pub city_share: Option<f32>,
    /// What "Hold 30 fps" changed, and the clips, recordings and screenshots saved.
    pub guard: u32,
    pub clips: u32,
    pub recordings: u32,
    pub shots: u32,
    /// The frame rate over the session, at most 60 points (0 to 60 fps).
    pub graph: Vec<u8>,
}

const HISTORY: usize = 20;
/// Draws a frame from which a frame counts as the city's.
const CITY_DRAWS: f64 = 5000.0;

fn path(base: &Path) -> PathBuf {
    base.join("fernet-stats.json")
}

pub fn load(base: &Path) -> Stats {
    std::fs::read(path(base))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// One play session as its output goes by.
pub struct Tracker {
    started: SystemTime,
    clock: Instant,
    fps_sum: f64,
    fps_n: u32,
    ram_sum: f64,
    vram_sum: f64,
    mem_n: u32,
    /// FERNET: the Discord status of the session, cleared when it ends.
    presence: Option<crate::discord::Presence>,
    /// FERNET: each frame line of the world: its rate, and whether the city.
    samples: Vec<(f32, bool)>,
    guard: u32,
    clips: u32,
    recordings: u32,
    shots: u32,
}

impl Tracker {
    pub fn new(presence: Option<crate::discord::Presence>) -> Self {
        Self {
            started: SystemTime::now(),
            clock: Instant::now(),
            fps_sum: 0.0,
            fps_n: 0,
            ram_sum: 0.0,
            vram_sum: 0.0,
            mem_n: 0,
            presence,
            samples: Vec::new(),
            guard: 0,
            clips: 0,
            recordings: 0,
            shots: 0,
        }
    }

    /// The core's frame line every few seconds: `N fps, ... D draws/frame`.
    /// Only frames of the world count (menus and loading draw little).
    pub fn line(&mut self, text: &str) {
        if text.contains("fernet-guard") && text.contains(" -> ") {
            self.guard += 1;
            return;
        }
        if text.contains("fernet: clips: ") {
            if text.contains("clip saved") {
                self.clips += 1;
            } else if text.contains("clips: recording") && !text.contains("not started") {
                self.recordings += 1;
            } else if text.contains("screenshot saved") {
                self.shots += 1;
            }
            return;
        }
        if text.contains("card memory summary") {
            let field = |name: &str| {
                text.split_once(name)
                    .and_then(|(_, rest)| rest.split(|c: char| !c.is_ascii_digit()).next())
                    .and_then(|n| n.parse::<f64>().ok())
            };
            if let (Some(ram), Some(card)) = (field(" ram_mb="), field(" card_mb=")) {
                self.ram_sum += ram;
                self.vram_sum += card;
                self.mem_n += 1;
                if let Some(presence) = &self.presence {
                    presence.card_mb(card);
                }
            }
            return;
        }
        let Some(at) = text.find("larp_gpu::host: ") else { return };
        let rest = &text[at + "larp_gpu::host: ".len()..];
        let Some((fps, _)) = rest.split_once(" fps, ") else { return };
        let Ok(fps) = fps.trim().parse::<f64>() else { return };
        let draws = rest
            .split_once(" draws/frame")
            .and_then(|(head, _)| head.rsplit(' ').next())
            .and_then(|d| d.parse::<f64>().ok())
            .unwrap_or(0.0);
        if draws >= 500.0 && fps.is_finite() && fps > 0.0 {
            self.fps_sum += fps;
            self.fps_n += 1;
            if self.samples.len() < 20_000 {
                self.samples.push((fps as f32, draws >= CITY_DRAWS));
            }
            if let Some(presence) = &self.presence {
                presence.fps(fps);
            }
        }
    }

    /// Adds the session to the file, if it lasted.
    pub fn finish(self, base: &Path) {
        let seconds = self.clock.elapsed().as_secs();
        if seconds < 20 {
            return;
        }
        let mut stats = load(base);
        stats.total_seconds += seconds;
        stats.sessions += 1;
        stats.last_start = self.started.duration_since(UNIX_EPOCH).ok().map(|d| d.as_secs());
        stats.last_seconds = seconds;
        stats.last_avg_fps = (self.fps_n > 0).then(|| (self.fps_sum / f64::from(self.fps_n)) as f32);
        if self.mem_n > 0 {
            stats.last_avg_ram_mb = Some((self.ram_sum / f64::from(self.mem_n)) as u32);
            stats.last_avg_vram_mb = Some((self.vram_sum / f64::from(self.mem_n)) as u32);
        }
        if let Some(fps) = stats.last_avg_fps
            && stats.best_avg_fps.is_none_or(|best| fps > best)
        {
            stats.best_avg_fps = Some(fps);
        }
        let session = self.summary(stats.last_start.unwrap_or(0), seconds, stats.last_avg_fps);
        stats.history.insert(0, session);
        stats.history.truncate(HISTORY);
        if let Ok(bytes) = serde_json::to_vec_pretty(&stats) {
            let file = path(base);
            let temp = file.with_extension("json.tmp");
            if std::fs::write(&temp, bytes).is_ok() {
                let _ = std::fs::rename(&temp, &file);
            }
        }
    }
}

impl Tracker {
    fn summary(&self, start: u64, seconds: u64, avg_fps: Option<f32>) -> Session {
        let fps: Vec<f32> = self.samples.iter().map(|s| s.0).collect();
        let percentile = |values: &[f32], p: f32| -> Option<f32> {
            let mut sorted = values.to_vec();
            sorted.sort_by(f32::total_cmp);
            (!sorted.is_empty()).then(|| sorted[((sorted.len() - 1) as f32 * p).round() as usize])
        };
        let city: Vec<f32> = self.samples.iter().filter(|s| s.1).map(|s| s.0).collect();
        let n = fps.len() as f32;
        let graph = if fps.is_empty() {
            Vec::new()
        } else {
            let points = fps.len().min(60);
            (0..points)
                .map(|i| {
                    let (a, b) = (i * fps.len() / points, ((i + 1) * fps.len() / points).max(i * fps.len() / points + 1));
                    let part = &fps[a..b.min(fps.len())];
                    (part.iter().sum::<f32>() / part.len() as f32).round().clamp(0.0, 60.0) as u8
                })
                .collect()
        };
        Session {
            start,
            seconds,
            avg_fps,
            low_fps: percentile(&fps, 0.05),
            city_fps: percentile(&city, 0.5),
            held30: (n > 0.0).then(|| fps.iter().filter(|&&f| f >= 28.5).count() as f32 / n),
            city_share: (n > 0.0).then(|| city.len() as f32 / n),
            guard: self.guard,
            clips: self.clips,
            recordings: self.recordings,
            shots: self.shots,
            graph,
        }
    }
}

#[tauri::command]
pub fn play_stats(state: State<'_, Launcher>) -> Stats {
    load(&state.base)
}

const COVER: &str = "portada";
const KINDS: [(&str, &str); 4] =
    [("jpg", "image/jpeg"), ("jpeg", "image/jpeg"), ("png", "image/png"), ("webp", "image/webp")];

fn cover_file(base: &Path) -> Option<(PathBuf, &'static str)> {
    KINDS.iter().find_map(|(ext, mime)| {
        let p = base.join(format!("{COVER}.{ext}"));
        p.is_file().then_some((p, *mime))
    })
}

/// The cover as a `data:` URL, or none for the built-in one.
#[tauri::command]
pub async fn get_cover(state: State<'_, Launcher>) -> Reply<Option<String>> {
    let base = state.base.clone();
    async_runtime::spawn_blocking(move || {
        let Some((file, mime)) = cover_file(&base) else { return Ok(None) };
        let bytes = reply(std::fs::read(&file).context("Leyendo la portada"))?;
        Ok(Some(format!("data:{mime};base64,{}", base64(&bytes))))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The logo over the cover (`logo.png`, `.webp` or `.jpg` in the launcher's
/// folder) as a `data:` URL, or none. It is a file of the folder, like the
/// cover, so it is not part of FERNET's code.
#[tauri::command]
pub async fn get_logo(state: State<'_, Launcher>) -> Reply<Option<String>> {
    let base = state.base.clone();
    async_runtime::spawn_blocking(move || {
        let found = KINDS.iter().find_map(|(ext, mime)| {
            let p = base.join(format!("logo.{ext}"));
            p.is_file().then_some((p, *mime))
        });
        let Some((file, mime)) = found else { return Ok(None) };
        let bytes = reply(std::fs::read(&file).context("Leyendo el logo"))?;
        Ok(Some(format!("data:{mime};base64,{}", base64(&bytes))))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Keeps a copy of the image the player picked as the cover; an empty path
/// goes back to the built-in one.
#[tauri::command]
pub async fn set_cover(state: State<'_, Launcher>, path: String) -> Reply<()> {
    let base = state.base.clone();
    async_runtime::spawn_blocking(move || reply(replace_cover(&base, Path::new(path.trim()))))
        .await
        .map_err(|e| e.to_string())?
}

fn replace_cover(base: &Path, source: &Path) -> Result<()> {
    let picked = if source.as_os_str().is_empty() {
        None
    } else {
        ensure!(source.is_file(), "No encontré la imagen: {}", source.display());
        let ext = source.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        ensure!(KINDS.iter().any(|(k, _)| *k == ext), "Elegí una imagen JPG, PNG o WEBP.");
        let size = std::fs::metadata(source)?.len();
        ensure!(size <= 25 * 1024 * 1024, "La imagen es muy pesada (más de 25 MB).");
        Some((std::fs::read(source).context("Leyendo la imagen")?, ext))
    };
    for (ext, _) in KINDS {
        let old = base.join(format!("{COVER}.{ext}"));
        if old.is_file() {
            std::fs::remove_file(&old).with_context(|| format!("Borrando {}", old.display()))?;
        }
    }
    if let Some((bytes, ext)) = picked {
        std::fs::write(base.join(format!("{COVER}.{ext}")), bytes).context("Guardando la portada")?;
    }
    Ok(())
}

fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

#[test]
fn base64_matches_the_standard() {
    assert_eq!(base64(b""), "");
    assert_eq!(base64(b"f"), "Zg==");
    assert_eq!(base64(b"fo"), "Zm8=");
    assert_eq!(base64(b"foo"), "Zm9v");
    assert_eq!(base64(b"foobar"), "Zm9vYmFy");
}

#[test]
fn the_tracker_counts_world_frames_only() {
    let mut t = Tracker::new(None);
    t.line("[stderr] 2026-12-16T23:34:26Z  INFO larp_gpu::host: 26.3 fps, 38.0 ms/frame (11.2 ms preparing: copies 0.2 ms 1.5 MB; 1.4 ms on the GPU; 0.1 ms copying back 0.0 MB), 6435 draws/frame; dropped");
    t.line("[stderr] 2026-12-16T23:34:20Z  INFO larp_gpu::host: 60.0 fps, 16.7 ms/frame (0.3 ms preparing: copies 0.0 ms 0.0 MB; 0.0 ms on the GPU; 0.0 ms copying back 0.0 MB), 1 draws/frame; dropped");
    assert_eq!(t.fps_n, 1);
    t.line("[stderr] 2026Z  INFO larp_gpu::cardmem: card memory summary pools=Textures 1904 ram_mb=11454 committed_mb=20242 pc_ram_free_mb=10824 card_mb=7239 budget_mb=11293");
    assert_eq!((t.mem_n, t.ram_sum as u32, t.vram_sum as u32), (1, 11454, 7239));
    assert!((t.fps_sum - 26.3).abs() < 1e-9);
}

#[test]
fn the_session_summary_counts_the_city_the_guard_and_the_clips() {
    let mut t = Tracker::new(None);
    let line = |fps: f64, draws: u32| {
        format!("[stderr] Z  INFO larp_gpu::host: {fps} fps, 38.0 ms/frame (11.2 ms preparing), {draws} draws/frame; dropped")
    };
    for i in 0..10 {
        t.line(&line(if i < 4 { 26.0 } else { 34.0 }, if i < 4 { 6000 } else { 3000 }));
    }
    t.line("[stdout] fernet-guard   26.0 fps (placa 99%): distancia 70% -> 60%");
    t.line("[stdout] fernet-guard   sosteniendo 30 fps con la distancia de dibujado (FERNET_FPS_GUARD)");
    t.line("[stderr] Z  INFO larp_gpu::fernet_clips::encode: fernet: clips: clip saved path=x seconds=30");
    t.line("[stderr] Z  INFO larp_gpu::fernet_clips::encode: fernet: clips: screenshot saved path=x");
    let s = t.summary(1, 600, Some(30.8));
    assert_eq!((s.guard, s.clips, s.shots, s.recordings), (1, 1, 1, 0));
    assert_eq!(s.city_fps, Some(26.0));
    assert!((s.city_share.unwrap() - 0.4).abs() < 1e-6);
    assert!((s.held30.unwrap() - 0.6).abs() < 1e-6);
    assert_eq!(s.graph.len(), 10);
}
