//! spam's built-in wallpapers. The build carries them in `System/wallpapers`; this copies
//! each one into the card's `Wallpapers` folder once, where slot's own Settings > Shelf >
//! Wallpaper picker lists them next to the user's own PNGs. Names already copied are
//! remembered in `spam.conf`, so a wallpaper the user deletes stays deleted, and a later
//! release can still add new ones.

use std::fs;
use std::io;
use std::path::Path;

use crate::{conf, SPAM_CONF};

/// Where the build puts spam's wallpapers.
pub const SHIPPED: &str = "System/wallpapers";
/// The folder slot's Wallpaper picker reads.
pub const WALLPAPERS: &str = "Wallpapers";
const KEY: &str = "wallpapers_given";

/// Copies every shipped wallpaper not given before and returns the names it copied.
pub fn give(card: &Path) -> io::Result<Vec<String>> {
    let shipped = shipped(card);
    if shipped.is_empty() {
        return Ok(Vec::new());
    }
    let conf_path = card.join(SPAM_CONF);
    let text = conf::read(&conf_path);
    let mut given: Vec<String> = conf::get(&text, KEY)
        .unwrap_or_default()
        .split(',')
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect();
    let dir = card.join(WALLPAPERS);
    let mut copied = Vec::new();
    let mut changed = false;
    for name in shipped {
        if given.contains(&name) {
            continue;
        }
        let dest = dir.join(&name);
        if !dest.exists() {
            fs::create_dir_all(&dir)?;
            let tmp = dir.join(format!(".{name}.tmp"));
            fs::copy(card.join(SHIPPED).join(&name), &tmp)?;
            fs::rename(&tmp, &dest)?;
            copied.push(name.clone());
        }
        given.push(name);
        changed = true;
    }
    if changed {
        conf::write(&conf_path, &conf::set(&text, KEY, Some(&given.join(","))))?;
    }
    Ok(copied)
}

/// Shipped PNG names, sorted. Names with a comma are skipped: `spam.conf` keeps the list
/// comma-separated.
fn shipped(card: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(card.join(SHIPPED)) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.to_lowercase().ends_with(".png") && !name.contains(','))
        .filter(|name| !name.starts_with('.'))
        .collect();
    names.sort();
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("spam-wall-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join(SHIPPED)).unwrap();
        for name in ["Spam A.png", "Spam B.png", "notes.txt"] {
            fs::write(dir.join(SHIPPED).join(name), name).unwrap();
        }
        dir
    }

    #[test]
    fn copies_each_shipped_png_once() {
        let card = card("once");
        assert_eq!(give(&card).unwrap(), ["Spam A.png", "Spam B.png"]);
        assert_eq!(
            fs::read(card.join("Wallpapers/Spam A.png")).unwrap(),
            b"Spam A.png"
        );
        assert!(!card.join("Wallpapers/notes.txt").exists());
        assert!(give(&card).unwrap().is_empty());
        fs::remove_dir_all(&card).unwrap();
    }

    #[test]
    fn a_deleted_wallpaper_stays_deleted() {
        let card = card("deleted");
        give(&card).unwrap();
        fs::remove_file(card.join("Wallpapers/Spam A.png")).unwrap();
        assert!(give(&card).unwrap().is_empty());
        assert!(!card.join("Wallpapers/Spam A.png").exists());
        fs::remove_dir_all(&card).unwrap();
    }

    #[test]
    fn a_new_release_adds_only_the_new_ones_and_keeps_the_users_file() {
        let card = card("new");
        give(&card).unwrap();
        fs::write(card.join(SHIPPED).join("Spam C.png"), "C").unwrap();
        fs::write(card.join("Wallpapers/Spam B.png"), "mine").unwrap();
        assert_eq!(give(&card).unwrap(), ["Spam C.png"]);
        assert_eq!(
            fs::read(card.join("Wallpapers/Spam B.png")).unwrap(),
            b"mine"
        );
        let text = conf::read(&card.join(SPAM_CONF));
        assert_eq!(
            conf::get(&text, KEY).as_deref(),
            Some("Spam A.png,Spam B.png,Spam C.png")
        );
        fs::remove_dir_all(&card).unwrap();
    }

    #[test]
    fn no_shipped_folder_changes_nothing() {
        let dir = std::env::temp_dir().join(format!("spam-wall-none-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        assert!(give(&dir).unwrap().is_empty());
        assert!(!dir.join(SPAM_CONF).exists());
    }
}
