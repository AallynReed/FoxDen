//! Starting at sign-in, through the autostart folder every desktop reads.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use crate::linux::{config_home, program};

/// Given when the desktop starts the app at sign-in, which then stays in the tray.
pub const TRAY_ARG: &str = "--tray";

fn entry(program: &str) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=FoxDen\nIcon=foxden\nExec={} {TRAY_ARG}\nTerminal=false\n",
        quoted(program)
    )
}

/// A path as `Exec` wants it: in quotes, with the signs that mean something there written out.
fn quoted(path: &str) -> String {
    let mut out = String::from("\"");
    for c in path.chars() {
        match c {
            // The file format takes one level of backslashes off before `Exec` is read.
            '\\' => out.push_str("\\\\\\\\"),
            '"' | '`' | '$' => {
                out.push_str("\\\\");
                out.push(c);
            }
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Adds or removes the entry.
pub fn set(enabled: bool) -> Result<(), String> {
    let file = config_home().join("autostart").join("foxden.desktop");
    let program = program().map_err(|e| e.to_string())?;
    put(&file, enabled.then(|| entry(&program.to_string_lossy())))
        .map_err(|e| format!("cannot change {}: {e}", file.display()))
}

fn put(file: &Path, entry: Option<String>) -> std::io::Result<()> {
    match entry {
        Some(entry) => {
            if let Some(dir) = file.parent() {
                fs::create_dir_all(dir)?;
            }
            fs::write(file, entry)
        }
        None => match fs::remove_file(file) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entry_starts_the_app_in_the_tray_and_escapes_the_path() {
        let text = entry("/opt/My $Fox 100%/foxden");
        assert!(text.contains("Exec=\"/opt/My \\\\$Fox 100%%/foxden\" --tray\n"), "{text}");
        assert!(text.starts_with("[Desktop Entry]\nType=Application\n"));
    }

    #[test]
    fn the_entry_comes_and_goes_with_the_setting() {
        let dir = std::env::temp_dir().join(format!("foxden-autostart-{}", std::process::id()));
        let file = dir.join("autostart/foxden.desktop");
        put(&file, None).unwrap();
        put(&file, Some("a".into())).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "a");
        put(&file, None).unwrap();
        assert!(!file.exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}
