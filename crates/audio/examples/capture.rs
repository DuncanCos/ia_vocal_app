//! Enregistre ce que joue une application : `capture <programme> <secondes> <sortie.f32>`
//! (échantillons bruts, 16 kHz mono). Sert à vérifier qu'aucun son ne se perd.

use std::io::Write;
use std::time::{Duration, Instant};

use ia_vocal_core::audio::{Framer, Level, Target};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let [_, exe, seconds, out] = &args[..] else { anyhow::bail!("capture <programme> <secondes> <sortie.f32>") };
    let (tx, rx) = crossbeam_channel::unbounded();
    let framer = Framer::new(tx, Level::default());
    let source = ia_vocal_audio::system().open_app(&Target { exe: exe.clone(), pid: 0 }, framer)?;
    let mut file = std::io::BufWriter::new(std::fs::File::create(out)?);
    let end = Instant::now() + Duration::from_secs_f64(seconds.parse()?);
    let (mut last, mut worst) = (Instant::now(), Duration::ZERO);
    while Instant::now() < end {
        let Ok(frame) = rx.recv_timeout(Duration::from_millis(100)) else { continue };
        worst = worst.max(last.elapsed());
        last = Instant::now();
        frame.iter().try_for_each(|x| file.write_all(&x.to_le_bytes()))?;
    }
    eprintln!("plus long trou entre deux trames : {} ms ; panne : {:?}", worst.as_millis(), source.failed());
    Ok(())
}
