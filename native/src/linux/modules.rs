//! The FoxDen service and what it needs, which do not exist for Linux yet: nothing is installed
//! or removed.

use std::path::{Path, PathBuf};

use tauri::AppHandle;

pub const DECLINED: &str = "Cancelled at the administrator prompt";

pub fn apply(_app: &AppHandle, _wanted: bool) {}

pub fn install_dir() -> Result<PathBuf, String> {
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(program.parent().ok_or("no install folder")?.to_path_buf())
}

pub fn run_elevated(_file: &Path, _args: &str) -> Result<u32, String> {
    Err("FoxDen does not install drivers on Linux".into())
}
