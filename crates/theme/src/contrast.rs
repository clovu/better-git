//! WCAG 2.1 contrast calculation and automated theme auditing (`NFR-A11Y-02`).

use crate::theme::Theme;
use crate::tokens::Rgba;

/// Minimum WCAG AA contrast ratio for normal body text.
pub const WCAG_AA_BODY_TEXT: f64 = 4.5;

/// Minimum WCAG AA contrast ratio for large text, badges, and active UI controls.
pub const WCAG_AA_UI_COMPONENT: f64 = 3.0;

/// Compute WCAG 2.1 relative luminance for an opaque sRGB color.
pub fn relative_luminance(color: Rgba) -> f64 {
    fn linearize(channel: u8) -> f64 {
        let c = f64::from(channel) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }

    let r = linearize(color.r);
    let g = linearize(color.g);
    let b = linearize(color.b);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Compute WCAG 2.1 contrast ratio between `foreground` and `background`.
///
/// Semi-transparent colors are first composited over `backdrop`.
pub fn contrast_ratio(foreground: Rgba, background: Rgba, backdrop: Rgba) -> f64 {
    let bg = background.composite_over(backdrop);
    let fg = foreground.composite_over(bg);
    let l1 = relative_luminance(fg);
    let l2 = relative_luminance(bg);
    let (lighter, darker) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (lighter + 0.05) / (darker + 0.05)
}

#[derive(Debug, Clone, Copy)]
pub struct ContrastCheck {
    pub label: &'static str,
    pub foreground_token: &'static str,
    pub background_token: &'static str,
    pub min_ratio: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ContrastIssue {
    pub label: &'static str,
    pub foreground_token: &'static str,
    pub background_token: &'static str,
    pub actual_ratio: f64,
    pub required_ratio: f64,
}

const STANDARD_CHECKS: &[ContrastCheck] = &[
    ContrastCheck {
        label: "body text on app background",
        foreground_token: "fg.primary",
        background_token: "bg.app",
        min_ratio: WCAG_AA_BODY_TEXT,
    },
    ContrastCheck {
        label: "body text on card",
        foreground_token: "fg.primary",
        background_token: "bg.card",
        min_ratio: WCAG_AA_BODY_TEXT,
    },
    ContrastCheck {
        label: "body text on sidebar",
        foreground_token: "fg.primary",
        background_token: "bg.sidebar",
        min_ratio: WCAG_AA_BODY_TEXT,
    },
    ContrastCheck {
        label: "body text on muted surface",
        foreground_token: "fg.primary",
        background_token: "bg.muted",
        min_ratio: WCAG_AA_BODY_TEXT,
    },
    ContrastCheck {
        label: "body text on control",
        foreground_token: "fg.primary",
        background_token: "bg.control",
        min_ratio: WCAG_AA_BODY_TEXT,
    },
    ContrastCheck {
        label: "body text on elevated overlay",
        foreground_token: "fg.primary",
        background_token: "bg.elevated",
        min_ratio: WCAG_AA_BODY_TEXT,
    },
    ContrastCheck {
        label: "secondary text on card",
        foreground_token: "fg.secondary",
        background_token: "bg.card",
        min_ratio: WCAG_AA_BODY_TEXT,
    },
    ContrastCheck {
        label: "secondary text on muted surface",
        foreground_token: "fg.secondary",
        background_token: "bg.muted",
        min_ratio: WCAG_AA_BODY_TEXT,
    },
    ContrastCheck {
        label: "secondary text on elevated overlay",
        foreground_token: "fg.secondary",
        background_token: "bg.elevated",
        min_ratio: WCAG_AA_BODY_TEXT,
    },
    ContrastCheck {
        label: "diff added foreground on added line",
        foreground_token: "diff.add.fg",
        background_token: "diff.add.bg",
        min_ratio: WCAG_AA_BODY_TEXT,
    },
    ContrastCheck {
        label: "diff deleted foreground on deleted line",
        foreground_token: "diff.del.fg",
        background_token: "diff.del.bg",
        min_ratio: WCAG_AA_BODY_TEXT,
    },
    ContrastCheck {
        label: "diff hunk header foreground on hunk background",
        foreground_token: "diff.hunk.fg",
        background_token: "diff.hunk.bg",
        min_ratio: WCAG_AA_BODY_TEXT,
    },
    ContrastCheck {
        label: "accent button label",
        foreground_token: "fg.on-accent",
        background_token: "accent.default",
        min_ratio: WCAG_AA_UI_COMPONENT,
    },
];

/// Audit `theme` against Better Git's WCAG AA contrast requirements.
pub fn audit_theme_contrast(theme: &Theme) -> Vec<ContrastIssue> {
    let backdrop = theme.colors.bg_card.as_opaque();
    let mut issues = Vec::new();

    for check in STANDARD_CHECKS {
        let (Some(fg), Some(bg)) = (
            theme.colors.get(check.foreground_token),
            theme.colors.get(check.background_token),
        ) else {
            continue;
        };
        let ratio = contrast_ratio(fg, bg, backdrop);
        if ratio < check.min_ratio {
            issues.push(ContrastIssue {
                label: check.label,
                foreground_token: check.foreground_token,
                background_token: check.background_token,
                actual_ratio: ratio,
                required_ratio: check.min_ratio,
            });
        }
    }

    issues
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builtin::{builtin_dark, builtin_light, builtin_theme_set};
    use crate::load::{RawThemeFile, ThemeError, load_raw_themes_into, load_theme_from_str};
    use crate::resolve::resolve_theme;
    use crate::theme::{Appearance, ThemeModePreference};

    #[test]
    fn builtin_light_theme_meets_wcag_aa() {
        let light = builtin_light();
        let issues = audit_theme_contrast(&light);
        assert!(
            issues.is_empty(),
            "Better Git Light failed contrast checks: {issues:#?}"
        );
    }

    #[test]
    fn builtin_dark_theme_meets_wcag_aa() {
        let dark = builtin_dark();
        let issues = audit_theme_contrast(&dark);
        assert!(
            issues.is_empty(),
            "Better Git Dark failed contrast checks: {issues:#?}"
        );
    }

    #[test]
    fn theme_inheritance_overrides_single_token() {
        let base = builtin_theme_set();
        let custom_json = r##"{
            "name": "Warm Light",
            "extends": "Grove Light",
            "colors": {
                "accent.default": "#D97706"
            }
        }"##;
        let theme = load_theme_from_str(custom_json, Some(&base)).expect("should inherit");
        assert_eq!(theme.appearance, Appearance::Light);
        assert_eq!(theme.colors.accent_default.to_hex(), "#D97706");
        assert_eq!(theme.colors.bg_card, builtin_light().colors.bg_card);
    }

    #[test]
    fn rejects_unknown_token_and_cyclic_extends() {
        let base = builtin_theme_set();
        let bad_token = r##"{
            "name": "Bad",
            "extends": "Better Git Dark",
            "colors": { "not.a.token": "#FFFFFF" }
        }"##;
        assert!(matches!(
            load_theme_from_str(bad_token, Some(&base)),
            Err(ThemeError::UnknownToken { .. })
        ));

        let mut set = builtin_theme_set();
        let cycle = vec![
            RawThemeFile {
                name: "A".into(),
                appearance: None,
                extends: Some("B".into()),
                colors: Default::default(),
                metrics: None,
                typography: None,
            },
            RawThemeFile {
                name: "B".into(),
                appearance: None,
                extends: Some("A".into()),
                colors: Default::default(),
                metrics: None,
                typography: None,
            },
        ];
        assert!(matches!(
            load_raw_themes_into(cycle, &mut set),
            Err(ThemeError::CyclicInheritance { .. })
        ));
    }

    #[test]
    fn resolves_system_and_explicit_modes_with_fallback() {
        let set = builtin_theme_set();
        let resolved_dark = resolve_theme(
            &set,
            ThemeModePreference::System,
            Appearance::Dark,
            "Better Git Light",
            "Missing Custom Dark",
        )
        .unwrap();
        assert_eq!(resolved_dark.name, "Better Git Dark");

        let forced_light = resolve_theme(
            &set,
            ThemeModePreference::Light,
            Appearance::Dark,
            "Grove Light",
            "Better Git Dark",
        )
        .unwrap();
        assert_eq!(forced_light.name, "Better Git Light");
    }
}
