//! Where `card/System/btaudio.sh` says a Bluetooth headset is ready to play.

use std::path::{Path, PathBuf};

/// The route file btaudio.sh keeps while a paired headset is connected.
pub fn route_file() -> PathBuf {
    let run = std::env::var_os("SLOT_RUN").unwrap_or_else(|| "/run".into());
    Path::new(&run).join("slotbt.audio")
}

/// The connected headset's address, if the route file names one.
pub fn connected_headset(route: &Path) -> Option<String> {
    address(&std::fs::read_to_string(route).ok()?)
}

/// A Bluetooth address exactly as BlueZ writes it. It becomes part of an ALSA device
/// name, so nothing else is let through.
pub fn address(text: &str) -> Option<String> {
    let text = text.trim();
    let well_formed = text.len() == 17
        && text.bytes().enumerate().all(|(i, b)| match i % 3 {
            2 => b == b':',
            _ => b.is_ascii_digit() || (b'A'..=b'F').contains(&b),
        });
    well_formed.then(|| text.to_string())
}

/// BlueALSA's playback device for a headset.
pub fn device(address: &str) -> String {
    format!("bluealsa:DEV={address},PROFILE=a2dp")
}

/// How many times in a row the headset may refuse to open before play goes back to the
/// speaker.
const GIVE_UP_AFTER: u8 = 3;

/// Which headset the audio thread should play to, given what btaudio.sh reports and how
/// the headset has behaved. A headset that will not open is left alone until the report
/// changes, so a broken link costs a moment of silence, not the sound.
#[derive(Debug, Default)]
pub struct Route {
    seen: Option<String>,
    fails: u8,
    refused: bool,
}

impl Route {
    /// Takes the latest report. True when the output has to be reopened.
    pub fn see(&mut self, now: Option<String>) -> bool {
        if now == self.seen {
            return false;
        }
        let before = self.headset().map(str::to_string);
        self.seen = now;
        self.fails = 0;
        self.refused = false;
        before.as_deref() != self.headset()
    }

    pub fn headset(&self) -> Option<&str> {
        match self.refused {
            true => None,
            false => self.seen.as_deref(),
        }
    }

    /// The headset would not open or take sound. True when that was once too often and
    /// play falls back to the speaker.
    pub fn failed(&mut self) -> bool {
        if self.headset().is_none() {
            return false;
        }
        self.fails += 1;
        self.refused = self.fails >= GIVE_UP_AFTER;
        self.refused
    }

    pub fn opened(&mut self) {
        self.fails = 0;
    }
}
