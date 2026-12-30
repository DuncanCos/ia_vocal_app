//! Réglages de l'utilisateur (un seul objet plat, enregistré en JSON) et
//! constantes qui en découlent.

use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

pub use crate::langs::Lang;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SttBackend {
    /// Parakeet TDT 0.6B v3 : détecte la langue seul.
    Parakeet,
    /// Nemotron 3.5 streaming : transcrit pendant qu'on parle.
    Nemotron,
    /// Canary 180M flash : plus léger, langue imposée.
    Canary,
    /// Cohere Transcribe 2.0 Nano : défaut, le plus juste ; langue imposée, pas de russe.
    Cohere,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VadModel {
    Silero,
    Ten,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    // --- ma voix ---
    pub lang: Lang,
    pub voice_en: String,
    pub voice_es: String,
    pub voice_de: String,
    pub voice_it: String,
    pub voice_pt: String,
    pub voice_ru: String,
    pub speed: f32,
    pub stt: SttBackend,
    pub vad: VadModel,
    pub threshold: f32,
    pub silence_ms: u32,
    /// Ne traduire que tant qu'une touche est tenue ; sur téléphone, le bouton de chacun.
    pub ptt: bool,
    pub ptt_key: String,
    /// Accélère un peu la voix quand des phrases attendent d'être lues.
    pub catch_up: bool,
    /// Rejoue la voix traduite sur la sortie par défaut.
    pub monitor: bool,
    /// Identifiant du micro ; vide = défaut du système.
    pub input_device: String,
    /// Identifiant de la sortie ; vide = câble virtuel.
    pub output_device: String,
    // --- écoute ---
    /// Programme écouté (« Discord.exe ») ; vide = tout le PC sauf IA Vocal.
    pub listen_target: String,
    /// Langues qu'on peut entendre ; aucune : on écoute du français, sans traduire.
    pub listen_langs: Vec<Lang>,
    pub listen_silence_ms: u32,
    pub overlay: bool,
    /// Sous-titres flottants en haut de l'écran plutôt qu'en bas.
    pub overlay_top: bool,
    /// Distance au bord, en % de la hauteur de l'écran.
    pub overlay_margin: u32,
    /// Taille des sous-titres flottants, en %.
    pub overlay_size: u32,
    pub voices: bool,
    pub denoise: bool,
}

/// Téléphone : on parle à quelqu'un en face, avec moins de mémoire et de calcul.
const PHONE: bool = cfg!(any(target_os = "android", target_os = "ios"));

impl Default for Settings {
    fn default() -> Self {
        Self {
            lang: Lang::En,
            voice_en: if PHONE { "inflect" } else { "af_heart" }.into(),
            voice_es: "claude".into(),
            voice_de: "thorsten".into(),
            voice_it: "paola".into(),
            voice_pt: "faber".into(),
            voice_ru: "denis".into(),
            speed: 1.0,
            stt: SttBackend::Cohere,
            vad: VadModel::Silero,
            threshold: 0.5,
            silence_ms: if PHONE { 500 } else { 300 },
            ptt: false,
            ptt_key: "f8".into(),
            catch_up: true,
            monitor: false,
            input_device: String::new(),
            output_device: String::new(),
            listen_target: String::new(),
            listen_langs: vec![Lang::En],
            listen_silence_ms: 500,
            overlay: true,
            overlay_top: false,
            overlay_margin: 8,
            overlay_size: 100,
            voices: !PHONE,
            denoise: !PHONE,
        }
    }
}

/// Réglages d'avant la 0.4 : une seule langue entendue, ou « auto ».
pub fn migrate(values: &mut Map<String, Value>) {
    if let Some(old) = values.remove("listen_lang") {
        let langs = match old.as_str() {
            Some("auto") => json!(["en", "ru"]),
            Some("fr") => json!([]),
            _ => json!([old]),
        };
        values.entry("listen_langs").or_insert(langs);
    }
}

impl Settings {
    /// Fichier absent ou illisible : réglages par défaut (jamais d'erreur).
    pub fn load(path: &Path) -> Self {
        match std::fs::read(path) {
            Ok(raw) => serde_json::from_slice::<Map<String, Value>>(&raw)
                .and_then(|mut values| {
                    migrate(&mut values);
                    serde_json::from_value::<Self>(Value::Object(values))
                })
                .unwrap_or_else(|e| {
                    log::warn!("réglages illisibles ({}) : {e}", path.display());
                    Self::default()
                })
                .sane(),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        write_atomic(path, &serde_json::to_vec_pretty(self)?)
    }

    /// Ramène les valeurs d'un fichier modifié à la main dans des bornes utilisables.
    pub fn sane(mut self) -> Self {
        let clamp = |v: f32, lo: f32, hi: f32, def: f32| if v.is_finite() { v.clamp(lo, hi) } else { def };
        self.speed = clamp(self.speed, 0.6, 1.6, 1.0);
        self.threshold = clamp(self.threshold, 0.1, 0.95, 0.5);
        self.silence_ms = self.silence_ms.clamp(50, 2000);
        self.listen_silence_ms = self.listen_silence_ms.clamp(100, 2000);
        self.overlay_margin = self.overlay_margin.min(80);
        self.overlay_size = self.overlay_size.clamp(60, 200);
        self.listen_langs.sort();
        self.listen_langs.dedup();
        self
    }

    /// Faut-il redémarrer (ma voix, l'écoute) pour passer de `old` à ces réglages ?
    pub fn restarts(&self, old: &Self) -> (bool, bool) {
        let mic = |s: &Self| {
            let vad = (s.vad, s.threshold.to_bits(), s.silence_ms, s.ptt, s.ptt_key.clone());
            let voice = (s.lang, s.voice().to_string(), s.speed.to_bits(), s.catch_up);
            (s.mic_stt(), vad, voice, s.monitor, s.input_device.clone(), s.output_device.clone())
        };
        let listen = |s: &Self| {
            (s.listen_target.clone(), s.listen_langs.clone(), s.listen_silence_ms, s.voices, s.denoise, PHONE && s.ptt, s.listen_stt())
        };
        (mic(self) != mic(old), listen(self) != listen(old))
    }

    /// Reconnaissance de ma voix. Sur téléphone, face à un russophone, Parakeet sert aux
    /// deux : la mémoire ne suffirait pas pour Cohere en plus.
    pub fn mic_stt(&self) -> SttBackend {
        self.mic_stt_on(PHONE)
    }

    fn mic_stt_on(&self, phone: bool) -> SttBackend {
        match self.stt {
            SttBackend::Cohere if phone && self.lang == Lang::Ru => SttBackend::Parakeet,
            stt => stt,
        }
    }

    /// Reconnaissance de l'écoute et langue parlée. Cohere quand on sait d'avance ce
    /// qu'on va entendre ; sinon Parakeet, qui devine la langue et connaît le russe.
    pub fn listen_stt(&self) -> (SttBackend, &'static str) {
        match self.listen_langs[..] {
            _ if self.stt != SttBackend::Cohere => (SttBackend::Parakeet, "fr"),
            [] => (SttBackend::Cohere, "fr"),
            [lang] if lang != Lang::Ru => (SttBackend::Cohere, lang.code()),
            _ => (SttBackend::Parakeet, "fr"),
        }
    }

    pub fn voice(&self) -> &str {
        match self.lang {
            Lang::En => &self.voice_en,
            Lang::Es => &self.voice_es,
            Lang::De => &self.voice_de,
            Lang::It => &self.voice_it,
            Lang::Pt => &self.voice_pt,
            Lang::Ru => &self.voice_ru,
        }
    }
}

/// Écriture atomique : un plantage ne laisse pas un fichier à moitié écrit.
pub fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

pub const SAMPLE_RATE: u32 = 16_000;
/// 32 ms à 16 kHz (fenêtre de Silero).
pub const FRAME: usize = 512;

/// Réglages du découpage en phrases, pour le micro ou pour l'écoute.
#[derive(Clone, Debug, PartialEq)]
pub struct VadConfig {
    pub model: VadModel,
    pub threshold: f32,
    pub min_silence_ms: u32,
    pub pre_roll_ms: u32,
    pub max_segment_ms: u32,
    pub min_speech_ms: u32,
}

impl VadConfig {
    pub fn mic(s: &Settings) -> Self {
        Self {
            model: s.vad,
            threshold: s.threshold,
            min_silence_ms: s.silence_ms,
            pre_roll_ms: 200,
            max_segment_ms: 12_000,
            min_speech_ms: 250,
        }
    }

    /// Écoute : toujours Silero (TEN réagit plus tard en fin de phrase et
    /// s'effondre avec de la musique), avec son propre seuil.
    pub fn listen(s: &Settings) -> Self {
        Self {
            model: VadModel::Silero,
            threshold: 0.6,
            min_silence_ms: s.listen_silence_ms,
            max_segment_ms: 8_000,
            ..Self::mic(s)
        }
    }
}

/// Fils de calcul par étage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Threads {
    pub stt: i32,
    pub translation: usize,
    pub tts: i32,
}

impl Threads {
    /// Valeurs mesurées par processeur ; le nombre de cœurs ne suffit pas (ces
    /// deux-là ont 6 cœurs / 12 fils et des optimums différents).
    pub fn for_cpu(name: &str, logical: usize) -> Self {
        let name = name.to_lowercase();
        if name.contains("ryzen 5 7640u") {
            return Self { stt: 3, translation: 2, tts: 6 };
        }
        if name.contains("i5-12400") {
            return Self { stt: 3, translation: 1, tts: 4 };
        }
        let limit = (logical / 2).max(1);
        Self { stt: 3.min(limit) as i32, translation: 1, tts: 4.min(limit) as i32 }
    }

    pub fn detect() -> Self {
        let logical = std::thread::available_parallelism().map_or(1, |n| n.get());
        Self::for_cpu(&cpu_name(), logical)
    }
}

#[cfg(target_arch = "x86_64")]
fn cpu_name() -> String {
    use std::arch::x86_64::__cpuid;
    // Nom commercial : fonctions étendues 0x80000002 à 0x80000004.
    #[allow(unused_unsafe)]
    unsafe {
        if __cpuid(0x8000_0000).eax < 0x8000_0004 {
            return String::new();
        }
        let mut raw = Vec::with_capacity(48);
        for leaf in 0x8000_0002u32..=0x8000_0004 {
            let r = __cpuid(leaf);
            for reg in [r.eax, r.ebx, r.ecx, r.edx] {
                raw.extend_from_slice(&reg.to_le_bytes());
            }
        }
        String::from_utf8_lossy(&raw).trim_matches(['\0', ' ']).to_string()
    }
}

#[cfg(not(target_arch = "x86_64"))]
fn cpu_name() -> String {
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn threads() {
        let t = |stt, translation, tts| Threads { stt, translation, tts };
        assert_eq!(Threads::for_cpu("AMD Ryzen 5 7640U w/ Radeon 760M Graphics", 12), t(3, 2, 6));
        assert_eq!(Threads::for_cpu("12th Gen Intel(R) Core(TM) i5-12400F", 12), t(3, 1, 4));
        assert_eq!(Threads::for_cpu("", 4), t(2, 1, 2));
        assert_eq!(Threads::for_cpu("", 1), t(1, 1, 1));
    }

    #[test]
    fn only_useful_restarts() {
        let old = Settings::default();
        let with = |f: fn(&mut Settings)| {
            let mut s = old.clone();
            f(&mut s);
            s.restarts(&old)
        };
        assert_eq!(with(|s| s.voice_ru = "irina".into()), (false, false)); // autre langue
        assert_eq!(with(|s| s.overlay_margin = 20), (false, false));
        assert_eq!(with(|s| s.speed = 1.2), (true, false));
        assert_eq!(with(|s| s.denoise = false), (false, true));
        assert_eq!(with(|s| s.stt = SttBackend::Canary), (true, true)); // l'écoute repasse à Parakeet
    }

    #[test]
    fn listening_uses_the_best_ear_for_the_language() {
        let ear = |stt, langs: &[Lang]| Settings { stt, listen_langs: langs.to_vec(), ..Default::default() }.listen_stt();
        assert_eq!(ear(SttBackend::Cohere, &[Lang::De]), (SttBackend::Cohere, "de"));
        assert_eq!(ear(SttBackend::Cohere, &[]), (SttBackend::Cohere, "fr"));
        assert_eq!(ear(SttBackend::Cohere, &[Lang::Ru]).0, SttBackend::Parakeet);
        assert_eq!(ear(SttBackend::Cohere, &[Lang::En, Lang::Es]).0, SttBackend::Parakeet);
        assert_eq!(ear(SttBackend::Canary, &[Lang::De]).0, SttBackend::Parakeet);
        let mic = |lang, phone| Settings { lang, ..Default::default() }.mic_stt_on(phone);
        assert_eq!((mic(Lang::Ru, true), mic(Lang::Ru, false)), (SttBackend::Parakeet, SttBackend::Cohere));
        assert_eq!(mic(Lang::Es, true), SttBackend::Cohere);
    }

    #[test]
    fn settings_survive_unknown_and_bad_values() {
        let dir = std::env::temp_dir().join(format!("iav-settings-{}", std::process::id()));
        let path = dir.join("settings.json");
        assert_eq!(Settings::load(&path), Settings::default());
        write_atomic(&path, br#"{"lang":"ru","speed":9,"inconnu":1}"#).unwrap();
        let s = Settings::load(&path);
        assert_eq!((s.lang, s.speed), (Lang::Ru, 1.6));
        for (old, langs) in [("auto", vec![Lang::En, Lang::Ru]), ("ru", vec![Lang::Ru]), ("fr", vec![])] {
            write_atomic(&path, format!(r#"{{"listen_lang":"{old}","speed":1.2}}"#).as_bytes()).unwrap();
            let s = Settings::load(&path);
            assert_eq!((s.listen_langs, s.speed), (langs, 1.2), "ancien réglage « {old} »");
        }
        write_atomic(&path, b"pas du json").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
