//! Processus (/proc) : à quelle application appartient un flux audio ?

use std::fs;

use super::pulse::Playing;

fn read(path: String) -> String {
    fs::read(path).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
}

fn exe_link(pid: u32) -> String {
    let Ok(path) = fs::read_link(format!("/proc/{pid}/exe")) else { return String::new() };
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    name.strip_suffix(" (deleted)").unwrap_or(&name).to_string()
}

fn comm(pid: u32) -> String {
    read(format!("/proc/{pid}/comm")).trim().to_string()
}

/// Nom du programme (« firefox », « Discord »…), vide s'il n'existe plus.
pub fn exe_of(pid: u32) -> String {
    let name = exe_link(pid);
    if matches!(name.as_str(), "wine" | "wine64" | "wine-preloader" | "wine64-preloader") {
        // Le vrai nom est le .exe d'argv[0].
        let cmdline = read(format!("/proc/{pid}/cmdline"));
        let exe = cmdline.split('\0').next().unwrap_or_default().rsplit(['\\', '/']).next().unwrap_or_default();
        return if exe.is_empty() { name } else { exe.to_string() };
    }
    if name.is_empty() || name.starts_with("python") {
        let comm = comm(pid);
        return if comm.is_empty() { name } else { comm };
    }
    name
}

fn parent(pid: u32) -> u32 {
    // Le nom entre parenthèses peut lui-même contenir « ) ».
    let stat = read(format!("/proc/{pid}/stat"));
    let after = stat.rsplit_once(')').map(|(_, r)| r).unwrap_or_default();
    after.split_whitespace().nth(1).and_then(|p| p.parse().ok()).unwrap_or(0)
}

/// pid, son parent… jusqu'à init (exclu).
pub fn lineage(mut pid: u32) -> Vec<u32> {
    let mut chain = Vec::new();
    while pid > 1 && chain.len() < 64 {
        chain.push(pid);
        pid = parent(pid);
    }
    chain
}

/// Processus principal : l'ancêtre le plus haut qui a le même exécutable
/// (Firefox, Chrome et Discord jouent le son depuis un sous-processus).
pub fn root(pid: u32) -> u32 {
    let exe = exe_of(pid);
    lineage(pid).into_iter().skip(1).take_while(|p| exe_of(*p) == exe).last().unwrap_or(pid)
}

pub fn alive(pid: u32) -> bool {
    pid > 0 && fs::exists(format!("/proc/{pid}")).unwrap_or(false)
}

/// PID qui joue le flux, 0 s'il n'est pas vérifiable : sous Flatpak, le PID
/// annoncé est celui du bac à sable et désigne un autre processus.
pub fn stream_pid(p: &Playing) -> u32 {
    if !alive(p.pid) {
        return 0;
    }
    if !p.binary.is_empty() {
        let comm = comm(p.pid);
        let short: String = p.binary.chars().take(15).collect(); // comm est coupé à 15
        if p.binary != exe_link(p.pid) && p.binary != comm && short != comm {
            return 0;
        }
    }
    p.pid
}

pub fn stream_exe(p: &Playing) -> &str {
    if p.binary.is_empty() { &p.app_name } else { &p.binary }
}

/// Programme lancé, même s'il ne joue rien ; le plus ancien s'il y en a plusieurs.
pub fn find(exe: &str) -> Option<u32> {
    let pids = fs::read_dir("/proc").ok()?.flatten().filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok());
    pids.filter(|p| exe_of(*p).eq_ignore_ascii_case(exe)).map(root).min()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_process() {
        let me = std::process::id();
        let chain = lineage(me);
        assert_eq!(chain[0], me);
        assert!(chain.len() > 1 && alive(me) && !alive(u32::MAX));
        assert!(!exe_of(me).is_empty());
        let mut p = Playing { pid: me, binary: exe_of(me), ..Default::default() };
        assert_eq!(stream_pid(&p), me);
        p.binary = "autre-programme".into(); // PID de bac à sable
        assert_eq!(stream_pid(&p), 0);
    }
}
