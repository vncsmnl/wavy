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

    /// Word-boundary phrase match so e.g. `"ande"` catches `"Ande"` without flagging `"grande"`.
    fn contains_phrase(text: &str, phrase: &str) -> bool {
        let words: Vec<String> = text
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .map(str::to_lowercase)
            .collect();
        let needle: Vec<String> = phrase
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .map(str::to_lowercase)
            .collect();
        !needle.is_empty() && words.windows(needle.len()).any(|window| window == needle)
    }

    const MEDICAL_PROMISES: &[&str] = &[
        "prevents",
        "prevent",
        "protects",
        "protect",
        "treats",
        "treat",
        "relieves",
        "relieve",
        "cures",
        "cure",
        "heals",
        "heal",
        "previne",
        "prevenir",
        "protege",
        "proteger",
        "trata",
        "tratar",
        "alivia",
        "aliviar",
        "cura",
        "curar",
        "correct posture",
        "good posture",
        "sit up straight",
        "postura correta",
        "boa postura",
        "sente-se reto",
        "coluna reta",
        "proven",
        "optimal",
        "ideal",
        "recommended interval",
        "comprovado",
        "comprovada",
        "intervalo recomendado",
        "who says",
        "doctors recommend",
        "oms recomenda",
        "médicos recomendam",
        "pain",
        "glucose",
        "blood pressure",
        "lifespan",
        "productivity",
        "dor",
        "glicose",
        "pressão arterial",
        "produtividade",
        "transplant",
        "transplante",
        "catheter",
        "cateter",
    ];

    const BREAK_FORBIDDEN_MOBILITY: &[&str] = &[
        "stand up",
        "get up",
        "walk",
        "walking",
        "take a walk",
        "on your feet",
        "levante-se",
        "levantar-se",
        "levantar",
        "levante",
        "levanta",
        "ande",
        "andar",
        "andando",
        "caminhe",
        "caminhar",
        "caminhada",
        "em pé",
        "ficar de pé",
    ];

    const GUILT_WORDS: &[&str] = &[
        "guilt",
        "guilty",
        "shame",
        "ashamed",
        "lazy",
        "slacking",
        "you failed",
        "you neglected",
        "culpa",
        "culpado",
        "culpada",
        "vergonha",
        "envergonhado",
        "envergonhada",
        "preguiça",
        "preguiçoso",
        "preguiçosa",
        "você falhou",
        "negligenciou",
    ];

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

    #[test]
    fn phrase_matcher_uses_word_boundaries() {
        assert!(contains_phrase("Stand up and walk around.", "stand up"));
        assert!(contains_phrase("Stand up and walk around.", "walk"));
        assert!(contains_phrase("Levante-se e ande um pouco.", "levante-se"));
        assert!(contains_phrase("Levante-se e ande um pouco.", "ande"));
        assert!(!contains_phrase("Uma grande ideia no computador.", "ande"));
        assert!(!contains_phrase("Uma grande ideia no computador.", "dor"));
        assert!(!contains_phrase("Let your eyes wander.", "ande"));
    }

    #[test]
    fn break_messages_and_labels_avoid_mobility_assumptions_promises_and_guilt() {
        let break_forbidden = BREAK_FORBIDDEN_MOBILITY
            .iter()
            .chain(MEDICAL_PROMISES)
            .chain(GUILT_WORDS);

        for (lang, messages_json, ui_json, system_json) in [
            (
                "en",
                EN[0],
                include_str!("../../../locales/en/ui.json"),
                EN[1],
            ),
            (
                "pt-BR",
                PT_BR[0],
                include_str!("../../../locales/pt-BR/ui.json"),
                PT_BR[1],
            ),
        ] {
            let messages: Catalogue = serde_json::from_str(messages_json).unwrap();
            let ui: Catalogue = serde_json::from_str(ui_json).unwrap();
            let system: Catalogue = serde_json::from_str(system_json).unwrap();

            // Every break notification and widget key exists in both languages.
            for kind in ["eyes", "posture", "move", "moveEyes"] {
                for tone in ["soft", "sharp"] {
                    for index in 1..=4 {
                        let key = format!("break.{kind}.{tone}.{index}");
                        assert!(messages.contains_key(&key), "{lang}:{key} missing");
                    }
                }
                for index in 1..=2 {
                    let key = format!("breakWidget.{kind}.{index}");
                    let line = messages
                        .get(&key)
                        .unwrap_or_else(|| panic!("{lang}:{key} missing"));
                    assert!(line.chars().count() <= 22, "{lang}:{key} too long");
                }
            }

            let break_entries = messages
                .iter()
                .filter(|(key, _)| key.starts_with("break.") || key.starts_with("breakWidget."))
                .chain(ui.iter().filter(|(key, _)| key.starts_with("ui.breaks.")))
                .chain(system.iter().filter(|(key, _)| *key == "notification.done"));

            let mut checked = 0;
            for (key, line) in break_entries {
                checked += 1;
                for &forbidden in break_forbidden.clone() {
                    assert!(
                        !contains_phrase(line, forbidden),
                        "{lang}:{key} contains forbidden phrase {forbidden:?}: {line:?}"
                    );
                }
            }
            assert!(checked >= 70, "{lang}: expected all break entries");
        }
    }
}
