//! `Config/power.conf`, read by `sleep.sh`, `lid.sh` and the CPU governor code.

use crate::conf;
use std::io;
use std::path::{Path, PathBuf};

pub const POWER_CONF: &str = "Config/power.conf";

/// Longest wait `lid.sh` accepts before powering off, in minutes.
pub const MAX_OFF_AFTER_MIN: u16 = 1440;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PowerConf {
    /// Suspend to RAM when the lid closes. Off keeps slot's screen-off doze.
    pub suspend: bool,
    /// Minutes asleep before powering off. `None` follows slot's Lid Power Off setting.
    pub off_after_min: Option<u16>,
    /// Let opening the lid wake the device, at the cost of more drain asleep.
    pub lid_wake: bool,
    /// Let slot move the CPU governor between schedutil and performance.
    pub cpu_scaling: bool,
    /// Stay awake with the lid shut until RetroAchievements has finished syncing.
    pub sync_before_sleep: bool,
}

impl Default for PowerConf {
    fn default() -> Self {
        Self {
            suspend: true,
            off_after_min: None,
            lid_wake: false,
            cpu_scaling: true,
            sync_before_sleep: true,
        }
    }
}

/// The file slot keeps while it stays awake for a sync. `sleep.sh` and `lid.sh` wait on it.
pub fn sync_busy_file() -> PathBuf {
    let run = std::env::var_os("AGS_RUN").unwrap_or_else(|| "/run".into());
    PathBuf::from(run).join("spam-sync.busy")
}

/// Creates or removes the busy file. A failure only means the scripts do not wait.
pub fn set_sync_busy(file: &Path, busy: bool) {
    let _ = match busy {
        true => std::fs::write(file, b""),
        false => std::fs::remove_file(file),
    };
}

fn path(card: &Path) -> PathBuf {
    card.join(POWER_CONF)
}

fn flag(on: bool) -> &'static str {
    match on {
        true => "on",
        false => "off",
    }
}

impl PowerConf {
    pub fn parse(text: &str) -> Self {
        let is = |key: &str, value: &str| conf::get(text, key).as_deref() == Some(value);
        Self {
            suspend: !is("suspend", "off"),
            off_after_min: conf::get(text, "off_after_min")
                .and_then(|m| m.parse().ok())
                .filter(|m| (1..=MAX_OFF_AFTER_MIN).contains(m)),
            lid_wake: is("lid_wake", "on"),
            cpu_scaling: !is("cpu_scaling", "off"),
            sync_before_sleep: !is("sync_before_sleep", "off"),
        }
    }

    pub fn load(card: &Path) -> Self {
        Self::parse(&conf::read(&path(card)))
    }

    /// Writes only what differs from the defaults, so an untouched card keeps no file lines.
    pub fn save(&self, card: &Path) -> io::Result<()> {
        let default = Self::default();
        let minutes = self.off_after_min.map(|m| m.to_string());
        let mut text = conf::read(&path(card));
        for (key, value) in [
            (
                "suspend",
                (self.suspend != default.suspend).then(|| flag(self.suspend)),
            ),
            ("off_after_min", minutes.as_deref()),
            (
                "lid_wake",
                (self.lid_wake != default.lid_wake).then(|| flag(self.lid_wake)),
            ),
            (
                "cpu_scaling",
                (self.cpu_scaling != default.cpu_scaling).then(|| flag(self.cpu_scaling)),
            ),
            (
                "sync_before_sleep",
                (self.sync_before_sleep != default.sync_before_sleep)
                    .then(|| flag(self.sync_before_sleep)),
            ),
        ] {
            text = conf::set(&text, key, value);
        }
        conf::write(&path(card), &text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_file_means_the_defaults() {
        assert_eq!(PowerConf::parse(""), PowerConf::default());
    }

    #[test]
    fn it_reads_what_the_scripts_read() {
        let conf = PowerConf::parse(
            "suspend=off\noff_after_min=120\nlid_wake=on\ncpu_scaling=off\nsync_before_sleep=off\n",
        );
        assert_eq!(
            conf,
            PowerConf {
                suspend: false,
                off_after_min: Some(120),
                lid_wake: true,
                cpu_scaling: false,
                sync_before_sleep: false,
            }
        );
    }

    #[test]
    fn a_wait_the_lid_script_refuses_is_ignored() {
        for bad in ["0", "soon", "1441", "-5"] {
            let conf = PowerConf::parse(&format!("off_after_min={bad}\n"));
            assert_eq!(conf.off_after_min, None, "{bad}");
        }
    }

    #[test]
    fn saving_round_trips_and_keeps_unknown_lines() {
        let card = std::env::temp_dir().join(format!("spam-power-{}", std::process::id()));
        conf::write(&card.join(POWER_CONF), "# notes\nfuture=1\nsuspend=off\n").unwrap();
        let mut conf = PowerConf::load(&card);
        assert!(!conf.suspend);
        conf.suspend = true;
        conf.off_after_min = Some(240);
        conf.save(&card).unwrap();
        assert_eq!(
            conf::read(&card.join(POWER_CONF)),
            "# notes\nfuture=1\noff_after_min=240\n"
        );
        assert_eq!(PowerConf::load(&card), conf);
        let _ = std::fs::remove_dir_all(card);
    }
}
