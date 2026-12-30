//! Préréglages : jeux partiels de réglages appliqués d'un coup.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{ensure, Result};
use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::settings::{migrate, write_atomic, Settings};

pub type Values = Map<String, Value>;

/// Réglages propres à la machine du moment : jamais dans un préréglage.
const LOCAL: &[&str] = &["input_device", "output_device"];

#[derive(Clone, Debug, Serialize)]
pub struct Preset {
    pub name: String,
    pub description: String,
    pub builtin: bool,
    pub values: Values,
}

/// Préréglages fournis, tirés des mesures. Ils définissent tous les mêmes
/// réglages : un seul peut correspondre à la fois.
pub fn builtin() -> Vec<Preset> {
    let make = |name: &str, description: &str, stt: &str, vad: &str, ptt: bool, threshold: f32, silence: u32, listen: u32| {
        let Value::Object(values) = json!({
            "stt": stt, "vad": vad, "ptt": ptt, "threshold": threshold,
            "silence_ms": silence, "listen_silence_ms": listen, "denoise": true,
        }) else {
            unreachable!()
        };
        Preset { name: name.into(), description: description.into(), builtin: true, values }
    };
    let mut fast = make(
        "Réactif",
        "La traduction arrive deux fois plus vite, avec un peu plus d'erreurs.",
        "nemotron", "ten", false, 0.5, 150, 300,
    );
    fast.values.insert("voice_en".into(), json!("inflect"));
    let mut light = make(
        "Léger",
        "Pour un PC modeste : moitié moins de mémoire, trois fois moins à télécharger, un peu plus d'erreurs.",
        "canary", "silero", false, 0.5, 300, 500,
    );
    light.values.insert("voice_en".into(), json!("inflect"));
    vec![
        make("Équilibré", "Le meilleur choix pour commencer.", "parakeet", "silero", false, 0.5, 300, 500),
        fast,
        light,
        make("Précis", "Attend que tu aies vraiment fini ta phrase : plus juste, plus lent.",
            "parakeet", "silero", false, 0.5, 500, 700),
        make("Environnement bruyant", "Le micro se déclenche moins facilement quand il y a du bruit autour.",
            "parakeet", "silero", false, 0.7, 400, 500),
        make("Touche pour parler", "Ne traduit que pendant que tu maintiens une touche.",
            "parakeet", "silero", true, 0.5, 300, 500),
    ]
}

fn as_map(s: &Settings) -> Values {
    match serde_json::to_value(s) {
        Ok(Value::Object(m)) => m,
        _ => Values::new(),
    }
}

/// Réglages courants, sans ce qui dépend de la machine.
pub fn capture(s: &Settings) -> Values {
    as_map(s).into_iter().filter(|(k, _)| !LOCAL.contains(&k.as_str())).collect()
}

pub fn apply(s: &Settings, values: &Values) -> Result<Settings> {
    let mut all = as_map(s);
    for (k, v) in values {
        if all.contains_key(k) && !LOCAL.contains(&k.as_str()) {
            all.insert(k.clone(), v.clone());
        }
    }
    Ok(serde_json::from_value::<Settings>(Value::Object(all))?.sane())
}

/// Vrai si les réglages courants sont ceux du préréglage. Les voix des autres
/// langues ne comptent pas.
pub fn matches(values: &Values, s: &Settings) -> bool {
    let current = as_map(s);
    let voice = format!("voice_{}", s.lang.code());
    let unused = |k: &str| k.starts_with("voice_") && k != voice;
    let mut keys = values.iter().filter(|(k, _)| !unused(k) && current.contains_key(*k)).peekable();
    keys.peek().is_some()
        && keys.all(|(k, v)| match (v.as_f64(), current[k].as_f64()) {
            (Some(a), Some(b)) => (a - b).abs() < 0.005,
            _ => *v == current[k],
        })
}

type User = BTreeMap<String, Values>;

pub fn load_user(path: &Path) -> User {
    let Ok(raw) = std::fs::read(path) else { return User::new() };
    let mut user: User = serde_json::from_slice(&raw).unwrap_or_else(|e| {
        log::warn!("préréglages illisibles ({}) : {e}", path.display());
        User::new()
    });
    user.values_mut().for_each(migrate);
    user
}

pub fn all(path: &Path) -> Vec<Preset> {
    let mut list = builtin();
    for (name, values) in load_user(path) {
        if !list.iter().any(|p| p.name == name) {
            list.push(Preset { name, description: String::new(), builtin: false, values });
        }
    }
    list
}

pub fn save(path: &Path, name: &str, s: &Settings) -> Result<()> {
    let name = name.trim();
    ensure!(!name.is_empty(), "donne un nom au préréglage");
    ensure!(!builtin().iter().any(|p| p.name == name), "« {name} » est un préréglage fourni");
    let mut user = load_user(path);
    user.insert(name.into(), capture(s));
    write_atomic(path, &serde_json::to_vec_pretty(&user)?)
}

pub fn delete(path: &Path, name: &str) -> Result<()> {
    let mut user = load_user(path);
    user.remove(name);
    write_atomic(path, &serde_json::to_vec_pretty(&user)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_apply_and_match() {
        let base = Settings { input_device: "micro".into(), ..Default::default() };
        let list = builtin();
        assert!(matches(&list[0].values, &base));
        for p in &list {
            let s = apply(&base, &p.values).unwrap();
            assert_eq!(list.iter().filter(|q| matches(&q.values, &s)).count(), 1, "{}", p.name);
            assert_eq!(s.input_device, "micro");
        }
    }

    #[test]
    fn user_presets_round_trip() {
        let dir = std::env::temp_dir().join(format!("iav-presets-{}", std::process::id()));
        let path = dir.join("presets.json");
        let s = Settings { speed: 1.2, input_device: "x".into(), ..Default::default() };
        save(&path, " Jeu ", &s).unwrap();
        assert!(save(&path, "Précis", &s).is_err());
        let p = all(&path).into_iter().find(|p| p.name == "Jeu").unwrap();
        assert!(!p.builtin && !p.values.contains_key("input_device") && matches(&p.values, &s));
        delete(&path, "Jeu").unwrap();
        assert_eq!(all(&path).len(), builtin().len());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
