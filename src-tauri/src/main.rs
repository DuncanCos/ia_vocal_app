// Pas de console sous Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    ia_vocal_lib::run()
}
