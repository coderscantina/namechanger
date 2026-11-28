//! Locale catalogs: `locales/en.toml` and `locales/de.toml`, compiled in. `build.rs` turns the
//! English keys into [`Key`] and fails the build when German lacks one, so every string a view
//! shows has both translations.

use gpui::{App, Global};
use serde::{Deserialize, Serialize};

include!(concat!(env!("OUT_DIR"), "/keys.rs"));

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    #[default]
    En,
    De,
}

impl Global for Language {}

impl Language {
    pub fn text(self, key: Key) -> &'static str {
        match self {
            Self::En => EN[key as usize],
            Self::De => DE[key as usize],
        }
    }

    /// The string with each `{name}` replaced by its value.
    pub fn fill(self, key: Key, values: &[(&str, &str)]) -> String {
        let mut text = self.text(key).to_owned();
        for (name, value) in values {
            text = text.replace(&format!("{{{name}}}"), value);
        }
        text
    }

    /// `one` for a count of 1, else `other` with `{count}` filled in.
    pub fn count(self, one: Key, other: Key, count: usize) -> String {
        if count == 1 {
            self.text(one).to_owned()
        } else {
            self.fill(other, &[("count", &self.number(count as u64))])
        }
    }

    /// A whole number with thousands grouped: `1,204` in English, `1.204` in German.
    pub fn number(self, number: u64) -> String {
        let separator = match self {
            Self::En => ',',
            Self::De => '.',
        };
        let digits = number.to_string();
        let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
        for (index, digit) in digits.chars().enumerate() {
            if index > 0 && (digits.len() - index).is_multiple_of(3) {
                grouped.push(separator);
            }
            grouped.push(digit);
        }
        grouped
    }

    /// The month-name language core formats dates in.
    pub fn locale(self) -> namechanger_core::Locale {
        match self {
            Self::En => namechanger_core::Locale::En,
            Self::De => namechanger_core::Locale::De,
        }
    }

    /// The first system language NameChanger has, else English.
    pub fn system() -> Self {
        crate::system::languages()
            .iter()
            .find_map(|tag| Self::from_tag(tag))
            .unwrap_or_default()
    }

    /// `de`, `de-AT`, `de_DE.UTF-8` and the like.
    fn from_tag(tag: &str) -> Option<Self> {
        let primary = tag.split(['-', '_', '.']).next()?.to_ascii_lowercase();
        match primary.as_str() {
            "en" => Some(Self::En),
            "de" => Some(Self::De),
            _ => None,
        }
    }
}

/// The language the views show now.
pub fn language(cx: &App) -> Language {
    *cx.global::<Language>()
}

/// A string in the current language.
pub fn t(cx: &App, key: Key) -> &'static str {
    language(cx).text(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_group_by_language() {
        assert_eq!(Language::En.number(1204), "1,204");
        assert_eq!(Language::De.number(1_204_000), "1.204.000");
        assert_eq!(Language::En.number(999), "999");
    }

    #[test]
    fn counts_pick_singular_or_plural() {
        let rename = |language: Language, count| {
            language.count(Key::ApplyRenameOne, Key::ApplyRenameOther, count)
        };
        assert_eq!(rename(Language::En, 1), "Rename 1 file");
        assert_eq!(rename(Language::En, 1204), "Rename 1,204 files");
        assert_eq!(rename(Language::De, 1204), "1.204 Dateien umbenennen");
    }

    #[test]
    fn system_tags_map_to_languages() {
        assert_eq!(Language::from_tag("de-AT"), Some(Language::De));
        assert_eq!(Language::from_tag("de_DE.UTF-8"), Some(Language::De));
        assert_eq!(Language::from_tag("en-GB"), Some(Language::En));
        assert_eq!(Language::from_tag("fr-FR"), None);
    }
}
