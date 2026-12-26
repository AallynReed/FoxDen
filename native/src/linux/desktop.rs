//! The desktop: its light or dark look, notifications, file picker and tray, all over D-Bus.

use std::collections::HashMap;
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

use zbus::blocking::connection::Builder;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedValue, Value};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const APPEARANCE: &str = "org.freedesktop.appearance";
const GNOME: &str = "org.gnome.desktop.interface";
const KDE: &str = "org.kde.kdeglobals.KDE";
const TRAY: &str = "org.kde.StatusNotifierWatcher";
const NOTIFICATIONS: &str = "org.freedesktop.Notifications";
/// A desktop that does not answer must not hold up the window.
const QUICK: Duration = Duration::from_millis(500);

type Settings = HashMap<String, HashMap<String, OwnedValue>>;

fn quick() -> Option<&'static Connection> {
    static BUS: OnceLock<Option<Connection>> = OnceLock::new();
    BUS.get_or_init(|| Builder::session().ok()?.method_timeout(QUICK).build().ok())
        .as_ref()
}

fn settings() -> Settings {
    let ask = || {
        let reply = quick()?
            .call_method(
                Some(PORTAL),
                PORTAL_PATH,
                Some("org.freedesktop.portal.Settings"),
                "ReadAll",
                &(vec![APPEARANCE, GNOME, KDE],),
            )
            .ok()?;
        reply.body().deserialize().ok()
    };
    ask().unwrap_or_default()
}

/// Whether the desktop asks for a light look. Dark when it has no preference.
pub fn light_theme() -> bool {
    is_light(&settings())
}

/// Whether the desktop shows animations.
pub fn motion() -> bool {
    has_motion(&settings())
}

fn is_light(settings: &Settings) -> bool {
    let scheme = settings.get(APPEARANCE).and_then(|s| s.get("color-scheme"));
    matches!(scheme.map(|v| &**v), Some(Value::U32(2)))
}

fn has_motion(settings: &Settings) -> bool {
    let read = |space: &str, key: &str| settings.get(space).and_then(|s| s.get(key)).map(|v| &**v);
    let still = matches!(read(APPEARANCE, "reduced-motion"), Some(Value::U32(1)))
        || matches!(read(GNOME, "enable-animations"), Some(Value::Bool(false)))
        || match read(KDE, "AnimationDurationFactor") {
            Some(Value::Str(factor)) => factor.parse() == Ok(0.0),
            Some(Value::F64(factor)) => *factor == 0.0,
            _ => false,
        };
    !still
}

/// GNOME's bar is dark in either look; the other panels follow the look.
pub fn light_panel() -> bool {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    !desktop.split(':').any(|d| d.eq_ignore_ascii_case("gnome")) && light_theme()
}

/// Whether something on the desktop shows tray icons now. GNOME needs an extension for that.
pub fn has_tray() -> bool {
    let ask = || {
        let reply = quick()?
            .call_method(
                Some(TRAY),
                "/StatusNotifierWatcher",
                Some("org.freedesktop.DBus.Properties"),
                "Get",
                &(TRAY, "IsStatusNotifierHostRegistered"),
            )
            .ok()?;
        let value: OwnedValue = reply.body().deserialize().ok()?;
        bool::try_from(value).ok()
    };
    ask().unwrap_or(false)
}

pub fn notify(title: &str, body: &str) {
    let (title, body) = (title.to_string(), plain(body));
    crate::state::spawn_named("foxden-notify", move || {
        let hints = HashMap::from([("desktop-entry", Value::from("foxden"))]);
        let no_buttons: Vec<&str> = Vec::new();
        let sent = Connection::session().and_then(|bus| {
            bus.call_method(
                Some(NOTIFICATIONS),
                "/org/freedesktop/Notifications",
                Some(NOTIFICATIONS),
                "Notify",
                &("FoxDen", 0u32, "foxden", &title, &body, no_buttons, hints, -1i32),
            )
        });
        if sent.is_err() {
            crate::log::info("notify", format!("{title}: {body}"));
        }
    });
}

/// The body may hold markup, so its own signs are written out.
fn plain(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Asks for one image or video with the desktop's own file picker. Waits for the answer.
pub fn pick_file() -> Option<PathBuf> {
    ask_file()
        .map_err(|e| crate::log::warn("app", format!("the file picker did not open: {e}")))
        .ok()?
}

fn ask_file() -> zbus::Result<Option<PathBuf>> {
    let bus = Connection::session()?;
    let me = bus.unique_name().map(|n| n.trim_start_matches(':').replace('.', "_")).unwrap_or_default();
    let token = "foxden";
    // Listened to before asking, so a quick answer is not missed.
    let request = Proxy::new(
        &bus,
        PORTAL,
        format!("{PORTAL_PATH}/request/{me}/{token}"),
        "org.freedesktop.portal.Request",
    )?;
    let mut answers = request.receive_signal("Response")?;
    let kinds = ["png", "jpg", "jpeg", "gif", "webp", "mp4", "webm", "mov"];
    let globs: Vec<(u32, String)> = kinds
        .iter()
        .flat_map(|k| [format!("*.{k}"), format!("*.{}", k.to_uppercase())])
        .map(|glob| (0, glob))
        .collect();
    let options = HashMap::from([
        ("handle_token", Value::from(token)),
        ("filters", Value::from(vec![("Images and videos", globs)])),
    ]);
    bus.call_method(
        Some(PORTAL),
        PORTAL_PATH,
        Some("org.freedesktop.portal.FileChooser"),
        "OpenFile",
        &("", "FoxDen", options),
    )?;
    let Some(answer) = answers.next() else {
        return Ok(None);
    };
    let (_, mut results): (u32, HashMap<String, OwnedValue>) = answer.body().deserialize()?;
    let files = results.remove("uris").and_then(|v| Vec::<String>::try_from(v).ok());
    Ok(files.and_then(|files| local_path(files.first()?)))
}

/// The path in a `file://` address.
fn local_path(uri: &str) -> Option<PathBuf> {
    let path = uri.strip_prefix("file://")?.as_bytes();
    let mut out = Vec::with_capacity(path.len());
    let mut i = 0;
    while i < path.len() {
        if path[i] == b'%' {
            let hex = std::str::from_utf8(path.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(path[i]);
            i += 1;
        }
    }
    Some(OsString::from_vec(out).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(space: &str, key: &str, value: Value) -> Settings {
        let value = OwnedValue::try_from(value).unwrap();
        HashMap::from([(space.into(), HashMap::from([(key.into(), value)]))])
    }

    #[test]
    fn the_look_is_dark_unless_light_is_asked_for() {
        assert!(!is_light(&Settings::new()));
        for (scheme, light) in [(0u32, false), (1, false), (2, true)] {
            assert_eq!(is_light(&with(APPEARANCE, "color-scheme", scheme.into())), light);
        }
    }

    #[test]
    fn each_desktop_can_switch_animations_off() {
        assert!(has_motion(&Settings::new()));
        assert!(!has_motion(&with(APPEARANCE, "reduced-motion", 1u32.into())));
        assert!(!has_motion(&with(GNOME, "enable-animations", false.into())));
        assert!(has_motion(&with(GNOME, "enable-animations", true.into())));
        assert!(!has_motion(&with(KDE, "AnimationDurationFactor", "0".into())));
        assert!(has_motion(&with(KDE, "AnimationDurationFactor", "0.5".into())));
    }

    #[test]
    fn a_picked_file_keeps_its_spaces_and_accents() {
        assert_eq!(local_path("file:///home/a/My%20caf%C3%A9.png"), Some("/home/a/My café.png".into()));
        assert_eq!(local_path("https://example.com/a.png"), None);
        assert_eq!(local_path("file:///a%2"), None);
    }
}
