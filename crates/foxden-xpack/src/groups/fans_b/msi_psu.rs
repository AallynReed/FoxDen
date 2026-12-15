//! MSI MEG Ai power supplies: fan speed, temperature and output power. Read only.

use super::util::{Cached, ask_strict, device_key, fan_id, linear11, reply_at, u16le};
use crate::fan::{Channel, FanHub, backend_on};
use crate::hid::{Io, open_io};
use foxden_fan::{FanBackend, Kind};
use foxden_hid::registry::Info;
use hidapi::HidApi;

pub const VID: u16 = 0x0DB0;
pub const IDS: &[(u16, &str)] = &[(0x56D4, "MSI MEG Ai1300P")];
const WRITE_LEN: usize = 65;
const READ_LEN: usize = 65;
const REPLY_MS: u64 = 300;
const POLL_MS: u64 = 1000;
const TELEMETRY: [u8; 3] = [0x00, 0x51, 0xE0];
/// Twenty LINEAR11 values follow the two byte header.
const VALUES: usize = 2;
const WATTS: usize = 16;
const CELSIUS: usize = 18;
const RPM: usize = 19;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Telemetry {
    pub rpm: f32,
    pub watts: f32,
    pub celsius: f32,
}

pub fn parse(r: &[u8]) -> Option<Telemetry> {
    let at = reply_at(r, &TELEMETRY[1..2])? + VALUES;
    let value = |i: usize| {
        let v = linear11(u16le(r, at + 2 * i)?);
        (v >= 0.0).then_some(v)
    };
    Some(Telemetry {
        rpm: value(RPM)?,
        watts: value(WATTS)?,
        celsius: value(CELSIUS)?,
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
        self.last.get(|| {
            let r = ask_strict(
                io.as_mut(),
                &TELEMETRY,
                WRITE_LEN,
                READ_LEN,
                REPLY_MS,
                |r| reply_at(r, &TELEMETRY[1..2]).is_some(),
            );
            parse(&r.ok()?)
        })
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
            id: fan_id(info, "msi-psu"),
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

    fn supply(_: &[u8]) -> Vec<u8> {
        let mut r = vec![0u8; 64];
        r[0] = 0x51;
        r[1] = 0xE0;
        let mut put = |i: usize, v: u16| {
            r[2 + 2 * i] = v as u8;
            r[3 + 2 * i] = (v >> 8) as u8;
        };
        put(WATTS, 0x0876);
        put(CELSIUS, 0xF0A9);
        put(RPM, 0x0A58);
        r
    }

    #[test]
    fn telemetry_decodes_with_and_without_a_report_id() {
        let want = Telemetry {
            rpm: 1200.0,
            watts: 236.0,
            celsius: 42.25,
        };
        let r = supply(&[]);
        assert_eq!(parse(&r), Some(want));
        let mut with_id = vec![0];
        with_id.extend(&r);
        assert_eq!(parse(&with_id), Some(want));
        assert_eq!(parse(&r[..40]), None);
        assert_eq!(parse(&[0x52; 64]), None);
    }

    #[test]
    fn only_the_telemetry_request_is_sent() {
        let (sent, io) = scripted(supply);
        let mut psu = Psu {
            io,
            id: String::new(),
            name: "Ai",
            last: Cached::new(60_000),
        };
        assert_eq!(psu.rpm(0), Some(1200));
        assert_eq!(psu.temperature(0), Some(42.25));
        assert_eq!(psu.temperature(1), Some(236.0));
        assert!(psu.set_duty(0, 0.5).is_err());
        let sent = sent.lock().unwrap();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0][..3], TELEMETRY);
        assert_eq!(sent[0].len(), WRITE_LEN);
    }
}
