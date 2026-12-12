//! The account in `Config/retroachievements.toml`, for the settings menu. The service
//! reads the same file when slot starts, so a change here applies after a restart.

use std::io;
use std::path::{Path, PathBuf};

use crate::storage::Config;

pub const CONFIG: &str = "Config/retroachievements.toml";

/// What the menu may show. The password and token themselves never leave this module.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Account {
    pub enabled: bool,
    pub username: String,
    /// A password or a login token is on the card, so the service can sign in.
    pub has_secret: bool,
}

fn path(root: &Path) -> PathBuf {
    root.join(CONFIG)
}

fn read(root: &Path) -> Config {
    Config::read(&path(root)).unwrap_or_default()
}

/// A TOML basic string. Control characters cannot be typed on slot's keyboard, but a file
/// edited by hand may hold them, so they are escaped and not dropped.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn write(root: &Path, config: &Config) -> io::Result<()> {
    let mut text = format!(
        "# Written by Settings > Tools > RetroAchievements. Restart to apply a change.\n\
         enabled = {}\nusername = {}\n",
        config.enabled,
        quoted(&config.username)
    );
    for (key, value) in [("password", &config.password), ("token", &config.token)] {
        if !value.is_empty() {
            text.push_str(&format!("{key} = {}\n", quoted(value)));
        }
    }
    let path = path(root);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

impl Account {
    pub fn load(root: &Path) -> Account {
        let config = read(root);
        Account {
            enabled: config.enabled,
            username: config.username.trim().to_string(),
            has_secret: !config.password.is_empty() || !config.token.is_empty(),
        }
    }

    pub fn set_enabled(root: &Path, enabled: bool) -> io::Result<()> {
        let mut config = read(root);
        config.enabled = enabled;
        write(root, &config)
    }

    /// A token belongs to one account, so a new name drops it and the password signs in.
    pub fn set_username(root: &Path, username: &str) -> io::Result<()> {
        let mut config = read(root);
        let username = username.trim();
        if !config.username.eq_ignore_ascii_case(username) {
            config.token.clear();
        }
        config.username = username.to_string();
        write(root, &config)
    }

    /// A new password replaces a stored token, which may belong to the old password.
    pub fn set_password(root: &Path, password: &str) -> io::Result<()> {
        let mut config = read(root);
        config.password = password.to_string();
        config.token.clear();
        write(root, &config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_without_the_file_has_no_account() {
        let root = tempfile::tempdir().unwrap();
        assert_eq!(Account::load(root.path()), Account::default());
    }

    #[test]
    fn the_menu_writes_a_file_the_service_reads() {
        let root = tempfile::tempdir().unwrap();
        Account::set_enabled(root.path(), true).unwrap();
        Account::set_username(root.path(), " Player ").unwrap();
        Account::set_password(root.path(), "p\"a\\ss word").unwrap();
        let config = Config::read(&path(root.path())).unwrap();
        assert!(config.enabled);
        assert_eq!(config.username, "Player");
        assert_eq!(config.password, "p\"a\\ss word");
        assert_eq!(
            Account::load(root.path()),
            Account {
                enabled: true,
                username: "Player".into(),
                has_secret: true,
            }
        );
    }

    #[test]
    fn a_new_name_drops_the_old_accounts_token() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("Config")).unwrap();
        std::fs::write(
            path(root.path()),
            "enabled = true\nusername = \"Old\"\ntoken = \"abc\"\n",
        )
        .unwrap();
        Account::set_username(root.path(), "old").unwrap();
        assert!(Account::load(root.path()).has_secret, "same account");
        Account::set_username(root.path(), "New").unwrap();
        assert!(!Account::load(root.path()).has_secret);
    }
}
