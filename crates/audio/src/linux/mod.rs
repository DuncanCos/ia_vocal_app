//! Linux : PulseAudio / PipeWire.
//!
//! Équivalent de VB-Audio Virtual Cable, créé par l'application : une sortie
//! virtuelle où joue la voix traduite, et une source qui la recopie, le
//! « micro virtuel » à choisir dans Discord, Teams ou un jeu.

mod app;
mod keys;
mod process;
pub mod pulse;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::{anyhow, Result};
use ia_vocal_core::audio::{resample, App, Backend, Cable, Device, Framer, KeyPoller, Sink, Source, Target};
use ia_vocal_core::settings::{write_atomic, FRAME, SAMPLE_RATE};
use libpulse_binding::def::BufferAttr;
use libpulse_binding::stream::{Direction, State, Stream};
use libpulse_simple_binding::Simple;

use crate::capture::Capture;
use pulse::{Conn, Node, Record, APP_NAME, NONE};

const MIC_LABEL: &str = "IA Vocal (micro virtuel)";

pub struct Linux {
    /// Sortie virtuelle où l'application joue.
    pub sink: String,
    /// Micro virtuel que lit Discord.
    pub source: String,
}

impl Default for Linux {
    fn default() -> Self {
        Self { sink: "ia_vocal_cable".into(), source: "ia_vocal_mic".into() }
    }
}

impl Linux {
    // Arguments en ASCII : pipewire-pulse refuse les accents. Priorité 0 : le
    // système ne prend jamais ces périphériques par défaut.
    fn module_args(&self) -> [(&'static str, String); 2] {
        let props = |label: &str| format!("'device.description=\"{label}\" priority.session=0'");
        let (sink, source) = (&self.sink, &self.source);
        [
            (
                "module-null-sink",
                format!(
                    "sink_name={sink} channels=1 channel_map=mono sink_properties={}",
                    props("IA Vocal (cable virtuel)")
                ),
            ),
            (
                "module-remap-source",
                format!(
                    "master={sink}.monitor source_name={source} channels=1 channel_map=mono source_properties={}",
                    props(MIC_LABEL)
                ),
            ),
        ]
    }

    /// Crée le micro virtuel s'il manque. Jamais supprimé ensuite : Discord
    /// reviendrait sur le vrai micro.
    pub fn ensure_cable(&self) -> Result<()> {
        let mut conn = Conn::open(APP_NAME)?;
        let [sink, source] = self.module_args();
        if !conn.sinks()?.iter().any(|s| s.name == self.sink) {
            conn.load_module(sink.0, &sink.1)?;
        }
        if !conn.sources()?.iter().any(|s| s.name == self.source) {
            conn.load_module(source.0, &source.1)?;
            log::info!("micro virtuel créé : choisis « {MIC_LABEL} » dans Discord, Teams ou ton jeu");
        }
        Ok(())
    }

    fn permanent_file() -> PathBuf {
        let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
        let config =
            config.unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"));
        config.join("pipewire/pipewire-pulse.conf.d/ia-vocal.conf")
    }

    fn permanent_conf(&self) -> String {
        let mut conf = String::from(
            "# IA Vocal : pipewire-pulse recrée le micro virtuel à chaque ouverture de session.\npulse.cmd = [\n",
        );
        for (module, args) in self.module_args() {
            let args = args.replace('\\', "\\\\").replace('"', "\\\"");
            conf += &format!("    {{ cmd = \"load-module\" args = \"{module} {args}\" flags = [ \"nofail\" ] }}\n");
        }
        conf + "]\n"
    }

    /// Micros proposés : ni les retours de sorties, ni notre micro virtuel (boucle).
    fn is_mic(&self, n: &Node) -> bool {
        !n.is_monitor && n.name != self.source
    }

    /// Source à ouvrir ; None = micro par défaut du système.
    fn resolve_mic(&self, conn: &mut Conn, wanted: &str) -> Result<Option<String>> {
        let sources = conn.sources()?;
        if sources.iter().any(|s| s.name == wanted) {
            return Ok(Some(wanted.to_string()));
        }
        if !wanted.is_empty() {
            log::warn!("micro « {wanted} » absent : micro par défaut utilisé");
        }
        let default = conn.defaults()?.1;
        if default != self.source && default != format!("{}.monitor", self.sink) {
            return Ok(None);
        }
        // Le micro par défaut est le nôtre : on retraduirait notre propre voix.
        let real = sources.iter().find(|s| self.is_mic(s));
        let real = real.ok_or_else(|| anyhow!("Aucun micro trouvé (le seul est le micro virtuel d'IA Vocal)."))?;
        log::warn!("le micro par défaut est celui d'IA Vocal : « {} » utilisé à la place", real.description);
        Ok(Some(real.name.clone()))
    }
}

fn devices(nodes: impl IntoIterator<Item = Node>) -> Vec<Device> {
    let name = |n: &Node| if n.description.is_empty() { n.name.clone() } else { n.description.clone() };
    nodes.into_iter().map(|n| Device { name: name(&n), id: n.name }).collect()
}

/// Champs dans cet ordre : le flux est lâché avant sa connexion.
struct Mic {
    stream: Stream,
    conn: Conn,
}

impl Mic {
    fn step(&mut self, out: &mut Framer) -> Result<()> {
        self.conn.step(Some(20))?;
        pulse::read(&mut self.stream, &mut |s| out.push(s))
    }
}

const BUFFER_MS: u32 = 100;
const BLOCK_MS: u32 = 20;

/// Lecture bloquante, par blocs de 20 ms : l'arrêt est immédiat et le retour
/// (« m'entendre ») joue en même temps que le micro virtuel.
struct Player {
    rate: u32,
    streams: Mutex<(Simple, Option<Simple>)>,
    stop: AtomicBool,
}

fn open_playback(device: Option<&str>, title: &str, rate: u32) -> Result<Simple> {
    let attr = BufferAttr {
        maxlength: NONE,
        tlength: rate * BUFFER_MS / 1000 * 4,
        prebuf: NONE,
        minreq: NONE,
        fragsize: NONE,
    };
    Simple::new(None, APP_NAME, Direction::Playback, device, title, &pulse::spec(rate), None, Some(&attr))
        .map_err(|e| anyhow!("ouverture de la sortie « {} » : {e}", device.unwrap_or("par défaut")))
}

impl Sink for Player {
    fn play(&self, samples: &[f32], sample_rate: u32) -> Result<()> {
        let samples = resample(samples, sample_rate, self.rate);
        let mut streams = self.streams.lock().unwrap_or_else(|p| p.into_inner());
        for block in samples.chunks((self.rate * BLOCK_MS / 1000) as usize) {
            if self.stop.load(Ordering::Relaxed) {
                let _ = streams.0.flush(); // coupe aussi ce qui est en tampon
                return Ok(());
            }
            let bytes: Vec<u8> = block.iter().flat_map(|x| x.to_ne_bytes()).collect();
            streams.0.write(&bytes).map_err(|e| anyhow!("lecture audio : {e}"))?;
            if let Some(Err(e)) = streams.1.as_ref().map(|m| m.write(&bytes)) {
                log::warn!("retour coupé : {e}");
                streams.1 = None;
            }
        }
        Ok(())
    }

    fn abort(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Backend for Linux {
    fn inputs(&self) -> Result<Vec<Device>> {
        let sources = Conn::open(APP_NAME)?.sources()?;
        Ok(devices(sources.into_iter().filter(|s| self.is_mic(s))))
    }

    fn outputs(&self) -> Result<Vec<Device>> {
        // Le nôtre est déjà proposé sous le nom « Micro virtuel ».
        let mut sinks = Conn::open(APP_NAME)?.sinks()?;
        sinks.retain(|s| s.name != self.sink);
        Ok(devices(sinks))
    }

    fn open_mic(&self, device: &str, mut out: Framer) -> Result<Box<dyn Source>> {
        let device = self.resolve_mic(&mut Conn::open(APP_NAME)?, device)?;
        Capture::start(move || {
            let mut conn = Conn::open(APP_NAME)?;
            let stream = conn.record("Micro (traduction)", Record::Source(device.as_deref()), SAMPLE_RATE, FRAME)?;
            let mut mic = Mic { stream, conn };
            while mic.stream.get_state() != State::Ready {
                mic.step(&mut out)?;
            }
            Ok(move || mic.step(&mut out))
        })
    }

    fn open_output(&self, device: &str, sample_rate: u32, monitor: bool) -> Result<Arc<dyn Sink>> {
        let mut target = Some(device.to_string()).filter(|d| !d.is_empty());
        if target.is_none() || target.as_deref() == Some(&self.sink) {
            self.ensure_cable()?;
            target = Some(self.sink.clone());
        } else if !Conn::open(APP_NAME)?.sinks()?.iter().any(|s| s.name == device) {
            anyhow::bail!("La sortie choisie (« {device} ») n'est plus branchée : choisis-en une autre.");
        }
        let main = open_playback(target.as_deref(), "Voix traduite", sample_rate)?;
        let back = match monitor {
            true => open_playback(None, "Retour (m'entendre)", sample_rate)
                .map_err(|e| log::warn!("retour indisponible : {e:#}"))
                .ok(),
            false => None,
        };
        Ok(Arc::new(Player { rate: sample_rate, streams: Mutex::new((main, back)), stop: AtomicBool::new(false) }))
    }

    fn open_speaker(&self, sample_rate: u32) -> Result<Arc<dyn Sink>> {
        let main = open_playback(None, "Aperçu de la voix", sample_rate)?;
        Ok(Arc::new(Player { rate: sample_rate, streams: Mutex::new((main, None)), stop: AtomicBool::new(false) }))
    }

    fn cable(&self) -> Cable {
        let ready = self.ensure_cable().map_err(|e| log::warn!("micro virtuel : {e:#}")).is_ok();
        Cable { ready, mic: MIC_LABEL.into() }
    }

    fn cable_at_login(&self) -> Option<bool> {
        Some(Self::permanent_file().exists())
    }

    /// Sans cela, Discord lancé avant IA Vocal ne trouve pas le micro virtuel.
    fn set_cable_at_login(&self, on: bool) -> Result<()> {
        let file = Self::permanent_file();
        if !on {
            return match std::fs::remove_file(&file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
                _ => Ok(()),
            };
        }
        write_atomic(&file, self.permanent_conf().as_bytes())?;
        self.ensure_cable()
    }

    fn apps(&self) -> Result<Vec<App>> {
        app::list(&mut Conn::open(APP_NAME)?)
    }

    fn open_app(&self, target: &Target, out: Framer) -> Result<Box<dyn Source>> {
        let target = target.clone();
        Capture::start(move || {
            let mut capture = app::AppCapture::open(&target, out)?;
            Ok(move || capture.step())
        })
    }

    fn key_poller(&self, key: &str) -> Result<Option<KeyPoller>> {
        keys::poller(key)
    }

    fn keys_readable(&self) -> bool {
        keys::readable()
    }
}
