//! IA Vocal en ligne de commande.

mod live;
mod offline;

use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};
use ia_vocal_core::settings::Settings;

#[derive(Parser)]
#[command(about = "IA Vocal en ligne de commande", version)]
struct Cli {
    /// Dossier des modèles
    #[arg(long, global = true, default_value = "models")]
    models: PathBuf,
    /// Réglage à changer, par exemple : --set lang=ru --set silence_ms=100
    #[arg(long = "set", global = true, value_name = "CLE=VALEUR")]
    set: Vec<String>,
    /// Préréglage de départ
    #[arg(long, global = true)]
    preset: Option<String>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Traite un WAV sans micro ni câble virtuel, et affiche les temps
    Offline(offline::Args),
    /// Traduit le micro, ou écoute une application, en direct
    Live(live::Args),
    /// Micros, sorties et applications qui jouent du son
    Devices,
    /// Télécharge les modèles nécessaires aux réglages
    Download {
        /// Modèles voulus ; par défaut, ceux des réglages
        keys: Vec<String>,
    },
}

fn settings(cli: &Cli) -> Result<Settings> {
    use ia_vocal_core::presets;
    let mut s = Settings::default();
    if let Some(name) = &cli.preset {
        let list = presets::builtin();
        let p = list.iter().find(|p| p.name.eq_ignore_ascii_case(name));
        s = presets::apply(&s, &p.ok_or_else(|| anyhow::anyhow!("préréglage inconnu : {name}"))?.values)?;
    }
    let mut values = presets::Values::new();
    for pair in &cli.set {
        let (key, value) = pair.split_once('=').ok_or_else(|| anyhow::anyhow!("attendu CLE=VALEUR : {pair}"))?;
        // Nombre ou booléen s'il se lit comme tel, sinon texte.
        values.insert(key.into(), serde_json::from_str(value).unwrap_or_else(|_| value.into()));
    }
    let known = serde_json::to_value(&s)?;
    if let Some(bad) = values.keys().find(|k| known.get(k).is_none()) {
        anyhow::bail!("réglage inconnu : {bad}");
    }
    for (k, v) in &values {
        let mut all = serde_json::to_value(&s)?;
        all[k] = v.clone();
        s = serde_json::from_value(all)?;
    }
    Ok(s.sane())
}

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).format_timestamp(None).init();
    let cli = Cli::parse();
    let s = settings(&cli)?;
    match &cli.command {
        Command::Offline(args) => offline::run(&cli.models, &s, args),
        Command::Live(args) => live::run(&cli.models, &s, args),
        Command::Devices => live::devices(),
        Command::Download { keys } => {
            let mut keys: Vec<&str> = keys.iter().map(String::as_str).collect();
            if keys.is_empty() {
                keys.extend(ia_vocal_core::registry::mic_models(&s));
                keys.extend(ia_vocal_core::registry::listen_models(&s));
            }
            for m in ia_vocal_core::registry::missing(&cli.models, &keys) {
                ia_vocal_core::download::install(m, &cli.models, &|| false, &mut |done, total, unpack| {
                    let pct = (done * 100).checked_div(total).unwrap_or(0);
                    eprint!("\r{} : {}", m.label, if unpack { "extraction…".into() } else { format!("{pct} %   ") });
                })?;
                eprintln!("\r{} : prêt        ", m.label);
            }
            Ok(())
        }
    }
}
