//! Downloads the Windows installer, checks it and runs it.

use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use foxden_client::Installed;
use foxden_release::{MAX_INSTALLER, setup_name};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use super::{Release, client, quiet_marker, read_capped};

const FILE_SHARE_READ: u32 = 1;
/// Copying and checking the installer as the service does takes a few seconds.
const SERVICE_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Clone, Serialize)]
struct Progress {
    done: u64,
    total: Option<u64>,
}

fn out_of_sight(app: &AppHandle) -> bool {
    app.get_webview_window("main")
        .is_none_or(|w| !w.is_visible().unwrap_or(false) || w.is_minimized().unwrap_or(false))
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

pub async fn download_and_run(app: &AppHandle, release: &Release) -> Result<(), String> {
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
