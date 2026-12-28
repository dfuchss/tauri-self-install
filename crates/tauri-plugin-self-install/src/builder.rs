//! Configures and builds the plugin.

use std::sync::Arc;

use tauri::plugin::TauriPlugin;
use tauri::{AppHandle, Manager as _, Runtime, generate_handler};
use tauri_self_install::{AppDescription, LogSink, SelfInstaller};

use crate::commands;
use crate::state::{PluginState, QuitHook};

/// Adds what the app declares to its description.
type Describe = Box<dyn FnOnce(AppDescription) -> AppDescription + Send>;

/// Configures the plugin; [`Builder::build`] makes it. The identifier and, without
/// [`Builder::name`], the product name come from the Tauri configuration.
pub struct Builder<R: Runtime> {
    name: Option<String>,
    describe: Describe,
    log: LogSink,
    quit: QuitHook<R>,
}

impl<R: Runtime> Default for Builder<R> {
    fn default() -> Self {
        Self::new()
    }
}

impl<R: Runtime> Builder<R> {
    /// An app that opens no links, without a log, that quits with `app.exit(0)`.
    #[must_use]
    pub fn new() -> Self {
        Builder {
            name: None,
            describe: Box::new(|app| app),
            log: Arc::new(|_line| {}),
            quit: Arc::new(|app| app.exit(0)),
        }
    }

    fn describe(
        mut self,
        add: impl FnOnce(AppDescription) -> AppDescription + Send + 'static,
    ) -> Self {
        let describe = self.describe;
        self.describe = Box::new(move |app| add(describe(app)));
        self
    }

    /// The name in menus, settings and messages, if it is not the product name: a Linux
    /// configuration often has a lowercase one for the file name of the `AppImage`. On macOS
    /// the app moves to `<name>.app`.
    #[must_use]
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// One sentence about the app: the tooltip in the app menu on Linux, the description in
    /// the default apps on Windows.
    #[must_use]
    pub fn comment(self, comment: impl Into<String>) -> Self {
        let comment = comment.into();
        self.describe(|app| app.comment(comment))
    }

    /// The [app menu categories] on Linux, such as `Network` and `Email`.
    ///
    /// [app menu categories]: https://specifications.freedesktop.org/menu-spec/latest/category-registry.html
    #[must_use]
    pub fn categories<C: Into<String>>(self, categories: impl IntoIterator<Item = C>) -> Self {
        let categories: Vec<String> = categories.into_iter().map(Into::into).collect();
        self.describe(|app| app.categories(categories))
    }

    /// Another key of the Linux desktop entry, such as `GenericName` or `Name[de]`.
    #[must_use]
    pub fn entry_key(self, key: impl Into<String>, value: impl Into<String>) -> Self {
        let (key, value) = (key.into(), value.into());
        self.describe(|app| app.entry_key(key, value))
    }

    /// A square PNG for the app menu on Linux, one call per size; the size is read from the
    /// file. An `AppImage` that brings icons uses its own instead.
    #[must_use]
    pub fn icon(self, png: &'static [u8]) -> Self {
        self.describe(|app| app.icon(png))
    }

    /// The app opens links of `scheme`, such as `mailto`. Declare it for
    /// `tauri-plugin-deep-link` in `tauri.conf.json` too, which hands the links to the app.
    #[must_use]
    pub fn scheme(self, scheme: impl Into<String>) -> Self {
        let scheme = scheme.into();
        self.describe(move |app| app.scheme(&scheme))
    }

    /// The app opens files with `extension` (without the dot), which have `mime_type`. Declare
    /// it in `bundle.fileAssociations` of `tauri.conf.json` too, for macOS.
    #[must_use]
    pub fn file_type(self, extension: impl Into<String>, mime_type: impl Into<String>) -> Self {
        let (extension, mime_type) = (extension.into(), mime_type.into());
        self.describe(move |app| app.file_type(&extension, &mime_type))
    }

    /// Receives the log lines; default: discarded.
    #[must_use]
    pub fn log(mut self, log: LogSink) -> Self {
        self.log = log;
        self
    }

    /// Quits the app after it moved to Applications (macOS); it has to end the app within a
    /// minute, or it does not start again by itself. Called on a background thread. Default:
    /// `app.exit(0)`. Use it to run the app's own shutdown first.
    #[must_use]
    pub fn on_quit(mut self, quit: impl Fn(&AppHandle<R>) + Send + Sync + 'static) -> Self {
        self.quit = Arc::new(quit);
        self
    }

    /// The plugin, to register with `tauri::Builder::plugin`. The app fails to start if a value
    /// is not valid (such as a scheme with a space), as that is a mistake in the app.
    #[must_use]
    pub fn build(self) -> TauriPlugin<R> {
        tauri::plugin::Builder::new(tauri_self_install_protocol::PLUGIN_NAME)
            .invoke_handler(generate_handler![
                commands::get_state,
                commands::install,
                commands::uninstall,
                commands::make_default,
                commands::move_to_applications,
            ])
            .setup(move |app, _api| {
                let config = app.config();
                let name = self
                    .name
                    .or_else(|| config.product_name.clone())
                    .unwrap_or_else(|| app.package_info().name.clone());
                let description = AppDescription::new(&config.identifier, name);
                let installer = SelfInstaller::new(
                    (self.describe)(description),
                    cfg!(debug_assertions),
                    self.log,
                )?;
                app.manage(PluginState {
                    installer: Arc::new(installer),
                    quit: self.quit,
                });
                Ok(())
            })
            .build()
    }
}
