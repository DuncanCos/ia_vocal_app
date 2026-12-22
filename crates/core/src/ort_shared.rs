//! ONNX Runtime partagé : la traduction (crate `ort`) utilise la bibliothèque
//! déjà liée par sherpa-onnx. Deux versions d'ONNX Runtime dans un même
//! processus se gênent (vécu avec la version Python), et une seule suffit.

use std::sync::OnceLock;

use anyhow::{anyhow, Result};
use ort::environment::Environment;

// Sans cette référence, l’éditeur de liens écarterait sherpa-onnx (et donc ONNX Runtime).
use sherpa_onnx as _;

extern "C" {
    fn OrtGetApiBase() -> *const ort::sys::OrtApiBase;
}

/// Environnement `ort` branché sur l'ONNX Runtime de sherpa-onnx (créé une fois).
pub fn environment() -> Result<&'static Environment> {
    static ENV: OnceLock<Result<Environment, String>> = OnceLock::new();
    ENV.get_or_init(|| {
        // SAFETY : fonctions de l'API C d'ONNX Runtime, valables tout le processus.
        unsafe {
            let base = OrtGetApiBase();
            if base.is_null() {
                return Err("ONNX Runtime introuvable".into());
            }
            let api = ((*base).GetApi)(ort::sys::ORT_API_VERSION);
            if api.is_null() {
                return Err(format!("ONNX Runtime trop ancien (API {} demandée)", ort::sys::ORT_API_VERSION));
            }
            ort::set_api(std::ptr::read(api));
        }
        ort::init().with_name("ia-vocal").build().map_err(|e| e.to_string())
    })
    .as_ref()
    .map_err(|e| anyhow!("{e}"))
}
