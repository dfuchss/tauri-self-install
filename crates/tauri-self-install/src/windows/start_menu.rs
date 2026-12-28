//! The app's shortcut `<Product name>.lnk` in the user's Start menu.

use std::path::{Path, PathBuf};

use tauri_self_install_protocol::MenuEntryState;
use windows::Win32::UI::Shell::{FOLDERID_Programs, KF_FLAG_DEFAULT, SHGetKnownFolderPath};

use super::com::take_string;
use super::shortcut::{shortcut_target, write_shortcut};
use crate::AppDescription;
use crate::fs::{remove_file, same_file};

/// The folder the shortcut goes to.
pub(crate) struct StartMenu {
    programs: PathBuf,
}

impl StartMenu {
    /// The programs folder of the user's Start menu.
    pub(crate) fn of_user() -> Result<StartMenu, String> {
        // SAFETY: the folder id is a static, and the returned string belongs to the caller.
        #[expect(unsafe_code, reason = "a system function")]
        let programs = unsafe {
            SHGetKnownFolderPath(&FOLDERID_Programs, KF_FLAG_DEFAULT, None)
                .map(|path| take_string(path))
        };
        programs
            .map(|programs| StartMenu {
                programs: programs.into(),
            })
            .map_err(|error| format!("Cannot find your Start menu: {error}"))
    }

    fn shortcut(&self, app: &AppDescription) -> PathBuf {
        self.programs.join(format!("{}.lnk", app.name))
    }

    /// Whether the shortcut exists and starts `executable`. Windows keeps the long form of a
    /// target, while the executable may come as a short (8.3) path or in other letter case.
    pub(crate) fn state(
        &self,
        app: &AppDescription,
        executable: &Path,
    ) -> Result<MenuEntryState, String> {
        let link = self.shortcut(app);
        if !link.exists() {
            return Ok(MenuEntryState::NotInstalled);
        }
        let target = shortcut_target(&link)
            .map_err(|error| format!("Cannot read {}: {error}", link.display()))?;
        Ok(match target {
            Some(target) if same_file(&target, executable) => MenuEntryState::Installed,
            target => MenuEntryState::OtherProgram {
                program: target.map(|target| target.display().to_string()),
            },
        })
    }

    /// Writes or rewrites the shortcut that starts `executable` under the app's identifier.
    pub(crate) fn install(&self, app: &AppDescription, executable: &Path) -> Result<(), String> {
        let link = self.shortcut(app);
        std::fs::create_dir_all(&self.programs)
            .map_err(|error| format!("Cannot create {}: {error}", self.programs.display()))?;
        write_shortcut(&link, executable, &app.identifier)
            .map_err(|error| format!("Cannot write {}: {error}", link.display()))
    }

    /// Removes the shortcut, if there is one.
    pub(crate) fn uninstall(&self, app: &AppDescription) -> Result<(), String> {
        remove_file(&self.shortcut(app))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::demo;
    use crate::windows::shortcut::tests::shortcut_app_id;

    /// A Start menu below `root` and an executable there.
    fn menu_and_executable(root: &Path, name: &str) -> (StartMenu, PathBuf) {
        let executable = root.join("My Programs").join(name);
        std::fs::create_dir_all(executable.parent().unwrap()).unwrap();
        std::fs::write(&executable, "exe").unwrap();
        let programs = root.join("Start Menu");
        (StartMenu { programs }, executable)
    }

    #[test]
    fn install_points_the_shortcut_at_the_executable() {
        let root = tempfile::tempdir().unwrap();
        let (menu, executable) = menu_and_executable(root.path(), "Demo.exe");
        let state = || menu.state(&demo(), &executable).unwrap();
        assert_eq!(state(), MenuEntryState::NotInstalled);
        menu.install(&demo(), &executable).unwrap();
        assert_eq!(state(), MenuEntryState::Installed);
        let link = root.path().join("Start Menu").join("Demo Mail.lnk");
        assert_eq!(shortcut_app_id(&link).as_deref(), Some("org.example.demo"));
    }

    #[test]
    fn a_moved_executable_is_another_program_until_installed_again() {
        let root = tempfile::tempdir().unwrap();
        let (menu, executable) = menu_and_executable(root.path(), "Demo.exe");
        menu.install(&demo(), &executable).unwrap();
        let (_, moved) = menu_and_executable(root.path(), "Moved.exe");
        match menu.state(&demo(), &moved).unwrap() {
            MenuEntryState::OtherProgram {
                program: Some(program),
            } => assert!(same_file(Path::new(&program), &executable), "{program}"),
            other => panic!("expected another program, got {other:?}"),
        }
        menu.install(&demo(), &moved).unwrap();
        let state = menu.state(&demo(), &moved).unwrap();
        assert_eq!(state, MenuEntryState::Installed);
    }

    #[test]
    fn uninstall_removes_only_the_shortcut() {
        let root = tempfile::tempdir().unwrap();
        let (menu, executable) = menu_and_executable(root.path(), "Demo.exe");
        menu.install(&demo(), &executable).unwrap();
        let other = menu.programs.join("Other.lnk");
        std::fs::write(&other, "theirs").unwrap();
        menu.uninstall(&demo()).unwrap();
        let state = menu.state(&demo(), &executable).unwrap();
        assert_eq!(state, MenuEntryState::NotInstalled);
        assert!(other.exists() && executable.exists());
        menu.uninstall(&demo()).unwrap();
    }
}
