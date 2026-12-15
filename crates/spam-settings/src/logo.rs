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
const MODE_KEY: &str = "boot_logo_mode";
const FAVORITES_KEY: &str = "boot_logo_favorites";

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
/// order the picker steps through them: the user's own, spam's, slot's, the dark ones,
/// then the ones that light the whole screen. Apart from `spam_full` and `custom`, the value is
/// also the file name under `System/bootlogos`, which is how `launch_frontend.sh` finds it.
const NAMES: [(BootLogo, &str, &str); 22] = [
    (BootLogo::Custom, "custom", "Custom"),
    (BootLogo::Spam, "spam_full", "Spam"),
    (BootLogo::Slot, "slot", "Slot"),
    (BootLogo::PinkDot, "pink_dot", "Pink Dot"),
    (BootLogo::Sunset, "sunset", "Sunset"),
    (BootLogo::Marker, "marker", "Marker"),
    (BootLogo::Terminal, "terminal", "Terminal"),
    (BootLogo::Outline, "outline", "Outline"),
    (BootLogo::Ocean, "ocean", "Ocean"),
    (BootLogo::Arcade, "arcade", "Arcade"),
    (BootLogo::Shadow, "shadow", "Shadow"),
    (BootLogo::Pixel, "pixel", "Pixel"),
    (BootLogo::RetroStripes, "retro_stripes", "Retro Stripes"),
    (BootLogo::AmberCrt, "amber_crt", "Amber CRT"),
    (BootLogo::Mint, "mint", "Mint"),
    (BootLogo::Neon, "neon", "Neon"),
    (BootLogo::Chrome, "chrome", "Chrome"),
    (BootLogo::Halftone, "halftone", "Halftone"),
    (BootLogo::Glitch, "glitch", "Glitch"),
    (BootLogo::Candy, "candy", "Candy"),
    (BootLogo::Cream, "cream", "Cream"),
    (BootLogo::OliveLcd, "olive_lcd", "Olive LCD"),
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

    /// Whether the card holds this logo. The user's file also has to start like a bmp:
    /// an empty or half-copied `Config/bootlogo.bmp` is no logo, and offering it would
    /// leave a blank screen at power-on.
    pub fn on_card(self, card: &Path) -> bool {
        let file = card.join(self.file());
        match self {
            BootLogo::Custom => looks_like_bmp(&file),
            _ => file.is_file(),
        }
    }

    /// What the menu offers: the choices whose file is on the card, so Custom only
    /// appears once the user has added one.
    pub fn choices(card: &Path) -> Vec<BootLogo> {
        BootLogo::all().filter(|logo| logo.on_card(card)).collect()
    }

    /// With nothing chosen, a user's own file wins, as it always has in slot.
    pub fn load(card: &Path) -> BootLogo {
        let custom = BootLogo::Custom.on_card(card);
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

/// A bmp starts with `BM` and a 54-byte header. What follows is left to the boot loader,
/// which draws some files slot itself cannot read.
fn looks_like_bmp(file: &Path) -> bool {
    use std::io::Read;
    let mut magic = [0u8; 2];
    std::fs::File::open(file)
        .and_then(|mut f| {
            f.read_exact(&mut magic)?;
            f.metadata()
        })
        .is_ok_and(|meta| magic == *b"BM" && meta.len() > 54)
}

/// Whether the boot logo stays as chosen or changes at every power-on.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum LogoMode {
    Fixed,
    /// A different logo each power-on, from every logo on the card.
    Random,
    /// A different logo each power-on, from the starred ones.
    Favorites,
}

impl LogoMode {
    pub const ALL: [LogoMode; 3] = [LogoMode::Fixed, LogoMode::Random, LogoMode::Favorites];

    pub fn key(self) -> &'static str {
        match self {
            LogoMode::Fixed => "fixed",
            LogoMode::Random => "random",
            LogoMode::Favorites => "favorites",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            LogoMode::Fixed => "Fixed",
            LogoMode::Random => "Random",
            LogoMode::Favorites => "Random Favorites",
        }
    }

    pub fn load(card: &Path) -> LogoMode {
        conf::get(&conf::read(&card.join(SPAM_CONF)), MODE_KEY)
            .and_then(|key| LogoMode::ALL.into_iter().find(|mode| mode.key() == key))
            .unwrap_or(LogoMode::Fixed)
    }

    /// Fixed is the default, so it is saved as no line at all.
    pub fn save(self, card: &Path) -> io::Result<()> {
        let value = Some(self.key()).filter(|_| self != LogoMode::Fixed);
        conf::update(&card.join(SPAM_CONF), MODE_KEY, value)
    }

    pub fn step(self, right: bool) -> LogoMode {
        let n = LogoMode::ALL.len();
        let at = LogoMode::ALL.iter().position(|m| *m == self).unwrap_or(0);
        LogoMode::ALL[if right {
            (at + 1) % n
        } else {
            (at + n - 1) % n
        }]
    }
}

/// The starred logos, in picker order.
pub fn favorites(card: &Path) -> Vec<BootLogo> {
    let saved = conf::get(&conf::read(&card.join(SPAM_CONF)), FAVORITES_KEY).unwrap_or_default();
    let keys: Vec<&str> = saved.split(',').map(str::trim).collect();
    BootLogo::all()
        .filter(|logo| keys.contains(&logo.key()))
        .collect()
}

/// Stars a logo, or takes its star away. Returns whether it is starred now.
pub fn toggle_favorite(card: &Path, logo: BootLogo) -> io::Result<bool> {
    let mut starred = favorites(card);
    let now = !starred.contains(&logo);
    match now {
        true => starred.push(logo),
        false => starred.retain(|l| *l != logo),
    }
    let keys: Vec<&str> = BootLogo::all()
        .filter(|l| starred.contains(l))
        .map(BootLogo::key)
        .collect();
    let value = keys.join(",");
    conf::update(
        &card.join(SPAM_CONF),
        FAVORITES_KEY,
        Some(value.as_str()).filter(|v| !v.is_empty()),
    )?;
    Ok(now)
}

/// In a random mode, chooses and saves the logo for the next power-on: one of the logos
/// on the card other than the current one, from the starred ones in Favorites. With no
/// starred logo on the card, Favorites draws from all of them. `seed` is any number that
/// differs from one call to the next. Returns the new logo, or None when nothing changed.
pub fn roll(card: &Path, seed: u64) -> io::Result<Option<BootLogo>> {
    let mode = LogoMode::load(card);
    if mode == LogoMode::Fixed {
        return Ok(None);
    }
    let on_card = BootLogo::choices(card);
    let starred = favorites(card);
    let mut pool: Vec<BootLogo> = on_card
        .iter()
        .copied()
        .filter(|logo| mode == LogoMode::Random || starred.contains(logo))
        .collect();
    if pool.is_empty() {
        pool = on_card;
    }
    let current = BootLogo::load(card);
    if pool.len() > 1 {
        pool.retain(|logo| *logo != current);
    }
    let Some(next) = pool
        .get((seed % pool.len().max(1) as u64) as usize)
        .copied()
    else {
        return Ok(None);
    };
    if next == current {
        return Ok(None);
    }
    next.save(card)?;
    Ok(Some(next))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn user_bmp() -> Vec<u8> {
        let mut bmp = b"BM".to_vec();
        bmp.resize(60, 0);
        bmp
    }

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
        fs::write(card.join(USER_LOGO), user_bmp()).unwrap();
        assert_eq!(BootLogo::load(&card), BootLogo::Custom);
        BootLogo::Slot.save(&card).unwrap();
        assert_eq!(BootLogo::load(&card), BootLogo::Slot);
        assert!(card.join(USER_LOGO).is_file(), "the user's file is kept");
        let _ = fs::remove_dir_all(card);
    }

    #[test]
    fn an_empty_or_foreign_user_file_is_not_a_logo() {
        let card = card("blank");
        for junk in [
            &b""[..],
            b"BM",
            b"not a bitmap, though long enough to hold a header.........",
        ] {
            fs::write(card.join(USER_LOGO), junk).unwrap();
            assert!(!BootLogo::choices(&card).contains(&BootLogo::Custom));
            assert_eq!(BootLogo::load(&card), BootLogo::Spam);
        }
        conf::update(&card.join(SPAM_CONF), KEY, Some("custom")).unwrap();
        assert_eq!(BootLogo::load(&card), BootLogo::Spam);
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
        fs::write(card.join(USER_LOGO), user_bmp()).unwrap();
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
        assert_eq!(choices[..2], [BootLogo::Spam, BootLogo::Slot]);
        assert_eq!(
            choices[choices.len() - 2..],
            [BootLogo::Cream, BootLogo::OliveLcd]
        );
        let mut logo = choices[0];
        let mut seen = Vec::new();
        for _ in 0..choices.len() {
            seen.push(logo);
            logo = logo.step(&card, true);
        }
        assert_eq!(seen, choices);
        assert_eq!(logo, choices[0]);
        assert_eq!(BootLogo::Spam.step(&card, false), BootLogo::OliveLcd);
        let _ = fs::remove_dir_all(card);
    }

    #[test]
    fn a_users_logo_comes_first() {
        let card = card("first");
        fs::write(card.join(USER_LOGO), user_bmp()).unwrap();
        assert_eq!(BootLogo::choices(&card)[0], BootLogo::Custom);
        let _ = fs::remove_dir_all(card);
    }

    #[test]
    fn the_mode_is_saved_and_fixed_leaves_no_line() {
        let card = card("mode");
        assert_eq!(LogoMode::load(&card), LogoMode::Fixed);
        LogoMode::Favorites.save(&card).unwrap();
        assert_eq!(LogoMode::load(&card), LogoMode::Favorites);
        LogoMode::Fixed.save(&card).unwrap();
        assert!(!conf::read(&card.join(SPAM_CONF)).contains(MODE_KEY));
        assert_eq!(LogoMode::Fixed.step(true), LogoMode::Random);
        assert_eq!(LogoMode::Fixed.step(false), LogoMode::Favorites);
        let _ = fs::remove_dir_all(card);
    }

    #[test]
    fn stars_are_toggled_and_kept_in_picker_order() {
        let card = card("stars");
        assert!(favorites(&card).is_empty());
        assert!(toggle_favorite(&card, BootLogo::Neon).unwrap());
        assert!(toggle_favorite(&card, BootLogo::Sunset).unwrap());
        assert_eq!(favorites(&card), [BootLogo::Sunset, BootLogo::Neon]);
        assert!(!toggle_favorite(&card, BootLogo::Sunset).unwrap());
        assert_eq!(favorites(&card), [BootLogo::Neon]);
        assert!(!toggle_favorite(&card, BootLogo::Neon).unwrap());
        assert!(!conf::read(&card.join(SPAM_CONF)).contains(FAVORITES_KEY));
        let _ = fs::remove_dir_all(card);
    }

    #[test]
    fn a_fixed_logo_is_never_rolled() {
        let card = card("fixed");
        assert_eq!(roll(&card, 7).unwrap(), None);
        assert_eq!(BootLogo::load(&card), BootLogo::Spam);
        let _ = fs::remove_dir_all(card);
    }

    #[test]
    fn random_always_moves_to_another_logo_on_the_card() {
        let card = card("random");
        LogoMode::Random.save(&card).unwrap();
        let mut seen = Vec::new();
        for seed in 0..400u64 {
            let before = BootLogo::load(&card);
            let next = roll(&card, seed.wrapping_mul(2_654_435_761) >> 5)
                .unwrap()
                .unwrap();
            assert_ne!(next, before);
            assert_eq!(BootLogo::load(&card), next);
            assert_ne!(next, BootLogo::Custom, "there is no user file on this card");
            if !seen.contains(&next) {
                seen.push(next);
            }
        }
        assert_eq!(seen.len(), BootLogo::choices(&card).len());
        let _ = fs::remove_dir_all(card);
    }

    #[test]
    fn favorites_rolls_among_the_stars() {
        let card = card("favs");
        LogoMode::Favorites.save(&card).unwrap();
        for logo in [BootLogo::Mint, BootLogo::Glitch, BootLogo::Cream] {
            toggle_favorite(&card, logo).unwrap();
        }
        for seed in 0..50 {
            let next = roll(&card, seed).unwrap().unwrap();
            assert!([BootLogo::Mint, BootLogo::Glitch, BootLogo::Cream].contains(&next));
        }
        let _ = fs::remove_dir_all(card);
    }

    #[test]
    fn one_star_stays_put_and_no_stars_draws_from_every_logo() {
        let card = card("fewstars");
        LogoMode::Favorites.save(&card).unwrap();
        assert!(roll(&card, 3).unwrap().is_some(), "no stars: any logo");
        toggle_favorite(&card, BootLogo::Pixel).unwrap();
        assert_eq!(roll(&card, 4).unwrap(), Some(BootLogo::Pixel));
        assert_eq!(roll(&card, 5).unwrap(), None, "the only star is already up");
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
