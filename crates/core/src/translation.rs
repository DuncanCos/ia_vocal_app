//! Traduction OPUS-MT (MarianMT) au format ONNX int8, sur l'ONNX Runtime de
//! sherpa-onnx (graphes produits par tools/export_marian.py : cache d'attention
//! et choix du mot dans le graphe). Décodage glouton, une phrase à la fois : Marian « avale » la
//! deuxième phrase quand on lui en donne plusieurs d'un coup.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use anyhow::{anyhow, bail, ensure, Context, Result};
use ort::memory::Allocator;
use ort::session::{builder::GraphOptimizationLevel, Session};
use ort::value::{DynValue, Tensor};
use parking_lot::Mutex;
use sentencepiece_rs::SentencePieceProcessor;

use crate::text::{bare, split_sentences, tidy};

pub struct Translator {
    encoder: Session,
    decoder: Session,
    source: SentencePieceProcessor,
    vocab: HashMap<String, i64>,
    pieces: Vec<String>,
    config: ModelConfig,
    unk: i64,
    max_length: usize,
}

/// `config.json` écrit par tools/export_marian.py.
#[derive(serde::Deserialize)]
struct ModelConfig {
    layers: usize,
    heads: usize,
    head_dim: usize,
    /// Fin de phrase, dans la numérotation de la sortie.
    eos: i64,
    start: i64,
    /// Fin de phrase à l'entrée, quand chaque côté a son propre vocabulaire.
    source_eos: Option<i64>,
    max_length: usize,
}

fn session(path: &Path, threads: usize) -> Result<Session> {
    let env = crate::ort_shared::environment()?;
    let build = || -> ort::Result<Session> {
        Session::builder(env)?
            .with_optimization_level(GraphOptimizationLevel::Level3)?
            .with_intra_threads(threads)?
            .with_inter_threads(1)?
            .commit_from_file(path)
    };
    build().map_err(|e| anyhow!("chargement de {} : {e}", path.display()))
}

impl Translator {
    pub fn load(dir: &Path, threads: usize, max_length: usize) -> Result<Self> {
        ensure!(dir.join("vocab.json").exists(), "modèle de traduction introuvable : {}", dir.display());
        let read = |name: &str| {
            std::fs::read(dir.join(name)).with_context(|| format!("lecture de {}", dir.join(name).display()))
        };
        let config: ModelConfig = serde_json::from_slice(&read("config.json")?)?;
        let vocab: HashMap<String, i64> = serde_json::from_slice(&read("vocab.json")?)?;
        let split = dir.join("target.json").exists();
        let target: HashMap<String, i64> = if split { serde_json::from_slice(&read("target.json")?)? } else { vocab.clone() };
        let mut pieces = vec![String::new(); target.values().max().map_or(0, |m| *m as usize + 1)];
        for (piece, id) in &target {
            pieces[*id as usize] = piece.clone();
        }
        Ok(Self {
            encoder: session(&dir.join("encoder.onnx"), threads)?,
            decoder: session(&dir.join("decoder.onnx"), threads)?,
            source: SentencePieceProcessor::open(dir.join("source.spm")).map_err(|e| anyhow!("source.spm : {e}"))?,
            unk: *vocab.get("<unk>").context("vocab.json : <unk> absent")?,
            vocab,
            pieces,
            max_length: max_length.min(config.max_length),
            config,
        })
    }

    pub fn tokenize(&self, text: &str) -> Result<Vec<i64>> {
        let pieces = self.source.encode(text).map_err(|e| anyhow!("tokenisation : {e}"))?;
        Ok(pieces.iter().map(|p| self.vocab.get(p).copied().unwrap_or(self.unk)).collect())
    }

    pub fn warmup(&mut self) -> Result<()> {
        self.sentence("Bonjour, ceci est un test.", None).map(|_| ())
    }

    /// `tag` : langue d'arrivée, pour un modèle qui en connaît plusieurs.
    pub fn sentence(&mut self, text: &str, tag: Option<&str>) -> Result<String> {
        let c = &self.config;
        let mut ids = self.tokenize(text)?;
        if let Some(tag) = tag {
            ids.insert(0, *self.vocab.get(tag).with_context(|| format!("le modèle ne connaît pas {tag}"))?);
        }
        ids.truncate(c.max_length - 1);
        ids.push(c.source_eos.unwrap_or(c.eos));
        let cross = self
            .encoder
            .run(ort::inputs!["ids" => Tensor::from_array(([1, ids.len()], ids))?])?
            .remove("cross")
            .context("sortie de l'encodeur absente")?;
        let mut past: DynValue =
            Tensor::<f32>::new(&Allocator::default(), [2 * c.layers, c.heads, 0, c.head_dim])?.into_dyn();
        let mut token = c.start;
        let mut words = Vec::new();
        while words.len() < self.max_length {
            let mut out = self.decoder.run(ort::inputs![
                "token" => Tensor::from_array(([1usize, 1], vec![token]))?,
                "cross" => &cross,
                "past" => &past,
            ])?;
            token = out["next"].try_extract_tensor::<i64>()?.1[0];
            if token == c.eos {
                break;
            }
            words.push(token);
            past = out.remove("cache").context("cache du décodeur absent")?;
        }
        self.detokenize(&words)
    }

    fn detokenize(&self, ids: &[i64]) -> Result<String> {
        let mut out = String::new();
        for id in ids {
            match self.pieces.get(*id as usize) {
                Some(p) if p == "<unk>" => {}
                Some(p) => out.push_str(p),
                None => bail!("jeton inconnu : {id}"),
            }
        }
        Ok(out.replace('▁', " ").trim().to_string())
    }
}

/// Une traduction prête à servir : d'une langue vers une autre.
#[derive(Clone)]
pub struct Translation {
    pub model: Arc<Mutex<Translator>>,
    pub tag: Option<&'static str>,
    /// Langue d'arrivée.
    pub to: &'static str,
    /// Formules que le modèle rend mal.
    pub phrases: &'static [(&'static str, &'static str)],
}

impl Translation {
    pub fn translate(&self, text: &str) -> Result<String> {
        let mut sentences = split_sentences(text);
        if sentences.is_empty() {
            sentences.push(text.to_string());
        }
        let mut out = Vec::with_capacity(sentences.len());
        let mut model = self.model.lock();
        for s in &sentences {
            let known = bare(s);
            out.push(match self.phrases.iter().find(|(source, _)| *source == known) {
                Some((_, said)) => said.to_string(),
                None => tidy(s, &model.sentence(s, self.tag)?, self.to),
            });
        }
        Ok(out.join(" ").trim().to_string())
    }
}
