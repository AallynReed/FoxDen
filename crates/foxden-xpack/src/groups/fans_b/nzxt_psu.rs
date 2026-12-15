//! NZXT E-series power supplies: fan speed, temperature and output power. Read only.

use super::util::{Cached, ask_strict, device_key, fan_id, linear11, reply_at, u16le};
use crate::fan::{Channel, FanHub, backend_on};
use crate::hid::{Io, open_io};
use foxden_fan::{FanBackend, Kind};
use foxden_hid::registry::Info;
use hidapi::HidApi;

pub const VID: u16 = 0x7793;
pub const IDS: &[(u16, &str)] = &[
    (0x5911, "NZXT E500"),
    (0x5912, "NZXT E650"),
    (0x2500, "NZXT E850"),
];
const WRITE_LEN: usize = 65;
const READ_LEN: usize = 65;
const REPLY_MS: u64 = 200;
const POLL_MS: u64 = 1000;
const ATTEMPTS: usize = 3;
/// The bridge answers with an error when asked again sooner.
const GAP_MS: u64 = 3;
const CELSIUS: u8 = 0x8E;
const RPM: u8 = 0x90;
const WATTS: u8 = 0x96;
const PAGED_READ: u8 = 0x06;
/// Three 12 V rails, then 5 V and 3.3 V.
const RAILS: u8 = 5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Telemetry {
    pub rpm: f32,
    pub watts: f32,
    pub celsius: f32,
}

pub fn read_word(cmd: u8) -> [u8; 7] {
    [0x00, 0xAD, 0x00, 0x03, 0x01, 0x60, cmd]
}

pub fn read_rail_word(rail: u8, cmd: u8) -> [u8; 10] {
    [
        0x00, 0xAD, 0x00, 0x04, 0x04, 0x60, PAGED_READ, 0x02, rail, cmd,
    ]
}

fn value(r: &[u8], head: &[u8]) -> Option<f32> {
    let v = linear11(u16le(r, reply_at(r, head)? + head.len())?);
    (v >= 0.0).then_some(v)
}

fn exchange(io: &mut dyn Io, packet: &[u8], head: &[u8]) -> Option<f32> {
    (0..ATTEMPTS).find_map(|_| {
        io.sleep(GAP_MS);
        let r = ask_strict(io, packet, WRITE_LEN, READ_LEN, REPLY_MS, |r| {
            reply_at(r, head).is_some()
        });
        value(&r.ok()?, head)
    })
}

fn telemetry(io: &mut dyn Io) -> Option<Telemetry> {
    let word = [0xAA, 0x03];
    let paged = [0xAA, 0x04, 0x02];
    let mut watts = 0.0;
    for rail in 0..RAILS {
        watts += exchange(io, &read_rail_word(rail, WATTS), &paged)?;
    }
    Some(Telemetry {
        rpm: exchange(io, &read_word(RPM), &word)?,
        watts,
        celsius: exchange(io, &read_word(CELSIUS), &word)?,
    })
}

struct Psu {
    io: Box<dyn Io>,
    id: String,
    name: &'static str,
    last: Cached<Telemetry>,
}

impl Psu {
    fn read(&mut self) -> Option<Telemetry> {
        let io = &mut self.io;
        self.last.get(|| telemetry(io.as_mut()))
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
        vec!["Temperature".into(), "Power".into()]
    }
    fn sensor_kind(&self, sensor: usize) -> Kind {
        if sensor == 1 {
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
        Some(if sensor == 1 { t.watts } else { t.celsius })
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
            id: fan_id(info, "nzxt-psu"),
            name,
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

    /// 1200 rpm, 42.25 °C, and 10 W more on each rail than the one before.
    fn supply(p: &[u8]) -> Vec<u8> {
        if p[6] == PAGED_READ {
            let v = 0x0800 + 5 * (u16::from(p[8]) + 1);
            return vec![0xAA, 0x04, 0x02, v as u8, (v >> 8) as u8];
        }
        let v: u16 = if p[6] == RPM { 0x0A58 } else { 0xF0A9 };
        vec![0xAA, 0x03, v as u8, (v >> 8) as u8]
    }

    #[test]
    fn telemetry_sums_the_rails() {
        let (sent, mut io) = scripted(supply);
        assert_eq!(
            telemetry(io.as_mut()),
            Some(Telemetry {
                rpm: 1200.0,
                watts: 150.0,
                celsius: 42.25,
            })
        );
        let sent = sent.lock().unwrap();
        assert_eq!(sent.len(), 7);
        assert_eq!(
            sent[0][..10],
            [0x00, 0xAD, 0x00, 0x04, 0x04, 0x60, 0x06, 0x02, 0x00, 0x96]
        );
        assert_eq!(sent[5][..7], [0x00, 0xAD, 0x00, 0x03, 0x01, 0x60, 0x90]);
        assert_eq!(sent[6][..7], [0x00, 0xAD, 0x00, 0x03, 0x01, 0x60, 0x8E]);
    }

    #[test]
    fn an_error_reply_reads_nothing() {
        let (sent, mut io) = scripted(|_| vec![0xAA, 0x01, 0xFF]);
        assert_eq!(telemetry(io.as_mut()), None);
        assert_eq!(sent.lock().unwrap().len(), ATTEMPTS);
    }
}
