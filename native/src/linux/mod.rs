//! What FoxDen asks of a Linux system and its desktop.

pub mod desktop;
pub mod inputs;
pub mod once;
pub mod parts;
pub mod programs;
pub mod text;
pub mod time;

use std::path::PathBuf;

/// A file in the folder that only this user can open and that is emptied at sign-out.
pub fn runtime_file(name: &str) -> Option<PathBuf> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").filter(|dir| !dir.is_empty())?;
    Some(PathBuf::from(dir).join(name))
}

/// The user's settings folder, `~/.config` unless they moved it.
pub fn config_home() -> PathBuf {
    let moved = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    moved
        .filter(|dir| dir.is_absolute())
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"))
}

/// What to run to start FoxDen again. An AppImage unpacks to a new folder each time, so it gives its own file.
pub fn program() -> std::io::Result<PathBuf> {
    match std::env::var_os("APPIMAGE") {
        Some(file) => Ok(file.into()),
        None => std::env::current_exe(),
    }
}

/// The folder browsers save to, which desktops name in the user's language.
pub fn downloads() -> PathBuf {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let named = std::fs::read_to_string(config_home().join("user-dirs.dirs")).unwrap_or_default();
    match download_dir(&named) {
        Some(dir) => home.join(dir),
        None => home.join("Downloads"),
    }
}

/// Paths in this file are whole or start at `$HOME/`.
fn download_dir(named: &str) -> Option<&str> {
    let dir = named.lines().find_map(|l| l.trim().strip_prefix("XDG_DOWNLOAD_DIR="))?.trim_matches('"');
    Some(dir.strip_prefix("$HOME/").unwrap_or(dir)).filter(|dir| !dir.is_empty())
}

/// The language to show, such as `pt-PT`, from the same variables other programs use.
pub fn language() -> String {
    let set = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter().find_map(set).unwrap_or_default();
    tag(&set("LANGUAGE").unwrap_or_default(), &locale)
}

/// `LANGUAGE` lists languages by preference, and counts only while a locale is set.
fn tag(languages: &str, locale: &str) -> String {
    let plain = matches!(locale, "" | "C" | "POSIX") || locale.starts_with("C.");
    let first = languages.split(':').next().filter(|l| !plain && !l.is_empty());
    let name = first.unwrap_or(locale);
    name.split(['.', '@']).next().unwrap_or_default().replace('_', "-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_comes_from_the_locale() {
        assert_eq!(tag("", "pt_PT.UTF-8"), "pt-PT");
        assert_eq!(tag("", "ca_ES@valencia"), "ca-ES");
        assert_eq!(tag("de:en", "en_US.UTF-8"), "de");
        assert_eq!(tag("de:en", "C.UTF-8"), "C");
        assert_eq!(tag("", ""), "");
    }

    #[test]
    fn the_downloads_folder_has_the_name_the_desktop_gave_it() {
        let named = "# made by the desktop\nXDG_DESKTOP_DIR=\"$HOME/Desktop\"\nXDG_DOWNLOAD_DIR=\"$HOME/Transferências\"\n";
        assert_eq!(download_dir(named), Some("Transferências"));
        assert_eq!(download_dir("XDG_DOWNLOAD_DIR=\"/data/in\""), Some("/data/in"));
        assert_eq!(download_dir(""), None);
    }
}
