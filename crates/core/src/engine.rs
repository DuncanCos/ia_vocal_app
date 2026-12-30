//! Les deux chaînes de traitement :
//!   ma voix : micro -> VAD -> reconnaissance -> traduction -> synthèse -> sortie
//!   écoute  : application -> débruiteur + VAD -> reconnaissance + voix -> traduction -> sous-titre
//!
//! Un fil par étage, reliés par des files : la capture n'est jamais bloquée et
//! l'ordre des phrases est conservé.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use crossbeam_channel::{bounded, unbounded, Receiver, Sender};
use parking_lot::Mutex;

use crate::audio::{Backend, Frame, Framer, KeyPoller, Level, Sink, Source, Target};
use crate::models::{ListenModels, MicModels, Models};
use crate::pipeline::{ms, worker, AudioChunk, Emit, Event, InFlight, Scope, Segment, SttItem};
use crate::registry as reg;
use crate::settings::{Lang, Settings, VadConfig};
use crate::stt::SttSession;
use crate::langs::detect;
use crate::translation::Translation;
use crate::vad::Segmenter;
use crate::voices::VoiceTracker;

const VOICE_THRESHOLD: f32 = 0.5;
const LONGEST_TURN: Duration = Duration::from_secs(10);
/// Bouton tenu : c'est lui qui dit quand la personne a fini, pas le bruit.
const HELD_TURN: Duration = Duration::from_secs(600);
/// Audio gardé après avoir relâché le bouton du téléphone.
const RELEASE_MS: u32 = 250;

/// État partagé d'une chaîne, lu par l'interface.
#[derive(Clone, Default)]
pub struct Meter {
    pub level: Level,
    pub speaking: Arc<AtomicBool>,
    /// Phrases finies de dire, pas encore affichées.
    pub working: Arc<AtomicU32>,
    /// La traduction est en train d'être dite.
    pub saying: Arc<AtomicBool>,
}

struct Running {
    stop: Arc<AtomicBool>,
    source: Box<dyn Source>,
    sink: Option<Arc<dyn Sink>>,
    threads: Vec<JoinHandle<()>>,
}

impl Running {
    fn stop(self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(sink) = &self.sink {
            sink.abort(); // débloque une lecture en cours
        }
        drop(self.source);
        for t in self.threads {
            let _ = t.join();
        }
    }
}

pub struct Engine {
    models: Arc<Models>,
    audio: Arc<dyn Backend>,
    emit: Emit,
    mic: Mutex<Option<Running>>,
    listen: Mutex<Option<Running>>,
    /// Voix reconnues, gardées tant qu'on écoute la même application.
    voices: Mutex<Option<(Target, Arc<Mutex<VoiceTracker>>)>>,
    /// Aperçu d'une voix en cours de lecture.
    sample: Mutex<Option<Arc<dyn Sink>>>,
    /// Bouton « maintenir pour parler » de l'interface ; sur téléphone, celui des deux personnes.
    pub talk: Arc<AtomicBool>,
    pub mic_meter: Meter,
    pub listen_meter: Meter,
}

/// Fil de découpage : trames -> phrases.
fn segment_thread(
    mut seg: Segmenter,
    frames: Receiver<Frame>,
    out: Sender<SttItem>,
    stop: Arc<AtomicBool>,
    meter: Meter,
) -> std::io::Result<JoinHandle<()>> {
    worker("decoupage", frames, stop, move |frame| {
        let on = seg.feed(&frame, &mut |mut item| {
            if let SttItem::Segment(s) = &mut item {
                s.flight = Some(InFlight::new(&meter.working));
            }
            let _ = out.send(item);
        });
        meter.speaking.store(on, Ordering::Relaxed);
        Ok(())
    })
}

pub fn translate(translation: &Translation, seg: &mut Segment) -> Result<bool> {
    let t0 = Instant::now();
    seg.dst_text = translation.translate(&seg.src_text)?;
    seg.trad_ms = ms(t0);
    Ok(!seg.dst_text.is_empty())
}

/// Sous-titre en français : traduit selon la langue entendue.
pub fn subtitle(
    translators: &[(&'static str, Translation)],
    heard: &mut Heard,
    seg: &mut Segment,
) -> Result<bool> {
    seg.lang = heard.guess(&seg.src_text);
    match translators.iter().find(|(lang, _)| *lang == seg.lang) {
        Some((_, t)) => translate(t, seg),
        None => {
            seg.dst_text = seg.src_text.clone();
            Ok(true)
        }
    }
}

/// Vitesse de lecture quand `waiting_ms` d'audio attendent déjà : jusqu'à +25 %.
pub fn catch_up_speed(speed: f32, waiting_ms: u64) -> f32 {
    let extra = (waiting_ms as f32 - 2000.0).max(0.0) / 1000.0 * 0.05;
    speed * (1.0 + extra.min(0.25))
}

/// Attend que la personne se taise, au plus `limit` : un bruit continu ne doit
/// pas empêcher la traduction d'être dite.
fn wait_for_silence(speaking: &AtomicBool, stop: &AtomicBool, limit: Duration) {
    let end = Instant::now() + limit;
    while speaking.load(Ordering::Relaxed) && !stop.load(Ordering::Relaxed) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Devine la langue de chaque phrase parmi celles qu'on attend.
pub struct Heard {
    langs: Vec<Lang>,
    last: &'static str,
}

impl Heard {
    pub fn new(s: &Settings) -> Self {
        Self { langs: s.listen_langs.clone(), last: s.listen_langs.first().map_or("fr", |l| l.code()) }
    }

    /// Une seule langue attendue : c'est elle. « No. » ne dit rien : la même
    /// que la phrase d'avant.
    fn guess(&mut self, text: &str) -> &'static str {
        if self.langs.len() > 1 {
            self.last = detect(text, &self.langs).unwrap_or(self.last);
        }
        self.last
    }
}

impl Engine {
    pub fn new(models: impl AsRef<Path>, audio: Arc<dyn Backend>, emit: Emit) -> Self {
        Self {
            models: Arc::new(Models::new(models.as_ref())),
            audio,
            emit,
            mic: Mutex::new(None),
            listen: Mutex::new(None),
            voices: Mutex::new(None),
            sample: Mutex::new(None),
            talk: Arc::default(),
            mic_meter: Meter::default(),
            listen_meter: Meter::default(),
        }
    }

    /// Libère la mémoire d'un modèle avant sa suppression.
    pub fn forget(&self, key: &str) {
        self.models.forget(key);
    }

    pub fn running(&self, scope: Scope) -> bool {
        self.slot(scope).lock().is_some()
    }

    /// Message si une capture s'est interrompue d'elle-même.
    pub fn failed(&self, scope: Scope) -> Option<String> {
        self.slot(scope).try_lock()?.as_ref()?.source.failed()
    }

    fn slot(&self, scope: Scope) -> &Mutex<Option<Running>> {
        match scope {
            Scope::Mic => &self.mic,
            Scope::Listen => &self.listen,
        }
    }

    pub fn stop(&self, scope: Scope) {
        let running = self.slot(scope).lock().take();
        if let Some(r) = running {
            r.stop();
            (self.emit)(Event::Stopped { scope });
        }
    }

    /// Fait entendre une voix dans le haut-parleur, jamais dans le micro virtuel.
    /// Rend la main à la fin ; un nouvel aperçu coupe le précédent.
    pub fn preview(&self, lang: Lang, voice: &str, speed: f32) -> Result<()> {
        if let Some(old) = self.sample.lock().take() {
            old.abort();
        }
        self.require(&[reg::tts_key(lang, voice)])?;
        let synth = self.models.preview(lang, voice)?;
        let audio = synth.say(lang.get().sample, voice, speed)?;
        let speaker = self.audio.open_speaker(synth.sample_rate())?;
        *self.sample.lock() = Some(speaker.clone());
        speaker.play(&audio, synth.sample_rate())
    }

    fn require(&self, keys: &[&'static str]) -> Result<()> {
        let missing = reg::missing(self.models.dir(), keys);
        if missing.is_empty() {
            return Ok(());
        }
        let names: Vec<_> = missing.iter().map(|m| m.notes().1).collect();
        Err(anyhow!("Il manque : {}. Télécharge-les d'abord.", names.join(", ")))
    }

    /// Charge d'avance ce que les deux côtés utilisent, sans ouvrir le micro.
    pub fn warm(&self, s: &Settings) -> Result<()> {
        let quiet = |_: &str| {};
        if reg::missing(self.models.dir(), &reg::mic_models(s)).is_empty() {
            self.models.mic(s, &quiet)?;
        }
        if reg::missing(self.models.dir(), &reg::listen_models(s)).is_empty() {
            self.models.listen(s, &quiet)?;
        }
        Ok(())
    }

    /// Démarre (ou redémarre avec d'autres réglages) la traduction de ma voix.
    pub fn start_mic(&self, s: &Settings) -> Result<()> {
        let mut slot = self.mic.lock();
        if let Some(old) = slot.take() {
            old.stop();
        }
        self.require(&reg::mic_models(s))?;
        let status = |text: &str| (self.emit)(Event::Status { scope: Scope::Mic, text: text.into() });
        let models = self.models.mic(s, &status)?;
        status("Ouverture de l'audio…");
        let key = if s.ptt { self.audio.key_poller(&s.ptt_key)? } else { None };
        let text = match (s.ptt, &key) {
            (false, _) => String::new(),
            (true, Some(_)) => format!("maintiens « {} » pour parler", s.ptt_key),
            (true, None) => "touche illisible : utilise le bouton « Maintenir pour parler »".into(),
        };
        *slot = Some(self.mic_chain(s, models, key)?);
        (self.emit)(Event::Started { scope: Scope::Mic, text });
        Ok(())
    }

    fn mic_chain(&self, s: &Settings, m: MicModels, key: Option<KeyPoller>) -> Result<Running> {
        let vad = VadConfig::mic(s);
        let segmenter = if s.ptt {
            let talk = self.talk.clone();
            let pressed = move || talk.load(Ordering::Relaxed) || key.as_ref().is_some_and(|k| k());
            let tail = if self.audio.takes_turns() { RELEASE_MS } else { 0 };
            Segmenter::push_to_talk(&vad, Box::new(pressed), m.live, tail)
        } else {
            Segmenter::auto(&vad, &reg::path(self.models.dir(), reg::vad_key(s.vad)), None, m.live)?
        };
        let sink = self.audio.open_output(&s.output_device, m.synth.sample_rate(), s.monitor)?;

        let stop = Arc::new(AtomicBool::new(false));
        let (frame_tx, frame_rx) = bounded(400);
        let (stt_tx, stt_rx) = unbounded();
        let (trad_tx, trad_rx) = unbounded::<Segment>();
        let (tts_tx, tts_rx) = unbounded::<Segment>();
        let (play_tx, play_rx) = unbounded::<AudioChunk>();
        let waiting = Arc::new(AtomicU64::new(0));

        let mut stt = m.stt;
        let mut threads = vec![
            segment_thread(segmenter, frame_rx, stt_tx, stop.clone(), self.mic_meter.clone())?,
            worker("reconnaissance", stt_rx, stop.clone(), move |item| {
                if let Some(seg) = stt.process(item) {
                    let _ = trad_tx.send(seg);
                }
                Ok(())
            })?,
            worker("traduction", trad_rx, stop.clone(), move |mut seg| {
                if translate(&m.translator, &mut seg)? {
                    let _ = tts_tx.send(seg);
                }
                Ok(())
            })?,
        ];
        let (voice, speed, catch_up) = (s.voice().to_string(), s.speed, s.catch_up);
        let queued = waiting.clone();
        threads.push(worker("synthese", tts_rx, stop.clone(), move |seg| {
            let rate = || if catch_up { catch_up_speed(speed, queued.load(Ordering::Relaxed)) } else { speed };
            m.synth.process(seg, &voice, &rate, &mut |chunk| {
                queued.fetch_add(chunk.millis(), Ordering::Relaxed);
                let _ = play_tx.send(chunk);
            });
            Ok(())
        })?);
        let (emit, out, halted) = (self.emit.clone(), sink.clone(), stop.clone());
        let speaking = self.audio.takes_turns().then(|| self.mic_meter.speaking.clone());
        let longest = if s.ptt { HELD_TURN } else { LONGEST_TURN };
        let saying = self.mic_meter.saying.clone();
        threads.push(worker("lecture", play_rx, stop.clone(), move |mut chunk: AudioChunk| {
            if let Some(seg) = chunk.first_of.take() {
                emit(Event::Line { scope: Scope::Mic, line: seg.line() });
            }
            if let Some(speaking) = &speaking {
                wait_for_silence(speaking, &halted, longest);
            }
            saying.store(true, Ordering::Relaxed);
            let played = out.play(&chunk.samples, chunk.sample_rate);
            saying.store(false, Ordering::Relaxed);
            waiting.fetch_sub(chunk.millis(), Ordering::Relaxed);
            if halted.load(Ordering::Relaxed) { Ok(()) } else { played }
        })?);
        self.finish(stop, threads, Some(sink), || {
            self.audio.open_mic(&s.input_device, Framer::new(frame_tx, self.mic_meter.level.clone()))
        })
    }

    /// Ouvre la capture en dernier ; en cas d'échec, arrête les fils déjà lancés.
    fn finish(
        &self,
        stop: Arc<AtomicBool>,
        threads: Vec<JoinHandle<()>>,
        sink: Option<Arc<dyn Sink>>,
        open: impl FnOnce() -> Result<Box<dyn Source>>,
    ) -> Result<Running> {
        match open() {
            Ok(source) => Ok(Running { stop, source, sink, threads }),
            Err(e) => {
                stop.store(true, Ordering::Relaxed);
                for t in threads {
                    let _ = t.join();
                }
                Err(e)
            }
        }
    }

    /// Démarre l'écoute. `reset_voices` : oublie les voix déjà reconnues.
    pub fn start_listen(&self, s: &Settings, target: &Target, reset_voices: bool) -> Result<()> {
        let mut slot = self.listen.lock();
        if let Some(old) = slot.take() {
            old.stop();
        }
        self.require(&reg::listen_models(s))?;
        let status = |text: &str| (self.emit)(Event::Status { scope: Scope::Listen, text: text.into() });
        let models = self.models.listen(s, &status)?;
        let tracker = {
            let mut voices = self.voices.lock();
            if reset_voices || voices.as_ref().is_none_or(|(t, _)| t != target) {
                *voices = Some((target.clone(), Arc::new(Mutex::new(VoiceTracker::new(VOICE_THRESHOLD)))));
            }
            voices.as_ref().map(|(_, t)| t.clone())
        };
        status("Ouverture de la capture…");
        *slot = Some(self.listen_chain(s, target, models, tracker)?);
        let text = if target.exe.is_empty() { "tout le PC".into() } else { target.exe.clone() };
        (self.emit)(Event::Started { scope: Scope::Listen, text });
        Ok(())
    }

    fn listen_chain(
        &self,
        s: &Settings,
        target: &Target,
        m: ListenModels,
        tracker: Option<Arc<Mutex<VoiceTracker>>>,
    ) -> Result<Running> {
        // Face à face, la personne d'en face a son propre bouton.
        let segmenter = if s.ptt && self.audio.takes_turns() {
            let talk = self.talk.clone();
            Segmenter::push_to_talk(&VadConfig::mic(s), Box::new(move || talk.load(Ordering::Relaxed)), false, RELEASE_MS)
        } else {
            Segmenter::auto(&VadConfig::listen(s), &reg::path(self.models.dir(), "silero"), m.denoiser, false)?
        };
        let stop = Arc::new(AtomicBool::new(false));
        let (frame_tx, frame_rx) = bounded(400);
        let (stt_tx, stt_rx) = unbounded();
        let (trad_tx, trad_rx) = unbounded::<Segment>();
        let voices = m.embedder.zip(tracker);
        let mut stt = m.stt;
        let (translators, mut heard, emit) = (m.translators, Heard::new(s), self.emit.clone());
        let threads = vec![
            segment_thread(segmenter, frame_rx, stt_tx, stop.clone(), self.listen_meter.clone())?,
            worker("ecoute-reconnaissance", stt_rx, stop.clone(), move |item| {
                if let Some(seg) = recognize_with_voice(&mut stt, voices.as_ref(), item) {
                    let _ = trad_tx.send(seg);
                }
                Ok(())
            })?,
            worker("ecoute-traduction", trad_rx, stop.clone(), move |mut seg| {
                if subtitle(&translators, &mut heard, &mut seg)? {
                    emit(Event::Line { scope: Scope::Listen, line: seg.line() });
                }
                Ok(())
            })?,
        ];
        self.finish(stop, threads, None, || {
            self.audio.open_app(target, Framer::new(frame_tx, self.listen_meter.level.clone()))
        })
    }
}

type Voices = (Arc<crate::voices::SpeakerEmbedder>, Arc<Mutex<VoiceTracker>>);

/// Transcrit et reconnaît la voix en parallèle (aucun délai ajouté) ; la voix
/// est attribuée ensuite, donc toujours dans l'ordre des phrases.
pub fn recognize_with_voice(stt: &mut SttSession, voices: Option<&Voices>, item: SttItem) -> Option<Segment> {
    let (Some((embedder, tracker)), SttItem::Segment(seg)) = (voices, &item) else {
        return stt.process(item);
    };
    let audio = seg.audio.clone();
    std::thread::scope(|scope| {
        let embedding = scope.spawn(|| embedder.embed(&audio));
        let seg = stt.process(item);
        let embedding = embedding.join();
        let mut seg = seg?;
        match embedding {
            Ok(Ok(e)) => seg.voice = tracker.lock().assign(&e, seg.seconds()),
            Ok(Err(e)) => log::warn!("{e:#}"),
            Err(_) => log::warn!("empreinte vocale interrompue"),
        }
        Some(seg)
    })
}


impl Drop for Engine {
    fn drop(&mut self) {
        self.stop(Scope::Mic);
        self.stop(Scope::Listen);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_phone_waits_for_its_turn() {
        let wait = |speaking: &Arc<AtomicBool>, stop: bool, limit: u64| {
            let t0 = Instant::now();
            wait_for_silence(speaking, &AtomicBool::new(stop), Duration::from_millis(limit));
            t0.elapsed().as_millis()
        };
        let speaking = Arc::new(AtomicBool::new(false));
        assert!(wait(&speaking, false, 1000) < 15);
        speaking.store(true, Ordering::Relaxed);
        assert!(wait(&speaking, true, 1000) < 15);
        assert!((100..200).contains(&wait(&speaking, false, 100)));
        let quiet = speaking.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            quiet.store(false, Ordering::Relaxed);
        });
        assert!((80..400).contains(&wait(&speaking, false, 5000)));
    }

    #[test]
    fn a_short_word_keeps_the_language_of_the_conversation() {
        let mut heard = Heard::new(&Settings { listen_langs: vec![Lang::En, Lang::It], ..Default::default() });
        assert_eq!(heard.guess("No."), "en");
        assert_eq!(heard.guess("Non lo so, vediamo domani."), "it");
        assert_eq!(heard.guess("No."), "it");
        let mut only = Heard::new(&Settings { listen_langs: vec![Lang::De], ..Default::default() });
        assert_eq!(only.guess("Oui, bien sûr."), "de");
        let mut none = Heard::new(&Settings { listen_langs: vec![], ..Default::default() });
        assert_eq!(none.guess("Hello there."), "fr");
    }

    #[test]
    fn catch_up_is_bounded() {
        assert_eq!(catch_up_speed(1.0, 0), 1.0);
        assert_eq!(catch_up_speed(1.0, 2000), 1.0);
        assert!((catch_up_speed(1.0, 4000) - 1.1).abs() < 1e-6);
        assert!((catch_up_speed(1.2, 60_000) - 1.5).abs() < 1e-6);
    }
}
