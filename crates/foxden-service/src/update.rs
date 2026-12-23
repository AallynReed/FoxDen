//! Installs a FoxDen update for the app, so Windows asks the person for nothing, then starts the
//! app again for them.
//!
//! The app hands over its own open handle to an installer it downloaded. The service reads the
//! bytes through that handle, checks them, and runs its own copy from its data folder, which only
//! SYSTEM and administrators can change. It never opens a path it is given.

use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use foxden_release::MAX_INSTALLER;
use windows_sys::Win32::Foundation::{
    CloseHandle, DUPLICATE_SAME_ACCESS, DuplicateHandle, ERROR_IO_PENDING, GetLastError, HANDLE,
};
use windows_sys::Win32::Storage::FileSystem::{FILE_TYPE_DISK, GetFileSizeEx, GetFileType, ReadFile};
use windows_sys::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};
use windows_sys::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::RemoteDesktop::WTSQueryUserToken;
use windows_sys::Win32::System::Threading::{
    CREATE_NEW_PROCESS_GROUP, CREATE_UNICODE_ENVIRONMENT, CreateProcessAsUserW, DETACHED_PROCESS,
    GetCurrentProcess, OpenProcess, PROCESS_DUP_HANDLE, PROCESS_INFORMATION, STARTUPINFOW,
};

use crate::caller::{Caller, user_sid};
use crate::host::{log, open};

/// The service's copy of the installer, in its data folder.
const SETUP: &str = "update-setup.exe";
/// Whom to start the app for once the update is done.
const RELAUNCH: &str = "relaunch";
/// The installer's TEMP. SYSTEM's own is one that ordinary users can write to, and the installer
/// loads the plug-ins it unpacks there.
const TEMP: &str = "update-temp";
/// A note older than this is left over from an update that never finished.
const FRESH: Duration = Duration::from_secs(10 * 60);
/// Nothing from the request reaches the installer's command line. `/BYSERVICE` keeps the
/// installer, running as SYSTEM, from starting the app itself.
const ARGS: [&str; 3] = ["/S", "/UPDATE", "/BYSERVICE"];
const READ_CHUNK: usize = 1 << 20;

static BUSY: AtomicBool = AtomicBool::new(false);

/// Lets the next update in once this one is over, whichever way it ends.
struct Busy;

impl Drop for Busy {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::Release);
    }
}

struct Owned(HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

fn wide(text: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

/// Checks the installer behind `handle` in the caller's process and starts it. The app quits
/// once this answers, and the installer stops this service before it replaces the files.
pub fn install(
    dir: &Path,
    caller: &Caller,
    handle: u64,
    version: &str,
    signature: &str,
) -> Result<(), String> {
    let current = env!("CARGO_PKG_VERSION");
    if !foxden_release::newer(version, current) {
        return Err(format!("{version} is not newer than the installed {current}"));
    }
    let session = caller.session.ok_or("the caller's Windows session is unknown")?;
    let pid = caller.pid.ok_or("the caller's process is unknown")?;
    if BUSY.swap(true, Ordering::AcqRel) {
        return Err("an update is already being installed".into());
    }
    let busy = Busy;
    let data = read_from(pid, handle)?;
    foxden_release::verify(&data, signature, version)?;
    let setup = dir.join(SETUP);
    write_new(&setup, &data)?;
    let temp = dir.join(TEMP);
    let _ = fs::remove_dir_all(&temp);
    fs::create_dir(&temp).map_err(|e| format!("{}: {e}", temp.display()))?;
    let note = dir.join(RELAUNCH);
    write_new(&note, note_for(session)?.as_bytes())?;
    let started = Command::new(&setup)
        .args(ARGS)
        .current_dir(dir)
        .env("TEMP", &temp)
        .env("TMP", &temp)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
        .spawn();
    let mut child = match started {
        Ok(child) => child,
        Err(e) => {
            let _ = fs::remove_file(&note);
            return Err(format!("the installer did not start: {e}"));
        }
    };
    let watched = dir.to_path_buf();
    let watcher = thread::Builder::new().name("foxden-update".into()).spawn(move || {
        let _busy = busy;
        let _ = child.wait();
        // Still here, so the installer ended before it stopped this service: the app
        // is not started again by the next one.
        relaunch(&watched);
    });
    // The installer runs either way, so the app must not be told otherwise.
    if let Err(e) = watcher {
        log(dir, &format!("the installer runs unwatched: {e}"));
    }
    Ok(())
}

/// Reads the whole file behind the caller's `handle`, from its start, as long as it is a file and
/// not too large. The handle may be any of the caller's, so nothing is assumed of it.
fn read_from(pid: u32, handle: u64) -> Result<Vec<u8>, String> {
    let mut ours: HANDLE = null_mut();
    unsafe {
        let process = OpenProcess(PROCESS_DUP_HANDLE, 0, pid);
        if process.is_null() {
            return Err(format!("cannot reach the caller: {}", std::io::Error::last_os_error()));
        }
        let copied = DuplicateHandle(
            process,
            handle as usize as HANDLE,
            GetCurrentProcess(),
            &mut ours,
            0,
            0,
            DUPLICATE_SAME_ACCESS,
        );
        CloseHandle(process);
        if copied == 0 {
            return Err("the installer handle is not valid".into());
        }
    }
    read_all(&Owned(ours))
}

/// Reads at explicit offsets, which works whatever position the caller left and whether the
/// handle was opened for overlapped reads or not.
fn read_all(file: &Owned) -> Result<Vec<u8>, String> {
    if unsafe { GetFileType(file.0) } != FILE_TYPE_DISK {
        return Err("the installer handle is not a file".into());
    }
    let mut size = 0i64;
    if unsafe { GetFileSizeEx(file.0, &mut size) } == 0 {
        return Err("the installer's size cannot be read".into());
    }
    let size = u64::try_from(size)
        .ok()
        .filter(|&s| s <= MAX_INSTALLER)
        .ok_or("the installer is too large")? as usize;
    let mut data = vec![0u8; size];
    let mut done = 0;
    while done < size {
        let mut at: OVERLAPPED = unsafe { std::mem::zeroed() };
        at.Anonymous.Anonymous.Offset = done as u32;
        at.Anonymous.Anonymous.OffsetHigh = (done as u64 >> 32) as u32;
        let want = (size - done).min(READ_CHUNK) as u32;
        let mut got = 0u32;
        let read = unsafe {
            ReadFile(file.0, data[done..].as_mut_ptr(), want, &mut got, &mut at) != 0
                || (GetLastError() == ERROR_IO_PENDING
                    && GetOverlappedResult(file.0, &at, &mut got, 1) != 0)
        };
        if !read || got == 0 {
            return Err("the installer could not be read".into());
        }
        done += got as usize;
    }
    Ok(data)
}

/// A new file in the data folder; one left there before goes first.
fn write_new(file: &Path, data: &[u8]) -> Result<(), String> {
    let _ = fs::remove_file(file);
    let write = || -> std::io::Result<()> {
        let mut out = open(file, OpenOptions::new().write(true).create_new(true))?;
        out.write_all(data)?;
        out.sync_all()
    };
    write().map_err(|e| format!("{}: {e}", file.display()))
}

fn user_token(session: u32) -> Option<Owned> {
    let mut token = null_mut();
    (unsafe { WTSQueryUserToken(session, &mut token) } != 0).then_some(Owned(token))
}

fn sid_text(token: &Owned) -> Option<String> {
    let sid = unsafe { user_sid(token.0) }?;
    Some(sid.iter().map(|b| format!("{b:02x}")).collect())
}

/// The session and the account signed in to it.
fn note_for(session: u32) -> Result<String, String> {
    let sid = user_token(session)
        .as_ref()
        .and_then(sid_text)
        .ok_or("nobody is signed in to the caller's session")?;
    Ok(format!("{session} {sid}"))
}

fn read_note(text: &str) -> Option<(u32, &str)> {
    let (session, sid) = text.split_once(' ')?;
    if sid.is_empty() || !sid.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some((session.parse().ok()?, sid))
}

/// The note's text if it was written within `within`. Read once: it is gone afterwards.
fn take_note(file: &Path, within: Duration) -> Option<String> {
    let fresh = fs::symlink_metadata(file)
        .and_then(|m| m.modified())
        .is_ok_and(|t| t.elapsed().is_ok_and(|age| age < within));
    let mut text = String::new();
    let read = open(file, OpenOptions::new().read(true))
        .and_then(|f| f.take(256).read_to_string(&mut text));
    let _ = fs::remove_file(file);
    (fresh && read.is_ok()).then_some(text)
}

/// Starts the app again for the person who asked for the update: by the new service as it starts,
/// or by the old one when the installer gave up early. Clears what the update left.
pub fn relaunch(dir: &Path) {
    let note = take_note(&dir.join(RELAUNCH), FRESH);
    // Still running when the new service starts; the next start clears it.
    let _ = fs::remove_file(dir.join(SETUP));
    let _ = fs::remove_dir_all(dir.join(TEMP));
    let Some((session, sid)) = note.as_deref().and_then(read_note) else {
        return;
    };
    match start_app(session, sid) {
        Ok(()) => log(dir, "the app was started again after the update"),
        Err(e) => log(dir, &format!("the app was not started again after the update: {e}")),
    }
}

/// Runs foxden.exe from this program's folder as the account signed in to `session`, with that
/// account's own environment, on its desktop.
fn start_app(session: u32, sid: &str) -> Result<(), String> {
    let token = user_token(session).ok_or("nobody is signed in to that session now")?;
    if sid_text(&token).as_deref() != Some(sid) {
        return Err("someone else is signed in to that session now".into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let app = exe.with_file_name("foxden.exe");
    let folder = app.parent().ok_or("no program folder")?;
    let (app_w, folder_w) = (wide(&app), wide(folder));
    let mut line = wide(format!("\"{}\"", app.display()));
    let mut desktop = wide(r"winsta0\default");
    let mut env = null_mut();
    if unsafe { CreateEnvironmentBlock(&mut env, token.0, 0) } == 0 {
        return Err(format!("no environment: {}", std::io::Error::last_os_error()));
    }
    let mut startup: STARTUPINFOW = unsafe { std::mem::zeroed() };
    startup.cb = size_of::<STARTUPINFOW>() as u32;
    startup.lpDesktop = desktop.as_mut_ptr();
    let mut process: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    let started = unsafe {
        CreateProcessAsUserW(
            token.0,
            app_w.as_ptr(),
            line.as_mut_ptr(),
            null(),
            null(),
            0,
            CREATE_UNICODE_ENVIRONMENT,
            env,
            folder_w.as_ptr(),
            &startup,
            &mut process,
        )
    };
    let error = std::io::Error::last_os_error();
    unsafe { DestroyEnvironmentBlock(env) };
    if started == 0 {
        return Err(error.to_string());
    }
    unsafe {
        CloseHandle(process.hProcess);
        CloseHandle(process.hThread);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::os::windows::io::AsRawHandle;

    use super::*;
    use crate::host::tests::scratch;

    fn caller() -> Caller {
        Caller {
            session: Some(1),
            pid: Some(std::process::id()),
            ..Caller::NOBODY
        }
    }

    #[test]
    fn the_installer_is_read_whole_from_the_callers_handle() {
        let dir = scratch("update-read");
        let file = dir.join("setup.bin");
        let data: Vec<u8> = (0..READ_CHUNK * 2 + 77).map(|i| (i % 251) as u8).collect();
        fs::write(&file, &data).unwrap();
        let mut held = fs::File::open(&file).unwrap();
        // The app's own read-back leaves its position at the end.
        held.read_to_end(&mut Vec::new()).unwrap();
        let handle = held.as_raw_handle() as u64;
        assert_eq!(read_from(std::process::id(), handle).unwrap(), data);
    }

    #[test]
    fn only_a_handle_to_a_file_is_read() {
        let name = crate::host::tests::pipe_name("update-handle");
        let pipe = crate::pipe::create(&name, true).unwrap();
        let refused = read_from(std::process::id(), pipe.as_raw_handle() as u64).unwrap_err();
        assert!(refused.contains("not a file"), "{refused}");
        assert!(read_from(std::process::id(), 0xFFFF_FFF0).is_err());
    }

    #[test]
    fn only_a_signed_newer_release_is_installed() {
        let dir = scratch("update-refused");
        let older = install(&dir, &caller(), 4, "0.0.1", "").unwrap_err();
        assert!(older.contains("not newer"), "{older}");
        let file = dir.join("setup.bin");
        fs::write(&file, b"MZ not signed").unwrap();
        let held = fs::File::open(&file).unwrap();
        let unsigned = install(&dir, &caller(), held.as_raw_handle() as u64, "999.0.0", "");
        assert!(unsigned.unwrap_err().contains("signature"));
        assert!(!dir.join(SETUP).exists());
        assert!(!dir.join(RELAUNCH).exists());
        // A refusal lets the next request in.
        let again = install(&dir, &caller(), held.as_raw_handle() as u64, "999.0.0", "");
        assert!(!again.unwrap_err().contains("already"));
    }

    #[test]
    fn a_caller_without_a_known_process_is_refused() {
        let dir = scratch("update-nobody");
        let refused = install(&dir, &Caller::NOBODY, 4, "999.0.0", "").unwrap_err();
        assert!(refused.contains("unknown"), "{refused}");
    }

    #[test]
    fn the_note_names_a_session_and_an_account() {
        assert_eq!(read_note("3 0105a0"), Some((3, "0105a0")));
        for bad in ["", "3", "3 ", "x 0105", "3 01 05", "3 zz", "-1 01"] {
            assert_eq!(read_note(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn only_a_fresh_note_is_used_and_it_is_used_once() {
        let dir = scratch("update-note");
        let note = dir.join(RELAUNCH);
        assert_eq!(take_note(&note, FRESH), None);
        write_new(&note, b"3 0105").unwrap();
        assert_eq!(take_note(&note, FRESH).as_deref(), Some("3 0105"));
        assert!(!note.exists());
        write_new(&note, b"3 0105").unwrap();
        assert_eq!(take_note(&note, Duration::ZERO), None);
        assert!(!note.exists());
    }
}
