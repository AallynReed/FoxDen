//! The mixer's command channel: a 16 byte header, then the body, both ways.

pub const VID: u16 = 0x1220;
pub const HEADER: usize = 16;
/// The longest reply the mixer sends.
pub const REPLY_MAX: usize = 1040;

pub const RESET_INDEX: u32 = 0;
pub const INPUTS: u32 = 0x800 << 12;
pub const MIC_LEVEL: u32 = 0x80C << 12;
pub const FIRMWARE: u32 = 0x80F << 12;
pub const SERIAL: u32 = 0x80F << 12 | 1;

pub fn model(pid: u16) -> Option<&'static str> {
    match pid {
        0x8FE0 => Some("TC-Helicon GoXLR"),
        0x8FE4 => Some("TC-Helicon GoXLR Mini"),
        _ => None,
    }
}

/// Bit numbers of the buttons in `Inputs::pressed`. The Mini has the mutes and Bleep only.
pub const BUTTONS: [(u8, &str); 24] = [
    (0, "Effect 1"),
    (5, "Effect 2"),
    (10, "Effect 3"),
    (15, "Effect 4"),
    (1, "Effect 5"),
    (6, "Effect 6"),
    (2, "Sampler A"),
    (7, "Sampler B"),
    (12, "Sampler C"),
    (3, "Sampler top left"),
    (8, "Sampler top right"),
    (17, "Sampler bottom left"),
    (13, "Sampler bottom right"),
    (18, "Sampler clear"),
    (4, "Fader 1 mute"),
    (9, "Fader 2 mute"),
    (14, "Fader 3 mute"),
    (19, "Fader 4 mute"),
    (11, "Robot"),
    (16, "Hard tune"),
    (20, "Megaphone"),
    (21, "FX"),
    (22, "Bleep"),
    (23, "Mic mute"),
];

pub fn request(command: u32, index: u16, body: &[u8]) -> Vec<u8> {
    let mut p = vec![0u8; HEADER];
    p[..4].copy_from_slice(&command.to_le_bytes());
    p[4..6].copy_from_slice(&(body.len() as u16).to_le_bytes());
    p[6..8].copy_from_slice(&index.to_le_bytes());
    p.extend_from_slice(body);
    p
}

#[derive(Debug, PartialEq)]
pub enum Bad {
    Short(usize),
    /// The reply answers another request: some other program is talking to the mixer.
    Index(u16),
}

/// The body of the reply to request number `index`.
pub fn body(reply: &[u8], index: u16) -> Result<&[u8], Bad> {
    if reply.len() < HEADER {
        return Err(Bad::Short(reply.len()));
    }
    let got = u16::from_le_bytes([reply[6], reply[7]]);
    if got != index {
        return Err(Bad::Index(got));
    }
    Ok(&reply[HEADER..])
}

fn u32le(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Firmware {
    pub version: (u32, u32, u32),
    pub build: u32,
    pub fpga: u32,
    pub dice: (u32, u32, u32),
    pub dice_build: u32,
}

pub fn firmware(b: &[u8]) -> Option<Firmware> {
    let packed = u32le(b, 0)?;
    let dice = u32le(b, 20)?;
    Some(Firmware {
        version: (packed >> 12, packed >> 8 & 0xF, packed & 0xFF),
        build: u32le(b, 4)?,
        fpga: u32le(b, 12)?,
        dice: (dice >> 20 & 0xF, dice >> 12 & 0xFF, dice & 0xFFF),
        dice_build: u32le(b, 16)?,
    })
}

/// What the controls read right now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inputs {
    pub pressed: u32,
    /// Pitch, gender, reverb and echo.
    pub encoders: [i8; 4],
    pub faders: [u8; 4],
}

impl Inputs {
    pub fn held(&self) -> Vec<&'static str> {
        BUTTONS
            .iter()
            .filter(|b| self.pressed & 1 << b.0 != 0)
            .map(|b| b.1)
            .collect()
    }
}

pub fn inputs(b: &[u8]) -> Option<Inputs> {
    let knobs = b.get(4..8)?;
    Some(Inputs {
        pressed: u32le(b, 0)?,
        encoders: [
            knobs[0] as i8,
            knobs[1] as i8,
            knobs[2] as i8,
            knobs[3] as i8,
        ],
        faders: b.get(8..12)?.try_into().ok()?,
    })
}

pub fn mic_level(b: &[u8]) -> Option<u16> {
    Some(u16::from_le_bytes([*b.first()?, *b.get(1)?]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_carry_command_length_and_index() {
        assert_eq!(
            request(FIRMWARE, 3, &[]),
            [0, 0xF0, 0x80, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0]
        );
        let p = request(SERIAL, 0x0102, &[9, 8]);
        assert_eq!(p[..8], [1, 0xF0, 0x80, 0, 2, 0, 2, 1]);
        assert_eq!(p[16..], [9, 8]);
        assert_eq!(request(INPUTS, 1, &[])[..4], [0, 0, 0x80, 0]);
        assert_eq!(request(MIC_LEVEL, 1, &[])[..4], [0, 0xC0, 0x80, 0]);
    }

    #[test]
    fn replies_are_matched_by_index() {
        let mut r = request(INPUTS, 7, &[1, 2, 3]);
        assert_eq!(body(&r, 7), Ok(&[1u8, 2, 3][..]));
        assert_eq!(body(&r, 8), Err(Bad::Index(7)));
        r.truncate(15);
        assert_eq!(body(&r, 7), Err(Bad::Short(15)));
    }

    #[test]
    fn firmware_versions_unpack() {
        let mut b = Vec::new();
        for v in [0x0001_3407u32, 107, 0, 3, 291, 0x0020_1017] {
            b.extend(v.to_le_bytes());
        }
        assert_eq!(
            firmware(&b),
            Some(Firmware {
                version: (0x13, 4, 7),
                build: 107,
                fpga: 3,
                dice: (2, 1, 0x17),
                dice_build: 291,
            })
        );
        assert_eq!(firmware(&b[..23]), None);
    }

    #[test]
    fn inputs_unpack() {
        let b = [0x10, 0x00, 0x80, 0x00, 0xFE, 3, 0, 24, 255, 128, 0, 7];
        let i = inputs(&b).unwrap();
        assert_eq!(i.held(), ["Fader 1 mute", "Mic mute"]);
        assert_eq!(i.encoders, [-2, 3, 0, 24]);
        assert_eq!(i.faders, [255, 128, 0, 7]);
        assert_eq!(inputs(&b[..11]), None);
        assert_eq!(mic_level(&[0x34, 0x12]), Some(0x1234));
        assert_eq!(mic_level(&[1]), None);
    }

    #[test]
    fn every_button_has_its_own_bit() {
        let mut bits: Vec<u8> = BUTTONS.iter().map(|b| b.0).collect();
        bits.sort();
        assert_eq!(bits, (0..24).collect::<Vec<u8>>());
    }
}
