//! Battery levels over time, kept for 30 days in `battery-history.json`.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

const FILE: &str = "battery-history.json";
const KEEP: u64 = 30 * 86_400;
/// An unchanged level is written again this often, so a longer silence means nothing was read.
const BEAT: u64 = 30 * 60;
/// Readings further apart than this are not joined by a line.
pub const GAP: u64 = 45 * 60;

/// Unix seconds, per cent, charging.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sample(pub u64, pub u8, pub bool);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub name: String,
    pub samples: Vec<Sample>,
}

pub type All = HashMap<String, Device>;

static HISTORY: Mutex<Option<All>> = Mutex::new(None);

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn with<R>(f: impl FnOnce(&mut All) -> R) -> R {
    let mut slot = HISTORY.lock().unwrap_or_else(|e| e.into_inner());
    f(slot.get_or_insert_with(load))
}

fn load() -> All {
    let path = crate::config::dir().join(FILE);
    match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
            crate::log::warn("battery", format!("{FILE} could not be read, starting over: {e}"));
            All::new()
        }),
        Err(_) => All::new(),
    }
}

fn save(all: &All) {
    let dir = crate::config::dir();
    let tmp = dir.join(format!("{FILE}.tmp"));
    let done = serde_json::to_vec(all)
        .map_err(|e| e.to_string())
        .and_then(|bytes| std::fs::write(&tmp, bytes).map_err(|e| e.to_string()))
        .and_then(|()| std::fs::rename(&tmp, dir.join(FILE)).map_err(|e| e.to_string()));
    if let Err(e) = done {
        crate::log::warn("battery", format!("{FILE} could not be saved: {e}"));
    }
}

/// Takes one reading in. True when it was worth keeping.
fn add(all: &mut All, at: u64, key: &str, name: &str, percent: u8, charging: bool) -> bool {
    let d = all.entry(key.to_string()).or_default();
    let fresh = match d.samples.last() {
        Some(&Sample(t, p, c)) => p != percent || c != charging || at.saturating_sub(t) >= BEAT,
        None => true,
    };
    if fresh {
        d.name = name.to_string();
        d.samples.push(Sample(at, percent, charging));
    }
    fresh
}

fn prune(all: &mut All, at: u64) -> bool {
    let before: usize = all.values().map(|d| d.samples.len()).sum();
    for d in all.values_mut() {
        d.samples.retain(|s| at.saturating_sub(s.0) <= KEEP);
    }
    all.retain(|_, d| !d.samples.is_empty());
    before != all.values().map(|d| d.samples.len()).sum::<usize>()
}

/// Keeps what one poll read: key, name, per cent, charging.
pub fn record(seen: &[(String, String, u8, bool)]) {
    let at = now();
    with(|all| {
        let mut changed = false;
        for (key, name, percent, charging) in seen {
            changed |= add(all, at, key, name, *percent, *charging);
        }
        if changed {
            prune(all, at);
            save(all);
        }
    });
}

/// Every device with readings: key and name, by name.
pub fn devices() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> =
        with(|all| all.iter().map(|(k, d)| (k.clone(), d.name.clone())).collect());
    out.sort_by(|a, b| (&a.1, &a.0).cmp(&(&b.1, &b.0)));
    out
}

pub fn samples(key: &str) -> Vec<Sample> {
    with(|all| all.get(key).map(|d| d.samples.clone()).unwrap_or_default())
}

pub fn clear(key: &str) {
    with(|all| {
        if all.remove(key).is_some() {
            save(all);
        }
    });
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stats {
    pub latest: u8,
    pub lowest: u8,
    pub highest: u8,
    pub change: i16,
}

/// What the readings since `from` say, or `None` without any.
pub fn stats(samples: &[Sample], from: u64) -> Option<Stats> {
    let within: Vec<&Sample> = samples.iter().filter(|s| s.0 >= from).collect();
    let (first, last) = (within.first()?, within.last()?);
    Some(Stats {
        latest: last.1,
        lowest: within.iter().map(|s| s.1).min()?,
        highest: within.iter().map(|s| s.1).max()?,
        change: i16::from(last.1) - i16::from(first.1),
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Left {
    Charging,
    Seconds(u64),
}

/// How long the battery lasts at the pace it has drained since it last charged. Needs a fresh
/// reading and a drop of 3 points over 2 hours or more.
pub fn time_left(samples: &[Sample], at: u64) -> Option<Left> {
    let last = samples.last()?;
    if at.saturating_sub(last.0) > GAP {
        return None;
    }
    if last.2 {
        return Some(Left::Charging);
    }
    let mut first = last;
    for pair in samples.windows(2).rev() {
        let (a, b) = (&pair[0], &pair[1]);
        if a.2 || b.1 > a.1.saturating_add(3) {
            break;
        }
        first = a;
    }
    let (drop, span) = (first.1.saturating_sub(last.1), last.0 - first.0);
    if drop < 3 || span < 2 * 3600 {
        return None;
    }
    Some(Left::Seconds(u64::from(last.1) * span / u64::from(drop)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: u64 = 3600;

    #[test]
    fn only_changes_and_the_half_hour_beat_are_kept() {
        let mut all = All::new();
        assert!(add(&mut all, 0, "m", "Mouse", 80, false));
        assert!(!add(&mut all, 60, "m", "Mouse", 80, false));
        assert!(add(&mut all, 120, "m", "Mouse", 79, false));
        assert!(add(&mut all, 180, "m", "Mouse", 79, true));
        assert!(!add(&mut all, 180 + BEAT - 1, "m", "Mouse", 79, true));
        assert!(add(&mut all, 180 + BEAT, "m", "Mouse", 79, true));
        assert_eq!(all["m"].samples.len(), 4);
    }

    #[test]
    fn readings_older_than_thirty_days_go() {
        let mut all = All::new();
        add(&mut all, 0, "old", "Old", 50, false);
        add(&mut all, 10, "m", "Mouse", 50, false);
        add(&mut all, KEEP + 5, "m", "Mouse", 40, false);
        assert!(prune(&mut all, KEEP + 5));
        assert!(!all.contains_key("old"));
        assert_eq!(all["m"].samples, [Sample(10, 50, false), Sample(KEEP + 5, 40, false)]);
    }

    #[test]
    fn stats_cover_only_the_range() {
        let s = [Sample(0, 90, false), Sample(100, 60, false), Sample(200, 70, true), Sample(300, 65, false)];
        assert_eq!(stats(&s, 100), Some(Stats { latest: 65, lowest: 60, highest: 70, change: 5 }));
        assert_eq!(stats(&s, 301), None);
    }

    #[test]
    fn time_left_follows_the_drain_since_the_last_charge() {
        let s = [
            Sample(0, 20, false),
            Sample(H, 60, true),
            Sample(2 * H, 100, false),
            Sample(7 * H, 90, false),
            Sample(12 * H, 80, false),
        ];
        // 20 points in 10 hours: 80 points last 40 more.
        assert_eq!(time_left(&s, 12 * H), Some(Left::Seconds(40 * H)));
        assert_eq!(time_left(&s[..3], 2 * H), None);
        assert_eq!(time_left(&s[..2], H), Some(Left::Charging));
        assert_eq!(time_left(&s, 12 * H + GAP + 1), None);
    }

    #[test]
    fn drain_while_the_pc_was_off_counts() {
        let s = [Sample(0, 90, false), Sample(H, 89, false), Sample(21 * H, 69, false)];
        assert_eq!(time_left(&s, 21 * H), Some(Left::Seconds(69 * H)));
    }

    #[test]
    fn too_little_drain_gives_no_estimate() {
        let s = [Sample(0, 80, false), Sample(3 * H, 78, false)];
        assert_eq!(time_left(&s, 3 * H), None);
        let s = [Sample(0, 80, false), Sample(H, 70, false)];
        assert_eq!(time_left(&s, H), None);
    }
}
