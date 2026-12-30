//! Catalogue lookup for the menu and notifications. The interface reads the same JSON files.
use crate::{Language, Locale};
use std::collections::BTreeMap;

const EN: [&str; 3] = [
    include_str!("../../../locales/en/messages.json"),
    include_str!("../../../locales/en/system.json"),
    include_str!("../../../locales/en/ui.json"),
];
const PT_BR: [&str; 3] = [
    include_str!("../../../locales/pt-BR/messages.json"),
    include_str!("../../../locales/pt-BR/system.json"),
    include_str!("../../../locales/pt-BR/ui.json"),
];

type Catalogue = BTreeMap<String, String>;

pub fn resolve_locale(language: Language, system: &[String]) -> Locale {
    match language {
        Language::En => Locale::En,
        Language::PtBr => Locale::PtBr,
        Language::System
            if system.first().is_some_and(|language| {
                language
                    .get(..2)
                    .is_some_and(|prefix| prefix.eq_ignore_ascii_case("pt"))
            }) =>
        {
            Locale::PtBr
        }
        Language::System => Locale::En,
    }
}

fn lookup(files: [&str; 3], key: &str) -> Option<String> {
    files
        .into_iter()
        .find_map(|file| serde_json::from_str::<Catalogue>(file).ok()?.remove(key))
}

/// Unprovided parameters remain visible. Replacement values are inserted verbatim.
pub fn text(locale: Locale, key: &str, params: &[(&str, &str)]) -> String {
    let template = match locale {
        Locale::En => lookup(EN, key),
        Locale::PtBr => lookup(PT_BR, key).or_else(|| lookup(EN, key)),
    }
    .unwrap_or_default();
    let mut output = String::new();
    let mut remaining = template.as_str();
    while let Some((before, field)) = remaining.split_once('{') {
        let Some((name, after)) = field.split_once('}') else {
            break;
        };
        output.push_str(before);
        if let Some((_, value)) = params.iter().find(|(param, _)| *param == name) {
            output.push_str(value);
        } else {
            output.push('{');
            output.push_str(name);
            output.push('}');
        }
        remaining = after;
    }
    output.push_str(remaining);
    output
}

pub fn number(locale: Locale, value: u32) -> String {
    let digits = value.to_string();
    let separator = if locale == Locale::PtBr { '.' } else { ',' };
    let mut formatted = String::new();
    for (index, digit) in digits.bytes().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            formatted.push(separator);
        }
        formatted.push(char::from(digit));
    }
    formatted
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Reason, tone};
    use std::collections::BTreeSet;

    fn parameters(template: &str) -> BTreeSet<&str> {
        template
            .split('{')
            .skip(1)
            .filter_map(|field| field.split_once('}').map(|(name, _)| name))
            .collect()
    }

    #[test]
    fn catalogues_match_and_copy_obeys_limits() {
        for (english, portuguese) in EN.into_iter().zip(PT_BR) {
            let english: Catalogue = serde_json::from_str(english).unwrap();
            let portuguese: Catalogue = serde_json::from_str(portuguese).unwrap();
            assert!(english.keys().eq(portuguese.keys()));
            for (key, line) in &english {
                assert_eq!(parameters(line), parameters(&portuguese[key]), "{key}");
            }
        }
        for file in [EN[0], PT_BR[0]] {
            let messages: Catalogue = serde_json::from_str(file).unwrap();
            for key in tone::all_keys() {
                let line = &messages[key];
                if key.starts_with("widget.") {
                    let limit = if key.starts_with("widget.goalMet.") {
                        24
                    } else {
                        22
                    };
                    assert!(line.chars().count() <= limit, "{key}");
                } else {
                    let lower = line.to_lowercase();
                    for forbidden in ["transplante", "transplant", "cateter", "catheter"] {
                        assert!(!lower.contains(forbidden), "{key}");
                    }
                    for (before, _) in lower
                        .match_indices("ml")
                        .map(|(index, _)| lower.split_at(index))
                    {
                        assert!(
                            !before.trim_end().ends_with(|c: char| c.is_ascii_digit()),
                            "{key}"
                        );
                    }
                }
            }
            for reason in Reason::ALL {
                assert!(messages.contains_key(&format!("evaluation.{}", reason.as_str())));
            }
        }
    }
}
