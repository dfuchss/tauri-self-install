//! Leptos (csr) bindings for the `tauri-plugin-self-install` plugin, for apps that set
//! `withGlobalTauri` (they reach the backend through `window.__TAURI__`).
//!
//! Place the ready-made [`SelfInstallSection`] (texts from [`Labels`]) in the settings, or build
//! your own UI from [`provide_self_install`] and [`use_self_install`]. A demo page shown in a real
//! window calls [`provide_offline_self_install`] first, so it never reaches the backend.

mod bridge;
mod labels;
pub mod section;
mod state;

pub use labels::Labels;
pub use section::SelfInstallSection;
pub use state::{
    Action, SelfInstall, provide_offline_self_install, provide_self_install, use_self_install,
};
pub use tauri_self_install_protocol::{
    InstallState, LinkState, LinkStatus, LinkTarget, MenuEntryState, System,
};
