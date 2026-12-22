//! Lancement avec la session, réduit dans la zone de notification. Le système
//! est la seule source de vérité : rien n'est retenu dans les réglages.

use std::path::PathBuf;

use anyhow::{Context, Result};

const ARG: &str = "--minimized";

/// Le programme à lancer ; une AppImage tourne depuis un dossier temporaire.
fn program() -> Result<String> {
    let exe = std::env::var_os("APPIMAGE").map(PathBuf::from).map_or_else(std::env::current_exe, Ok)?;
    Ok(exe.to_str().context("chemin de l'application illisible")?.to_string())
}

pub fn enabled() -> bool {
    system::read().is_some()
}

pub fn set(on: bool) -> Result<()> {
    if on { system::write(&system::command(&program()?)) } else { system::remove() }
}

/// Application déplacée ou mise à jour : l'ancienne commande ne marche plus.
pub fn repair() {
    let fix = || -> Result<()> {
        let wanted = system::command(&program()?);
        if system::read().is_some_and(|now| now != wanted) {
            system::write(&wanted)?;
        }
        Ok(())
    };
    if let Err(e) = fix() {
        log::warn!("démarrage avec la session : {e:#}");
    }
}

#[cfg(target_os = "linux")]
mod system {
    use super::*;
    use ia_vocal_core::settings::write_atomic;

    fn file() -> PathBuf {
        let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
        let home = || PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config");
        config.unwrap_or_else(home).join("autostart/ia-vocal.desktop")
    }

    /// Guillemets et échappements de la norme « Desktop Entry ».
    pub fn command(program: &str) -> String {
        let mut quoted = String::new();
        for c in program.chars() {
            match c {
                '"' | '`' | '$' => quoted.extend(['\\', '\\', c]),
                '\\' => quoted.push_str("\\\\\\\\"),
                '%' => quoted.push_str("%%"),
                _ => quoted.push(c),
            }
        }
        format!("\"{quoted}\" {ARG}")
    }

    /// Commande enregistrée ; None = désactivé (aussi par les réglages du bureau).
    pub fn read() -> Option<String> {
        let text = std::fs::read_to_string(file()).ok()?;
        let value = |key: &str| text.lines().find_map(|l| l.strip_prefix(key)?.trim_start().strip_prefix('='));
        let is = |key: &str, what: &str| value(key).is_some_and(|v| v.trim().eq_ignore_ascii_case(what));
        if is("Hidden", "true") || is("X-GNOME-Autostart-enabled", "false") {
            return None;
        }
        Some(value("Exec")?.trim().to_string())
    }

    pub fn write(command: &str) -> Result<()> {
        let entry = format!(
            "[Desktop Entry]\nType=Application\nName=IA Vocal\nComment=Traduction vocale en temps réel\n\
             Exec={command}\nIcon=ia-vocal\nTerminal=false\n"
        );
        write_atomic(&file(), entry.as_bytes())
    }

    pub fn remove() -> Result<()> {
        match std::fs::remove_file(file()) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }
}

#[cfg(windows)]
mod system {
    use super::*;
    use windows_registry::CURRENT_USER;

    const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const NAME: &str = "IA Vocal";

    pub fn command(program: &str) -> String {
        format!("\"{program}\" {ARG}")
    }

    pub fn read() -> Option<String> {
        CURRENT_USER.open(KEY).ok()?.get_string(NAME).ok()
    }

    pub fn write(command: &str) -> Result<()> {
        Ok(CURRENT_USER.create(KEY)?.set_string(NAME, command)?)
    }

    pub fn remove() -> Result<()> {
        if read().is_some() {
            CURRENT_USER.create(KEY)?.remove_value(NAME)?;
        }
        Ok(())
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::system::command;

    #[test]
    fn paths_are_quoted() {
        assert_eq!(command("/opt/IA Vocal_1.AppImage"), "\"/opt/IA Vocal_1.AppImage\" --minimized");
        assert_eq!(command("/a$b/100%"), "\"/a\\\\$b/100%%\" --minimized");
    }
}
