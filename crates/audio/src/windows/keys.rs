//! Push-to-talk : état d'une touche, même quand IA Vocal n'a pas le focus.

use anyhow::{bail, Result};
use ia_vocal_core::audio::KeyPoller;
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

/// Code virtuel de la touche. Les lettres suivent la disposition du clavier.
fn code(key: &str) -> Result<i32> {
    let k = key.trim().to_lowercase();
    let number = |prefix: &str| k.strip_prefix(prefix).and_then(|n| n.parse::<i32>().ok());
    if let Some(n @ 1..=24) = number("f") {
        return Ok(0x6F + n);
    }
    if let Some(n @ 0..=9) = number("num") {
        return Ok(0x60 + n);
    }
    Ok(match k.as_str() {
        "space" => 0x20,
        "tab" => 0x09,
        "capslock" => 0x14,
        "enter" => 0x0D,
        "ctrl" => 0x11,
        "shift" => 0x10,
        "alt" => 0x12,
        "lctrl" => 0xA2,
        "rctrl" => 0xA3,
        "lshift" => 0xA0,
        "rshift" => 0xA1,
        "lalt" => 0xA4,
        "ralt" => 0xA5,
        "insert" => 0x2D,
        "delete" => 0x2E,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" => 0x21,
        "pagedown" => 0x22,
        "mouse3" => 0x04,
        "mouse4" => 0x05,
        "mouse5" => 0x06,
        "²" => 0xDE,
        "`" => 0xC0,
        _ => match k.as_bytes() {
            [c] if c.is_ascii_alphanumeric() => c.to_ascii_uppercase() as i32,
            _ => bail!("touche push-to-talk inconnue : « {key} »"),
        },
    })
}

pub fn poller(key: &str) -> Result<KeyPoller> {
    let code = code(key)?;
    // SAFETY : simple lecture de l'état du clavier.
    Ok(Box::new(move || unsafe { GetAsyncKeyState(code) } as u16 & 0x8000 != 0))
}
