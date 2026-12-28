//! What the plugin keeps as Tauri state.

use std::sync::Arc;

use tauri::{AppHandle, Runtime};
use tauri_self_install::SelfInstaller;

/// Quits the app; called when the app moved to Applications and starts from there.
pub(crate) type QuitHook<R> = Arc<dyn Fn(&AppHandle<R>) + Send + Sync>;

/// The installer and how to quit the app.
pub(crate) struct PluginState<R: Runtime> {
    pub(crate) installer: Arc<SelfInstaller>,
    pub(crate) quit: QuitHook<R>,
}
