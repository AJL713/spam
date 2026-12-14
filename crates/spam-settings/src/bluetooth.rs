//! Bluetooth audio, as the menu sees it. `card/System/btaudio.sh` does the work: this
//! module reads the state it leaves behind and runs its slow commands off the UI thread.

use crate::{conf, SPAM_CONF};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;

const KEY: &str = "bluetooth";
const SCRIPT: &str = "System/btaudio.sh";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Headset {
    pub mac: String,
    pub name: String,
}

/// A snapshot for the menu. Reading it touches only small files, never the radio.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BtView {
    pub enabled: bool,
    pub paired: Vec<Headset>,
    /// Address of the headset audio is playing to.
    pub connected: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BtEvent {
    /// A scan finished with these headsets in pairing mode, none of them paired yet.
    Found(Vec<Headset>),
    ScanFailed,
    Paired(bool),
    Forgot(bool),
    /// A connect or disconnect the player asked for has finished.
    Linked(bool),
}

pub fn is_mac(text: &str) -> bool {
    let b = text.as_bytes();
    b.len() == 17
        && b.iter().enumerate().all(|(i, c)| match i % 3 {
            2 => *c == b':',
            _ => c.is_ascii_digit() || (b'A'..=b'F').contains(c),
        })
}

/// `bluetoothctl devices` prints `Device AA:BB:CC:DD:EE:FF Name`. A device that has not
/// said its name is listed under its address with dashes, which is no use in a menu.
pub fn parse_devices(listing: &str) -> Vec<Headset> {
    listing
        .lines()
        .filter_map(|line| {
            let (mac, name) = line.strip_prefix("Device ")?.split_once(' ')?;
            let name = name.trim();
            let unnamed = name.replace('-', ":").eq_ignore_ascii_case(mac);
            (is_mac(mac) && !name.is_empty() && !unnamed).then(|| Headset {
                mac: mac.to_string(),
                name: name.to_string(),
            })
        })
        .collect()
}

/// BlueZ keeps one folder per known device with an `info` file, so no daemon is needed. A
/// device is paired once `btaudio.sh pair` has trusted it, which it does only after BlueZ
/// reports the pairing: a pairing that was refused leaves the folder without `Trusted=true`.
fn paired(store: &Path) -> Vec<Headset> {
    let mut found = Vec::new();
    for adapter in fs::read_dir(store).into_iter().flatten().flatten() {
        for device in fs::read_dir(adapter.path()).into_iter().flatten().flatten() {
            let mac = device.file_name().to_string_lossy().into_owned();
            let Ok(info) = fs::read_to_string(device.path().join("info")) else {
                continue;
            };
            if is_mac(&mac) && info.lines().any(|line| line.trim() == "Trusted=true") {
                let name = conf::get(&info, "Name").unwrap_or_else(|| mac.clone());
                found.push(Headset { mac, name });
            }
        }
    }
    found.sort_by(|a, b| a.mac.cmp(&b.mac));
    found
}

pub struct Bluetooth {
    card: PathBuf,
    store: PathBuf,
    route: PathBuf,
    busy: Arc<AtomicBool>,
    sender: Sender<BtEvent>,
    events: Receiver<BtEvent>,
}

impl Bluetooth {
    pub fn new(card: &Path) -> Self {
        Self::at(
            card,
            Path::new("/var/lib/bluetooth"),
            Path::new("/run/slotbt.audio"),
        )
    }

    pub fn at(card: &Path, store: &Path, route: &Path) -> Self {
        let (sender, events) = mpsc::channel();
        Self {
            card: card.to_path_buf(),
            store: store.to_path_buf(),
            route: route.to_path_buf(),
            busy: Arc::new(AtomicBool::new(false)),
            sender,
            events,
        }
    }

    pub fn enabled(&self) -> bool {
        conf::get(&conf::read(&self.card.join(SPAM_CONF)), KEY).as_deref() != Some("off")
    }

    pub fn view(&self) -> BtView {
        BtView {
            enabled: self.enabled(),
            paired: paired(&self.store),
            connected: fs::read_to_string(&self.route)
                .ok()
                .map(|mac| mac.trim().to_string())
                .filter(|mac| is_mac(mac)),
        }
    }

    /// Saves the switch and has the script act on it now, not at its next ten-second pass.
    pub fn set_enabled(&self, on: bool) -> io::Result<()> {
        let value = (!on).then_some("off");
        conf::update(&self.card.join(SPAM_CONF), KEY, value)?;
        self.run(&["once"], |_| None);
        Ok(())
    }

    /// One slow command at a time: the scripts share a single radio.
    pub fn busy(&self) -> bool {
        self.busy.load(Ordering::Acquire)
    }

    pub fn scan(&self) -> bool {
        let known: Vec<String> = paired(&self.store).into_iter().map(|h| h.mac).collect();
        self.run(&["scan"], move |out| {
            Some(match out {
                Some(listing) => BtEvent::Found(
                    parse_devices(&listing)
                        .into_iter()
                        .filter(|h| !known.contains(&h.mac))
                        .collect(),
                ),
                None => BtEvent::ScanFailed,
            })
        })
    }

    pub fn pair(&self, mac: &str) -> bool {
        self.run(&["pair", mac], |out| Some(BtEvent::Paired(out.is_some())))
    }

    /// Searches and pairs the first unpaired headset found, for menus with no room for a
    /// list. Reports `Found` with nothing when no headset was in pairing mode.
    pub fn quick_pair(&self) -> bool {
        self.run(&["quickpair"], |out| {
            Some(match out.as_deref().map(str::trim) {
                Some("none") => BtEvent::Found(Vec::new()),
                Some(_) => BtEvent::Paired(true),
                None => BtEvent::Paired(false),
            })
        })
    }

    pub fn connect(&self, mac: &str) -> bool {
        self.run(&["connect", mac], |out| {
            Some(BtEvent::Linked(out.is_some()))
        })
    }

    /// Sends sound back to the speaker. The headset stays paired.
    pub fn disconnect(&self, mac: &str) -> bool {
        self.run(&["disconnect", mac], |out| {
            Some(BtEvent::Linked(out.is_some()))
        })
    }

    pub fn forget(&self, mac: &str) -> bool {
        self.run(&["forget", mac], |out| Some(BtEvent::Forgot(out.is_some())))
    }

    pub fn take(&self) -> Option<BtEvent> {
        self.events.try_recv().ok()
    }

    /// Runs `btaudio.sh` on its own thread and reports through `done`, which gets the
    /// script's output when it succeeded. Returns false when another command is running.
    fn run(
        &self,
        args: &[&str],
        done: impl FnOnce(Option<String>) -> Option<BtEvent> + Send + 'static,
    ) -> bool {
        if self.busy.swap(true, Ordering::AcqRel) {
            return false;
        }
        // The card is mounted noexec, so the script goes through the shell.
        let mut command = Command::new("/bin/sh");
        command
            .arg(self.card.join(SCRIPT))
            .args(args)
            .env("SLOT_ROOT", &self.card);
        let (busy, sender) = (self.busy.clone(), self.sender.clone());
        let work = move || {
            let out = command
                .output()
                .ok()
                .filter(|out| out.status.success())
                .map(|out| String::from_utf8_lossy(&out.stdout).into_owned());
            busy.store(false, Ordering::Release);
            if let Some(event) = done(out) {
                let _ = sender.send(event);
            }
        };
        let spawned = std::thread::Builder::new()
            .name("spam-btaudio".into())
            .spawn(work);
        if spawned.is_err() {
            self.busy.store(false, Ordering::Release);
        }
        spawned.is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn card(name: &str) -> PathBuf {
        let card = std::env::temp_dir().join(format!("spam-bt-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&card);
        fs::create_dir_all(card.join("System")).unwrap();
        card
    }

    fn wait(bt: &Bluetooth) -> BtEvent {
        let start = Instant::now();
        loop {
            if let Some(event) = bt.take() {
                return event;
            }
            assert!(start.elapsed() < Duration::from_secs(10), "no event");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn addresses_are_upper_case_hex_pairs() {
        assert!(is_mac("AA:BB:CC:00:11:22"));
        for bad in [
            "aa:bb:cc:00:11:22",
            "AA:BB:CC:00:11",
            "AA-BB-CC-00-11-22",
            "",
        ] {
            assert!(!is_mac(bad), "{bad}");
        }
    }

    #[test]
    fn a_scan_listing_keeps_only_named_devices() {
        let listing = "Device AA:BB:CC:00:11:22 AirPods Pro\n\
                       Device 11:22:33:44:55:66 11-22-33-44-55-66\n\
                       [CHG] Controller 00:00:00:00:00:00 Discovering: no\n";
        assert_eq!(
            parse_devices(listing),
            [Headset {
                mac: "AA:BB:CC:00:11:22".into(),
                name: "AirPods Pro".into()
            }]
        );
    }

    #[test]
    fn the_view_reads_the_switch_pairings_and_route() {
        let card = card("view");
        let device = card.join("store/00:11:22:33:44:55/AA:BB:CC:00:11:22");
        fs::create_dir_all(&device).unwrap();
        fs::write(
            device.join("info"),
            "[General]\nName=AirPods Pro\nTrusted=true\n",
        )
        .unwrap();
        let refused = card.join("store/00:11:22:33:44:55/11:22:33:44:55:66");
        fs::create_dir_all(&refused).unwrap();
        fs::write(refused.join("info"), "[General]\nName=Never Paired\n").unwrap();
        fs::create_dir_all(card.join("store/00:11:22:33:44:55/cache")).unwrap();
        fs::write(card.join("route"), "AA:BB:CC:00:11:22\n").unwrap();
        let bt = Bluetooth::at(&card, &card.join("store"), &card.join("route"));
        let view = bt.view();
        assert!(view.enabled);
        assert_eq!(view.paired.len(), 1);
        assert_eq!(view.paired[0].name, "AirPods Pro");
        assert_eq!(view.connected.as_deref(), Some("AA:BB:CC:00:11:22"));
        conf::update(&card.join(SPAM_CONF), KEY, Some("off")).unwrap();
        assert!(!bt.view().enabled);
        let _ = fs::remove_dir_all(card);
    }

    #[test]
    fn a_scan_reports_unpaired_headsets_and_frees_the_radio() {
        let card = card("scan");
        fs::write(
            card.join(SCRIPT),
            "[ \"$1\" = scan ] && echo 'Device AA:BB:CC:00:11:22 Buds'\n",
        )
        .unwrap();
        let bt = Bluetooth::at(&card, &card.join("store"), &card.join("route"));
        assert!(bt.scan());
        match wait(&bt) {
            BtEvent::Found(found) => assert_eq!(found[0].name, "Buds"),
            other => panic!("{other:?}"),
        }
        assert!(!bt.busy());
        let _ = fs::remove_dir_all(card);
    }

    #[test]
    fn a_failing_script_is_reported() {
        let card = card("fail");
        fs::write(card.join(SCRIPT), "exit 1\n").unwrap();
        let bt = Bluetooth::at(&card, &card.join("store"), &card.join("route"));
        assert!(bt.scan());
        assert_eq!(wait(&bt), BtEvent::ScanFailed);
        assert!(bt.pair("AA:BB:CC:00:11:22"));
        assert_eq!(wait(&bt), BtEvent::Paired(false));
        let _ = fs::remove_dir_all(card);
    }
}
