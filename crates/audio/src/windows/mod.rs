//! Windows : WASAPI en mode partagé, qui convertit format et fréquence.
//!
//! La voix traduite part dans VB-Audio Virtual Cable (à installer) : « CABLE
//! Input » est la sortie où l'on joue, « CABLE Output » le micro que lit
//! Discord. Les objets COM restent dans le fil qui les a créés.

mod apps;
mod keys;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use ia_vocal_core::audio::{resample, App, Backend, Cable, Device, Framer, KeyPoller, Sink, Source, Target};
use ia_vocal_core::settings::SAMPLE_RATE;
use wasapi::{
    AudioCaptureClient, AudioClient, AudioRenderClient, DeviceEnumerator, Direction, Handle, SampleType, StreamMode,
    WaveFormat,
};

use crate::capture::Capture;

const CABLE_OUTPUT: &str = "CABLE Input";
const CABLE_MIC: &str = "CABLE Output";
/// Tampon de 100 ms, en unités de 100 ns.
const BUFFER: i64 = 1_000_000;
/// Sans aucun paquet depuis ce délai : on fournit du silence.
const GAP: Duration = Duration::from_millis(150);

pub struct Windows;

/// COM pour le fil courant. Jamais refermé : le fil d'audio s'arrête après.
fn com() -> Result<()> {
    wasapi::initialize_mta().ok().context("initialisation de COM")
}

/// Dans un fil neuf : celui de l'interface a déjà son propre mode COM.
fn with_com<T: Send>(f: impl FnOnce() -> Result<T> + Send) -> Result<T> {
    std::thread::scope(|s| {
        let run = s.spawn(|| {
            com()?;
            f()
        });
        run.join().map_err(|_| anyhow!("lecture des périphériques interrompue"))?
    })
}

fn list(direction: Direction) -> Result<Vec<Device>> {
    let devices = DeviceEnumerator::new()?.get_device_collection(direction)?;
    let mut out = Vec::new();
    for i in 0..devices.get_nbr_devices()? {
        let d = devices.get_device_at_index(i)?;
        out.push(Device { id: d.get_id()?, name: d.get_friendlyname()? });
    }
    Ok(out)
}

fn find_cable() -> Result<Option<Device>> {
    Ok(list(Direction::Render)?.into_iter().find(|d| d.name.contains(CABLE_OUTPUT)))
}

/// Micro à ouvrir, jamais le retour de notre propre voix.
fn resolve_mic(wanted: &str) -> Result<Device> {
    let all = list(Direction::Capture)?;
    if let Some(d) = all.iter().find(|d| d.id == wanted) {
        return Ok(d.clone());
    }
    if !wanted.is_empty() {
        log::warn!("micro choisi absent : micro par défaut utilisé");
    }
    let default = DeviceEnumerator::new()?.get_default_device(Direction::Capture)?.get_id()?;
    let real = |d: &&Device| !d.name.contains(CABLE_MIC);
    let found = all.iter().filter(real).find(|d| d.id == default).or_else(|| all.iter().find(real));
    found.cloned().context("Aucun micro trouvé.")
}

fn format(rate: u32) -> WaveFormat {
    WaveFormat::new(32, 32, SampleType::Float, rate as usize, 1, None)
}

const SHARED: StreamMode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: BUFFER };

struct Input {
    client: AudioClient,
    capture: AudioCaptureClient,
    event: Handle,
    bytes: VecDeque<u8>,
}

impl Input {
    fn start(mut client: AudioClient) -> Result<Self> {
        client.initialize_client(&format(SAMPLE_RATE), Direction::Capture, SHARED, None)?;
        let event = client.set_get_eventhandle()?;
        let capture = client.get_audiocaptureclient()?;
        client.start_stream()?;
        Ok(Self { client, capture, event, bytes: VecDeque::new() })
    }

    /// Attend au plus 50 ms ; rend l'audio reçu, souvent vide.
    fn read(&mut self) -> Result<Vec<f32>> {
        let _ = self.event.wait_for_event(50); // délai écoulé : rien à lire
        while self.capture.get_next_packet_size()?.unwrap_or(0) > 0 {
            self.capture.read_from_device_to_deque(&mut self.bytes)?;
        }
        let whole = self.bytes.len() / 4 * 4;
        let bytes: Vec<u8> = self.bytes.drain(..whole).collect();
        Ok(bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect())
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        let _ = self.client.stop_stream();
    }
}

struct Output {
    client: AudioClient,
    render: AudioRenderClient,
    event: Handle,
}

impl Output {
    /// None = sortie par défaut.
    fn open(device: Option<&str>, rate: u32) -> Result<Self> {
        let all = DeviceEnumerator::new()?;
        let device = match device {
            Some(id) => all.get_device(id),
            None => all.get_default_device(Direction::Render),
        };
        let mut client = device.context("La sortie choisie n'est plus branchée.")?.get_iaudioclient()?;
        client.initialize_client(&format(rate), Direction::Render, SHARED, None)?;
        let event = client.set_get_eventhandle()?;
        let render = client.get_audiorenderclient()?;
        client.start_stream()?;
        Ok(Self { client, render, event })
    }

    /// Écrit ce qui tient dans le tampon ; rend le nombre d'échantillons.
    fn write(&self, samples: &[f32]) -> Result<usize> {
        let n = samples.len().min(self.client.get_available_space_in_frames()? as usize);
        let bytes: Vec<u8> = samples[..n].iter().flat_map(|x| x.to_le_bytes()).collect();
        self.render.write_to_device(&bytes, None)?;
        Ok(n)
    }

    /// Coupe aussi ce qui est déjà en tampon.
    fn cut(&self) {
        let _ = self.client.stop_stream();
        let _ = self.client.reset_stream();
    }
}

type Outputs = (Output, Option<Output>);
type Job = (Vec<f32>, Sender<Result<()>>);

struct Player {
    rate: u32,
    jobs: Mutex<Sender<Job>>,
    stop: Arc<AtomicBool>,
}

fn open_outputs(device: Option<&str>, rate: u32, monitor: bool) -> Result<Outputs> {
    let main = Output::open(device, rate)?;
    let back = monitor.then(|| Output::open(None, rate).map_err(|e| log::warn!("retour indisponible : {e:#}")).ok());
    Ok((main, back.flatten()))
}

/// Rend la main quand tout est en tampon (~100 ms avant la fin du son). Le
/// retour (« m'entendre ») joue en même temps que le câble.
fn play_all(outputs: &mut Outputs, samples: &[f32], stop: &AtomicBool) -> Result<()> {
    let (mut done, mut heard) = (0, 0);
    while done < samples.len() {
        if stop.load(Ordering::Relaxed) {
            outputs.0.cut();
            if let Some(m) = &outputs.1 {
                m.cut();
            }
            return Ok(());
        }
        done += outputs.0.write(&samples[done..])?;
        match outputs.1.as_ref().map(|m| m.write(&samples[heard..])) {
            Some(Ok(n)) => heard += n,
            Some(Err(e)) => {
                log::warn!("retour coupé : {e:#}");
                outputs.1 = None;
            }
            None => {}
        }
        if done < samples.len() {
            let _ = outputs.0.event.wait_for_event(20);
        }
    }
    Ok(())
}

impl Player {
    fn open(device: Option<String>, rate: u32, monitor: bool) -> Result<Self> {
        let (jobs, todo) = channel::<Job>();
        let (tx, opened) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let halted = stop.clone();
        std::thread::Builder::new().name("sortie-audio".into()).spawn(move || {
            let open = || open_outputs(device.as_deref(), rate, monitor);
            let mut outputs = match com().and_then(|()| open()) {
                Ok(o) => Some(o),
                Err(e) => {
                    let _ = tx.send(Err(e));
                    return;
                }
            };
            let _ = tx.send(Ok(()));
            loop {
                let (samples, reply) = match todo.recv_timeout(Duration::from_millis(100)) {
                    Ok(job) => job,
                    Err(RecvTimeoutError::Timeout) if !halted.load(Ordering::Relaxed) => continue,
                    Err(_) => return,
                };
                let result = match outputs.take().map_or_else(open, Ok) {
                    Ok(mut o) => {
                        let r = play_all(&mut o, &samples, &halted);
                        // Sortie débranchée ou reconfigurée : rouverte à la phrase suivante.
                        outputs = r.is_ok().then_some(o);
                        r
                    }
                    Err(e) => Err(e),
                };
                let _ = reply.send(result);
            }
        })?;
        opened.recv().context("fil de lecture interrompu")??;
        Ok(Self { rate, jobs: Mutex::new(jobs), stop })
    }
}

impl Sink for Player {
    fn play(&self, samples: &[f32], sample_rate: u32) -> Result<()> {
        if self.stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        let (tx, rx) = channel();
        let job = (resample(samples, sample_rate, self.rate), tx);
        self.jobs.lock().unwrap_or_else(|p| p.into_inner()).send(job).map_err(|_| anyhow!("lecture arrêtée"))?;
        rx.recv().context("lecture arrêtée")?
    }

    fn abort(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.abort();
    }
}

/// Capture d'une application ; la rouvre si elle est relancée.
struct AppCapture {
    target: Target,
    pid: u32,
    input: Input,
    checked: Instant,
    /// Fin du dernier audio émis.
    emitted: Instant,
}

impl AppCapture {
    fn connect(target: &Target, pid: u32) -> Result<Input> {
        let whole = target.exe.is_empty();
        let pid = if whole { std::process::id() } else { pid };
        Input::start(AudioClient::new_application_loopback_client(pid, !whole)?)
            .context("Capture d'application impossible : il faut Windows 11, ou Windows 10 à jour.")
    }

    fn open(target: Target) -> Result<Self> {
        let pid = match target.exe.is_empty() {
            true => 0,
            false => apps::find(&target).with_context(|| format!("« {} » n'est pas lancé.", target.exe))?,
        };
        let input = Self::connect(&target, pid)?;
        Ok(Self { target, pid, input, checked: Instant::now(), emitted: Instant::now() })
    }

    fn step(&mut self, out: &mut Framer) -> Result<()> {
        let audio = self.input.read()?;
        let now = Instant::now();
        if !audio.is_empty() {
            out.push(&audio);
            self.emitted = now;
            return Ok(());
        }
        // Une application muette n'envoie aucun paquet.
        if now - self.emitted >= GAP {
            let n = ((now - self.emitted).as_secs_f64() * SAMPLE_RATE as f64) as usize;
            out.silence(n);
            self.emitted += Duration::from_secs_f64(n as f64 / SAMPLE_RATE as f64);
        }
        if !self.target.exe.is_empty() && self.checked.elapsed() > Duration::from_secs(1) {
            self.checked = now;
            if !apps::exe_of(self.pid).eq_ignore_ascii_case(&self.target.exe) {
                if let Some(pid) = apps::find(&self.target) {
                    log::info!("écoute : {} relancé", self.target.exe);
                    self.input = Self::connect(&self.target, pid)?;
                    self.pid = pid;
                }
            }
        }
        Ok(())
    }
}

impl Backend for Windows {
    fn inputs(&self) -> Result<Vec<Device>> {
        let mut all = with_com(|| list(Direction::Capture))?;
        all.retain(|d| !d.name.contains(CABLE_MIC));
        Ok(all)
    }

    fn outputs(&self) -> Result<Vec<Device>> {
        with_com(|| list(Direction::Render))
    }

    fn open_mic(&self, device: &str, mut out: Framer) -> Result<Box<dyn Source>> {
        let wanted = device.to_string();
        Capture::start(move || {
            com()?;
            let device = resolve_mic(&wanted)?;
            log::info!("micro : {}", device.name);
            let client = DeviceEnumerator::new()?.get_device(&device.id)?.get_iaudioclient()?;
            let mut input = Input::start(client)
                .context("Micro inaccessible : vérifie Paramètres > Confidentialité > Microphone.")?;
            Ok(move || {
                out.push(&input.read()?);
                Ok(())
            })
        })
    }

    fn open_output(&self, device: &str, sample_rate: u32, monitor: bool) -> Result<Arc<dyn Sink>> {
        let target = match device.is_empty() {
            false => Some(device.to_string()),
            true => {
                let cable = with_com(find_cable)?.map(|d| d.id);
                if cable.is_none() {
                    log::warn!("VB-Audio Virtual Cable absent : sortie par défaut utilisée");
                }
                cable
            }
        };
        Ok(Arc::new(Player::open(target, sample_rate, monitor)?))
    }

    fn open_speaker(&self, sample_rate: u32) -> Result<Arc<dyn Sink>> {
        Ok(Arc::new(Player::open(None, sample_rate, false)?))
    }

    fn cable(&self) -> Cable {
        let found = with_com(find_cable).unwrap_or_default().is_some();
        Cable { ready: found, mic: "CABLE Output (VB-Audio Virtual Cable)".into() }
    }

    fn apps(&self) -> Result<Vec<App>> {
        Ok(apps::list())
    }

    fn open_app(&self, target: &Target, mut out: Framer) -> Result<Box<dyn Source>> {
        let target = target.clone();
        Capture::start(move || {
            com()?;
            let mut capture = AppCapture::open(target)?;
            Ok(move || capture.step(&mut out))
        })
    }

    fn key_poller(&self, key: &str) -> Result<Option<KeyPoller>> {
        keys::poller(key).map(Some)
    }
}
