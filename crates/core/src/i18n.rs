//! Catalogue lookup for the menu and notifications. The interface reads the same JSON files.

use crate::{Language, Locale};

/// First system language decides: `pt*` is pt-BR, everything else is English.
pub fn resolve_locale(_language: Language, _system: &[String]) -> Locale {
    todo!()
}

/// Looks a key up and replaces `{name}` parameters. Falls back to English, then to an empty string.
pub fn text(_locale: Locale, _key: &str, _params: &[(&str, &str)]) -> String {
    todo!()
}

/// 1000 → `1.000` in pt-BR, `1,000` in English.
pub fn number(_locale: Locale, _value: u32) -> String {
    todo!()
}
