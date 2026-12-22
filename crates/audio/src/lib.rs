//! Audio par système. Chaque module fournit un `Backend` du cœur.

mod capture;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(windows)]
pub mod windows;

use std::sync::Arc;

use ia_vocal_core::audio::Backend;

/// Audio du système courant.
pub fn system() -> Arc<dyn Backend> {
    #[cfg(target_os = "linux")]
    return Arc::new(linux::Linux::default());
    #[cfg(windows)]
    return Arc::new(windows::Windows);
}
