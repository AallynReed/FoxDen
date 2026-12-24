//! Drives a keyboard-like device the kernel makes up, to check that Linux lists collections, pads
//! reports and sorts input the way the drivers know it from Windows. Needs root and `/dev/uhid`:
//! `cargo test -p foxden-hid --test uhid -- --ignored`
#![cfg(target_os = "linux")]

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use foxden_hid::Dev;

const VID: u16 = 0xF0F0;
const PID: u16 = 0x0001;
const WAIT: Duration = Duration::from_secs(3);

const DESTROY: u32 = 1;
const OUTPUT: u32 = 6;
const GET_REPORT: u32 = 9;
const GET_REPORT_REPLY: u32 = 10;
const CREATE: u32 = 11;
const INPUT: u32 = 12;
const SET_REPORT: u32 = 13;
const SET_REPORT_REPLY: u32 = 14;

/// Consumer keys on report 1, then a vendor collection with 8 bytes each way on report 2 and a
/// 16-byte feature report 3.
const DESCRIPTOR: &[u8] = &[
    0x05, 0x0C, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x01, 0x15, 0x00, 0x26, 0xFF, 0x03, 0x19, 0x00, 0x2A,
    0xFF, 0x03, 0x75, 0x10, 0x95, 0x01, 0x81, 0x00, 0xC0, //
    0x06, 0x00, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x02, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08,
    0x95, 0x08, 0x09, 0x02, 0x81, 0x02, 0x09, 0x03, 0x91, 0x02, 0x85, 0x03, 0x95, 0x10, 0x09, 0x04,
    0xB1, 0x02, 0xC0,
];

/// What the made-up device was sent: the event and the report.
type Sent = (u32, Vec<u8>);

struct Fake {
    uhid: File,
    sent: Receiver<Sent>,
}

fn event(kind: u32, body: &[&[u8]]) -> Vec<u8> {
    [&kind.to_ne_bytes()[..], &body.concat()].concat()
}

fn text(s: &str, len: usize) -> Vec<u8> {
    let mut b = s.as_bytes().to_vec();
    b.resize(len, 0);
    b
}

impl Fake {
    fn new() -> Fake {
        let mut uhid = OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/uhid")
            .expect("/dev/uhid, as root");
        let mut descriptor = DESCRIPTOR.to_vec();
        descriptor.resize(4096, 0);
        let create = event(
            CREATE,
            &[
                &text("FoxDen test keyboard", 128),
                &text("", 64),
                &text("SERIAL1", 64),
                &(DESCRIPTOR.len() as u16).to_ne_bytes(),
                &3u16.to_ne_bytes(),
                &u32::from(VID).to_ne_bytes(),
                &u32::from(PID).to_ne_bytes(),
                &0u32.to_ne_bytes(),
                &0u32.to_ne_bytes(),
                &descriptor,
            ],
        );
        uhid.write_all(&create).unwrap();
        let (tx, sent) = channel();
        let mut events = uhid.try_clone().unwrap();
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 8192];
            while let Ok(n) = events.read(&mut buf) {
                if n < 4 {
                    break;
                }
                let kind = u32::from_ne_bytes(buf[..4].try_into().unwrap());
                let body = &buf[4..];
                let id = &body[..4];
                match kind {
                    OUTPUT => {
                        let len = u16::from_ne_bytes([body[4096], body[4097]]) as usize;
                        let _ = tx.send((kind, body[..len].to_vec()));
                    }
                    SET_REPORT => {
                        let len = u16::from_ne_bytes([body[6], body[7]]) as usize;
                        let _ = tx.send((kind, body[8..8 + len].to_vec()));
                        let reply = event(SET_REPORT_REPLY, &[id, &[0, 0]]);
                        events.write_all(&reply).unwrap();
                    }
                    GET_REPORT => {
                        let report = [&[body[4]][..], &[7; 16]].concat();
                        let len = (report.len() as u16).to_ne_bytes();
                        let reply = event(GET_REPORT_REPLY, &[id, &[0, 0], &len, &report]);
                        events.write_all(&reply).unwrap();
                    }
                    _ => {}
                }
            }
        });
        Fake { uhid, sent }
    }

    fn input(&mut self, report: &[u8]) {
        let len = (report.len() as u16).to_ne_bytes();
        self.uhid.write_all(&event(INPUT, &[&len, report])).unwrap();
    }

    fn got(&self) -> Sent {
        self.sent.recv_timeout(WAIT).expect("a report")
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = self.uhid.write_all(&event(DESTROY, &[]));
    }
}

fn listed(api: &mut Option<hidapi::HidApi>) -> Vec<Dev> {
    let end = std::time::Instant::now() + WAIT;
    loop {
        *api = foxden_hid::hid_api(|c| (c.vid, c.pid) == (VID, PID));
        let found = foxden_hid::device_list(api.as_ref().unwrap());
        if !found.is_empty() || std::time::Instant::now() > end {
            return found;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
#[ignore = "needs root and /dev/uhid"]
fn a_device_behaves_as_on_windows() {
    let mut fake = Fake::new();
    let mut api = None;
    let found = listed(&mut api);
    let api = api.unwrap();
    let usages: Vec<_> = found.iter().map(|d| (d.usage_page(), d.usage())).collect();
    assert_eq!(usages, [(0x0C, 1), (0xFF00, 1)]);
    let vendor = &found[1];
    assert_eq!(vendor.serial_number(), Some("SERIAL1"));
    assert_eq!(vendor.product_string(), Some("FoxDen test keyboard"));
    assert!(vendor.path().to_str().unwrap().ends_with("&col02"));

    let hid = vendor.open_device(&api).unwrap();
    hid.write(&[2, 0xAA]).unwrap();
    assert_eq!(fake.got(), (OUTPUT, vec![2, 0xAA, 0, 0, 0, 0, 0, 0, 0]));

    hid.send_feature_report(&[3, 0xBB]).unwrap();
    let (kind, report) = fake.got();
    assert_eq!((kind, report.len()), (SET_REPORT, 17));
    assert_eq!(report[..3], [3, 0xBB, 0]);

    let mut buf = [3u8; 17];
    assert_eq!(hid.get_feature_report(&mut buf).unwrap(), 17);
    assert_eq!(buf[..3], [3, 7, 7]);

    let keys = found[0].open_device(&api).unwrap();
    fake.input(&[1, 0xE9, 0]);
    fake.input(&[2, 1, 2, 3, 4, 5, 6, 7, 8]);
    let mut buf = [0u8; 64];
    let n = hid.read_timeout(&mut buf, 1000).unwrap();
    assert_eq!(buf[..n], [2, 1, 2, 3, 4, 5, 6, 7, 8]);
    assert_eq!(hid.read_timeout(&mut buf, 50).unwrap(), 0);
    let n = keys.read_timeout(&mut buf, 1000).unwrap();
    assert_eq!(buf[..n], [1, 0xE9, 0]);
    assert_eq!(keys.read_timeout(&mut buf, 50).unwrap(), 0);

    drop(fake);
    std::thread::sleep(Duration::from_millis(200));
    let gone = hid.write(&[2, 0xAA]).unwrap_err().to_string();
    assert!(foxden_core::recover::unplugged(&gone), "{gone}");
    assert!(vendor.open_device(&api).is_err());
}
