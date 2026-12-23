//! Small CH552 key and knob pads with their stock firmware. The pad keeps what is put on it; its
//! own program has no way to read it back.

pub mod proto;

use foxden_battery::hid::{Coll, Dev, enumerate};

pub use proto::{Action, Control, Layout, Media, MouseButton, Turn, Wheel};

pub const VID: u16 = 0x1189;
pub const PID: u16 = 0x8890;

/// Other pads share the USB id but not the messages, so the serial decides.
fn layout(c: &Coll) -> Option<Layout> {
    ((c.vid, c.pid) == (VID, PID) && (c.page, c.usage) == (0x0001, 0x0000) && c.out_len as usize == proto::REPORT + 1)
        .then(|| Layout::from_serial(&c.serial))
        .flatten()
}

#[derive(Clone, Debug)]
pub struct Pad {
    /// The serial. Pads of one model share it.
    pub id: String,
    pub layout: Layout,
    coll: Coll,
}

pub fn find() -> Vec<Pad> {
    enumerate().into_iter().filter_map(|coll| Some(Pad { layout: layout(&coll)?, id: coll.serial.clone(), coll })).collect()
}

impl Pad {
    /// Replaces what `control` does, for good.
    pub fn bind(&self, control: Control, action: &Action) -> Result<(), String> {
        let report = proto::bind(self.layout, control, action)?;
        let dev = Dev::open(&self.coll).ok_or("The pad could not be opened.")?;
        let mut buf = [0; proto::REPORT + 1];
        // Its own program opens with an empty report.
        let opened = dev.write(&buf);
        buf[1..].copy_from_slice(&report);
        if opened && dev.write(&buf) { Ok(()) } else { Err("The pad didn't take the change. Plug it in again and retry.".into()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_settings_collection_of_a_known_pad_is_used() {
        let c = Coll { vid: VID, pid: PID, page: 1, usage: 0, out_len: 65, serial: "key061".into(), ..Default::default() };
        assert_eq!(layout(&c), Some(Layout { keys: 6, knobs: 1 }));
        assert_eq!(layout(&Coll { usage: 6, out_len: 2, ..c.clone() }), None);
        assert_eq!(layout(&Coll { serial: String::new(), ..c.clone() }), None);
        assert_eq!(layout(&Coll { pid: 0x8840, ..c }), None);
    }
}
