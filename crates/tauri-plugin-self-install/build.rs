//! Generates the permissions of the plugin's commands.

/// The commands of the plugin, as in `src/commands.rs`.
const COMMANDS: &[&str] = &["get_state", "install", "uninstall", "make_default"];

fn main() {
    tauri_plugin::Builder::new(COMMANDS).build();
}
