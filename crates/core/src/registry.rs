//! Catalogue des modèles : où ils sont, d'où ils viennent, sous quelle licence.

use std::path::{Path, PathBuf};

use crate::settings::{HeardLang, Lang, Settings, SttBackend, VadModel};

const SHERPA: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download";
/// Export maison d'OPUS-MT (tools/export_marian.py), publié avec l'application.
pub const TRANSLATION_BASE: &str = "https://github.com/DuncanCos/ia_vocal_app/releases/download/models-v1";

/// Un élément à télécharger : une archive .tar.bz2 (dossier) ou un fichier seul.
#[derive(Debug, PartialEq, Eq)]
pub struct Model {
    pub key: &'static str,
    pub label: &'static str,
    /// Dossier (ou fichier) dans le dossier des modèles.
    pub path: &'static str,
    /// Chemin de téléchargement ; .tar.bz2 = archive contenant un dossier `path`.
    /// Adresse complète = notre copie : sherpa-onnx a déjà republié ces fichiers sous le même nom.
    pub url: &'static str,
    pub size: u64,
    pub sha256: &'static str,
    pub license: &'static str,
}

macro_rules! model {
    ($key:literal, $label:literal, $path:literal, $url:literal, $size:literal, $sha:literal, $license:literal) => {
        Model { key: $key, label: $label, path: $path, url: $url, size: $size, sha256: $sha, license: $license }
    };
}

pub const MODELS: &[Model] = &[
    model!("parakeet", "Parakeet", "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8",
        "https://github.com/DuncanCos/ia_vocal_app/releases/download/models-v2/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2", 488140948,
        "45894326b0394a80b928be7f80dad937e94275acd0ebbd8de356c95f4d539f9d", "CC-BY-4.0"),
    model!("nemotron", "Nemotron", "sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-560ms-int8-2026-06-11",
        "asr-models/sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-560ms-int8-2026-06-11.tar.bz2", 475271763,
        "c6bf5e0df765f9d5b43bc9e0536d4b4b3e7d40bdf5ecf13e45f134c51c05ae3a", "NVIDIA Open Model License"),
    model!("canary", "Canary", "sherpa-onnx-nemo-canary-180m-flash-en-es-de-fr-int8",
        "asr-models/sherpa-onnx-nemo-canary-180m-flash-en-es-de-fr-int8.tar.bz2", 153692328,
        "7a38ed8b13f014ad632b09ff8d22e0c6f1359dd046af9235d281dfae841b9ab9", "CC-BY-4.0"),
    model!("kokoro", "Kokoro", "kokoro-multi-lang-v1_0",
        "https://github.com/DuncanCos/ia_vocal_app/releases/download/models-v2/kokoro-multi-lang-v1_0.tar.bz2", 349894751,
        "554078e536e7f426be00f3bda601307dbc26b3baa3607af962abe61fe167c25c", "Apache-2.0"),
    model!("inflect", "Inflect", "vits-inflect-en-micro-v2", "tts-models/vits-inflect-en-micro-v2.tar.bz2", 42956555,
        "ed3c594d9c49b6c64ffe27f4b368ea8a700bcc27ff80610771408ee81cd96574", "Apache-2.0"),
    model!("denis", "Denis", "vits-piper-ru_RU-denis-medium", "tts-models/vits-piper-ru_RU-denis-medium.tar.bz2", 67190991,
        "efa4c18e0b5e32b81d1b6df36b9d312831e5d545200e27848ef926a4cd930300", "CC0"),
    model!("irina", "Irina", "vits-piper-ru_RU-irina-medium", "tts-models/vits-piper-ru_RU-irina-medium.tar.bz2", 67153308,
        "1fc0f54e5e084fe287c07909f2f6e0ba6d857864cf800e3ab80286a4e8233008", "données : licence inconnue"),
    model!("dmitri", "Dmitri", "vits-piper-ru_RU-dmitri-medium", "tts-models/vits-piper-ru_RU-dmitri-medium.tar.bz2", 67188551,
        "c86d0803737de13d441923ff3b3f309482fab8d7af3ec85949942809eb9a3660", "CC0"),
    model!("ruslan", "Ruslan", "vits-piper-ru_RU-ruslan-medium", "tts-models/vits-piper-ru_RU-ruslan-medium.tar.bz2", 67210684,
        "0690b1cad01f86e8db9ba988af24898bdc1af774e23cb2e46b9c730269b6fd83", "CC-BY-NC-SA 4.0 (non commercial)"),
    model!("fr-en", "Français → anglais", "trad/opus-mt-fr-en", "", 101511136,
        "419191f19d4d1ae4d640162865945f921f77b85e7f37badfc8c1c8606d597b5c", "Apache-2.0"),
    model!("fr-ru", "Français → russe", "trad/opus-mt-fr-ru", "", 124612456,
        "7b644a132f63fd180898fb71f1de4049b374b79a3c39623d631c6a53697decd7", "Apache-2.0"),
    model!("en-fr", "Anglais → français", "trad/opus-mt-en-fr", "", 98790818,
        "87521f9701e5e3762934eb4a208369690ac001797c390f2f4900d4fb953f925a", "Apache-2.0"),
    model!("ru-fr", "Russe → français", "trad/opus-mt-ru-fr", "", 99036431,
        "ba654d447b3f4af59a43ab3c88671a414664b7f1bd8992ae815deb66846c9920", "Apache-2.0"),
    model!("silero", "Silero", "silero_vad.onnx", "asr-models/silero_vad.onnx", 643854,
        "9e2449e1087496d8d4caba907f23e0bd3f78d91fa552479bb9c23ac09cbb1fd6", "MIT"),
    model!("ten", "TEN", "ten-vad.onnx", "asr-models/ten-vad.onnx", 332211,
        "718cb7eef47e3cf5ddbe7e967a7503f46b8b469c0706872f494dfa921b486206", "Apache-2.0 avec conditions (TEN)"),
    model!("titanet", "TitaNet", "nemo_en_titanet_small.onnx",
        "speaker-recongition-models/nemo_en_titanet_small.onnx", 40257283,
        "ad4a1802485d8b34c722d2a9d04249662f2ece5d28a7a039063ca22f515a789e", "CC-BY-4.0"),
    model!("dpdfnet", "DPDFNet", "dpdfnet_baseline.onnx", "speech-enhancement-models/dpdfnet_baseline.onnx", 8791035,
        "debaf0e8893479fca91b8b4c1eae8db195aa8980ccc9012f5809fde2b738151a", "Apache-2.0"),
];

impl Model {
    pub fn get(key: &str) -> &'static Model {
        MODELS.iter().find(|m| m.key == key).unwrap_or_else(|| panic!("modèle inconnu : {key}"))
    }

    pub fn full_url(&self) -> String {
        if self.url.contains("://") {
            self.url.to_string()
        } else if self.path.starts_with("trad/") {
            format!("{TRANSLATION_BASE}/{}.tar.bz2", self.path.trim_start_matches("trad/"))
        } else {
            format!("{SHERPA}/{}", self.url)
        }
    }

    /// Pour l'interface : rayon, à quoi le modèle sert, et ce qui le distingue.
    pub fn notes(&self) -> (&'static str, &'static str, &'static str) {
        const STT: &str = "Comprendre la parole";
        const VOICE: &str = "Voix";
        const TRAD: &str = "Traduire";
        const TOOLS: &str = "Outils";
        match self.key {
            "parakeet" => (STT, "Reconnaissance précise", "La plus juste. Les sous-titres s'en servent toujours."),
            "nemotron" => (STT, "Reconnaissance rapide", "Écrit pendant que tu parles. Demande aussi la précise."),
            "canary" => (STT, "Reconnaissance légère", "Moitié moins de mémoire, un peu moins juste."),
            "kokoro" => (VOICE, "28 voix anglaises", "Femmes et hommes, accents américain et britannique."),
            "inflect" => (VOICE, "Voix anglaise rapide", "Une voix d'homme, trois fois plus rapide que les autres."),
            "denis" => (VOICE, "Voix russe, Denis", "Homme."),
            "irina" => (VOICE, "Voix russe, Irina", "Femme."),
            "dmitri" => (VOICE, "Voix russe, Dmitri", "Homme."),
            "ruslan" => (VOICE, "Voix russe, Ruslan", "Homme."),
            "fr-en" => (TRAD, "Français vers anglais", "Pour ce que tu dis."),
            "fr-ru" => (TRAD, "Français vers russe", "Pour ce que tu dis."),
            "en-fr" => (TRAD, "Anglais vers français", "Pour ce qu'on te dit."),
            "ru-fr" => (TRAD, "Russe vers français", "Pour ce qu'on te dit."),
            "silero" => (TOOLS, "Détection de parole", "Repère quand quelqu'un parle."),
            "ten" => (TOOLS, "Détection de parole réactive", "Réagit plus vite, moins fiable avec du bruit."),
            "titanet" => (TOOLS, "Reconnaître qui parle", "Donne une couleur à chaque voix."),
            "dpdfnet" => (TOOLS, "Atténuer le bruit", "Baisse la musique et le bruit de fond."),
            key => panic!("modèle sans description : {key}"),
        }
    }

    /// Place occupée sur le disque.
    pub fn disk(&self, models: &Path) -> u64 {
        fn walk(path: &Path) -> u64 {
            match std::fs::read_dir(path) {
                Ok(entries) => entries.flatten().map(|e| walk(&e.path())).sum(),
                Err(_) => std::fs::metadata(path).map_or(0, |m| m.len()),
            }
        }
        walk(&models.join(self.path))
    }

    pub fn is_archive(&self) -> bool {
        !self.path.ends_with(".onnx")
    }

    pub fn installed(&self, models: &Path) -> bool {
        models.join(self.path).exists()
    }
}

pub fn path(models: &Path, key: &str) -> PathBuf {
    models.join(Model::get(key).path)
}

pub fn stt_key(backend: SttBackend) -> &'static str {
    match backend {
        SttBackend::Parakeet => "parakeet",
        SttBackend::Nemotron => "nemotron",
        SttBackend::Canary => "canary",
    }
}

pub fn vad_key(model: VadModel) -> &'static str {
    match model {
        VadModel::Silero => "silero",
        VadModel::Ten => "ten",
    }
}

/// Voix Kokoro v1.0 : l'identifiant est le rang dans la liste.
pub const KOKORO_VOICES: &[&str] = &[
    "af_alloy", "af_aoede", "af_bella", "af_heart", "af_jessica", "af_kore", "af_nicole", "af_nova",
    "af_river", "af_sarah", "af_sky", "am_adam", "am_echo", "am_eric", "am_fenrir", "am_liam",
    "am_michael", "am_onyx", "am_puck", "am_santa", "bf_alice", "bf_emma", "bf_isabella", "bf_lily",
    "bm_daniel", "bm_fable", "bm_george", "bm_lewis",
];
pub const RUSSIAN_VOICES: &[&str] = &["denis", "irina", "dmitri", "ruslan"];

#[derive(Clone, Debug, serde::Serialize)]
pub struct Voice {
    pub id: &'static str,
    pub label: String,
    /// Modèle à installer pour cette voix.
    pub model: &'static str,
}

pub fn voices(lang: Lang) -> Vec<Voice> {
    let ids: Vec<&'static str> = match lang {
        Lang::En => KOKORO_VOICES.iter().copied().chain(["inflect"]).collect(),
        Lang::Ru => RUSSIAN_VOICES.to_vec(),
    };
    ids.into_iter().map(|id| Voice { id, label: voice_label(id), model: tts_key(lang, id) }).collect()
}

pub fn voice_label(id: &str) -> String {
    let (kind, name) = id.split_once('_').unwrap_or(("", id));
    let kind = match (kind, name) {
        ("af", _) => "femme, États-Unis",
        ("am", _) => "homme, États-Unis",
        ("bf", _) => "femme, Royaume-Uni",
        ("bm", _) => "homme, Royaume-Uni",
        (_, "inflect") => "homme, États-Unis, rapide",
        (_, "irina") => "femme",
        _ => "homme",
    };
    let mut name = name.to_string();
    if let Some(c) = name.get_mut(..1) {
        c.make_ascii_uppercase();
    }
    format!("{name} ({kind})")
}

/// Modèle de synthèse d'une voix.
pub fn tts_key(lang: Lang, voice: &str) -> &'static str {
    match lang {
        Lang::En if voice == "inflect" => "inflect",
        Lang::En => "kokoro",
        Lang::Ru => RUSSIAN_VOICES.iter().find(|v| **v == voice).copied().unwrap_or("denis"),
    }
}

pub fn mic_translation(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "fr-en",
        Lang::Ru => "fr-ru",
    }
}

/// Traductions utiles à l'écoute : (langue entendue, modèle).
pub fn listen_translations(heard: HeardLang) -> &'static [(&'static str, &'static str)] {
    match heard {
        HeardLang::Auto => &[("en", "en-fr"), ("ru", "ru-fr")],
        HeardLang::En => &[("en", "en-fr")],
        HeardLang::Ru => &[("ru", "ru-fr")],
        HeardLang::Fr => &[],
    }
}

/// Modèles nécessaires pour traduire ma voix.
pub fn mic_models(s: &Settings) -> Vec<&'static str> {
    let mut keys = vec![vad_key(s.vad), stt_key(s.stt)];
    if s.stt == SttBackend::Nemotron {
        keys.push("parakeet"); // mots isolés, voir stt.rs
    }
    keys.extend([mic_translation(s.lang), tts_key(s.lang, s.voice())]);
    keys
}

/// Modèles nécessaires à l'écoute.
pub fn listen_models(s: &Settings) -> Vec<&'static str> {
    let mut keys = vec!["silero", "parakeet"];
    keys.extend(listen_translations(s.listen_lang).iter().map(|(_, key)| *key));
    if s.voices {
        keys.push("titanet");
    }
    if s.denoise {
        keys.push("dpdfnet");
    }
    keys
}

pub fn missing(models: &Path, keys: &[&str]) -> Vec<&'static Model> {
    keys.iter().map(|k| Model::get(k)).filter(|m| !m.installed(models)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_model_is_described() {
        assert!(MODELS.iter().all(|m| !m.notes().1.is_empty() && !m.notes().2.is_empty()));
    }

    #[test]
    fn voices_have_labels_and_models() {
        assert_eq!(voice_label("af_heart"), "Heart (femme, États-Unis)");
        let ru = voices(Lang::Ru);
        assert!(ru.iter().all(|v| Model::get(v.model).key == v.id));
        assert_eq!(voices(Lang::En).len(), 29);
    }

    #[test]
    fn every_setting_has_its_models() {
        let mut s = Settings { stt: SttBackend::Nemotron, vad: VadModel::Ten, ..Default::default() };
        assert_eq!(mic_models(&s), ["ten", "nemotron", "parakeet", "fr-en", "kokoro"]);
        s.lang = Lang::Ru;
        s.voice_ru = "voix disparue".into();
        assert_eq!(*mic_models(&s).last().unwrap(), "denis");
        s.listen_lang = HeardLang::Fr;
        s.voices = false;
        assert_eq!(listen_models(&s), ["silero", "parakeet", "dpdfnet"]);
        for m in MODELS {
            assert!(m.full_url().starts_with("https://"));
        }
    }
}
