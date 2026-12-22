//! Qui parle ? Empreinte vocale de chaque phrase et regroupement en ligne :
//! chaque nouvelle voix reçoit un numéro, une voix déjà entendue le garde.

use std::path::Path;

use anyhow::{ensure, Context, Result};
use sherpa_onnx::{SpeakerEmbeddingExtractor, SpeakerEmbeddingExtractorConfig};

use crate::settings::SAMPLE_RATE;

pub struct SpeakerEmbedder(SpeakerEmbeddingExtractor);

impl SpeakerEmbedder {
    pub fn load(model: &Path) -> Result<Self> {
        ensure!(model.exists(), "modèle introuvable : {}", model.display());
        let config = SpeakerEmbeddingExtractorConfig {
            model: Some(model.to_string_lossy().into_owned()),
            num_threads: 1,
            ..Default::default()
        };
        Ok(Self(SpeakerEmbeddingExtractor::create(&config).context("chargement de l'empreinte vocale")?))
    }

    pub fn embed(&self, audio: &[f32]) -> Result<Vec<f32>> {
        let stream = self.0.create_stream().context("empreinte vocale")?;
        stream.accept_waveform(SAMPLE_RATE as i32, audio);
        stream.input_finished();
        self.0.compute(&stream).context("empreinte vocale")
    }
}

/// Voix d'une session d'écoute : similarité cosinus avec le centre de chaque voix.
pub struct VoiceTracker {
    threshold: f32,
    sums: Vec<Vec<f32>>,
}

const MAX_VOICES: usize = 8;
/// Une phrase plus courte ne crée jamais de voix.
const MIN_NEW_S: f32 = 1.0;

fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

impl VoiceTracker {
    pub fn new(threshold: f32) -> Self {
        Self { threshold, sums: Vec::new() }
    }

    /// Numéro de la voix, ou None si on ne peut pas trancher.
    pub fn assign(&mut self, embedding: &[f32], seconds: f32) -> Option<usize> {
        let norm = dot(embedding, embedding).sqrt() + 1e-9;
        let e: Vec<f32> = embedding.iter().map(|x| x / norm).collect();
        let best = self
            .sums
            .iter()
            .enumerate()
            .map(|(i, s)| (i, dot(s, &e) / (dot(s, s).sqrt() + 1e-9)))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((i, similarity)) = best {
            if similarity >= self.threshold || self.sums.len() >= MAX_VOICES {
                if seconds >= MIN_NEW_S {
                    self.sums[i].iter_mut().zip(&e).for_each(|(s, x)| *s += x);
                }
                return Some(i);
            }
        }
        if seconds < MIN_NEW_S {
            return None;
        }
        self.sums.push(e);
        Some(self.sums.len() - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voices_are_grouped() {
        let mut t = VoiceTracker::new(0.5);
        assert_eq!(t.assign(&[1.0, 0.0], 0.5), None); // trop court pour créer une voix
        assert_eq!(t.assign(&[1.0, 0.0], 2.0), Some(0));
        assert_eq!(t.assign(&[0.0, 3.0], 2.0), Some(1));
        assert_eq!(t.assign(&[0.9, 0.1], 0.5), Some(0));
        assert_eq!(t.assign(&[0.1, 0.9], 2.0), Some(1));
    }
}
