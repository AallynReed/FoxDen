//! Top-level collections of a HID report descriptor, with the report lengths Windows gives for them.

/// One top-level collection and the reports declared inside it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Collection {
    pub usage_page: u16,
    pub usage: u16,
    input: Vec<Report>,
    output: Vec<Report>,
    feature: Vec<Report>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Report {
    id: u8,
    bits: u32,
}

impl Report {
    /// In bytes, with the report id byte that is always there.
    fn len(&self) -> usize {
        self.bits.div_ceil(8) as usize + 1
    }
}

fn longest(reports: &[Report]) -> u16 {
    let len = reports.iter().map(Report::len).max().unwrap_or(0);
    len.min(u16::MAX as usize) as u16
}

fn length(reports: &[Report], id: u8) -> Option<usize> {
    reports.iter().find(|r| r.id == id).map(Report::len)
}

impl Collection {
    /// The longest input report with its id byte, 0 without one.
    pub fn input_len(&self) -> u16 {
        longest(&self.input)
    }

    pub fn output_len(&self) -> u16 {
        longest(&self.output)
    }

    pub fn feature_len(&self) -> u16 {
        longest(&self.feature)
    }

    pub fn has_input(&self, id: u8) -> bool {
        length(&self.input, id).is_some()
    }

    /// The length of output report `id` with its id byte.
    pub fn output_len_of(&self, id: u8) -> Option<usize> {
        length(&self.output, id)
    }

    pub fn feature_len_of(&self, id: u8) -> Option<usize> {
        length(&self.feature, id)
    }

    /// Reports start with an id byte on the wire.
    pub fn numbered(&self) -> bool {
        [&self.input, &self.output, &self.feature]
            .into_iter()
            .flatten()
            .any(|r| r.id != 0)
    }
}

#[derive(Clone, Copy, Default)]
struct Globals {
    page: u16,
    size: u32,
    count: u32,
    id: u8,
}

/// The top-level collections in the order the descriptor declares them, up to the first item cut short.
pub fn collections(descriptor: &[u8]) -> Vec<Collection> {
    let mut found: Vec<Collection> = Vec::new();
    let mut now = Globals::default();
    let mut saved = Vec::new();
    let mut usage: Option<(Option<u16>, u16)> = None;
    let mut depth = 0u32;
    let mut rest = descriptor;
    while let Some((&key, tail)) = rest.split_first() {
        if key == 0xFE {
            let Some(next) = tail.first().and_then(|&n| tail.get(2 + n as usize..)) else {
                break;
            };
            rest = next;
            continue;
        }
        let len = [0, 1, 2, 4][(key & 3) as usize];
        let Some((data, next)) = tail.split_at_checked(len) else {
            break;
        };
        rest = next;
        let value = data
            .iter()
            .rev()
            .fold(0u32, |v, &b| (v << 8) | u32::from(b));
        match key & 0xFC {
            0x04 => now.page = value as u16,
            0x74 => now.size = value,
            0x84 => now.id = value as u8,
            0x94 => now.count = value,
            0xA4 => saved.push(now),
            0xB4 => now = saved.pop().unwrap_or(now),
            // A four-byte usage carries its own page.
            0x08 if usage.is_none() => {
                usage = Some(((len == 4).then_some((value >> 16) as u16), value as u16));
            }
            0xA0 => {
                if depth == 0 {
                    let (page, usage) = usage.unwrap_or_default();
                    found.push(Collection {
                        usage_page: page.unwrap_or(now.page),
                        usage,
                        ..Collection::default()
                    });
                }
                depth += 1;
                usage = None;
            }
            0xC0 => {
                depth = depth.saturating_sub(1);
                usage = None;
            }
            kind @ (0x80 | 0x90 | 0xB0) => {
                usage = None;
                let Some(top) = found.last_mut().filter(|_| depth > 0) else {
                    continue;
                };
                let reports = match kind {
                    0x80 => &mut top.input,
                    0x90 => &mut top.output,
                    _ => &mut top.feature,
                };
                let bits = now.size.saturating_mul(now.count);
                match reports.iter_mut().find(|r| r.id == now.id) {
                    Some(r) => r.bits = r.bits.saturating_add(bits),
                    None => reports.push(Report { id: now.id, bits }),
                }
            }
            _ => {}
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A mouse with a nested collection, then a vendor collection, then keys, on numbered reports.
    const RECEIVER: &[u8] = &[
        0x05, 0x01, 0x09, 0x02, 0xA1, 0x01, 0x85, 0x02, 0x09, 0x01, 0xA1, 0x00, 0x05, 0x09, 0x19,
        0x01, 0x29, 0x10, 0x15, 0x00, 0x25, 0x01, 0x95, 0x10, 0x75, 0x01, 0x81, 0x02, 0x05, 0x01,
        0x16, 0x01, 0x80, 0x26, 0xFF, 0x7F, 0x75, 0x10, 0x95, 0x02, 0x09, 0x30, 0x09, 0x31, 0x81,
        0x06, 0xC0, 0xC0, // mouse: 16 buttons, two 16-bit axes
        0x06, 0x00, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x10, 0x75, 0x08, 0x95, 0x06, 0x15, 0x00,
        0x26, 0xFF, 0x00, 0x09, 0x01, 0x81, 0x00, 0x09, 0x01, 0x91, 0x00,
        0xC0, // 6 bytes each way
        0x06, 0x00, 0xFF, 0x09, 0x02, 0xA1, 0x01, 0x85, 0x11, 0x95, 0x13, 0x09, 0x02, 0x81, 0x00,
        0x09, 0x02, 0x91, 0x00, 0x85, 0x12, 0x95, 0x3F, 0x09, 0x02, 0xB1, 0x00, 0xC0,
    ];

    #[test]
    fn only_top_level_collections_are_listed() {
        let all = collections(RECEIVER);
        let usages: Vec<_> = all.iter().map(|c| (c.usage_page, c.usage)).collect();
        assert_eq!(usages, [(1, 2), (0xFF00, 1), (0xFF00, 2)]);
        let lens: Vec<_> = all
            .iter()
            .map(|c| (c.input_len(), c.output_len(), c.feature_len()))
            .collect();
        assert_eq!(lens, [(7, 0, 0), (7, 7, 0), (20, 20, 64)]);
    }

    #[test]
    fn a_collection_only_has_its_own_reports() {
        let all = collections(RECEIVER);
        assert!(all[1].has_input(0x10) && !all[1].has_input(0x11));
        assert_eq!(all[2].output_len_of(0x11), Some(20));
        assert_eq!(all[2].output_len_of(0x10), None);
        assert_eq!(all[2].feature_len_of(0x12), Some(64));
        assert!(all.iter().all(Collection::numbered));
    }

    #[test]
    fn reports_without_ids_still_count_the_id_byte() {
        let d = [
            0x06, 0x60, 0xFF, 0x09, 0x61, 0xA1, 0x01, 0x09, 0x62, 0x75, 0x08, 0x95, 0x20, 0x81,
            0x02, 0x09, 0x63, 0x91, 0x02, 0xC0,
        ];
        let [c] = &collections(&d)[..] else {
            panic!("one collection");
        };
        assert_eq!((c.usage_page, c.usage), (0xFF60, 0x61));
        assert_eq!(
            (c.input_len(), c.output_len(), c.feature_len()),
            (33, 33, 0)
        );
        assert!(!c.numbered());
        assert_eq!(c.output_len_of(0), Some(33));
    }

    #[test]
    fn long_usages_pushed_state_and_cut_off_items() {
        let d = [
            0x0B, 0x01, 0x00, 0x59, 0x00, 0xA1, 0x01, // usage 0059:0001 in one item
            0x75, 0x08, 0x95, 0x02, 0xA4, 0x95, 0x09, 0xB4, 0xB1, 0x02, // back to 2 bytes
            0xC0, 0x26, 0xFF,
        ];
        let all = collections(&d);
        assert_eq!(all.len(), 1);
        assert_eq!((all[0].usage_page, all[0].usage), (0x59, 1));
        assert_eq!(all[0].feature_len(), 3);
        assert!(collections(&[]).is_empty());
    }
}
