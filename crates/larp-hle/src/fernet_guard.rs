//! FERNET: holds a frame rate in heavy places ("guardián de 30 fps").
//!
//! With `FERNET_FPS_GUARD=30` (the launcher's "Sostener 30 fps" option), a
//! thread of ours watches the frames a second and the card's busy share once
//! a second. Below the target, it lowers the draw distance scale
//! (`draw_scale`: object and grass detail distances, culling of small
//! objects) one step of ten points, down to `FLOOR_STEPS` below the player's
//! own value and never under 40%; with room again (well over the target, or
//! the card idle part of the time under a frame cap) it gives the steps
//! back. The change is live and never saved: `settings.ini` keeps the
//! player's value. A change of `draw_scale` in F10 becomes the new base, and
//! the F12 test runs without the guard.
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use larp_gpu::overlay;

use crate::settings::{bench_set, guard_view};

const KEY: &str = "draw_scale";
/// Steps of ten points the guard may take off the player's value.
const FLOOR_STEPS: usize = 3;
/// The lowest scale the guard gives.
const FLOOR: f64 = 0.40;
/// Time after a change before the next look (the scene settles).
const SETTLE_DOWN: Duration = Duration::from_secs(4);
const SETTLE_UP: Duration = Duration::from_secs(8);

static STARTED: AtomicBool = AtomicBool::new(false);
/// The player's value while the guard holds a lower one (for [`give_back`]).
static LOWERED_FROM: Mutex<Option<&'static str>> = Mutex::new(None);

/// Gives the player's value back now, if the guard holds a lower one: the
/// F12 test measures the player's own settings.
pub fn give_back() {
    let Some(text) = LOWERED_FROM.lock().ok().and_then(|mut l| l.take()) else { return };
    if bench_set(KEY, text).is_ok() {
        println!("fernet-guard   distancia {text} de vuelta (prueba F12)");
    }
}

/// Records whether the guard now holds a value under the player's.
fn note(choices: &[(&'static str, f64)], base: usize, given: usize) {
    if let Ok(mut l) = LOWERED_FROM.lock() {
        *l = (given < base).then(|| choices[base].0);
    }
}

/// The target, from `FERNET_FPS_GUARD` (a number of frames a second; `0`,
/// `off` or nothing: no guard).
fn target() -> Option<f64> {
    let text = std::env::var("FERNET_FPS_GUARD").ok()?;
    let fps: f64 = text.trim().parse().ok()?;
    (10.0..=240.0).contains(&fps).then_some(fps)
}

/// Starts the guard once, if asked for.
pub fn start() {
    let Some(fps) = target() else { return };
    if STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let _ = thread::Builder::new().name("fernet-guard".into()).spawn(move || run(fps));
}

/// Frames a second over `window`, and the card's busy share at its end.
fn sample(window: Duration) -> (f64, f32) {
    let p0 = overlay::perf::presents_total();
    let t0 = Instant::now();
    thread::sleep(window);
    let frames = overlay::perf::presents_total().saturating_sub(p0);
    let fps = frames as f64 / t0.elapsed().as_secs_f64();
    (fps, overlay::perf::card_busy().unwrap_or(f32::NAN))
}

/// The index of the choice nearest `value`.
fn nearest(choices: &[(&'static str, f64)], value: f64) -> usize {
    choices
        .iter()
        .enumerate()
        .min_by(|a, b| (a.1.1 - value).abs().total_cmp(&(b.1.1 - value).abs()))
        .map_or(0, |(i, _)| i)
}

fn run(target: f64) {
    println!("fernet-guard   sosteniendo {target:.0} fps con la distancia de dibujado (FERNET_FPS_GUARD)");
    // The game's first frames: wait for a running title.
    while overlay::perf::presents_total() < 600 {
        thread::sleep(Duration::from_secs(2));
    }
    // The player's own value (index), and the one the guard last gave.
    let mut base: Option<usize> = None;
    let mut given: Option<usize> = None;
    let mut low = 0u32;
    let mut high = 0u32;
    // Looks in a row that found a value the guard did not give.
    let mut foreign = 0u32;
    loop {
        let (fps, busy) = sample(Duration::from_secs(1));
        if crate::fernet_bench::running() {
            // F12 measures the player's own settings; start over after it.
            give_back();
            base = None;
            given = None;
            low = 0;
            high = 0;
            thread::sleep(Duration::from_secs(2));
            continue;
        }
        let Some((choices, value)) = guard_view(KEY) else {
            thread::sleep(Duration::from_secs(5));
            continue;
        };
        let Some(value) = value else { continue };
        let now = nearest(&choices, value);
        // A value the guard did not give, twice in a row (a change of ours
        // can wait a moment in the settings manager's queue), is the
        // player's (F10): the new base.
        if given != Some(now) {
            foreign += 1;
            if base.is_none() || foreign >= 2 {
                if base.is_some() {
                    println!("fernet-guard   nueva base {} (cambiada en F10)", choices[now].0);
                }
                base = Some(now);
                given = Some(now);
                foreign = 0;
                note(&choices, now, now);
            } else {
                continue;
            }
        } else {
            foreign = 0;
        }
        let Some(base_i) = base else { continue };
        let floor = base_i.saturating_sub(FLOOR_STEPS).max(nearest(&choices, FLOOR));
        // Ignore pauses, menus and loading: nearly nothing presented.
        if fps < 5.0 {
            low = 0;
            high = 0;
            continue;
        }
        let room = fps > target + 5.0 || (fps >= target - 0.5 && busy.is_finite() && busy < 75.0);
        if fps < target - 1.0 {
            low += 1;
            high = 0;
        } else if room {
            high += 1;
            low = 0;
        } else {
            low = 0;
            high = 0;
        }
        // Three seconds short: one step down.
        if low >= 3 && now > floor {
            let to = now - 1;
            if bench_set(KEY, choices[to].0).is_ok() {
                println!("fernet-guard   {fps:.1} fps (placa {busy:.0}%): distancia {} -> {}", choices[now].0, choices[to].0);
                given = Some(to);
                note(&choices, base_i, to);
            }
            low = 0;
            thread::sleep(SETTLE_DOWN);
        // Six seconds with room: one step back up, never over the base.
        } else if high >= 6 && now < base_i {
            let to = now + 1;
            if bench_set(KEY, choices[to].0).is_ok() {
                println!("fernet-guard   {fps:.1} fps (placa {busy:.0}%): distancia {} -> {}", choices[now].0, choices[to].0);
                given = Some(to);
                note(&choices, base_i, to);
            }
            high = 0;
            thread::sleep(SETTLE_UP);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_choice() {
        let choices = [("40%", 0.4), ("50%", 0.5), ("60%", 0.6), ("70%", 0.7)];
        assert_eq!(nearest(&choices, 0.7), 3);
        assert_eq!(nearest(&choices, 0.52), 1);
        assert_eq!(nearest(&choices, 0.0), 0);
    }
}
