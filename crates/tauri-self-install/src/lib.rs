//! Lets an app that ships as a bare executable, an `AppImage` or an `.app` install itself into
//! the desktop when the user asks for it, and undo that. Nothing is ever written on its own.
//!
//! - Linux: a desktop entry with its icons, which also names the links the app opens.
//! - Windows: a Start menu shortcut and the registration as a program for links, for the
//!   current user only.
//! - macOS: the move to the Applications folder; the links come from the bundle's `Info.plist`.
//!
//! Describe the app with [`AppDescription`], call [`set_app_id`] before the first window
//! exists, and let a [`SelfInstaller`] do the rest. Its methods work on files and may wait for
//! the system, so call them off the main thread. Tauri apps use the crate
//! `tauri-plugin-self-install`, which does all of that.

mod app;
mod fs;
mod installer;
mod validate;

#[cfg(any(target_os = "linux", all(test, unix)))]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(windows)]
use self::windows as platform;
#[cfg(target_os = "linux")]
use linux::system as platform;
#[cfg(target_os = "macos")]
use macos as platform;

pub use app::AppDescription;
pub use installer::{LogSink, SelfInstaller};
pub use tauri_self_install_protocol::{
    InstallState, LinkState, LinkStatus, LinkTarget, MenuEntryState, System,
};

/// Names the process after the app's `identifier`, so the desktop matches its windows to the
/// menu entry; call it before the first window exists. On Linux it sets the program name, from
/// which GTK takes the app id (Wayland) and window class (X11); on Windows the
/// `AppUserModelID`. It does nothing on macOS, where the bundle says it.
pub fn set_app_id(identifier: &str) {
    platform::set_app_id(identifier);
}
