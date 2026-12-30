//! Objets qui circulent entre les étages, et fil d'étage robuste.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::Result;
use crossbeam_channel::{Receiver, RecvTimeoutError};
use serde::Serialize;

use crate::settings::SAMPLE_RATE;

/// Phrase en cours de traitement : comptée tant qu'une copie existe, donc
/// décomptée même si un étage l'abandonne.
#[derive(Debug)]
pub struct InFlight(Arc<AtomicU32>);

impl InFlight {
    pub fn new(count: &Arc<AtomicU32>) -> Arc<Self> {
        count.fetch_add(1, Ordering::Relaxed);
        Arc::new(Self(count.clone()))
    }
}

impl Drop for InFlight {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Une phrase, qui traverse toute la chaîne dans l'ordre.
#[derive(Clone, Debug)]
pub struct Segment {
    pub id: u32,
    pub audio: Vec<f32>,
    pub src_text: String,
    pub dst_text: String,
    pub speech_end: Instant,
    pub stt_ms: f32,
    pub trad_ms: f32,
    /// Synthèse de la première phrase (= ce qu'on attend).
    pub tts_ms: f32,
    /// Écoute : numéro de la voix reconnue.
    pub voice: Option<usize>,
    /// Écoute : langue entendue.
    pub lang: &'static str,
    pub flight: Option<Arc<InFlight>>,
}

impl Segment {
    pub fn new(id: u32, audio: Vec<f32>) -> Self {
        Self {
            id,
            audio,
            src_text: String::new(),
            dst_text: String::new(),
            speech_end: Instant::now(),
            stt_ms: 0.0,
            trad_ms: 0.0,
            tts_ms: 0.0,
            voice: None,
            lang: "",
            flight: None,
        }
    }

    pub fn seconds(&self) -> f32 {
        self.audio.len() as f32 / SAMPLE_RATE as f32
    }

    pub fn line(&self) -> Line {
        Line {
            id: self.id,
            src: self.src_text.clone(),
            dst: self.dst_text.clone(),
            lang: self.lang,
            voice: self.voice,
            stt_ms: self.stt_ms.round(),
            trad_ms: self.trad_ms.round(),
            tts_ms: self.tts_ms.round(),
            latency_ms: ms(self.speech_end).round(),
        }
    }
}

/// Ce que l'interface affiche d'une phrase.
#[derive(Clone, Debug, Serialize)]
pub struct Line {
    pub id: u32,
    pub src: String,
    pub dst: String,
    pub lang: &'static str,
    pub voice: Option<usize>,
    pub stt_ms: f32,
    pub trad_ms: f32,
    pub tts_ms: f32,
    /// Fin de parole -> début du son (ou affichage du sous-titre).
    pub latency_ms: f32,
}

pub enum SttItem {
    /// Audio d'une phrase en cours, pour la transcription en continu.
    /// `start` ouvre une nouvelle phrase (et abandonne la précédente).
    Live { samples: Vec<f32>, start: bool },
    Segment(Segment),
}

pub struct AudioChunk {
    /// Présent sur le premier morceau d'une phrase : la latence se mesure là.
    pub first_of: Option<Segment>,
    pub samples: Vec<f32>,
    pub sample_rate: u32,
}

impl AudioChunk {
    pub fn millis(&self) -> u64 {
        self.samples.len() as u64 * 1000 / self.sample_rate.max(1) as u64
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Mic,
    Listen,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Event {
    Status { scope: Scope, text: String },
    Started { scope: Scope, text: String },
    Stopped { scope: Scope },
    Error { scope: Scope, text: String },
    /// Phrase traduite (micro) ou sous-titre (écoute).
    Line { scope: Scope, line: Line },
}

pub type Emit = Arc<dyn Fn(Event) + Send + Sync>;

pub fn ms(since: Instant) -> f32 {
    since.elapsed().as_secs_f32() * 1000.0
}

/// Fil d'un étage : une seule instance par étage, donc l'ordre des phrases est
/// conservé. Une erreur est notée et la phrase abandonnée, le fil continue.
/// S'arrête quand `stop` est levé ou quand l'étage précédent a fini.
pub fn worker<T: Send + 'static>(
    name: &'static str,
    rx: Receiver<T>,
    stop: Arc<AtomicBool>,
    mut f: impl FnMut(T) -> Result<()> + Send + 'static,
) -> std::io::Result<JoinHandle<()>> {
    std::thread::Builder::new().name(name.into()).spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(item) => {
                    if let Err(e) = f(item) {
                        log::error!("étage {name} : {e:#}");
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    })
}
