//! Android : AAudio, micro et haut-parleur par défaut du téléphone.
//!
//! Le téléphone est posé entre deux personnes : le haut-parleur est à côté du
//! micro. Pendant qu'une traduction est dite, le micro ne rend que du silence,
//! sinon l'application se traduirait elle-même.
//!
//! Android interdit de capter le son des autres applications : « écouter »,
//! c'est écouter la personne en face, avec le même micro.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use ia_vocal_core::audio::{resample, App, Backend, Cable, Device, Framer, KeyPoller, Sink, Source, Target};
use ia_vocal_core::settings::{FRAME, SAMPLE_RATE};
use ndk::audio::{
    AudioContentType, AudioDirection, AudioError, AudioFormat, AudioInputPreset, AudioStream, AudioStreamBuilder,
    AudioUsage,
};

use crate::capture::Capture;

const BLOCK_MS: u32 = 20;
/// Écho de la pièce et retard du haut-parleur, après la fin d'une phrase dite.
const TAIL: Duration = Duration::from_millis(300);
const TIMEOUT_NS: i64 = 500_000_000;

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// Moment jusqu'où le micro reste muet.
#[derive(Clone, Default)]
struct Quiet(Arc<Mutex<Option<Instant>>>);

impl Quiet {
    fn during(&self, speech: Duration) {
        let end = Instant::now() + speech + TAIL;
        let mut until = locked(&self.0);
        *until = Some(until.map_or(end, |u| u.max(end)));
    }

    fn now(&self) -> bool {
        locked(&self.0).is_some_and(|until| Instant::now() < until)
    }

    fn clear(&self) {
        *locked(&self.0) = None;
    }
}

#[derive(Default)]
pub struct Android {
    quiet: Quiet,
}

/// Flux AAudio, utilisé par un seul fil à la fois.
struct Stream(AudioStream);

// SAFETY : AAudio accepte qu'un flux change de fil ; ici un `Mutex` ou la
// capture garantissent qu'un seul s'en sert à la fois.
unsafe impl Send for Stream {}

/// `ndk` 0.9 rend un nombre (positif) de trames comme une erreur ; les vraies
/// erreurs d'AAudio sont toutes négatives.
fn frames(result: Result<u32, AudioError>) -> Result<usize, AudioError> {
    match result {
        Ok(n) => Ok(n as usize),
        Err(e) => match i32::from(e) {
            n if n > 0 => Ok(n as usize),
            _ => Err(e),
        },
    }
}

impl Stream {
    fn read(&self, buffer: &mut [f32]) -> Result<usize, AudioError> {
        // SAFETY : flux mono en f32, `buffer` contient `len` trames.
        frames(unsafe { self.0.read(buffer.as_mut_ptr().cast(), buffer.len() as i32, TIMEOUT_NS) })
    }

    fn write(&self, samples: &[f32]) -> Result<usize, AudioError> {
        // SAFETY : flux mono en f32, `samples` contient `len` trames.
        frames(unsafe { self.0.write(samples.as_ptr().cast(), samples.len() as i32, TIMEOUT_NS) })
    }
}

fn open(direction: AudioDirection, rate: u32) -> Result<Stream> {
    let builder = AudioStreamBuilder::new()?
        .direction(direction)
        .sample_rate(rate as i32)
        .channel_count(1)
        .format(AudioFormat::PCM_Float);
    let builder = match direction {
        AudioDirection::Input => builder.input_preset(AudioInputPreset::VoiceRecognition),
        _ => builder.usage(AudioUsage::Media).content_type(AudioContentType::Speech),
    };
    let stream = builder.open_stream()?;
    stream.request_start()?;
    Ok(Stream(stream))
}

struct Mic {
    stream: Stream,
    buffer: Vec<f32>,
    quiet: Quiet,
}

fn open_input() -> Result<Stream> {
    open(AudioDirection::Input, SAMPLE_RATE)
        .map_err(|e| anyhow!("micro inaccessible, vérifie que l'application a le droit de s'en servir ({e})"))
}

impl Mic {
    fn step(&mut self, out: &mut Framer) -> Result<()> {
        match self.stream.read(&mut self.buffer) {
            Ok(n) if self.quiet.now() => out.silence(n),
            Ok(n) => out.push(&self.buffer[..n]),
            // Casque branché ou débranché : Android ferme le flux, on le rouvre.
            Err(AudioError::Disconnected) => self.stream = open_input()?,
            Err(e) => return Err(anyhow!("micro : {e}")),
        }
        Ok(())
    }
}

/// Haut-parleur, écrit par blocs de 20 ms : l'arrêt est immédiat.
struct Speaker {
    rate: u32,
    stream: Mutex<Stream>,
    stop: AtomicBool,
    quiet: Quiet,
}

impl Speaker {
    /// Audio écrit mais pas encore entendu.
    fn waiting(&self, stream: &Stream) -> Duration {
        let frames = (stream.0.frames_written() - stream.0.frames_read()).max(0);
        Duration::from_secs_f64(frames as f64 / self.rate as f64)
    }
}

impl Sink for Speaker {
    fn play(&self, samples: &[f32], sample_rate: u32) -> Result<()> {
        let samples = resample(samples, sample_rate, self.rate);
        let mut stream = locked(&self.stream);
        for block in samples.chunks((self.rate * BLOCK_MS / 1000) as usize) {
            let mut rest = block;
            while !rest.is_empty() {
                if self.stop.load(Ordering::Relaxed) {
                    let _ = stream.0.request_pause(); // coupe aussi ce qui est en tampon
                    self.quiet.clear();
                    return Ok(());
                }
                self.quiet.during(self.waiting(&stream) + Duration::from_millis(BLOCK_MS as u64));
                match stream.write(rest) {
                    Ok(n) => rest = &rest[n..],
                    Err(AudioError::Disconnected) => *stream = open(AudioDirection::Output, self.rate)?,
                    Err(e) => return Err(anyhow!("lecture audio : {e}")),
                }
            }
        }
        self.quiet.during(self.waiting(&stream));
        Ok(())
    }

    fn abort(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Android {
    fn microphone(&self, mut out: Framer) -> Result<Box<dyn Source>> {
        let quiet = self.quiet.clone();
        Capture::start(move || {
            let mut mic = Mic { stream: open_input()?, buffer: vec![0.0; FRAME], quiet };
            Ok(move || mic.step(&mut out))
        })
    }
}

/// Android choisit lui-même le micro et la sortie (haut-parleur, casque…).
impl Backend for Android {
    fn inputs(&self) -> Result<Vec<Device>> {
        Ok(Vec::new())
    }

    fn outputs(&self) -> Result<Vec<Device>> {
        Ok(Vec::new())
    }

    fn open_mic(&self, _device: &str, out: Framer) -> Result<Box<dyn Source>> {
        self.microphone(out)
    }

    fn open_output(&self, _device: &str, sample_rate: u32, _monitor: bool) -> Result<Arc<dyn Sink>> {
        let stream = open(AudioDirection::Output, sample_rate).map_err(|e| anyhow!("haut-parleur inaccessible ({e})"))?;
        // Sinon la fin d'une phrase coupée laisserait le micro muet.
        self.quiet.clear();
        Ok(Arc::new(Speaker {
            rate: sample_rate,
            stream: Mutex::new(stream),
            stop: AtomicBool::new(false),
            quiet: self.quiet.clone(),
        }))
    }

    fn open_speaker(&self, sample_rate: u32) -> Result<Arc<dyn Sink>> {
        self.open_output("", sample_rate, false)
    }

    fn takes_turns(&self) -> bool {
        true
    }

    fn cable(&self) -> Cable {
        Cable { ready: true, mic: String::new() }
    }

    fn apps(&self) -> Result<Vec<App>> {
        Ok(Vec::new())
    }

    fn open_app(&self, _target: &Target, out: Framer) -> Result<Box<dyn Source>> {
        self.microphone(out)
    }

    fn key_poller(&self, _key: &str) -> Result<Option<KeyPoller>> {
        Ok(None)
    }
}
