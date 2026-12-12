//! `key=value` files, one setting per line, the format `power.conf` already uses.
//! Lines this code does not know (comments, keys from a newer build) are kept as they are.

use std::fs;
use std::io;
use std::path::Path;

/// The last `key=` line wins, as it does for `sed -n 's/^key=//p' | tail -1` in the scripts.
pub fn get(text: &str, key: &str) -> Option<String> {
    text.lines()
        .filter_map(|line| line.strip_prefix(key)?.strip_prefix('='))
        .next_back()
        .map(|value| value.trim().to_string())
}

/// Sets `key`, or removes it when `value` is `None` so the default applies again.
pub fn set(text: &str, key: &str, value: Option<&str>) -> String {
    let is_key = |line: &str| {
        line.strip_prefix(key)
            .is_some_and(|rest| rest.starts_with('='))
    };
    let mut lines: Vec<String> = text
        .lines()
        .filter(|line| !is_key(line))
        .map(str::to_string)
        .collect();
    if let Some(value) = value {
        lines.push(format!("{key}={value}"));
    }
    match lines.is_empty() {
        true => String::new(),
        false => lines.join("\n") + "\n",
    }
}

pub fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

/// Writes through a temporary file, so a power cut leaves the old file or the new one.
pub fn write(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, text)?;
    fs::rename(&tmp, path)
}

pub fn update(path: &Path, key: &str, value: Option<&str>) -> io::Result<()> {
    write(path, &set(&read(path), key, value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_line_for_a_key_wins() {
        assert_eq!(get("a=1\nb=2\na=3\n", "a").as_deref(), Some("3"));
        assert_eq!(get("ab=1\n", "a"), None);
        assert_eq!(get("# a=1\n", "a"), None);
    }

    #[test]
    fn setting_a_key_keeps_every_other_line() {
        let text = "# mine\nsuspend=off\nfuture_key=7\nsuspend=on\n";
        assert_eq!(
            set(text, "suspend", Some("off")),
            "# mine\nfuture_key=7\nsuspend=off\n"
        );
        assert_eq!(set(text, "suspend", None), "# mine\nfuture_key=7\n");
        assert_eq!(set("", "suspend", None), "");
    }

    #[test]
    fn update_creates_the_folder_and_file() {
        let dir = std::env::temp_dir().join(format!("spam-conf-{}", std::process::id()));
        let path = dir.join("Config/spam.conf");
        update(&path, "bluetooth", Some("off")).unwrap();
        assert_eq!(read(&path), "bluetooth=off\n");
        let _ = fs::remove_dir_all(dir);
    }
}
