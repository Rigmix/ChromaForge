#![deny(unsafe_op_in_unsafe_fn)]
//! Windows-only Wallpaper Engine CLI infrastructure. Not wired to desktop IPC.
//! Domain contracts remain safe Rust; narrow documented Win32 calls live here.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{WindowsSession, WindowsWallpaperHost};
