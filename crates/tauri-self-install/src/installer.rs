//! The public face of the installer: the same few actions on every platform.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tauri_self_install_protocol::{InstallState, LinkTarget};

use crate::platform;
use crate::{AppDescription, fs};

/// Receives a line for the app's log.
pub type LogSink = Arc<dyn Fn(&str) + Send + Sync>;

/// Installs the running app into the desktop, on request.
///
/// A debug build and a program in a Cargo target folder offer nothing: their state is empty
/// and every action fails. The methods block; errors are messages for the user.
pub struct SelfInstaller {
    app: AppDescription,
    log: LogSink,
    development_build: bool,
    /// Held while files or the registry change.
    changing: Mutex<()>,
}

impl SelfInstaller {
    /// The installer of `app`; `development_build` is usually `cfg!(debug_assertions)`.
    ///
    /// # Errors
    ///
    /// If a value of `app` cannot go into file names, registry keys or the desktop entry.
    pub fn new(app: AppDescription, development_build: bool, log: LogSink) -> Result<Self, String> {
        app.check()?;
        Ok(SelfInstaller {
            app,
            log,
            development_build,
            changing: Mutex::new(()),
        })
    }

    /// What the running app offers, and what is installed.
    ///
    /// # Errors
    ///
    /// If the system's folders or registry cannot be read.
    pub fn state(&self) -> Result<InstallState, String> {
        if self.is_development_build()? {
            return Ok(InstallState {
                system: platform::SYSTEM,
                ..InstallState::default()
            });
        }
        platform::state(&self.app)
    }

    /// Adds the app to the app menu and registers its links, or updates both.
    ///
    /// # Errors
    ///
    /// If the app offers no menu entry here or writing fails.
    pub fn install(&self) -> Result<InstallState, String> {
        let _changing = self.begin_change()?;
        platform::install(&self.app, &self.log)?;
        platform::state(&self.app)
    }

    /// Removes what [`install`](Self::install) wrote.
    ///
    /// # Errors
    ///
    /// If the app offers no menu entry here or removing fails.
    pub fn uninstall(&self) -> Result<InstallState, String> {
        let _changing = self.begin_change()?;
        platform::uninstall(&self.app, &self.log)?;
        platform::state(&self.app)
    }

    /// Makes the app the user's default for `target`, which the app must have declared. macOS
    /// may ask the user first; on Windows this only opens the settings for the app.
    ///
    /// # Errors
    ///
    /// If the app is not registered for `target` or the system refuses.
    pub fn make_default(&self, target: &LinkTarget) -> Result<InstallState, String> {
        // Not a change of our own files, and macOS may wait for the user: nothing is locked.
        self.refuse_development_build()?;
        platform::make_default(&self.app, self.app.link(target)?)?;
        platform::state(&self.app)
    }

    /// Moves the app bundle to the Applications folder (macOS) and arranges that it starts
    /// from there as soon as this process ends: the caller has to quit the app now.
    ///
    /// # Errors
    ///
    /// If there is nothing to move or the move failed; the app then keeps running, and a
    /// complete bundle is still there.
    pub fn move_to_applications(&self) -> Result<(), String> {
        let _changing = self.begin_change()?;
        platform::move_to_applications(&self.app, &self.log)
    }

    fn begin_change(&self) -> Result<MutexGuard<'_, ()>, String> {
        self.refuse_development_build()?;
        Ok(self.changing.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn refuse_development_build(&self) -> Result<(), String> {
        if self.is_development_build()? {
            return Err(format!(
                "This is a development build of {}, which does not install itself.",
                self.app.name
            ));
        }
        Ok(())
    }

    fn is_development_build(&self) -> Result<bool, String> {
        if self.development_build {
            return Ok(true);
        }
        let executable = std::env::current_exe()
            .map_err(|error| format!("Cannot find the program of {}: {error}", self.app.name))?;
        Ok(fs::in_cargo_target(&executable))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::demo;

    /// No action of a development build may reach the real desktop.
    #[test]
    fn a_development_build_offers_nothing() {
        let installer = SelfInstaller::new(demo(), true, Arc::new(|_| {})).unwrap();
        assert!(!installer.state().unwrap().offers_anything());
        assert!(installer.install().is_err());
        assert!(installer.uninstall().is_err());
        assert!(installer.move_to_applications().is_err());
        let mailto = LinkTarget::Scheme("mailto".into());
        assert!(installer.make_default(&mailto).is_err());
    }

    #[test]
    fn an_invalid_description_is_refused() {
        let app = AppDescription::new("../demo", "Demo");
        assert!(SelfInstaller::new(app, true, Arc::new(|_| {})).is_err());
    }
}
