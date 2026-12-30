//! Catalogue des modèles : où ils sont, d'où ils viennent, sous quelle licence.

use std::path::{Path, PathBuf};

use crate::langs::Lang;
use crate::settings::{Settings, SttBackend, VadModel};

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

/// Anciens dossiers, effacés une fois leur remplaçant installé : (clé, dossier).
pub const RETIRED: &[(&str, &str)] = &[("fr-ru", "trad/opus-mt-fr-ru"), ("ru-fr", "trad/opus-mt-ru-fr")];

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
    model!("cohere", "Cohere Nano", "sherpa-onnx-cohere-transcribe-2.0-nano-int8",
        "https://github.com/DuncanCos/ia_vocal_app/releases/download/models-v4/sherpa-onnx-cohere-transcribe-2.0-nano-int8.tar.bz2", 453552796,
        "7f22cbcc0d8cd15e62b37e964f7babc1e22e03f1021ea473c55e1fb32c049474", "Apache-2.0"),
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
    model!("claude", "Claude", "vits-piper-es_MX-claude-high", "tts-models/vits-piper-es_MX-claude-high.tar.bz2", 67207890,
        "ec33fb689c248fe64810aab564cba97babf0f506672cfd404928d46e751a4721", "Apache-2.0"),
    model!("davefx", "Davefx", "vits-piper-es_ES-davefx-medium", "tts-models/vits-piper-es_ES-davefx-medium.tar.bz2", 67184952,
        "a3f6beb54a9cb893279f72978a22f807a4d9fc9c7848157b524d5cc7b7f58b22", "CC0"),
    model!("kerstin", "Kerstin", "vits-piper-de_DE-kerstin-low", "tts-models/vits-piper-de_DE-kerstin-low.tar.bz2", 67107768,
        "4bfe121d5f690a3b87acecd7ae1e70b48f4589ce6ae9f45a1809e6eb19fad97b", "CC0"),
    model!("thorsten", "Thorsten", "vits-piper-de_DE-thorsten-medium", "tts-models/vits-piper-de_DE-thorsten-medium.tar.bz2", 67214254,
        "50487d9c95fdf2191f31d2588569381063ba1591dcd4c7d4bdd30f12b2191714", "CC0"),
    model!("paola", "Paola", "vits-piper-it_IT-paola-medium", "tts-models/vits-piper-it_IT-paola-medium.tar.bz2", 67221173,
        "7541f75778afa164e44e34baaef63befad7698595df26a95ca944b63ef1a16b4", "CC0"),
    model!("riccardo", "Riccardo", "vits-piper-it_IT-riccardo-x_low", "tts-models/vits-piper-it_IT-riccardo-x_low.tar.bz2", 26496614,
        "8ad0791558ae2b3e96054fc5756ae3ae2f6457fb1765bc01f43bbab85e0a7021", "M-AILABS (libre, avec mention)"),
    model!("faber", "Faber", "vits-piper-pt_BR-faber-medium", "tts-models/vits-piper-pt_BR-faber-medium.tar.bz2", 67183065,
        "7add3f923ad6bc25ca8a192805fd1a64d1b3893e4611c4a9719545a825039a83", "CC0"),
    model!("tugao", "Tugão", "vits-piper-pt_PT-tugao-medium", "tts-models/vits-piper-pt_PT-tugao-medium.tar.bz2", 67195014,
        "6b4f0a7bfc957bef26d6ac0703a8fa1ba659c8ab2df8b294f20206551859070c", "CC0"),
    model!("fr-en", "Français → anglais", "trad/opus-mt-fr-en", "", 101511136,
        "419191f19d4d1ae4d640162865945f921f77b85e7f37badfc8c1c8606d597b5c", "Apache-2.0"),
    model!("fr-ru", "Français → russe", "trad/opus-mt-tc-big-fr-zle",
        "https://github.com/DuncanCos/ia_vocal_app/releases/download/models-v4/opus-mt-tc-big-fr-zle.tar.bz2", 257875412,
        "fb974ebab700e70d5c1dd83247a74419df1b5828c92bb7b51e3057a7282a1ca7", "CC-BY-4.0"),
    model!("en-fr", "Anglais → français", "trad/opus-mt-en-fr", "", 98790818,
        "87521f9701e5e3762934eb4a208369690ac001797c390f2f4900d4fb953f925a", "Apache-2.0"),
    model!("ru-fr", "Russe → français", "trad/opus-mt-tc-big-zle-fr",
        "https://github.com/DuncanCos/ia_vocal_app/releases/download/models-v4/opus-mt-tc-big-zle-fr.tar.bz2", 259280600,
        "68a066ea636a5cb89a54012ef76c4be9935de89bb0baec3de5e91f99431befef", "CC-BY-4.0"),
    model!("romanes", "OPUS-MT", "trad/opus-mt-tc-big-itc-itc",
        "https://github.com/DuncanCos/ia_vocal_app/releases/download/models-v3/opus-mt-tc-big-itc-itc.tar.bz2", 267382254,
        "a384914264be72505cb35d9869c2016522cd550683afbfad9f8896d014671040", "CC-BY-4.0"),
    model!("fr-de", "Français → allemand", "trad/opus-mt-fr-de",
        "https://github.com/DuncanCos/ia_vocal_app/releases/download/models-v3/opus-mt-fr-de.tar.bz2", 106020940,
        "01c1c65723db5f2a17c10401bf0cb63e5ddc4f2c0658db1ac8665523b2e81ca1", "Apache-2.0"),
    model!("de-fr", "Allemand → français", "trad/opus-mt-de-fr",
        "https://github.com/DuncanCos/ia_vocal_app/releases/download/models-v3/opus-mt-de-fr.tar.bz2", 109611752,
        "e5c9ac271529dadd9b99bdd7a47d8fe3c68f21569e358d7e91a9a3653080adb5", "Apache-2.0"),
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
            "parakeet" => (STT, "Reconnaissance précise", "Devine la langue : les sous-titres s'en servent pour plusieurs langues à la fois, et pour le russe."),
            "nemotron" => (STT, "Reconnaissance rapide", "Écrit pendant que tu parles. Demande aussi la précise."),
            "cohere" => (STT, "Reconnaissance attentive", "La plus juste, même quand tu articules peu ou qu'il y a du bruit."),
            "canary" => (STT, "Reconnaissance légère", "Moitié moins de mémoire, un peu moins juste."),
            "kokoro" => (VOICE, "28 voix anglaises", "Femmes et hommes, accents américain et britannique."),
            "inflect" => (VOICE, "Voix anglaise rapide", "Une voix d'homme, trois fois plus rapide que les autres."),
            "denis" => (VOICE, "Voix russe, Denis", "Homme."),
            "irina" => (VOICE, "Voix russe, Irina", "Femme."),
            "dmitri" => (VOICE, "Voix russe, Dmitri", "Homme."),
            "ruslan" => (VOICE, "Voix russe, Ruslan", "Homme."),
            "claude" => (VOICE, "Voix espagnole, Claude", "Femme, accent du Mexique."),
            "davefx" => (VOICE, "Voix espagnole, Davefx", "Homme, accent d'Espagne."),
            "kerstin" => (VOICE, "Voix allemande, Kerstin", "Femme."),
            "thorsten" => (VOICE, "Voix allemande, Thorsten", "Homme."),
            "paola" => (VOICE, "Voix italienne, Paola", "Femme."),
            "riccardo" => (VOICE, "Voix italienne, Riccardo", "Homme."),
            "faber" => (VOICE, "Voix portugaise, Faber", "Homme, accent du Brésil."),
            "tugao" => (VOICE, "Voix portugaise, Tugão", "Accent du Portugal."),
            "romanes" => (TRAD, "Espagnol, italien, portugais", "Vers le français et depuis le français. Un seul fichier pour les trois langues."),
            "fr-de" => (TRAD, "Français vers allemand", "Pour ce que tu dis."),
            "de-fr" => (TRAD, "Allemand vers français", "Pour ce qu'on te dit."),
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
        SttBackend::Cohere => "cohere",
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

#[derive(Clone, Debug, serde::Serialize)]
pub struct Voice {
    pub id: &'static str,
    pub label: String,
    /// Modèle à installer pour cette voix.
    pub model: &'static str,
}

pub fn voices(lang: Lang) -> Vec<Voice> {
    if lang == Lang::En {
        let ids = KOKORO_VOICES.iter().copied().chain(["inflect"]);
        return ids.map(|id| Voice { id, label: english_label(id), model: tts_key(lang, id) }).collect();
    }
    let label = |id: &str, kind: &str| format!("{} ({kind})", Model::get(id).label);
    lang.get().voices.iter().map(|(id, kind)| Voice { id, label: label(id, kind), model: id }).collect()
}

fn english_label(id: &str) -> String {
    let (kind, name) = id.split_once('_').unwrap_or(("", id));
    let kind = match kind {
        "af" => "femme, États-Unis",
        "am" => "homme, États-Unis",
        "bf" => "femme, Royaume-Uni",
        "bm" => "homme, Royaume-Uni",
        _ => "homme, États-Unis, rapide",
    };
    let mut name = name.to_string();
    if let Some(c) = name.get_mut(..1) {
        c.make_ascii_uppercase();
    }
    format!("{name} ({kind})")
}

/// Modèle de synthèse d'une voix ; une voix disparue du catalogue laisse place à la première.
pub fn tts_key(lang: Lang, voice: &str) -> &'static str {
    match lang {
        Lang::En if voice == "inflect" => "inflect",
        Lang::En => "kokoro",
        _ => {
            let voices = lang.get().voices;
            voices.iter().find(|(id, _)| *id == voice).unwrap_or(&voices[0]).0
        }
    }
}

/// Modèles nécessaires pour traduire ma voix.
pub fn mic_models(s: &Settings) -> Vec<&'static str> {
    let mut keys = vec![vad_key(s.vad), stt_key(s.mic_stt())];
    if s.stt == SttBackend::Nemotron {
        keys.push("parakeet"); // mots isolés, voir stt.rs
    }
    keys.extend([s.lang.get().to.model, tts_key(s.lang, s.voice())]);
    keys
}

/// Modèles nécessaires à l'écoute.
pub fn listen_models(s: &Settings) -> Vec<&'static str> {
    let mut keys = vec!["silero", stt_key(s.listen_stt().0)];
    for lang in &s.listen_langs {
        let model = lang.get().from.model;
        if !keys.contains(&model) {
            keys.push(model); // un modèle peut servir à plusieurs langues
        }
    }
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
    use crate::langs::LANGUAGES;

    #[test]
    fn every_model_is_described() {
        assert!(MODELS.iter().all(|m| !m.notes().1.is_empty() && !m.notes().2.is_empty()));
    }

    #[test]
    fn voices_have_labels_and_models() {
        assert_eq!(english_label("af_heart"), "Heart (femme, États-Unis)");
        for l in LANGUAGES {
            let own = voices(l.lang);
            assert!(own.iter().all(|v| v.model == tts_key(l.lang, v.id) && v.label.contains(" (")));
            for route in [l.to, l.from] {
                assert_eq!(Model::get(route.model).notes().0, "Traduire");
            }
        }
        assert_eq!(voices(Lang::En).len(), 29);
    }

    #[test]
    fn every_setting_has_its_models() {
        let mut s = Settings { stt: SttBackend::Nemotron, vad: VadModel::Ten, ..Default::default() };
        assert_eq!(mic_models(&s), ["ten", "nemotron", "parakeet", "fr-en", "kokoro"]);
        s.lang = Lang::Ru;
        s.voice_ru = "voix disparue".into();
        assert_eq!(*mic_models(&s).last().unwrap(), "denis");
        s.listen_langs = vec![Lang::Es, Lang::De, Lang::It];
        assert_eq!(listen_models(&s), ["silero", "parakeet", "romanes", "de-fr", "titanet", "dpdfnet"]);
        s.listen_langs.clear();
        s.voices = false;
        assert_eq!(listen_models(&s), ["silero", "parakeet", "dpdfnet"]);
        for m in MODELS {
            assert!(m.full_url().starts_with("https://"));
        }
    }
}
