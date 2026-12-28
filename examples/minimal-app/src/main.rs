//! The smallest Tauri v2 app that installs itself into the desktop on request.
//!
//! A debug build and a build in a Cargo target folder offer nothing. To try it, make a release
//! build and copy the program or the bundle to another folder.

use std::sync::Arc;

use tauri_plugin_self_install::{Builder, set_app_id};

fn main() {
    let context = tauri::generate_context!();
    // Before the first window exists.
    set_app_id(&context.config().identifier);
    let self_install = Builder::new()
        .comment("Shows how an app installs itself")
        .categories(["Development"])
        .icon(include_bytes!("../icons/icon.png"))
        .scheme("minimal-app")
        .log(Arc::new(|line| {
            use std::io::Write as _;
            let _ = writeln!(std::io::stderr(), "self-install: {line}");
        }))
        .build();
    tauri::Builder::default()
        .plugin(self_install)
        .run(context)
        .expect("run the app");
}
