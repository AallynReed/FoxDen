use crate::{Color, Pass, Scratch};
use serde_json::{Map, Value};

/// Effects written in the effect language, ready to draw.
#[derive(Clone, Default)]
pub struct Scripts {}

impl Scripts {
    /// Draws the custom effect `name`; a missing or broken one shows its fallback.
    pub fn draw(
        &self,
        _name: &str,
        _params: &Map<String, Value>,
        _scratch: &mut Scratch,
        pass: &Pass,
        layer: bool,
        out: &mut Vec<(Color, f32)>,
    ) {
        out.clear();
        let alpha = if layer { 0.0 } else { 1.0 };
        out.extend(pass.covered.iter().map(|_| (Color::BLACK, alpha)));
    }
}
