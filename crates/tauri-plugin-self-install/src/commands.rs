//! The commands the UI invokes (`plugin:self-install|…`). They work on files, the registry and
//! the session bus, off the main thread.

use std::sync::Arc;

use tauri::{AppHandle, Manager as _, Runtime};
use tauri_self_install::{InstallState, LinkTarget, SelfInstaller};

use crate::state::PluginState;

/// Runs `work` with the app's installer on a thread that may block.
async fn run<R: Runtime, T: Send + 'static>(
    app: &AppHandle<R>,
    work: impl FnOnce(&SelfInstaller) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let installer = Arc::clone(&app.state::<PluginState<R>>().installer);
    tauri::async_runtime::spawn_blocking(move || work(&installer))
        .await
        .map_err(|error| error.to_string())?
}

/// What the running app offers, and what is installed.
#[tauri::command]
pub(crate) async fn get_state<R: Runtime>(app: AppHandle<R>) -> Result<InstallState, String> {
    run(&app, SelfInstaller::state).await
}

/// Installs or updates the menu entry and the links.
#[tauri::command]
pub(crate) async fn install<R: Runtime>(app: AppHandle<R>) -> Result<InstallState, String> {
    run(&app, SelfInstaller::install).await
}

/// Removes the menu entry and the links.
#[tauri::command]
pub(crate) async fn uninstall<R: Runtime>(app: AppHandle<R>) -> Result<InstallState, String> {
    run(&app, SelfInstaller::uninstall).await
}

/// Makes the app the default for `target`, or opens the settings for it.
#[tauri::command]
pub(crate) async fn make_default<R: Runtime>(
    app: AppHandle<R>,
    target: LinkTarget,
) -> Result<InstallState, String> {
    run(&app, move |installer| installer.make_default(&target)).await
}

/// Moves the app bundle to Applications, then quits; the app starts again from there.
#[tauri::command]
pub(crate) async fn move_to_applications<R: Runtime>(app: AppHandle<R>) -> Result<(), String> {
    run(&app, SelfInstaller::move_to_applications).await?;
    let quit = Arc::clone(&app.state::<PluginState<R>>().quit);
    quit(&app);
    Ok(())
}
