use crate::{Color, Particles, Pass, Scratch};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Snow,
    Rain,
    Embers,
    Fireflies,
    Meteors,
    Bubbles,
}

/// The particles' colour and coverage at each LED of `pass`.
pub fn draw(
    _style: Style,
    _p: &Particles,
    _scratch: &mut Scratch,
    pass: &Pass,
    out: &mut Vec<(Color, f32)>,
) {
    out.extend(pass.covered.iter().map(|_| (Color::BLACK, 0.0)));
}
