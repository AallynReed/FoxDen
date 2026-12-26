//! What FoxDen can do on this system. Neither the window nor AI assistants are offered the rest.

use foxden_core::{Effect, EffectInfo, Post, PostInfo};

/// Tests cover every part on every system.
const ALL: bool = cfg!(any(windows, test));

pub const FANS: bool = ALL;
pub const SOUND: bool = ALL;
pub const SCREEN: bool = ALL;
/// Reading key presses, and sending them.
pub const KEYS: bool = ALL;
pub const FRONT_APP: bool = ALL;
/// Lights of memory, boards and graphics cards.
pub const PARTS: bool = ALL;

/// The built-in effects.
pub fn effects() -> Vec<EffectInfo> {
    let mut list = Effect::catalog();
    list.retain(|i| {
        (SOUND || !i.default.uses_audio())
            && (SCREEN || !i.default.uses_screen())
            && (FANS || !matches!(i.default, Effect::Temperature { .. }))
    });
    list
}

/// The key and overlay effects of layers.
pub fn layer_effects() -> Vec<PostInfo> {
    let mut list = Post::catalog();
    list.retain(|i| (SOUND || !i.default.uses_audio()) && (KEYS || !i.default.uses_keys()));
    list
}

/// Whether a layer can wait for, or be driven by, this.
pub fn input(kind: &str) -> bool {
    match kind {
        "audio" | "band" | "beat" => SOUND,
        "sensor" => FANS,
        "front" => FRONT_APP,
        _ => true,
    }
}

/// The window's tabs from left to right, by the number the window gives each.
fn tabs() -> Vec<i32> {
    [(0, true), (2, FANS), (3, SOUND), (6, KEYS), (1, true), (5, true)]
        .into_iter()
        .filter_map(|(tab, offered)| offered.then_some(tab))
        .collect()
}

/// The tab `by` places after `tab`, going round at the ends.
pub fn tab_beside(tab: i32, by: i32) -> i32 {
    let tabs = tabs();
    // The effect editor belongs to Lighting, the first tab.
    let at = tabs.iter().position(|t| *t == tab).unwrap_or(0) as i32;
    tabs[(at + by).rem_euclid(tabs.len() as i32) as usize]
}

/// The tab Ctrl and this number open.
pub fn tab_numbered(number: i32) -> Option<i32> {
    tabs().get(usize::try_from(number - 1).ok()?).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_go_round_and_answer_to_their_numbers() {
        assert_eq!(tab_beside(0, 1), 2);
        assert_eq!(tab_beside(0, -1), 5);
        assert_eq!(tab_beside(5, 1), 0);
        assert_eq!(tab_beside(4, 1), 2);
        assert_eq!((tab_numbered(1), tab_numbered(4), tab_numbered(6)), (Some(0), Some(6), Some(5)));
        assert_eq!((tab_numbered(0), tab_numbered(7)), (None, None));
    }
}
