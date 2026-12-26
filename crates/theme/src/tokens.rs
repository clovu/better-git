//! Color, typography, and dimensional tokens (`docs/03-ui-design.md` §5).

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::load::ThemeError;

/// An 8-bit sRGB color with alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// Return normalized `[0.0, 1.0]` floating-point channels.
    pub fn to_f32_rgba(self) -> (f32, f32, f32, f32) {
        (
            f32::from(self.r) / 255.0,
            f32::from(self.g) / 255.0,
            f32::from(self.b) / 255.0,
            f32::from(self.a) / 255.0,
        )
    }

    /// Return a copy with alpha set to `255` (used when translucency is disabled).
    pub const fn as_opaque(self) -> Self {
        Self {
            r: self.r,
            g: self.g,
            b: self.b,
            a: 255,
        }
    }

    /// Alpha-composite `self` over an opaque `backdrop` in sRGB space.
    pub fn composite_over(self, backdrop: Self) -> Self {
        if self.a == 255 {
            return self;
        }
        let alpha = f32::from(self.a) / 255.0;
        let inv = 1.0 - alpha;
        let blend =
            |fg: u8, bg: u8| -> u8 { (f32::from(fg) * alpha + f32::from(bg) * inv).round() as u8 };
        Self {
            r: blend(self.r, backdrop.r),
            g: blend(self.g, backdrop.g),
            b: blend(self.b, backdrop.b),
            a: 255,
        }
    }

    /// Format as `#RRGGBB` when opaque, or `#RRGGBBAA` otherwise.
    pub fn to_hex(self) -> String {
        if self.a == 255 {
            format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
        } else {
            format!("#{:02X}{:02X}{:02X}{:02X}", self.r, self.g, self.b, self.a)
        }
    }
}

impl fmt::Display for Rgba {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

impl FromStr for Rgba {
    type Err = ThemeError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        let hex = raw
            .strip_prefix('#')
            .ok_or_else(|| ThemeError::InvalidColor {
                value: raw.to_string(),
            })?;
        let parse_byte = |slice: &str| -> Result<u8, ThemeError> {
            u8::from_str_radix(slice, 16).map_err(|_| ThemeError::InvalidColor {
                value: raw.to_string(),
            })
        };
        match hex.len() {
            6 => Ok(Self {
                r: parse_byte(&hex[0..2])?,
                g: parse_byte(&hex[2..4])?,
                b: parse_byte(&hex[4..6])?,
                a: 255,
            }),
            8 => Ok(Self {
                r: parse_byte(&hex[0..2])?,
                g: parse_byte(&hex[2..4])?,
                b: parse_byte(&hex[4..6])?,
                a: parse_byte(&hex[6..8])?,
            }),
            _ => Err(ThemeError::InvalidColor {
                value: raw.to_string(),
            }),
        }
    }
}

impl Serialize for Rgba {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for Rgba {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

/// Complete semantic color palette for Better Git (`docs/03-ui-design.md` §5.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Colors {
    // Core surfaces
    pub bg_app: Rgba,
    pub bg_sidebar: Rgba,
    pub bg_card: Rgba,
    pub bg_muted: Rgba,
    pub bg_control: Rgba,
    pub bg_hover: Rgba,
    pub bg_active: Rgba,
    pub bg_elevated: Rgba,
    pub bg_overlay: Rgba,

    // Foregrounds
    pub fg_primary: Rgba,
    pub fg_secondary: Rgba,
    pub fg_tertiary: Rgba,
    pub fg_disabled: Rgba,
    pub fg_on_accent: Rgba,

    // Borders and focus
    pub border_default: Rgba,
    pub border_strong: Rgba,
    pub focus_ring: Rgba,

    // Accent & status
    pub accent_default: Rgba,
    pub accent_hover: Rgba,
    pub accent_active: Rgba,
    pub accent_subtle: Rgba,
    pub status_success: Rgba,
    pub status_warning: Rgba,
    pub status_danger: Rgba,

    // Git semantics
    pub git_added: Rgba,
    pub git_deleted: Rgba,
    pub git_modified: Rgba,
    pub git_renamed: Rgba,
    pub git_untracked: Rgba,
    pub git_conflict: Rgba,

    // Diff
    pub diff_add_bg: Rgba,
    pub diff_add_bg_strong: Rgba,
    pub diff_add_fg: Rgba,
    pub diff_del_bg: Rgba,
    pub diff_del_bg_strong: Rgba,
    pub diff_del_fg: Rgba,
    pub diff_hunk_bg: Rgba,
    pub diff_hunk_fg: Rgba,

    // Merge conflicts
    pub conflict_ours_bg: Rgba,
    pub conflict_theirs_bg: Rgba,
    pub conflict_both_bg: Rgba,
    pub conflict_resolved_bg: Rgba,

    // Commit graph lanes (8 rotating colors)
    pub lanes: [Rgba; 8],
}

impl Colors {
    /// All canonical dot-separated token keys required in a full theme.
    pub const REQUIRED_KEYS: &'static [&'static str] = &[
        "bg.app",
        "bg.sidebar",
        "bg.card",
        "bg.muted",
        "bg.control",
        "bg.hover",
        "bg.active",
        "bg.elevated",
        "bg.overlay",
        "fg.primary",
        "fg.secondary",
        "fg.tertiary",
        "fg.disabled",
        "fg.on-accent",
        "border.default",
        "border.strong",
        "focus.ring",
        "accent.default",
        "accent.hover",
        "accent.active",
        "accent.subtle",
        "status.success",
        "status.warning",
        "status.danger",
        "git.added",
        "git.deleted",
        "git.modified",
        "git.renamed",
        "git.untracked",
        "git.conflict",
        "diff.add.bg",
        "diff.add.bg.strong",
        "diff.add.fg",
        "diff.del.bg",
        "diff.del.bg.strong",
        "diff.del.fg",
        "diff.hunk.bg",
        "diff.hunk.fg",
        "conflict.ours.bg",
        "conflict.theirs.bg",
        "conflict.both.bg",
        "conflict.resolved.bg",
        "lane.1",
        "lane.2",
        "lane.3",
        "lane.4",
        "lane.5",
        "lane.6",
        "lane.7",
        "lane.8",
    ];

    /// Export this palette to a flat token map.
    pub fn to_map(&self) -> BTreeMap<String, Rgba> {
        let mut map = BTreeMap::new();
        for &key in Self::REQUIRED_KEYS {
            if let Some(val) = self.get(key) {
                map.insert(key.to_string(), val);
            }
        }
        map
    }

    /// Look up a color token by its canonical name.
    pub fn get(&self, key: &str) -> Option<Rgba> {
        Some(match key {
            "bg.app" => self.bg_app,
            "bg.sidebar" => self.bg_sidebar,
            "bg.card" => self.bg_card,
            "bg.muted" => self.bg_muted,
            "bg.control" => self.bg_control,
            "bg.hover" => self.bg_hover,
            "bg.active" => self.bg_active,
            "bg.elevated" => self.bg_elevated,
            "bg.overlay" => self.bg_overlay,
            "fg.primary" => self.fg_primary,
            "fg.secondary" => self.fg_secondary,
            "fg.tertiary" => self.fg_tertiary,
            "fg.disabled" => self.fg_disabled,
            "fg.on-accent" => self.fg_on_accent,
            "border.default" => self.border_default,
            "border.strong" => self.border_strong,
            "focus.ring" => self.focus_ring,
            "accent.default" => self.accent_default,
            "accent.hover" => self.accent_hover,
            "accent.active" => self.accent_active,
            "accent.subtle" => self.accent_subtle,
            "status.success" => self.status_success,
            "status.warning" => self.status_warning,
            "status.danger" => self.status_danger,
            "git.added" => self.git_added,
            "git.deleted" => self.git_deleted,
            "git.modified" => self.git_modified,
            "git.renamed" => self.git_renamed,
            "git.untracked" => self.git_untracked,
            "git.conflict" => self.git_conflict,
            "diff.add.bg" => self.diff_add_bg,
            "diff.add.bg.strong" => self.diff_add_bg_strong,
            "diff.add.fg" => self.diff_add_fg,
            "diff.del.bg" => self.diff_del_bg,
            "diff.del.bg.strong" => self.diff_del_bg_strong,
            "diff.del.fg" => self.diff_del_fg,
            "diff.hunk.bg" => self.diff_hunk_bg,
            "diff.hunk.fg" => self.diff_hunk_fg,
            "conflict.ours.bg" => self.conflict_ours_bg,
            "conflict.theirs.bg" => self.conflict_theirs_bg,
            "conflict.both.bg" => self.conflict_both_bg,
            "conflict.resolved.bg" => self.conflict_resolved_bg,
            "lane.1" => self.lanes[0],
            "lane.2" => self.lanes[1],
            "lane.3" => self.lanes[2],
            "lane.4" => self.lanes[3],
            "lane.5" => self.lanes[4],
            "lane.6" => self.lanes[5],
            "lane.7" => self.lanes[6],
            "lane.8" => self.lanes[7],
            _ => return None,
        })
    }

    /// Construct a `Colors` struct from a complete map of parsed tokens.
    pub fn from_map(map: &BTreeMap<String, Rgba>) -> Result<Self, ThemeError> {
        let req = |key: &str| -> Result<Rgba, ThemeError> {
            map.get(key)
                .copied()
                .ok_or_else(|| ThemeError::MissingToken {
                    token: key.to_string(),
                })
        };

        Ok(Self {
            bg_app: req("bg.app")?,
            bg_sidebar: req("bg.sidebar")?,
            bg_card: req("bg.card")?,
            bg_muted: req("bg.muted")?,
            bg_control: req("bg.control")?,
            bg_hover: req("bg.hover")?,
            bg_active: req("bg.active")?,
            bg_elevated: req("bg.elevated")?,
            bg_overlay: req("bg.overlay")?,
            fg_primary: req("fg.primary")?,
            fg_secondary: req("fg.secondary")?,
            fg_tertiary: req("fg.tertiary")?,
            fg_disabled: req("fg.disabled")?,
            fg_on_accent: req("fg.on-accent")?,
            border_default: req("border.default")?,
            border_strong: req("border.strong")?,
            focus_ring: req("focus.ring")?,
            accent_default: req("accent.default")?,
            accent_hover: req("accent.hover")?,
            accent_active: req("accent.active")?,
            accent_subtle: req("accent.subtle")?,
            status_success: req("status.success")?,
            status_warning: req("status.warning")?,
            status_danger: req("status.danger")?,
            git_added: req("git.added")?,
            git_deleted: req("git.deleted")?,
            git_modified: req("git.modified")?,
            git_renamed: req("git.renamed")?,
            git_untracked: req("git.untracked")?,
            git_conflict: req("git.conflict")?,
            diff_add_bg: req("diff.add.bg")?,
            diff_add_bg_strong: req("diff.add.bg.strong")?,
            diff_add_fg: req("diff.add.fg")?,
            diff_del_bg: req("diff.del.bg")?,
            diff_del_bg_strong: req("diff.del.bg.strong")?,
            diff_del_fg: req("diff.del.fg")?,
            diff_hunk_bg: req("diff.hunk.bg")?,
            diff_hunk_fg: req("diff.hunk.fg")?,
            conflict_ours_bg: req("conflict.ours.bg")?,
            conflict_theirs_bg: req("conflict.theirs.bg")?,
            conflict_both_bg: req("conflict.both.bg")?,
            conflict_resolved_bg: req("conflict.resolved.bg")?,
            lanes: [
                req("lane.1")?,
                req("lane.2")?,
                req("lane.3")?,
                req("lane.4")?,
                req("lane.5")?,
                req("lane.6")?,
                req("lane.7")?,
                req("lane.8")?,
            ],
        })
    }
}

/// Dimensional tokens (`docs/03-ui-design.md` §5.4).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Metrics {
    pub spacing_unit: f32,
    pub card_gap: f32,
    pub control_radius: f32,
    pub card_radius: f32,
    pub overlay_radius: f32,
    pub title_bar_height: f32,
    pub toolbar_height: f32,
    pub row_height_comfortable: f32,
    pub row_height_compact: f32,
    pub border_width: f32,
    pub focus_ring_width: f32,
}

impl Default for Metrics {
    fn default() -> Self {
        Self {
            spacing_unit: 4.0,
            card_gap: 8.0,
            control_radius: 6.0,
            card_radius: 10.0,
            overlay_radius: 12.0,
            title_bar_height: 48.0,
            toolbar_height: 42.0,
            row_height_comfortable: 32.0,
            row_height_compact: 26.0,
            border_width: 1.0,
            focus_ring_width: 2.0,
        }
    }
}

/// Typography scale and font stacks (`docs/03-ui-design.md` §5.3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Typography {
    pub ui_font_family: String,
    pub mono_font_family: String,
    pub body_size: f32,
    pub secondary_size: f32,
    pub caption_size: f32,
    pub view_title_size: f32,
    pub dialog_title_size: f32,
    pub code_size: f32,
    pub commit_input_size: f32,
}

impl Default for Typography {
    fn default() -> Self {
        Self {
            ui_font_family: ".SystemUIFont".to_string(),
            mono_font_family: "Menlo".to_string(),
            body_size: 13.0,
            secondary_size: 12.0,
            caption_size: 11.5,
            view_title_size: 15.0,
            dialog_title_size: 17.0,
            code_size: 12.0,
            commit_input_size: 13.0,
        }
    }
}
