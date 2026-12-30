//! État de l'application : réglages, phases des deux chaînes, téléchargements.
//!
//! Les démarrages et arrêts passent par un seul fil (`control`), dans l'ordre.
//! L'interface et l'icône de notification passent par les mêmes fonctions.

use std::collections::{BTreeMap, VecDeque};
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
    /// Modèles que chaque préréglage demanderait pour ma voix.
    pub preset_models: BTreeMap<String, Vec<&'static str>>,
}

#[derive(Clone, Serialize)]
pub struct ModelInfo {
    key: &'static str,
    label: &'static str,
    group: &'static str,
    /// À quoi il sert, en quelques mots.
    title: &'static str,
    about: &'static str,
    size: u64,
    license: &'static str,
    installed: bool,
    /// Place occupée sur le disque.
    disk: u64,
}

#[derive(Clone, Serialize)]
pub struct Download {
    pub active: bool,
    /// Modèle en cours, et ceux qui attendent.
    pub key: &'static str,
    /// Ce qu'on télécharge, en clair.
    pub label: &'static str,
    pub queue: Vec<&'static str>,
    /// Octets reçus et attendus, tous modèles confondus.
    pub done: u64,
    pub total: u64,
    pub unpacking: bool,
    pub error: Option<String>,
}

/// File de téléchargement : un modèle à la fois.
#[derive(Default)]
struct Queue {
    current: &'static str,
    waiting: VecDeque<&'static registry::Model>,
    total: u64,
    /// À démarrer une fois tout reçu.
    then: Vec<Scope>,
    cancel: Arc<AtomicBool>,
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
        #[cfg(target_os = "android")]
        let running = [&now.mic, &now.listen].iter().any(|p| p.kind == Kind::Running);
        self.send("phases", now);
        #[cfg(desktop)]
        crate::tray::refresh(&self.handle);
        #[cfg(target_os = "android")]
        crate::android::keep_awake(&self.handle, running); // personne ne touche l'écran pendant une conversation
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
    /// Charge les modèles d'avance.
    Warm,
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
    download: Mutex<Option<Queue>>,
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
        let list = self.presets();
        let models = |p: &Preset| presets::apply(&settings, &p.values).map(|s| registry::mic_models(&s)).unwrap_or_default();
        View {
            preset: list.iter().find(|p| presets::matches(&p.values, &settings)).map(|p| p.name.clone()),
            preset_models: list.iter().map(|p| (p.name.clone(), models(p))).collect(),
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
        let place = |s: &Settings| (s.overlay, s.overlay_top, s.overlay_margin, s.overlay_size);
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
        let info = |m: &registry::Model| {
            let (group, title, about) = m.notes();
            let (installed, disk) = (m.installed(&self.models), m.disk(&self.models));
            ModelInfo { key: m.key, label: m.label, group, title, about, size: m.size, license: m.license, installed, disk }
        };
        registry::MODELS.iter().map(info).collect()
    }

    #[cfg(desktop)]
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

    /// Démarre, ou redémarre si ça tournait déjà : coupe la voix en cours.
    pub fn restart(&self, scope: Scope) {
        let _ = self.jobs.send(Job::Start(scope));
    }

    /// Bouton à maintenir : sans cela, le premier appui attendrait plusieurs secondes.
    pub fn warm(&self) {
        let _ = self.jobs.send(Job::Warm);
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
                Ok(Job::Warm) => {
                    if let Err(e) = self.engine.warm(&self.settings()) {
                        log::warn!("chargement d'avance : {e:#}");
                    }
                }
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
        // Un seul micro : sur téléphone, chacun parle à son tour.
        #[cfg(mobile)]
        self.engine.stop(match scope {
            Scope::Mic => Scope::Listen,
            Scope::Listen => Scope::Mic,
        });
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
    /// Met les modèles absents dans la file, puis démarre `then` à la fin.
    pub fn download(self: &Arc<Self>, keys: Vec<String>, then: Vec<Scope>) -> Result<()> {
        let mut slot = self.download.lock();
        let first = slot.is_none();
        let queue = slot.get_or_insert_with(Queue::default);
        for m in registry::MODELS.iter().filter(|m| keys.iter().any(|k| k == m.key)) {
            if !m.installed(&self.models) && queue.current != m.key && !queue.waiting.contains(&m) {
                queue.total += m.size;
                queue.waiting.push_back(m);
            }
        }
        for scope in then {
            if !queue.then.contains(&scope) {
                queue.then.push(scope);
            }
        }
        if first {
            let app = self.clone();
            let thread = std::thread::Builder::new().name("telechargement".into()).spawn(move || app.fetch_all());
            if let Err(e) = thread {
                *slot = None;
                return Err(e.into());
            }
        }
        Ok(())
    }

    fn fetch_all(&self) {
        let mut before = 0;
        let mut error = None;
        let mut then = Vec::new();
        loop {
            let (m, cancel) = {
                let mut slot = self.download.lock();
                let Some(queue) = slot.as_mut() else { break };
                let Some(m) = queue.waiting.pop_front() else {
                    then = std::mem::take(&mut queue.then);
                    *slot = None; // sous le même verrou : rien ne s'ajoute à une file finie
                    break;
                };
                queue.current = m.key;
                (m, queue.cancel.clone())
            };
            let mut shown = None::<Instant>;
            let mut show = |done, _, unpacking| {
                if unpacking || shown.is_none_or(|t| t.elapsed() > Duration::from_millis(150)) {
                    shown = Some(Instant::now());
                    self.progress(m, before + done, unpacking);
                }
            };
            show(0, 0, false);
            if let Err(e) = download::install(m, &self.models, &|| cancel.load(Ordering::Relaxed), &mut show) {
                let cancelled = cancel.load(Ordering::Relaxed);
                if !cancelled {
                    log::error!("{e:#}");
                }
                error = Some(if cancelled { "Téléchargement annulé.".into() } else { download::explain(&e) });
                *self.download.lock() = None;
                break;
            }
            before += m.size;
            self.ui.send("models", self.models());
        }
        let ok = error.is_none();
        let end = Download {
            active: false,
            key: "",
            label: "",
            queue: Vec::new(),
            done: before,
            total: before,
            unpacking: false,
            error,
        };
        #[cfg(target_os = "android")]
        crate::android::download_ended(&self.ui.handle, ok);
        self.ui.send("download", end);
        if ok {
            for scope in then {
                let _ = self.jobs.send(Job::Start(scope));
            }
        }
    }

    fn progress(&self, m: &'static registry::Model, done: u64, unpacking: bool) {
        let (queue, total) = match &*self.download.lock() {
            Some(q) => (q.waiting.iter().map(|m| m.key).collect(), q.total),
            None => return,
        };
        let state = Download { active: true, key: m.key, label: m.notes().1, queue, done, total, unpacking, error: None };
        #[cfg(target_os = "android")]
        crate::android::downloading(&self.ui.handle, (done * 100 / total.max(1)) as i32);
        self.ui.send("download", state);
    }

    pub fn cancel_download(&self) {
        if let Some(queue) = &*self.download.lock() {
            queue.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Supprime un modèle du disque, sauf s'il sert en ce moment.
    pub fn remove_model(&self, key: &str) -> Result<()> {
        let model = registry::MODELS.iter().find(|m| m.key == key).ok_or_else(|| anyhow!("modèle inconnu : {key}"))?;
        let view = self.view();
        for (scope, needed) in [(Scope::Mic, view.needed_mic), (Scope::Listen, view.needed_listen)] {
            if self.engine.running(scope) && needed.contains(&key) {
                let what = if scope == Scope::Mic { "la traduction" } else { "l'écoute" };
                return Err(anyhow!("« {} » sert en ce moment : arrête d'abord {what}.", model.notes().1));
            }
        }
        self.engine.forget(key);
        let result = download::remove(model, &self.models);
        self.ui.send("models", self.models());
        result
    }
}
