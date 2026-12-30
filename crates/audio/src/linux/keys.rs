//! Push-to-talk : état des touches lu dans /dev/input (evdev).
//!
//! Wayland interdit de lire le clavier sans avoir le focus. Le noyau donne
//! l'état courant des touches (EVIOCGKEY), souris comprise, sous Wayland comme
//! sous X11. Il faut faire partie du groupe « input ».
//!
//! Les codes désignent des positions physiques (celles d'un QWERTY) : pour les
//! lettres, la disposition de la session (AZERTY, QWERTZ) est prise en compte.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::ErrorKind;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{bail, Result};
use ia_vocal_core::audio::KeyPoller;

const BYTES: usize = 0x2FF / 8 + 1; // KEY_MAX
type Bits = [u8; BYTES];

/// _IOR('E', nr, BYTES), encodage générique (x86, ARM, RISC-V).
const fn request(nr: u32) -> u32 {
    (2 << 30) | ((BYTES as u32) << 16) | ((b'E' as u32) << 8) | nr
}
const PRESSED: u32 = request(0x18); // EVIOCGKEY
const EXISTING: u32 = request(0x20 + 1); // EVIOCGBIT(EV_KEY)

fn bits(file: &File, request: u32) -> Option<Bits> {
    let mut buf: Bits = [0; BYTES];
    // SAFETY : le noyau écrit au plus BYTES octets, taille codée dans la requête.
    let r = unsafe { libc::ioctl(file.as_raw_fd(), request as _, buf.as_mut_ptr()) };
    (r >= 0).then_some(buf)
}

fn any(bits: &Bits, codes: &[u16]) -> bool {
    codes.iter().any(|&c| bits[c as usize >> 3] >> (c & 7) & 1 == 1)
}

/// Disposition de la session (« fr », « de », « us »…), vide si inconnue.
fn layout() -> String {
    let first = |s: &str| {
        let s = s.trim().trim_matches(['\'', '"']);
        s.split([',', '(', '+', ':', ' ']).next().unwrap_or_default().to_lowercase()
    };
    if let Ok(v) = std::env::var("XKB_DEFAULT_LAYOUT") {
        if !v.is_empty() {
            return first(&v);
        }
    }
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_lowercase();
    if desktop.contains("gnome") {
        let out = std::process::Command::new("gsettings")
            .args(["get", "org.gnome.desktop.input-sources", "sources"])
            .output();
        let out = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
        if let Some((_, rest)) = out.split_once("('xkb', '") {
            return first(rest.split('\'').next().unwrap_or_default());
        }
    }
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"));
    // (bureau, fichier, réglage) ; le dernier vaut pour tous les bureaux.
    let sources = [
        ("kde", config.join("kxkbrc"), "LayoutList="),
        ("niri", config.join("niri/config.kdl"), "layout "),
        ("sway", config.join("sway/config"), "xkb_layout "),
        ("hyprland", config.join("hypr/hyprland.conf"), "kb_layout"),
        ("", PathBuf::from("/etc/X11/xorg.conf.d/00-keyboard.conf"), "Option \"XkbLayout\""),
    ];
    for (name, path, setting) in sources {
        if !desktop.contains(name) {
            continue;
        }
        let Ok(text) = fs::read_to_string(path) else { continue };
        let found = text.lines().map(str::trim).filter(|l| !l.starts_with(['#', '/'])).find_map(|l| {
            // « input * xkb_layout fr » : le réglage peut ne pas être en tête (sway).
            let rest = if name == "sway" { l.split_once(setting)?.1 } else { l.strip_prefix(setting)? };
            let v = first(rest.trim_start_matches([' ', '=']));
            (!v.is_empty()).then_some(v)
        });
        if let Some(v) = found {
            return v;
        }
    }
    String::new()
}

/// Codes evdev de la touche (plusieurs : gauche / droite, variantes).
pub fn codes(key: &str, layout: impl Fn() -> String) -> Result<Vec<u16>> {
    let k = key.trim().to_lowercase();
    let named: &[u16] = match k.as_str() {
        "space" => &[57],
        "tab" => &[15],
        "capslock" => &[58],
        "enter" => &[28, 96],
        "ctrl" => &[29, 97],
        "shift" => &[42, 54],
        "alt" => &[56, 100],
        "lctrl" => &[29],
        "rctrl" => &[97],
        "lshift" => &[42],
        "rshift" => &[54],
        "lalt" => &[56],
        "ralt" => &[100],
        "insert" => &[110],
        "delete" => &[111],
        "home" => &[102],
        "end" => &[107],
        "pageup" => &[104],
        "pagedown" => &[109],
        // Boutons latéraux : SIDE / EXTRA ou BACK / FORWARD selon la souris.
        "mouse3" => &[0x112],
        "mouse4" => &[0x113, 0x116],
        "mouse5" => &[0x114, 0x115],
        "²" | "`" => &[41],
        _ => &[],
    };
    if !named.is_empty() {
        return Ok(named.to_vec());
    }
    let number = |prefix: &str| k.strip_prefix(prefix).and_then(|n| n.parse::<u16>().ok());
    match number("f") {
        Some(n @ 1..=10) => return Ok(vec![58 + n]),
        Some(n @ 11..=12) => return Ok(vec![76 + n]),
        Some(n @ 13..=24) => return Ok(vec![170 + n]),
        _ => {}
    }
    if let Some(n @ 0..=9) = number("num") {
        return Ok(vec![[82, 79, 80, 81, 75, 76, 77, 71, 72, 73][n as usize]]);
    }
    let mut chars = k.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        for (row, base) in [("qwertyuiop", 16), ("asdfghjkl", 30), ("zxcvbnm", 44), ("1234567890", 2)] {
            let Some(i) = row.find(c) else { continue };
            let azerty = [('a', 16), ('q', 30), ('z', 17), ('w', 44), ('m', 39)];
            let qwertz = [('y', 44), ('z', 21)];
            let moved: &[(char, u16)] = match layout().as_str() {
                "fr" | "be" => &azerty,
                "de" | "at" | "ch" | "cz" | "sk" | "hu" | "si" | "hr" => &qwertz,
                _ => &[],
            };
            let code = moved.iter().find(|(m, _)| *m == c).map_or(base + i as u16, |(_, code)| *code);
            return Ok(vec![code]);
        }
    }
    bail!("touche push-to-talk inconnue : « {key} »")
}

const RESCAN: Duration = Duration::from_secs(3);

/// Périphériques qui ont la touche. La liste est revue de temps en temps
/// (souris branchée plus tard) sans rouvrir ceux déjà examinés.
struct Devices {
    codes: Vec<u16>,
    open: HashMap<PathBuf, File>,
    /// Sans la touche : chemin -> date, pour repérer un périphérique remplacé.
    skip: HashMap<PathBuf, i64>,
    denied: bool,
    next_scan: Instant,
}

impl Devices {
    fn scan(&mut self) {
        let present: Vec<PathBuf> = fs::read_dir("/dev/input")
            .map(|d| d.flatten().map(|e| e.path()).collect())
            .unwrap_or_default();
        self.open.retain(|p, _| present.contains(p));
        self.denied = false;
        for path in present {
            let is_event = path.file_name().is_some_and(|n| n.to_string_lossy().starts_with("event"));
            let Ok(meta) = fs::metadata(&path) else { continue };
            let date = meta.ctime_nsec() + meta.ctime() * 1_000_000_000;
            if !is_event || self.open.contains_key(&path) || self.skip.get(&path) == Some(&date) {
                continue;
            }
            match OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(&path) {
                Ok(file) if bits(&file, EXISTING).is_some_and(|b| any(&b, &self.codes)) => {
                    self.open.insert(path, file);
                }
                Ok(_) => {
                    self.skip.insert(path, date);
                }
                Err(e) => self.denied |= e.kind() == ErrorKind::PermissionDenied,
            }
        }
        self.next_scan = Instant::now() + RESCAN;
    }

    fn pressed(&mut self) -> bool {
        if Instant::now() >= self.next_scan {
            self.scan();
        }
        let codes = &self.codes;
        let mut down = false;
        self.open.retain(|_, f| match bits(f, PRESSED) {
            Some(b) => {
                down |= any(&b, codes);
                true
            }
            None => false, // débranché
        });
        down
    }
}

pub const DENIED: &str = "Push-to-talk : lecture du clavier refusée. Ajoute ton compte au groupe input \
     (sudo usermod -aG input $USER) puis reconnecte-toi. En attendant, utilise le bouton « Maintenir pour parler ».";

fn devices(key: &str) -> Result<Devices> {
    let mut d = Devices {
        codes: codes(key, layout)?,
        open: HashMap::new(),
        skip: HashMap::new(),
        denied: false,
        next_scan: Instant::now(),
    };
    d.scan();
    Ok(d)
}

pub fn readable() -> bool {
    devices("f8").is_ok_and(|d| !d.open.is_empty() || !d.denied)
}

pub fn poller(key: &str) -> Result<Option<KeyPoller>> {
    let d = devices(key)?;
    if d.open.is_empty() {
        if d.denied {
            log::warn!("{DENIED}");
            return Ok(None);
        }
        log::warn!("push-to-talk : aucun périphérique n'a la touche « {key} » pour l'instant");
    }
    let d = RefCell::new(d);
    Ok(Some(Box::new(move || d.borrow_mut().pressed())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_codes() {
        let on = |key: &str, l: &str| codes(key, || l.to_string()).unwrap();
        assert_eq!(on("F8", ""), [66]);
        assert_eq!(on("f12", ""), [88]);
        assert_eq!(on("f13", ""), [183]);
        assert_eq!(on("num0", ""), [82]);
        assert_eq!(on("v", "fr"), [47]);
        assert_eq!(on("a", "us"), [30]);
        assert_eq!(on("a", "fr"), [16]);
        assert_eq!(on("z", "de"), [21]);
        assert_eq!(on("mouse4", ""), [0x113, 0x116]);
        assert!(codes("inconnue", String::new).is_err());
    }

    #[test]
    fn ioctl_numbers() {
        assert_eq!(PRESSED, 0x8060_4518); // EVIOCGKEY(96)
        assert_eq!(EXISTING, 0x8060_4521); // EVIOCGBIT(EV_KEY, 96)
    }
}
