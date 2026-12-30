//! Synthèse vocale : Kokoro ou Inflect (anglais), Piper (russe). Chaque phrase
//! part à la lecture dès qu'elle est prête.

use std::path::Path;
use std::time::Instant;

use anyhow::{bail, ensure, Context, Result};
use sherpa_onnx::{
    GenerationConfig, OfflineTts, OfflineTtsConfig, OfflineTtsKokoroModelConfig, OfflineTtsModelConfig,
    OfflineTtsVitsModelConfig,
};

use crate::pipeline::{ms, AudioChunk, Segment};
use crate::registry::KOKORO_VOICES;
use crate::text::speakable_sentences;

pub struct Synthesizer {
    tts: OfflineTts,
    kokoro: bool,
}

/// Les voix britanniques (« bf_… », « bm_… ») demandent un autre lexique.
pub fn is_british(voice: &str) -> bool {
    voice.starts_with("bf_") || voice.starts_with("bm_")
}

fn first_onnx(dir: &Path) -> Result<String> {
    let mut found: Vec<_> = std::fs::read_dir(dir)?
        .flatten()
        .map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|e| e == "onnx"))
        .collect();
    found.sort();
    match found.first() {
        Some(p) => Ok(p.to_string_lossy().into_owned()),
        None => bail!("modèle de voix introuvable dans {}", dir.display()),
    }
}

impl Synthesizer {
    /// `key` : clé du catalogue (« kokoro », « inflect », « denis »…).
    pub fn load(key: &str, dir: &Path, british: bool, threads: i32) -> Result<Self> {
        ensure!(dir.exists(), "modèle introuvable : {}", dir.display());
        let file = |name: &str| Some(dir.join(name).to_string_lossy().into_owned());
        let kokoro = key == "kokoro";
        let mut model = OfflineTtsModelConfig { num_threads: threads, ..Default::default() };
        if kokoro {
            model.kokoro = OfflineTtsKokoroModelConfig {
                model: Some(first_onnx(dir)?),
                voices: file("voices.bin"),
                tokens: file("tokens.txt"),
                data_dir: file("espeak-ng-data"),
                lexicon: file(if british { "lexicon-gb-en.txt" } else { "lexicon-us-en.txt" }),
                // « en » : l'anglais britannique d'espeak ; sherpa refuse « en-gb ».
                lang: Some(if british { "en" } else { "en-us" }.into()),
                ..Default::default()
            };
        } else {
            model.vits = OfflineTtsVitsModelConfig {
                model: Some(first_onnx(dir)?),
                tokens: file("tokens.txt"),
                data_dir: file("espeak-ng-data"),
                ..Default::default()
            };
        }
        let config = OfflineTtsConfig { model, max_num_sentences: 1, ..Default::default() };
        let tts = OfflineTts::create(&config).context("chargement de la synthèse vocale")?;
        let s = Self { tts, kokoro };
        let hello = if kokoro || key == "inflect" { "Hello, this is a warm up." } else { "Привет." };
        s.say(hello, "", 1.0)?;
        Ok(s)
    }

    pub fn sample_rate(&self) -> u32 {
        self.tts.sample_rate() as u32
    }

    pub fn say(&self, text: &str, voice: &str, speed: f32) -> Result<Vec<f32>> {
        let sid = if self.kokoro { KOKORO_VOICES.iter().position(|v| *v == voice).unwrap_or(3) } else { 0 };
        let config = GenerationConfig { sid: sid as i32, speed, ..Default::default() };
        let audio = self
            .tts
            .generate_with_config(text, &config, None::<fn(&[f32], f32) -> bool>)
            .with_context(|| format!("synthèse de « {text} »"))?;
        Ok(audio.samples().to_vec())
    }

    /// Synthétise la traduction phrase par phrase et envoie chaque morceau.
    /// `speed` est relu à chaque phrase (rattrapage du retard).
    pub fn process(&self, mut seg: Segment, voice: &str, speed: &dyn Fn() -> f32, emit: &mut dyn FnMut(AudioChunk)) {
        let t0 = Instant::now();
        let sentences = speakable_sentences(&seg.dst_text);
        let mut first = true;
        for sentence in &sentences {
            let samples = match self.say(sentence, voice, speed()) {
                Ok(s) if !s.is_empty() => s,
                Ok(_) => continue,
                Err(e) => {
                    log::error!("{e:#}");
                    continue;
                }
            };
            let first_of = first.then(|| {
                seg.tts_ms = ms(t0);
                seg.clone()
            });
            first = false;
            emit(AudioChunk { first_of, samples, sample_rate: self.sample_rate() });
        }
    }
}
