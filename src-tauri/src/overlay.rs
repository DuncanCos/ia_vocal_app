//! Sous-titres flottants : fenêtre transparente au premier plan, traversée par
//! la souris, qui ne prend jamais le focus (le jeu garde le clavier).
//!
//! Wayland interdit à une fenêtre ordinaire de rester au premier plan. Avec
//! gtk-layer-shell (niri, sway, Hyprland, KDE), les sous-titres deviennent une
//! surface du bureau, comme une barre. GNOME ne le permet pas : l'application
//! y passe par XWayland (voir `lib.rs`).

use ia_vocal_core::settings::Settings;
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, Monitor, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::state::App;

const LABEL: &str = "overlay";
/// Deux sous-titres, à la taille normale.
const HEIGHT: f64 = 280.0;

fn height(s: &Settings) -> f64 {
    HEIGHT * s.overlay_size as f64 / 100.0
}

/// Ouvre, place ou ferme les sous-titres selon les réglages et l'écoute.
pub fn sync(app: &App) {
    let s = app.settings();
    let wanted = app.overlay_wanted();
    let handle = app.ui.handle.clone();
    // Les fenêtres se manipulent depuis le fil principal.
    let _ = app.ui.handle.run_on_main_thread(move || match (wanted, handle.get_webview_window(LABEL)) {
        (true, Some(w)) => place(&w, &s),
        (true, None) => {
            if let Err(e) = open(&handle, &s) {
                log::warn!("sous-titres flottants : {e:#}");
            }
        }
        (false, Some(w)) => {
            #[cfg(target_os = "linux")]
            layer::close();
            let _ = w.destroy();
        }
        (false, None) => {}
    });
}

fn open(handle: &AppHandle, s: &Settings) -> tauri::Result<()> {
    let window = WebviewWindowBuilder::new(handle, LABEL, WebviewUrl::App("index.html#overlay".into()))
        .title("IA Vocal — sous-titres")
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .visible(false)
        .build()?;
    #[cfg(target_os = "linux")]
    if layer::open(&window)? {
        place(&window, s);
        return Ok(());
    }
    place(&window, s);
    window.show()?;
    window.set_ignore_cursor_events(true)
}

/// Wayland n'a pas d'écran principal : celui de l'application, sinon le premier.
fn screen(window: &WebviewWindow) -> Option<Monitor> {
    let main = || window.app_handle().get_webview_window("main")?.current_monitor().ok()?;
    let first = || window.available_monitors().ok()?.into_iter().next();
    window.primary_monitor().ok().flatten().or_else(main).or_else(first)
}

fn place(window: &WebviewWindow, s: &Settings) {
    let Some(monitor) = screen(window) else { return log::warn!("sous-titres flottants : aucun écran") };
    let scale = monitor.scale_factor();
    let screen: LogicalSize<f64> = monitor.size().to_logical(scale);
    let origin: LogicalPosition<f64> = monitor.position().to_logical(scale);
    let widest = 1000.0 * (s.overlay_size as f64 / 100.0).max(1.0);
    let width = (screen.width * 0.6).clamp(320.0, widest).min(screen.width);
    let height = height(s);
    let margin = screen.height * s.overlay_margin as f64 / 100.0;
    #[cfg(target_os = "linux")]
    if layer::place(s.overlay_top, margin as i32, (width as i32, height as i32)) {
        return;
    }
    let _ = window.set_size(LogicalSize::new(width, height));
    let y = if s.overlay_top { margin } else { screen.height - height - margin };
    let x = (screen.width - width) / 2.0;
    let _ = window.set_position(LogicalPosition::new(origin.x + x, origin.y + y.max(0.0)));
}

#[cfg(target_os = "linux")]
pub mod layer {
    //! gtk-layer-shell, chargé à l'exécution : absent, on garde une fenêtre ordinaire.

    use std::cell::RefCell;
    use std::ffi::{c_char, c_int};
    use std::sync::OnceLock;

    use gtk::ffi::GtkWindow;
    use gtk::prelude::*;
    use libloading::Library;
    use tauri::WebviewWindow;

    struct Api {
        init: unsafe extern "C" fn(*mut GtkWindow),
        namespace: unsafe extern "C" fn(*mut GtkWindow, *const c_char),
        layer: unsafe extern "C" fn(*mut GtkWindow, c_int),
        anchor: unsafe extern "C" fn(*mut GtkWindow, c_int, c_int),
        margin: unsafe extern "C" fn(*mut GtkWindow, c_int, c_int),
        _lib: Library,
    }

    const OVERLAY: c_int = 3;
    const TOP: c_int = 2;
    const BOTTOM: c_int = 3;

    fn load() -> Option<Api> {
        // SAFETY : bibliothèque du système, signatures de gtk-layer-shell.h ;
        // appelé depuis le fil de GTK, déjà initialisé.
        unsafe {
            let lib = Library::new("libgtk-layer-shell.so.0").ok()?;
            let supported = *lib.get::<unsafe extern "C" fn() -> c_int>(b"gtk_layer_is_supported\0").ok()?;
            if supported() == 0 {
                return None;
            }
            Some(Api {
                init: *lib.get(b"gtk_layer_init_for_window\0").ok()?,
                namespace: *lib.get(b"gtk_layer_set_namespace\0").ok()?,
                layer: *lib.get(b"gtk_layer_set_layer\0").ok()?,
                anchor: *lib.get(b"gtk_layer_set_anchor\0").ok()?,
                margin: *lib.get(b"gtk_layer_set_margin\0").ok()?,
                _lib: lib,
            })
        }
    }

    fn api() -> Option<&'static Api> {
        static API: OnceLock<Option<Api>> = OnceLock::new();
        API.get_or_init(load).as_ref()
    }

    thread_local! {
        /// Surface qui porte la page des sous-titres (fil de GTK).
        static SURFACE: RefCell<Option<gtk::ApplicationWindow>> = const { RefCell::new(None) };
    }

    fn pointer(surface: &gtk::ApplicationWindow) -> *mut GtkWindow {
        surface.upcast_ref::<gtk::Window>().as_ptr()
    }

    /// Déplace la page de `window`, jamais affichée, dans une surface du bureau :
    /// layer-shell ne s'applique qu'à une fenêtre encore neuve. Faux si le
    /// bureau ne sait pas faire.
    pub fn open(window: &WebviewWindow) -> tauri::Result<bool> {
        let Some(api) = api() else { return Ok(false) };
        let (host, page) = (window.gtk_window()?, window.default_vbox()?);
        let Some(program) = host.application() else { return Ok(false) };
        let surface = gtk::ApplicationWindow::new(&program);
        // SAFETY : fenêtre GTK valide, dans le fil de GTK.
        unsafe {
            (api.init)(pointer(&surface));
            (api.namespace)(pointer(&surface), c"ia-vocal-sous-titres".as_ptr());
            (api.layer)(pointer(&surface), OVERLAY);
        }
        surface.set_app_paintable(true); // GTK ne peint pas de fond
        surface.set_visual(host.visual().as_ref()); // avec transparence
        host.remove(&page);
        surface.add(&page);
        // La souris traverse les sous-titres.
        surface.connect_realize(|s| s.input_shape_combine_region(Some(&gtk::cairo::Region::create())));
        surface.show_all();
        SURFACE.set(Some(surface));
        Ok(true)
    }

    pub fn close() {
        if let Some(surface) = SURFACE.take() {
            // SAFETY : plus personne ne s'en sert.
            unsafe { surface.destroy() };
        }
    }

    /// Faux si la fenêtre se place par ses coordonnées.
    pub fn place(top: bool, margin: i32, (width, height): (i32, i32)) -> bool {
        SURFACE.with_borrow(|surface| {
            let (Some(api), Some(surface)) = (api(), surface) else { return false };
            surface.set_size_request(width, height);
            // SAFETY : fenêtre GTK valide, dans le fil de GTK.
            unsafe {
                for (edge, on) in [(TOP, top), (BOTTOM, !top)] {
                    (api.anchor)(pointer(surface), edge, on as c_int);
                    (api.margin)(pointer(surface), edge, if on { margin } else { 0 });
                }
            }
            true
        })
    }
}
