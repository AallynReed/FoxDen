//! One FoxDen at a time: a second one asks the first to show its window, then leaves.

use std::fs::{self, File, TryLockError};
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use tauri::AppHandle;

use super::runtime_file;
use crate::state::lock;

const SHOW: &[u8] = b"show";

/// Locked until this copy ends, however it ends.
static HELD: OnceLock<File> = OnceLock::new();
static LISTENER: Mutex<Option<UnixListener>> = Mutex::new(None);

/// A restart waits for the first copy to go.
pub fn already_running(restarted: bool) -> bool {
    let (Some(file), Some(socket)) = (runtime_file("foxden.lock"), runtime_file("foxden.sock")) else {
        crate::log::warn("app", "XDG_RUNTIME_DIR is not set, so a second FoxDen would not be noticed");
        return false;
    };
    let held = match File::create(&file) {
        Ok(held) => held,
        Err(e) => {
            crate::log::warn("app", format!("cannot open {}: {e}", file.display()));
            return false;
        }
    };
    for _ in 0..if restarted { 150 } else { 1 } {
        match held.try_lock() {
            Ok(()) => {
                // Left by a copy that was killed.
                let _ = fs::remove_file(&socket);
                *lock(&LISTENER) = UnixListener::bind(&socket).ok();
                let _ = HELD.set(held);
                return false;
            }
            Err(TryLockError::WouldBlock) => {}
            Err(TryLockError::Error(e)) => {
                crate::log::warn("app", format!("cannot lock {}: {e}", file.display()));
                return false;
            }
        }
        if restarted {
            thread::sleep(Duration::from_millis(100));
        }
    }
    let _ = UnixStream::connect(&socket).and_then(|mut s| s.write_all(SHOW));
    true
}

pub fn watch_show(app: AppHandle) {
    let Some(listener) = lock(&LISTENER).take() else {
        return;
    };
    crate::state::spawn_named("foxden-show", move || {
        for stream in listener.incoming().flatten() {
            if asks_to_show(stream) {
                crate::tray::show_window(&app);
            }
        }
    });
}

/// foxden-mcp only connects, to see whether FoxDen runs.
fn asks_to_show(mut stream: UnixStream) -> bool {
    let mut word = [0; SHOW.len()];
    let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
    stream.read_exact(&mut word).is_ok() && word == SHOW
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_second_copy_brings_the_window_up() {
        let (mut second, first) = UnixStream::pair().unwrap();
        second.write_all(SHOW).unwrap();
        assert!(asks_to_show(first));
        let (looking, first) = UnixStream::pair().unwrap();
        drop(looking);
        assert!(!asks_to_show(first));
    }
}
