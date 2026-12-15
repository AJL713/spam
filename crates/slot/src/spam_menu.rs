//! The settings spam adds to slot's menu: Bluetooth audio, sleep, the boot logo and the
//! RetroAchievements account. `App` forwards these rows here, so slot's own menu code
//! stays close to upstream and the rows can be read in one place.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;

use crate::networks::{Line, NetScreen};
use slot_achievements::{Account, Earned, Progress, SyncStatus};
use slot_ui::{QuickRow, QuickValue, SPAM_TEXT_ROWS};
use spam_settings::{Bluetooth, BootLogo, BtEvent, BtView, Headset, LogoMode, PowerConf};

/// How often an open Bluetooth page looks at the headset state again.
const REFRESH_MS: f64 = 1000.0;
/// The logo is installed once the picker has rested, not on every step through it.
const LOGO_REST_MS: f64 = 1500.0;
/// Longest name shown as a value, so it fits beside its label.
const NAME_SHOWN: usize = 16;
/// Rows of the achievement list drawn at once, with a space under them for the text about
/// the row the pointer is on. Only these are turned into textures, so a game with two
/// hundred achievements costs no more than one with five.
const LIST_PAGE: usize = 5;
/// The smallest a row's name is drawn, as a share of full size, before it is cut instead.
const LABEL_SQUEEZE: f32 = 0.85;
/// While a sync keeps changing the files, the list is read again at most this often.
const PROGRESS_REST_MS: f64 = 60_000.0;

pub const LIST_LOADING: &str = "Loading...";
pub const LIST_EMPTY: &str = "Nothing Downloaded Yet";

static LOGO_INSTALLING: AtomicBool = AtomicBool::new(false);

/// A screen a row asks `App` to open: a text entry, or the boot logo preview.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    Username,
    Password,
    LogoPreview,
}

/// What the boot logo preview shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LogoView {
    pub logo: BootLogo,
    /// This is the logo the next power-on shows.
    pub in_use: bool,
    /// Starred, so Random Favorites can pick it.
    pub favorite: bool,
    /// The bar naming the logo and the buttons is up. Y hides it to leave only the logo.
    pub bar: bool,
}

/// The buttons of the preview, left to right. Each is its own piece of text: one long
/// line is wider than a text face can be and loses its end.
pub const LOGO_LEGEND: [&str; 5] = [
    "Left/Right: Browse",
    "A: Use",
    "X: Favorite",
    "Y: Hide",
    "B: Back",
];
pub const LOGO_IN_USE: &str = "In Use";
pub const LOGO_FAVORITE: &str = "Favorite";
/// For a user's file slot cannot draw: not a 24-bit bmp, or larger than the screen.
pub const LOGO_NO_PREVIEW: &str = "No Preview";

pub struct SpamMenu {
    card: Option<PathBuf>,
    power: PowerConf,
    logo: BootLogo,
    logo_due: Option<f64>,
    /// The logo on screen while the preview is open. Browsing does not change `logo`.
    previewed: Option<BootLogo>,
    preview_bar: bool,
    logo_mode: LogoMode,
    logo_favorites: Vec<BootLogo>,
    bluetooth: Option<Bluetooth>,
    bt: BtView,
    /// Headsets the last search found that are not paired yet.
    found: Vec<Headset>,
    bt_note: &'static str,
    /// The headset being paired, shown as such in the list.
    pairing: Option<String>,
    /// The paired headset whose row was pressed once. A second press forgets it.
    forgetting: Option<String>,
    /// A connect or disconnect asked for from the in-game page is running.
    linking: bool,
    refreshed: f64,
    account: Account,
    /// The account changed since slot started, so the running service is out of date.
    account_changed: bool,
    sync: SyncStatus,
    sync_percent: Option<u8>,
    /// What the achievement files looked like to the workers: it changes when they do.
    sync_stamp: (u64, bool),
    shelf_progress: bool,
    progress: Progress,
    progress_loading: Option<mpsc::Receiver<Progress>>,
    /// The stamp and time of the last read. `None` until the first one.
    progress_read: Option<((u64, bool), f64)>,
    /// Show how locked achievements are earned. Off when a game opens, because the text
    /// can give the game away; A turns it on for as long as that game stays open.
    hints: bool,
}

impl Default for SpamMenu {
    fn default() -> Self {
        Self {
            card: None,
            power: PowerConf::default(),
            logo: BootLogo::Spam,
            logo_due: None,
            previewed: None,
            preview_bar: true,
            logo_mode: LogoMode::Fixed,
            logo_favorites: Vec::new(),
            bluetooth: None,
            bt: BtView::default(),
            found: Vec::new(),
            bt_note: "",
            pairing: None,
            forgetting: None,
            linking: false,
            refreshed: 0.0,
            account: Account::default(),
            account_changed: false,
            sync: SyncStatus::Disabled,
            sync_percent: None,
            sync_stamp: (0, false),
            shelf_progress: true,
            progress: Progress::default(),
            progress_loading: None,
            progress_read: None,
            hints: false,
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
/// Shown under the list while the pointer is on a paired headset.
pub const FORGET_HINT: &str = "Press X to forget this headset";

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
            logo_mode: LogoMode::load(card),
            logo_favorites: spam_settings::logo::favorites(card),
            bt: bluetooth.view(),
            bluetooth: Some(bluetooth),
            account: Account::load(card),
            shelf_progress: spam_settings::shelf::shelf_progress(card),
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
                    | QuickRow::BootLogoMode
                    | QuickRow::Achievements
            )
    }

    /// What the achievement workers report, every frame. `cached` counts game files
    /// written and `pending` is whether anything is still to send or fetch.
    pub fn set_sync(&mut self, sync: SyncStatus, percent: Option<u8>, cached: u64, pending: bool) {
        self.sync = sync;
        self.sync_percent = percent;
        self.sync_stamp = (cached, pending);
    }

    /// Whether a closed lid should wait for the achievement sync.
    pub fn sync_before_sleep(&self) -> bool {
        self.account.enabled && self.power.sync_before_sleep
    }

    /// What the shelf prints for a ROM: earned and total, once its achievements are on
    /// the card. Nothing for other games, or with the setting off.
    pub fn shelf_mark(&self, rom: &Path) -> Option<String> {
        if !self.shelf_progress || !self.account.enabled {
            return None;
        }
        let game = self.progress.games.get(*self.progress.roms.get(rom)?)?;
        Some(format!("{}/{}", game.earned(), game.entries.len()))
    }

    fn read_progress(&mut self, now: f64) {
        let (Some(card), None) = (self.card.clone(), &self.progress_loading) else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        let work = move || {
            let _ = tx.send(slot_achievements::progress(&card));
        };
        let spawned = std::thread::Builder::new()
            .name("slot-ra-list".into())
            .spawn(work);
        if spawned.is_ok() {
            self.progress_loading = Some(rx);
            self.progress_read = Some((self.sync_stamp, now));
        }
    }

    /// The list opens: show what is on the card now.
    pub fn open_achievements(&mut self, now: f64) {
        self.read_progress(now);
    }

    /// Rows of the list: the games, or one game's achievements. Never zero, so the
    /// pointer always has a row.
    pub fn achievement_rows(&self, game: Option<usize>) -> usize {
        match game.and_then(|at| self.progress.games.get(at)) {
            Some(game) => game.entries.len(),
            None => self.progress.games.len(),
        }
        .max(1)
    }

    /// Where left or right lands. In the games list that is the first game of the next
    /// letter, or of the one before, as on slot's shelf; started games and the rest are
    /// two runs of the alphabet. Inside a game it is a page of achievements. Both stop at
    /// the ends of the list.
    pub fn achievement_jump(&self, game: Option<usize>, at: usize, right: bool) -> usize {
        let last = self.achievement_rows(game) - 1;
        let at = at.min(last);
        if game.is_some() {
            return match right {
                true => (at + LIST_PAGE).min(last),
                false => at.saturating_sub(LIST_PAGE),
            };
        }
        let group = |row: usize| {
            let game = self.progress.games.get(row)?;
            Some((game.earned() == 0, slot_store::initial(&game.title)))
        };
        let here = group(at);
        match right {
            true => (at..=last).find(|row| group(*row) != here).unwrap_or(last),
            false => {
                // The start of this letter's run, or of the run before when already there.
                let start = |row: usize| {
                    let run = group(row);
                    (0..=row)
                        .rev()
                        .find(|r| group(*r) != run)
                        .map_or(0, |r| r + 1)
                };
                match start(at) {
                    first if first < at => first,
                    first => start(first.saturating_sub(1)),
                }
            }
        }
    }

    /// How the list is laid out: a page of fixed rows, so nothing moves with the pointer.
    pub fn achievement_paged(&self, game: Option<usize>, at: usize) -> slot_ui::NetPaged {
        let total = self.achievement_rows(game);
        slot_ui::NetPaged {
            rows: LIST_PAGE,
            at: at.min(total - 1),
            total,
        }
    }

    /// What A does on a row, for the legend.
    pub fn achievement_action(&self, game: Option<usize>, at: usize) -> Option<&'static str> {
        if self.achievement_opens(game) {
            return Some("Open");
        }
        let game = self.progress.games.get(game?)?;
        let entry = game.entries.get(at.min(game.entries.len() - 1))?;
        match (self.hints, entry.earned) {
            (true, _) => Some("Hide"),
            (false, Earned::No) => Some("Show"),
            (false, _) => None,
        }
    }

    /// A inside a game: show or hide how its locked achievements are earned.
    pub fn toggle_hints(&mut self, game: Option<usize>) {
        if game.is_some() {
            self.hints = !self.hints;
        }
    }

    /// A game opens with its hints hidden again.
    pub fn hide_hints(&mut self) {
        self.hints = false;
    }

    /// Whether A on a row of the games list opens that game.
    pub fn achievement_opens(&self, game: Option<usize>) -> bool {
        game.is_none() && !self.progress.games.is_empty()
    }

    /// One page of the list, in the shape of slot's Wi-Fi network list.
    pub fn achievement_screen(
        &self,
        game: Option<usize>,
        at: usize,
        canvas: slot_ui::Canvas,
    ) -> NetScreen {
        // A long name is cut to fit beside its value, so the rows stay close to one size
        // of type: the list may squeeze a name by `LABEL_SQUEEZE` and no further. The note
        // under the list has the name in full.
        let line = |label: &str, value: Option<String>| Line {
            label: slot_ui::quick_text_within(
                label,
                slot_ui::net_label_room(canvas, value.as_deref()) / LABEL_SQUEEZE,
            ),
            value,
            lock: false,
            bars: None,
        };
        let at = at.min(self.achievement_rows(game) - 1);
        let page = at - at % LIST_PAGE;
        let lines: Vec<Line> = match game.and_then(|at| self.progress.games.get(at)) {
            Some(game) => {
                let shown = game.entries.iter().skip(page).take(LIST_PAGE);
                shown
                    .map(|entry| {
                        // What is left to earn shows what it is worth.
                        let state = match (entry.earned, entry.points) {
                            (Earned::Waiting, _) => "To Upload".to_string(),
                            (Earned::Yes, _) => "Earned".to_string(),
                            (Earned::No, 1) => "1 Pt".to_string(),
                            (Earned::No, points) => format!("{points} Pts"),
                        };
                        line(&entry.title, Some(state))
                    })
                    .collect()
            }
            None => {
                let shown = self.progress.games.iter().skip(page).take(LIST_PAGE);
                shown
                    .map(|game| {
                        let count = format!("{}/{}", game.earned(), game.entries.len());
                        line(&game.title, Some(count))
                    })
                    .collect()
            }
        };
        let lines = match (lines.is_empty(), &self.progress_loading) {
            (false, _) => lines,
            (true, Some(_)) => vec![line(LIST_LOADING, None)],
            (true, None) => vec![line(LIST_EMPTY, None)],
        };
        NetScreen {
            selected: at - page,
            lines,
            message: None,
        }
    }

    /// The note under the list. For a game, its name in full and its share earned. For an
    /// achievement, its name in full and then how it is earned.
    pub fn achievement_detail(&self, game: Option<usize>, at: usize) -> Option<String> {
        let at = at.min(self.achievement_rows(game) - 1);
        match game.and_then(|at| self.progress.games.get(at)) {
            Some(game) => {
                let entry = game.entries.get(at)?;
                let hidden = entry.earned == Earned::No && !self.hints;
                Some(match (entry.description.trim(), hidden) {
                    ("", _) => entry.title.clone(),
                    (_, true) => format!("{}: press A to show how to earn it", entry.title),
                    (how, false) => format!("{}: {how}", entry.title),
                })
            }
            None => {
                let game = self.progress.games.get(at)?;
                let percent = game.earned() * 100 / game.entries.len();
                let share = format!("{}: {percent}% earned", game.title);
                Some(match game.waiting() {
                    0 => share,
                    n => format!("{share}, {n} to upload"),
                })
            }
        }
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
            QuickRow::Achievements | QuickRow::RaEnabled => QuickValue::flag(self.account.enabled),
            QuickRow::RaSyncWait => QuickValue::flag(self.power.sync_before_sleep),
            QuickRow::RaShelf => QuickValue::flag(self.shelf_progress),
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
                Some("Forget? Press X")
            }
            HeadsetRow::Paired(_) if self.linking => Some("Working..."),
            HeadsetRow::Paired(h) if self.bt.connected.as_deref() == Some(&h.mac) => {
                Some("Connected")
            }
            HeadsetRow::Paired(_) => Some("Not Connected"),
            HeadsetRow::Found(h) if self.pairing.as_deref() == Some(&h.mac) => Some("Pairing..."),
            HeadsetRow::Found(_) => None,
            HeadsetRow::Search => Some(self.bt_note).filter(|note| !note.is_empty()),
        };
        let at = at.min(rows.len() - 1);
        let on_paired = matches!(rows[at], HeadsetRow::Paired(_));
        NetScreen {
            selected: at,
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
            message: on_paired.then_some(FORGET_HINT),
        }
    }

    /// What A does on a row of the list, for the legend. Nothing while the radio is busy.
    pub fn headset_action(&self, at: usize) -> Option<&'static str> {
        if self.busy() {
            return None;
        }
        let rows = self.headset_rows();
        Some(match rows.get(at.min(rows.len() - 1))? {
            HeadsetRow::Paired(h) if self.bt.connected.as_deref() == Some(&h.mac) => "Disconnect",
            HeadsetRow::Paired(_) => "Connect",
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

    /// A on a row of the list: connect or disconnect a paired headset, pair a found one,
    /// or search.
    pub fn headset_press(&mut self, at: usize) {
        let rows = self.headset_rows();
        self.forgetting = None;
        match rows.get(at.min(rows.len() - 1)) {
            Some(HeadsetRow::Paired(h)) => {
                let Some(bluetooth) = &self.bluetooth else {
                    return;
                };
                self.linking = match self.bt.connected.as_deref() == Some(&h.mac) {
                    true => bluetooth.disconnect(&h.mac),
                    false => bluetooth.connect(&h.mac),
                };
            }
            Some(HeadsetRow::Found(h)) => self.pair(&h.mac),
            Some(HeadsetRow::Search) => self.scan(),
            None => {}
        }
    }

    /// X on a row of the list: forget a paired headset. It asks once, and a second X does it.
    pub fn headset_forget(&mut self, at: usize) {
        let rows = self.headset_rows();
        let Some(HeadsetRow::Paired(h)) = rows.get(at.min(rows.len() - 1)) else {
            return;
        };
        match self.forgetting.as_deref() == Some(&h.mac) {
            true => self.forget(&h.mac),
            false if !self.busy() => self.forgetting = Some(h.mac.clone()),
            false => {}
        }
    }

    fn text(&self, row: QuickRow) -> String {
        match row {
            QuickRow::BtHeadset => {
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
            QuickRow::BtLink => {
                let connected = self.connected_headset();
                match (connected, self.linking, self.bt.paired.is_empty()) {
                    // The row says where the sound goes now, so A reads as a switch.
                    (_, true, _) => "Switching...".to_string(),
                    (Some(h), _, _) => shortened(&h.name),
                    (None, _, _) => "Speaker".to_string(),
                }
            }
            QuickRow::BtQuickPair => self.bt_note.to_string(),
            QuickRow::RaUsername if self.account.username.is_empty() => "Not Set".to_string(),
            QuickRow::RaUsername => shortened(&self.account.username),
            QuickRow::RaPassword => match self.account.has_secret {
                true => "Saved",
                false => "Not Set",
            }
            .to_string(),
            QuickRow::RaStatus => self.account_status(),
            QuickRow::BootLogo => self.logo.label().to_string(),
            QuickRow::BootLogoMode => self.logo_mode.label().to_string(),
            _ => String::new(),
        }
    }

    fn account_status(&self) -> String {
        let waiting = self.progress.waiting;
        let text = match (self.account_changed, self.account.enabled, self.sync) {
            (false, true, SyncStatus::Syncing) if self.sync_percent.is_some() => {
                return format!("Syncing {}%", self.sync_percent.unwrap_or(0));
            }
            (false, true, SyncStatus::Offline) if waiting > 0 => {
                return format!("{waiting} to Upload");
            }
            (true, _, _) => "Restart to Apply",
            (false, false, _) => "Off",
            (false, true, SyncStatus::Disabled) => "Not Signed In",
            (false, true, SyncStatus::Syncing) => "Syncing",
            (false, true, SyncStatus::Ready) => "Signed In",
            (false, true, SyncStatus::Offline) => "Offline",
            (false, true, SyncStatus::Attention) => "Needs Attention",
        };
        text.to_string()
    }

    /// Text values in `SPAM_TEXT_ROWS` order. An empty string draws nothing.
    pub fn texts(&self) -> [String; SPAM_TEXT_ROWS.len()] {
        SPAM_TEXT_ROWS.map(|row| self.text(row))
    }

    /// The Bluetooth page differs by where it is opened: the shelf has the Headsets list,
    /// a game has the two rows that work without leaving it.
    pub fn hide(&self, hidden: &mut Vec<QuickRow>, in_game: bool) {
        let (on, any) = (self.bt.enabled, !self.bt.paired.is_empty());
        if !on || in_game {
            hidden.push(QuickRow::BtHeadset);
        }
        if !on || !in_game || !any {
            hidden.push(QuickRow::BtLink);
        }
        if !on || !in_game {
            hidden.push(QuickRow::BtQuickPair);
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
        self.logo_mode = LogoMode::load(card);
        self.logo_favorites = spam_settings::logo::favorites(card);
        self.account = Account::load(card);
        self.shelf_progress = spam_settings::shelf::shelf_progress(card);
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
            QuickRow::BtPower => self.set_bluetooth(!self.bt.enabled),
            // Sound Output is a two-way switch like the rows around it: left, right or A.
            QuickRow::BtLink if !self.linking => self.link(),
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
            QuickRow::BootLogoMode => self.step_logo_mode(right),
            QuickRow::RaSyncWait => {
                self.power.sync_before_sleep = !self.power.sync_before_sleep;
                self.save_power();
            }
            QuickRow::RaShelf => {
                self.shelf_progress = !self.shelf_progress;
                if let Some(card) = &self.card {
                    let saved = spam_settings::shelf::set_shelf_progress(card, self.shelf_progress);
                    if let Err(e) = saved {
                        eprintln!("slot: spam: could not save spam.conf: {e}");
                    }
                }
            }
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
            | QuickRow::RaSyncWait
            | QuickRow::RaShelf
            | QuickRow::BootLogoMode
            | QuickRow::RaEnabled => self.step(row, true, now),
            QuickRow::BtLink => self.link(),
            QuickRow::BtQuickPair => self.quick_pair(),
            QuickRow::RaUsername => return Some(Entry::Username),
            QuickRow::RaPassword => return Some(Entry::Password),
            QuickRow::BootLogo => {
                // A random mode may have changed the logo since the menu was loaded.
                let card = self.card.as_deref()?;
                self.logo = BootLogo::load(card);
                self.previewed = Some(self.logo);
                self.preview_bar = true;
                return Some(Entry::LogoPreview);
            }
            _ => {}
        }
        None
    }

    /// The preview while it is open.
    pub fn logo_view(&self) -> Option<LogoView> {
        self.previewed.map(|logo| LogoView {
            logo,
            in_use: logo == self.logo,
            favorite: self.logo_favorites.contains(&logo),
            bar: self.preview_bar,
        })
    }

    /// The previewed logo as the screen will show it at power-on.
    pub fn logo_image(&self, screen: (usize, usize)) -> Option<crate::bootlogo::Bmp> {
        crate::bootlogo::preview(self.card.as_deref()?, self.previewed?, screen)
    }

    /// Left or right in the preview: look at the next logo without choosing it.
    pub fn preview_step(&mut self, right: bool) {
        if let (Some(card), Some(logo)) = (&self.card, self.previewed) {
            self.previewed = Some(logo.step(card, right));
        }
    }

    /// X in the preview: star the logo on screen, or take its star away.
    pub fn preview_toggle_favorite(&mut self) {
        let (Some(card), Some(logo)) = (&self.card, self.previewed) else {
            return;
        };
        match spam_settings::logo::toggle_favorite(card, logo) {
            Ok(_) => self.logo_favorites = spam_settings::logo::favorites(card),
            Err(e) => eprintln!("slot: spam: could not save the favorite logos: {e}"),
        }
    }

    fn step_logo_mode(&mut self, right: bool) {
        let Some(card) = &self.card else {
            return;
        };
        let mode = self.logo_mode.step(right);
        match mode.save(card) {
            Ok(()) => self.logo_mode = mode,
            Err(e) => eprintln!("slot: spam: could not save the boot logo mode: {e}"),
        }
    }

    pub fn preview_toggle_bar(&mut self) {
        self.preview_bar = !self.preview_bar;
    }

    /// A in the preview: the logo on screen becomes the boot logo.
    pub fn preview_use(&mut self, now: f64) {
        if let Some(logo) = self.previewed.take() {
            self.set_logo(logo, now);
        }
    }

    pub fn preview_close(&mut self) {
        self.previewed = None;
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
            Entry::LogoPreview => {}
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

    fn connected_headset(&self) -> Option<&Headset> {
        let connected = self.bt.connected.as_deref()?;
        self.bt.paired.iter().find(|h| h.mac == connected)
    }

    /// Connects the paired headset, or disconnects the one that is playing.
    fn link(&mut self) {
        let Some(bluetooth) = &self.bluetooth else {
            return;
        };
        let started = match (self.connected_headset(), self.bt.paired.first()) {
            (Some(h), _) => bluetooth.disconnect(&h.mac),
            (None, Some(h)) => bluetooth.connect(&h.mac),
            (None, None) => false,
        };
        self.linking = started;
    }

    fn quick_pair(&mut self) {
        if self.bluetooth.as_ref().is_some_and(|b| b.quick_pair()) {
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
        let next = self.logo.step(card, right);
        self.set_logo(next, now);
    }

    fn set_logo(&mut self, logo: BootLogo, now: f64) {
        let Some(card) = &self.card else {
            return;
        };
        if logo == self.logo {
            return;
        }
        if let Err(e) = logo.save(card) {
            eprintln!("slot: spam: could not save the boot logo choice: {e}");
            return;
        }
        self.logo = logo;
        // The copy the launcher compares against is dropped, so if the install below
        // does not finish, the next start installs whatever is chosen by then.
        let _ = std::fs::remove_file(card.join(crate::bootlogo::INSTALLED_COPY));
        self.logo_due = Some(now + LOGO_REST_MS);
    }

    /// Called every frame. `page_open` is whether the Bluetooth page is on screen, and
    /// `on_shelf` whether no game is running, the only time the card is read for progress.
    pub fn tick(&mut self, now: f64, page_open: bool, on_shelf: bool) {
        if let Some(read) = self.progress_loading.as_ref().map(|rx| rx.try_recv()) {
            match read {
                Ok(progress) => {
                    self.progress = progress;
                    self.progress_loading = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => self.progress_loading = None,
            }
        }
        let stale = match self.progress_read {
            None => true,
            Some((stamp, at)) => stamp != self.sync_stamp && now - at >= PROGRESS_REST_MS,
        };
        if stale && on_shelf && self.account.enabled {
            self.read_progress(now);
        }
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
                    self.found.clear();
                    self.bt_note = "Paired";
                }
                BtEvent::Paired(false) => {
                    self.pairing = None;
                    self.bt_note = "Pairing Failed";
                }
                BtEvent::Forgot(_) => {}
                BtEvent::Linked(_) => self.linking = false,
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
        menu.hide(&mut hidden, false);
        hidden
    }

    #[test]
    fn every_spam_row_is_owned_and_no_slot_row_is() {
        let owned = QuickRow::ALL.into_iter().filter(|r| SpamMenu::owns(*r));
        assert_eq!(owned.count(), 20);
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

    /// A card with three of the shipped logos on it.
    fn logo_card() -> tempfile::TempDir {
        let card = card();
        for logo in [BootLogo::Slot, BootLogo::Spam, BootLogo::Sunset] {
            let file = card.path().join(logo.file());
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, b"BM").unwrap();
        }
        card
    }

    fn logo_text(menu: &SpamMenu) -> String {
        let at = SPAM_TEXT_ROWS
            .iter()
            .position(|row| *row == QuickRow::BootLogo)
            .unwrap();
        menu.texts()[at].clone()
    }

    #[test]
    fn the_logo_picker_saves_and_asks_for_a_fresh_install() {
        let card = logo_card();
        let installed = card.path().join(crate::bootlogo::INSTALLED_COPY);
        std::fs::create_dir_all(installed.parent().unwrap()).unwrap();
        std::fs::write(&installed, b"old").unwrap();
        let mut menu = SpamMenu::load(card.path());
        assert_eq!(logo_text(&menu), "Spam");
        menu.step(QuickRow::BootLogo, true, 0.0);
        assert_eq!(logo_text(&menu), "Slot");
        assert_eq!(BootLogo::load(card.path()), BootLogo::Slot);
        assert!(!installed.exists());
    }

    #[test]
    fn browsing_the_preview_changes_nothing_until_a_logo_is_used() {
        let card = logo_card();
        let mut menu = SpamMenu::load(card.path());
        assert_eq!(menu.logo_view(), None);
        assert_eq!(menu.open(QuickRow::BootLogo, 0.0), Some(Entry::LogoPreview));
        let view = menu.logo_view().unwrap();
        assert_eq!(
            (view.logo, view.in_use, view.bar),
            (BootLogo::Spam, true, true)
        );
        menu.preview_step(true);
        menu.preview_toggle_bar();
        let view = menu.logo_view().unwrap();
        assert_eq!(
            (view.logo, view.in_use, view.bar),
            (BootLogo::Slot, false, false)
        );
        assert_eq!(BootLogo::load(card.path()), BootLogo::Spam);
        menu.preview_close();
        assert_eq!(menu.logo_view(), None);
        assert_eq!(logo_text(&menu), "Spam");
    }

    #[test]
    fn x_in_the_preview_stars_the_logo_on_screen() {
        let card = logo_card();
        let mut menu = SpamMenu::load(card.path());
        menu.open(QuickRow::BootLogo, 0.0);
        menu.preview_step(true);
        assert!(!menu.logo_view().unwrap().favorite);
        menu.preview_toggle_favorite();
        assert!(menu.logo_view().unwrap().favorite);
        assert_eq!(
            spam_settings::logo::favorites(card.path()),
            [BootLogo::Slot]
        );
        assert!(SpamMenu::load(card.path())
            .logo_favorites
            .contains(&BootLogo::Slot));
        menu.preview_toggle_favorite();
        assert!(!menu.logo_view().unwrap().favorite);
        assert_eq!(
            BootLogo::load(card.path()),
            BootLogo::Spam,
            "a star picks nothing"
        );
    }

    #[test]
    fn the_logo_mode_row_steps_and_saves() {
        let card = logo_card();
        let mut menu = SpamMenu::load(card.path());
        let mode_text = |menu: &SpamMenu| {
            let at = SPAM_TEXT_ROWS
                .iter()
                .position(|row| *row == QuickRow::BootLogoMode)
                .unwrap();
            menu.texts()[at].clone()
        };
        assert_eq!(mode_text(&menu), "Fixed");
        menu.step(QuickRow::BootLogoMode, true, 0.0);
        assert_eq!(mode_text(&menu), "Random");
        menu.open(QuickRow::BootLogoMode, 0.0);
        assert_eq!(mode_text(&menu), "Random Favorites");
        assert_eq!(LogoMode::load(card.path()), LogoMode::Favorites);
        assert_eq!(mode_text(&SpamMenu::load(card.path())), "Random Favorites");
    }

    #[test]
    fn using_a_previewed_logo_saves_it_and_closes_the_preview() {
        let card = logo_card();
        let mut menu = SpamMenu::load(card.path());
        menu.open(QuickRow::BootLogo, 0.0);
        menu.preview_step(false);
        menu.preview_use(0.0);
        assert_eq!(menu.logo_view(), None);
        assert_eq!(logo_text(&menu), "Sunset");
        assert_eq!(BootLogo::load(card.path()), BootLogo::Sunset);
        menu.open(QuickRow::BootLogo, 0.0);
        assert!(
            menu.logo_view().unwrap().bar,
            "the bar is back on each visit"
        );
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
        next.set_sync(SyncStatus::Ready, None, 0, false);
        assert_eq!(text(&next, QuickRow::RaStatus), "Signed In");
    }

    /// A card with one cached game of eight achievements: one earned and sent, one earned
    /// and waiting, and a ROM on the shelf that belongs to it.
    fn achievement_card() -> (tempfile::TempDir, PathBuf) {
        let card = card();
        Account::set_username(card.path(), "Player").unwrap();
        Account::set_enabled(card.path(), true).unwrap();
        let rom = card.path().join("Games/GBA/Emerald.gba");
        std::fs::create_dir_all(rom.parent().unwrap()).unwrap();
        std::fs::write(&rom, b"rom").unwrap();
        // The account folder and cache file are named by MD5, of "player" and of "rom".
        let account = "912af0dff974604f1321254ca8ff38b6";
        let dir = card.path().join("Saves/RetroAchievements").join(account);
        std::fs::create_dir_all(&dir).unwrap();
        let hash = "5f397a1e588cfe96b4aa4bab7a5b1d44";
        let modified = rom.metadata().unwrap().modified().unwrap();
        let modified = modified.duration_since(std::time::UNIX_EPOCH).unwrap();
        let index = format!(
            r#"{{"{}":{{"size":3,"modified_ns":{},"hash":"{hash}"}}}}"#,
            rom.display(),
            modified.as_nanos()
        );
        std::fs::write(dir.join("library.json"), index).unwrap();
        let entries: Vec<String> = (1..=8)
            .map(|id| {
                format!(
                    r#"{{"ID":{id},"Title":"Badge {id}","Description":"Beat gym {id}","Points":10,"Flags":3,"MemAddr":"0=1"}}"#
                )
            })
            .collect();
        let game = format!(
            r#"[{{"ID":7,"ConsoleID":5,"Title":"Pokemon Emerald","Achievements":[{}]}},[2]]"#,
            entries.join(",")
        );
        std::fs::write(dir.join(format!("{hash}.json")), game).unwrap();
        let ledger = r#"{"5":{"id":5,"hash":"x","earned_at":1,"synced":false}}"#;
        std::fs::write(dir.join("unlocks.json"), ledger).unwrap();
        (card, rom)
    }

    fn read(menu: &mut SpamMenu) {
        let start = std::time::Instant::now();
        menu.tick(0.0, false, true);
        while menu.progress_loading.is_some() {
            assert!(start.elapsed().as_secs() < 10, "the list never arrived");
            std::thread::sleep(std::time::Duration::from_millis(5));
            menu.tick(0.0, false, true);
        }
    }

    #[test]
    fn the_achievement_list_shows_games_then_one_games_achievements() {
        let (card, rom) = achievement_card();
        let mut menu = SpamMenu::load(card.path());
        let canvas = slot_ui::Canvas::FRAMED;
        let empty = menu.achievement_screen(None, 0, canvas);
        assert_eq!(empty.lines[0].label, LIST_EMPTY);
        assert!(!menu.achievement_opens(None));
        read(&mut menu);

        let games = menu.achievement_screen(None, 0, canvas);
        assert_eq!(games.lines.len(), 1);
        assert_eq!(games.lines[0].label, "Pokemon Emerald");
        assert_eq!(games.lines[0].value.as_deref(), Some("2/8"));
        assert_eq!(
            menu.achievement_detail(None, 0).as_deref(),
            Some("Pokemon Emerald: 25% earned, 1 to upload")
        );
        assert!(menu.achievement_opens(None));

        // Eight achievements are two pages of five; the pointer is counted within its page.
        assert_eq!(menu.achievement_rows(Some(0)), 8);
        let first = menu.achievement_screen(Some(0), 1, canvas);
        let shown: Vec<_> = first
            .lines
            .iter()
            .map(|l| (l.label.as_str(), l.value.as_deref().unwrap()))
            .collect();
        assert_eq!(
            shown[..3],
            [
                ("Badge 5", "To Upload"),
                ("Badge 2", "Earned"),
                ("Badge 1", "10 Pts")
            ]
        );
        assert_eq!((first.lines.len(), first.selected), (5, 1));
        let second = menu.achievement_screen(Some(0), 7, canvas);
        assert_eq!((second.lines.len(), second.selected), (3, 2));
        assert_eq!(second.lines[2].label, "Badge 8");
        let paged = menu.achievement_paged(Some(0), 7);
        assert_eq!((paged.rows, paged.at, paged.total), (5, 7, 8));
        assert!(!menu.achievement_opens(Some(0)));

        // How a locked achievement is earned stays hidden until A asks for it, and is
        // hidden again when a game is opened. What is already earned is no secret.
        let detail = |menu: &SpamMenu, at| menu.achievement_detail(Some(0), at).unwrap();
        assert_eq!(detail(&menu, 7), "Badge 8: press A to show how to earn it");
        assert_eq!(detail(&menu, 0), "Badge 5: Beat gym 5");
        assert_eq!(menu.achievement_action(Some(0), 7), Some("Show"));
        assert_eq!(menu.achievement_action(Some(0), 0), None);
        assert_eq!(menu.achievement_action(None, 0), Some("Open"));
        menu.toggle_hints(Some(0));
        assert_eq!(detail(&menu, 7), "Badge 8: Beat gym 8");
        assert_eq!(menu.achievement_action(Some(0), 0), Some("Hide"));
        menu.toggle_hints(None);
        assert_eq!(menu.achievement_action(Some(0), 7), Some("Hide"));
        menu.hide_hints();
        assert_eq!(menu.achievement_action(Some(0), 7), Some("Show"));

        menu.set_sync(SyncStatus::Offline, None, 0, true);
        assert_eq!(menu.text(QuickRow::RaStatus), "1 to Upload");
        menu.set_sync(SyncStatus::Syncing, Some(40), 0, true);
        assert_eq!(menu.text(QuickRow::RaStatus), "Syncing 40%");
        assert_eq!(menu.shelf_mark(&rom).as_deref(), Some("2/8"));
        assert_eq!(menu.shelf_mark(Path::new("Games/GBA/Other.gba")), None);
    }

    #[test]
    fn left_and_right_jump_by_letter_in_the_games_and_by_page_inside_one() {
        use slot_achievements::{Entry, GameProgress};
        let game = |title: &str, earned: bool| GameProgress {
            title: title.to_string(),
            entries: (0..14)
                .map(|n| Entry {
                    title: format!("A{n}"),
                    description: String::new(),
                    points: 1,
                    earned: match earned && n == 0 {
                        true => Earned::Yes,
                        false => Earned::No,
                    },
                })
                .collect(),
        };
        let mut menu = SpamMenu::default();
        // As the reader sorts them: started games, then the rest, each by title.
        menu.progress.games = vec![
            game("Mario", true),
            game("Metroid", true),
            game("Zelda", true),
            game("Advance Wars", false),
            game("Astro Boy", false),
            game("Golden Sun", false),
        ];
        let right = |at| menu.achievement_jump(None, at, true);
        let left = |at| menu.achievement_jump(None, at, false);
        assert_eq!(
            [right(0), right(1), right(2), right(3), right(5)],
            [2, 2, 3, 5, 5]
        );
        assert_eq!(
            [left(5), left(4), left(3), left(2), left(1), left(0)],
            [3, 3, 2, 0, 0, 0]
        );
        let page = |at, to_right| menu.achievement_jump(Some(0), at, to_right);
        assert_eq!([page(0, true), page(5, true), page(12, true)], [5, 10, 13]);
        assert_eq!([page(13, false), page(4, false)], [8, 0]);
        assert_eq!(SpamMenu::default().achievement_jump(None, 0, true), 0);
    }

    #[test]
    fn the_achievement_switches_save_and_the_shelf_follows() {
        let (card, rom) = achievement_card();
        let mut menu = SpamMenu::load(card.path());
        read(&mut menu);
        assert_eq!(menu.value(QuickRow::RaShelf), Some(QuickValue::On));
        assert_eq!(menu.value(QuickRow::RaSyncWait), Some(QuickValue::On));
        assert!(menu.sync_before_sleep());
        assert_eq!(menu.open(QuickRow::RaShelf, 0.0), None);
        menu.step(QuickRow::RaSyncWait, true, 0.0);
        assert_eq!(menu.shelf_mark(&rom), None);
        assert!(!menu.sync_before_sleep());
        let next = SpamMenu::load(card.path());
        assert_eq!(next.value(QuickRow::RaShelf), Some(QuickValue::Off));
        assert_eq!(next.value(QuickRow::RaSyncWait), Some(QuickValue::Off));
    }

    #[test]
    fn the_list_is_read_again_only_when_a_sync_changed_it_and_not_too_often() {
        let (card, _rom) = achievement_card();
        let mut menu = SpamMenu::load(card.path());
        read(&mut menu);
        menu.tick(120_000.0, false, true);
        assert!(
            menu.progress_loading.is_none(),
            "read again with nothing new"
        );
        menu.set_sync(SyncStatus::Syncing, None, 1, true);
        menu.tick(30_000.0, false, true);
        assert!(menu.progress_loading.is_none(), "read again too soon");
        menu.tick(90_000.0, false, false);
        assert!(
            menu.progress_loading.is_none(),
            "read the card during a game"
        );
        menu.tick(90_000.0, false, true);
        assert!(menu.progress_loading.is_some());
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
            format!("[General]\nName={name}\nTrusted=true\n"),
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
        while menu.busy()
            || menu.linking
            || menu.bt_note == "Searching..."
            || menu.pairing.is_some()
        {
            assert!(start.elapsed().as_secs() < 10, "the script never answered");
            std::thread::sleep(std::time::Duration::from_millis(10));
            menu.tick(0.0, true, false);
        }
    }

    #[test]
    fn bluetooth_rows_follow_the_switch_and_the_pairings() {
        let card = card();
        let mut menu = bluetooth_menu(card.path());
        assert_eq!(menu.value(QuickRow::Bluetooth), Some(QuickValue::On));
        assert_eq!(menu.text(QuickRow::BtHeadset), "None Paired");
        pair_on_disk(card.path(), "AA:BB:CC:00:11:22", "A Very Long Headset Name");
        menu.tick(5000.0, true, false);
        assert_eq!(menu.text(QuickRow::BtHeadset), "Not Connected");
        std::fs::write(card.path().join("route"), "AA:BB:CC:00:11:22\n").unwrap();
        menu.tick(7000.0, true, false);
        assert_eq!(menu.text(QuickRow::BtHeadset), "A Very Long H...");
        assert!(!hidden(&menu).contains(&QuickRow::BtHeadset));
        menu.step(QuickRow::BtPower, true, 0.0);
        assert_eq!(menu.value(QuickRow::BtPower), Some(QuickValue::Off));
        assert!(hidden(&menu).contains(&QuickRow::BtHeadset));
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
        assert_eq!(menu.headset_action(0), Some("Disconnect"));
        assert_eq!(menu.headset_screen(0).message, Some(FORGET_HINT));
        assert_eq!(menu.headset_screen(1).message, None);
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
    fn forgetting_a_headset_takes_two_presses_of_x() {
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
        assert_eq!(menu.headset_action(0), Some("Connect"));
        menu.headset_forget(0);
        assert_eq!(labels(&menu)[0].1.as_deref(), Some("Forget? Press X"));
        menu.headset_left();
        assert_eq!(labels(&menu)[0].1.as_deref(), Some("Not Connected"));
        assert!(!log.exists());
        menu.headset_forget(0);
        menu.headset_forget(0);
        settle(&mut menu);
        assert_eq!(
            std::fs::read_to_string(&log).unwrap().trim(),
            "AA:BB:CC:00:11:22"
        );
    }

    #[test]
    fn a_on_a_paired_headset_connects_or_disconnects_it() {
        let card = card();
        std::fs::create_dir_all(card.path().join("System")).unwrap();
        let log = card.path().join("asked");
        std::fs::write(
            card.path().join("System/btaudio.sh"),
            format!("echo \"$1 $2\" >> '{}'\n", log.display()),
        )
        .unwrap();
        pair_on_disk(card.path(), "AA:BB:CC:00:11:22", "AirPods Pro");
        let mut menu = bluetooth_menu(card.path());
        menu.open_headsets();
        menu.headset_press(0);
        assert_eq!(labels(&menu)[0].1.as_deref(), Some("Working..."));
        settle(&mut menu);
        std::fs::write(card.path().join("route"), "AA:BB:CC:00:11:22\n").unwrap();
        menu.tick(9000.0, true, false);
        menu.headset_press(0);
        settle(&mut menu);
        // The in-game Headset row is the same switch.
        menu.open(QuickRow::BtLink, 0.0);
        assert_eq!(menu.text(QuickRow::BtLink), "Switching...");
        settle(&mut menu);
        assert_eq!(
            std::fs::read_to_string(&log).unwrap(),
            "connect AA:BB:CC:00:11:22\ndisconnect AA:BB:CC:00:11:22\ndisconnect AA:BB:CC:00:11:22\n"
        );
        let shelf = hidden(&menu);
        assert!(shelf.contains(&QuickRow::BtLink) && shelf.contains(&QuickRow::BtQuickPair));
        let mut game = Vec::new();
        menu.hide(&mut game, true);
        assert_eq!(game, [QuickRow::BtHeadset]);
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
