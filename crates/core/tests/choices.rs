//! Tout ce que l'interface propose doit vraiment marcher.
//! `IAV_MODELS=$PWD/models cargo test --release -p ia-vocal-core --test choices -- --include-ignored`

use std::path::PathBuf;

use ia_vocal_core::registry::{self as reg, Model};
use ia_vocal_core::settings::Lang;
use ia_vocal_core::tts::{is_british, Synthesizer};

/// Chaque voix installée parle, avec son propre timbre, et suit la vitesse.
#[test]
#[ignore = "demande les modèles"]
fn every_voice_speaks() {
    let models = PathBuf::from(std::env::var("IAV_MODELS").expect("IAV_MODELS"));
    let mut heard: Vec<(String, Vec<f32>)> = Vec::new();
    let mut faults = Vec::new();
    for (lang, text) in [(Lang::En, "Wait for me, I will be back in two minutes."), (Lang::Ru, "Подожди меня, я вернусь через две минуты.")] {
        let mut loaded: Option<(String, Synthesizer)> = None;
        for v in reg::voices(lang) {
            let model = Model::get(v.model);
            if !model.installed(&models) {
                println!("{} : modèle absent, non essayée", v.label);
                continue;
            }
            let british = is_british(v.id);
            let key = format!("{} {british}", v.model);
            if loaded.as_ref().is_none_or(|(k, _)| *k != key) {
                loaded = Some((key, Synthesizer::load(v.model, &models.join(model.path), british, 4).unwrap()));
            }
            let (_, tts) = loaded.as_ref().unwrap();
            let [normal, fast] = [1.0, 1.5].map(|speed| tts.say(text, v.id, speed).unwrap());
            let rms = (normal.iter().map(|x| x * x).sum::<f32>() / normal.len() as f32).sqrt();
            let ratio = fast.len() as f32 / normal.len() as f32;
            println!("{} : {:.2} s, niveau {rms:.3}, vitesse x1,5 -> {ratio:.2}", v.label, normal.len() as f32 / tts.sample_rate() as f32);
            let mut check = |ok: bool, what: &str| {
                if !ok {
                    faults.push(format!("{} {what}", v.label));
                }
            };
            check(rms > 0.01, "est muette");
            check(ratio < 0.9, "ignore la vitesse");
            check(heard.iter().all(|(_, other)| *other != normal), "répète une autre voix");
            heard.push((v.label, normal));
        }
    }
    assert!(!heard.is_empty(), "aucune voix dans {} : donner un chemin absolu", models.display());
    assert!(faults.is_empty(), "{faults:#?}");
}
