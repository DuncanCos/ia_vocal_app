//! Interface entre le cœur et le système : micro, sortie, capture d'une
//! application, touche push-to-talk. Implémentée par plateforme.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use anyhow::Result;
use crossbeam_channel::Sender;
use serde::Serialize;

use crate::settings::FRAME;

/// Trame de `FRAME` échantillons mono à 16 kHz.
pub type Frame = Vec<f32>;

/// Capture en cours ; s'arrête quand on la lâche.
pub trait Source: Send {
    /// Message si la capture s'est interrompue d'elle-même.
    fn failed(&self) -> Option<String> {
        None
    }
}

/// Sortie audio bloquante : `play` rend la main quand l'audio est presque joué.
pub trait Sink: Send + Sync {
    fn play(&self, samples: &[f32], sample_rate: u32) -> Result<()>;
    /// Interrompt une lecture en cours et refuse les suivantes.
    fn abort(&self);
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Device {
    /// Valeur mémorisée dans les réglages.
    pub id: String,
    pub name: String,
}

/// Application écoutable.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct App {
    pub exe: String,
    pub pid: u32,
    pub label: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Target {
    /// Vide = tout le PC sauf IA Vocal.
    pub exe: String,
    /// Instance précise ; 0 = la plus récente.
    pub pid: u32,
}

/// Micro virtuel que lisent Discord, Teams ou les jeux.
#[derive(Clone, Debug, Serialize)]
pub struct Cable {
    /// Faux sous Windows tant que VB-Audio Virtual Cable n'est pas installé.
    pub ready: bool,
    /// Nom du micro à choisir dans l'autre logiciel.
    pub mic: String,
}

pub type KeyPoller = Box<dyn Fn() -> bool + Send>;

pub trait Backend: Send + Sync {
    fn inputs(&self) -> Result<Vec<Device>>;
    fn outputs(&self) -> Result<Vec<Device>>;
    fn open_mic(&self, device: &str, out: Framer) -> Result<Box<dyn Source>>;
    /// Sortie vide = câble virtuel (créé si besoin), sinon sortie par défaut.
    fn open_output(&self, device: &str, sample_rate: u32, monitor: bool) -> Result<Arc<dyn Sink>>;
    /// Haut-parleur ou casque par défaut, pour l'aperçu des voix.
    fn open_speaker(&self, sample_rate: u32) -> Result<Arc<dyn Sink>>;
    /// Prépare le micro virtuel si c'est possible, et dit s'il est là.
    fn cable(&self) -> Cable;
    /// Micro virtuel recréé à chaque ouverture de session ? None = sans objet.
    fn cable_at_login(&self) -> Option<bool> {
        None
    }
    fn set_cable_at_login(&self, _on: bool) -> Result<()> {
        Ok(())
    }
    fn apps(&self) -> Result<Vec<App>>;
    fn open_app(&self, target: &Target, out: Framer) -> Result<Box<dyn Source>>;
    /// « La touche est-elle enfoncée ? » ; None = illisible (droits), seul le
    /// bouton « maintenir pour parler » marche alors.
    fn key_poller(&self, key: &str) -> Result<Option<KeyPoller>>;
    /// Haut-parleur et micro côte à côte (téléphone) : le micro est coupé pendant
    /// qu'une traduction est dite, il faut donc laisser la personne finir.
    fn takes_turns(&self) -> bool {
        false
    }
    /// Ce compte a-t-il le droit de lire le clavier ?
    fn keys_readable(&self) -> bool {
        true
    }
}

/// Niveau sonore partagé avec l'interface.
#[derive(Clone, Default)]
pub struct Level(Arc<AtomicU32>);

impl Level {
    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
    pub fn set(&self, v: f32) {
        self.0.store(v.to_bits(), Ordering::Relaxed);
    }
}

/// Recoupe l'audio reçu en trames, mesure le niveau, et les envoie au
/// découpage sans jamais bloquer la capture.
pub struct Framer {
    out: Sender<Frame>,
    pending: Vec<f32>,
    level: Level,
}

impl Framer {
    pub fn new(out: Sender<Frame>, level: Level) -> Self {
        Self { out, pending: Vec::with_capacity(FRAME * 4), level }
    }

    pub fn push(&mut self, samples: &[f32]) {
        self.pending.extend_from_slice(samples);
        let whole = self.pending.len() / FRAME * FRAME;
        for frame in self.pending.as_chunks::<FRAME>().0 {
            let power = frame.iter().map(|x| x * x).sum::<f32>() / FRAME as f32;
            self.level.set(power.sqrt());
            let _ = self.out.try_send(frame.to_vec()); // chaîne saturée : on perd une trame
        }
        self.pending.drain(..whole);
    }

    /// Silence, quand l'application écoutée ne joue rien : le VAD doit voir la
    /// fin de la parole.
    pub fn silence(&mut self, n: usize) {
        self.push(&vec![0.0; n]);
    }
}

impl Drop for Framer {
    fn drop(&mut self) {
        self.level.set(0.0);
    }
}

/// Rééchantillonnage linéaire (petits écarts de fréquence, hors musique).
pub fn resample(audio: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || audio.len() < 2 {
        return audio.to_vec();
    }
    let n = (audio.len() as f64 * to as f64 / from as f64).round() as usize;
    let step = audio.len() as f64 / n as f64;
    (0..n)
        .map(|i| {
            let x = i as f64 * step;
            let k = x as usize;
            let next = audio[(k + 1).min(audio.len() - 1)];
            audio[k] + (next - audio[k]) * (x - k as f64) as f32
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn framer_cuts_and_measures() {
        let (tx, rx) = crossbeam_channel::bounded(2);
        let level = Level::default();
        let mut f = Framer::new(tx, level.clone());
        f.push(&[0.5; 700]);
        assert_eq!(rx.len(), 1);
        assert!((level.get() - 0.5).abs() < 1e-6);
        f.push(&[0.5; 5000]); // file pleine : pas de blocage
        assert_eq!(rx.len(), 2);
        assert_eq!(rx.recv().unwrap().len(), FRAME);
        drop(f);
        assert_eq!(level.get(), 0.0);
    }

    #[test]
    fn resampling_keeps_length_and_shape() {
        let ramp: Vec<f32> = (0..1000).map(|i| i as f32).collect();
        let out = resample(&ramp, 48_000, 16_000);
        assert_eq!(out.len(), 333);
        assert!((out[100] - 300.3).abs() < 1.0);
        assert_eq!(resample(&ramp, 16_000, 16_000), ramp);
    }
}
