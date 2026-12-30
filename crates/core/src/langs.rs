//! Les langues qu'on peut parler avec quelqu'un. Moi, je parle français.
//!
//! Ajouter une langue : une variante de `Lang`, sa fiche dans `LANGUAGES`, son
//! réglage de voix (`Settings::voice_xx`), ses modèles dans `registry`, et ses
//! mots d'interface dans `ui/src/langs.ts`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    En,
    Es,
    De,
    It,
    Pt,
    Ru,
}

/// Un modèle de traduction, et la marque qui choisit la langue d'arrivée quand
/// ce modèle en connaît plusieurs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Route {
    pub model: &'static str,
    pub tag: Option<&'static str>,
}

const fn only(model: &'static str) -> Route {
    Route { model, tag: None }
}

/// Français, espagnol, italien et portugais, dans tous les sens.
const fn romance(tag: &'static str) -> Route {
    Route { model: "romanes", tag: Some(tag) }
}

pub struct Language {
    pub lang: Lang,
    pub code: &'static str,
    /// « on m'entend en … »
    pub name: &'static str,
    /// Du français vers cette langue.
    pub to: Route,
    /// De cette langue vers le français.
    pub from: Route,
    /// Voix hors anglais : (modèle, qui on entend).
    pub voices: &'static [(&'static str, &'static str)],
    /// Dit quand on essaie une voix.
    pub sample: &'static str,
    /// Formules courantes que le modèle rend mal : français sans ponctuation -> traduction.
    pub phrases: &'static [(&'static str, &'static str)],
}

pub const LANGUAGES: &[Language] = &[
    Language {
        lang: Lang::En,
        code: "en",
        name: "anglais",
        to: only("fr-en"),
        from: only("en-fr"),
        voices: &[],
        sample: "Hi, nice to meet you. This is what I sound like.",
        phrases: &[
            ("vous prenez la carte", "Do you take cards?"),
            ("à tes souhaits", "Bless you!"),
            ("à vos souhaits", "Bless you!"),
        ],
    },
    Language {
        lang: Lang::Es,
        code: "es",
        name: "espagnol",
        to: romance(">>spa<<"),
        from: romance(">>fra<<"),
        voices: &[("claude", "femme, Mexique"), ("davefx", "homme, Espagne")],
        sample: "Hola, encantado de conocerte. Así es como sueno.",
        phrases: &[
            ("oui", "Sí."),
            ("vous prenez la carte", "¿Aceptan tarjeta?"),
            ("à tes souhaits", "¡Salud!"),
            ("à vos souhaits", "¡Salud!"),
        ],
    },
    Language {
        lang: Lang::De,
        code: "de",
        name: "allemand",
        to: only("fr-de"),
        from: only("de-fr"),
        voices: &[("kerstin", "femme"), ("thorsten", "homme")],
        sample: "Hallo, schön, dich kennenzulernen. So klinge ich.",
        phrases: &[("à tes souhaits", "Gesundheit!"), ("à vos souhaits", "Gesundheit!")],
    },
    Language {
        lang: Lang::It,
        code: "it",
        name: "italien",
        to: romance(">>ita<<"),
        from: romance(">>fra<<"),
        voices: &[("paola", "femme"), ("riccardo", "homme")],
        sample: "Ciao, piacere di conoscerti. Ecco come suona la mia voce.",
        phrases: &[
            ("oui", "Sì."),
            ("quoi", "Cosa?"),
            ("l'addition s'il vous plaît", "Il conto, per favore."),
            ("vous prenez la carte", "Accettate la carta?"),
            ("à tes souhaits", "Salute!"),
            ("à vos souhaits", "Salute!"),
        ],
    },
    Language {
        lang: Lang::Pt,
        code: "pt",
        name: "portugais",
        to: romance(">>por<<"),
        from: romance(">>fra<<"),
        voices: &[("faber", "homme, Brésil"), ("tugao", "accent du Portugal")],
        sample: "Olá, prazer em conhecer você. É assim que eu falo.",
        phrases: &[
            ("oui", "Sim."),
            ("vous prenez la carte", "Vocês aceitam cartão?"),
            ("à tes souhaits", "Saúde!"),
            ("à vos souhaits", "Saúde!"),
        ],
    },
    Language {
        lang: Lang::Ru,
        code: "ru",
        name: "russe",
        to: only("fr-ru"),
        from: only("ru-fr"),
        voices: &[("denis", "homme"), ("irina", "femme"), ("dmitri", "homme"), ("ruslan", "homme")],
        sample: "Здравствуйте, приятно познакомиться. Вот так я звучу.",
        phrases: &[
            ("l'addition s'il vous plaît", "Счёт, пожалуйста."),
            ("à tes souhaits", "Будьте здоровы!"),
            ("à vos souhaits", "Будьте здоровы!"),
        ],
    },
];

impl Lang {
    pub fn get(self) -> &'static Language {
        LANGUAGES.iter().find(|l| l.lang == self).expect("chaque langue a sa fiche")
    }

    pub fn code(self) -> &'static str {
        self.get().code
    }
}

/// Langue d'une phrase parmi celles qu'on attend, ou le français : Parakeet ne
/// la donne pas. `None` si rien ne permet de trancher : un mot trop court
/// (« No. », « Ok. ») ou une langue qu'on n'attend pas.
pub fn detect(text: &str, among: &[Lang]) -> Option<&'static str> {
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    let cyrillic = text.chars().filter(|c| ('\u{0400}'..='\u{04FF}').contains(c)).count();
    if letters < 6 && cyrillic == 0 {
        return None;
    }
    let found = match whichlang::detect_language(text) {
        whichlang::Lang::Fra => return Some("fr"),
        whichlang::Lang::Eng => Lang::En,
        whichlang::Lang::Spa => Lang::Es,
        whichlang::Lang::Deu => Lang::De,
        whichlang::Lang::Ita => Lang::It,
        whichlang::Lang::Por => Lang::Pt,
        whichlang::Lang::Rus => Lang::Ru,
        _ => return None,
    };
    among.contains(&found).then(|| found.code())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: &[Lang] = &[Lang::En, Lang::Es, Lang::De, Lang::It, Lang::Pt, Lang::Ru];

    #[test]
    fn languages_are_recognized() {
        for (text, code) in [
            ("Where are you going?", "en"),
            ("¿Dónde está el baño?", "es"),
            ("Ich habe keine Munition mehr.", "de"),
            ("Non funziona, non sento niente.", "it"),
            ("Não estou ouvindo você.", "pt"),
            ("Привет, как дела?", "ru"),
            ("C'est très bien, on y va.", "fr"),
            ("Да.", "ru"),
        ] {
            assert_eq!(detect(text, ALL), Some(code), "{text}");
        }
    }

    #[test]
    fn only_expected_languages_are_proposed() {
        assert_eq!(detect("No.", ALL), None); // anglais, espagnol ou italien
        assert_eq!(detect("123", ALL), None);
        assert_eq!(detect("La casa è bella", &[Lang::En]), None);
    }

    #[test]
    fn every_language_is_complete() {
        for l in LANGUAGES {
            assert_eq!(l.lang.code(), l.code);
            assert_eq!(serde_json::to_value(l.lang).unwrap(), l.code);
            assert!(!l.sample.is_empty() && (l.lang == Lang::En || !l.voices.is_empty()));
            // Les formules sont comparées sans majuscule ni ponctuation.
            assert!(l.phrases.iter().all(|(fr, _)| *fr == crate::text::bare(fr)));
        }
    }
}
