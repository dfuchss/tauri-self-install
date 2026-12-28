//! What needs a Linux desktop: the running program, the user's default apps and telling the
//! desktop about changes.

use std::path::Path;
use std::process::{Command, Stdio};

use gio::prelude::{AppInfoExt as _, ToVariant as _};
use tauri_self_install_protocol::{InstallState, LinkState, LinkStatus, System};

use super::files::DataHome;
use super::program::{Program, ProgramEnv};
use crate::app::Link;
use crate::{AppDescription, LogSink};

pub(crate) const SYSTEM: System = System::Linux;

pub(crate) fn set_app_id(identifier: &str) {
    glib::set_prgname(Some(identifier));
}

fn offered_program(app: &AppDescription) -> Result<Option<Program>, String> {
    ProgramEnv::from_process()
        .map(ProgramEnv::offered)
        .map_err(|error| format!("Cannot find the program of {}: {error}", app.name))
}

/// The program to install, or why there is none.
fn program(app: &AppDescription) -> Result<Program, String> {
    offered_program(app)?.ok_or_else(|| {
        format!(
            "{} adds itself to the app menu only as its AppImage or downloaded program.",
            app.name
        )
    })
}

pub(crate) fn state(app: &AppDescription) -> Result<InstallState, String> {
    let mut state = InstallState {
        system: SYSTEM,
        ..InstallState::default()
    };
    if let Some(program) = offered_program(app)? {
        let installed = DataHome::from_env()?.installed(app, &program.file);
        let status = |link: &Link| {
            if !installed.opens(&link.mime_type) {
                LinkStatus::NotRegistered
            } else if is_default(app, &link.mime_type) {
                LinkStatus::Default
            } else {
                LinkStatus::Registered
            }
        };
        let links = app.links.iter().map(|link| LinkState {
            target: link.target.clone(),
            status: status(link),
        });
        state.links = links.collect();
        state.menu_entry = Some(installed.state);
    }
    Ok(state)
}

pub(crate) fn install(app: &AppDescription, log: &LogSink) -> Result<(), String> {
    let (home, program) = (DataHome::from_env()?, program(app)?);
    home.install(app, &program)?;
    log(&format!(
        "menu entry installed for {}",
        program.file.display()
    ));
    announce(&home, log);
    Ok(())
}

pub(crate) fn uninstall(app: &AppDescription, log: &LogSink) -> Result<(), String> {
    program(app)?;
    let home = DataHome::from_env()?;
    home.uninstall(app)?;
    log("menu entry removed");
    announce(&home, log);
    Ok(())
}

/// Whether the installed entry is the user's default for `mime_type`.
fn is_default(app: &AppDescription, mime_type: &str) -> bool {
    gio::AppInfo::default_for_type(mime_type, false)
        .and_then(|default| default.id())
        .is_some_and(|id| id == format!("{}.desktop", app.identifier))
}

/// Writes the user's choice to `mimeapps.list`, as `xdg-mime default` does.
pub(crate) fn make_default(app: &AppDescription, link: &Link) -> Result<(), String> {
    let (home, program) = (DataHome::from_env()?, program(app)?);
    if !home.installed(app, &program.file).opens(&link.mime_type) {
        return Err(format!("Add {} to your app menu first.", app.name));
    }
    set_default(&home.entry(app), &link.mime_type)
}

fn set_default(entry: &Path, mime_type: &str) -> Result<(), String> {
    gio_unix::DesktopAppInfo::from_filename(entry)
        .ok_or_else(|| format!("The desktop does not accept {}", entry.display()))?
        .set_as_default_for_type(mime_type)
        .map_err(|error| format!("Cannot set the default app: {error}"))
}

pub(crate) fn move_to_applications(app: &AppDescription, _log: &LogSink) -> Result<(), String> {
    Err(format!("{} moves itself on macOS only.", app.name))
}

/// Lets the desktop notice the changed files; the installation is complete without it.
fn announce(home: &DataHome, log: &LogSink) {
    if let Err(error) = update_link_cache(&home.applications()) {
        log(&format!(
            "cannot update the cache of link handlers: {error}"
        ));
    }
    if let Err(error) = emit_icon_changed() {
        log(&format!("cannot announce the changed icons: {error}"));
    }
}

/// Refreshes `mimeinfo.cache`, from which GTK desktops list the apps for a link.
fn update_link_cache(applications: &Path) -> std::io::Result<()> {
    let status = Command::new("update-desktop-database")
        .arg(applications)
        // An AppImage's own libraries are not for the system's programs.
        .env_remove("LD_LIBRARY_PATH")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    if status.success() {
        return Ok(());
    }
    Err(std::io::Error::other(status.to_string()))
}

/// Tells KDE Plasma and `KWin` that icons came or went: they read the icon folders once and miss
/// a size folder created later. GTK desktops notice by themselves.
fn emit_icon_changed() -> Result<(), glib::Error> {
    let connection = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>)?;
    connection.emit_signal(
        None,
        "/KIconLoader",
        "org.kde.KIconLoader",
        "iconChanged",
        // The icon group; every group reloads.
        Some(&(0_i32,).to_variant()),
    )?;
    connection.flush_sync(None::<&gio::Cancellable>)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::demo;

    /// Set for the child process of [`the_default_is_the_users_choice`].
    const CHILD: &str = "TAURI_SELF_INSTALL_TEST_CHILD";

    /// GIO reads its folders from the environment once, so a child process with temporary ones
    /// does the work and the user's own choices stay untouched.
    #[test]
    fn the_default_is_the_users_choice() {
        if std::env::var_os(CHILD).is_some() {
            choose_the_default();
            return;
        }
        let root = tempfile::tempdir().unwrap();
        let test = "linux::system::tests::the_default_is_the_users_choice";
        let status = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", test])
            .env(CHILD, "1")
            .env("HOME", root.path())
            .env("XDG_DATA_HOME", root.path().join("data"))
            .env("XDG_CONFIG_HOME", root.path().join("config"))
            .env("XDG_CACHE_HOME", root.path().join("cache"))
            .status()
            .unwrap();
        assert!(status.success());
        let choices = std::fs::read_to_string(root.path().join("config/mimeapps.list")).unwrap();
        assert!(choices.contains("x-scheme-handler/mailto=org.example.demo.desktop"));
        assert!(!choices.contains("message/rfc822"));
    }

    fn choose_the_default() {
        let app = demo();
        let home = DataHome::from_env().unwrap();
        // GIO accepts only an entry whose program exists.
        let program = Program {
            file: "/bin/sh".into(),
            mount: None,
        };
        home.install(&app, &program).unwrap();
        set_default(&home.entry(&app), "x-scheme-handler/mailto").unwrap();
        assert!(is_default(&app, "x-scheme-handler/mailto"));
        assert!(!is_default(&app, "message/rfc822"));
    }
}
