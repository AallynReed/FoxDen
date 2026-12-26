use std::io::ErrorKind;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

use super::Failure::{self, Gone, Other};

pub type Stream = UnixStream;

/// A socket in the folder only this user can open.
fn socket(name: &str) -> Result<String, String> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").ok_or("XDG_RUNTIME_DIR is not set, so FoxDen cannot be found.")?;
    Ok(PathBuf::from(dir).join(name).to_string_lossy().into_owned())
}

pub fn pipe_name() -> Result<String, String> {
    socket("foxden-ai.sock")
}

pub fn open(name: &str) -> Result<Stream, Failure> {
    match UnixStream::connect(name) {
        Ok(stream) => Ok(stream),
        // A killed FoxDen leaves its socket behind, with nobody listening.
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::ConnectionRefused) => Err(Gone),
        Err(e) => Err(Other(format!("Cannot reach FoxDen: {e}"))),
    }
}

/// Whether FoxDen listens for a second copy of itself.
pub fn app_running() -> bool {
    socket("foxden.sock").is_ok_and(|name| UnixStream::connect(name).is_ok())
}
