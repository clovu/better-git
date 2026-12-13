//! Embedded built-in themes (`themes/grove-light.json` and `themes/grove-dark.json`).

use crate::load::load_theme_from_str;
use crate::theme::{Theme, ThemeSet};

pub const GROVE_LIGHT_NAME: &str = "Grove Light";
pub const GROVE_DARK_NAME: &str = "Grove Dark";

const GROVE_LIGHT_JSON: &str = include_str!("../../../themes/grove-light.json");
const GROVE_DARK_JSON: &str = include_str!("../../../themes/grove-dark.json");

/// Return the built-in `Grove Light` theme.
pub fn grove_light() -> Theme {
    load_theme_from_str(GROVE_LIGHT_JSON, None)
        .expect("built-in themes/grove-light.json must be valid")
}

/// Return the built-in `Grove Dark` theme.
pub fn grove_dark() -> Theme {
    load_theme_from_str(GROVE_DARK_JSON, None)
        .expect("built-in themes/grove-dark.json must be valid")
}

/// Return a `ThemeSet` seeded with both built-in themes.
pub fn builtin_theme_set() -> ThemeSet {
    let mut set = ThemeSet::new();
    set.insert(grove_light());
    set.insert(grove_dark());
    set
}
