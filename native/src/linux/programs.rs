//! Which programs run, for layers tied to them. Which one is in front is not known yet: each
//! desktop tells that its own way, and some not at all.

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::MetadataExt;

use foxden_core::Apps;
use foxden_core::app_name;
use foxden_mixer::system::{Process, processes};

pub fn scan() -> Apps {
    Apps {
        running: processes().iter().map(|p| app_name(&p.exe)).collect(),
        front: None,
    }
}

/// Programs started from the desktop, for picking one.
pub fn windowed() -> Vec<String> {
    let me = std::process::id();
    // SAFETY: getuid cannot fail.
    let user = unsafe { libc::getuid() };
    let mine: Vec<Process> = processes()
        .into_iter()
        .filter(|p| p.pid != me && fs::metadata(format!("/proc/{}", p.pid)).is_ok_and(|m| m.uid() == user))
        .collect();
    let started: BTreeSet<String> = mine
        .iter()
        .filter(|p| fs::read_to_string(format!("/proc/{}/cgroup", p.pid)).is_ok_and(|g| from_desktop(&g)))
        .map(|p| p.exe.clone())
        .collect();
    // A desktop that does not sort its programs into groups leaves the whole list.
    let names = if started.is_empty() { mine.into_iter().map(|p| p.exe).collect() } else { started };
    names.into_iter().collect()
}

/// GNOME and KDE start each program in a group of its own.
fn from_desktop(cgroup: &str) -> bool {
    cgroup.contains("/app.slice/app-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_started_from_the_desktop_are_told_from_its_own_parts() {
        let of = |unit: &str| format!("0::/user.slice/user-1000.slice/user@1000.service/{unit}\n");
        assert!(from_desktop(&of("app.slice/app-gnome-firefox-4242.scope")));
        assert!(from_desktop(&of("app.slice/app-org.kde.konsole@abc.service")));
        assert!(!from_desktop(&of("session.slice/pipewire.service")));
        assert!(!from_desktop(&of("app.slice/dconf.service")));
    }
}
