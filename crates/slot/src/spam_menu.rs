//! The settings spam adds to slot's menu: Bluetooth audio, sleep, the boot logo and the
//! RetroAchievements account. `App` forwards these rows here, so slot's own menu code
//! stays close to upstream and the rows can be read in one place.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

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
    /// Which paired headset the Headset row shows.
    headset: usize,
    found: Vec<Headset>,
    found_at: usize,
    bt_note: &'static str,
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
            headset: 0,
            found: Vec::new(),
            found_at: 0,
            bt_note: "",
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
                QuickRow::Bluetooth | QuickRow::Sleep | QuickRow::BootLogo | QuickRow::Achievements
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

    fn headset(&self) -> Option<&Headset> {
        self.bt.paired.get(self.headset)
    }

    fn text(&self, row: QuickRow) -> String {
        match row {
            QuickRow::BtHeadset => match self.headset() {
                None => "None Paired".to_string(),
                Some(h) if self.bt.connected.as_deref() == Some(&h.mac) => shortened(&h.name),
                Some(h) => format!("{} (Not Connected)", shortened(&h.name)),
            },
            QuickRow::BtPair => self.bt_note.to_string(),
            QuickRow::BtFound => self
                .found
                .get(self.found_at)
                .map(|h| shortened(&h.name))
                .unwrap_or_default(),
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
            hidden.extend([QuickRow::BtHeadset, QuickRow::BtPair]);
        }
        if !self.bt.enabled || self.bt.paired.is_empty() {
            hidden.push(QuickRow::BtForget);
        }
        if !self.bt.enabled || self.found.is_empty() {
            hidden.push(QuickRow::BtFound);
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
            self.headset = self.headset.min(self.bt.paired.len().saturating_sub(1));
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
            QuickRow::BtPower => self.set_bluetooth(!self.bt.enabled),
            QuickRow::BtHeadset => {
                self.headset = stepped(self.headset, self.bt.paired.len(), right);
            }
            QuickRow::BtFound => {
                self.found_at = stepped(self.found_at, self.found.len(), right);
            }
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
            | QuickRow::SleepSuspend
            | QuickRow::SleepLidWake
            | QuickRow::SleepCpuScaling
            | QuickRow::RaEnabled => self.step(row, true, now),
            QuickRow::BtPair => self.scan(),
            QuickRow::BtFound => self.pair(),
            QuickRow::BtForget => self.forget(),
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
            self.found_at = 0;
            self.bt_note = "Searching...";
        }
    }

    fn pair(&mut self) {
        let Some(found) = self.found.get(self.found_at) else {
            return;
        };
        if self.bluetooth.as_ref().is_some_and(|b| b.pair(&found.mac)) {
            self.bt_note = "Pairing...";
        }
    }

    fn forget(&mut self) {
        let Some(headset) = self.headset() else {
            return;
        };
        if self
            .bluetooth
            .as_ref()
            .is_some_and(|b| b.forget(&headset.mac))
        {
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
                    self.found_at = 0;
                }
                BtEvent::ScanFailed => self.bt_note = "Search Failed",
                BtEvent::Paired(true) => {
                    self.found.clear();
                    self.bt_note = "Paired";
                }
                BtEvent::Paired(false) => self.bt_note = "Pairing Failed",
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
        assert_eq!(owned.count(), 17);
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

    #[test]
    fn bluetooth_rows_follow_the_switch_and_the_pairings() {
        let card = card();
        let mut menu = SpamMenu::load(card.path());
        menu.bluetooth = Some(Bluetooth::at(
            card.path(),
            &card.path().join("store"),
            &card.path().join("route"),
        ));
        menu.refresh();
        assert_eq!(menu.value(QuickRow::Bluetooth), Some(QuickValue::On));
        assert_eq!(menu.text(QuickRow::BtHeadset), "None Paired");
        assert!(hidden(&menu).contains(&QuickRow::BtForget));
        assert!(hidden(&menu).contains(&QuickRow::BtFound));
        let device = card
            .path()
            .join("store/00:11:22:33:44:55/AA:BB:CC:00:11:22");
        std::fs::create_dir_all(&device).unwrap();
        std::fs::write(
            device.join("info"),
            "[General]\nName=A Very Long Headset Name\n\n[LinkKey]\nKey=00\n",
        )
        .unwrap();
        menu.tick(5000.0, true);
        assert_eq!(
            menu.text(QuickRow::BtHeadset),
            "A Very Long H... (Not Connected)"
        );
        std::fs::write(card.path().join("route"), "AA:BB:CC:00:11:22\n").unwrap();
        menu.tick(7000.0, true);
        assert_eq!(menu.text(QuickRow::BtHeadset), "A Very Long H...");
        assert!(!hidden(&menu).contains(&QuickRow::BtForget));
        menu.step(QuickRow::BtPower, true, 0.0);
        assert_eq!(menu.value(QuickRow::BtPower), Some(QuickValue::Off));
        for row in [QuickRow::BtHeadset, QuickRow::BtPair, QuickRow::BtForget] {
            assert!(hidden(&menu).contains(&row), "{row:?}");
        }
    }
}
