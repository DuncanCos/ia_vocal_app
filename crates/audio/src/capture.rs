//! Capture dans son propre fil, commune à tous les systèmes.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use anyhow::{Context, Result};
use ia_vocal_core::audio::Source;

/// Le fil possède la connexion au système audio.
pub struct Capture {
    stop: Arc<AtomicBool>,
    failure: Arc<Mutex<Option<String>>>,
    thread: Option<JoinHandle<()>>,
}

impl Capture {
    /// `open` prépare la capture dans le fil et rend ce qu'il faut répéter
    /// (un appel dure au plus ~20 ms). Rend la main quand la capture marche.
    pub fn start<F>(open: impl FnOnce() -> Result<F> + Send + 'static) -> Result<Box<dyn Source>>
    where
        F: FnMut() -> Result<()>,
    {
        let stop = Arc::new(AtomicBool::new(false));
        let failure = Arc::new(Mutex::new(None));
        let (tx, rx) = std::sync::mpsc::channel();
        let (halted, failed) = (stop.clone(), failure.clone());
        let thread = std::thread::Builder::new().name("capture".into()).spawn(move || {
            let mut turn = match open() {
                Ok(turn) => turn,
                Err(e) => {
                    let _ = tx.send(Err(e));
                    return;
                }
            };
            let _ = tx.send(Ok(()));
            while !halted.load(Ordering::Relaxed) {
                if let Err(e) = turn() {
                    log::error!("capture interrompue : {e:#}");
                    *failed.lock().unwrap_or_else(|p| p.into_inner()) = Some(format!("{e:#}"));
                    return;
                }
            }
        })?;
        rx.recv().context("fil de capture interrompu")??;
        Ok(Box::new(Self { stop, failure, thread: Some(thread) }))
    }
}

impl Source for Capture {
    fn failed(&self) -> Option<String> {
        self.failure.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
