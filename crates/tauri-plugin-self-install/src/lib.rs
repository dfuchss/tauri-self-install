//! A Tauri v2 plugin that lets an app without an installer install itself into the desktop, on
//! the user's request (see [`tauri_self_install`]).
//!
//! The plugin takes the identifier and the product name from the Tauri configuration, writes
//! nothing on its own and answers the UI's commands (allowed by the permission
//! `self-install:default`). They take no paths: the web view can only ask for what the app
//! declared in the [`Builder`].
//!
//! ```ignore
//! use tauri_plugin_self_install::{Builder, set_app_id};
//!
//! fn main() {
//!     let context = tauri::generate_context!();
//!     // Before the first window exists.
//!     set_app_id(&context.config().identifier);
//!     let self_install = Builder::new()
//!         .comment("A small mail client")
//!         .categories(["Network", "Email"])
//!         .icon(include_bytes!("../icons/128x128.png"))
//!         .scheme("mailto")
//!         .build();
//!     tauri::Builder::default()
//!         .plugin(self_install)
//!         .run(context)
//!         .expect("run the app");
//! }
//! ```

mod builder;
mod commands;
mod state;

pub use builder::Builder;
pub use tauri_self_install::{
    InstallState, LinkState, LinkStatus, LinkTarget, LogSink, MenuEntryState, System, set_app_id,
};
