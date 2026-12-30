//! Application IA Vocal (Tauri).

#[cfg(target_os = "android")]
mod android;
#[cfg(desktop)]
mod autostart;
mod commands;
#[cfg(desktop)]
mod overlay;
mod state;
#[cfg(desktop)]
mod tray;

use std::path::PathBuf;

#[cfg(desktop)]
use tauri::WindowEvent;
use tauri::{AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use state::App;

/// Journal : sortie standard et fichier, sans dépendance de plus.
struct Log(parking_lot::Mutex<Option<std::fs::File>>);

impl log::Log for Log {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Warn || m.target().starts_with("ia_vocal")
    }

    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = format!("{} {}", record.level(), record.args());
        eprintln!("{line}");
        if let Some(file) = &mut *self.0.lock() {
            use std::io::Write;
            let _ = writeln!(file, "{line}");
        }
    }

    fn flush(&self) {}
}

fn start_log(dir: &std::path::Path) {
    let file = std::fs::create_dir_all(dir).and_then(|()| std::fs::File::create(dir.join("ia-vocal.log")));
    if log::set_boxed_logger(Box::new(Log(parking_lot::Mutex::new(file.ok())))).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }
}

/// GNOME sous Wayland n'a pas de surfaces « layer-shell » : les sous-titres ne
/// restent au premier plan qu'en passant par XWayland.
#[cfg(target_os = "linux")]
fn choose_display() {
    let var = |k: &str| std::env::var(k).unwrap_or_default();
    let gnome = var("XDG_CURRENT_DESKTOP").to_lowercase().contains("gnome");
    if gnome && !var("WAYLAND_DISPLAY").is_empty() && !var("DISPLAY").is_empty() && var("GDK_BACKEND").is_empty() {
        std::env::set_var("GDK_BACKEND", "x11");
    }
}

/// Une zone de notification existe-t-elle ? Sinon, fermer la fenêtre quitte.
#[cfg(desktop)]
fn has_tray() -> bool {
    #[cfg(target_os = "linux")]
    {
        let ask = || -> zbus::Result<bool> {
            let bus = zbus::blocking::Connection::session()?;
            let dbus = zbus::blocking::fdo::DBusProxy::new(&bus)?;
            Ok(dbus.name_has_owner("org.kde.StatusNotifierWatcher".try_into()?)?)
        };
        ask().unwrap_or(false)
    }
    #[cfg(not(target_os = "linux"))]
    true
}

fn open_main(handle: &AppHandle, visible: bool) -> tauri::Result<WebviewWindow> {
    let window = WebviewWindowBuilder::new(handle, "main", WebviewUrl::App("index.html".into()));
    #[cfg(desktop)]
    let window = window
        .title("IA Vocal")
        .inner_size(1120.0, 740.0)
        .min_inner_size(360.0, 520.0)
        .background_color(tauri::window::Color(0x4a, 0x0e, 0x1f, 0xff))
        .visible(visible);
    #[cfg(mobile)]
    let _ = visible;
    window.build()
}

#[cfg(desktop)]
pub(crate) fn show_main(handle: &AppHandle) {
    let h = handle.clone();
    let _ = handle.run_on_main_thread(move || {
        if let Some(w) = h.get_webview_window("main") {
            let _ = w.show();
            let _ = w.unminimize();
            let _ = w.set_focus();
        }
    });
}

#[cfg(desktop)]
fn toggle_main(handle: &AppHandle) {
    match handle.get_webview_window("main") {
        Some(w) if w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false) => _ = w.hide(),
        _ => show_main(handle),
    }
}

/// Dossier imposé par une variable d'environnement (essais), sinon celui du système.
fn folder(var: &str, default: tauri::Result<PathBuf>) -> tauri::Result<PathBuf> {
    std::env::var_os(var).map(|v| Ok(PathBuf::from(v))).unwrap_or(default)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "linux")]
    choose_display();
    let builder = tauri::Builder::default();
    #[cfg(desktop)]
    let builder = builder
        // En premier : relancer l'application montre celle qui tourne déjà.
        .plugin(tauri_plugin_single_instance::init(|handle, args, _| {
            if !args.iter().any(|a| a == "--minimized") {
                show_main(handle);
            }
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(tauri_plugin_window_state::StateFlags::all() - tauri_plugin_window_state::StateFlags::VISIBLE)
                .with_denylist(&["overlay"])
                .build(),
        );
    let app = builder
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            commands::snapshot,
            commands::update,
            commands::toggle,
            commands::start,
            commands::warm,
            commands::talk,
            commands::levels,
            commands::preview_voice,
            commands::open_app_settings,
            commands::devices,
            commands::set_cable_at_login,
            commands::apps,
            commands::choose_app,
            commands::apply_preset,
            commands::save_preset,
            commands::delete_preset,
            commands::download,
            commands::cancel_download,
            commands::remove_model,
            commands::open_page,
            commands::autostart,
        ])
        .setup(|app| {
            let handle = app.handle();
            let config = folder("IA_VOCAL_CONFIG", app.path().app_config_dir())?;
            let models = folder("IA_VOCAL_MODELS", app.path().app_local_data_dir().map(|d| d.join("models")))?;
            start_log(&config);
            log::info!("IA Vocal {} ; modèles : {}", app.package_info().version, models.display());
            app.manage(App::new(handle.clone(), config, models));
            #[cfg(desktop)]
            {
                autostart::repair();
                let tray = has_tray();
                if tray {
                    tray::create(handle)?;
                }
                let minimized = tray && std::env::args().any(|a| a == "--minimized");
                let window = open_main(handle, !minimized)?;
                if tray {
                    hide_on_close(&window);
                }
            }
            #[cfg(mobile)]
            open_main(handle, true)?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("démarrage d'IA Vocal");
    app.run(|handle, event| {
        #[cfg(desktop)]
        if let RunEvent::WindowEvent { label, event: WindowEvent::Destroyed, .. } = &event {
            if label == "main" {
                handle.exit(0); // les sous-titres seuls ne gardent pas l'application en vie
            }
        }
        if let RunEvent::Exit = event {
            handle.state::<std::sync::Arc<App>>().quit();
        }
    });
}

/// Fermer cache la fenêtre : la traduction et l'écoute continuent.
#[cfg(desktop)]
fn hide_on_close(window: &WebviewWindow) {
    let w = window.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            let _ = w.hide();
            explain_tray(w.app_handle());
        }
    });
}

/// Une seule fois : dit où est passée l'application.
#[cfg(desktop)]
fn explain_tray(handle: &AppHandle) {
    use tauri_plugin_notification::NotificationExt;
    let Ok(dir) = folder("IA_VOCAL_CONFIG", handle.path().app_config_dir()) else { return };
    let marker = dir.join("tray-explained");
    if marker.exists() || std::fs::write(&marker, "").is_err() {
        return;
    }
    let _ = handle
        .notification()
        .builder()
        .title("IA Vocal continue en arrière-plan")
        .body("Son icône est dans la zone de notification : réglages rapides et Quitter.")
        .show();
}
