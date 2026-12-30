//! Catalogue lookup for the menu and notifications. The interface reads the same JSON files.
use crate::{Language, Locale};
use std::{collections::BTreeMap, sync::OnceLock};

const EN: [&str; 2] = [
    include_str!("../../../locales/en/messages.json"),
    include_str!("../../../locales/en/system.json"),
];
const PT_BR: [&str; 2] = [
    include_str!("../../../locales/pt-BR/messages.json"),
    include_str!("../../../locales/pt-BR/system.json"),
];

type Catalogue = BTreeMap<String, String>;
static EN_CATALOGUE: OnceLock<Catalogue> = OnceLock::new();
static PT_BR_CATALOGUE: OnceLock<Catalogue> = OnceLock::new();

pub fn resolve_locale(language: Language, system: &[String]) -> Locale {
    match language {
        Language::En => Locale::En,
        Language::PtBr => Locale::PtBr,
        Language::System
            if system.first().is_some_and(|language| {
                language
                    .split(['-', '_', '.', '@'])
                    .next()
                    .is_some_and(|tag| tag.eq_ignore_ascii_case("pt"))
            }) =>
        {
            Locale::PtBr
        }
        Language::System => Locale::En,
    }
}

fn catalogue(locale: Locale) -> &'static Catalogue {
    let (cache, files) = match locale {
        Locale::En => (&EN_CATALOGUE, EN),
        Locale::PtBr => (&PT_BR_CATALOGUE, PT_BR),
    };
    cache.get_or_init(|| {
        let mut catalogue = Catalogue::new();
        for entries in files
            .into_iter()
            .filter_map(|file| serde_json::from_str::<Catalogue>(file).ok())
        {
            for (key, value) in entries {
                catalogue.entry(key).or_insert(value);
            }
        }
        catalogue
    })
}

/// Unprovided parameters remain visible. Replacement values are inserted verbatim.
pub fn text(locale: Locale, key: &str, params: &[(&str, &str)]) -> String {
    let template = catalogue(locale)
        .get(key)
        .or_else(|| catalogue(Locale::En).get(key))
        .map_or("", String::as_str);
    let mut output = String::new();
    let mut remaining = template;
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
    fn runtime_text_uses_only_messages_and_system_catalogues() {
        assert_eq!(text(Locale::En, "ui.app.onboardingTitle", &[]), "");
        assert_eq!(text(Locale::PtBr, "missing.key", &[]), "");
        assert_eq!(
            text(Locale::En, "menu.amountOfGoal", &[("amount", "{goal}")]),
            "{goal} of {goal} ml"
        );
        assert_eq!(
            text(
                Locale::En,
                "menu.amountOfGoal",
                &[("amount", "500"), ("goal", "1000")]
            ),
            "500 of 1000 ml"
        );
    }

    #[test]
    fn catalogues_match_and_copy_obeys_limits() {
        let ui = (
            include_str!("../../../locales/en/ui.json"),
            include_str!("../../../locales/pt-BR/ui.json"),
        );
        for (english, portuguese) in EN.into_iter().zip(PT_BR).chain([ui]) {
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
