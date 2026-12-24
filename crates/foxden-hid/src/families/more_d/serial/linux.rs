// SPDX-License-Identifier: GPL-2.0-or-later

use std::io::{ErrorKind, Read, Write};
use std::time::{Duration, Instant};

pub use foxden_core::tty::{Port, usb_ports};
use serialport::{ClearBuffer, SerialPort, StopBits, TTYPort};

use super::super::common::Io;

/// The longest gap inside one read.
const GAP: Duration = Duration::from_millis(50);

/// An open serial port.
pub struct Serial(TTYPort);

impl Serial {
    /// 8 data bits, no parity, no flow control, DTR and RTS off.
    pub fn open(port: &str, baud: u32, two_stop_bits: bool) -> Result<Serial, String> {
        let stop = if two_stop_bits {
            StopBits::Two
        } else {
            StopBits::One
        };
        let mut tty = serialport::new(port, baud)
            .stop_bits(stop)
            .dtr_on_open(false)
            .open_native()
            .map_err(|e| format!("{port} would not open: {e}"))?;
        tty.write_request_to_send(false)
            .map_err(|e| format!("{port}: {e}"))?;
        Ok(Serial(tty))
    }

    pub fn set_dtr(&mut self, on: bool) {
        let _ = self.0.write_data_terminal_ready(on);
    }

    /// Repeats `step` until `len` bytes moved, nothing moved for a while or the time for `len` is up.
    fn run(
        &mut self,
        len: usize,
        mut step: impl FnMut(&mut TTYPort, usize) -> std::io::Result<usize>,
    ) -> Result<usize, String> {
        let end = Instant::now() + GAP + Duration::from_millis(10 * len as u64);
        let mut done = 0;
        while done < len {
            let left = end.saturating_duration_since(Instant::now());
            let wait = if done > 0 { left.min(GAP) } else { left };
            self.0.set_timeout(wait).map_err(|e| e.to_string())?;
            match step(&mut self.0, done) {
                Ok(0) => break,
                Ok(n) => done += n,
                Err(e) if e.kind() == ErrorKind::TimedOut => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(e.to_string()),
            }
        }
        Ok(done)
    }
}

impl Io for Serial {
    fn write(&mut self, data: &[u8]) -> Result<usize, String> {
        self.run(data.len(), |tty, at| tty.write(&data[at..]))
            .map_err(|e| format!("serial write failed: {e}"))
    }
    fn read(&mut self, buf: &mut [u8], _timeout_ms: i32) -> Result<usize, String> {
        self.run(buf.len(), |tty, at| tty.read(&mut buf[at..]))
            .map_err(|e| format!("serial read failed: {e}"))
    }
    fn flush(&mut self, rx: bool, tx: bool) {
        let what = match (rx, tx) {
            (true, true) => ClearBuffer::All,
            (true, false) => ClearBuffer::Input,
            (false, true) => ClearBuffer::Output,
            (false, false) => return,
        };
        let _ = self.0.clear(what);
    }
}

/// The SMBIOS baseboard manufacturer.
pub fn board_manufacturer() -> String {
    foxden_core::dmi::board_vendor().unwrap_or_default()
}
