//! TC-Helicon GoXLR and GoXLR Mini, through the vendor's audio driver. Reads only: firmware,
//! serial, the controls and the microphone level.

pub mod proto;
#[cfg(windows)]
mod win;

use proto::{Bad, REPLY_MAX};
use std::fmt;

#[cfg(windows)]
pub use win::report;

/// The driver's control requests to one mixer.
pub trait Link {
    fn out(&mut self, request: u8, data: &[u8]) -> Result<(), String>;
    fn input(&mut self, request: u8, len: usize) -> Result<Vec<u8>, String>;
    /// Waits for the mixer to say a reply is ready.
    fn wait(&mut self) -> bool;
}

const ACTIVATE: u8 = 0;
const RESET: u8 = 1;
const COMMAND: u8 = 2;
const REPLY: u8 = 3;

#[derive(Debug, PartialEq)]
pub enum Fault {
    Link(String),
    NoReply,
    Reply(Bad),
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Fault::Link(e) => write!(f, "{e}"),
            Fault::NoReply => write!(f, "the mixer did not answer"),
            Fault::Reply(Bad::Short(n)) => write!(f, "a {n} byte reply"),
            Fault::Reply(Bad::Index(i)) => {
                write!(f, "reply {i} came instead: is another GoXLR app open?")
            }
        }
    }
}

pub struct Session<L: Link> {
    link: L,
    count: u16,
}

impl<L: Link> Session<L> {
    /// Opens the command channel. The mixer drops whatever another program had queued on it.
    pub fn start(mut link: L) -> Result<Self, Fault> {
        link.input(ACTIVATE, 24).map_err(Fault::Link)?;
        link.out(RESET, &[]).map_err(Fault::Link)?;
        if !link.wait() {
            return Err(Fault::NoReply);
        }
        link.input(REPLY, REPLY_MAX).map_err(Fault::Link)?;
        Ok(Session { link, count: 0 })
    }

    fn exchange(&mut self, command: u32, body: &[u8], index: u16) -> Result<Vec<u8>, Fault> {
        self.link
            .out(COMMAND, &proto::request(command, index, body))
            .map_err(Fault::Link)?;
        if !self.link.wait() {
            return Err(Fault::NoReply);
        }
        let reply = self.link.input(REPLY, REPLY_MAX).map_err(Fault::Link)?;
        proto::body(&reply, index)
            .map(<[u8]>::to_vec)
            .map_err(Fault::Reply)
    }

    /// Sends `command` and returns the reply's body, restarting the numbering once when the
    /// mixer answers out of step.
    pub fn ask(&mut self, command: u32, body: &[u8]) -> Result<Vec<u8>, Fault> {
        if self.count == u16::MAX {
            self.count = 0;
            self.exchange(proto::RESET_INDEX, &[], 0)?;
        }
        self.count += 1;
        match self.exchange(command, body, self.count) {
            Err(Fault::Reply(Bad::Index(_))) => {
                self.exchange(proto::RESET_INDEX, &[], 0)?;
                self.count = 1;
                self.exchange(command, body, 1)
            }
            r => r,
        }
    }

    /// What the mixer reports, one line each. The serial number itself is left out.
    pub fn describe(&mut self) -> Vec<String> {
        let mut out = Vec::new();
        let mut line = |name: &str, r: Result<String, Fault>| match r {
            Ok(text) => out.push(format!("{name}: {text}")),
            Err(e) => out.push(format!("{name}: failed, {e}")),
        };
        let r = self.ask(proto::FIRMWARE, &[]).map(|b| {
            let parsed = proto::firmware(&b).map_or("unreadable".into(), |f| {
                let ((a, b, c), (x, y, z)) = (f.version, f.dice);
                format!(
                    "{a}.{b}.{c} build {}, fpga {}, dice {x}.{y}.{z} build {}",
                    f.build, f.fpga, f.dice_build
                )
            });
            format!("{parsed} [{}]", hex(&b))
        });
        line("firmware", r);
        let r = self.ask(proto::SERIAL, &[]).map(|b| {
            let n = b.iter().take(24).take_while(|&&c| c != 0).count();
            format!("read, {n} characters in a {} byte reply", b.len())
        });
        line("serial", r);
        let r = self.ask(proto::INPUTS, &[]).map(|b| {
            let parsed = proto::inputs(&b).map_or("unreadable".into(), |i| {
                format!(
                    "faders {:?}, encoders {:?}, held {:?}",
                    i.faders,
                    i.encoders,
                    i.held()
                )
            });
            format!("{parsed} [{}]", hex(&b))
        });
        line("controls", r);
        let r = self.ask(proto::MIC_LEVEL, &[]).map(|b| {
            let level = proto::mic_level(&b).map_or("unreadable".into(), |l| l.to_string());
            format!("{level} [{}]", hex(&b))
        });
        line("mic level", r);
        out
    }
}

fn hex(data: &[u8]) -> String {
    data.iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// A mixer that answers each command with the next scripted body, under `skew` added to the
    /// request's index.
    #[derive(Default)]
    struct Mixer {
        sent: Vec<(u8, Vec<u8>)>,
        bodies: VecDeque<Vec<u8>>,
        skew: u16,
        owed: Option<Vec<u8>>,
        silent: bool,
    }

    impl Link for &mut Mixer {
        fn out(&mut self, request: u8, data: &[u8]) -> Result<(), String> {
            self.sent.push((request, data.to_vec()));
            if request == RESET {
                self.owed = Some(vec![0; 16]);
            } else {
                let command = u32::from_le_bytes(data[..4].try_into().unwrap());
                let index = u16::from_le_bytes([data[6], data[7]]);
                let body = if command == proto::RESET_INDEX {
                    self.skew = 0;
                    Vec::new()
                } else {
                    self.bodies.pop_front().unwrap_or_default()
                };
                self.owed = Some(proto::request(
                    command,
                    index.wrapping_add(self.skew),
                    &body,
                ));
            }
            Ok(())
        }
        fn input(&mut self, request: u8, _: usize) -> Result<Vec<u8>, String> {
            if request == ACTIVATE {
                return Ok(vec![0; 24]);
            }
            self.owed.take().ok_or("nothing to read".into())
        }
        fn wait(&mut self) -> bool {
            !self.silent && self.owed.is_some()
        }
    }

    fn commands(m: &Mixer) -> Vec<(u32, u16)> {
        m.sent
            .iter()
            .filter(|s| s.0 == COMMAND)
            .map(|s| {
                (
                    u32::from_le_bytes(s.1[..4].try_into().unwrap()),
                    u16::from_le_bytes([s.1[6], s.1[7]]),
                )
            })
            .collect()
    }

    #[test]
    fn start_activates_then_resets_and_only_reads_follow() {
        let mut m = Mixer::default();
        m.bodies.push_back(vec![0; 24]);
        m.bodies.push_back(b"S210300123ABC\0".to_vec());
        m.bodies
            .push_back(vec![0x10, 0, 0, 0, 0, 0, 0, 0, 255, 0, 0, 0]);
        m.bodies.push_back(vec![0x34, 0x12]);
        let lines = Session::start(&mut m).unwrap().describe();
        assert_eq!(m.sent[0], (RESET, vec![]));
        assert_eq!(
            commands(&m),
            [
                (proto::FIRMWARE, 1),
                (proto::SERIAL, 2),
                (proto::INPUTS, 3),
                (proto::MIC_LEVEL, 4),
            ]
        );
        assert!(lines[0].starts_with("firmware: 0.0.0 build 0"));
        assert_eq!(lines[1], "serial: read, 13 characters in a 14 byte reply");
        assert!(!lines.join("\n").contains("S2103"));
        assert!(lines[2].contains("faders [255, 0, 0, 0]"));
        assert!(lines[2].contains("held [\"Fader 1 mute\"]"));
        assert!(lines[3].starts_with("mic level: 4660 "));
    }

    #[test]
    fn an_out_of_step_reply_restarts_the_numbering_once() {
        let mut m = Mixer {
            skew: 5,
            ..Mixer::default()
        };
        m.bodies.push_back(vec![9]);
        m.bodies.push_back(vec![0x34, 0x12]);
        let mut s = Session::start(&mut m).unwrap();
        assert_eq!(s.ask(proto::MIC_LEVEL, &[]), Ok(vec![0x34, 0x12]));
        assert_eq!(
            commands(&m),
            [
                (proto::MIC_LEVEL, 1),
                (proto::RESET_INDEX, 0),
                (proto::MIC_LEVEL, 1),
            ]
        );
    }

    #[test]
    fn a_silent_mixer_is_an_error() {
        let mut m = Mixer {
            silent: true,
            ..Mixer::default()
        };
        assert!(matches!(Session::start(&mut m), Err(Fault::NoReply)));
    }
}
