//! The desktop's fonts, and letters for the battery icons.

use std::sync::OnceLock;

use ab_glyph::{Font, FontVec, PxScale, ScaleFont, VariableFont, point};
use fontique::{
    Attributes, Collection, CollectionOptions, FontStyle, FontWeight, FontWidth, GenericFamily, QueryFamily,
    QueryStatus, SourceCache,
};

use crate::battery_icon::Weight;

fn font(weight: Weight) -> Option<&'static FontVec> {
    static FONTS: [OnceLock<Option<FontVec>>; 3] = [const { OnceLock::new() }; 3];
    let (slot, heavy) = match weight {
        Weight::Regular => (0, 400.0),
        Weight::Bold => (1, 700.0),
        Weight::ExtraBold => (2, 900.0),
    };
    FONTS[slot]
        .get_or_init(|| {
            let found = load(heavy);
            if found.is_none() {
                crate::log::warn("battery", "no font for the numbers on battery icons");
            }
            found
        })
        .as_ref()
}

fn fonts() -> Collection {
    Collection::new(CollectionOptions { shared: false, system_fonts: true })
}

/// The name of the font for columns of numbers.
pub fn mono() -> Option<String> {
    let mut fonts = fonts();
    let id = fonts.generic_families(GenericFamily::Monospace).next()?;
    fonts.family_name(id).map(str::to_string)
}

fn load(weight: f32) -> Option<FontVec> {
    let mut fonts = fonts();
    let mut cache = SourceCache::default();
    let mut query = fonts.query(&mut cache);
    query.set_families([
        QueryFamily::Generic(GenericFamily::SystemUi),
        QueryFamily::Generic(GenericFamily::SansSerif),
    ]);
    query.set_attributes(Attributes::new(FontWidth::NORMAL, FontStyle::Normal, FontWeight::new(weight)));
    let mut found = None;
    query.matches_with(|font| {
        found = FontVec::try_from_vec_and_index(font.blob.data().to_vec(), font.index).ok();
        if found.is_some() { QueryStatus::Stop } else { QueryStatus::Continue }
    });
    let mut font = found?;
    // One file may hold every weight.
    font.set_variation(b"wght", weight);
    Some(font)
}

/// The digit width the icons are laid out for. Wider fonts count as this wide, so they are narrowed further.
const USUAL_WIDTH: f32 = 0.54;

/// Glyph coverage of `text` at `px`, in a `w`×`h` buffer, and the average letter width used.
/// `narrow` sets that width; 0 is the font's own.
pub fn glyphs(text: &str, weight: Weight, px: i32, narrow: i32, w: i32, h: i32) -> (Vec<u8>, i32) {
    let mut out = vec![0u8; (w * h) as usize];
    let Some(font) = font(weight) else {
        return (out, 0);
    };
    let em = font.units_per_em().unwrap_or(1000.0);
    let tall = px as f32 * font.height_unscaled() / em;
    let natural = font.as_scaled(PxScale::from(tall));
    let digits: f32 = ('0'..='9').map(|c| natural.h_advance(natural.glyph_id(c))).sum();
    let average = digits / 10.0;
    let squeeze = if narrow > 0 && average > 0.0 { narrow as f32 / average } else { 1.0 };
    let scale = PxScale { x: tall * squeeze, y: tall };
    let font = font.as_scaled(scale);
    let between = if text.chars().count() >= 3 { -1.0 } else { 0.0 };
    let mut x = 2.0;
    for c in text.chars() {
        let id = font.glyph_id(c);
        if let Some(shape) = font.outline_glyph(id.with_scale_and_position(scale, point(x, font.ascent()))) {
            let at = shape.px_bounds().min;
            shape.draw(|gx, gy, cover| {
                let (px, py) = (at.x as i32 + gx as i32, at.y as i32 + gy as i32);
                if (0..w).contains(&px) && (0..h).contains(&py) {
                    let dot = &mut out[(py * w + px) as usize];
                    *dot = (*dot).max((cover.min(1.0) * 255.0) as u8);
                }
            });
        }
        x += font.h_advance(id) + between;
    }
    (out, average.min(px as f32 * USUAL_WIDTH).round() as i32)
}
