#[cfg(windows)]
pub mod windows;
#[cfg(windows)]
mod win_settings;
#[cfg(target_os = "linux")]
pub mod x11;
#[cfg(windows)]
pub mod display;
#[cfg(windows)]
pub mod tint;
