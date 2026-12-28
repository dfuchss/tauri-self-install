//! Windows: a Start menu shortcut and the registration as a program for links and files, all
//! for the current user. Windows lets only the user choose a default, in its settings.

mod com;
mod defaults;
mod registration;
mod shortcut;
mod start_menu;

use std::path::PathBuf;

use tauri_self_install_protocol::{InstallState, LinkState, LinkStatus, System};
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows::core::HSTRING;

use self::registration::Registration;
use self::start_menu::StartMenu;
use crate::app::Link;
use crate::{AppDescription, LogSink};

pub(crate) const SYSTEM: System = System::Windows;

pub(crate) fn set_app_id(identifier: &str) {
    // SAFETY: the identifier is valid, null-terminated UTF-16 for the duration of the call.
    #[expect(unsafe_code, reason = "a system function")]
    let result = unsafe { SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(identifier)) };
    // Without it the taskbar only groups the windows by the executable.
    let _ = result;
}

fn executable(app: &AppDescription) -> Result<PathBuf, String> {
    std::env::current_exe()
        .map_err(|error| format!("Cannot find the program of {}: {error}", app.name))
}

pub(crate) fn state(app: &AppDescription) -> Result<InstallState, String> {
    let executable = executable(app)?;
    let registration = Registration::of_user(app);
    let links = app.links.iter().map(|link| LinkState {
        target: link.target.clone(),
        status: if registration.is_registered(&link.target, &executable) {
            defaults::status(&link.target, &registration.program_id(&link.target))
        } else {
            LinkStatus::NotRegistered
        },
    });
    Ok(InstallState {
        system: SYSTEM,
        menu_entry: Some(StartMenu::of_user()?.state(app, &executable)?),
        links: links.collect(),
        can_move_to_applications: false,
    })
}

pub(crate) fn install(app: &AppDescription, log: &LogSink) -> Result<(), String> {
    let executable = executable(app)?;
    Registration::of_user(app).write(&executable)?;
    defaults::announce_changed_links();
    StartMenu::of_user()?.install(app, &executable)?;
    log(&format!(
        "Start menu shortcut and links installed for {}",
        executable.display()
    ));
    Ok(())
}

pub(crate) fn uninstall(app: &AppDescription, log: &LogSink) -> Result<(), String> {
    StartMenu::of_user()?.uninstall(app)?;
    Registration::of_user(app).remove()?;
    defaults::announce_changed_links();
    log("Start menu shortcut and links removed");
    Ok(())
}

pub(crate) fn make_default(app: &AppDescription, link: &Link) -> Result<(), String> {
    if !Registration::of_user(app).is_registered(&link.target, &executable(app)?) {
        return Err(format!("Add {} to your Start menu first.", app.name));
    }
    defaults::open_settings(&app.name)
}

pub(crate) fn move_to_applications(app: &AppDescription, _log: &LogSink) -> Result<(), String> {
    Err(format!("{} moves itself on macOS only.", app.name))
}
