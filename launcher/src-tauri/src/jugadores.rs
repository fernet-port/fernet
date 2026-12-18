//! FERNET: players, each with saves of their own.
//!
//! The first player ("principal") keeps the title's own `saves` folder, as
//! always. Every other player has `<data>/7952987A/jugadores/<id>/saves`:
//! the engine uses it when the launcher passes `FERNET_JUGADOR=<id>`
//! (`larp_hle::runtime::player`), so someone new starts the game from the
//! beginning without touching anyone else's game. Names live in
//! `jugadores/jugadores.json`; the folders are the truth for who exists.
//!
//! A player taken away is moved to `jugadores/_borrados/<id>-<seconds>`,
//! never deleted: their game can still be brought back by hand.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use tauri::async_runtime;

use crate::{Reply, reply};

const TITLE: &str = "7952987A";
const FOLDER: &str = "jugadores";
const FILE: &str = "jugadores.json";
const REMOVED: &str = "_borrados";
/// The most players besides the first.
const MAX_PLAYERS: usize = 12;
const MAX_NAME: usize = 24;

#[derive(Debug, Default, Serialize, Deserialize)]
struct Names {
    /// The first player's name ("" for the default).
    #[serde(default)]
    principal: String,
    #[serde(default)]
    jugadores: Vec<Named>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Named {
    id: String,
    nombre: String,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Player {
    /// "" for the first player.
    pub id: String,
    pub name: String,
    /// Has a saved game.
    pub has_save: bool,
    /// When their saves last changed (seconds since 1970).
    pub last_played: Option<u64>,
}

/// The default name of the first player.
pub const MAIN_NAME: &str = "Principal";

/// A player's id: as the engine takes it (1 to 32 of `a-z`, `0-9`, `-`, not
/// starting with a dash).
pub fn valid_id(id: &str) -> bool {
    (1..=32).contains(&id.len()) && !id.starts_with('-') && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn title_dir(data_dir: &Path) -> Result<PathBuf> {
    Ok(crate::config::data_dir(data_dir)?.join(TITLE))
}

fn folder(title: &Path) -> PathBuf {
    title.join(FOLDER)
}

/// A player's own folder (their `saves` and its backups are in it).
pub fn player_dir(title: &Path, id: &str) -> PathBuf {
    folder(title).join(id)
}

fn read_names(title: &Path) -> Names {
    fs::read(folder(title).join(FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes)).ok())
        .unwrap_or_default()
}

fn write_names(title: &Path, names: &Names) -> Result<()> {
    let dir = folder(title);
    fs::create_dir_all(&dir).with_context(|| format!("Creating {}", dir.display()))?;
    let text = serde_json::to_vec_pretty(names)?;
    let temp = dir.join(format!("{FILE}.tmp"));
    fs::write(&temp, text).with_context(|| format!("Writing {}", temp.display()))?;
    fs::rename(&temp, dir.join(FILE)).with_context(|| format!("Saving {}", dir.join(FILE).display()))
}

/// The ids of the players whose folders exist, in name order of the file
/// first, then any folder the file does not name.
fn ids_on_disk(title: &Path) -> Vec<String> {
    let mut ids: Vec<String> = fs::read_dir(folder(title))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().to_str().map(str::to_owned))
        .filter(|id| valid_id(id))
        .collect();
    ids.sort();
    ids
}

/// A name as typed: trimmed, without control characters, at most
/// [`MAX_NAME`] characters.
fn clean_name(name: &str) -> Result<String> {
    let name: String = name.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(MAX_NAME).collect();
    ensure!(!name.is_empty(), "Escribí un nombre.");
    Ok(name)
}

/// An id for `name`: lowercase ASCII letters and digits with dashes,
/// accents dropped ("Papá" -> "papa"), unique among `taken`.
fn id_for(name: &str, taken: &[String]) -> String {
    let mut base = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        let c = match c {
            'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            c if c.is_ascii_alphanumeric() => c,
            _ => '-',
        };
        if c == '-' && (base.is_empty() || base.ends_with('-')) {
            continue;
        }
        base.push(c);
    }
    let mut base: String = base.trim_end_matches('-').chars().take(24).collect();
    base = base.trim_end_matches('-').to_owned();
    if base.is_empty() {
        base = "jugador".into();
    }
    let mut id = base.clone();
    let mut n = 2;
    while taken.contains(&id) {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

/// When anything under `dir` last changed, and whether there is a file.
fn newest(dir: &Path) -> (bool, Option<u64>) {
    let mut any = false;
    let mut newest: Option<u64> = None;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in fs::read_dir(&d).into_iter().flatten().flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                stack.push(entry.path());
            } else {
                any = true;
                let at = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs());
                newest = newest.max(at);
            }
        }
    }
    (any, newest)
}

/// Everyone: the first player, then the others.
pub fn list(data_dir: &Path) -> Result<Vec<Player>> {
    let title = title_dir(data_dir)?;
    let names = read_names(&title);
    let (has_save, last_played) = newest(&title.join("saves"));
    let mut out = vec![Player {
        id: String::new(),
        name: if names.principal.trim().is_empty() { MAIN_NAME.into() } else { names.principal.clone() },
        has_save,
        last_played,
    }];
    for id in ids_on_disk(&title) {
        let name = names.jugadores.iter().find(|p| p.id == id).map_or_else(|| id.clone(), |p| p.nombre.clone());
        let (has_save, last_played) = newest(&player_dir(&title, &id).join("saves"));
        out.push(Player { id, name, has_save, last_played });
    }
    Ok(out)
}

/// The name of player `id` ("" is the first), if they exist.
pub fn name_of(data_dir: &Path, id: &str) -> Option<String> {
    list(data_dir).ok()?.into_iter().find(|p| p.id == id).map(|p| p.name)
}

/// The ids of the players besides the first whose folders exist (for the
/// backups of their saves).
pub fn others(title: &Path) -> Vec<PathBuf> {
    ids_on_disk(title).into_iter().map(|id| player_dir(title, &id)).collect()
}

/// Adds a player named `name`, with an empty game: returns them.
pub fn add(data_dir: &Path, name: &str) -> Result<Player> {
    let title = title_dir(data_dir)?;
    let name = clean_name(name)?;
    let mut taken = ids_on_disk(&title);
    ensure!(taken.len() < MAX_PLAYERS, "Ya hay {MAX_PLAYERS} jugadores además del principal.");
    let mut names = read_names(&title);
    let everyone = list(data_dir)?;
    ensure!(
        !everyone.iter().any(|p| p.name.to_lowercase() == name.to_lowercase()),
        "Ya hay un jugador que se llama {name}."
    );
    // Ids of players taken away stay free; names of the file too.
    taken.extend(names.jugadores.iter().map(|p| p.id.clone()));
    let id = id_for(&name, &taken);
    let dir = player_dir(&title, &id);
    fs::create_dir_all(dir.join("saves")).with_context(|| format!("Creating {}", dir.display()))?;
    names.jugadores.retain(|p| p.id != id);
    names.jugadores.push(Named { id: id.clone(), nombre: name.clone() });
    write_names(&title, &names)?;
    Ok(Player { id, name, has_save: false, last_played: None })
}

/// Renames player `id` ("" is the first).
pub fn rename(data_dir: &Path, id: &str, name: &str) -> Result<()> {
    let title = title_dir(data_dir)?;
    let name = clean_name(name)?;
    let everyone = list(data_dir)?;
    ensure!(everyone.iter().any(|p| p.id == id), "Ese jugador ya no está.");
    ensure!(
        !everyone.iter().any(|p| p.id != id && p.name.to_lowercase() == name.to_lowercase()),
        "Ya hay un jugador que se llama {name}."
    );
    let mut names = read_names(&title);
    if id.is_empty() {
        names.principal = name;
    } else {
        match names.jugadores.iter_mut().find(|p| p.id == id) {
            Some(p) => p.nombre = name,
            None => names.jugadores.push(Named { id: id.to_owned(), nombre: name }),
        }
    }
    write_names(&title, &names)
}

/// Takes player `id` away (never the first): their folder is moved to
/// `jugadores/_borrados`, not deleted.
pub fn remove(data_dir: &Path, id: &str) -> Result<()> {
    ensure!(valid_id(id), "El jugador principal no se puede borrar.");
    let title = title_dir(data_dir)?;
    let dir = player_dir(&title, id);
    ensure!(dir.is_dir(), "Ese jugador ya no está.");
    let removed = folder(&title).join(REMOVED);
    fs::create_dir_all(&removed).with_context(|| format!("Creating {}", removed.display()))?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let to = removed.join(format!("{id}-{now}"));
    fs::rename(&dir, &to).with_context(|| format!("Moving {} to {}", dir.display(), to.display()))?;
    let mut names = read_names(&title);
    names.jugadores.retain(|p| p.id != id);
    write_names(&title, &names)
}

#[tauri::command]
pub async fn list_players(data_dir: PathBuf) -> Reply<Vec<Player>> {
    async_runtime::spawn_blocking(move || reply(list(&data_dir))).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn add_player(data_dir: PathBuf, name: String) -> Reply<Player> {
    reply(add(&data_dir, &name))
}

#[tauri::command]
pub fn rename_player(data_dir: PathBuf, id: String, name: String) -> Reply<()> {
    reply(rename(&data_dir, &id, &name))
}

#[tauri::command]
pub fn remove_player(data_dir: PathBuf, id: String) -> Reply<()> {
    reply(remove(&data_dir, &id))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> tempfile::TempDir {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir_all(temp.path().join(TITLE).join("saves").join("0009000000000001")).unwrap();
        fs::write(temp.path().join(TITLE).join("saves").join("0009000000000001").join("slot"), b"juan").unwrap();
        temp
    }

    #[test]
    fn ids_are_plain_and_unique() {
        assert_eq!(id_for("Papá", &[]), "papa");
        assert_eq!(id_for("  Tío Ñandú!! ", &[]), "tio-nandu");
        assert_eq!(id_for("Papá", &["papa".into()]), "papa-2");
        assert_eq!(id_for("Papá", &["papa".into(), "papa-2".into()]), "papa-3");
        assert_eq!(id_for("@@@", &[]), "jugador");
        assert_eq!(id_for("👾", &[]), "jugador");
        for name in ["Papá", "A b c", "x".repeat(80).as_str(), "-lead"] {
            assert!(valid_id(&id_for(name, &[])), "{name}");
        }
        assert!(!valid_id("../x") && !valid_id("") && !valid_id("-a") && !valid_id("A") && !valid_id("_borrados"));
    }

    #[test]
    fn players_have_their_own_empty_saves_and_go_to_the_removed_folder() {
        let temp = data();
        let data = temp.path();
        let first = list(data).unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].id, "");
        assert_eq!(first[0].name, MAIN_NAME);
        assert!(first[0].has_save);

        let papa = add(data, " Papá ").unwrap();
        assert_eq!((papa.id.as_str(), papa.name.as_str(), papa.has_save), ("papa", "Papá", false));
        assert!(data.join(TITLE).join("jugadores/papa/saves").is_dir());
        assert!(add(data, "papá").is_err(), "names are unique, whatever the case");
        assert!(add(data, "  ").is_err());

        rename(data, "", "Juan").unwrap();
        rename(data, "papa", "Viejo").unwrap();
        assert!(rename(data, "papa", "juan").is_err());
        let all = list(data).unwrap();
        assert_eq!(all.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Juan", "Viejo"]);
        assert_eq!(name_of(data, "papa").as_deref(), Some("Viejo"));
        assert_eq!(others(&data.join(TITLE)), vec![data.join(TITLE).join("jugadores/papa")]);

        // The first player's game is untouched by all of it.
        assert_eq!(fs::read(data.join(TITLE).join("saves/0009000000000001/slot")).unwrap(), b"juan");

        assert!(remove(data, "").is_err());
        remove(data, "papa").unwrap();
        assert_eq!(list(data).unwrap().len(), 1);
        let removed: Vec<_> = fs::read_dir(data.join(TITLE).join("jugadores/_borrados")).unwrap().flatten().collect();
        assert_eq!(removed.len(), 1);
        assert!(removed[0].path().join("saves").is_dir());
        // A new player of the same name gets a fresh folder.
        let again = add(data, "Papá").unwrap();
        assert!(!again.has_save);
        assert!(remove(data, "nadie").is_err());
    }
}
