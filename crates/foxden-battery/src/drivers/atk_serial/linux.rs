use std::io::{ErrorKind, Read, Write};
use std::time::Duration;

use serialport::{SerialPort, TTYPort};

use super::{MODELS, Model, VID};

/// Port names of the supported headsets.
pub fn ports() -> Vec<(String, Model)> {
    foxden_core::tty::usb_ports()
        .into_iter()
        .filter(|p| p.vid == VID)
        .filter_map(|p| Some((p.name, *MODELS.iter().find(|m| m.0 == p.pid)?)))
        .collect()
}

pub struct Port(TTYPort);

impl Port {
    /// Fails while another program holds the port.
    pub fn open(name: &str) -> Option<Self> {
        let mut port = serialport::new(name, 9600)
            .timeout(Duration::from_millis(300))
            .dtr_on_open(true)
            .open_native()
            .ok()?;
        port.write_request_to_send(true).ok()?;
        port.clear(serialport::ClearBuffer::All).ok()?;
        Some(Port(port))
    }

    pub fn write(&mut self, data: &[u8]) -> bool {
        self.0.write_all(data).is_ok()
    }

    /// Bytes read, 0 when none came in time.
    pub fn read(&mut self, buf: &mut [u8]) -> Option<usize> {
        match self.0.read(buf) {
            Ok(n) => Some(n),
            Err(e) if e.kind() == ErrorKind::TimedOut => Some(0),
            Err(_) => None,
        }
    }
}
