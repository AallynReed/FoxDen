use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::os::unix::fs::DirEntryExt;
use std::sync::atomic::{AtomicU64, Ordering};

use super::NOT_YET;
use crate::Result;
pub use crate::records::{Device, Endpoint, Process, Session};

pub fn com_init() {}

pub fn endpoints() -> Result<Vec<Endpoint>> {
    Ok(Vec::new())
}

pub fn devices(_capture: bool) -> Result<Vec<Device>> {
    Ok(Vec::new())
}

pub fn default_id(_capture: bool) -> Option<String> {
    None
}

pub struct Watch(());

pub fn watch(_changed: impl Fn() + Send + Sync + 'static) -> Result<Watch> {
    Err(NOT_YET.into())
}

static BUMPS: AtomicU64 = AtomicU64::new(0);

/// Makes the next [`changes`] differ from the last.
pub fn bump() {
    BUMPS.fetch_add(1, Ordering::Relaxed);
}

/// Stands for what is plugged in now: another number means something came or went. `None` when
/// the kernel does not say.
pub fn changes() -> Option<u64> {
    let mut plugged: Vec<_> = ["/sys/bus/usb/devices", "/sys/class/hidraw"]
        .iter()
        .filter_map(|dir| fs::read_dir(dir).ok())
        .flat_map(|dir| dir.flatten())
        // The kernel numbers a device anew each time, even one back in the same port.
        .map(|entry| (entry.file_name(), entry.ino()))
        .collect();
    if plugged.is_empty() {
        return None;
    }
    plugged.sort();
    let mut hash = DefaultHasher::new();
    (BUMPS.load(Ordering::Relaxed), plugged).hash(&mut hash);
    Some(hash.finish())
}

pub fn sessions() -> Result<Vec<Session>> {
    Ok(Vec::new())
}

pub fn recorded(_id: &str) -> Result<bool> {
    Ok(false)
}

pub fn processes() -> Vec<Process> {
    let Ok(dir) = fs::read_dir("/proc") else {
        return Vec::new();
    };
    dir.flatten()
        .filter_map(|entry| {
            let pid = entry.file_name().to_str()?.parse().ok()?;
            let stat = fs::read_to_string(entry.path().join("stat")).ok()?;
            let (parent, short) = parse_stat(&stat)?;
            // Only this user's own processes give their path.
            let exe = exe_path(pid)
                .and_then(|path| Some(path.rsplit_once('/')?.1.to_string()))
                .unwrap_or(short);
            Some(Process { pid, parent, exe })
        })
        .collect()
}

/// The parent's id and the program's short name, which may itself hold spaces and brackets.
fn parse_stat(stat: &str) -> Option<(u32, String)> {
    let (start, end) = (stat.find('(')?, stat.rfind(')')?);
    let parent = stat.get(end + 1..)?.split_whitespace().nth(1)?.parse().ok()?;
    Some((parent, stat.get(start + 1..end)?.to_string()))
}

pub fn exe_path(pid: u32) -> Option<String> {
    let path = fs::read_link(format!("/proc/{pid}/exe")).ok()?;
    let path = path.to_str()?;
    // An app updated while it runs.
    Some(path.strip_suffix(" (deleted)").unwrap_or(path).to_string())
}

pub fn endpoint_muted(_id: &str) -> Result<bool> {
    Err(NOT_YET.into())
}

pub fn set_endpoint_muted(_id: &str, _muted: bool) -> Result<()> {
    Err(NOT_YET.into())
}

pub struct AppOutputs(());

impl AppOutputs {
    pub fn new() -> Result<AppOutputs> {
        Err(NOT_YET.into())
    }

    pub fn get(&self, _pid: u32) -> Result<String> {
        Err(NOT_YET.into())
    }

    pub fn set(&self, _pid: u32, _endpoint: &str) -> Result<()> {
        Err(NOT_YET.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_name_may_hold_brackets_and_spaces() {
        assert_eq!(
            parse_stat("4321 (Web (Content) x) S 1234 4321 4321 0 -1"),
            Some((1234, "Web (Content) x".into()))
        );
        assert_eq!(parse_stat("4321 broken"), None);
    }

    #[test]
    fn this_process_is_listed_with_its_parent() {
        let me = processes().into_iter().find(|p| p.pid == std::process::id()).unwrap();
        assert_eq!(me.parent, std::os::unix::process::parent_id());
        assert!(exe_path(me.pid).unwrap().ends_with(&me.exe));
    }

    #[test]
    fn a_bump_counts_as_a_change() {
        let Some(before) = changes() else { return };
        bump();
        assert_ne!(changes(), Some(before));
    }
}
