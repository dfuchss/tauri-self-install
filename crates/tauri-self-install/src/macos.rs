//! macOS: the links the app opens come from the bundle's `Info.plist`; only the default is set
//! here.

mod bundle;
mod defaults;

use std::path::{Path, PathBuf};

use tauri_self_install_protocol::{InstallState, LinkState, LinkStatus, System};

use self::bundle::BundleInfo;
use crate::app::Link;
use crate::{AppDescription, LogSink};

pub(crate) const SYSTEM: System = System::MacOs;

/// The bundle already names the app.
pub(crate) fn set_app_id(_identifier: &str) {}

/// The bundle the app runs from; `None` for a plain program, and while macOS translocates the
/// bundle: its path is gone once the app quits, so no default may point there.
fn running_bundle() -> Option<PathBuf> {
    let bundle = bundle::bundle_of(&std::env::current_exe().ok()?)?;
    (bundle.is_dir() && !bundle::is_translocated(&bundle)).then_some(bundle)
}

pub(crate) fn state(app: &AppDescription) -> Result<InstallState, String> {
    let mut state = InstallState {
        system: SYSTEM,
        ..InstallState::default()
    };
    if let Some(bundle) = running_bundle() {
        let info = BundleInfo::read(&bundle)?;
        state.links = app
            .links
            .iter()
            .map(|link| link_state(link, &info, &bundle))
            .collect();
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
    let bundle = running_bundle()
        .ok_or_else(|| format!("Move {} to the Applications folder first.", app.name))?;
    if !BundleInfo::read(&bundle)?.opens(&link.target) {
        return Err(format!(
            "The bundle of {} does not declare {:?}.",
            app.name, link.target
        ));
    }
    defaults::make_default(&link.target, &bundle)
}
