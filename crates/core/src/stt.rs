//! Reconnaissance vocale : Cohere (défaut), Parakeet, Canary, ou Nemotron en continu.
//!
//! Cohere connaît la langue de chaque phrase, on la lui donne ; Parakeet la devine.
//!
//! Nemotron décode par blocs de 560 ms pendant qu'on parle : à la fin de la
//! phrase il ne reste qu'un ou deux blocs. Il ne sort rien sur un mot isolé
//! (« Oui », « Attends ») : sous `SHORT_S`, ou si le texte sort vide, Parakeet
//! prend le relais.

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use anyhow::{bail, ensure, Context, Result};
use parking_lot::Mutex;
use sherpa_onnx::{
    OfflineCanaryModelConfig, OfflineCohereTranscribeModelConfig, OfflineRecognizer, OfflineRecognizerConfig, OfflineTransducerModelConfig,
    OnlineRecognizer, OnlineRecognizerConfig, OnlineStream, OnlineTransducerModelConfig,
};

use crate::pipeline::{ms, Segment, SttItem};
use crate::settings::{SttBackend, SAMPLE_RATE};
use crate::text::is_hallucination;

const RATE: i32 = SAMPLE_RATE as i32;
/// Silence ajouté en fin de phrase en continu : un bloc n'est décodé que
/// complet. Avec 0,5 s, des fins de phrase étaient coupées.
const TAIL: usize = SAMPLE_RATE as usize * 7 / 10;
const SHORT_S: f32 = 1.5;
/// Silence ajouté pour Cohere : sherpa-onnx limite le nombre de mots à la durée
/// de l'audio, et coupait la fin des phrases courtes.
const COHERE_TAIL: usize = SAMPLE_RATE as usize * 3 / 2;
/// La langue parlée au micro.
pub const SPOKEN: &str = "fr";

enum Engine {
    Offline(OfflineRecognizer),
    Online(OnlineRecognizer),
}

pub struct Transcriber {
    engine: Engine,
    /// Échantillons de silence à ajouter après la phrase.
    tail: usize,
    /// Micro et écoute partagent Parakeet : un décodage à la fois, sinon les
    /// deux se disputent les cœurs.
    lock: Mutex<()>,
}

/// `encoder.int8.onnx` si présent, sinon `encoder.onnx`.
fn pick(dir: &Path, stem: &str) -> Result<Option<String>> {
    for name in [format!("{stem}.int8.onnx"), format!("{stem}.onnx")] {
        let path = dir.join(name);
        if path.exists() {
            return Ok(Some(path.to_string_lossy().into_owned()));
        }
    }
    bail!("{stem}.onnx introuvable dans {}", dir.display())
}

impl Transcriber {
    pub fn load(backend: SttBackend, dir: &Path, threads: i32) -> Result<Self> {
        ensure!(dir.exists(), "modèle introuvable : {}", dir.display());
        let tokens = Some(dir.join("tokens.txt").to_string_lossy().into_owned());
        let engine = if backend == SttBackend::Nemotron {
            let mut c = OnlineRecognizerConfig::default();
            c.model_config.transducer = OnlineTransducerModelConfig {
                encoder: pick(dir, "encoder")?,
                decoder: pick(dir, "decoder")?,
                joiner: pick(dir, "joiner")?,
            };
            c.model_config.tokens = tokens;
            c.model_config.num_threads = threads;
            Engine::Online(OnlineRecognizer::create(&c).context("chargement de la reconnaissance vocale")?)
        } else {
            let mut c = OfflineRecognizerConfig::default();
            c.model_config.tokens = tokens;
            c.model_config.num_threads = threads;
            if backend == SttBackend::Parakeet {
                c.model_config.model_type = Some("nemo_transducer".into());
                c.model_config.transducer = OfflineTransducerModelConfig {
                    encoder: pick(dir, "encoder")?,
                    decoder: pick(dir, "decoder")?,
                    joiner: pick(dir, "joiner")?,
                };
            } else if backend == SttBackend::Cohere {
                c.model_config.cohere_transcribe = OfflineCohereTranscribeModelConfig {
                    encoder: pick(dir, "encoder")?,
                    decoder: pick(dir, "decoder")?,
                    language: Some(SPOKEN.into()),
                    use_punct: true,
                    use_itn: false,
                };
            } else {
                c.model_config.canary = OfflineCanaryModelConfig {
                    encoder: pick(dir, "encoder")?,
                    decoder: pick(dir, "decoder")?,
                    src_lang: Some(SPOKEN.into()),
                    tgt_lang: Some(SPOKEN.into()),
                    use_pnc: true,
                };
            }
            Engine::Offline(OfflineRecognizer::create(&c).context("chargement de la reconnaissance vocale")?)
        };
        let tail = if backend == SttBackend::Cohere { COHERE_TAIL } else { 0 };
        let t = Self { engine, tail, lock: Mutex::new(()) };
        // Échauffement : bruit très faible, le premier calcul est toujours lent.
        t.transcribe(&(0..RATE).map(|i| ((i * 7919) % 101 - 50) as f32 * 1e-4).collect::<Vec<_>>(), SPOKEN);
        Ok(t)
    }

    pub fn streaming(&self) -> bool {
        matches!(self.engine, Engine::Online(_))
    }

    /// `lang` : langue parlée, pour Cohere ; les autres l'ignorent.
    pub fn transcribe(&self, audio: &[f32], lang: &str) -> String {
        match &self.engine {
            Engine::Offline(rec) => {
                let stream = rec.create_stream();
                if self.tail > 0 {
                    stream.set_option("language", lang);
                    stream.accept_waveform(RATE, &[audio, &vec![0.0; self.tail]].concat());
                } else {
                    stream.accept_waveform(RATE, audio);
                }
                let _one = self.lock.lock();
                rec.decode(&stream);
                stream.get_result().map(|r| r.text.trim().to_string()).unwrap_or_default()
            }
            Engine::Online(rec) => {
                let stream = self.open(rec);
                stream.accept_waveform(RATE, audio);
                self.close(rec, stream)
            }
        }
    }

    fn open(&self, rec: &OnlineRecognizer) -> OnlineStream {
        let stream = rec.create_stream();
        stream.set_option("language", SPOKEN);
        stream
    }

    fn decode(&self, rec: &OnlineRecognizer, stream: &OnlineStream) {
        let _one = self.lock.lock();
        while rec.is_ready(stream) {
            rec.decode(stream);
        }
    }

    fn close(&self, rec: &OnlineRecognizer, stream: OnlineStream) -> String {
        stream.accept_waveform(RATE, &vec![0.0; TAIL]);
        stream.input_finished();
        self.decode(rec, &stream);
        rec.get_result(&stream).map(|r| r.text.trim().to_string()).unwrap_or_default()
    }
}

/// Transcription d'un flux de phrases (une session de micro ou d'écoute).
pub struct SttSession {
    main: Arc<Transcriber>,
    fallback: Option<Arc<Transcriber>>,
    lang: &'static str,
    stream: Option<OnlineStream>,
}

impl SttSession {
    pub fn new(main: Arc<Transcriber>, fallback: Option<Arc<Transcriber>>, lang: &'static str) -> Self {
        Self { main, fallback, lang, stream: None }
    }

    /// Phrase transcrite, ou None (audio en cours, silence, texte parasite).
    pub fn process(&mut self, item: SttItem) -> Option<Segment> {
        let mut seg = match item {
            SttItem::Live { samples, start } => {
                if let Engine::Online(rec) = &self.main.engine {
                    if start || self.stream.is_none() {
                        self.stream = Some(self.main.open(rec));
                    }
                    if let Some(stream) = &self.stream {
                        stream.accept_waveform(RATE, &samples);
                        self.main.decode(rec, stream);
                    }
                }
                return None;
            }
            SttItem::Segment(seg) => seg,
        };
        let t0 = Instant::now();
        let mut text = match (self.stream.take(), &self.main.engine) {
            // Trop court : Parakeet est plus juste et plus rapide.
            (Some(_), _) if self.fallback.is_some() && seg.seconds() < SHORT_S => String::new(),
            (Some(stream), Engine::Online(rec)) => self.main.close(rec, stream),
            _ => self.main.transcribe(&seg.audio, self.lang),
        };
        if let (true, Some(other)) = (text.is_empty(), &self.fallback) {
            text = other.transcribe(&seg.audio, self.lang);
        }
        seg.stt_ms = ms(t0);
        if is_hallucination(&text) {
            return None;
        }
        seg.src_text = text;
        Some(seg)
    }
}
