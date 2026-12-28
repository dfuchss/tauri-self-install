//! macOS: the app moves its bundle to an Applications folder and starts from there. The links
//! it opens come from the bundle's `Info.plist`; only the default is set here.

mod applications;
mod bundle;
mod copy;
mod defaults;
mod processes;
mod quarantine;
mod relocate;
mod translocation;

use std::path::{Path, PathBuf};

use tauri_self_install_protocol::{InstallState, LinkState, LinkStatus, System};

use self::applications::Applications;
use self::bundle::BundleInfo;
use self::relocate::Relocation;
use crate::app::Link;
use crate::{AppDescription, LogSink, fs};

pub(crate) const SYSTEM: System = System::MacOs;

/// The bundle already names the app.
pub(crate) fn set_app_id(_identifier: &str) {}

/// The bundle the app runs from.
struct RunningBundle {
    /// The running bundle: a read-only view of the original while macOS translocates it.
    path: PathBuf,
    /// Where the user has it; `None` if macOS does not tell.
    original: Option<PathBuf>,
}

impl RunningBundle {
    /// `None` for a plain program, a build in a Cargo target folder and a bundle that is gone.
    fn find() -> Option<RunningBundle> {
        let path = bundle::bundle_of(&std::env::current_exe().ok()?)?;
        let original = if translocation::is_translocated(&path) {
            translocation::original_path(&path)
        } else {
            Some(path.clone())
        };
        let from_source = original.as_deref().is_some_and(fs::in_cargo_target);
        (path.is_dir() && !from_source).then_some(RunningBundle { path, original })
    }

    fn is_translocated(&self) -> bool {
        self.original.as_ref() != Some(&self.path)
    }

    /// Whether the user has the bundle outside the Applications folders.
    fn can_move(&self, applications: &Applications) -> bool {
        self.original
            .as_deref()
            .is_none_or(|original| !applications.contain(original))
    }
}

pub(crate) fn state(app: &AppDescription) -> Result<InstallState, String> {
    let mut state = InstallState {
        system: SYSTEM,
        ..InstallState::default()
    };
    if let Some(running) = RunningBundle::find() {
        state.can_move_to_applications = running.can_move(&Applications::of_user()?);
        // The path of a translocated bundle is gone after it quits: no default points there.
        if !running.is_translocated() {
            let info = BundleInfo::read(&running.path)?;
            state.links = app
                .links
                .iter()
                .map(|link| link_state(link, &info, &running.path))
                .collect();
        }
    }
    Ok(state)
}

fn link_state(link: &Link, info: &BundleInfo, bundle: &Path) -> LinkState {
    let status = if info.opens(&link.target) {
        defaults::status(&link.target, bundle)
    } else {
        LinkStatus::NotRegistered
    };
    LinkState {
        target: link.target.clone(),
        status,
    }
}

pub(crate) fn install(app: &AppDescription, _log: &LogSink) -> Result<(), String> {
    Err(no_menu_entry(app))
}

pub(crate) fn uninstall(app: &AppDescription, _log: &LogSink) -> Result<(), String> {
    Err(no_menu_entry(app))
}

fn no_menu_entry(app: &AppDescription) -> String {
    format!("{} needs no menu entry on macOS.", app.name)
}

pub(crate) fn make_default(app: &AppDescription, link: &Link) -> Result<(), String> {
    let running = RunningBundle::find()
        .filter(|running| !running.is_translocated())
        .ok_or_else(|| format!("Move {} to the Applications folder first.", app.name))?;
    if !BundleInfo::read(&running.path)?.opens(&link.target) {
        return Err(format!(
            "The bundle of {} does not declare {:?}.",
            app.name, link.target
        ));
    }
    defaults::make_default(&link.target, &running.path)
}

pub(crate) fn move_to_applications(app: &AppDescription, log: &LogSink) -> Result<(), String> {
    let applications = Applications::of_user()?;
    let running = RunningBundle::find()
        .filter(|running| running.can_move(&applications))
        .ok_or_else(|| format!("{} has no bundle to move to Applications.", app.name))?;
    let installed = Relocation {
        app,
        bundle: &running.path,
        original: running.original.as_deref(),
        log,
    }
    .run(&applications)?;
    processes::open_after_exit(&installed).map_err(|error| {
        format!(
            "{} is in {} now, but cannot start again by itself ({error}). Quit it and open it from there.",
            app.name,
            installed.display()
        )
    })
}
