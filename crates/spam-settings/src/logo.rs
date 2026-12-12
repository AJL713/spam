//! Which boot logo the card installs. The choice is a `boot_logo=` line in `spam.conf`,
//! read by `launch_frontend.sh` and by slot's boot logo installer.

use crate::{conf, SPAM_CONF};
use std::io;
use std::path::Path;

/// The logo spam ships, a cropped wordmark.
pub const SPAM_LOGO: &str = "System/bootlogo.bmp";
/// slot's original wordmark, kept so the picker can offer it.
pub const SLOT_LOGO: &str = "System/bootlogos/slot.bmp";
/// A logo the user copied to the card. Installed as it is.
pub const USER_LOGO: &str = "Config/bootlogo.bmp";

const KEY: &str = "boot_logo";

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BootLogo {
    /// slot's wordmark, filled out to the whole panel.
    Slot,
    /// The spam wordmark as a small plate in the middle of a black screen.
    Spam,
    /// The spam wordmark with its background filled out to the whole panel.
    SpamFull,
    /// The user's own `Config/bootlogo.bmp`.
    Custom,
}

impl BootLogo {
    pub fn key(self) -> &'static str {
        match self {
            BootLogo::Slot => "slot",
            BootLogo::Spam => "spam",
            BootLogo::SpamFull => "spam_full",
            BootLogo::Custom => "custom",
        }
    }

    fn parse(key: &str) -> Option<BootLogo> {
        [
            BootLogo::Slot,
            BootLogo::Spam,
            BootLogo::SpamFull,
            BootLogo::Custom,
        ]
        .into_iter()
        .find(|logo| logo.key() == key)
    }

    /// The file this choice installs, relative to the card.
    pub fn file(self) -> &'static str {
        match self {
            BootLogo::Slot => SLOT_LOGO,
            BootLogo::Spam | BootLogo::SpamFull => SPAM_LOGO,
            BootLogo::Custom => USER_LOGO,
        }
    }

    /// Whether the file is a small wordmark to centre on a panel-sized background of its
    /// own colour. Otherwise it is installed byte for byte.
    pub fn fills_panel(self) -> bool {
        matches!(self, BootLogo::Slot | BootLogo::SpamFull)
    }

    /// What the menu offers. Custom only appears while the user's file is on the card.
    pub fn choices(card: &Path) -> Vec<BootLogo> {
        let mut choices = vec![BootLogo::Slot, BootLogo::Spam, BootLogo::SpamFull];
        if card.join(USER_LOGO).is_file() {
            choices.push(BootLogo::Custom);
        }
        choices
    }

    /// With nothing chosen, a user's own file wins, as it always has in slot.
    pub fn load(card: &Path) -> BootLogo {
        let custom = card.join(USER_LOGO).is_file();
        let chosen = conf::get(&conf::read(&card.join(SPAM_CONF)), KEY)
            .and_then(|key| BootLogo::parse(&key))
            .filter(|logo| *logo != BootLogo::Custom || custom);
        match (chosen, custom) {
            (Some(logo), _) => logo,
            (None, true) => BootLogo::Custom,
            (None, false) => BootLogo::SpamFull,
        }
    }

    pub fn save(self, card: &Path) -> io::Result<()> {
        conf::update(&card.join(SPAM_CONF), KEY, Some(self.key()))
    }

    pub fn step(self, card: &Path, right: bool) -> BootLogo {
        let choices = BootLogo::choices(card);
        let n = choices.len();
        let at = choices.iter().position(|c| *c == self).unwrap_or(0);
        choices[if right {
            (at + 1) % n
        } else {
            (at + n - 1) % n
        }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn card(name: &str) -> std::path::PathBuf {
        let card = std::env::temp_dir().join(format!("spam-logo-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&card);
        fs::create_dir_all(card.join("Config")).unwrap();
        card
    }

    #[test]
    fn a_fresh_card_shows_the_full_screen_spam_logo() {
        let card = card("fresh");
        assert_eq!(BootLogo::load(&card), BootLogo::SpamFull);
        assert!(!BootLogo::choices(&card).contains(&BootLogo::Custom));
        let _ = fs::remove_dir_all(card);
    }

    #[test]
    fn a_users_file_wins_until_the_menu_picks_another() {
        let card = card("custom");
        fs::write(card.join(USER_LOGO), b"BM").unwrap();
        assert_eq!(BootLogo::load(&card), BootLogo::Custom);
        BootLogo::Slot.save(&card).unwrap();
        assert_eq!(BootLogo::load(&card), BootLogo::Slot);
        assert!(card.join(USER_LOGO).is_file(), "the user's file is kept");
        let _ = fs::remove_dir_all(card);
    }

    #[test]
    fn custom_without_a_file_falls_back() {
        let card = card("gone");
        conf::update(&card.join(SPAM_CONF), KEY, Some("custom")).unwrap();
        assert_eq!(BootLogo::load(&card), BootLogo::SpamFull);
        let _ = fs::remove_dir_all(card);
    }

    #[test]
    fn stepping_wraps_through_the_choices() {
        let card = card("step");
        let mut logo = BootLogo::Slot;
        let mut seen = Vec::new();
        for _ in 0..3 {
            seen.push(logo);
            logo = logo.step(&card, true);
        }
        assert_eq!(seen, BootLogo::choices(&card));
        assert_eq!(logo, BootLogo::Slot);
        assert_eq!(BootLogo::Slot.step(&card, false), BootLogo::SpamFull);
        let _ = fs::remove_dir_all(card);
    }
}
