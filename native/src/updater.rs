//! New releases from GitHub: checks shortly after start, then every hour, and tells the user.
//! With `auto_update` on it installs by itself once the app is in the tray or a minute has passed.
//! The installed service runs the installer when it can, so Windows asks for no administrator rights.
//! Otherwise Windows asks, and the installer shows its progress.
//! An app that was out of sight comes back in the tray.
//! On Linux it only says that a release is out, and opens the page to get it from.
//! It reads the same latest.json as the Tauri build, so releases must publish a native installer there.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};

use crate::state::{Shared, lock};

#[cfg(windows)]
mod installer;

const ENDPOINT: &str = "https://github.com/AallynReed/FoxDen/releases/latest/download/latest.json";
#[cfg(windows)]
const DOWNLOADS: &str = "https://github.com/AallynReed/FoxDen/releases/download/";
const CHANGELOG: &str = "https://github.com/AallynReed/FoxDen/releases/latest/download/changelog.json";
#[cfg(windows)]
const TARGETS: [&str; 2] = ["windows-x86_64-nsis", "windows-x86_64"];
const FIRST: Duration = Duration::from_secs(5);
const EVERY: Duration = Duration::from_secs(60 * 60);
const GRACE: Duration = Duration::from_secs(60);
const DEV: &str = "development builds do not install updates";
const MAX_CHANGELOG: u64 = 1 << 20;
/// How long after an update the next start still counts as its relaunch.
const QUIET_FOR: Duration = Duration::from_secs(10 * 60);

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Info {
    pub version: String,
    pub notes: String,
    /// Installs by itself unless the user says Later.
    pub auto: bool,
    /// Changelog entries from the one after this version up to the new one.
    pub changes: Vec<Value>,
}

#[derive(Clone)]
struct Release {
    version: String,
    url: String,
    #[cfg(windows)]
    signature: String,
}

static FOUND: Mutex<Option<(Release, Info)>> = Mutex::new(None);
/// The version the user put off with Later.
static LATER: Mutex<Option<String>> = Mutex::new(None);
static INSTALLING: Mutex<bool> = Mutex::new(false);
/// Whether a countdown to an automatic install is running.
static WAITING: Mutex<bool> = Mutex::new(false);

/// Whether the automatic install goes ahead now.
fn due(idle: bool, waited: Duration) -> bool {
    idle || waited >= GRACE
}

pub fn start(app: &AppHandle, shared: Shared) {
    if cfg!(debug_assertions) {
        fake(app);
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio_sleep(FIRST).await;
        loop {
            if let Ok(Some(info)) = check(&app, &shared).await {
                wait_and_install(&app, &info).await;
            }
            tokio_sleep(EVERY).await;
        }
    });
}

async fn wait_and_install(app: &AppHandle, info: &Info) {
    if !info.auto || std::mem::replace(&mut *lock(&WAITING), true) {
        return;
    }
    let found = Instant::now();
    loop {
        let put_off = lock(&LATER).as_deref() == Some(info.version.as_str());
        let idle = hidden(app);
        if put_off || *lock(&INSTALLING) {
            break;
        }
        if due(idle, found.elapsed()) {
            if let Err(e) = install(app).await {
                crate::log::warn("updates", format!("installing {} failed: {e}", info.version));
            }
            break;
        }
        tokio_sleep(Duration::from_secs(1)).await;
    }
    *lock(&WAITING) = false;
}

fn hidden(app: &AppHandle) -> bool {
    app.get_webview_window("main")
        .is_none_or(|w| !w.is_visible().unwrap_or(false))
}

fn quiet_marker() -> PathBuf {
    crate::config::dir().join("quiet-start")
}

/// Whether this start is the relaunch after an update made while the window was out of sight.
pub fn quiet_start() -> bool {
    take_recent(&quiet_marker(), QUIET_FOR)
}

fn take_recent(file: &Path, within: Duration) -> bool {
    let age = std::fs::metadata(file).and_then(|m| m.modified()).map(|t| t.elapsed());
    let _ = std::fs::remove_file(file);
    matches!(age, Ok(Ok(age)) if age < within)
}

/// Test-only path for development builds: `FOXDEN_FAKE_UPDATE=<version>` shows the UI for a release that is not there.
fn fake(app: &AppHandle) {
    let Ok(version) = std::env::var("FOXDEN_FAKE_UPDATE") else {
        return;
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio_sleep(Duration::from_secs(3)).await;
        let from = std::env::var("FOXDEN_FAKE_FROM").unwrap_or_else(|_| env!("CARGO_PKG_VERSION").into());
        let info = Info {
            changes: crate::changelog::between(&crate::changelog::built_in(), &from, &version),
            version,
            notes: "A test release. Nothing will be installed.".into(),
            auto: false,
        };
        let _ = app.emit("update", &info);
    });
}

fn client(timeout: Duration) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(concat!("FoxDen/", env!("CARGO_PKG_VERSION")))
        .timeout(timeout)
        .build()
        .map_err(|e| e.to_string())
}

pub use foxden_release::newer;

#[cfg(target_os = "linux")]
fn read_release(json: &Value) -> Result<Release, String> {
    let version = json["version"].as_str().ok_or("the release has no version")?.trim_start_matches('v');
    if json["platforms"]["linux-x86_64"].is_null() {
        return Err("the release has no Linux download".into());
    }
    Ok(Release {
        version: version.to_string(),
        url: format!("https://github.com/AallynReed/FoxDen/releases/tag/v{version}"),
    })
}

#[cfg(windows)]
fn read_release(json: &Value) -> Result<Release, String> {
    let version = json["version"].as_str().ok_or("the release has no version")?;
    let platforms = &json["platforms"];
    let (url, signature) = TARGETS
        .iter()
        .find_map(|t| {
            let p = &platforms[*t];
            Some((p["url"].as_str()?, p["signature"].as_str()?))
        })
        .or_else(|| Some((json["url"].as_str()?, json["signature"].as_str()?)))
        .ok_or("the release has no Windows installer")?;
    if !url.starts_with(DOWNLOADS) {
        return Err("the release points somewhere other than FoxDen's downloads".into());
    }
    Ok(Release {
        version: version.trim_start_matches('v').to_string(),
        url: url.to_string(),
        signature: signature.to_string(),
    })
}

/// Asks GitHub; a newer release is announced once per version.
async fn check(app: &AppHandle, shared: &Shared) -> Result<Option<Info>, String> {
    let reply = client(Duration::from_secs(30))?
        .get(ENDPOINT)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if reply.status().as_u16() == 404 {
        return Ok(None);
    }
    if !reply.status().is_success() {
        return Err(format!("the update server answered {}", reply.status().as_u16()));
    }
    let json: Value = reply.json().await.map_err(|e| e.to_string())?;
    let release = read_release(&json)?;
    if !newer(&release.version, env!("CARGO_PKG_VERSION")) {
        return Ok(None);
    }
    let changes = crate::changelog::between(&changelog().await, env!("CARGO_PKG_VERSION"), &release.version);
    let info = Info {
        changes,
        version: release.version.clone(),
        notes: json["notes"].as_str().unwrap_or_default().to_string(),
        auto: {
            let settings = &lock(shared).config.settings;
            cfg!(windows) && settings.auto_update && settings.update_ignored != release.version
        },
    };
    let known = lock(&FOUND)
        .replace((release, info.clone()))
        .is_some_and(|(_, old)| old == info);
    if !known {
        let _ = app.emit("update", &info);
    }
    Ok(Some(info))
}

/// The newest release's changelog, or the one built in when it cannot be fetched.
async fn changelog() -> Value {
    let fetched = async {
        let reply = client(Duration::from_secs(30)).ok()?.get(CHANGELOG).send().await.ok()?;
        if !reply.status().is_success() {
            return None;
        }
        let data = read_capped(reply, MAX_CHANGELOG, |_, _| {}).await.ok()?;
        serde_json::from_slice::<Value>(&data).ok().filter(Value::is_array)
    };
    match fetched.await {
        Some(v) => v,
        None => crate::changelog::built_in(),
    }
}

async fn read_capped(
    mut reply: reqwest::Response,
    cap: u64,
    mut progress: impl FnMut(u64, Option<u64>),
) -> Result<Vec<u8>, String> {
    let total = reply.content_length();
    if total.is_some_and(|t| t > cap) {
        return Err("the download is too large".into());
    }
    let mut data = Vec::with_capacity(total.unwrap_or(0) as usize);
    while let Some(chunk) = reply.chunk().await.map_err(|e| e.to_string())? {
        if (data.len() + chunk.len()) as u64 > cap {
            return Err("the download is too large".into());
        }
        data.extend_from_slice(&chunk);
        progress(data.len() as u64, total);
    }
    Ok(data)
}

/// Opens the page with the new release.
#[cfg(target_os = "linux")]
async fn install(_app: &AppHandle) -> Result<(), String> {
    let url = lock(&FOUND).as_ref().map(|(r, _)| r.url.clone()).ok_or("no update to install")?;
    crate::links::open(&url)
}

#[cfg(windows)]
async fn install(app: &AppHandle) -> Result<(), String> {
    if cfg!(debug_assertions) {
        return Err(DEV.into());
    }
    let release = lock(&FOUND)
        .as_ref()
        .map(|(r, _)| r.clone())
        .ok_or("no update to install")?;
    {
        let mut busy = lock(&INSTALLING);
        if *busy {
            return Err("already installing".into());
        }
        *busy = true;
    }
    let result = installer::download_and_run(app, &release).await;
    *lock(&INSTALLING) = false;
    result?;
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || crate::quit(&handle));
    Ok(())
}

pub async fn check_update(app: AppHandle, shared: Shared) -> Result<Option<Info>, String> {
    if cfg!(debug_assertions) {
        return Err(DEV.into());
    }
    let found = check(&app, &shared).await?;
    if let Some(info) = found.clone() {
        let app = app.clone();
        tauri::async_runtime::spawn(async move { wait_and_install(&app, &info).await });
    }
    Ok(found)
}

pub async fn install_update(app: AppHandle) -> Result<(), String> {
    install(&app).await
}

pub fn later_update() {
    *lock(&LATER) = lock(&FOUND).as_ref().map(|(_, info)| info.version.clone());
}

pub fn get_update() -> Option<Info> {
    lock(&FOUND).as_ref().map(|(_, info)| info.clone())
}

async fn tokio_sleep(time: Duration) {
    let _ = tauri::async_runtime::spawn_blocking(move || std::thread::sleep(time)).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_automatic_install_waits_for_the_tray_or_a_minute() {
        assert!(!due(false, Duration::ZERO));
        assert!(due(true, Duration::ZERO));
        assert!(due(false, GRACE));
    }

    #[test]
    fn only_a_recent_marker_starts_the_app_in_the_tray() {
        let dir = std::env::temp_dir().join(format!("foxden-quiet-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("quiet-start");
        assert!(!take_recent(&file, QUIET_FOR));
        std::fs::write(&file, b"").unwrap();
        assert!(take_recent(&file, QUIET_FOR));
        assert!(!file.exists());
        std::fs::write(&file, b"").unwrap();
        assert!(!take_recent(&file, Duration::ZERO));
        assert!(!file.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_client_has_tls() {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        assert!(client(Duration::from_secs(1)).is_ok());
    }
}
