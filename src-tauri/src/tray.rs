//! Icône de la zone de notification : état et réglages rapides. Fermer la
//! fenêtre la cache ; seul « Quitter » arrête l'application.

use std::sync::Arc;

use ia_vocal_core::pipeline::Scope;
use ia_vocal_core::registry::voices;
use ia_vocal_core::langs::{Lang, LANGUAGES};
use ia_vocal_core::settings::SttBackend;
use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use crate::state::{App, Kind};

const ID: &str = "ia-vocal";

pub fn create(handle: &AppHandle) -> tauri::Result<()> {
    let mut tray = TrayIconBuilder::with_id(ID)
        .tooltip("IA Vocal")
        .menu(&menu(handle)?)
        .show_menu_on_left_click(false)
        .on_menu_event(on_menu)
        .on_tray_icon_event(|tray, event| {
            let up = MouseButtonState::Up;
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state, .. } = event {
                if button_state == up {
                    crate::toggle_main(tray.app_handle());
                }
            }
        });
    if let Some(icon) = handle.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(handle)?;
    Ok(())
}

/// Met le menu en accord avec l'état. Sans effet avant `create`.
pub fn refresh(handle: &AppHandle) {
    let h = handle.clone();
    let _ = handle.run_on_main_thread(move || {
        let Some(tray) = h.tray_by_id(ID) else { return };
        match menu(&h) {
            Ok(m) => _ = tray.set_menu(Some(m)),
            Err(e) => log::warn!("menu de la zone de notification : {e}"),
        }
        let _ = tray.set_tooltip(Some(format!("IA Vocal\n{}", status(&h.state::<Arc<App>>()))));
    });
}

fn status(app: &App) -> String {
    let (phases, s) = (app.phases(), app.settings());
    let mut parts = Vec::new();
    if phases.mic.kind == Kind::Running {
        parts.push(format!("micro → {}", if s.lang == Lang::En { "anglais" } else { "russe" }));
    }
    if phases.listen.kind == Kind::Running {
        let target = if s.listen_target.is_empty() { "tout le PC" } else { &s.listen_target };
        parts.push(format!("écoute de {target}"));
    }
    if parts.is_empty() { "En veille".into() } else { parts.join(" · ") }
}

/// Sous-menu à choix unique : (libellé, identifiant de l'action, choisi).
fn choices(h: &AppHandle, title: &str, items: Vec<(String, String, bool)>) -> tauri::Result<Submenu<Wry>> {
    let current = items.iter().find(|i| i.2).map(|i| i.0.clone()).unwrap_or_else(|| "personnalisé".into());
    let sub = Submenu::new(h, format!("{title} : {current}"), true)?;
    for (label, id, on) in items {
        sub.append(&CheckMenuItem::with_id(h, id, label, true, on, None::<&str>)?)?;
    }
    Ok(sub)
}

fn set(key: &str, value: impl serde::Serialize) -> String {
    format!("set:{key}={}", serde_json::json!(value))
}

fn heard_names(langs: &[Lang]) -> String {
    match langs {
        [] => "français, sans traduire".into(),
        _ => langs.iter().map(|l| l.get().name).collect::<Vec<_>>().join(", "),
    }
}

fn menu(h: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let app = h.state::<Arc<App>>();
    let (view, phases) = (app.view(), app.phases());
    let s = &view.settings;
    let item = |id: &str, label: &str, on: bool| MenuItem::with_id(h, id, label, on, None::<&str>);
    let check = |id: String, label: &str, on: bool| CheckMenuItem::with_id(h, id, label, true, on, None::<&str>);
    let line = || PredefinedMenuItem::separator(h);

    let presets = app.presets().into_iter().map(|p| {
        let on = view.preset.as_ref() == Some(&p.name);
        (p.name.clone(), format!("preset:{}", p.name), on)
    });
    let langs = LANGUAGES.iter().map(|l| (l.name.to_string(), set("lang", l.lang), s.lang == l.lang));
    let voice_key = format!("voice_{}", s.lang.code());
    let stt = [
        ("Précise", SttBackend::Parakeet),
        ("Attentive", SttBackend::Cohere),
        ("Rapide", SttBackend::Nemotron),
        ("Légère", SttBackend::Canary),
    ];
    // Plusieurs à la fois : chaque ligne ajoute ou retire une langue.
    let heard = Submenu::new(h, format!("Langues entendues : {}", heard_names(&s.listen_langs)), true)?;
    for l in LANGUAGES {
        let on = s.listen_langs.contains(&l.lang);
        let mut next: Vec<Lang> = s.listen_langs.iter().copied().filter(|x| *x != l.lang).collect();
        if !on {
            next.push(l.lang);
        }
        heard.append(&check(set("listen_langs", next), l.name, on)?)?;
    }

    let mut apps = vec![("tout le PC".to_string(), "app:0:".to_string(), s.listen_target.is_empty())];
    if !s.listen_target.is_empty() {
        apps.push((s.listen_target.clone(), format!("app:0:{}", s.listen_target), true));
    }
    for a in app.audio.apps().unwrap_or_default() {
        if !a.exe.eq_ignore_ascii_case(&s.listen_target) {
            apps.push((a.label, format!("app:{}:{}", a.pid, a.exe), false));
        }
    }

    let items: Vec<Box<dyn IsMenuItem<Wry>>> = vec![
        Box::new(item("status", &status(&app), false)?),
        Box::new(item("open", "Ouvrir IA Vocal", true)?),
        Box::new(choices(h, "Préréglage", presets.collect())?),
        Box::new(line()?),
        Box::new(check("toggle:mic".into(), "Traduire ma voix", phases.mic.kind == Kind::Running)?),
        Box::new(choices(h, "Langue de sortie", langs.collect())?),
        Box::new(choices(
            h,
            "Voix",
            voices(s.lang).into_iter().map(|v| (v.label, set(&voice_key, v.id), s.voice() == v.id)).collect(),
        )?),
        Box::new(choices(h, "Reconnaissance", stt.map(|(l, v)| (l.into(), set("stt", v), s.stt == v)).into())?),
        Box::new(check(set("ptt", !s.ptt), "Touche pour parler", s.ptt)?),
        Box::new(line()?),
        Box::new(check("toggle:listen".into(), "Écouter (sous-titres)", phases.listen.kind == Kind::Running)?),
        Box::new(choices(h, "Application écoutée", apps)?),
        Box::new(heard),
        Box::new(check(set("overlay", !s.overlay), "Sous-titres flottants", s.overlay)?),
        Box::new(check(set("voices", !s.voices), "Une couleur par voix", s.voices)?),
        Box::new(check(set("denoise", !s.denoise), "Atténuer la musique de fond", s.denoise)?),
        Box::new(line()?),
        Box::new(item("quit", "Quitter IA Vocal", true)?),
    ];
    Menu::with_items(h, &items.iter().map(|i| i.as_ref()).collect::<Vec<_>>())
}

fn on_menu(h: &AppHandle, event: MenuEvent) {
    let app = h.state::<Arc<App>>().inner().clone();
    let id = event.id().as_ref();
    let result = match id.split_once(':') {
        None if id == "open" => return crate::show_main(h),
        None if id == "quit" => return h.exit(0),
        Some(("toggle", scope)) => {
            app.toggle(if scope == "mic" { Scope::Mic } else { Scope::Listen });
            Ok(())
        }
        Some(("preset", name)) => app.apply_preset(name),
        Some(("app", rest)) => match rest.split_once(':') {
            Some((pid, exe)) => app.choose_app(exe, pid.parse().unwrap_or(0)),
            None => Ok(()),
        },
        Some(("set", pair)) => match pair.split_once('=') {
            Some((k, v)) => app.update([(k.to_string(), serde_json::from_str(v).unwrap_or_default())].into_iter().collect()),
            None => Ok(()),
        },
        _ => Ok(()),
    };
    if let Err(e) = result {
        log::error!("{e:#}");
    }
    refresh(h); // remet les coches en accord avec l'état
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_ids() {
        assert_eq!(set("lang", Lang::Ru), "set:lang=\"ru\"");
        assert_eq!(set("ptt", true), "set:ptt=true");
        assert_eq!(set("listen_langs", [Lang::En, Lang::Es]), "set:listen_langs=[\"en\",\"es\"]");
        assert_eq!(heard_names(&[Lang::En, Lang::It]), "anglais, italien");
    }
}
