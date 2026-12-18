//! FERNET: the launcher's extras.
//!
//! - Clips: where the game saves clips, recordings and screenshots, the
//!   newest of them, and opening them.
//! - Profiles: the F12 profile ("Mi PC") as a code to paste to a friend,
//!   and a friend's code as this PC's profile.
//! - Save backups: once a day the saves changed (`save_import`'s own
//!   backups; before updates they are made already).
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use tauri::async_runtime;

use crate::{Reply, platform, reply};

const TITLE: &str = "7952987A";

// ── Clips ───────────────────────────────────────────────────────────────

/// The folder clips go to: the player's choice, or Videos\FERNET.
fn clips_dir(chosen: &str) -> PathBuf {
    let chosen = chosen.trim();
    if !chosen.is_empty() {
        return PathBuf::from(chosen);
    }
    videos_dir().join("FERNET")
}

#[cfg(windows)]
fn videos_dir() -> PathBuf {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Videos, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    // SAFETY: a plain query; the string it returns is freed once read.
    let known = unsafe {
        SHGetKnownFolderPath(&FOLDERID_Videos, KF_FLAG_DEFAULT, None).ok().and_then(|p| {
            let path = p.to_string().ok().map(PathBuf::from);
            CoTaskMemFree(Some(p.0 as *const _));
            path
        })
    };
    known.unwrap_or_else(|| home().join("Videos"))
}

#[cfg(not(windows))]
fn videos_dir() -> PathBuf {
    home().join("Videos")
}

fn home() -> PathBuf {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_default()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capture {
    pub name: String,
    /// "clip", "grabacion" or "captura".
    pub kind: &'static str,
    pub bytes: u64,
    /// Seconds since 1970.
    pub modified: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Captures {
    pub folder: String,
    pub items: Vec<Capture>,
}

fn kind_of(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    if !lower.starts_with("fernet ") {
        return None;
    }
    if lower.ends_with(".png") {
        Some("captura")
    } else if lower.ends_with(".mp4") {
        Some(if lower.contains("grabacion") { "grabacion" } else { "clip" })
    } else {
        None
    }
}

fn list(chosen: &str) -> Captures {
    let folder = clips_dir(chosen);
    let mut items: Vec<Capture> = std::fs::read_dir(&folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let kind = kind_of(&name)?;
            let meta = entry.metadata().ok().filter(|m| m.is_file())?;
            let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs();
            Some(Capture { name, kind, bytes: meta.len(), modified })
        })
        .collect();
    items.sort_by(|a, b| b.modified.cmp(&a.modified));
    items.truncate(60);
    Captures { folder: folder.to_string_lossy().into_owned(), items }
}

#[tauri::command]
pub fn list_captures(dir: String) -> Captures {
    list(&dir)
}

#[tauri::command]
pub fn open_clips_folder(dir: String) -> Reply<()> {
    reply((|| {
        let folder = clips_dir(&dir);
        std::fs::create_dir_all(&folder).context("Creating the clips folder")?;
        platform::open(folder.as_os_str())
    })())
}

/// Opens one of the folder's own captures (by name: nothing else).
#[tauri::command]
pub fn open_capture(dir: String, name: String) -> Reply<()> {
    reply((|| {
        ensure!(kind_of(&name).is_some() && !name.contains(['/', '\\']) && !name.contains(".."), "Not a capture");
        let path = clips_dir(&dir).join(&name);
        ensure!(path.is_file(), "The file is not there anymore");
        platform::open(path.as_os_str())
    })())
}

// ── Profiles to share ───────────────────────────────────────────────────

const PREFIX: &str = "FERNET1-";
const MAX_KEYS: usize = 64;

fn profile_file(data_dir: &Path) -> PathBuf {
    data_dir.join(TITLE).join("fernet-mi-pc.json")
}

fn base64url(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            out.push(T[(n >> 6) as usize & 63] as char);
        }
        if chunk.len() > 2 {
            out.push(T[n as usize & 63] as char);
        }
    }
    out
}

fn unbase64url(text: &str) -> Result<Vec<u8>> {
    let value = |c: u8| -> Result<u32> {
        Ok(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => bail!("The code has a character that does not belong"),
        } as u32)
    };
    let bytes: Vec<u8> = text.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=').collect();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        ensure!(chunk.len() >= 2, "The code is cut short");
        let mut n = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            n |= value(c)? << (18 - 6 * i);
        }
        out.push((n >> 16) as u8);
        if chunk.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(n as u8);
        }
    }
    Ok(out)
}

/// A setting's key or text as the code may carry it.
fn plain(text: &str) -> bool {
    !text.is_empty() && text.len() <= 48 && text.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.%- ".contains(&b))
}

fn export(data_dir: &Path) -> Result<String> {
    let bytes = std::fs::read(profile_file(data_dir)).context("There is no \"Mi PC\" profile yet: run the F12 test first")?;
    let profile: serde_json::Value = serde_json::from_slice(&bytes).context("The profile file is damaged")?;
    let settings = profile.get("settings").and_then(|s| s.as_object()).context("The profile has no settings")?;
    let mut shared = serde_json::Map::new();
    for (key, value) in settings {
        if let Some(text) = value.as_str()
            && plain(key)
            && plain(text)
        {
            shared.insert(key.clone(), text.into());
        }
    }
    ensure!(!shared.is_empty(), "The profile has no settings");
    let mut code = serde_json::json!({ "s": shared });
    if let Some(gain) = profile.get("gain_fps").and_then(|g| g.as_f64()) {
        code["g"] = serde_json::json!((gain * 10.0).round() / 10.0);
    }
    if let Some(gpu) = profile.get("gpu").and_then(|g| g.as_str()) {
        code["c"] = gpu.into();
    }
    Ok(format!("{PREFIX}{}", base64url(serde_json::to_string(&code)?.as_bytes())))
}

fn import(data_dir: &Path, code: &str) -> Result<usize> {
    let code = code.trim();
    let body = code.strip_prefix(PREFIX).context("That is not a FERNET profile code (they start with FERNET1-)")?;
    let bytes = unbase64url(body)?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).context("The code is incomplete or damaged")?;
    let settings = value.get("s").and_then(|s| s.as_object()).context("The code has no settings")?;
    ensure!(!settings.is_empty() && settings.len() <= MAX_KEYS, "The code has no usable settings");
    let mut kept = serde_json::Map::new();
    for (key, value) in settings {
        let text = value.as_str().context("The code has a setting that is not text")?;
        ensure!(plain(key) && plain(text), "The code has a setting that does not belong");
        kept.insert(key.clone(), text.into());
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let mut profile = serde_json::json!({
        "version": 1,
        "when": now,
        "imported": true,
        "changes": [],
        "settings": kept,
    });
    if let Some(gain) = value.get("g").and_then(|g| g.as_f64()) {
        profile["gain_fps"] = serde_json::json!(gain);
    }
    if let Some(gpu) = value.get("c").and_then(|g| g.as_str()).filter(|g| g.len() <= 80) {
        profile["gpu"] = gpu.into();
    }
    let file = profile_file(data_dir);
    std::fs::create_dir_all(file.parent().context("No data folder")?)?;
    let temp = file.with_extension("json.tmp");
    std::fs::write(&temp, serde_json::to_vec_pretty(&profile)?)?;
    std::fs::rename(&temp, &file)?;
    Ok(kept.len())
}

#[tauri::command]
pub fn export_profile(data_dir: PathBuf) -> Reply<String> {
    reply(export(&data_dir))
}

#[tauri::command]
pub fn import_profile(data_dir: PathBuf, code: String) -> Reply<usize> {
    reply(import(&data_dir, &code))
}

// ── Save backups ────────────────────────────────────────────────────────

/// Once a day the saves changed, a backup ("Daily backup") beside the
/// others of the Saves page (before updates they are made already).
#[tauri::command]
pub async fn daily_save_backup(data_dir: PathBuf) -> Reply<bool> {
    async_runtime::spawn_blocking(move || reply(crate::save_import::daily_backup(&data_dir)))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_codes_round_trip_and_reject_strangers() {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path();
        std::fs::create_dir_all(data.join(TITLE)).unwrap();
        std::fs::write(
            profile_file(data),
            r#"{"version":1,"when":1,"gain_fps":10.24,"changes":[],"settings":{"pom_quality":"low","draw_scale":"70%","bad key!":"x"}}"#,
        )
        .unwrap();
        let code = export(data).unwrap();
        assert!(code.starts_with(PREFIX));
        let other = tempfile::tempdir().unwrap();
        assert_eq!(import(other.path(), &code).unwrap(), 2);
        let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(profile_file(other.path())).unwrap()).unwrap();
        assert_eq!(saved["settings"]["draw_scale"], "70%");
        assert_eq!(saved["imported"], true);
        assert!((saved["gain_fps"].as_f64().unwrap() - 10.2).abs() < 1e-9);
        assert!(import(other.path(), "hola").is_err());
        assert!(import(other.path(), &format!("{PREFIX}{}", base64url(br#"{"s":{"x":"a;b"}}"#))).is_err());
    }

    #[test]
    fn base64url_round_trips() {
        for text in [&b""[..], b"f", b"fo", b"foo", b"foob", b"fooba", b"foobar"] {
            assert_eq!(unbase64url(&base64url(text)).unwrap(), text);
        }
    }

    #[test]
    fn captures_are_only_fernet_files() {
        assert_eq!(kind_of("FERNET Clip 2026-12-18 05-30-12.mp4"), Some("clip"));
        assert_eq!(kind_of("FERNET Grabacion 2026-12-18 05-30-12.mp4"), Some("grabacion"));
        assert_eq!(kind_of("FERNET Captura 2026-12-18 05-30-12.png"), Some("captura"));
        assert_eq!(kind_of("otro.mp4"), None);
    }
}
