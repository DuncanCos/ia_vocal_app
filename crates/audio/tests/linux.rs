//! Essais en direct, silencieux : uniquement des sorties virtuelles
//! temporaires (`iav_t_*`), supprimées à la fin. Demande un serveur son :
//!     cargo test -p ia-vocal-audio --release -- --ignored --test-threads=1
#![cfg(target_os = "linux")]

use std::time::{Duration, Instant};

use crossbeam_channel::{unbounded, Receiver};
use ia_vocal_audio::linux::{pulse::Conn, Linux};
use ia_vocal_core::audio::{Backend, Frame, Framer, Level, Target};

struct Sinks(Vec<u32>);

impl Sinks {
    fn new(names: &[&str]) -> Self {
        let mut conn = Conn::open("iav test").unwrap();
        Self(
            names
                .iter()
                .map(|n| {
                    let args = format!("sink_name={n} channels=1 channel_map=mono sink_properties='priority.session=0'");
                    conn.load_module("module-null-sink", &args).unwrap()
                })
                .collect(),
        )
    }
}

impl Drop for Sinks {
    fn drop(&mut self) {
        let mut conn = Conn::open("iav test").unwrap();
        for m in &self.0 {
            let _ = conn.unload_module(*m);
        }
    }
}

fn tone(rate: u32, hz: f32, seconds: f32) -> Vec<f32> {
    (0..(rate as f32 * seconds) as usize)
        .map(|i| 0.3 * (i as f32 * hz * std::f32::consts::TAU / rate as f32).sin())
        .collect()
}

/// Part de l'énergie à cette fréquence (0 à 1).
fn purity(x: &[f32], hz: f32) -> f32 {
    let (mut c, mut s) = (0.0f64, 0.0f64);
    for (i, v) in x.iter().enumerate() {
        let a = i as f64 * hz as f64 * std::f64::consts::TAU / 16_000.0;
        c += *v as f64 * a.cos();
        s += *v as f64 * a.sin();
    }
    let energy: f64 = x.iter().map(|v| (*v as f64).powi(2)).sum();
    (2.0 * (c * c + s * s) / (x.len() as f64 * energy.max(1e-12))) as f32
}

fn collect(rx: &Receiver<Frame>, seconds: f32) -> Vec<f32> {
    let end = Instant::now() + Duration::from_secs_f32(seconds);
    let mut out = Vec::new();
    while let Ok(f) = rx.recv_deadline(end) {
        out.extend(f);
    }
    out
}

fn loud(x: &[f32]) -> Vec<f32> {
    x.chunks(160).filter(|c| c.iter().any(|v| v.abs() > 0.05)).flatten().copied().collect()
}

#[test]
#[ignore = "demande un serveur son"]
fn virtual_mic_round_trip() {
    let names = Linux { sink: "iav_t_cable".into(), source: "iav_t_mic".into() };
    names.ensure_cable().unwrap();
    // Retrouve les modules créés, pour les supprimer à la fin.
    let _cleanup = Unload(["sink_name=iav_t_cable", "source_name=iav_t_mic"]);
    names.ensure_cable().unwrap(); // deuxième appel : ne crée rien
    let cables = |l: &Linux| l.outputs().unwrap().iter().filter(|d| d.id == "iav_t_cable").count();
    assert_eq!(cables(&names), 0); // déjà proposé comme « Micro virtuel »
    assert_eq!(cables(&Linux::default()), 1);
    assert!(names.inputs().unwrap().iter().all(|d| d.id != "iav_t_mic" && !d.id.ends_with(".monitor")));

    let (tx, rx) = unbounded();
    let level = Level::default();
    let mic = names.open_mic("iav_t_mic", Framer::new(tx, level.clone())).unwrap();
    let sink = names.open_output("", 24_000, false).unwrap();
    let t0 = Instant::now();
    sink.play(&tone(24_000, 440.0, 1.0), 24_000).unwrap();
    let played = t0.elapsed().as_secs_f32();
    let got = collect(&rx, 0.5);
    let voice = loud(&got);
    println!("lecture 1 s en {played:.2} s ; reçu {:.2} s, pureté {:.3}", voice.len() as f32 / 16e3, purity(&voice, 440.0));
    assert!((0.8..1.2).contains(&played), "{played}");
    assert!((0.95..1.06).contains(&(voice.len() as f32 / 16e3)));
    assert!(purity(&voice, 440.0) > 0.9);

    // Arrêt immédiat au milieu d'une phrase.
    let s2 = sink.clone();
    let t = std::thread::spawn(move || {
        s2.play(&tone(24_000, 440.0, 5.0), 24_000).unwrap();
        Instant::now()
    });
    std::thread::sleep(Duration::from_millis(500));
    let t0 = Instant::now();
    sink.abort();
    let halted = (t.join().unwrap() - t0).as_millis();
    println!("arrêt en {halted} ms");
    assert!(halted < 80);
    let t0 = Instant::now();
    drop(mic);
    assert!(t0.elapsed() < Duration::from_millis(200));
    assert_eq!(level.get(), 0.0);
}

struct Unload([&'static str; 2]);
impl Drop for Unload {
    fn drop(&mut self) {
        // pactl donne les arguments des modules, que notre code n'a pas besoin de lire.
        let out = std::process::Command::new("pactl").args(["list", "short", "modules"]).output().unwrap();
        let mut conn = Conn::open("iav test").unwrap();
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            if self.0.iter().any(|a| line.contains(a)) {
                let _ = conn.unload_module(line.split('\t').next().unwrap().parse().unwrap());
            }
        }
    }
}

/// Lecteur détaché : IA Vocal exclut ses propres sous-processus.
/// Lecteur détaché, arrêté à la fin : laissé en marche, PipeWire le déplacerait
/// vers les vrais haut-parleurs quand sa sortie temporaire disparaît.
struct Player(u32);

impl Drop for Player {
    fn drop(&mut self) {
        let pid = self.0.to_string();
        let _ = std::process::Command::new("kill").arg(pid).stderr(std::process::Stdio::null()).status();
    }
}

fn paplay(wav: &std::path::Path, device: &str) -> Player {
    let cmd = format!("exec paplay --device={device} '{}' >/dev/null 2>&1 & echo $!", wav.display());
    let out = std::process::Command::new("sh").args(["-c", &cmd]).output().unwrap();
    Player(String::from_utf8_lossy(&out.stdout).trim().parse().unwrap())
}

fn write_wav(path: &std::path::Path, hz: f32, seconds: f32) {
    let data: Vec<u8> =
        tone(48_000, hz, seconds).iter().flat_map(|x| ((x * 32767.0) as i16).to_le_bytes()).collect();
    let mut wav = Vec::new();
    wav.extend(b"RIFF");
    wav.extend((36 + data.len() as u32).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend([1, 0, 1, 0]);
    wav.extend(48_000u32.to_le_bytes());
    wav.extend(96_000u32.to_le_bytes());
    wav.extend([2, 0, 16, 0]);
    wav.extend(b"data");
    wav.extend((data.len() as u32).to_le_bytes());
    wav.extend(data);
    std::fs::write(path, wav).unwrap();
}

#[test]
#[ignore = "demande un serveur son"]
fn one_application() {
    let _sinks = Sinks::new(&["iav_t_app"]);
    let dir = std::env::temp_dir().join(format!("iav-t-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (a, b) = (dir.join("a.wav"), dir.join("b.wav"));
    write_wav(&a, 440.0, 2.0);
    write_wav(&b, 1000.0, 1.0);
    let audio = Linux::default();

    let player = paplay(&a, "iav_t_app");
    let pid = player.0;
    std::thread::sleep(Duration::from_millis(400));
    let apps = audio.apps().unwrap();
    let app = apps.iter().find(|x| x.pid == pid).expect("application absente de la liste").clone();
    println!("application : {app:?}");

    let (tx, rx) = unbounded();
    let target = Target { exe: app.exe.clone(), pid };
    let source = audio.open_app(&target, Framer::new(tx, Level::default())).unwrap();
    let t0 = Instant::now();
    let first = loud(&collect(&rx, 2.0)); // fin du premier son, puis silence
    println!("premier flux : {:.2} s, pureté {:.3}", first.len() as f32 / 16e3, purity(&first, 440.0));
    assert!(first.len() > 12_000 && purity(&first, 440.0) > 0.9);

    // Application relancée : nouveau processus, capté tout seul.
    let _relaunched = paplay(&b, "iav_t_app");
    let second = collect(&rx, 2.0);
    let sound = loud(&second);
    println!("relancée : {:.2} s, pureté {:.3}", sound.len() as f32 / 16e3, purity(&sound, 1000.0));
    assert!(sound.len() > 12_000 && purity(&sound, 1000.0) > 0.9);
    // Le silence est comblé : autant d'audio que de temps écoulé.
    let total = t0.elapsed().as_secs_f32();
    let frames = (second.len() as f32 / 16e3) / 2.0;
    println!("temps comblé : {frames:.2} (sur {total:.1} s)");
    assert!((0.85..1.1).contains(&frames));
    assert!(source.failed().is_none());
    drop(source);

    let missing = Target { exe: "iav-programme-absent".into(), pid: 0 };
    let (tx, _rx) = unbounded();
    assert!(audio.open_app(&missing, Framer::new(tx, Level::default())).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "demande un serveur son"]
fn whole_computer_runs() {
    let (tx, rx) = unbounded();
    let source = Linux::default().open_app(&Target::default(), Framer::new(tx, Level::default())).unwrap();
    let got = collect(&rx, 1.5).len() as f32 / 16e3;
    println!("tout le PC : {got:.2} s reçues en 1,5 s");
    assert!((1.2..1.7).contains(&got));
    assert!(source.failed().is_none());
}
