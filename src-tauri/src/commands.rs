//! Commandes appelées par l'interface.

use std::collections::BTreeMap;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use ia_vocal_core::audio::{App as Audible, Cable, Device};
use ia_vocal_core::pipeline::Scope;
use ia_vocal_core::presets::{Preset, Values};
use ia_vocal_core::registry::{voices, Voice};
use ia_vocal_core::langs::LANGUAGES;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::state::{App, Entry, ModelInfo, Phases, View};

type Shared<'a> = State<'a, Arc<App>>;
type Reply<T> = Result<T, String>;

fn text(e: impl std::fmt::Display) -> String {
    format!("{e:#}")
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Chain {
    Mic,
    Listen,
}

impl From<Chain> for Scope {
    fn from(c: Chain) -> Self {
        match c {
            Chain::Mic => Scope::Mic,
            Chain::Listen => Scope::Listen,
        }
    }
}

#[derive(Serialize)]
pub struct Snapshot {
    view: View,
    presets: Vec<Preset>,
    phases: Phases,
    models: Vec<ModelInfo>,
    lines: Vec<Entry>,
    /// Voix de chaque langue.
    voices: BTreeMap<&'static str, Vec<Voice>>,
    /// Traduction qui sert à entendre chaque langue.
    heard_models: BTreeMap<&'static str, &'static str>,
    platform: &'static str,
    version: String,
}

#[tauri::command]
pub fn snapshot(app: Shared, handle: AppHandle) -> Snapshot {
    Snapshot {
        view: app.view(),
        presets: app.presets(),
        phases: app.phases(),
        models: app.models(),
        lines: app.lines(),
        heard_models: LANGUAGES.iter().map(|l| (l.code, l.from.model)).collect(),
        voices: LANGUAGES.iter().map(|l| (l.code, voices(l.lang))).collect(),
        platform: std::env::consts::OS,
        version: handle.package_info().version.to_string(),
    }
}

#[tauri::command]
pub fn update(app: Shared, patch: Values) -> Reply<()> {
    app.update(patch).map_err(text)
}

#[tauri::command]
pub fn toggle(app: Shared, scope: Chain) {
    app.toggle(scope.into());
}

/// Téléphone, bouton tenu : (re)démarre un côté.
#[tauri::command]
pub fn start(app: Shared, scope: Chain) {
    app.restart(scope.into());
}

#[tauri::command]
pub fn warm(app: Shared) {
    app.warm();
}

/// Bouton « maintenir pour parler ».
#[tauri::command]
pub fn talk(app: Shared, on: bool) {
    app.engine.talk.store(on, Ordering::Relaxed);
}

/// Ce que fait une chaîne à cet instant.
#[derive(Serialize)]
pub struct Activity {
    level: f32,
    /// Quelqu'un parle.
    speaking: bool,
    /// Une phrase est en cours de traduction.
    working: bool,
    /// La traduction est en train d'être dite.
    saying: bool,
}

/// Activité de ma voix et de l'écoute, lue seulement quand l'interface est visible.
#[tauri::command]
pub fn levels(app: Shared) -> [Activity; 2] {
    [&app.engine.mic_meter, &app.engine.listen_meter].map(|m| Activity {
        level: m.level.get(),
        speaking: m.speaking.load(Ordering::Relaxed),
        working: m.working.load(Ordering::Relaxed) > 0,
        saying: m.saying.load(Ordering::Relaxed),
    })
}

/// Fait entendre une voix. Rend la main à la fin.
#[tauri::command(async)]
pub fn preview_voice(app: Shared, voice: String) -> Reply<()> {
    let s = app.settings();
    app.engine.preview(s.lang, &voice, s.speed).map_err(text)
}

#[derive(Serialize)]
pub struct Devices {
    inputs: Vec<Device>,
    outputs: Vec<Device>,
    cable: Cable,
    cable_at_login: Option<bool>,
    /// La touche du push-to-talk peut être lue.
    keys_readable: bool,
}

// « async » : hors du fil de l'interface, le système audio peut être lent.
#[tauri::command(async)]
pub fn devices(app: Shared) -> Reply<Devices> {
    let cable = app.cable(); // d'abord : le crée s'il manque
    Ok(Devices {
        inputs: app.audio.inputs().map_err(text)?,
        outputs: app.audio.outputs().map_err(text)?,
        cable,
        cable_at_login: app.audio.cable_at_login(),
        keys_readable: app.audio.keys_readable(),
    })
}

#[tauri::command(async)]
pub fn set_cable_at_login(app: Shared, on: bool) -> Reply<()> {
    app.audio.set_cable_at_login(on).map_err(text)
}

#[tauri::command(async)]
pub fn apps(app: Shared) -> Reply<Vec<Audible>> {
    app.audio.apps().map_err(text)
}

#[tauri::command]
pub fn choose_app(app: Shared, exe: String, pid: u32) -> Reply<()> {
    app.choose_app(&exe, pid).map_err(text)
}

#[tauri::command]
pub fn apply_preset(app: Shared, name: String) -> Reply<()> {
    app.apply_preset(&name).map_err(text)
}

#[tauri::command]
pub fn save_preset(app: Shared, name: String) -> Reply<Vec<Preset>> {
    app.save_preset(&name).map_err(text)?;
    Ok(app.presets())
}

#[tauri::command]
pub fn delete_preset(app: Shared, name: String) -> Reply<Vec<Preset>> {
    app.delete_preset(&name).map_err(text)?;
    Ok(app.presets())
}

#[tauri::command]
pub fn download(app: Shared, keys: Vec<String>, then: Vec<Chain>) -> Reply<()> {
    app.download(keys, then.into_iter().map(Scope::from).collect()).map_err(text)
}

#[tauri::command]
pub fn cancel_download(app: Shared) {
    app.cancel_download();
}

#[tauri::command(async)]
pub fn remove_model(app: Shared, key: String) -> Reply<()> {
    app.remove_model(&key).map_err(text)
}

/// Réglages d'Android pour cette application, où l'on rend l'accès au micro.
#[tauri::command]
pub fn open_app_settings(app: Shared) -> Reply<()> {
    #[cfg(target_os = "android")]
    crate::android::open_settings(&app.ui.handle);
    #[cfg(not(target_os = "android"))]
    let _ = app;
    Ok(())
}

/// Pages que l'interface a le droit d'ouvrir dans le navigateur.
#[tauri::command]
pub fn open_page(handle: AppHandle, page: &str) -> Reply<()> {
    use tauri_plugin_opener::OpenerExt;
    let url = match page {
        "vbcable" => "https://vb-audio.com/Cable/",
        _ => return Err(format!("page inconnue : {page}")),
    };
    handle.opener().open_url(url, None::<&str>).map_err(text)
}

/// Démarrage avec la session : change (si demandé) puis rend l'état réel.
#[tauri::command]
pub fn autostart(on: Option<bool>) -> Reply<bool> {
    #[cfg(desktop)]
    {
        if let Some(on) = on {
            crate::autostart::set(on).map_err(text)?;
        }
        Ok(crate::autostart::enabled())
    }
    #[cfg(mobile)]
    {
        let _ = on;
        Err("sans objet sur mobile".into())
    }
}
