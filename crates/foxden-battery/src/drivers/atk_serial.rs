//! ATK N9 Pro and first-generation N9 Ultra headsets: asked over the dongle's USB COM port
//! (9600 8N1) with 64-byte frames `[2][cmd][sub]` -> `[len][cmd][sub][data...]`.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod win;

use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
use linux::{Port, ports};
#[cfg(windows)]
use win::{Port, ports};

use crate::{Battery, Ctx, Kind};

const VID: u16 = 0x373B;
const FRAME: usize = 64;
const STATUS: (u8, u8) = (0x00, 0x04);
const BATTERY: (u8, u8) = (0x00, 0x03);

/// (pid, name, wired)
type Model = (u16, &'static str, bool);

const MODELS: [Model; 4] = [
    (0x11CB, "ATK N9 Pro", false),
    (0x11CA, "ATK N9 Pro", true),
    (0x1204, "ATK N9 Ultra", false),
    (0x1203, "ATK N9 Ultra", true),
];

/// The headsets read over a serial port.
pub fn ids() -> Vec<(u16, u16)> {
    MODELS.iter().map(|m| (VID, m.0)).collect()
}

fn request((cmd, sub): (u8, u8)) -> [u8; FRAME] {
    let mut f = [0u8; FRAME];
    f[..3].copy_from_slice(&[2, cmd, sub]);
    f
}

/// Data bytes of the first reply frame for `(cmd, sub)`; other frames the headset pushes are skipped.
fn find_reply(buf: &[u8], (cmd, sub): (u8, u8)) -> Option<&[u8]> {
    buf.as_chunks::<FRAME>()
        .0
        .iter()
        .find(|f| f[1] == cmd && f[2] == sub)
        .map(|f| &f[3..])
}

fn linked(data: &[u8]) -> bool {
    data[1] == 1
}

fn level(data: &[u8]) -> (u8, bool) {
    ((data[1] & 0x7F).min(100), data[1] & 0x80 != 0)
}

/// The headset's answer to one request, `None` when it says nothing in time.
fn ask(port: &mut Port, cmd: (u8, u8)) -> Option<Vec<u8>> {
    if !port.write(&request(cmd)) {
        return None;
    }
    let end = Instant::now() + Duration::from_millis(800);
    let mut buf = Vec::new();
    while Instant::now() < end {
        let mut chunk = [0u8; 128];
        let n = port.read(&mut chunk)?;
        buf.extend_from_slice(&chunk[..n]);
        if buf.len() > 4096 {
            return None;
        }
        if let Some(d) = find_reply(&buf, cmd) {
            return Some(d.to_vec());
        }
    }
    None
}

pub fn poll_atk_serial(ctx: &mut Ctx) {
    for (name, (pid, model, wired)) in ports() {
        if ctx.is_claimed(VID, pid) {
            continue;
        }
        let Some(mut port) = Port::open(&name) else {
            continue;
        };
        let Some(status) = ask(&mut port, STATUS) else {
            continue;
        };
        let mut b = Battery {
            key: ctx.stable_key(&format!("atk-{VID:04x}:{pid:04x}")),
            name: model.into(),
            via: if wired {
                "USB cable"
            } else {
                "2.4 GHz receiver"
            }
            .into(),
            kind: Kind::Headset,
            connected: linked(&status),
            ..Default::default()
        };
        if b.connected
            && let Some(d) = ask(&mut port, BATTERY)
        {
            let (pct, chg) = level(&d);
            b.percent = Some(pct);
            b.charging = chg;
        }
        ctx.add(b, VID, pid);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(cmd: (u8, u8), value: u8) -> Vec<u8> {
        let mut f = vec![0u8; FRAME];
        f[..5].copy_from_slice(&[3, cmd.0, cmd.1, 0, value]);
        f
    }

    #[test]
    fn replies_are_matched_by_command() {
        assert_eq!(&request(BATTERY)[..4], &[2, 0, 3, 0]);
        let mut s = reply((0x01, 0x07), 0xFF);
        s.extend(reply(BATTERY, 0x80 | 70));
        let d = find_reply(&s, BATTERY).unwrap();
        assert_eq!(level(d), (70, true));
        assert!(linked(find_reply(&reply(STATUS, 1), STATUS).unwrap()));
        assert!(find_reply(&s[..100], BATTERY).is_none());
    }
}
