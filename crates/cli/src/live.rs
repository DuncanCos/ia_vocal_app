//! Traduction en direct, sans interface.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{bail, Result};
use ia_vocal_core::audio::Target;
use ia_vocal_core::engine::Engine;
use ia_vocal_core::pipeline::{Event, Scope};
use ia_vocal_core::settings::Settings;

#[derive(clap::Args)]
pub struct Args {
    /// Écoute une application (nom du programme) et affiche ses sous-titres
    #[arg(long, value_name = "PROGRAMME")]
    listen: Option<String>,
    /// Écoute tout le PC, sauf IA Vocal
    #[arg(long, conflicts_with = "listen")]
    listen_all: bool,
    /// Ne traduit pas le micro
    #[arg(long)]
    no_voice: bool,
}

pub fn run(models: &Path, s: &Settings, args: &Args) -> Result<()> {
    let show = |event: Event| match event {
        Event::Status { text, .. } => eprintln!("{text}"),
        Event::Started { scope: Scope::Mic, text } => eprintln!("Micro ouvert, parle en français. {text}\nCtrl+C pour arrêter."),
        Event::Started { scope: Scope::Listen, text } => eprintln!("Écoute : {text}. Ctrl+C pour arrêter."),
        Event::Stopped { .. } => {}
        Event::Error { text, .. } => eprintln!("Erreur : {text}"),
        Event::Line { scope: Scope::Mic, line } => {
            println!("FR : {}\n->   {}   ({:.0} ms)", line.src, line.dst, line.latency_ms)
        }
        Event::Line { scope: Scope::Listen, line } => {
            let voice = line.voice.map_or(String::new(), |v| format!("voix {} ", v + 1));
            println!("[{voice}{}] {}\n     {}   ({:.0} ms)", line.lang, line.src, line.dst, line.latency_ms)
        }
    };
    let engine = Engine::new(models, ia_vocal_audio::system(), Arc::new(show));
    let target = args.listen.clone().map(|exe| Target { exe, pid: 0 });
    let target = target.or(args.listen_all.then(Target::default));
    if args.no_voice && target.is_none() {
        bail!("rien à faire : --no-voice sans --listen");
    }
    if let Some(t) = &target {
        engine.start_listen(s, t, true)?;
    }
    if !args.no_voice {
        engine.start_mic(s)?;
    }
    loop {
        std::thread::sleep(Duration::from_millis(500));
        for scope in [Scope::Mic, Scope::Listen] {
            if let Some(why) = engine.failed(scope) {
                bail!("{why}");
            }
        }
    }
}

pub fn devices() -> Result<()> {
    let audio = ia_vocal_audio::system();
    println!("Micros (--set input_device=…)");
    for d in audio.inputs()? {
        println!("  {}\n      {}", d.name, d.id);
    }
    println!("Sorties (--set output_device=…)");
    for d in audio.outputs()? {
        println!("  {}\n      {}", d.name, d.id);
    }
    println!("Applications (live --listen …)");
    for a in audio.apps()? {
        println!("  {}\n      {}", a.label, a.exe);
    }
    Ok(())
}
