//! Embedded built-in themes (`assets/themes/better-git-light.json` and `assets/themes/better-git-dark.json`).

use crate::load::load_theme_from_str;
use crate::theme::{Theme, ThemeSet};

pub const BUILTIN_LIGHT_NAME: &str = "Better Git Light";
pub const BUILTIN_DARK_NAME: &str = "Better Git Dark";

const BUILTIN_LIGHT_JSON: &str = include_str!("../../../assets/themes/better-git-light.json");
const BUILTIN_DARK_JSON: &str = include_str!("../../../assets/themes/better-git-dark.json");

/// Return the built-in `Better Git Light` theme.
pub fn builtin_light() -> Theme {
    load_theme_from_str(BUILTIN_LIGHT_JSON, None)
        .expect("built-in assets/themes/better-git-light.json must be valid")
}

/// Return the built-in `Better Git Dark` theme.
pub fn builtin_dark() -> Theme {
    load_theme_from_str(BUILTIN_DARK_JSON, None)
        .expect("built-in assets/themes/better-git-dark.json must be valid")
}

/// Return a `ThemeSet` seeded with both built-in themes.
pub fn builtin_theme_set() -> ThemeSet {
    let mut set = ThemeSet::new();
    set.insert(builtin_light());
    set.insert(builtin_dark());
    set
}
