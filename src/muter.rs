//! Keeps the crew chief quiet while you're talking, so it doesn't speak over
//! you. Works on whatever is playing under the names CrewChief or PitChief.

use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const NAMES: [&str; 3] = ["CrewChief", "PitChief", "crewchief"];

/// Sink inputs (index) belonging to the chief, from pactl's listing.
pub fn chief_streams(listing: &str) -> Vec<u32> {
    let mut out = vec![];
    let mut idx: Option<u32> = None;
    let mut is_chief = false;
    for line in listing.lines().chain(std::iter::once("Sink Input #")) {
        let t = line.trim();
        if let Some(n) = t.strip_prefix("Sink Input #") {
            if let (Some(i), true) = (idx, is_chief) {
                out.push(i);
            }
            idx = n.trim().parse().ok();
            is_chief = false;
        } else if t.starts_with("application.name") || t.starts_with("application.process.binary") || t.starts_with("media.name") {
            if NAMES.iter().any(|n| t.contains(n)) {
                is_chief = true;
            }
        }
    }
    out
}

fn set_mute(on: bool) {
    let Ok(out) = Command::new("pactl").args(["list", "sink-inputs"]).env("LC_ALL", "C").output() else { return };
    for i in chief_streams(&String::from_utf8_lossy(&out.stdout)) {
        let _ = Command::new("pactl").args(["set-sink-input-mute", &i.to_string(), if on { "1" } else { "0" }]).output();
    }
}

#[derive(Clone, Default)]
pub struct Muter {
    until: Arc<Mutex<Option<Instant>>>,
    muted: Arc<Mutex<bool>>,
}

impl Muter {
    /// Keeps the chief muted for this long (extending if already muted).
    pub fn hold(&self, secs: u32) {
        *self.until.lock().unwrap() = Some(Instant::now() + Duration::from_secs(secs as u64));
        let mut m = self.muted.lock().unwrap();
        if !*m {
            *m = true;
            set_mute(true);
        }
    }
    pub fn release(&self) {
        *self.until.lock().unwrap() = None;
        let mut m = self.muted.lock().unwrap();
        if *m {
            *m = false;
            set_mute(false);
        }
    }
    /// Call now and then: lets go once the hold has run out.
    pub fn tick(&self) {
        let expired = self.until.lock().unwrap().map(|u| Instant::now() >= u).unwrap_or(false);
        if expired {
            self.release();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn picks_out_the_chiefs_streams() {
        let listing = "Sink Input #12\n\tDriver: PipeWire\n\tProperties:\n\t\tapplication.name = \"Firefox\"\nSink Input #15\n\tProperties:\n\t\tapplication.name = \"PitChief\"\nSink Input #19\n\tProperties:\n\t\tapplication.process.binary = \"CrewChiefV4.exe\"\n\t\tmedia.name = \"wine\"\n";
        assert_eq!(chief_streams(listing), vec![15, 19]);
        assert!(chief_streams("").is_empty());
    }
}
