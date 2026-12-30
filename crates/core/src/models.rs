//! Modèles chargés, partagés entre le micro et l'écoute. Un redémarrage ne
//! recharge que ce que les réglages ont changé.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use anyhow::{Context, Result};
use parking_lot::Mutex;

use crate::denoise::Denoiser;
use crate::registry as reg;
use crate::langs::{Lang, Route};
use crate::settings::{Settings, SttBackend, Threads};
use crate::stt::{SttSession, Transcriber};
use crate::translation::{Translation, Translator};
use crate::tts::{is_british, Synthesizer};
use crate::voices::SpeakerEmbedder;

/// Modèles d'un même type : chaque usage retient une clé, et un modèle que
/// plus aucun usage ne retient est libéré avant d'en charger un autre.
struct Cache<T> {
    uses: HashMap<String, String>,
    loaded: HashMap<String, Arc<T>>,
}

impl<T> Default for Cache<T> {
    fn default() -> Self {
        Self { uses: HashMap::new(), loaded: HashMap::new() }
    }
}

impl<T> Cache<T> {
    fn get(&mut self, usage: &str, key: String, load: impl FnOnce() -> Result<T>) -> Result<Arc<T>> {
        self.uses.insert(usage.into(), key.clone());
        let uses = &self.uses;
        self.loaded.retain(|k, _| uses.values().any(|u| u == k));
        if let Some(model) = self.loaded.get(&key) {
            return Ok(model.clone());
        }
        let t0 = Instant::now();
        let model = Arc::new(load().with_context(|| format!("modèle « {key} »"))?);
        log::info!("modèle « {key} » prêt en {:.1} s", t0.elapsed().as_secs_f32());
        self.loaded.insert(key, model.clone());
        Ok(model)
    }
}

#[derive(Default)]
struct Loaded {
    stt: Cache<Transcriber>,
    translation: Cache<Mutex<Translator>>,
    tts: Cache<Synthesizer>,
    denoise: Cache<Denoiser>,
    embed: Cache<SpeakerEmbedder>,
}

pub struct Models {
    dir: PathBuf,
    threads: Threads,
    loaded: Mutex<Loaded>,
}

pub struct MicModels {
    pub stt: SttSession,
    pub live: bool,
    pub translator: Translation,
    pub synth: Arc<Synthesizer>,
}

pub struct ListenModels {
    pub stt: SttSession,
    /// (langue entendue, traducteur vers le français)
    pub translators: Vec<(&'static str, Translation)>,
    pub embedder: Option<Arc<SpeakerEmbedder>>,
    pub denoiser: Option<Arc<Denoiser>>,
}

/// Rend au système la mémoire des modèles libérés : glibc la garde sinon.
fn trim_memory() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY : sans argument à respecter, utilisable depuis n'importe quel fil.
    unsafe {
        libc::malloc_trim(0);
    }
}

const MAX_TOKENS: usize = 256;

impl Models {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into(), threads: Threads::detect(), loaded: Mutex::default() }
    }

    pub fn with_threads(mut self, threads: Threads) -> Self {
        self.threads = threads;
        self
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Libère un modèle gardé en mémoire (il va être supprimé du disque).
    pub fn forget(&self, key: &str) {
        fn drop_from<T>(cache: &mut Cache<T>, key: &str) {
            // « kokoro (britannique) » vient aussi de « kokoro ».
            cache.loaded.retain(|k, _| k.split(' ').next() != Some(key));
        }
        let mut l = self.loaded.lock();
        drop_from(&mut l.stt, key);
        drop_from(&mut l.translation, key);
        drop_from(&mut l.tts, key);
        drop_from(&mut l.denoise, key);
        drop_from(&mut l.embed, key);
        trim_memory();
    }

    fn stt(&self, l: &mut Loaded, usage: &str, backend: SttBackend) -> Result<Arc<Transcriber>> {
        let key = reg::stt_key(backend);
        l.stt.get(usage, key.into(), || Transcriber::load(backend, &reg::path(&self.dir, key), self.threads.stt))
    }

    fn translation(&self, l: &mut Loaded, usage: &str, route: Route, to: Option<Lang>) -> Result<Translation> {
        let model = l.translation.get(usage, route.model.into(), || {
            let mut t = Translator::load(&reg::path(&self.dir, route.model), self.threads.translation, MAX_TOKENS)?;
            t.warmup()?;
            Ok(Mutex::new(t))
        })?;
        let (code, phrases) = to.map_or(("fr", &[][..]), |lang| (lang.code(), lang.get().phrases));
        Ok(Translation { model, tag: route.tag, to: code, phrases })
    }

    fn synth(&self, l: &mut Loaded, usage: &str, lang: Lang, voice: &str) -> Result<Arc<Synthesizer>> {
        let key = reg::tts_key(lang, voice);
        let british = key == "kokoro" && is_british(voice);
        let name = if british { format!("{key} (britannique)") } else { key.to_string() };
        l.tts.get(usage, name, || Synthesizer::load(key, &reg::path(&self.dir, key), british, lang.get().sample, self.threads.tts))
    }

    /// Voix à faire entendre. Reste en mémoire seulement si elle sert ailleurs.
    pub fn preview(&self, lang: Lang, voice: &str) -> Result<Arc<Synthesizer>> {
        let mut l = self.loaded.lock();
        let synth = self.synth(&mut l, "apercu", lang, voice)?;
        l.tts.uses.remove("apercu");
        Ok(synth)
    }

    pub fn mic(&self, s: &Settings, status: &dyn Fn(&str)) -> Result<MicModels> {
        let mut l = self.loaded.lock();
        status("Chargement : reconnaissance vocale…");
        let main = self.stt(&mut l, "mic", s.stt)?;
        let fallback = match s.stt {
            SttBackend::Nemotron => Some(self.stt(&mut l, "mic-court", SttBackend::Parakeet)?),
            _ => {
                l.stt.uses.remove("mic-court");
                None
            }
        };
        status("Chargement : traduction…");
        let translator = self.translation(&mut l, "mic", s.lang.get().to, Some(s.lang))?;
        status("Chargement : synthèse vocale…");
        let synth = self.synth(&mut l, "mic", s.lang, s.voice())?;
        trim_memory();
        Ok(MicModels { live: main.streaming(), stt: SttSession::new(main, fallback), translator, synth })
    }

    pub fn listen(&self, s: &Settings, status: &dyn Fn(&str)) -> Result<ListenModels> {
        let mut l = self.loaded.lock();
        status("Chargement : reconnaissance vocale…");
        // Toujours Parakeet : c'est lui qui détecte la langue entendue.
        let stt = SttSession::new(self.stt(&mut l, "ecoute", SttBackend::Parakeet)?, None);
        status("Chargement : traduction…");
        let mut translators = Vec::new();
        let usage = |lang: &Lang| format!("ecoute-{}", lang.code());
        let wanted: Vec<String> = s.listen_langs.iter().map(usage).collect();
        l.translation.uses.retain(|u, _| !u.starts_with("ecoute-") || wanted.contains(u));
        for lang in &s.listen_langs {
            translators.push((lang.code(), self.translation(&mut l, &usage(lang), lang.get().from, None)?));
        }
        let path = |key: &str| reg::path(&self.dir, key);
        let embedder = match s.voices {
            true => Some(l.embed.get("ecoute", "titanet".into(), || {
                let e = SpeakerEmbedder::load(&path("titanet"))?;
                e.embed(&vec![0.001; 32_000])?;
                Ok(e)
            })?),
            false => None,
        };
        let denoiser = match s.denoise {
            true => Some(l.denoise.get("ecoute", "dpdfnet".into(), || Denoiser::load(&path("dpdfnet")))?),
            false => None,
        };
        if let Some(d) = &denoiser {
            d.reset();
        }
        trim_memory();
        Ok(ListenModels { stt, translators, embedder, denoiser })
    }
}
