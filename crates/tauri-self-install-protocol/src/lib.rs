//! The contract of the self-installer with the app's UI. Only serde types and names, so it
//! compiles to native targets and to wasm32 alike.
//!
//! With the Tauri plugin `self-install` (see [`PLUGIN_NAME`]) the UI invokes:
//!
//! - [`INVOKE_GET_STATE`]: what the running app offers here, and what is installed.
//! - [`INVOKE_INSTALL`] and [`INVOKE_UNINSTALL`]: the app menu entry and the links.
//! - [`INVOKE_MAKE_DEFAULT`] with the argument `{ target: LinkTarget }`.
//! - [`INVOKE_MOVE_TO_APPLICATIONS`]: macOS only; the app quits and starts again.
//!
//! All but the last answer the new [`InstallState`]; a failure is a message for the user.

use serde::{Deserialize, Serialize};

/// Name of the Tauri plugin; its commands are invoked as `plugin:<name>|<command>`.
pub const PLUGIN_NAME: &str = "self-install";
/// Returns the [`InstallState`].
pub const INVOKE_GET_STATE: &str = "plugin:self-install|get_state";
/// Installs or updates the menu entry and the links; returns the new [`InstallState`].
pub const INVOKE_INSTALL: &str = "plugin:self-install|install";
/// Removes what [`INVOKE_INSTALL`] wrote; returns the new [`InstallState`].
pub const INVOKE_UNINSTALL: &str = "plugin:self-install|uninstall";
/// Makes the app the default for a [`LinkTarget`]; returns the new [`InstallState`].
pub const INVOKE_MAKE_DEFAULT: &str = "plugin:self-install|make_default";
/// Moves the app bundle to the Applications folder and starts the app from there.
pub const INVOKE_MOVE_TO_APPLICATIONS: &str = "plugin:self-install|move_to_applications";

/// The operating system the backend runs on; a UI words its texts after it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum System {
    /// Linux: a desktop entry.
    #[default]
    Linux,
    /// macOS: no menu entry; the app can move to Applications.
    MacOs,
    /// Windows: a Start menu shortcut; defaults are chosen in the Windows settings.
    Windows,
}

/// Everything a UI shows. What the running app does not offer is `None`, empty or `false`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallState {
    /// The operating system.
    pub system: System,
    /// The app menu entry; `None` where the app offers none.
    pub menu_entry: Option<MenuEntryState>,
    /// The declared link schemes and file types; empty where the app offers none.
    pub links: Vec<LinkState>,
    /// The app bundle lies outside the Applications folders and can be moved there.
    pub can_move_to_applications: bool,
}

impl InstallState {
    /// Whether there is anything to show.
    #[must_use]
    pub fn offers_anything(&self) -> bool {
        self.menu_entry.is_some() || !self.links.is_empty() || self.can_move_to_applications
    }

    /// Whether installing would change something: there is no entry yet, it starts another
    /// program, or a link the app declares is missing.
    #[must_use]
    pub fn needs_install(&self) -> bool {
        self.menu_entry.as_ref().is_some_and(|entry| {
            *entry != MenuEntryState::Installed
                || self
                    .links
                    .iter()
                    .any(|link| link.status == LinkStatus::NotRegistered)
        })
    }
}

/// Whether the app menu entry is installed, and for which program.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MenuEntryState {
    /// There is no entry.
    NotInstalled,
    /// The entry starts the running program.
    Installed,
    /// The entry starts another program, e.g. a copy of the app that was moved or replaced.
    OtherProgram {
        /// Its path; `None` when the entry does not tell.
        program: Option<String>,
    },
}

/// A link scheme or file type the app declares.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "name", rename_all = "snake_case")]
pub enum LinkTarget {
    /// A link scheme without the colon, such as `mailto`.
    Scheme(String),
    /// A file extension without the dot, such as `eml`.
    FileType(String),
}

/// A [`LinkTarget`] and how far the app opens it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkState {
    /// The scheme or file type.
    pub target: LinkTarget,
    /// Whether the app opens it.
    pub status: LinkStatus,
}

/// Whether the app opens a [`LinkTarget`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkStatus {
    /// The system does not know that the running program can open it.
    NotRegistered,
    /// The app is one of the programs to choose from.
    Registered,
    /// The app is the user's default.
    Default,
    /// The app is registered, but the system does not tell the default.
    Unknown,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(menu_entry: Option<MenuEntryState>, status: LinkStatus) -> InstallState {
        InstallState {
            menu_entry,
            links: vec![LinkState {
                target: LinkTarget::Scheme("mailto".into()),
                status,
            }],
            ..InstallState::default()
        }
    }

    #[test]
    fn commands_belong_to_the_plugin() {
        for command in [
            INVOKE_GET_STATE,
            INVOKE_INSTALL,
            INVOKE_UNINSTALL,
            INVOKE_MAKE_DEFAULT,
            INVOKE_MOVE_TO_APPLICATIONS,
        ] {
            assert!(command.starts_with(&format!("plugin:{PLUGIN_NAME}|")));
        }
    }

    #[test]
    fn the_state_keeps_its_field_names() {
        let state = state(
            Some(MenuEntryState::OtherProgram {
                program: Some("/opt/demo".into()),
            }),
            LinkStatus::NotRegistered,
        );
        let json = serde_json::to_string(&state).unwrap();
        assert_eq!(
            json,
            r#"{"system":"linux","menu_entry":{"type":"other_program","program":"/opt/demo"},"links":[{"target":{"type":"scheme","name":"mailto"},"status":"not_registered"}],"can_move_to_applications":false}"#
        );
        assert_eq!(serde_json::from_str::<InstallState>(&json).unwrap(), state);
    }

    #[test]
    fn an_entry_without_a_declared_link_needs_an_update() {
        let installed = Some(MenuEntryState::Installed);
        assert!(state(installed.clone(), LinkStatus::NotRegistered).needs_install());
        assert!(!state(installed, LinkStatus::Unknown).needs_install());
        assert!(state(Some(MenuEntryState::NotInstalled), LinkStatus::Default).needs_install());
        // Without a menu entry (macOS) there is nothing to install.
        assert!(!state(None, LinkStatus::NotRegistered).needs_install());
    }

    #[test]
    fn a_development_build_offers_nothing() {
        assert!(!InstallState::default().offers_anything());
        assert!(state(None, LinkStatus::Registered).offers_anything());
    }
}
