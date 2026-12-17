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
}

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
        }
    }

    /// The core's frame line every few seconds: `N fps, ... D draws/frame`.
    /// Only frames of the world count (menus and loading draw little).
    pub fn line(&mut self, text: &str) {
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
        if let Ok(bytes) = serde_json::to_vec_pretty(&stats) {
            let file = path(base);
            let temp = file.with_extension("json.tmp");
            if std::fs::write(&temp, bytes).is_ok() {
                let _ = std::fs::rename(&temp, &file);
            }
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
