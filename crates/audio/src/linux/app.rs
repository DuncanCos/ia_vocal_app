//! Capture du son d'une application, ou de tout le PC sauf IA Vocal.
//!
//! Chaque flux de lecture de l'application est capté à part, puis mélangé. Les
//! flux vont et viennent (nouvelle vidéo, appel qui commence) : à chaque
//! événement du serveur, on refait la liste de ceux qu'on veut.

use std::cell::Cell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;
use std::time::{Duration, Instant};

use anyhow::Result;
use ia_vocal_core::audio::{App, Framer, Target};
use ia_vocal_core::settings::{FRAME, SAMPLE_RATE};
use libpulse_binding::context::subscribe::{Facility, InterestMaskSet};
use libpulse_binding::stream::Stream;

use super::process::{alive, exe_of, find, lineage, root, stream_exe, stream_pid};
use super::pulse::{self, Conn, Playing, Record};

/// Sans aucun son depuis ce délai : on fournit du silence.
const GAP: Duration = Duration::from_millis(150);
/// Attente maximale d'un flux en retard avant de mélanger sans lui.
const JITTER: Duration = Duration::from_millis(60);
/// Au-delà, un flux en avance perd son début (dérive d'horloge).
const MAX_BUFFER: usize = SAMPLE_RATE as usize;
const REFRESH: Duration = Duration::from_millis(50);

fn is_app(p: &Playing) -> bool {
    !p.from_module && !matches!(stream_exe(p), "pipewire" | "wireplumber")
}

/// Applications qui jouent du son, les plus récentes d'abord, sans IA Vocal.
/// Wayland interdit de lister les fenêtres des autres programmes.
pub fn list(conn: &mut Conn) -> Result<Vec<App>> {
    let me = std::process::id();
    let mut playing = conn.playing()?;
    playing.sort_by_key(|p| std::cmp::Reverse(p.index));
    let mut apps: Vec<(App, usize)> = Vec::new();
    for p in playing.iter().filter(|p| is_app(p)) {
        let mut pid = stream_pid(p);
        if pid > 0 && lineage(pid).contains(&me) {
            continue;
        }
        let mut exe = String::new();
        if pid > 0 {
            pid = root(pid);
            exe = exe_of(pid);
        }
        if exe.is_empty() {
            exe = stream_exe(p).to_string();
        }
        let same = |a: &App| a.pid == pid && (pid > 0 || a.exe.eq_ignore_ascii_case(&exe));
        if let Some((_, count)) = apps.iter_mut().find(|(a, _)| same(a)) {
            *count += 1;
            continue;
        }
        let label = if p.app_name.is_empty() { exe.clone() } else { p.app_name.clone() };
        apps.push((App { exe, pid, label }, 1));
    }
    Ok(apps
        .into_iter()
        .map(|(mut app, count)| {
            if count > 1 {
                app.label += &format!(" ({count} flux audio)");
            }
            if !app.label.eq_ignore_ascii_case(&app.exe) && !app.exe.is_empty() {
                app.label += &format!(" — {}", app.exe);
            }
            app
        })
        .collect())
}

/// Processus à écouter : l'instance choisie si elle tourne encore, sinon la
/// plus récente qui joue du son, sinon le programme lancé.
fn find_pid(conn: &mut Conn, target: &Target) -> Result<Option<u32>> {
    if target.pid > 0 && exe_of(target.pid).eq_ignore_ascii_case(&target.exe) {
        return Ok(Some(target.pid));
    }
    if let Some(app) = list(conn)?.into_iter().find(|a| a.exe.eq_ignore_ascii_case(&target.exe)) {
        return Ok(Some(if app.pid > 0 { app.pid } else { find(&target.exe).unwrap_or(0) }));
    }
    Ok(find(&target.exe))
}

struct Feed {
    stream: Stream,
    audio: VecDeque<f32>,
    last: Instant,
}

pub struct AppCapture {
    // Avant `conn` : les flux sont lâchés avant leur connexion.
    feeds: BTreeMap<u32, Feed>,
    conn: Conn,
    /// Vide = tout le PC.
    exe: String,
    pid: u32,
    dirty: Rc<Cell<bool>>,
    refreshed: Instant,
    /// Fin de la dernière trame émise.
    emitted: Instant,
    out: Framer,
}

impl AppCapture {
    pub fn open(target: &Target, out: Framer) -> Result<Self> {
        let mut conn = Conn::open("IA Vocal (écoute)")?;
        let mut pid = 0;
        if !target.exe.is_empty() {
            pid = find_pid(&mut conn, target)?
                .ok_or_else(|| anyhow::anyhow!("« {} » n'est pas lancé.", target.exe))?;
        }
        let dirty = Rc::new(Cell::new(true));
        let d = dirty.clone();
        conn.ctx.set_subscribe_callback(Some(Box::new(move |facility, _, _| {
            if matches!(facility, Some(Facility::SinkInput | Facility::Server)) {
                d.set(true);
            }
        })));
        conn.ctx.subscribe(InterestMaskSet::SINK_INPUT | InterestMaskSet::SERVER, |_| {});
        let now = Instant::now();
        let mut c =
            Self { conn, exe: target.exe.clone(), pid, feeds: BTreeMap::new(), dirty, refreshed: now, emitted: now, out };
        c.refresh()?;
        Ok(c)
    }

    fn wanted(&self, p: &Playing, default_sink: Option<u32>) -> bool {
        if !is_app(p) {
            return false;
        }
        let pid = stream_pid(p);
        let chain = lineage(pid);
        if chain.contains(&std::process::id()) {
            return false; // notre voix traduite et le retour
        }
        if self.exe.is_empty() {
            return Some(p.sink) == default_sink;
        }
        if pid > 0 {
            // Application relancée : même programme, nouveau processus.
            return chain.contains(&self.pid) || (!alive(self.pid) && exe_of(pid).eq_ignore_ascii_case(&self.exe));
        }
        stream_exe(p).eq_ignore_ascii_case(&self.exe)
    }

    /// Remet la liste des flux captés en accord avec ce qui joue.
    fn refresh(&mut self) -> Result<()> {
        self.dirty.set(false);
        self.refreshed = Instant::now();
        let mut default_sink = None;
        if self.exe.is_empty() {
            let name = self.conn.defaults()?.0;
            default_sink = self.conn.sinks()?.iter().find(|s| s.name == name).map(|s| s.index);
        }
        let playing = self.conn.playing()?;
        let wanted: Vec<&Playing> = playing.iter().filter(|p| self.wanted(p, default_sink)).collect();
        self.feeds.retain(|i, _| wanted.iter().any(|p| p.index == *i));
        for p in wanted {
            if self.feeds.contains_key(&p.index) {
                continue;
            }
            match self.conn.record("IA Vocal (écoute)", Record::Playing(p.index), SAMPLE_RATE, FRAME) {
                Ok(stream) => {
                    log::info!("écoute : flux {} capté ({})", p.index, stream_exe(p));
                    self.feeds.insert(p.index, Feed { stream, audio: VecDeque::new(), last: Instant::now() });
                }
                Err(e) => log::warn!("écoute : {e:#}"),
            }
        }
        Ok(())
    }

    /// Un tour : reçoit, mélange, comble les silences.
    pub fn step(&mut self) -> Result<()> {
        self.conn.step(Some(20))?;
        if self.dirty.get() && self.refreshed.elapsed() >= REFRESH {
            self.refresh()?;
        }
        let now = Instant::now();
        self.feeds.retain(|i, f| {
            let audio = &mut f.audio;
            let before = audio.len();
            let read = pulse::read(&mut f.stream, &mut |s| audio.extend(s));
            if audio.len() > before {
                f.last = now;
            }
            let excess = audio.len().saturating_sub(MAX_BUFFER);
            audio.drain(..excess);
            if let Err(e) = &read {
                log::info!("écoute : flux {i} terminé ({e:#})");
            }
            read.is_ok()
        });
        let mut sent = false;
        while let Some(frame) = self.mix(now) {
            self.out.push(&frame);
            sent = true;
        }
        if sent {
            self.emitted = now;
        } else if now - self.emitted >= GAP && !self.feeds.values().any(|f| now - f.last < GAP) {
            let n = ((now - self.emitted).as_secs_f64() * SAMPLE_RATE as f64) as usize / FRAME * FRAME;
            self.out.silence(n);
            self.emitted += Duration::from_secs_f64(n as f64 / SAMPLE_RATE as f64);
        }
        Ok(())
    }

    fn mix(&mut self, now: Instant) -> Option<Vec<f32>> {
        let most = self.feeds.values().map(|f| f.audio.len()).max()?;
        if most < FRAME {
            return None;
        }
        // Un fragment pas encore arrivé est attendu un court instant.
        let late = self.feeds.values().any(|f| f.audio.len() < FRAME && now - f.last < JITTER);
        if late && most < 4 * FRAME {
            return None;
        }
        let mut mix = vec![0.0; FRAME];
        for f in self.feeds.values_mut() {
            let n = f.audio.len().min(FRAME);
            mix.iter_mut().zip(f.audio.drain(..n)).for_each(|(m, x)| *m += x);
        }
        Some(mix)
    }
}
