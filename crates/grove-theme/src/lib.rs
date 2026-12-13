//! UI-independent theme tokens, JSON theme loading with inheritance,
//! system-appearance resolution, and WCAG contrast verification.

pub mod builtin;
pub mod contrast;
pub mod load;
pub mod resolve;
pub mod theme;
pub mod tokens;

pub use builtin::{GROVE_DARK_NAME, GROVE_LIGHT_NAME, builtin_theme_set, grove_dark, grove_light};
pub use contrast::{
    ContrastCheck, ContrastIssue, audit_theme_contrast, contrast_ratio, relative_luminance,
};
pub use load::{RawThemeFile, ThemeError, load_theme_from_str};
pub use resolve::resolve_theme;
pub use theme::{Appearance, Density, Theme, ThemeModePreference, ThemeSet};
pub use tokens::{Colors, Metrics, Rgba, Typography};
