//! FERNET: a desktop (and Start menu) shortcut that looks like the installed
//! game. It carries the player's own icon and name, and opens this launcher
//! with quick play (`--play`), so the game starts with no launcher window.
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use tauri::{AppHandle, Manager, State, async_runtime};

use crate::{Launcher, Reply, reply, shortcut::launcher_path};

/// Characters Windows refuses in a file name.
fn clean_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() { ' ' } else { c })
        .collect();
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ").trim_end_matches('.').to_owned()
}

/// The first icon file in the game folder, the folder above it or the
/// launcher's folder, preferring names that look like the game's.
#[tauri::command]
pub async fn find_game_icon(state: State<'_, Launcher>, game_dir: String) -> Reply<Option<String>> {
    let base = state.base.clone();
    async_runtime::spawn_blocking(move || {
        let game = PathBuf::from(game_dir.trim());
        let mut dirs = Vec::new();
        if game.is_absolute() {
            dirs.push(game.clone());
            if let Some(parent) = game.parent() {
                dirs.push(parent.to_owned());
            }
        }
        dirs.push(base.join("iconos"));
        dirs.push(base);
        let mut found: Vec<PathBuf> = Vec::new();
        for dir in dirs {
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("ico")) {
                    found.push(path);
                }
            }
        }
        let score = |p: &Path| {
            let name = p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            u8::from(name.contains("gta")) * 2 + u8::from(name.contains("512") || name.contains("256"))
        };
        found.sort_by_key(|p| std::cmp::Reverse(score(p)));
        Ok(found.into_iter().next().map(|p| p.display().to_string()))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn create_game_shortcut(
    app: AppHandle,
    state: State<'_, Launcher>,
    name: String,
    icon: String,
    start_menu: bool,
) -> Reply<Vec<String>> {
    let base = state.base.clone();
    async_runtime::spawn_blocking(move || {
        let exe = reply(launcher_path(&app).context("Could not locate the launcher"))?;
        let desktop = reply(app.path().desktop_dir().context("Could not locate the desktop folder"))?;
        let programs = app
            .path()
            .data_dir()
            .ok()
            .map(|d| d.join("Microsoft").join("Windows").join("Start Menu").join("Programs"));
        reply(create(&base, &exe, &desktop, programs.filter(|_| start_menu).as_deref(), &name, Path::new(icon.trim())))
    })
    .await
    .map_err(|error| error.to_string())?
}

fn create(base: &Path, exe: &Path, desktop: &Path, programs: Option<&Path>, name: &str, icon: &Path) -> Result<Vec<String>> {
    let name = clean_name(name);
    ensure!(!name.is_empty(), "Escribí un nombre para el acceso directo.");
    ensure!(exe.is_absolute() && exe.is_file(), "No encontré el launcher.");
    ensure!(icon.is_file(), "No encontré el ícono: {}", icon.display());
    // A copy beside the launcher, so the shortcut keeps its icon if the
    // original file moves or is deleted.
    let icons = base.join("iconos");
    std::fs::create_dir_all(&icons).context("Creando la carpeta iconos")?;
    let ext = icon.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_else(|| "ico".into());
    let kept = icons.join(format!("{name}.{ext}"));
    if !kept.exists() || !same_file::is_same_file(icon, &kept).unwrap_or(false) {
        std::fs::copy(icon, &kept).with_context(|| format!("Copiando el ícono a {}", kept.display()))?;
    }
    let mut made = Vec::new();
    for dir in std::iter::once(desktop).chain(programs) {
        if !dir.is_dir() {
            continue;
        }
        let path = dir.join(format!("{name}.lnk"));
        if path.exists() {
            match platform::target(&path) {
                Ok(Some(target)) if target == exe => {}
                _ => bail!("Ya existe \"{}\" y no es de FERNET. Cambiale el nombre o borralo primero.", path.display()),
            }
        }
        platform::write(&path, exe, &kept, &name).with_context(|| format!("Escribiendo {}", path.display()))?;
        made.push(path.display().to_string());
    }
    ensure!(!made.is_empty(), "No encontré el escritorio.");
    Ok(made)
}

#[cfg(windows)]
mod platform {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::{Path, PathBuf}};

    use ::windows::{
        Win32::{
            System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, STGM_READ},
            UI::Shell::{IShellLinkW, SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify, ShellLink},
        },
        core::{HSTRING, Interface},
    };
    use anyhow::Result;

    use crate::quick_play::ARG;

    fn with_link<T>(action: impl FnOnce(&IShellLinkW, &IPersistFile) -> Result<T>) -> Result<T> {
        struct Apartment;
        impl Drop for Apartment {
            fn drop(&mut self) {
                // SAFETY: matches the successful CoInitializeEx below.
                unsafe { CoUninitialize() }
            }
        }
        // SAFETY: the interfaces stay on this thread and drop before the apartment.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
        let _apartment = Apartment;
        let link: IShellLinkW = unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)? };
        let file = link.cast()?;
        action(&link, &file)
    }

    /// Where an existing shortcut points, without resolving or running it.
    pub(super) fn target(path: &Path) -> Result<Option<PathBuf>> {
        with_link(|link, file| {
            let mut buf = [0u16; 32768];
            // SAFETY: owned inputs and a live output buffer.
            unsafe {
                file.Load(&HSTRING::from(path), STGM_READ)?;
                link.GetPath(&mut buf, std::ptr::null_mut(), 0)?;
            }
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            Ok((len > 0).then(|| PathBuf::from(OsString::from_wide(&buf[..len]))))
        })
    }

    pub(super) fn write(path: &Path, exe: &Path, icon: &Path, name: &str) -> Result<()> {
        let dir = HSTRING::from(exe.parent().unwrap_or(exe));
        with_link(|link, file| {
            // SAFETY: all inputs are owned, NUL-terminated UTF-16 strings.
            unsafe {
                link.SetPath(&HSTRING::from(exe))?;
                link.SetArguments(&HSTRING::from(ARG))?;
                link.SetWorkingDirectory(&dir)?;
                link.SetIconLocation(&HSTRING::from(icon), 0)?;
                link.SetDescription(&HSTRING::from(name))?;
                file.Save(&HSTRING::from(path), true)?;
                // Ask Explorer to redraw icons, so a replaced icon shows at once.
                SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
            }
            Ok(())
        })
    }
}

#[cfg(not(windows))]
mod platform {
    use std::path::{Path, PathBuf};

    pub(super) fn target(_: &Path) -> anyhow::Result<Option<PathBuf>> {
        Ok(None)
    }

    pub(super) fn write(_: &Path, _: &Path, _: &Path, _: &str) -> anyhow::Result<()> {
        anyhow::bail!("Los accesos directos con ícono son solo para Windows.")
    }
}

#[test]
fn names_drop_characters_windows_refuses() {
    assert_eq!(clean_name("Grand Theft Auto VI"), "Grand Theft Auto VI");
    assert_eq!(clean_name("GTA: VI / FERNET?"), "GTA VI FERNET");
    assert_eq!(clean_name("  ... "), "");
}
