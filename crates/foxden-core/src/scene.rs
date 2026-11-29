use crate::{Color, Device, DeviceKind, Inputs, Spot};

const CELLS: usize = 64;

/// Every LED on the canvas, flat, with what effects may ask about it.
#[derive(Clone, Debug, Default)]
pub struct Leds {
    pub pos: Vec<(f32, f32)>,
    /// Index into `devices`.
    pub device: Vec<u32>,
    /// Index of the LED within its device.
    pub index: Vec<u32>,
    pub kind: Vec<DeviceKind>,
    pub spot: Vec<Spot>,
    /// Each device's id and its first LED.
    pub devices: Vec<(String, usize)>,
    /// LED indices by canvas cell, `CELLS` x `CELLS`.
    grid: Vec<Vec<u32>>,
    /// Lowest LED y in each of `CELLS` columns, or 1 where there is none.
    floor: Vec<f32>,
}

fn cell(v: f32) -> usize {
    ((v.clamp(0.0, 0.9999)) * CELLS as f32) as usize
}

impl Leds {
    pub fn build<'a>(devices: impl Iterator<Item = (&'a Device, &'a [Spot])>) -> Self {
        let mut leds = Leds {
            grid: vec![Vec::new(); CELLS * CELLS],
            floor: vec![-1.0; CELLS],
            ..Leds::default()
        };
        for (d, (device, spots)) in devices.enumerate() {
            leds.devices.push((device.id.clone(), leds.pos.len()));
            for (i, (x, y)) in device.canvas_positions().enumerate() {
                let n = leds.pos.len() as u32;
                leds.grid[cell(y) * CELLS + cell(x)].push(n);
                let col = &mut leds.floor[cell(x)];
                *col = col.max(y);
                leds.pos.push((x, y));
                leds.device.push(d as u32);
                leds.index.push(i as u32);
                leds.kind.push(device.kind);
                leds.spot.push(spots.get(i).cloned().unwrap_or(Spot::None));
            }
        }
        // Columns between LEDs rest on their neighbours.
        let found = leds.floor.clone();
        for (c, f) in leds.floor.iter_mut().enumerate() {
            if *f < 0.0 {
                let near = (1..=4).find_map(|k| {
                    let side = |i: Option<usize>| i.and_then(|i| found.get(i)).copied().filter(|v| *v >= 0.0);
                    side(c.checked_sub(k)).or(side(Some(c + k)))
                });
                *f = near.unwrap_or(1.0);
            }
        }
        leds
    }

    pub fn len(&self) -> usize {
        self.pos.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pos.is_empty()
    }

    /// The LEDs of device `d`.
    pub fn range(&self, d: usize) -> std::ops::Range<usize> {
        let start = self.devices.get(d).map_or(self.len(), |x| x.1);
        let end = self.devices.get(d + 1).map_or(self.len(), |x| x.1);
        start..end
    }

    /// The y of the lowest LED under `x`, where settling things come to rest.
    pub fn floor(&self, x: f32) -> f32 {
        self.floor[cell(x)]
    }

    /// LEDs within `r` of `x`, `y`.
    pub fn near(&self, x: f32, y: f32, r: f32, mut f: impl FnMut(usize, f32)) {
        let span = (r * CELLS as f32).ceil() as isize;
        let (cx, cy) = (cell(x) as isize, cell(y) as isize);
        for gy in (cy - span).max(0)..=(cy + span).min(CELLS as isize - 1) {
            for gx in (cx - span).max(0)..=(cx + span).min(CELLS as isize - 1) {
                for &i in &self.grid[gy as usize * CELLS + gx as usize] {
                    let (px, py) = self.pos[i as usize];
                    let d = (px - x).hypot(py - y);
                    if d <= r {
                        f(i as usize, d);
                    }
                }
            }
        }
    }

    /// The LED nearest `x`, `y`, if one is within `r`.
    pub fn nearest(&self, x: f32, y: f32, r: f32) -> Option<usize> {
        let mut best: Option<(usize, f32)> = None;
        self.near(x, y, r, |i, d| {
            if best.is_none_or(|b| d < b.1) {
                best = Some((i, d));
            }
        });
        best.map(|b| b.0)
    }
}

/// What a pass over the canvas can see.
pub struct Pass<'a> {
    pub leds: &'a Leds,
    /// The LEDs this pass draws, as indices into `leds`.
    pub covered: &'a [usize],
    pub t: f32,
    pub dt: f32,
    pub inputs: &'a Inputs,
}

/// Memory a layer or effect keeps from frame to frame.
#[derive(Default)]
pub struct Scratch {
    pub colors: Vec<Color>,
    pub floats: Vec<f32>,
    pub any: Option<Box<dyn std::any::Any + Send>>,
}

impl Scratch {
    /// The boxed state of type `T`, made new when missing or of another type.
    pub fn get<T: Default + Send + 'static>(&mut self) -> &mut T {
        if !self.any.as_ref().is_some_and(|a| a.is::<T>()) {
            self.any = Some(Box::new(T::default()));
        }
        self.any
            .as_mut()
            .and_then(|a| a.downcast_mut::<T>())
            .expect("just set")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn near_and_floor() {
        let a = Device::grid("a", "A", DeviceKind::Strip, [0.0, 0.0, 0.5, 0.2], 4, 1);
        let b = Device::grid("b", "B", DeviceKind::Strip, [0.5, 0.5, 0.5, 0.2], 4, 1);
        let leds = Leds::build([(&a, &[][..]), (&b, &[][..])].into_iter());
        assert_eq!(leds.len(), 8);
        assert_eq!(leds.range(1), 4..8);
        assert!((leds.floor(0.1) - 0.1).abs() < 1e-4);
        assert!((leds.floor(0.9) - 0.6).abs() < 1e-4);
        assert_eq!(leds.nearest(0.07, 0.1, 0.05), Some(0));
        assert_eq!(leds.nearest(0.3, 0.9, 0.05), None);
    }
}
