//! The texts of the section.

use tauri_self_install_protocol::{LinkState, LinkStatus, LinkTarget, MenuEntryState, System};

/// The texts of [`crate::SelfInstallSection`]. Templates may hold `{app}` (the app's display
/// name) and, where it makes sense, `{menu}`, `{program}` or `{link}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Labels {
    /// The app's display name, for `{app}`.
    pub app_name: String,
    /// Heading of the section.
    pub title: String,
    /// The `{menu}` on Linux.
    pub app_menu: String,
    /// The `{menu}` on Windows.
    pub start_menu: String,
    /// Label of the menu row.
    pub menu_entry: String,
    /// There is no entry.
    pub not_installed: String,
    /// The entry starts the app.
    pub installed: String,
    /// The entry starts `{program}`.
    pub other_program: String,
    /// The entry starts an unknown program.
    pub unknown_program: String,
    /// Button that installs the entry.
    pub install: String,
    /// The same button when an entry is there already.
    pub update: String,
    /// Button that removes the entry.
    pub uninstall: String,
    /// The `{link}` for links of a scheme (`{name}`).
    pub scheme: String,
    /// The `{link}` for files of a type (`{name}`).
    pub file_type: String,
    /// The app is not registered for `{link}`.
    pub not_registered: String,
    /// The app can open `{link}`, but is not the default.
    pub registered: String,
    /// The app is the default for `{link}`.
    pub is_default: String,
    /// The app can open `{link}`; the default is unknown.
    pub unknown_default: String,
    /// Button that makes the app the default.
    pub make_default: String,
    /// The same button on Windows, where it opens the settings.
    pub open_settings: String,
    /// Label of the row about Applications (macOS).
    pub applications: String,
    /// The app is not in the Applications folder.
    pub not_in_applications: String,
    /// Button that moves the app there.
    pub move_to_applications: String,
}

impl Labels {
    /// The English texts for the app called `app_name`.
    #[must_use]
    pub fn english(app_name: impl Into<String>) -> Self {
        let text = |text: &str| text.to_owned();
        Labels {
            app_name: app_name.into(),
            title: text("Desktop integration"),
            app_menu: text("app menu"),
            start_menu: text("Start menu"),
            menu_entry: text("Menu entry"),
            not_installed: text("{app} is not in your {menu} yet."),
            installed: text("{app} is in your {menu}."),
            other_program: text("The entry in your {menu} starts {program}, not this {app}."),
            unknown_program: text("The entry in your {menu} does not start this {app}."),
            install: text("Install"),
            update: text("Update"),
            uninstall: text("Uninstall"),
            scheme: text("{name}: links"),
            file_type: text(".{name} files"),
            not_registered: text("{app} is not registered for them."),
            registered: text("{app} can open them, but is not the default."),
            is_default: text("{app} opens them."),
            unknown_default: text("{app} can open them."),
            make_default: text("Set as default"),
            open_settings: text("Open Windows settings\u{2026}"),
            applications: text("Applications folder"),
            not_in_applications: text(
                "{app} is not in your Applications folder. It moves itself there and starts again.",
            ),
            move_to_applications: text("Move to Applications"),
        }
    }

    /// Fills the `{app}` and the other `values` into `template`.
    pub(crate) fn fill(&self, template: &str, values: &[(&str, &str)]) -> String {
        values.iter().fold(
            template.replace("{app}", &self.app_name),
            |text, (key, value)| text.replace(&format!("{{{key}}}"), value),
        )
    }

    /// What the menu row says.
    pub(crate) fn menu_entry_text(&self, system: System, state: &MenuEntryState) -> String {
        let menu = match system {
            System::Windows => &self.start_menu,
            System::Linux | System::MacOs => &self.app_menu,
        };
        let (template, program) = match state {
            MenuEntryState::NotInstalled => (&self.not_installed, ""),
            MenuEntryState::Installed => (&self.installed, ""),
            MenuEntryState::OtherProgram {
                program: Some(program),
            } => (&self.other_program, program.as_str()),
            MenuEntryState::OtherProgram { program: None } => (&self.unknown_program, ""),
        };
        self.fill(template, &[("menu", menu), ("program", program)])
    }

    /// The links or files `target` stands for.
    pub(crate) fn link_name(&self, target: &LinkTarget) -> String {
        match target {
            LinkTarget::Scheme(name) => self.scheme.replace("{name}", name),
            LinkTarget::FileType(name) => self.file_type.replace("{name}", name),
        }
    }

    /// What the row of `link` says.
    pub(crate) fn link_text(&self, link: &LinkState) -> String {
        let template = match link.status {
            LinkStatus::NotRegistered => &self.not_registered,
            LinkStatus::Registered => &self.registered,
            LinkStatus::Default => &self.is_default,
            LinkStatus::Unknown => &self.unknown_default,
        };
        self.fill(template, &[("link", &self.link_name(&link.target))])
    }
}

impl Default for Labels {
    /// The English texts for an app called "The app".
    fn default() -> Self {
        Labels::english("The app")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_name_the_menu_of_the_system_and_the_other_program() {
        let labels = Labels::english("Demo");
        assert_eq!(
            labels.menu_entry_text(System::Windows, &MenuEntryState::Installed),
            "Demo is in your Start menu."
        );
        let other = MenuEntryState::OtherProgram {
            program: Some("/opt/demo".into()),
        };
        let text = labels.menu_entry_text(System::Linux, &other);
        assert!(text.contains("app menu starts /opt/demo"), "{text}");
    }

    #[test]
    fn link_texts_may_name_the_link() {
        let labels = Labels {
            is_default: "{app} opens {link}".into(),
            ..Labels::english("Demo")
        };
        let link = LinkState {
            target: LinkTarget::FileType("eml".into()),
            status: LinkStatus::Default,
        };
        assert_eq!(labels.link_text(&link), "Demo opens .eml files");
    }
}
