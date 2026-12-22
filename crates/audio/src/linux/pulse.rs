//! Connexion au serveur son (PulseAudio, ou PipeWire via pipewire-pulse).
//!
//! Une connexion appartient à un seul fil, qui fait tourner lui-même la boucle
//! de libpulse : ni verrou, ni rappel dans un autre fil. Le serveur convertit
//! format, fréquence et canaux : on demande toujours du float32 mono.

use std::cell::RefCell;
use std::rc::Rc;

use anyhow::{anyhow, bail, Context as _, Result};
use libpulse_binding as pa;
use pa::callbacks::ListResult;
use pa::context::{Context, FlagSet, State};
use pa::def::BufferAttr;
use pa::mainloop::standard::Mainloop;
use pa::operation;
use pa::proplist::Proplist;
use pa::sample::{Format, Spec};
use pa::stream::{self, PeekResult, Stream};
use pa::time::MicroSeconds;

pub const APP_NAME: &str = "IA Vocal";
/// « Valeur par défaut » dans pa_buffer_attr, et « aucun » pour un index.
pub const NONE: u32 = u32::MAX;

#[derive(Clone, Debug)]
pub struct Node {
    pub index: u32,
    pub name: String,
    pub description: String,
    /// Source qui recopie une sortie (« monitor »).
    pub is_monitor: bool,
}

/// Flux de lecture d'une application (sink-input).
#[derive(Clone, Debug, Default)]
pub struct Playing {
    pub index: u32,
    pub sink: u32,
    /// Créé par un module du serveur (boucle interne), pas par une application.
    pub from_module: bool,
    pub app_name: String,
    pub binary: String,
    pub pid: u32,
}

// L'ordre des champs compte : le contexte est lâché avant sa boucle.
pub struct Conn {
    pub ctx: Context,
    ml: Mainloop,
}

fn text(s: &Option<std::borrow::Cow<'_, str>>) -> String {
    s.as_deref().unwrap_or_default().to_string()
}

pub fn spec(rate: u32) -> Spec {
    Spec { format: Format::FLOAT32NE, rate, channels: 1 }
}

impl Conn {
    pub fn open(name: &str) -> Result<Self> {
        let mut props = Proplist::new().context("proplist")?;
        let _ = props.set_str(pa::proplist::properties::APPLICATION_NAME, name);
        let ml = Mainloop::new().context("boucle de libpulse")?;
        let ctx = Context::new_with_proplist(&ml, name, &props).context("contexte de libpulse")?;
        let mut conn = Self { ctx, ml };
        let failed = || anyhow!("Serveur son injoignable : vérifie que PipeWire (pipewire-pulse) ou PulseAudio tourne.");
        conn.ctx.connect(None, FlagSet::NOAUTOSPAWN, None).map_err(|_| failed())?;
        loop {
            conn.turn(None)?;
            match conn.ctx.get_state() {
                State::Ready => return Ok(conn),
                State::Failed | State::Terminated => return Err(failed()),
                _ => {}
            }
        }
    }

    /// Un tour de boucle : attend un événement, au plus `timeout_ms`.
    fn turn(&mut self, timeout_ms: Option<u64>) -> Result<()> {
        let run = |ml: &mut Mainloop| -> std::result::Result<(), pa::error::PAErr> {
            ml.prepare(timeout_ms.map(|t| MicroSeconds(t * 1000)))?;
            ml.poll()?;
            ml.dispatch()?;
            Ok(())
        };
        run(&mut self.ml).map_err(|e| anyhow!("boucle de libpulse : {e}"))
    }

    /// Comme `turn`, et signale la perte du serveur.
    pub fn step(&mut self, timeout_ms: Option<u64>) -> Result<()> {
        self.turn(timeout_ms)?;
        match self.ctx.get_state() {
            State::Ready => Ok(()),
            _ => bail!("connexion au serveur son perdue"),
        }
    }

    fn finish<T: ?Sized>(&mut self, op: operation::Operation<T>) -> Result<()> {
        while op.get_state() == operation::State::Running {
            self.step(None)?;
        }
        Ok(())
    }

    /// (sortie par défaut, micro par défaut)
    pub fn defaults(&mut self) -> Result<(String, String)> {
        let out = Rc::new(RefCell::new((String::new(), String::new())));
        let o = out.clone();
        let op = self.ctx.introspect().get_server_info(move |i| {
            *o.borrow_mut() = (text(&i.default_sink_name), text(&i.default_source_name));
        });
        self.finish(op)?;
        Ok(out.take())
    }

    pub fn sinks(&mut self) -> Result<Vec<Node>> {
        let out = Rc::new(RefCell::new(Vec::new()));
        let o = out.clone();
        let op = self.ctx.introspect().get_sink_info_list(move |r| {
            if let ListResult::Item(i) = r {
                o.borrow_mut().push(Node {
                    index: i.index,
                    name: text(&i.name),
                    description: text(&i.description),
                    is_monitor: false,
                });
            }
        });
        self.finish(op)?;
        Ok(out.take())
    }

    pub fn sources(&mut self) -> Result<Vec<Node>> {
        let out = Rc::new(RefCell::new(Vec::new()));
        let o = out.clone();
        let op = self.ctx.introspect().get_source_info_list(move |r| {
            if let ListResult::Item(i) = r {
                o.borrow_mut().push(Node {
                    index: i.index,
                    name: text(&i.name),
                    description: text(&i.description),
                    is_monitor: i.monitor_of_sink.is_some(),
                });
            }
        });
        self.finish(op)?;
        Ok(out.take())
    }

    pub fn playing(&mut self) -> Result<Vec<Playing>> {
        let out = Rc::new(RefCell::new(Vec::new()));
        let o = out.clone();
        let op = self.ctx.introspect().get_sink_input_info_list(move |r| {
            if let ListResult::Item(i) = r {
                let prop = |k: &str| i.proplist.get_str(k).unwrap_or_default();
                o.borrow_mut().push(Playing {
                    index: i.index,
                    sink: i.sink,
                    from_module: i.owner_module.is_some_and(|m| m != NONE),
                    app_name: prop("application.name"),
                    binary: prop("application.process.binary"),
                    pid: prop("application.process.id").parse().unwrap_or(0),
                });
            }
        });
        self.finish(op)?;
        Ok(out.take())
    }

    pub fn load_module(&mut self, name: &str, args: &str) -> Result<u32> {
        let out = Rc::new(RefCell::new(NONE));
        let o = out.clone();
        let op = self.ctx.introspect().load_module(name, args, move |i| *o.borrow_mut() = i);
        self.finish(op)?;
        match out.take() {
            NONE => bail!("le serveur son a refusé de charger {name}"),
            i => Ok(i),
        }
    }

    pub fn unload_module(&mut self, index: u32) -> Result<()> {
        let op = self.ctx.introspect().unload_module(index, |_| {});
        self.finish(op)
    }

    /// Capture d'une source (None = micro par défaut), ou d'un seul flux
    /// d'application : ce qu'entend l'utilisateur n'est pas touché.
    pub fn record(&mut self, title: &str, from: Record, rate: u32, fragment: usize) -> Result<Stream> {
        let mut s = Stream::new(&mut self.ctx, title, &spec(rate), None).context("création de la capture")?;
        // Sans fragment explicite, PipeWire livre l'audio par paquets de 2 s.
        let attr = BufferAttr {
            maxlength: NONE,
            tlength: NONE,
            prebuf: NONE,
            minreq: NONE,
            fragsize: (fragment * 4) as u32,
        };
        let device = match from {
            Record::Source(name) => name,
            Record::Playing(index) => {
                s.set_monitor_stream(index).map_err(|e| anyhow!("capture du flux {index} : {e}"))?;
                None
            }
        };
        s.connect_record(device, Some(&attr), stream::FlagSet::ADJUST_LATENCY)
            .map_err(|e| anyhow!("ouverture de la capture : {e}"))?;
        Ok(s)
    }
}

impl Drop for Conn {
    fn drop(&mut self) {
        self.ctx.disconnect();
    }
}

pub enum Record<'a> {
    Source(Option<&'a str>),
    Playing(u32),
}

/// Tout l'audio déjà reçu par une capture. Err : le serveur a coupé le flux.
pub fn read(s: &mut Stream, sink: &mut dyn FnMut(&[f32])) -> Result<()> {
    match s.get_state() {
        stream::State::Ready => {}
        stream::State::Failed | stream::State::Terminated => bail!("le serveur son a coupé la capture"),
        _ => return Ok(()),
    }
    loop {
        let samples: Vec<f32> = match s.peek().map_err(|e| anyhow!("lecture de la capture : {e}"))? {
            PeekResult::Empty => return Ok(()),
            PeekResult::Hole(bytes) => vec![0.0; bytes / 4],
            PeekResult::Data(bytes) => {
                bytes.as_chunks::<4>().0.iter().map(|b| f32::from_ne_bytes(*b)).collect()
            }
        };
        s.discard().map_err(|e| anyhow!("lecture de la capture : {e}"))?;
        sink(&samples);
    }
}
