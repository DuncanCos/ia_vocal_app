//! Moteur complet en direct, silencieux : un WAV joué dans une sortie virtuelle
//! temporaire sert de micro ou d'application. Demande les modèles :
//!     IAV_MODELS=…/models IAV_WAV=fr.wav cargo test -p ia-vocal-audio --release --test engine -- --ignored
#![cfg(target_os = "linux")]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ia_vocal_audio::linux::{pulse::Conn, Linux};
use ia_vocal_core::audio::{Backend, Framer, Level, Target};
use ia_vocal_core::engine::Engine;
use ia_vocal_core::pipeline::{Event, Line, Scope};
use ia_vocal_core::settings::{Settings, SttBackend};

fn modules(conn: &mut Conn, names: &[&str]) -> Vec<u32> {
    let load = |n: &&str| {
        let args = format!("sink_name={n} channels=1 channel_map=mono sink_properties='priority.session=0'");
        conn.load_module("module-null-sink", &args).unwrap()
    };
    names.iter().map(load).collect()
}

struct Cleanup(Vec<u32>);
impl Drop for Cleanup {
    fn drop(&mut self) {
        let mut conn = Conn::open("iav test").unwrap();
        for m in &self.0 {
            let _ = conn.unload_module(*m);
        }
    }
}

/// Lecteur détaché, arrêté à la fin : laissé en marche, PipeWire le déplacerait
/// vers les vrais haut-parleurs quand sa sortie temporaire disparaît.
struct Player(String);

impl Drop for Player {
    fn drop(&mut self) {
        let _ = std::process::Command::new("kill").arg(&self.0).stderr(std::process::Stdio::null()).status();
    }
}

fn paplay(wav: &str, device: &str) -> Player {
    let cmd = format!("exec paplay --device={device} '{wav}' >/dev/null 2>&1 & echo $!");
    let out = std::process::Command::new("sh").args(["-c", &cmd]).output().unwrap();
    Player(String::from_utf8(out.stdout).unwrap().trim().into())
}

type Lines = Arc<Mutex<Vec<(Scope, Line)>>>;

fn wait(lines: &Lines, scope: Scope, n: usize, seconds: u64) -> Vec<Line> {
    let end = Instant::now() + Duration::from_secs(seconds);
    loop {
        let got: Vec<Line> =
            lines.lock().unwrap().iter().filter(|(s, _)| *s == scope).map(|(_, l)| l.clone()).collect();
        if got.len() >= n || Instant::now() > end {
            return got;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
#[ignore = "demande un serveur son et les modèles"]
fn voice_and_listening() {
    let var = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("{k} manquant"));
    let models = PathBuf::from(var("IAV_MODELS"));
    let tests = models.join("sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/test_wavs");
    let (fr, en) = (tests.join("fr.wav"), tests.join("en.wav"));
    let _cleanup = Cleanup(modules(&mut Conn::open("iav test").unwrap(), &["iav_t_voix", "iav_t_jeu", "iav_t_sortie"]));

    let lines = Lines::default();
    let l = lines.clone();
    let emit = Arc::new(move |e: Event| match e {
        Event::Line { scope, line } => l.lock().unwrap().push((scope, line)),
        other => println!("{other:?}"),
    });
    let engine = Engine::new(&models, Arc::new(Linux::default()), emit);
    let mut s = Settings {
        input_device: "iav_t_voix.monitor".into(),
        output_device: "iav_t_sortie".into(),
        ..Default::default()
    };

    // Ce qui sort vraiment du haut-parleur virtuel.
    let (tx, rx) = crossbeam_channel::unbounded();
    let heard = Linux::default().open_mic("iav_t_sortie.monitor", Framer::new(tx, Level::default())).unwrap();

    let t0 = Instant::now();
    engine.start_mic(&s).unwrap();
    println!("démarrage : {:.1} s", t0.elapsed().as_secs_f32());
    let _player1 = paplay(fr.to_str().unwrap(), "iav_t_voix");
    let got = wait(&lines, Scope::Mic, 1, 15);
    println!("{got:#?}");
    assert!(got[0].src.starts_with("Ne vous demandez pas"));
    assert!(got[0].latency_ms < 3000.0);
    std::thread::sleep(Duration::from_millis(1500));
    let loud = rx.try_iter().filter(|f| f.iter().any(|x| x.abs() > 0.05)).count();
    println!("voix entendue : {:.1} s", loud as f32 * 0.032);
    assert!(loud > 20);

    // Écoute en même temps que le micro.
    engine.start_listen(&s, &Target { exe: "pacat".into(), pid: 0 }, true).map_err(|e| println!("{e:#}")).ok();
    if !engine.running(Scope::Listen) {
        // paplay doit tourner pour être trouvé
        let _player2 = paplay(en.to_str().unwrap(), "iav_t_jeu");
        std::thread::sleep(Duration::from_millis(300));
        engine.start_listen(&s, &Target { exe: "pacat".into(), pid: 0 }, true).unwrap();
        std::thread::sleep(Duration::from_secs(8));
    }
    lines.lock().unwrap().clear();
    let _player3 = paplay(en.to_str().unwrap(), "iav_t_jeu");
    let got = wait(&lines, Scope::Listen, 1, 15);
    println!("{got:#?}");
    assert!(got[0].src.contains("country") && got[0].dst.contains("pays") && got[0].voice == Some(0));

    // Changement de réglages à chaud : ne recharge que la reconnaissance.
    s.stt = SttBackend::Nemotron;
    s.voice_en = "inflect".into();
    s.silence_ms = 150;
    let t0 = Instant::now();
    engine.start_mic(&s).unwrap();
    println!("redémarrage : {:.1} s", t0.elapsed().as_secs_f32());
    lines.lock().unwrap().clear();
    let _player4 = paplay(fr.to_str().unwrap(), "iav_t_voix");
    let got = wait(&lines, Scope::Mic, 1, 15);
    println!("{got:#?}");
    assert!(!got.is_empty() && got[0].latency_ms < 1500.0);

    // Une fois tout dit, plus rien n'est « en cours » : l'interface l'afficherait à tort.
    use std::sync::atomic::Ordering::Relaxed;
    let busy = || [&engine.mic_meter, &engine.listen_meter].iter().any(|m| m.working.load(Relaxed) > 0 || m.saying.load(Relaxed));
    assert!(busy(), "la première phrase vient de commencer à être dite");
    let t0 = Instant::now();
    while busy() && t0.elapsed() < Duration::from_secs(12) {
        std::thread::sleep(Duration::from_millis(20));
    }
    println!("retour au calme : {:.1} s", t0.elapsed().as_secs_f32());
    assert!(!busy());

    let t0 = Instant::now();
    engine.stop(Scope::Mic);
    engine.stop(Scope::Listen);
    println!("arrêt : {} ms", t0.elapsed().as_millis());
    assert!(t0.elapsed() < Duration::from_millis(1500));
    assert!(engine.mic_meter.level.get() == 0.0);
    drop(heard);
}

/// L'aperçu d'une voix s'entend dans la sortie par défaut, ici remplacée par une
/// sortie virtuelle, et jamais dans le micro virtuel.
#[test]
#[ignore = "demande un serveur son et les modèles"]
fn a_voice_can_be_previewed() {
    let models = PathBuf::from(std::env::var("IAV_MODELS").expect("IAV_MODELS manquant"));
    let _cleanup = Cleanup(modules(&mut Conn::open("iav test").unwrap(), &["iav_t_apercu"]));
    std::env::set_var("PULSE_SINK", "iav_t_apercu");
    let engine = Engine::new(&models, Arc::new(Linux::default()), Arc::new(|_| {}));
    let (tx, rx) = crossbeam_channel::unbounded();
    let _heard = Linux::default().open_mic("iav_t_apercu.monitor", Framer::new(tx, Level::default())).unwrap();
    engine.preview(ia_vocal_core::settings::Lang::En, "inflect", 1.0).unwrap();
    std::env::remove_var("PULSE_SINK");
    std::thread::sleep(Duration::from_millis(400));
    let loud = rx.try_iter().filter(|f| f.iter().any(|x| x.abs() > 0.05)).count() as f32 * 0.032;
    println!("aperçu entendu : {loud:.1} s");
    assert!(loud > 1.5);
}
