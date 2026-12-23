//! New releases from GitHub: checks shortly after start, then every hour, and tells the user.
//! With `auto_update` on it installs by itself once the app is in the tray or a minute has passed.
//! The installed service runs the installer when it can, so Windows asks for no administrator rights.
//! Otherwise Windows asks, and the installer shows its progress.
//! An app that was out of sight comes back in the tray.
//! It reads the same latest.json as the Tauri build, so releases must publish a native installer there.

use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use foxden_client::Installed;
use foxden_release::{MAX_INSTALLER, setup_name};
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};

use crate::state::{Shared, lock};

const ENDPOINT: &str = "https://github.com/AallynReed/FoxDen/releases/latest/download/latest.json";
const DOWNLOADS: &str = "https://github.com/AallynReed/FoxDen/releases/download/";
const CHANGELOG: &str = "https://github.com/AallynReed/FoxDen/releases/latest/download/changelog.json";
const TARGETS: [&str; 2] = ["windows-x86_64-nsis", "windows-x86_64"];
const FIRST: Duration = Duration::from_secs(5);
const EVERY: Duration = Duration::from_secs(60 * 60);
const GRACE: Duration = Duration::from_secs(60);
const DEV: &str = "development builds do not install updates";
const MAX_CHANGELOG: u64 = 1 << 20;
const FILE_SHARE_READ: u32 = 1;
/// Copying and checking the installer as the service does takes a few seconds.
const SERVICE_TIMEOUT: Duration = Duration::from_secs(120);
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

#[derive(Clone, Serialize)]
struct Progress {
    done: u64,
    total: Option<u64>,
}

#[derive(Clone)]
struct Release {
    version: String,
    url: String,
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

fn out_of_sight(app: &AppHandle) -> bool {
    app.get_webview_window("main")
        .is_none_or(|w| !w.is_visible().unwrap_or(false) || w.is_minimized().unwrap_or(false))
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
            settings.auto_update && settings.update_ignored != release.version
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

/// A new folder per attempt, so nothing left from an earlier one is reused.
fn fresh_dir() -> Result<PathBuf, String> {
    let base = std::env::temp_dir();
    for n in 0..100u32 {
        let t = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let dir = base.join(format!("FoxDen-update-{}-{t:x}-{n}", std::process::id()));
        match std::fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("no folder for the update could be made".into())
}

/// Writes the file and returns a read-only handle that keeps it from being changed or deleted.
fn write_locked(file: &Path, data: &[u8]) -> Result<File, String> {
    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .share_mode(0)
        .open(file)
        .map_err(|e| e.to_string())?;
    out.write_all(data).map_err(|e| e.to_string())?;
    drop(out);
    let mut held = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(file)
        .map_err(|e| e.to_string())?;
    let mut back = Vec::with_capacity(data.len());
    held.read_to_end(&mut back).map_err(|e| e.to_string())?;
    if back != data {
        return Err("the update changed after it was written".into());
    }
    Ok(held)
}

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
    let result = download_and_run(app, &release).await;
    *lock(&INSTALLING) = false;
    result?;
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || crate::quit(&handle));
    Ok(())
}

async fn download_and_run(app: &AppHandle, release: &Release) -> Result<(), String> {
    let reply = client(Duration::from_secs(600))?
        .get(&release.url)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !reply.status().is_success() {
        return Err(format!("the download answered {}", reply.status().as_u16()));
    }
    let data = read_capped(reply, MAX_INSTALLER, |done, total| {
        let _ = app.emit("update-progress", Progress { done, total });
    })
    .await?;
    foxden_release::verify(&data, &release.signature, &release.version)?;
    let file = fresh_dir()?.join(setup_name(&release.version));
    let held = write_locked(&file, &data)?;
    let quiet = out_of_sight(app);
    if quiet {
        let _ = std::fs::write(quiet_marker(), b"");
    }
    // The service reads the installer through this handle, which stays open until it answers.
    let handle = held.as_raw_handle() as u64;
    let (version, signature) = (release.version.clone(), release.signature.clone());
    let by_service = tauri::async_runtime::spawn_blocking(move || {
        foxden_client::install_update(foxden_client::PIPE, SERVICE_TIMEOUT, handle, &version, &signature)
    })
    .await
    .unwrap_or_else(|e| Installed::Unknown(e.to_string()));
    let started = match by_service {
        Installed::Started => Ok(()),
        Installed::Refused(e) => {
            crate::log::info(
                "updates",
                format!("the service did not install {} ({e}), so Windows asks for administrator rights", release.version),
            );
            run_installer(&file)
        }
        // A second installer must not start beside one the service may have started.
        Installed::Unknown(e) => Err(format!("the service did not answer ({e}); the update may be installing")),
    };
    drop(held);
    if started.is_err() && quiet {
        let _ = std::fs::remove_file(quiet_marker());
    }
    started
}

/// Starts the installer in passive mode, which shows only its progress.
fn run_installer(file: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOW;
    let wide = |s: &std::ffi::OsStr| s.encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let file = wide(file.as_os_str());
    let args = wide("/P /UPDATE".as_ref());
    let verb = wide("open".as_ref());
    let out = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            args.as_ptr(),
            std::ptr::null(),
            SW_SHOW,
        )
    };
    if out as isize <= 32 {
        return Err(format!("the installer could not start (error {})", out as isize));
    }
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
        let dir = fresh_dir().unwrap();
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
    fn the_written_installer_runs_but_cannot_be_changed() {
        let system = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let data = std::fs::read(Path::new(&system).join(r"System32\whoami.exe")).unwrap();
        let dir = fresh_dir().unwrap();
        let other = fresh_dir().unwrap();
        assert_ne!(dir, other);
        let _ = std::fs::remove_dir(&other);
        let file = dir.join("whoami.exe");
        let held = write_locked(&file, &data).unwrap();
        assert!(OpenOptions::new().write(true).open(&file).is_err());
        assert!(std::fs::remove_file(&file).is_err());
        assert!(std::process::Command::new(&file).output().unwrap().status.success());
        drop(held);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_client_has_tls() {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        assert!(client(Duration::from_secs(1)).is_ok());
    }
}
