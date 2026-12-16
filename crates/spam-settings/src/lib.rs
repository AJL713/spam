//! Settings spam adds on top of slot, kept apart from slot's own state so the fork stays
//! easy to rebase. Everything here is plain files on the card that the shell scripts in
//! `card/System` read too, so a setting changed in the menu and one edited by hand agree.

pub mod bluetooth;
pub mod conf;
pub mod logo;
pub mod power;
pub mod shelf;
pub mod wallpaper;

pub use bluetooth::{Bluetooth, BtEvent, BtView, Headset};
pub use logo::{BootLogo, LogoMode};
pub use power::PowerConf;

/// spam's own settings file on the card. `power.conf` stays separate because the sleep
/// scripts already shipped with it.
pub const SPAM_CONF: &str = "Config/spam.conf";
