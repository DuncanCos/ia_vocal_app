//! Petits traitements de texte partagés par les étages.

/// Découpe en phrases : chaque morceau garde sa ponctuation finale
/// (équivalent de `[^.!?…]+[.!?…]*` dans la version Python).
pub fn split_sentences(text: &str) -> Vec<String> {
    let is_end = |c: char| matches!(c, '.' | '!' | '?' | '…');
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut ended = false;
    for c in text.chars() {
        if is_end(c) {
            if !cur.is_empty() {
                cur.push(c);
                ended = true;
            } // ponctuation sans texte devant : ignorée
        } else {
            if ended {
                out.push(std::mem::take(&mut cur));
                ended = false;
            }
            cur.push(c);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out.iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

/// Phrases à synthétiser : celles qui contiennent au moins une lettre ou un chiffre.
pub fn speakable_sentences(text: &str) -> Vec<String> {
    split_sentences(text).into_iter().filter(|s| s.chars().any(char::is_alphanumeric)).collect()
}

// Hallucinations classiques des modèles de type Whisper sur du silence. Les
// formules qu'on prononce vraiment (« merci ») n'y sont pas.
const HALLUCINATIONS: &[&str] = &[
    "sous-titres réalisés par la communauté d'amara.org",
    "sous-titres réalisés para la communauté d'amara.org",
    "merci d'avoir regardé cette vidéo",
    "merci d'avoir regardé",
    "abonnez-vous",
    "sous-titrage société radio-canada",
    "❤️ par sous-titre",
    "amara.org",
    "n'oubliez pas de vous abonner",
];

pub fn is_hallucination(text: &str) -> bool {
    let norm = text.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
    let norm = norm.trim_matches(|c: char| " .!?…\"'".contains(c));
    !norm.chars().any(char::is_alphabetic) || HALLUCINATIONS.iter().any(|h| norm.starts_with(h))
}

// Mots-outils fréquents : suffisent à séparer anglais et français sur une phrase.
const FR_WORDS: &str = "le la les un une des du de et est je tu il elle nous vous ils elles pas que qui \
    ce c'est ça mais pour avec sur dans oui non très bien suis j'ai il y au aux";
const EN_WORDS: &str = "the an is are and i you he she we they it not that this what of to for with \
    but yes no do don't it's i'm was have be my your just";

/// « ru » (cyrillique), « fr » ou « en » : Parakeet ne renvoie pas la langue.
pub fn detect_lang(text: &str) -> &'static str {
    let letters: Vec<char> = text.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.is_empty() {
        return "en";
    }
    let cyrillic = letters.iter().filter(|c| ('\u{0400}'..='\u{04FF}').contains(*c)).count();
    if cyrillic as f32 / letters.len() as f32 > 0.3 {
        return "ru";
    }
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '\''))
        .filter(|w| !w.is_empty())
        .collect();
    let count = |list: &str| words.iter().filter(|w| list.split_whitespace().any(|x| x == **w)).count();
    let accents = lower.chars().filter(|c| "éèêàâçùûîôœ".contains(*c)).count().min(3);
    if count(FR_WORDS) + accents > count(EN_WORDS) { "fr" } else { "en" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sentences_keep_punctuation() {
        assert_eq!(split_sentences("Salut ! Ça va ?! Oui... bien"), ["Salut !", "Ça va ?!", "Oui...", "bien"]);
        assert_eq!(split_sentences("  "), Vec::<String>::new());
        assert_eq!(split_sentences("...bon"), ["bon"]);
        assert_eq!(speakable_sentences("Bon. - . Oui"), ["Bon.", "Oui"]);
    }

    #[test]
    fn hallucinations() {
        assert!(is_hallucination(" ... "));
        assert!(is_hallucination("Merci d'avoir  regardé cette vidéo !"));
        assert!(!is_hallucination("Merci."));
    }

    #[test]
    fn languages() {
        assert_eq!(detect_lang("Привет, как дела?"), "ru");
        assert_eq!(detect_lang("Where are you going?"), "en");
        assert_eq!(detect_lang("C'est très bien, on y va."), "fr");
        assert_eq!(detect_lang("123"), "en");
    }
}
