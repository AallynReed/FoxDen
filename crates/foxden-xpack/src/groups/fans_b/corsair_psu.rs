//! Corsair HXi and RMi power supplies: fan speed, temperatures and output power. Read only.

use super::util::{Cached, ask, ask_strict, device_key, fan_id, linear11, reply_at, u16le};
use crate::fan::{Channel, FanHub, backend_on};
use crate::hid::{Io, open_io};
use foxden_fan::{FanBackend, Kind};
use foxden_hid::registry::Info;
use hidapi::HidApi;

pub const VID: u16 = 0x1B1C;
pub const IDS: &[(u16, &str)] = &[
    (0x1C03, "Corsair HX550i"),
    (0x1C04, "Corsair HX650i"),
    (0x1C05, "Corsair HX750i"),
    (0x1C06, "Corsair HX850i"),
    (0x1C07, "Corsair HX1000i"),
    (0x1C08, "Corsair HX1200i"),
    (0x1C09, "Corsair RM550i"),
    (0x1C0A, "Corsair RM650i"),
    (0x1C0B, "Corsair RM750i"),
    (0x1C0C, "Corsair RM850i"),
    (0x1C0D, "Corsair RM1000i"),
    (0x1C1E, "Corsair HX1000i"),
    (0x1C1F, "Corsair HX1500i"),
    (0x1C23, "Corsair HX1200i"),
    (0x1C27, "Corsair HX1200i"),
];
const WRITE_LEN: usize = 65;
const READ_LEN: usize = 65;
const REPLY_MS: u64 = 300;
const POLL_MS: u64 = 1000;
/// Without this the supply answers every read with zeros.
const WAKE: [u8; 4] = [0x00, 0xFE, 0x03, 0x00];
const READ: u8 = 0x03;
const VRM: u8 = 0x8D;
const CASE: u8 = 0x8E;
const FAN: u8 = 0x90;
const WATTS: u8 = 0xEE;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Telemetry {
    pub rpm: f32,
    pub vrm: f32,
    pub case: f32,
    pub watts: f32,
}

pub fn request(cmd: u8) -> [u8; 4] {
    [0x00, READ, cmd, 0x00]
}

pub fn parse(r: &[u8], cmd: u8) -> Option<f32> {
    let at = reply_at(r, &[READ, cmd])?;
    let v = linear11(u16le(r, at + 2)?);
    (v >= 0.0).then_some(v)
}

struct Psu {
    io: Box<dyn Io>,
    id: String,
    name: &'static str,
    awake: bool,
    last: Cached<Telemetry>,
}

fn value(io: &mut dyn Io, cmd: u8) -> Option<f32> {
    let r = ask_strict(io, &request(cmd), WRITE_LEN, READ_LEN, REPLY_MS, |r| {
        reply_at(r, &[READ, cmd]).is_some()
    });
    parse(&r.ok()?, cmd)
}

impl Psu {
    fn read(&mut self) -> Option<Telemetry> {
        if !self.awake {
            let _ = ask(
                self.io.as_mut(),
                &WAKE,
                WRITE_LEN,
                READ_LEN,
                REPLY_MS,
                |_| true,
            );
            self.awake = true;
        }
        let io = &mut self.io;
        let t = self.last.get(|| {
            Some(Telemetry {
                rpm: value(io.as_mut(), FAN)?,
                vrm: value(io.as_mut(), VRM)?,
                case: value(io.as_mut(), CASE)?,
                watts: value(io.as_mut(), WATTS)?,
            })
        });
        if t.is_none() {
            self.awake = false;
        }
        t
    }
}

impl FanHub for Psu {
    fn id(&self) -> String {
        self.id.clone()
    }
    fn name(&self) -> String {
        self.name.into()
    }
    fn channels(&self) -> Vec<Channel> {
        vec![Channel::fan("Fan")]
    }
    fn sensors(&self) -> Vec<String> {
        vec![
            "VRM temperature".into(),
            "Case temperature".into(),
            "Power".into(),
        ]
    }
    fn sensor_kind(&self, sensor: usize) -> Kind {
        if sensor == 2 {
            Kind::Power
        } else {
            Kind::Temperature
        }
    }
    fn rpm(&mut self, _channel: usize) -> Option<u32> {
        self.read().map(|t| t.rpm.round() as u32)
    }
    fn set_duty(&mut self, _channel: usize, _duty: f32) -> Result<(), String> {
        Err("the power supply fan is read only".into())
    }
    fn release(&mut self, _channel: usize) -> Result<(), String> {
        Ok(())
    }
    fn temperature(&mut self, sensor: usize) -> Option<f32> {
        let t = self.read()?;
        Some(match sensor {
            0 => t.vrm,
            1 => t.case,
            _ => t.watts,
        })
    }
}

pub fn wants(info: &Info) -> bool {
    info.vid == VID && IDS.iter().any(|i| i.0 == info.pid)
}

pub fn hub(api: &HidApi, info: &Info) -> Option<Box<dyn FanBackend>> {
    let name = IDS.iter().find(|i| i.0 == info.pid)?.1;
    Some(backend_on(
        info,
        Psu {
            io: open_io(api, info).ok()?,
            id: fan_id(info, "corsair-psu"),
            name,
            awake: false,
            last: Cached::new(POLL_MS),
        },
    ))
}

pub fn key(info: &Info) -> String {
    device_key(info)
}

#[cfg(test)]
mod tests {
    use super::super::util::fake::scripted;
    use super::*;

    fn supply(p: &[u8]) -> Vec<u8> {
        let v: u16 = match p[2] {
            FAN => 0x0A58,
            VRM => 0xF0A9,
            CASE => 0xF08C,
            WATTS => 0x0876,
            _ => return vec![0xFE, 0x03, 0x00],
        };
        vec![p[1], p[2], v as u8, (v >> 8) as u8]
    }

    #[test]
    fn linear11_values_decode() {
        assert_eq!(parse(&[0x03, FAN, 0x58, 0x0A], FAN), Some(1200.0));
        assert_eq!(parse(&[0x00, 0x03, VRM, 0xA9, 0xF0], VRM), Some(42.25));
        assert_eq!(parse(&[0x03, CASE, 0xA9, 0xF0], VRM), None);
        assert_eq!(parse(&[0x03, VRM, 0xFF, 0xF7], VRM), None);
    }

    #[test]
    fn only_wake_and_reads_are_sent() {
        let (sent, io) = scripted(supply);
        let mut psu = Psu {
            io,
            id: String::new(),
            name: "HX",
            awake: false,
            last: Cached::new(60_000),
        };
        assert_eq!(psu.rpm(0), Some(1200));
        assert_eq!(psu.temperature(0), Some(42.25));
        assert_eq!(psu.temperature(1), Some(35.0));
        assert_eq!(psu.temperature(2), Some(236.0));
        assert_eq!(psu.sensor_kind(2), Kind::Power);
        assert!(psu.set_duty(0, 0.5).is_err());
        let sent = sent.lock().unwrap();
        let heads: Vec<_> = sent.iter().map(|p| p[..4].to_vec()).collect();
        assert_eq!(
            heads,
            [
                vec![0x00, 0xFE, 0x03, 0x00],
                vec![0x00, 0x03, FAN, 0x00],
                vec![0x00, 0x03, VRM, 0x00],
                vec![0x00, 0x03, CASE, 0x00],
                vec![0x00, 0x03, WATTS, 0x00],
            ]
        );
        assert!(sent.iter().all(|p| p.len() == WRITE_LEN));
    }
}
