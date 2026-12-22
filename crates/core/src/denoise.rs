//! Débruiteur en flux (DPDFNet) pour l'écoute : sans lui, le VAD prend la
//! musique de fond pour de la parole et ne voit plus la fin des phrases.

use std::path::Path;

use anyhow::{ensure, Context, Result};
use sherpa_onnx::{
    DenoisedAudio, OfflineSpeechDenoiserDpdfNetModelConfig, OfflineSpeechDenoiserModelConfig, OnlineSpeechDenoiser,
    OnlineSpeechDenoiserConfig,
};

use crate::audio::resample;
use crate::settings::SAMPLE_RATE;

/// Un flux à la fois (état interne) : `reset` à chaque démarrage d'écoute.
pub struct Denoiser(OnlineSpeechDenoiser);

impl Denoiser {
    pub fn load(model: &Path) -> Result<Self> {
        ensure!(model.exists(), "modèle introuvable : {}", model.display());
        let dpdfnet = OfflineSpeechDenoiserDpdfNetModelConfig {
            model: Some(model.to_string_lossy().into_owned()),
            ..Default::default()
        };
        let config = OnlineSpeechDenoiserConfig {
            model: OfflineSpeechDenoiserModelConfig { dpdfnet, num_threads: 1, ..Default::default() },
        };
        Ok(Self(OnlineSpeechDenoiser::create(&config).context("chargement du débruiteur")?))
    }

    fn out(audio: DenoisedAudio) -> Vec<f32> {
        if audio.sample_rate as u32 == SAMPLE_RATE || audio.samples.is_empty() {
            audio.samples
        } else {
            resample(&audio.samples, audio.sample_rate as u32, SAMPLE_RATE)
        }
    }

    /// Audio débruité disponible (0 à plusieurs trames).
    pub fn run(&self, frame: &[f32]) -> Vec<f32> {
        Self::out(self.0.run(frame, SAMPLE_RATE as i32))
    }

    pub fn flush(&self) -> Vec<f32> {
        Self::out(self.0.flush())
    }

    pub fn reset(&self) {
        self.0.reset();
    }
}
