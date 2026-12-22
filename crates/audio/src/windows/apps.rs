//! Fenêtres et processus : quelles applications peut-on écouter ?

use ia_vocal_core::audio::{App, Target};
use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GetWindow, GetWindowLongW, GetWindowTextW, GetWindowThreadProcessId,
    IsWindowVisible, GWL_EXSTYLE, GW_OWNER, WS_EX_TOOLWINDOW,
};

/// Nom de l'exécutable (« Discord.exe »), vide si le processus n'existe plus.
pub fn exe_of(pid: u32) -> String {
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    // SAFETY : tampon et longueur valides ; la poignée est fermée dans tous les cas.
    let ok = unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let r = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        r.is_ok()
    };
    let path = if ok { String::from_utf16_lossy(&buf[..len as usize]) } else { String::new() };
    path.rsplit('\\').next().unwrap_or_default().to_string()
}

fn pid_of(window: HWND) -> u32 {
    let mut pid = 0;
    // SAFETY : écrit dans une variable locale.
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    pid
}

type Visit<'a> = &'a mut dyn FnMut(HWND) -> bool;

unsafe extern "system" fn visit(window: HWND, data: LPARAM) -> BOOL {
    // SAFETY : `data` est l'adresse d'un `Visit` en vie pendant toute l'énumération.
    let f = unsafe { &mut *(data.0 as *mut Visit) };
    f(window).into()
}

/// Appelle `f` pour chaque fenêtre, jusqu'à ce qu'elle rende faux.
fn each_window(parent: Option<HWND>, f: &mut dyn FnMut(HWND) -> bool) {
    let mut f: Visit = f;
    let data = LPARAM(&mut f as *mut Visit as isize);
    // SAFETY : l'énumération est synchrone, `f` reste en vie.
    unsafe {
        match parent {
            Some(p) => _ = EnumChildWindows(Some(p), Some(visit), data),
            None => _ = EnumWindows(Some(visit), data),
        }
    }
}

/// Titre d'une fenêtre de la barre des tâches (comme Alt+Tab), sinon None.
fn title(window: HWND) -> Option<String> {
    // SAFETY : lectures simples sur une fenêtre, au pire fermée entre-temps.
    unsafe {
        let owned = GetWindow(window, GW_OWNER).is_ok_and(|w| !w.is_invalid());
        let tool = GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0;
        if !IsWindowVisible(window).as_bool() || owned || tool {
            return None;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&mut cloaked as *mut u32).cast(), 4);
        let mut buf = [0u16; 512];
        let n = GetWindowTextW(window, &mut buf);
        let title = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
        (cloaked == 0 && !title.is_empty() && title != "Program Manager").then_some(title)
    }
}

/// Applications ouvertes, de la plus récemment utilisée à la plus ancienne.
/// Windows sépare le son par processus : toutes les fenêtres d'un même
/// processus (Firefox, Chrome) sont écoutées ensemble.
pub fn list() -> Vec<App> {
    let me = std::process::id();
    let mut apps: Vec<(App, usize)> = Vec::new();
    each_window(None, &mut |w| {
        let Some(title) = title(w) else { return true };
        let mut pid = pid_of(w);
        let mut exe = exe_of(pid);
        if exe.eq_ignore_ascii_case("ApplicationFrameHost.exe") {
            // Application du Store : le vrai processus a la fenêtre enfant.
            let host = pid;
            each_window(Some(w), &mut |child| {
                pid = pid_of(child);
                pid == host
            });
            exe = exe_of(pid);
        }
        if pid == me || exe.is_empty() {
            return true;
        }
        match apps.iter_mut().find(|(a, _)| a.pid == pid) {
            Some((_, count)) => *count += 1,
            None => apps.push((App { exe, pid, label: title }, 1)),
        }
        true
    });
    let label = |(mut app, count): (App, usize)| {
        if count > 1 {
            app.label += &format!(" (+{} fenêtre{})", count - 1, if count > 2 { "s" } else { "" });
        }
        app.label += &format!(" — {}", app.exe);
        app
    };
    apps.into_iter().map(label).collect()
}

/// L'instance choisie si elle tourne encore, sinon la plus récemment utilisée.
pub fn find(target: &Target) -> Option<u32> {
    if target.pid > 0 && exe_of(target.pid).eq_ignore_ascii_case(&target.exe) {
        return Some(target.pid);
    }
    list().into_iter().find(|a| a.exe.eq_ignore_ascii_case(&target.exe)).map(|a| a.pid)
}
