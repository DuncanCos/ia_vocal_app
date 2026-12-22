//! Traduit les lignes de l'entrée standard : `trad <dossier du modèle> [threads] [tours]`.
//! Sortie : une traduction par ligne ; temps médian sur l'erreur standard.
use std::io::BufRead;
fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let threads = a.get(2).map_or(1, |s| s.parse().unwrap());
    let rounds: usize = a.get(3).map_or(1, |s| s.parse().unwrap());
    let tokens = a.get(4).is_some();
    let t0 = std::time::Instant::now();
    let mut tr = ia_vocal_core::translation::Translator::load(a[1].as_ref(), threads, 256)?;
    tr.warmup()?;
    eprintln!("chargé en {:.0?}", t0.elapsed());
    let lines: Vec<String> = std::io::stdin().lock().lines().collect::<Result<_, _>>()?;
    let mut times = Vec::new();
    for r in 0..rounds {
        for l in &lines {
            if tokens { println!("{:?}", tr.tokenize(l)?); continue; }
            let t = std::time::Instant::now();
            let out = tr.translate(l)?;
            times.push(t.elapsed().as_secs_f64() * 1e3);
            if r == 0 { println!("{out}"); }
        }
    }
    times.sort_by(f64::total_cmp);
    if !times.is_empty() { eprintln!("médiane {:.0} ms, max {:.0} ms", times[times.len() / 2], times[times.len() - 1]); }
    Ok(())
}
