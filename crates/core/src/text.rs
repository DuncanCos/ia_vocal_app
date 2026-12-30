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

/// Sans majuscule ni ponctuation, pour comparer deux phrases.
pub fn bare(text: &str) -> String {
    let lower = text.to_lowercase().replace('’', "'");
    lower.split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '-')).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// « Sí, sí. » -> « Sí. » : les modèles répètent volontiers un mot seul.
fn undouble(source: &str, text: &str) -> Option<String> {
    let twice = |s: &str| {
        let s = bare(s);
        let words: Vec<&str> = s.split(' ').collect();
        let (a, b) = words.split_at(words.len() / 2);
        words.len() > 1 && a == b
    };
    if twice(source) || !twice(text) {
        return None;
    }
    let half = bare(text).split(' ').count() / 2;
    let end = text.split_whitespace().take(half).collect::<Vec<_>>().join(" ");
    let last = text.trim_end().chars().last().filter(|c| !c.is_alphanumeric());
    Some(end.trim_end_matches(|c: char| ",.!?…".contains(c)).to_string() + &last.map(String::from).unwrap_or_default())
}

/// « perche' » -> « perché », « C'e' » -> « C'è » : accents écrits à l'ancienne
/// dans les sous-titres italiens dont le modèle s'est inspiré.
fn italian_accents(text: &str) -> String {
    const CUT: &[&str] = &["po'", "mo'", "di'", "da'", "fa'", "va'", "sta'", "be'", "to'", "ca'"]; // vraies élisions
    let word = |w: &str| {
        let core = w.trim_end_matches(|c: char| ",.;:!?…".contains(c));
        let tail = &w[core.len()..];
        let lower = core.to_lowercase();
        let Some(stem) = core.strip_suffix('\'').filter(|s| !s.is_empty() && !CUT.contains(&lower.as_str()) && !w.starts_with('\'')) else {
            return w.to_string();
        };
        let acute = lower.ends_with("che'") || matches!(lower.as_str(), "ne'" | "se'");
        let mut chars = stem.chars();
        let accented = match chars.next_back() {
            Some('a') => 'à',
            Some('e') if acute => 'é',
            Some('e') => 'è',
            Some('E') => 'È',
            Some('i') => 'ì',
            Some('o') => 'ò',
            Some('u') => 'ù',
            _ => return w.to_string(),
        };
        format!("{}{accented}{tail}", chars.as_str())
    };
    text.split(' ').map(word).collect::<Vec<_>>().join(" ")
}

/// Retire les tics des modèles, appris sur des sous-titres de films.
pub fn tidy(source: &str, text: &str, lang: &str) -> String {
    let dash = |s: &str| s.trim_start().starts_with(['-', '–']);
    let mut out = text.trim();
    if dash(out) && !dash(source) {
        out = out.trim_start_matches(['-', '–', ' ']);
    }
    // « On y va ? » -> « Andiamo? - Sì. » : la réponse est inventée.
    if !source.contains(" - ") {
        if let Some(i) = ["? - ", "! - ", ". - "].iter().filter_map(|x| out.find(x)).min() {
            out = &out[..=i];
        }
    }
    let out = undouble(source, out).unwrap_or_else(|| out.to_string());
    if lang == "it" { italian_accents(&out) } else { out }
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
    fn model_habits_are_removed() {
        assert_eq!(tidy("Oui.", "Sí, sí.", "es"), "Sí.");
        assert_eq!(tidy("T'es où ?", "¿Dónde estás, dónde estás?", "es"), "¿Dónde estás?");
        assert_eq!(tidy("Quoi ?", "Cosa? Cosa?", "it"), "Cosa?");
        assert_eq!(tidy("Non, non.", "No, no.", "it"), "No, no."); // dit deux fois
        assert_eq!(tidy("On y va ?", "- Andiamo? - Sì.", "it"), "Andiamo?");
        assert_eq!(tidy("Va là-bas.", "Go over there - now.", "en"), "Go over there - now.");
        assert_eq!(tidy("Il y en a un.", "C'e' uno, perche' no?", "it"), "C'è uno, perché no?");
        assert_eq!(tidy("Un peu.", "Un po'.", "it"), "Un po'.");
        assert_eq!(tidy("Là.", "E' la citta' di Marco.", "it"), "È la città di Marco.");
        assert_eq!(tidy("Ouais.", "Yes.", "en"), "Yes.");
    }

    #[test]
    fn sentences_compare_without_punctuation() {
        assert_eq!(bare("L’addition, s'il vous plaît !"), "l'addition s'il vous plaît");
    }
}
