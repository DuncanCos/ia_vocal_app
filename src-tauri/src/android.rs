//! Ce que seul Android sait faire, demandé à `MainActivity.kt`.

use std::sync::atomic::{AtomicI32, Ordering};

use tauri::{AppHandle, Manager};

/// Appelle une méthode de l'activité sans valeur de retour, dans son fil.
fn activity(handle: &AppHandle, method: &'static str, value: Option<i32>) {
    let Some(window) = handle.get_webview_window("main") else { return };
    let asked = window.with_webview(move |w| {
        w.jni_handle().exec(move |env, activity, _| {
            let done = match value {
                Some(v) => env.call_method(activity, method, "(I)V", &[v.into()]),
                None => env.call_method(activity, method, "()V", &[]),
            };
            if let Err(e) = done {
                log::warn!("{method} : {e}");
                let _ = env.exception_clear();
            }
        });
    });
    if let Err(e) = asked {
        log::warn!("{method} : {e}");
    }
}

/// L'écran ne doit pas s'éteindre pendant une conversation.
pub fn keep_awake(handle: &AppHandle, on: bool) {
    activity(handle, "keepAwake", Some(on as i32));
}

pub fn open_settings(handle: &AppHandle) {
    activity(handle, "openAppSettings", None);
}

/// Android coupe le réseau d'une application quittée, sauf si un service
/// visible (une notification) l'accompagne.
pub fn downloading(handle: &AppHandle, percent: i32) {
    static SHOWN: AtomicI32 = AtomicI32::new(-1);
    if SHOWN.swap(percent, Ordering::Relaxed) != percent {
        activity(handle, "downloading", Some(percent));
    }
}

pub fn download_ended(handle: &AppHandle, ok: bool) {
    activity(handle, "downloadEnded", Some(ok as i32));
}
