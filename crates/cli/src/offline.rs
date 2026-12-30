//! Chaîne complète sur un WAV, étage par étage, sans fil ni audio.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{ensure, Result};
use ia_vocal_core::audio::resample;
use ia_vocal_core::engine::{recognize_with_voice, subtitle, translate, Heard};
use ia_vocal_core::models::Models;
use ia_vocal_core::pipeline::SttItem;
use ia_vocal_core::registry as reg;
use ia_vocal_core::settings::{Settings, VadConfig, FRAME, SAMPLE_RATE};
use ia_vocal_core::vad::Segmenter;
use ia_vocal_core::voices::VoiceTracker;
use parking_lot::Mutex;

#[derive(clap::Args)]
pub struct Args {
    /// WAV à traiter
    input: PathBuf,
    /// WAV de la voix traduite
    #[arg(long)]
    output: Option<PathBuf>,
    /// Chaîne de l'écoute : parole étrangère -> sous-titres français
    #[arg(long)]
    listen: bool,
    /// Une phrase par ligne « entendu<TAB>traduit », sans les temps
    #[arg(long)]
    plain: bool,
    /// Fichier entier d'un coup, sans découpage
    #[arg(long)]
    whole: bool,
}

pub fn read_wav(path: &Path) -> Result<Vec<f32>> {
    let mut wav = hound::WavReader::open(path)?;
    let spec = wav.spec();
    let raw: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => wav.samples::<f32>().collect::<Result<_, _>>()?,
        hound::SampleFormat::Int => {
            let scale = (1i64 << (spec.bits_per_sample - 1)) as f32;
            wav.samples::<i32>().map(|s| s.map(|v| v as f32 / scale)).collect::<Result<_, _>>()?
        }
    };
    let n = spec.channels as usize;
    let mono: Vec<f32> = raw.chunks_exact(n).map(|c| c.iter().sum::<f32>() / n as f32).collect();
    Ok(resample(&mono, spec.sample_rate, SAMPLE_RATE))
}

fn median(mut v: Vec<f32>) -> f32 {
    v.sort_by(f32::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(0.0)
}

pub fn run(models_dir: &Path, s: &Settings, args: &Args) -> Result<()> {
    let audio = read_wav(&args.input)?;
    let models = Models::new(models_dir);
    let quiet = |_: &str| {};
    let split = |cfg: &VadConfig, denoiser, live| -> Result<Vec<SttItem>> {
        if args.whole {
            return Ok(vec![SttItem::Segment(ia_vocal_core::pipeline::Segment::new(1, audio.clone()))]);
        }
        let mut seg = Segmenter::auto(cfg, &reg::path(models_dir, reg::vad_key(cfg.model)), denoiser, live)?;
        let mut items = Vec::new();
        // un peu de silence autour, comme au micro
        let padded = [vec![0.0; 8000], audio.clone(), vec![0.0; 16000]].concat();
        for frame in padded.as_chunks::<FRAME>().0 {
            seg.feed(frame, &mut |i| items.push(i));
        }
        seg.finish(&mut |i| items.push(i));
        Ok(items)
    };
    let mut waits = Vec::new();
    let mut lines = 0;
    if args.listen {
        let mut m = models.listen(s, &quiet)?;
        let items = split(&VadConfig::listen(s), m.denoiser.clone(), false)?;
        let voices = m.embedder.take().map(|e| (e, Arc::new(Mutex::new(VoiceTracker::new(0.5)))));
        let mut heard = Heard::new(s);
        for item in items {
            let Some(mut seg) = recognize_with_voice(&mut m.stt, voices.as_ref(), item) else { continue };
            if !subtitle(&m.translators, &mut heard, &mut seg)? {
                continue;
            }
            lines += 1;
            waits.push(seg.stt_ms + seg.trad_ms);
            if args.plain {
                println!("{}\t{}", seg.src_text, seg.dst_text);
            } else {
                let voice = seg.voice.map_or("voix ?".into(), |v| format!("voix {}", v + 1));
                println!("[{}] {voice} {} : {}\n     FR : {}", seg.id, seg.lang.to_uppercase(), seg.src_text, seg.dst_text);
                println!("     reconnaissance {:.0} ms, traduction {:.0} ms", seg.stt_ms, seg.trad_ms);
            }
        }
    } else {
        let mut m = models.mic(s, &quiet)?;
        let mut voice = Vec::new();
        for item in split(&VadConfig::mic(s), None, m.live)? {
            let Some(mut seg) = m.stt.process(item) else { continue };
            if !translate(&m.translator, &mut seg)? {
                continue;
            }
            lines += 1;
            let mut said = seg.clone();
            m.synth.process(seg, s.voice(), &|| s.speed, &mut |chunk| {
                if let Some(first) = &chunk.first_of {
                    said = first.clone();
                }
                voice.extend_from_slice(&chunk.samples);
            });
            voice.extend(vec![0.0; m.synth.sample_rate() as usize / 4]); // respiration
            waits.push(said.stt_ms + said.trad_ms + said.tts_ms);
            if args.plain {
                println!("{}\t{}", said.src_text, said.dst_text);
            } else {
                println!("[{}] FR : {}\n     -> : {}", said.id, said.src_text, said.dst_text);
                println!(
                    "     reconnaissance {:.0} ms, traduction {:.0} ms, 1re phrase {:.0} ms -> {:.0} ms avant le son",
                    said.stt_ms, said.trad_ms, said.tts_ms, said.stt_ms + said.trad_ms + said.tts_ms
                );
            }
        }
        if let Some(path) = &args.output {
            let spec = hound::WavSpec {
                channels: 1,
                sample_rate: m.synth.sample_rate(),
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            };
            let mut wav = hound::WavWriter::create(path, spec)?;
            for x in &voice {
                wav.write_sample((x.clamp(-1.0, 1.0) * 32767.0) as i16)?;
            }
            wav.finalize()?;
        }
    }
    ensure!(lines > 0, "aucune parole reconnue");
    eprintln!("{lines} phrases, attente médiane {:.0} ms", median(waits));
    Ok(())
}
