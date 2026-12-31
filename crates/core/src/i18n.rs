//! Externalized UI string catalog (`FR-SET-04`, `docs/02-architecture.md` §6.2).

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

const EN_US_JSON: &str = include_str!("../../../assets/locales/en-US.json");

/// Supported interface locale identifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Locale {
    #[default]
    #[serde(rename = "en-US")]
    EnUs,
}

impl Locale {
    pub const fn as_tag(self) -> &'static str {
        match self {
            Self::EnUs => "en-US",
        }
    }
}

/// Lookup catalog for externalized interface text.
#[derive(Debug, Clone)]
pub struct I18n {
    locale: Locale,
    strings: Arc<BTreeMap<String, String>>,
}

impl Default for I18n {
    fn default() -> Self {
        Self::new(Locale::EnUs)
    }
}

impl I18n {
    pub fn new(locale: Locale) -> Self {
        let raw = match locale {
            Locale::EnUs => EN_US_JSON,
        };
        let strings: BTreeMap<String, String> =
            serde_json::from_str(raw).expect("embedded locale JSON must be valid");
        Self {
            locale,
            strings: Arc::new(strings),
        }
    }

    pub const fn locale(&self) -> Locale {
        self.locale
    }

    /// Fetch a translated UI string by key. Falls back to `key` only if missing.
    pub fn t<'a>(&'a self, key: &'a str) -> &'a str {
        self.strings.get(key).map(String::as_str).unwrap_or(key)
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.strings.contains_key(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_embedded_english_catalog() {
        let i18n = I18n::default();
        assert_eq!(i18n.t("app.name"), "Better Git");
        assert_eq!(i18n.t("shortcuts.title"), "Keyboard Shortcuts");
    }
}
