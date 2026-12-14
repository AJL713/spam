//! The settings spam adds to slot's menu: Bluetooth audio, sleep, the boot logo and the
//! RetroAchievements account. `App` forwards these rows here, so slot's own menu code
//! stays close to upstream and the rows can be read in one place.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::networks::{Line, NetScreen};
use slot_achievements::{Account, SyncStatus};
use slot_ui::{QuickRow, QuickValue, SPAM_TEXT_ROWS};
use spam_settings::{Bluetooth, BootLogo, BtEvent, BtView, Headset, PowerConf};

/// How often an open Bluetooth page looks at the headset state again.
const REFRESH_MS: f64 = 1000.0;
/// The logo is installed once the picker has rested, not on every step through it.
const LOGO_REST_MS: f64 = 1500.0;
/// Longest name shown as a value, so it fits beside its label.
const NAME_SHOWN: usize = 16;

static LOGO_INSTALLING: AtomicBool = AtomicBool::new(false);

/// A text entry a row asks `App` to open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    Username,
    Password,
}

pub struct SpamMenu {
    card: Option<PathBuf>,
    power: PowerConf,
    logo: BootLogo,
    logo_due: Option<f64>,
    bluetooth: Option<Bluetooth>,
    bt: BtView,
    /// Headsets the last search found that are not paired yet.
    found: Vec<Headset>,
    bt_note: &'static str,
    /// The headset being paired, shown as such in the list.
    pairing: Option<String>,
    /// The paired headset whose row was pressed once. A second press forgets it.
    forgetting: Option<String>,
    refreshed: f64,
    account: Account,
    /// The account changed since slot started, so the running service is out of date.
    account_changed: bool,
    sync: SyncStatus,
}

impl Default for SpamMenu {
    fn default() -> Self {
        Self {
            card: None,
            power: PowerConf::default(),
            logo: BootLogo::SpamFull,
            logo_due: None,
            bluetooth: None,
            bt: BtView::default(),
            found: Vec::new(),
            bt_note: "",
            pairing: None,
            forgetting: None,
            refreshed: 0.0,
            account: Account::default(),
            account_changed: false,
            sync: SyncStatus::Disabled,
        }
    }
}

fn shortened(name: &str) -> String {
    match name.chars().count() > NAME_SHOWN {
        true => {
            let head: String = name.chars().take(NAME_SHOWN - 3).collect();
            format!("{head}...")
        }
        false => name.to_string(),
    }
}

/// A row of the Headsets list: paired headsets first, then what a search found, then the
/// row that starts a search.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HeadsetRow {
    Paired(Headset),
    Found(Headset),
    Search,
}

pub const SEARCH_LABEL: &str = "Search for Headsets";

fn stepped(at: usize, len: usize, right: bool) -> usize {
    match (len, right) {
        (0, _) => 0,
        (n, true) => (at + 1) % n,
        (n, false) => (at + n - 1) % n,
    }
}

impl SpamMenu {
    pub fn load(card: &Path) -> Self {
        let bluetooth = Bluetooth::new(card);
        Self {
            card: Some(card.to_path_buf()),
            power: PowerConf::load(card),
            logo: BootLogo::load(card),
            bt: bluetooth.view(),
            bluetooth: Some(bluetooth),
            account: Account::load(card),
            ..Self::default()
        }
    }

    pub fn owns(row: QuickRow) -> bool {
        [
            &QuickRow::BLUETOOTH[..],
            &QuickRow::SLEEP,
            &QuickRow::ACHIEVEMENTS,
        ]
        .contains(&row.page())
            || matches!(
                row,
                QuickRow::Bluetooth
                    | QuickRow::Sleep
                    | QuickRow::BootLogo
                    | QuickRow::Achievements
                    | QuickRow::PlayBluetooth
            )
    }

    pub fn set_sync(&mut self, sync: SyncStatus) {
        self.sync = sync;
    }

    pub fn value(&self, row: QuickRow) -> Option<QuickValue> {
        Some(match row {
            QuickRow::Bluetooth | QuickRow::BtPower => QuickValue::flag(self.bt.enabled),
            QuickRow::SleepSuspend => QuickValue::flag(self.power.suspend),
            QuickRow::SleepLidWake => QuickValue::flag(self.power.lid_wake),
            QuickRow::SleepCpuScaling => QuickValue::flag(self.power.cpu_scaling),
            QuickRow::SleepOffAfter => match self.power.off_after_min {
                None => QuickValue::LidSetting,
                Some(min) => QuickValue::OFF_AFTER
                    .into_iter()
                    .find(|v| v.hours().map(|h| h * 60) == Some(min))?,
            },
            QuickRow::BootLogo => match self.logo {
                BootLogo::Slot => QuickValue::LogoSlot,
                BootLogo::Spam => QuickValue::LogoSpam,
                BootLogo::SpamFull => QuickValue::LogoSpamFull,
                BootLogo::Custom => QuickValue::Custom,
            },
            QuickRow::Achievements | QuickRow::RaEnabled => QuickValue::flag(self.account.enabled),
            _ => return None,
        })
    }

    pub fn headset_rows(&self) -> Vec<HeadsetRow> {
        let paired = self.bt.paired.iter().cloned().map(HeadsetRow::Paired);
        let found = self.found.iter().cloned().map(HeadsetRow::Found);
        paired.chain(found).chain([HeadsetRow::Search]).collect()
    }

    fn busy(&self) -> bool {
        self.bluetooth.as_ref().is_some_and(Bluetooth::busy)
    }

    /// The Headsets list, in the shape of slot's Wi-Fi network list.
    pub fn headset_screen(&self, at: usize) -> NetScreen {
        let rows = self.headset_rows();
        let value = |row: &HeadsetRow| match row {
            HeadsetRow::Paired(h) if self.forgetting.as_deref() == Some(&h.mac) => {
                Some("Forget? Press A")
            }
            HeadsetRow::Paired(h) if self.bt.connected.as_deref() == Some(&h.mac) => {
                Some("Connected")
            }
            HeadsetRow::Paired(_) => Some("Not Connected"),
            HeadsetRow::Found(h) if self.pairing.as_deref() == Some(&h.mac) => Some("Pairing..."),
            HeadsetRow::Found(_) => None,
            HeadsetRow::Search => Some(self.bt_note).filter(|note| !note.is_empty()),
        };
        NetScreen {
            selected: at.min(rows.len() - 1),
            lines: rows
                .iter()
                .map(|row| Line {
                    label: match row {
                        HeadsetRow::Paired(h) | HeadsetRow::Found(h) => h.name.clone(),
                        HeadsetRow::Search => SEARCH_LABEL.to_string(),
                    },
                    value: value(row).map(str::to_string),
                    lock: false,
                    bars: None,
                })
                .collect(),
            message: None,
        }
    }

    /// What A does on a row of the list, for the legend. Nothing while the radio is busy.
    pub fn headset_action(&self, at: usize) -> Option<&'static str> {
        if self.busy() {
            return None;
        }
        let rows = self.headset_rows();
        Some(match rows.get(at.min(rows.len() - 1))? {
            HeadsetRow::Paired(_) => "Forget",
            HeadsetRow::Found(_) => "Pair",
            HeadsetRow::Search => "Scan",
        })
    }

    /// The list opens. With nothing paired there is only one thing to do, so it starts.
    pub fn open_headsets(&mut self) {
        self.refresh_bluetooth();
        self.forgetting = None;
        if self.bt.paired.is_empty() && self.found.is_empty() {
            self.scan();
        }
    }

    /// The pointer moved or the list closed, so a half-given Forget is dropped.
    pub fn headset_left(&mut self) {
        self.forgetting = None;
    }

    /// A on a row of the list.
    pub fn headset_press(&mut self, at: usize) {
        let rows = self.headset_rows();
        match rows.get(at.min(rows.len() - 1)) {
            Some(HeadsetRow::Paired(h)) if self.forgetting.as_deref() == Some(&h.mac) => {
                self.forget(&h.mac);
            }
            Some(HeadsetRow::Paired(h)) if !self.busy() => self.forgetting = Some(h.mac.clone()),
            Some(HeadsetRow::Found(h)) => self.pair(&h.mac),
            Some(HeadsetRow::Search) => self.scan(),
            _ => {}
        }
    }

    fn text(&self, row: QuickRow) -> String {
        match row {
            QuickRow::PlayBluetooth if !self.bt.enabled => "Off".to_string(),
            QuickRow::BtHeadset | QuickRow::PlayBluetooth => {
                let connected = self
                    .bt
                    .paired
                    .iter()
                    .find(|h| self.bt.connected.as_deref() == Some(&h.mac));
                match (connected, self.bt.paired.is_empty()) {
                    (Some(h), _) => shortened(&h.name),
                    (None, true) => "None Paired".to_string(),
                    (None, false) => "Not Connected".to_string(),
                }
            }
            QuickRow::RaUsername if self.account.username.is_empty() => "Not Set".to_string(),
            QuickRow::RaUsername => shortened(&self.account.username),
            QuickRow::RaPassword => match self.account.has_secret {
                true => "Saved",
                false => "Not Set",
            }
            .to_string(),
            QuickRow::RaStatus => self.account_status().to_string(),
            _ => String::new(),
        }
    }

    fn account_status(&self) -> &'static str {
        match (self.account_changed, self.account.enabled, self.sync) {
            (true, _, _) => "Restart to Apply",
            (false, false, _) => "Off",
            (false, true, SyncStatus::Disabled) => "Not Signed In",
            (false, true, SyncStatus::Syncing) => "Syncing",
            (false, true, SyncStatus::Ready) => "Signed In",
            (false, true, SyncStatus::Offline) => "Offline",
            (false, true, SyncStatus::Attention) => "Needs Attention",
        }
    }

    /// Text values in `SPAM_TEXT_ROWS` order. An empty string draws nothing.
    pub fn texts(&self) -> [String; SPAM_TEXT_ROWS.len()] {
        SPAM_TEXT_ROWS.map(|row| self.text(row))
    }

    pub fn hide(&self, hidden: &mut Vec<QuickRow>) {
        if !self.bt.enabled {
            hidden.push(QuickRow::BtHeadset);
        }
        if !self.power.suspend {
            hidden.push(QuickRow::SleepLidWake);
        }
    }

    /// Reads the card again, for when a page opens. Files may have been edited by hand.
    pub fn refresh(&mut self) {
        let Some(card) = &self.card else {
            return;
        };
        self.power = PowerConf::load(card);
        self.logo = BootLogo::load(card);
        self.account = Account::load(card);
        self.refresh_bluetooth();
    }

    fn refresh_bluetooth(&mut self) {
        if let Some(bluetooth) = &self.bluetooth {
            self.bt = bluetooth.view();
            // A headset that paired some other way is no longer one to pair.
            let paired = &self.bt.paired;
            self.found.retain(|f| paired.iter().all(|p| p.mac != f.mac));
        }
    }

    fn save_power(&self) {
        if let Some(card) = &self.card {
            if let Err(e) = self.power.save(card) {
                eprintln!("slot: spam: could not save power.conf: {e}");
            }
        }
    }

    /// Left or right on a row. Rows that only open ignore it.
    pub fn step(&mut self, row: QuickRow, right: bool, now: f64) {
        match row {
            QuickRow::BtPower | QuickRow::PlayBluetooth => self.set_bluetooth(!self.bt.enabled),
            QuickRow::SleepSuspend => {
                self.power.suspend = !self.power.suspend;
                self.save_power();
            }
            QuickRow::SleepLidWake => {
                self.power.lid_wake = !self.power.lid_wake;
                self.save_power();
            }
            QuickRow::SleepCpuScaling => {
                self.power.cpu_scaling = !self.power.cpu_scaling;
                self.save_power();
            }
            QuickRow::SleepOffAfter => {
                let choices = QuickValue::OFF_AFTER;
                let at = self
                    .value(row)
                    .and_then(|v| choices.iter().position(|c| *c == v))
                    .unwrap_or(0);
                let to = choices[stepped(at, choices.len(), right)];
                self.power.off_after_min = to.hours().map(|h| h * 60);
                self.save_power();
            }
            QuickRow::BootLogo => self.step_logo(right, now),
            QuickRow::RaEnabled => {
                let enabled = !self.account.enabled;
                self.save_account(|card| Account::set_enabled(card, enabled));
            }
            _ => {}
        }
    }

    /// A on a row. Returns a text entry for `App` to open, when the row wants one.
    pub fn open(&mut self, row: QuickRow, now: f64) -> Option<Entry> {
        match row {
            QuickRow::BtPower
            | QuickRow::PlayBluetooth
            | QuickRow::SleepSuspend
            | QuickRow::SleepLidWake
            | QuickRow::SleepCpuScaling
            | QuickRow::RaEnabled => self.step(row, true, now),
            QuickRow::RaUsername => return Some(Entry::Username),
            QuickRow::RaPassword => return Some(Entry::Password),
            _ => {}
        }
        None
    }

    pub fn username(&self) -> &str {
        &self.account.username
    }

    pub fn typed(&mut self, entry: Entry, text: &str) {
        match entry {
            Entry::Username => self.save_account(|card| Account::set_username(card, text)),
            // An empty entry is a cancelled one, not a request to forget the password.
            Entry::Password if text.is_empty() => {}
            Entry::Password => self.save_account(|card| Account::set_password(card, text)),
        }
    }

    fn save_account(&mut self, save: impl FnOnce(&Path) -> std::io::Result<()>) {
        let Some(card) = &self.card else {
            return;
        };
        match save(card) {
            Ok(()) => self.account_changed = true,
            Err(e) => eprintln!("slot: spam: could not save the achievements account: {e}"),
        }
        self.account = Account::load(card);
    }

    fn set_bluetooth(&mut self, on: bool) {
        let Some(bluetooth) = &self.bluetooth else {
            return;
        };
        if let Err(e) = bluetooth.set_enabled(on) {
            eprintln!("slot: spam: could not save the Bluetooth switch: {e}");
        }
        self.found.clear();
        self.bt_note = "";
        self.refresh_bluetooth();
    }

    fn scan(&mut self) {
        if self.bluetooth.as_ref().is_some_and(|b| b.scan()) {
            self.found.clear();
            self.forgetting = None;
            self.bt_note = "Searching...";
        }
    }

    fn pair(&mut self, mac: &str) {
        if self.bluetooth.as_ref().is_some_and(|b| b.pair(mac)) {
            self.pairing = Some(mac.to_string());
            self.forgetting = None;
            self.bt_note = "";
        }
    }

    fn forget(&mut self, mac: &str) {
        if self.bluetooth.as_ref().is_some_and(|b| b.forget(mac)) {
            self.forgetting = None;
            self.bt_note = "";
        }
    }

    fn step_logo(&mut self, right: bool, now: f64) {
        let Some(card) = &self.card else {
            return;
        };
        self.logo = self.logo.step(card, right);
        if let Err(e) = self.logo.save(card) {
            eprintln!("slot: spam: could not save the boot logo choice: {e}");
            return;
        }
        // Two choices share one file, so the copy the launcher compares against is
        // dropped and the next start installs whatever is chosen by then.
        let _ = std::fs::remove_file(card.join(crate::bootlogo::INSTALLED_COPY));
        self.logo_due = Some(now + LOGO_REST_MS);
    }

    /// Called every frame. `page_open` is whether the Bluetooth page is on screen.
    pub fn tick(&mut self, now: f64, page_open: bool) {
        while let Some(event) = self.bluetooth.as_ref().and_then(Bluetooth::take) {
            match event {
                BtEvent::Found(found) => {
                    self.bt_note = match found.is_empty() {
                        true => "None Found",
                        false => "",
                    };
                    self.found = found;
                }
                BtEvent::ScanFailed => self.bt_note = "Search Failed",
                BtEvent::Paired(true) => {
                    self.pairing = None;
                    self.bt_note = "";
                }
                BtEvent::Paired(false) => {
                    self.pairing = None;
                    self.bt_note = "Pairing Failed";
                }
                BtEvent::Forgot(_) => {}
            }
            self.refresh_bluetooth();
        }
        if page_open && now - self.refreshed >= REFRESH_MS {
            self.refreshed = now;
            self.refresh_bluetooth();
        }
        if self.logo_due.is_some_and(|due| now >= due) && self.install_logo() {
            self.logo_due = None;
        }
    }

    /// Writes the chosen logo to the boot partition in the background, so the very next
    /// power-on shows it. Returns false while an earlier install is still running.
    fn install_logo(&self) -> bool {
        let Some(card) = self.card.clone() else {
            return true;
        };
        if !cfg!(feature = "device") {
            return true;
        }
        if LOGO_INSTALLING.swap(true, Ordering::AcqRel) {
            return false;
        }
        let work = move || {
            crate::bootlogo::refresh(&card);
            crate::bootlogo::remember(&card);
            LOGO_INSTALLING.store(false, Ordering::Release);
        };
        if std::thread::Builder::new()
            .name("slot-bootlogo".into())
            .spawn(work)
            .is_err()
        {
            LOGO_INSTALLING.store(false, Ordering::Release);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use spam_settings::power::POWER_CONF;

    fn card() -> tempfile::TempDir {
        let card = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(card.path().join("Config")).unwrap();
        card
    }

    fn hidden(menu: &SpamMenu) -> Vec<QuickRow> {
        let mut hidden = Vec::new();
        menu.hide(&mut hidden);
        hidden
    }

    #[test]
    fn every_spam_row_is_owned_and_no_slot_row_is() {
        let owned = QuickRow::ALL.into_iter().filter(|r| SpamMenu::owns(*r));
        assert_eq!(owned.count(), 15);
        for row in [QuickRow::Wifi, QuickRow::LidOff, QuickRow::Romm] {
            assert!(!SpamMenu::owns(row), "{row:?}");
        }
    }

    #[test]
    fn sleep_rows_write_power_conf() {
        let card = card();
        let mut menu = SpamMenu::load(card.path());
        assert_eq!(menu.value(QuickRow::SleepSuspend), Some(QuickValue::On));
        assert_eq!(
            menu.value(QuickRow::SleepOffAfter),
            Some(QuickValue::LidSetting)
        );
        menu.step(QuickRow::SleepOffAfter, true, 0.0);
        menu.step(QuickRow::SleepOffAfter, true, 0.0);
        menu.step(QuickRow::SleepCpuScaling, true, 0.0);
        assert_eq!(menu.open(QuickRow::SleepSuspend, 0.0), None);
        let conf = std::fs::read_to_string(card.path().join(POWER_CONF)).unwrap();
        assert_eq!(conf, "suspend=off\noff_after_min=120\ncpu_scaling=off\n");
        assert!(hidden(&menu).contains(&QuickRow::SleepLidWake));
        menu.step(QuickRow::SleepOffAfter, false, 0.0);
        menu.step(QuickRow::SleepOffAfter, false, 0.0);
        assert_eq!(PowerConf::load(card.path()).off_after_min, None);
    }

    #[test]
    fn a_wait_set_by_hand_shows_no_value_and_steps_from_the_start() {
        let card = card();
        std::fs::write(card.path().join(POWER_CONF), "off_after_min=90\n").unwrap();
        let mut menu = SpamMenu::load(card.path());
        assert_eq!(menu.value(QuickRow::SleepOffAfter), None);
        menu.step(QuickRow::SleepOffAfter, true, 0.0);
        assert_eq!(menu.value(QuickRow::SleepOffAfter), Some(QuickValue::Hour1));
    }

    #[test]
    fn the_logo_picker_saves_and_asks_for_a_fresh_install() {
        let card = card();
        let installed = card.path().join(crate::bootlogo::INSTALLED_COPY);
        std::fs::create_dir_all(installed.parent().unwrap()).unwrap();
        std::fs::write(&installed, b"old").unwrap();
        let mut menu = SpamMenu::load(card.path());
        assert_eq!(
            menu.value(QuickRow::BootLogo),
            Some(QuickValue::LogoSpamFull)
        );
        menu.step(QuickRow::BootLogo, true, 0.0);
        assert_eq!(menu.value(QuickRow::BootLogo), Some(QuickValue::LogoSlot));
        assert_eq!(BootLogo::load(card.path()), BootLogo::Slot);
        assert!(!installed.exists());
    }

    #[test]
    fn the_account_rows_save_and_ask_for_a_restart() {
        let card = card();
        let mut menu = SpamMenu::load(card.path());
        let text = |menu: &SpamMenu, row| menu.text(row);
        assert_eq!(text(&menu, QuickRow::RaStatus), "Off");
        assert_eq!(text(&menu, QuickRow::RaUsername), "Not Set");
        assert_eq!(menu.open(QuickRow::RaUsername, 0.0), Some(Entry::Username));
        menu.typed(Entry::Username, "Player");
        menu.typed(Entry::Password, "");
        assert_eq!(text(&menu, QuickRow::RaPassword), "Not Set");
        menu.typed(Entry::Password, "secret");
        menu.step(QuickRow::RaEnabled, true, 0.0);
        assert_eq!(menu.value(QuickRow::Achievements), Some(QuickValue::On));
        assert_eq!(text(&menu, QuickRow::RaUsername), "Player");
        assert_eq!(text(&menu, QuickRow::RaPassword), "Saved");
        assert_eq!(text(&menu, QuickRow::RaStatus), "Restart to Apply");
        let mut next = SpamMenu::load(card.path());
        next.set_sync(SyncStatus::Ready);
        assert_eq!(text(&next, QuickRow::RaStatus), "Signed In");
    }

    fn bluetooth_menu(card: &Path) -> SpamMenu {
        let mut menu = SpamMenu::load(card);
        menu.bluetooth = Some(Bluetooth::at(
            card,
            &card.join("store"),
            &card.join("route"),
        ));
        menu.refresh();
        menu
    }

    fn pair_on_disk(card: &Path, mac: &str, name: &str) {
        let device = card.join("store/00:11:22:33:44:55").join(mac);
        std::fs::create_dir_all(&device).unwrap();
        std::fs::write(
            device.join("info"),
            format!("[General]\nName={name}\n\n[LinkKey]\nKey=00\n"),
        )
        .unwrap();
    }

    fn labels(menu: &SpamMenu) -> Vec<(String, Option<String>)> {
        let screen = menu.headset_screen(0);
        screen
            .lines
            .into_iter()
            .map(|line| (line.label, line.value))
            .collect()
    }

    /// Ticks until the script's answer has arrived and the radio is free again.
    fn settle(menu: &mut SpamMenu) {
        let start = std::time::Instant::now();
        while menu.busy() || menu.bt_note == "Searching..." || menu.pairing.is_some() {
            assert!(start.elapsed().as_secs() < 10, "the script never answered");
            std::thread::sleep(std::time::Duration::from_millis(10));
            menu.tick(0.0, true);
        }
    }

    #[test]
    fn bluetooth_rows_follow_the_switch_and_the_pairings() {
        let card = card();
        let mut menu = bluetooth_menu(card.path());
        assert_eq!(menu.value(QuickRow::Bluetooth), Some(QuickValue::On));
        assert_eq!(menu.text(QuickRow::BtHeadset), "None Paired");
        assert_eq!(menu.text(QuickRow::PlayBluetooth), "None Paired");
        pair_on_disk(card.path(), "AA:BB:CC:00:11:22", "A Very Long Headset Name");
        menu.tick(5000.0, true);
        assert_eq!(menu.text(QuickRow::BtHeadset), "Not Connected");
        std::fs::write(card.path().join("route"), "AA:BB:CC:00:11:22\n").unwrap();
        menu.tick(7000.0, true);
        assert_eq!(menu.text(QuickRow::BtHeadset), "A Very Long H...");
        assert_eq!(menu.text(QuickRow::PlayBluetooth), "A Very Long H...");
        assert!(!hidden(&menu).contains(&QuickRow::BtHeadset));
        // The in-game row is the same switch.
        menu.step(QuickRow::PlayBluetooth, true, 0.0);
        assert_eq!(menu.value(QuickRow::BtPower), Some(QuickValue::Off));
        assert_eq!(menu.text(QuickRow::PlayBluetooth), "Off");
        assert!(hidden(&menu).contains(&QuickRow::BtHeadset));
        assert!(!hidden(&menu).contains(&QuickRow::PlayBluetooth));
    }

    #[test]
    fn the_headset_list_shows_paired_then_found_then_search() {
        let card = card();
        std::fs::create_dir_all(card.path().join("System")).unwrap();
        std::fs::write(
            card.path().join("System/btaudio.sh"),
            "case \"$1\" in\n\
             scan) echo 'Device 11:22:33:44:55:66 Buds'; echo 'Device 22:22:33:44:55:66 Cans';;\n\
             pair) exit 1;;\nesac\n",
        )
        .unwrap();
        pair_on_disk(card.path(), "AA:BB:CC:00:11:22", "AirPods Pro");
        std::fs::write(card.path().join("route"), "AA:BB:CC:00:11:22\n").unwrap();
        let mut menu = bluetooth_menu(card.path());
        menu.open_headsets();
        assert_eq!(
            labels(&menu),
            [
                ("AirPods Pro".to_string(), Some("Connected".to_string())),
                (SEARCH_LABEL.to_string(), None),
            ]
        );
        assert_eq!(menu.headset_action(0), Some("Forget"));
        assert_eq!(menu.headset_action(1), Some("Scan"));

        menu.headset_press(1);
        assert_eq!(labels(&menu)[1].1.as_deref(), Some("Searching..."));
        assert_eq!(menu.headset_action(1), None);
        settle(&mut menu);
        assert_eq!(
            labels(&menu)
                .iter()
                .map(|l| l.0.as_str())
                .collect::<Vec<_>>(),
            ["AirPods Pro", "Buds", "Cans", SEARCH_LABEL]
        );
        assert_eq!(menu.headset_action(2), Some("Pair"));
        // A pointer past the end rests on the last row.
        assert_eq!(menu.headset_screen(9).selected, 3);

        menu.headset_press(2);
        assert_eq!(labels(&menu)[2].1.as_deref(), Some("Pairing..."));
        settle(&mut menu);
        assert_eq!(labels(&menu)[3].1.as_deref(), Some("Pairing Failed"));
        assert_eq!(labels(&menu)[2].1, None);
    }

    #[test]
    fn forgetting_a_headset_takes_two_presses() {
        let card = card();
        std::fs::create_dir_all(card.path().join("System")).unwrap();
        let log = card.path().join("forgot");
        std::fs::write(
            card.path().join("System/btaudio.sh"),
            format!("[ \"$1\" = forget ] && echo \"$2\" > '{}'\n", log.display()),
        )
        .unwrap();
        pair_on_disk(card.path(), "AA:BB:CC:00:11:22", "AirPods Pro");
        let mut menu = bluetooth_menu(card.path());
        menu.open_headsets();
        menu.headset_press(0);
        assert_eq!(labels(&menu)[0].1.as_deref(), Some("Forget? Press A"));
        menu.headset_left();
        assert_eq!(labels(&menu)[0].1.as_deref(), Some("Not Connected"));
        assert!(!log.exists());
        menu.headset_press(0);
        menu.headset_press(0);
        settle(&mut menu);
        assert_eq!(
            std::fs::read_to_string(&log).unwrap().trim(),
            "AA:BB:CC:00:11:22"
        );
    }

    #[test]
    fn an_empty_list_starts_searching_as_it_opens() {
        let card = card();
        std::fs::create_dir_all(card.path().join("System")).unwrap();
        std::fs::write(card.path().join("System/btaudio.sh"), "exit 0\n").unwrap();
        let mut menu = bluetooth_menu(card.path());
        menu.open_headsets();
        assert_eq!(labels(&menu)[0].1.as_deref(), Some("Searching..."));
        settle(&mut menu);
        assert_eq!(labels(&menu)[0].1.as_deref(), Some("None Found"));
    }
}
