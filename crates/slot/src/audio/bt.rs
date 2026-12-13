//! Where `card/System/btaudio.sh` says a Bluetooth headset is ready to play.

use std::ffi::c_long;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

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

/// The file btaudio.sh keeps beside the route while the headset takes absolute volume.
pub fn volume_file(route: &Path) -> PathBuf {
    route.with_extension("volume")
}

/// True when btaudio.sh found that the connected headset sets its own volume on request.
pub fn headset_takes_volume(file: &Path) -> bool {
    std::fs::read_to_string(file).is_ok_and(|text| text.trim() == "headset")
}

/// True while the headset has the volume: samples go out at full scale and the volume
/// buttons move the headset. Only the audio thread sets it.
static HEADSET_VOLUME: AtomicBool = AtomicBool::new(false);

/// The volume the player chose, 0 to 100, for the audio thread to pass to the headset.
static WANTED: AtomicU8 = AtomicU8::new(100);

pub fn want_volume(level: u8) {
    WANTED.store(level.min(100), Ordering::Relaxed);
}

pub fn wanted_volume() -> u8 {
    WANTED.load(Ordering::Relaxed)
}

pub fn set_headset_volume(on: bool) {
    HEADSET_VOLUME.store(on, Ordering::Relaxed);
}

pub fn headset_volume() -> bool {
    HEADSET_VOLUME.load(Ordering::Relaxed)
}

/// The volume to scale samples by. With the headset in charge that is all of it, so the
/// level is applied once, in the headset, not twice. Mute still silences the samples.
pub fn sample_level(headset: bool, level: u8) -> u8 {
    match (headset, level) {
        (true, 1..) => 100,
        _ => level,
    }
}

/// A 0 to 100 level on a mixer control that runs from `min` to `max` (0 to 127 for A2DP).
/// The headset applies its own loudness curve, so the steps are even.
pub fn mixer_step(level: u8, min: c_long, max: c_long) -> c_long {
    let span = (max - min).max(0);
    min + (span * c_long::from(level.min(100)) + 50) / 100
}

/// BlueALSA names a headset's playback control after the headset, ending in "A2DP".
pub fn is_playback_control(name: &str) -> bool {
    name.trim_end().ends_with("A2DP")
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
