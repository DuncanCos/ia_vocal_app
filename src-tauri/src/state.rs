//! État de l'application : réglages, phases des deux chaînes, téléchargements.
//!
//! Les démarrages et arrêts passent par un seul fil (`control`), dans l'ordre.
//! L'interface et l'icône de notification passent par les mêmes fonctions.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use crossbeam_channel::{unbounded, Receiver, RecvTimeoutError, Sender};
use ia_vocal_core::audio::{Backend, Cable, Target};
use ia_vocal_core::engine::Engine;
use ia_vocal_core::pipeline::{Event, Line, Scope};
use ia_vocal_core::presets::{self, Preset, Values};
use ia_vocal_core::settings::Settings;
use ia_vocal_core::{download, registry};
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

const KEPT: usize = 300;
/// Les réglages changent souvent en rafale (curseur) : un seul redémarrage.
const SETTLE: Duration = Duration::from_millis(400);
const PREVIEW: Duration = Duration::from_secs(4);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Idle,
    Busy,
    Running,
    Error,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Phase {
    pub kind: Kind,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Phases {
    pub mic: Phase,
    pub listen: Phase,
}

#[derive(Clone, Serialize)]
pub struct Entry {
    pub scope: Scope,
    pub line: Line,
}

/// Réglages, et ce qui en découle pour l'interface.
#[derive(Clone, Serialize)]
pub struct View {
    pub settings: Settings,
    pub preset: Option<String>,
    pub needed_mic: Vec<&'static str>,
    pub needed_listen: Vec<&'static str>,
}

#[derive(Clone, Serialize)]
pub struct ModelInfo {
    key: &'static str,
    label: &'static str,
    size: u64,
    license: &'static str,
    installed: bool,
}

#[derive(Clone, Serialize)]
pub struct Download {
    pub active: bool,
    pub label: String,
    /// Octets reçus et attendus, tous modèles confondus.
    pub done: u64,
    pub total: u64,
    pub unpacking: bool,
    pub error: Option<String>,
}

/// Ce que les fils du moteur peuvent toucher.
pub struct Ui {
    pub handle: AppHandle,
    phases: Mutex<Phases>,
    lines: Mutex<VecDeque<Entry>>,
}

impl Ui {
    fn new(handle: AppHandle) -> Self {
        let idle = Phase { kind: Kind::Idle, text: String::new() };
        Self { handle, phases: Mutex::new(Phases { mic: idle.clone(), listen: idle }), lines: Mutex::default() }
    }

    fn send<T: Serialize + Clone>(&self, name: &str, payload: T) {
        if let Err(e) = self.handle.emit(name, payload) {
            log::warn!("événement {name} : {e}");
        }
    }

    fn phase(&self, scope: Scope, kind: Kind, text: String) {
        let now = {
            let mut phases = self.phases.lock();
            let slot = match scope {
                Scope::Mic => &mut phases.mic,
                Scope::Listen => &mut phases.listen,
            };
            *slot = Phase { kind, text };
            phases.clone()
        };
        self.send("phases", now);
        #[cfg(desktop)]
        crate::tray::refresh(&self.handle);
    }

    fn engine_event(&self, event: Event) {
        match event {
            Event::Status { scope, text } => self.phase(scope, Kind::Busy, text),
            Event::Started { scope, text } => self.phase(scope, Kind::Running, text),
            Event::Stopped { scope } => self.phase(scope, Kind::Idle, String::new()),
            Event::Error { scope, text } => self.phase(scope, Kind::Error, text),
            Event::Line { scope, line } => {
                let entry = Entry { scope, line };
                let mut lines = self.lines.lock();
                if lines.len() == KEPT {
                    lines.pop_front();
                }
                lines.push_back(entry.clone());
                drop(lines);
                self.send("line", entry);
            }
        }
    }
}

enum Job {
    Toggle(Scope),
    Start(Scope),
    /// Réglages changés : redémarre ce qui tourne (ma voix, écoute).
    Apply(bool, bool),
    Quit(Sender<()>),
}

pub struct App {
    pub engine: Engine,
    pub audio: Arc<dyn Backend>,
    pub ui: Arc<Ui>,
    settings: Mutex<Settings>,
    /// Instance choisie dans la liste ; 0 = la plus récente.
    listen_pid: AtomicU32,
    config: PathBuf,
    models: PathBuf,
    jobs: Sender<Job>,
    download: Mutex<Option<Arc<AtomicBool>>>,
    /// Montre les sous-titres flottants jusque-là, pour en régler la place.
    preview: Mutex<Option<Instant>>,
}

impl App {
    pub fn new(handle: AppHandle, config: PathBuf, models: PathBuf) -> Arc<Self> {
        let ui = Arc::new(Ui::new(handle));
        let audio = ia_vocal_audio::system();
        let events = ui.clone();
        let (jobs, todo) = unbounded();
        let app = Arc::new(Self {
            engine: Engine::new(&models, audio.clone(), Arc::new(move |e| events.engine_event(e))),
            audio,
            ui,
            settings: Mutex::new(Settings::load(&config.join("settings.json"))),
            listen_pid: AtomicU32::new(0),
            config,
            models,
            jobs,
            download: Mutex::new(None),
            preview: Mutex::new(None),
        });
        let worker = app.clone();
        std::thread::Builder::new()
            .name("commandes".into())
            .spawn(move || worker.control(todo))
            .expect("création d'un fil");
        app
    }

    // ------------------------------------------------------------ réglages
    pub fn settings(&self) -> Settings {
        self.settings.lock().clone()
    }

    fn presets_file(&self) -> PathBuf {
        self.config.join("presets.json")
    }

    pub fn presets(&self) -> Vec<Preset> {
        presets::all(&self.presets_file())
    }

    pub fn view(&self) -> View {
        let settings = self.settings();
        View {
            preset: self.presets().into_iter().find(|p| presets::matches(&p.values, &settings)).map(|p| p.name),
            needed_mic: registry::mic_models(&settings),
            needed_listen: registry::listen_models(&settings),
            settings,
        }
    }

    fn replace(&self, new: Settings) -> Result<()> {
        let old = std::mem::replace(&mut *self.settings.lock(), new.clone());
        if new == old {
            return Ok(());
        }
        let place = |s: &Settings| (s.overlay, s.overlay_top, s.overlay_margin);
        if new.overlay && place(&new) != place(&old) {
            *self.preview.lock() = Some(Instant::now() + PREVIEW);
        }
        let saved = new.save(&self.config.join("settings.json"));
        let (mic, listen) = new.restarts(&old);
        if mic || listen {
            let _ = self.jobs.send(Job::Apply(mic, listen));
        }
        self.changed();
        saved.map_err(|e| anyhow!("Réglages non enregistrés : {e:#}"))
    }

    fn changed(&self) {
        self.ui.send("settings", self.view());
        #[cfg(desktop)]
        {
            crate::overlay::sync(self);
            crate::tray::refresh(&self.ui.handle);
        }
    }

    /// Change quelques réglages (clés de `Settings`).
    pub fn update(&self, patch: Values) -> Result<()> {
        let mut all = serde_json::to_value(self.settings())?;
        for (k, v) in patch {
            match all.get_mut(&k) {
                Some(slot) => *slot = v,
                None => return Err(anyhow!("réglage inconnu : {k}")),
            }
        }
        self.replace(serde_json::from_value::<Settings>(all)?.sane())
    }

    pub fn choose_app(&self, exe: &str, pid: u32) -> Result<()> {
        let changed = self.listen_pid.swap(pid, Ordering::Relaxed) != pid;
        let same = self.settings().listen_target == exe;
        if same && changed {
            let _ = self.jobs.send(Job::Apply(false, true));
        }
        self.update(Values::from_iter([("listen_target".to_string(), exe.into())]))
    }

    pub fn apply_preset(&self, name: &str) -> Result<()> {
        let preset = self.presets().into_iter().find(|p| p.name == name);
        let preset = preset.ok_or_else(|| anyhow!("préréglage inconnu : {name}"))?;
        self.replace(presets::apply(&self.settings(), &preset.values)?)
    }

    pub fn save_preset(&self, name: &str) -> Result<()> {
        presets::save(&self.presets_file(), name, &self.settings())?;
        self.changed();
        Ok(())
    }

    pub fn delete_preset(&self, name: &str) -> Result<()> {
        presets::delete(&self.presets_file(), name)?;
        self.changed();
        Ok(())
    }

    // -------------------------------------------------------------- lecture
    pub fn phases(&self) -> Phases {
        self.ui.phases.lock().clone()
    }

    pub fn lines(&self) -> Vec<Entry> {
        self.ui.lines.lock().iter().cloned().collect()
    }

    pub fn models(&self) -> Vec<ModelInfo> {
        let info = |m: &registry::Model| ModelInfo {
            key: m.key,
            label: m.label,
            size: m.size,
            license: m.license,
            installed: m.installed(&self.models),
        };
        registry::MODELS.iter().map(info).collect()
    }

    pub fn overlay_wanted(&self) -> bool {
        self.settings().overlay && (self.preview.lock().is_some() || self.engine.running(Scope::Listen))
    }

    pub fn cable(&self) -> Cable {
        self.audio.cable()
    }

    // -------------------------------------------------- démarrages et arrêts
    pub fn toggle(&self, scope: Scope) {
        let _ = self.jobs.send(Job::Toggle(scope));
    }

    /// Arrêt complet, attendu au plus 3 s.
    pub fn quit(&self) {
        let (tx, rx) = crossbeam_channel::bounded(1);
        if self.jobs.send(Job::Quit(tx)).is_ok() {
            let _ = rx.recv_timeout(Duration::from_secs(3));
        }
    }

    fn control(self: Arc<Self>, todo: Receiver<Job>) {
        let mut pending = (false, false);
        let mut settled = Instant::now();
        loop {
            let wait = if pending == (false, false) { Duration::from_millis(500) } else { SETTLE / 4 };
            match todo.recv_timeout(wait) {
                Ok(Job::Toggle(scope)) if self.engine.running(scope) => self.stop(scope),
                Ok(Job::Toggle(scope)) => self.start(scope, true),
                Ok(Job::Start(scope)) => self.start(scope, false),
                Ok(Job::Apply(mic, listen)) => {
                    pending = (pending.0 | mic, pending.1 | listen);
                    settled = Instant::now() + SETTLE;
                }
                Ok(Job::Quit(done)) => {
                    self.engine.stop(Scope::Mic);
                    self.engine.stop(Scope::Listen);
                    let _ = done.send(());
                    return;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            if pending != (false, false) && Instant::now() >= settled {
                let (mic, listen) = std::mem::take(&mut pending);
                for (scope, wanted) in [(Scope::Mic, mic), (Scope::Listen, listen)] {
                    if wanted && self.engine.running(scope) {
                        self.start(scope, false);
                    }
                }
            }
            #[cfg(desktop)]
            if self.preview.lock().take_if(|end| Instant::now() > *end).is_some() {
                crate::overlay::sync(&self);
            }
            for scope in [Scope::Mic, Scope::Listen] {
                if let Some(why) = self.engine.failed(scope) {
                    self.engine.stop(scope);
                    self.ui.phase(scope, Kind::Error, format!("Capture interrompue : {why}"));
                }
            }
        }
    }

    fn stop(&self, scope: Scope) {
        self.engine.stop(scope);
        #[cfg(desktop)]
        crate::overlay::sync(self);
    }

    fn start(&self, scope: Scope, fresh: bool) {
        let s = self.settings();
        let needed = match scope {
            Scope::Mic => registry::mic_models(&s),
            Scope::Listen => registry::listen_models(&s),
        };
        if !registry::missing(&self.models, &needed).is_empty() {
            // Ce qui tourne continue avec les anciens réglages.
            self.ui.send("need-models", scope);
            #[cfg(desktop)]
            crate::show_main(&self.ui.handle);
            return;
        }
        let result = match scope {
            Scope::Mic => self.engine.start_mic(&s),
            Scope::Listen => {
                let target = Target { exe: s.listen_target.clone(), pid: self.listen_pid.load(Ordering::Relaxed) };
                self.engine.start_listen(&s, &target, fresh)
            }
        };
        if let Err(e) = result {
            log::error!("démarrage : {e:#}");
            self.ui.phase(scope, Kind::Error, format!("{e:#}"));
        }
        #[cfg(desktop)]
        crate::overlay::sync(self);
    }

    // ------------------------------------------------------- téléchargements
    /// Installe les modèles absents, puis démarre `then`.
    pub fn download(self: &Arc<Self>, keys: Vec<String>, then: Vec<Scope>) -> Result<()> {
        let mut slot = self.download.lock();
        if slot.is_some() {
            return Err(anyhow!("un téléchargement est déjà en cours"));
        }
        let wanted: Vec<_> =
            registry::MODELS.iter().filter(|m| keys.iter().any(|k| k == m.key) && !m.installed(&self.models)).collect();
        let cancel = Arc::new(AtomicBool::new(false));
        *slot = Some(cancel.clone());
        drop(slot);
        let app = self.clone();
        std::thread::Builder::new().name("telechargement".into()).spawn(move || {
            let total = wanted.iter().map(|m| m.size).sum();
            let mut before = 0;
            let mut error = None;
            let mut shown = Instant::now() - SETTLE;
            for m in &wanted {
                let result = download::install(m, &app.models, &|| cancel.load(Ordering::Relaxed), &mut |done, _, un| {
                    if un || shown.elapsed() > Duration::from_millis(150) {
                        shown = Instant::now();
                        let state = Download {
                            active: true,
                            label: m.label.into(),
                            done: before + done,
                            total,
                            unpacking: un,
                            error: None,
                        };
                        app.ui.send("download", state);
                    }
                });
                if let Err(e) = result {
                    log::error!("{e:#}");
                    let cancelled = cancel.load(Ordering::Relaxed);
                    error = Some(if cancelled { "Téléchargement annulé.".into() } else { format!("{e:#}.") });
                    break;
                }
                before += m.size;
                app.ui.send("models", app.models());
            }
            *app.download.lock() = None;
            let ok = error.is_none();
            let done = Download { active: false, label: String::new(), done: before, total, unpacking: false, error };
            app.ui.send("download", done);
            if ok {
                for scope in then {
                    let _ = app.jobs.send(Job::Start(scope));
                }
            }
        })?;
        Ok(())
    }

    pub fn cancel_download(&self) {
        if let Some(cancel) = &*self.download.lock() {
            cancel.store(true, Ordering::Relaxed);
        }
    }
}
