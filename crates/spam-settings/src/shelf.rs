//! Whether the shelf shows each game's achievement progress. A `ra_shelf_progress=` line
//! in `spam.conf`, apart from slot's own Show Titles setting.

use crate::{conf, SPAM_CONF};
use std::io;
use std::path::Path;

const KEY: &str = "ra_shelf_progress";

pub fn shelf_progress(card: &Path) -> bool {
    conf::get(&conf::read(&card.join(SPAM_CONF)), KEY).as_deref() != Some("off")
}

/// On is the default, so only off is written.
pub fn set_shelf_progress(card: &Path, on: bool) -> io::Result<()> {
    conf::update(&card.join(SPAM_CONF), KEY, (!on).then_some("off"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_on_until_turned_off_and_keeps_other_lines() {
        let card = std::env::temp_dir().join(format!("spam-shelf-{}", std::process::id()));
        conf::write(&card.join(SPAM_CONF), "boot_logo=spam\n").unwrap();
        assert!(shelf_progress(&card));
        set_shelf_progress(&card, false).unwrap();
        assert!(!shelf_progress(&card));
        set_shelf_progress(&card, true).unwrap();
        assert_eq!(conf::read(&card.join(SPAM_CONF)), "boot_logo=spam\n");
        let _ = std::fs::remove_dir_all(card);
    }
}
