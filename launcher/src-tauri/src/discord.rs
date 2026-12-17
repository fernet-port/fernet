//! FERNET: Discord shows that the player is in the game ("Rich Presence").
//!
//! While a play session runs, a thread of ours talks to the Discord app on
//! this PC through its local pipe (`discord-ipc-N`): the name after "Playing"
//! is the name of the Discord application `APP_ID`; under it go the frames a
//! second and the output size, then the card and its memory in use (every
//! 15 s at most), and the time played, with the pictures `logo` and `aguila`
//! uploaded to that application, and a button to FERNET's releases. Nothing leaves the PC but through Discord;
//! without Discord running, the thread tries again every 30 s. When the
//! session ends the status is cleared.

use std::io::{self, Read, Write};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

/// The Discord application the status belongs to (its name is what shows
/// after "Playing"). `FERNET_DISCORD_ID` at build time replaces it.
const APP_ID: &str = match option_env!("FERNET_DISCORD_ID") {
    Some(id) => id,
    None => "1583168644316401736",
};

/// Least time between two changes of the status (Discord's own limit is
/// about one every 15 seconds).
const EVERY: Duration = Duration::from_secs(15);
/// Time between two tries to reach Discord when it is not open.
const RETRY: Duration = Duration::from_secs(30);

enum Message {
    Fps(f64),
    /// Memory in use on the card, in megabytes.
    Card(f64),
    Stop,
}

/// The status of one play session; dropping it clears the status.
pub struct Presence {
    tx: Sender<Message>,
}

impl Presence {
    /// Starts showing the status for a session, if FERNET has a Discord
    /// application. `gpu` is the card's name, as Windows gives it;
    /// `resolution` the launcher's output size (`1920x1080`).
    pub fn start(gpu: Option<String>, resolution: &str) -> Option<Presence> {
        if APP_ID.is_empty() {
            return None;
        }
        let started = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let (tx, rx) = mpsc::channel();
        thread::Builder::new()
            .name("discord".into())
            .spawn({
                let lines = Lines { gpu: gpu.as_deref().map(short_gpu), height: height(resolution) };
                move || run(&rx, &lines, started)
            })
            .ok()?;
        Some(Presence { tx })
    }

    /// The frames a second of the world, as the core reports them.
    pub fn fps(&self, fps: f64) {
        let _ = self.tx.send(Message::Fps(fps));
    }

    /// Memory in use on the card, in megabytes, as the core reports it.
    pub fn card_mb(&self, mb: f64) {
        let _ = self.tx.send(Message::Card(mb));
    }
}

impl Drop for Presence {
    fn drop(&mut self) {
        let _ = self.tx.send(Message::Stop);
    }
}

/// What does not change during a session.
struct Lines {
    gpu: Option<String>,
    height: Option<u32>,
}

impl Lines {
    /// First line: "35 fps · 1080p", or "Cargando" before the world shows.
    fn details(&self, fps: Option<f64>) -> String {
        let fps = fps.map_or_else(|| "Cargando".to_owned(), |value| format!("{value:.0} fps"));
        match self.height {
            Some(height) => format!("{fps} · {height}p"),
            None => fps,
        }
    }

    /// Second line: "GeForce RTX 2060 · 10,4 GB de VRAM".
    fn state(&self, card_mb: Option<f64>) -> String {
        let gpu = self.gpu.clone().unwrap_or_else(|| "FERNET".to_owned());
        match card_mb {
            Some(mb) if mb > 0.0 => format!("{gpu} · {} GB de VRAM", format!("{:.1}", mb / 1024.0).replace('.', ",")),
            _ => gpu,
        }
    }
}

/// "1920x1080" -> 1080; anything else (the game's own size) -> none.
fn height(resolution: &str) -> Option<u32> {
    resolution.split_once('x').and_then(|(_, h)| h.trim().parse().ok())
}

/// "NVIDIA GeForce RTX 2060" -> "GeForce RTX 2060".
fn short_gpu(name: &str) -> String {
    let name = name.trim();
    name.strip_prefix("NVIDIA ").unwrap_or(name).to_owned()
}

trait Pipe: Read + Write + Send {}
impl<T: Read + Write + Send> Pipe for T {}

fn run(rx: &Receiver<Message>, lines: &Lines, started: u64) {
    let mut pipe: Option<Box<dyn Pipe>> = None;
    let mut fps: Option<f64> = None;
    let mut card: Option<f64> = None;
    let mut shown: Option<(String, String)> = None;
    let mut sent = Instant::now();
    let mut next_try = Instant::now();
    let mut nonce = 0u64;
    loop {
        match rx.recv_timeout(Duration::from_secs(2)) {
            Ok(Message::Fps(value)) => fps = Some(value),
            Ok(Message::Card(mb)) => card = Some(mb),
            Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
        if pipe.is_none() {
            if Instant::now() < next_try {
                continue;
            }
            next_try = Instant::now() + RETRY;
            pipe = connect();
            shown = None;
        }
        let Some(open) = pipe.as_mut() else { continue };
        let text = (lines.details(fps), lines.state(card));
        if shown.as_ref() == Some(&text) || (shown.is_some() && sent.elapsed() < EVERY) {
            continue;
        }
        nonce += 1;
        let command = json!({
            "cmd": "SET_ACTIVITY",
            "args": { "pid": std::process::id(), "activity": activity(&text.0, &text.1, started) },
            "nonce": nonce.to_string(),
        });
        match send(open.as_mut(), 1, &command).and_then(|()| recv(open.as_mut())) {
            Ok((_, reply)) if reply.get("evt").and_then(Value::as_str) == Some("ERROR") => {
                eprintln!("fernet: Discord did not take the status: {reply}");
                shown = Some(text);
                sent = Instant::now();
            }
            Ok(_) => {
                shown = Some(text);
                sent = Instant::now();
            }
            Err(error) => {
                eprintln!("fernet: Discord closed ({error}); trying again later");
                pipe = None;
            }
        }
    }
    if let Some(mut open) = pipe {
        nonce += 1;
        let clear = json!({ "cmd": "SET_ACTIVITY", "args": { "pid": std::process::id() }, "nonce": nonce.to_string() });
        if send(open.as_mut(), 1, &clear).is_ok() {
            let _ = recv(open.as_mut());
        }
    }
}

fn activity(details: &str, state: &str, started: u64) -> Value {
    let mut activity = json!({
        "type": 0,
        "details": details,
        "state": state,
        "timestamps": { "start": started },
        "assets": {
            "large_image": "logo",
            "large_text": format!("FERNET {}", env!("CARGO_PKG_VERSION")),
            "small_image": "aguila",
            "small_text": "Motor FERNET",
        },
        "instance": false,
    });
    if !crate::updater::REPO.is_empty() {
        activity["buttons"] = json!([{
            "label": "GitHub",
            "url": format!("https://github.com/{}/releases/latest", crate::updater::REPO),
        }]);
    }
    activity
}

/// Opens Discord's pipe and says hello; `None` if Discord is not running or
/// does not know the application.
fn connect() -> Option<Box<dyn Pipe>> {
    for n in 0..10 {
        let Some(mut pipe) = open(n) else { continue };
        if send(pipe.as_mut(), 0, &json!({ "v": 1, "client_id": APP_ID })).is_err() {
            continue;
        }
        match recv(pipe.as_mut()) {
            Ok((1, reply)) if reply.get("evt").and_then(Value::as_str) == Some("READY") => {
                eprintln!("fernet: Discord status on (pipe {n})");
                return Some(pipe);
            }
            Ok((_, reply)) => {
                eprintln!("fernet: Discord refused the application: {reply}");
                return None;
            }
            Err(_) => {}
        }
    }
    None
}

#[cfg(windows)]
fn open(n: u32) -> Option<Box<dyn Pipe>> {
    let path = format!(r"\\.\pipe\discord-ipc-{n}");
    let file = std::fs::OpenOptions::new().read(true).write(true).open(path).ok()?;
    Some(Box::new(file))
}

#[cfg(unix)]
fn open(n: u32) -> Option<Box<dyn Pipe>> {
    let dirs = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"]
        .iter()
        .filter_map(|name| std::env::var_os(name))
        .map(std::path::PathBuf::from)
        .chain([std::path::PathBuf::from("/tmp")]);
    for dir in dirs {
        for sub in ["", "app/com.discordapp.Discord", "snap.discord"] {
            let path = dir.join(sub).join(format!("discord-ipc-{n}"));
            if let Ok(stream) = std::os::unix::net::UnixStream::connect(path) {
                return Some(Box::new(stream));
            }
        }
    }
    None
}

#[cfg(not(any(windows, unix)))]
fn open(_: u32) -> Option<Box<dyn Pipe>> {
    None
}

/// One frame: operation and length (little endian), then the JSON.
fn send(pipe: &mut dyn Pipe, op: u32, body: &Value) -> io::Result<()> {
    let bytes = serde_json::to_vec(body).map_err(io::Error::other)?;
    let length = u32::try_from(bytes.len()).map_err(io::Error::other)?;
    let mut frame = Vec::with_capacity(8 + bytes.len());
    frame.extend_from_slice(&op.to_le_bytes());
    frame.extend_from_slice(&length.to_le_bytes());
    frame.extend_from_slice(&bytes);
    pipe.write_all(&frame)?;
    pipe.flush()
}

fn recv(pipe: &mut dyn Pipe) -> io::Result<(u32, Value)> {
    let mut head = [0u8; 8];
    pipe.read_exact(&mut head)?;
    let op = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
    let length = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
    if length > 1 << 20 {
        return Err(io::Error::other("Discord frame too large"));
    }
    let mut body = vec![0u8; length];
    pipe.read_exact(&mut body)?;
    Ok((op, serde_json::from_slice(&body).unwrap_or(Value::Null)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_round_trip() {
        let mut buffer = std::io::Cursor::new(Vec::new());
        send(&mut buffer, 1, &json!({ "evt": "READY" })).unwrap();
        buffer.set_position(0);
        let (op, body) = recv(&mut buffer).unwrap();
        assert_eq!(op, 1);
        assert_eq!(body["evt"], "READY");
    }

    #[test]
    fn lines_read_well() {
        let lines = Lines { gpu: Some("GeForce RTX 2060".into()), height: height("1920x1080") };
        assert_eq!(lines.details(None), "Cargando · 1080p");
        assert_eq!(lines.details(Some(34.6)), "35 fps · 1080p");
        assert_eq!(lines.state(Some(10649.6)), "GeForce RTX 2060 · 10,4 GB de VRAM");
        assert_eq!(lines.state(None), "GeForce RTX 2060");
        assert_eq!(height("default"), None);
    }

    #[test]
    fn card_name_is_short() {
        assert_eq!(short_gpu("NVIDIA GeForce RTX 2060"), "GeForce RTX 2060");
        assert_eq!(short_gpu("AMD Radeon RX 6600"), "AMD Radeon RX 6600");
    }
}
