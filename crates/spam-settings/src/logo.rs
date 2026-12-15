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

/// Every shipped logo is a small wordmark on a plain background. It is centred on a
/// panel-sized fill of that background, so one file suits every screen size.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BootLogo {
    Slot,
    Spam,
    PinkDot,
    Sunset,
    Marker,
    Terminal,
    Outline,
    Cream,
    Ocean,
    Arcade,
    Shadow,
    Pixel,
    RetroStripes,
    AmberCrt,
    Mint,
    Neon,
    Chrome,
    OliveLcd,
    Halftone,
    Glitch,
    Candy,
    /// The user's own `Config/bootlogo.bmp`.
    Custom,
}

/// Each logo with the value written to `spam.conf` and the name the menu shows, in the
/// order the picker steps through them. Apart from `spam_full` and `custom`, the value is
/// also the file name under `System/bootlogos`, which is how `launch_frontend.sh` finds it.
const NAMES: [(BootLogo, &str, &str); 22] = [
    (BootLogo::Slot, "slot", "Slot"),
    (BootLogo::Spam, "spam_full", "Spam"),
    (BootLogo::PinkDot, "pink_dot", "Pink Dot"),
    (BootLogo::Sunset, "sunset", "Sunset"),
    (BootLogo::Marker, "marker", "Marker"),
    (BootLogo::Terminal, "terminal", "Terminal"),
    (BootLogo::Outline, "outline", "Outline"),
    (BootLogo::Cream, "cream", "Cream"),
    (BootLogo::Ocean, "ocean", "Ocean"),
    (BootLogo::Arcade, "arcade", "Arcade"),
    (BootLogo::Shadow, "shadow", "Shadow"),
    (BootLogo::Pixel, "pixel", "Pixel"),
    (BootLogo::RetroStripes, "retro_stripes", "Retro Stripes"),
    (BootLogo::AmberCrt, "amber_crt", "Amber CRT"),
    (BootLogo::Mint, "mint", "Mint"),
    (BootLogo::Neon, "neon", "Neon"),
    (BootLogo::Chrome, "chrome", "Chrome"),
    (BootLogo::OliveLcd, "olive_lcd", "Olive LCD"),
    (BootLogo::Halftone, "halftone", "Halftone"),
    (BootLogo::Glitch, "glitch", "Glitch"),
    (BootLogo::Candy, "candy", "Candy"),
    (BootLogo::Custom, "custom", "Custom"),
];

impl BootLogo {
    pub fn all() -> impl Iterator<Item = BootLogo> {
        NAMES.into_iter().map(|(logo, _, _)| logo)
    }

    fn names(self) -> (&'static str, &'static str) {
        NAMES
            .into_iter()
            .find(|(logo, _, _)| *logo == self)
            .map_or(("", ""), |(_, key, label)| (key, label))
    }

    /// The value written to `spam.conf`.
    pub fn key(self) -> &'static str {
        self.names().0
    }

    /// The name the menu shows.
    pub fn label(self) -> &'static str {
        self.names().1
    }

    /// `spam` was once the wordmark as a plate on black, which showed as a grey box.
    fn parse(key: &str) -> Option<BootLogo> {
        match key {
            "spam" => Some(BootLogo::Spam),
            key => BootLogo::all().find(|logo| logo.key() == key),
        }
    }

    /// The file this choice installs, relative to the card.
    pub fn file(self) -> String {
        match self {
            BootLogo::Spam => SPAM_LOGO.to_string(),
            BootLogo::Custom => USER_LOGO.to_string(),
            shipped => format!("System/bootlogos/{}.bmp", shipped.key()),
        }
    }

    /// Whether the file is a small wordmark to centre on a panel-sized background of its
    /// own colour. Otherwise it is installed byte for byte.
    pub fn fills_panel(self) -> bool {
        self != BootLogo::Custom
    }

    /// What the menu offers: the choices whose file is on the card, so Custom only
    /// appears once the user has added one.
    pub fn choices(card: &Path) -> Vec<BootLogo> {
        BootLogo::all()
            .filter(|logo| card.join(logo.file()).is_file())
            .collect()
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
            (None, false) => BootLogo::Spam,
        }
    }

    pub fn save(self, card: &Path) -> io::Result<()> {
        conf::update(&card.join(SPAM_CONF), KEY, Some(self.key()))
    }

    /// The next choice, or this one when the card offers nothing else.
    pub fn step(self, card: &Path, right: bool) -> BootLogo {
        let choices = BootLogo::choices(card);
        let n = choices.len();
        if n == 0 {
            return self;
        }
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

    /// A card holding every shipped logo, as an installed one does.
    fn card(name: &str) -> std::path::PathBuf {
        let card = std::env::temp_dir().join(format!("spam-logo-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&card);
        fs::create_dir_all(card.join("Config")).unwrap();
        fs::create_dir_all(card.join("System/bootlogos")).unwrap();
        for logo in BootLogo::all() {
            if logo != BootLogo::Custom {
                fs::write(card.join(logo.file()), b"BM").unwrap();
            }
        }
        card
    }

    #[test]
    fn a_fresh_card_shows_the_spam_logo() {
        let card = card("fresh");
        assert_eq!(BootLogo::load(&card), BootLogo::Spam);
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
        assert_eq!(BootLogo::load(&card), BootLogo::Spam);
        let _ = fs::remove_dir_all(card);
    }

    #[test]
    fn the_old_plate_choice_reads_as_the_spam_logo() {
        let card = card("plate");
        conf::update(&card.join(SPAM_CONF), KEY, Some("spam")).unwrap();
        assert_eq!(BootLogo::load(&card), BootLogo::Spam);
        let _ = fs::remove_dir_all(card);
    }

    #[test]
    fn every_choice_survives_a_save() {
        let card = card("keys");
        fs::write(card.join(USER_LOGO), b"BM").unwrap();
        for logo in BootLogo::all() {
            logo.save(&card).unwrap();
            assert_eq!(BootLogo::load(&card), logo);
        }
        let _ = fs::remove_dir_all(card);
    }

    #[test]
    fn every_logo_has_its_own_value_and_name() {
        let mut keys: Vec<&str> = BootLogo::all().map(BootLogo::key).collect();
        let mut labels: Vec<&str> = BootLogo::all().map(BootLogo::label).collect();
        assert!(keys.iter().chain(&labels).all(|name| !name.is_empty()));
        let n = keys.len();
        keys.sort_unstable();
        keys.dedup();
        labels.sort_unstable();
        labels.dedup();
        assert_eq!((keys.len(), labels.len()), (n, n));
        assert!(keys
            .iter()
            .all(|k| k.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')));
    }

    #[test]
    fn every_shipped_logo_is_in_the_card_folder() {
        let shipped = concat!(env!("CARGO_MANIFEST_DIR"), "/../../card");
        let on_card = BootLogo::choices(Path::new(shipped));
        let shipped: Vec<BootLogo> = BootLogo::all().filter(|l| *l != BootLogo::Custom).collect();
        assert_eq!(on_card, shipped);
    }

    #[test]
    fn stepping_wraps_through_the_choices() {
        let card = card("step");
        let choices = BootLogo::choices(&card);
        let mut logo = BootLogo::Slot;
        let mut seen = Vec::new();
        for _ in 0..choices.len() {
            seen.push(logo);
            logo = logo.step(&card, true);
        }
        assert_eq!(seen, choices);
        assert_eq!(logo, BootLogo::Slot);
        assert_eq!(BootLogo::Slot.step(&card, false), BootLogo::Candy);
        let _ = fs::remove_dir_all(card);
    }

    #[test]
    fn a_logo_missing_from_the_card_is_not_offered() {
        let card = card("missing");
        fs::remove_file(card.join(BootLogo::Sunset.file())).unwrap();
        assert!(!BootLogo::choices(&card).contains(&BootLogo::Sunset));
        assert_eq!(BootLogo::PinkDot.step(&card, true), BootLogo::Marker);
        let _ = fs::remove_dir_all(card);
    }
}
