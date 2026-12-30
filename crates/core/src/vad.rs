//! Découpage de la parole en phrases : VAD (Silero ou TEN) ou push-to-talk.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::Arc;

use anyhow::{ensure, Context, Result};
use sherpa_onnx::{SileroVadModelConfig, TenVadModelConfig, VadModelConfig, VoiceActivityDetector};

use crate::audio::KeyPoller;
use crate::denoise::Denoiser;
use crate::pipeline::{Segment, SttItem};
use crate::settings::{VadConfig, VadModel, FRAME, SAMPLE_RATE};

fn detector(cfg: &VadConfig, model: &Path) -> Result<VoiceActivityDetector> {
    ensure!(model.exists(), "modèle introuvable : {}", model.display());
    let path = Some(model.to_string_lossy().into_owned());
    let silence = cfg.min_silence_ms as f32 / 1000.0;
    let speech = cfg.min_speech_ms as f32 / 1000.0;
    let longest = cfg.max_segment_ms as f32 / 1000.0;
    let mut c = VadModelConfig { sample_rate: SAMPLE_RATE as i32, num_threads: 1, ..Default::default() };
    match cfg.model {
        VadModel::Silero => {
            c.silero_vad = SileroVadModelConfig {
                model: path,
                threshold: cfg.threshold,
                min_silence_duration: silence,
                min_speech_duration: speech,
                window_size: 512,
                max_speech_duration: longest,
            }
        }
        VadModel::Ten => {
            c.ten_vad = TenVadModelConfig {
                model: path,
                threshold: cfg.threshold,
                min_silence_duration: silence,
                min_speech_duration: speech,
                window_size: 256,
                max_speech_duration: longest,
            }
        }
    }
    VoiceActivityDetector::create(&c, 60.0).context("chargement de la détection de parole")
}

/// Derniers échantillons reçus, indexés en absolu comme les segments du VAD.
struct History {
    buf: Vec<f32>,
    total: usize,
}

impl History {
    fn new(size: usize) -> Self {
        Self { buf: vec![0.0; size], total: 0 }
    }

    fn write(&mut self, x: &[f32]) {
        let size = self.buf.len();
        for &v in x {
            self.buf[self.total % size] = v;
            self.total += 1;
        }
    }

    fn read(&self, start: usize, end: usize) -> Vec<f32> {
        let size = self.buf.len();
        let start = start.max(self.total.saturating_sub(size));
        (start..end.min(self.total)).map(|i| self.buf[i % size]).collect()
    }
}

struct Auto {
    vad: VoiceActivityDetector,
    history: History,
    pre_roll: usize,
    /// Recul de la première tranche en continu : le VAD se déclenche
    /// min_speech après le début réel de la parole.
    lookback: usize,
    /// Fin (absolue) du segment précédent.
    last_end: usize,
    denoiser: Option<Arc<Denoiser>>,
    denoised: Vec<f32>,
}

struct Ptt {
    pressed: KeyPoller,
    active: bool,
    pre_roll: VecDeque<Vec<f32>>,
    pre_roll_frames: usize,
    buf: Vec<f32>,
    /// Trames avec la touche enfoncée (hors pré-roll).
    held: usize,
    min_frames: usize,
    max_samples: usize,
    /// Trames gardées après le relâchement, et celles qui restent à prendre.
    tail_frames: usize,
    tail: usize,
}

/// Où couper une phrase trop longue : au plus calme de ses trois dernières
/// secondes, plutôt qu'au milieu d'un mot.
fn quietest(audio: &[f32]) -> usize {
    const SPAN: usize = 5; // 160 ms
    let energy: Vec<f32> = audio.chunks(FRAME).map(|f| f.iter().map(|x| x * x).sum()).collect();
    let from = energy.len().saturating_sub(3 * SAMPLE_RATE as usize / FRAME);
    let calm = |i: &usize| energy[*i..*i + SPAN].iter().sum::<f32>();
    let best = (from..energy.len().saturating_sub(SPAN - 1)).min_by(|a, b| calm(a).total_cmp(&calm(b)));
    best.map_or(audio.len(), |i| (i + SPAN / 2) * FRAME)
}

enum Mode {
    Auto(Box<Auto>),
    Ptt(Ptt),
}

/// Reçoit les trames du micro (ou d'une application) et rend des phrases.
///
/// `pre_roll_ms` d'audio est ajouté avant le début détecté : le VAD peut se
/// déclencher trop tard sur une attaque douce et couper le premier mot.
/// `live` : l'audio de la phrase en cours part aussi au fil de l'eau.
pub struct Segmenter {
    mode: Mode,
    live: bool,
    live_on: bool,
    next_id: u32,
}

impl Segmenter {
    pub fn auto(cfg: &VadConfig, model: &Path, denoiser: Option<Arc<Denoiser>>, live: bool) -> Result<Self> {
        let samples = |ms: u32| (ms * SAMPLE_RATE / 1000) as usize;
        let window = if cfg.model == VadModel::Ten { 256 } else { 512 };
        let pre_roll = samples(cfg.pre_roll_ms);
        let auto = Auto {
            vad: detector(cfg, model)?,
            history: History::new(samples(cfg.pre_roll_ms + cfg.max_segment_ms + cfg.min_silence_ms + 2000)),
            pre_roll,
            lookback: pre_roll + 2 * window + samples(cfg.min_speech_ms + 100),
            last_end: 0,
            denoiser,
            denoised: Vec::new(),
        };
        Ok(Self { mode: Mode::Auto(Box::new(auto)), live, live_on: false, next_id: 0 })
    }

    /// `tail_ms` : audio gardé après le relâchement, quand le doigt part avant la
    /// dernière syllabe ou que le micro arrive en retard.
    pub fn push_to_talk(cfg: &VadConfig, pressed: KeyPoller, live: bool, tail_ms: u32) -> Self {
        let frames = |ms: u32| (ms * SAMPLE_RATE / 1000) as usize / FRAME;
        let ptt = Ptt {
            pressed,
            active: false,
            pre_roll: VecDeque::new(),
            pre_roll_frames: frames(cfg.pre_roll_ms),
            buf: Vec::new(),
            held: 0,
            min_frames: frames(cfg.min_speech_ms).max(1),
            max_samples: frames(cfg.max_segment_ms).max(1) * FRAME,
            tail_frames: frames(tail_ms),
            tail: 0,
        };
        Self { mode: Mode::Ptt(ptt), live, live_on: false, next_id: 0 }
    }

    /// Traite une trame. Renvoie vrai si quelqu'un parle.
    pub fn feed(&mut self, frame: &[f32], out: &mut dyn FnMut(SttItem)) -> bool {
        match &mut self.mode {
            Mode::Auto(a) => {
                let audio = match &a.denoiser {
                    Some(d) => d.run(frame),
                    None => frame.to_vec(),
                };
                self.feed_auto(audio, out)
            }
            Mode::Ptt(_) => self.feed_ptt(frame, out),
        }
    }

    /// Fin du flux : rend la parole en cours.
    pub fn finish(&mut self, out: &mut dyn FnMut(SttItem)) {
        let Mode::Auto(a) = &mut self.mode else { return };
        if let Some(rest) = a.denoiser.as_ref().map(|d| d.flush()) {
            self.feed_auto(rest, out);
        }
        if let Mode::Auto(a) = &mut self.mode {
            a.vad.flush();
        }
        self.pop(out);
    }

    fn feed_auto(&mut self, audio: Vec<f32>, out: &mut dyn FnMut(SttItem)) -> bool {
        // Le débruiteur rend des morceaux de taille variable : le VAD, lui,
        // reçoit toujours des trames entières.
        let chunks: Vec<Vec<f32>> = {
            let Mode::Auto(a) = &mut self.mode else { return false };
            if a.denoiser.is_none() {
                vec![audio]
            } else {
                a.denoised.extend(audio);
                let whole = a.denoised.len() / FRAME * FRAME;
                a.denoised.drain(..whole).collect::<Vec<_>>().chunks(FRAME).map(<[f32]>::to_vec).collect()
            }
        };
        for chunk in chunks {
            let Mode::Auto(a) = &mut self.mode else { return false };
            a.history.write(&chunk);
            a.vad.accept_waveform(&chunk);
            if self.live {
                if self.live_on {
                    out(SttItem::Live { samples: chunk, start: false });
                } else if a.vad.detected() {
                    let end = a.history.total;
                    let start = end.saturating_sub(a.lookback).max(a.last_end);
                    out(SttItem::Live { samples: a.history.read(start, end), start: true });
                    self.live_on = true;
                }
            }
            self.pop(out); // la phrase juste après sa dernière tranche
        }
        matches!(&self.mode, Mode::Auto(a) if a.vad.detected())
    }

    fn pop(&mut self, out: &mut dyn FnMut(SttItem)) {
        loop {
            let audio = {
                let Mode::Auto(a) = &mut self.mode else { return };
                let Some(front) = a.vad.front() else { return };
                let start = front.start().max(0) as usize;
                // Jamais avant la fin du segment précédent : pas d'audio transcrit deux fois.
                let mut audio = a.history.read(start.saturating_sub(a.pre_roll).max(a.last_end), start);
                audio.extend_from_slice(front.samples());
                a.last_end = start + front.samples().len();
                a.vad.pop();
                audio
            };
            self.emit(audio, out);
        }
    }

    fn feed_ptt(&mut self, frame: &[f32], out: &mut dyn FnMut(SttItem)) -> bool {
        let Mode::Ptt(p) = &mut self.mode else { return false };
        let mut done = None;
        let down = (p.pressed)();
        let tail = !down && p.active && p.tail > 0;
        if down {
            p.tail = p.tail_frames;
        } else if tail {
            p.tail -= 1;
        }
        if down || tail {
            if !p.active {
                p.active = true;
                p.held = 0;
                p.buf = p.pre_roll.drain(..).flatten().collect();
            }
            p.buf.extend_from_slice(frame);
            p.held += down as usize;
            if self.live {
                let samples = if self.live_on { frame.to_vec() } else { p.buf.clone() };
                out(SttItem::Live { samples, start: !self.live_on });
                self.live_on = true;
            }
            if p.buf.len() >= p.max_samples {
                // En continu, tout est déjà parti à la reconnaissance.
                let cut = if self.live { p.buf.len() } else { quietest(&p.buf) };
                let rest = p.buf.split_off(cut);
                done = Some(std::mem::replace(&mut p.buf, rest));
            }
        } else {
            if p.active {
                p.active = false;
                let buf = std::mem::take(&mut p.buf);
                if p.held >= p.min_frames && !buf.is_empty() {
                    done = Some(buf);
                }
                self.live_on = false;
            }
            p.pre_roll.push_back(frame.to_vec());
            while p.pre_roll.len() > p.pre_roll_frames {
                p.pre_roll.pop_front();
            }
        }
        let active = p.active;
        if let Some(audio) = done {
            self.emit(audio, out);
        }
        active
    }

    fn emit(&mut self, audio: Vec<f32>, out: &mut dyn FnMut(SttItem)) {
        self.live_on = false;
        self.next_id += 1;
        out(SttItem::Segment(Segment::new(self.next_id, audio)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn history_wraps() {
        let mut h = History::new(4);
        h.write(&[1.0, 2.0, 3.0]);
        h.write(&[4.0, 5.0, 6.0]);
        assert_eq!(h.read(0, 10), [3.0, 4.0, 5.0, 6.0]);
        assert_eq!(h.read(4, 5), [5.0]);
        assert!(h.read(9, 12).is_empty());
    }

    #[test]
    fn push_to_talk_keeps_pre_roll_and_rejects_taps() {
        let key = Arc::new(AtomicBool::new(false));
        let poll = key.clone();
        let cfg = VadConfig::mic(&Default::default());
        let mut s = Segmenter::push_to_talk(&cfg, Box::new(move || poll.load(Ordering::Relaxed)), false, 0);
        let mut got = Vec::new();
        let mut run = |s: &mut Segmenter, down: bool, n: usize| {
            key.store(down, Ordering::Relaxed);
            for _ in 0..n {
                s.feed(&[0.1; FRAME], &mut |i| if let SttItem::Segment(x) = i { got.push(x.audio.len() / FRAME) });
            }
        };
        run(&mut s, false, 20);
        run(&mut s, true, 3); // appui trop court
        run(&mut s, false, 20);
        run(&mut s, true, 30);
        run(&mut s, false, 1);
        assert_eq!(got, [30 + 6]); // 200 ms de pré-roll = 6 trames
    }

    /// Doigt : la fin du dernier mot est gardée, un effleurement ne compte pas.
    #[test]
    fn a_released_button_keeps_the_last_syllable() {
        let key = Arc::new(AtomicBool::new(false));
        let poll = key.clone();
        let cfg = VadConfig::mic(&Default::default());
        let mut s = Segmenter::push_to_talk(&cfg, Box::new(move || poll.load(Ordering::Relaxed)), false, 256);
        let mut got = Vec::new();
        let mut speaking = Vec::new();
        for (down, n) in [(false, 20), (true, 3), (false, 20), (true, 30), (false, 4), (true, 10), (false, 9)] {
            key.store(down, Ordering::Relaxed);
            for _ in 0..n {
                let on = s.feed(&[0.1; FRAME], &mut |i| if let SttItem::Segment(x) = i { got.push(x.audio.len() / FRAME) });
                speaking.push(on);
            }
        }
        // Rappuyé avant la fin des 8 trames de queue : la même phrase continue.
        assert_eq!(got, [6 + 30 + 4 + 10 + 8]);
        assert_eq!(speaking.last(), Some(&false));
    }

    #[test]
    fn a_long_sentence_is_cut_where_it_is_quiet() {
        let cfg = VadConfig::mic(&Default::default());
        let mut s = Segmenter::push_to_talk(&cfg, Box::new(|| true), false, 0);
        let longest = cfg.max_segment_ms as usize * SAMPLE_RATE as usize / 1000 / FRAME;
        let pause = longest - 40..longest - 30;
        let mut got = Vec::new();
        for i in 0..longest {
            let level = if pause.contains(&i) { 0.001 } else { 0.1 };
            s.feed(&[level; FRAME], &mut |x| if let SttItem::Segment(x) = x { got.push(x.audio.len() / FRAME) });
        }
        assert!(got.len() == 1 && pause.contains(&got[0]), "{got:?}, pause {pause:?}");
        let Mode::Ptt(p) = &s.mode else { unreachable!() };
        assert_eq!(p.buf.len() / FRAME + got[0], longest); // rien de perdu
    }
}
