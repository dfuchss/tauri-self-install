//! The files of the entry below the user's data folder: `applications/<identifier>.desktop`
//! and `icons/hicolor/<size>/apps/<identifier>.png`. Both are named after the app id, which is
//! how a desktop matches a window to its entry.

use std::io;
use std::path::{Path, PathBuf};

use tauri_self_install_protocol::MenuEntryState;

use super::entry;
use super::program::{Program, icon_files};
use crate::AppDescription;
use crate::fs::{remove_file, same_file, write_atomically};

/// The user's data folder, where desktop entries and icons of the user go.
pub(crate) struct DataHome(PathBuf);

/// What the installed entry says.
pub(crate) struct InstalledEntry {
    pub(crate) state: MenuEntryState,
    text: String,
}

impl InstalledEntry {
    /// Whether the entry lets the running program open `mime_type`.
    pub(crate) fn opens(&self, mime_type: &str) -> bool {
        self.state == MenuEntryState::Installed && entry::opens(&self.text, mime_type)
    }
}

impl DataHome {
    /// `$XDG_DATA_HOME` if it is an absolute path (the specification ignores any other), else
    /// `~/.local/share`.
    #[cfg(target_os = "linux")]
    pub(crate) fn from_env() -> Result<Self, String> {
        let absolute = |name: &str| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
        };
        absolute("XDG_DATA_HOME")
            .or_else(|| absolute("HOME").map(|home| home.join(".local/share")))
            .map(Self)
            .ok_or_else(|| "Cannot find your data folder (XDG_DATA_HOME, HOME)".to_owned())
    }

    pub(crate) fn applications(&self) -> PathBuf {
        self.0.join("applications")
    }

    /// The entry, whose file name is also its id for the desktop.
    pub(crate) fn entry(&self, app: &AppDescription) -> PathBuf {
        self.applications()
            .join(format!("{}.desktop", app.identifier))
    }

    fn icon_theme(&self) -> PathBuf {
        self.0.join("icons/hicolor")
    }

    /// The entry and whether it starts `program`. An entry written by hand counts as well when
    /// it starts the same file. One that cannot be read starts no known program, so it is
    /// offered to update and to remove.
    pub(crate) fn installed(&self, app: &AppDescription, program: &Path) -> InstalledEntry {
        let text = match std::fs::read(self.entry(app)) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return InstalledEntry {
                    state: MenuEntryState::NotInstalled,
                    text: String::new(),
                };
            }
            Err(_) => String::new(),
        };
        let state = match entry::started_program(&text) {
            Some(started) if same_file(Path::new(&started), program) => MenuEntryState::Installed,
            program => MenuEntryState::OtherProgram { program },
        };
        InstalledEntry { state, text }
    }

    /// Writes the icons (the `AppImage`'s own, else the embedded ones), then the entry that
    /// starts `program`, over any entry of that name.
    pub(crate) fn install(&self, app: &AppDescription, program: &Program) -> Result<(), String> {
        let bundled = program.bundled_icons()?;
        let icons = if bundled.is_empty() {
            &app.icons
        } else {
            &bundled
        };
        let entry = entry::render(app, &program.file, !icons.is_empty())?;
        for icon in icons {
            let folder = self.icon_theme().join(&icon.size).join("apps");
            write_atomically(&folder.join(format!("{}.png", app.identifier)), &icon.png)?;
        }
        write_atomically(&self.entry(app), entry.as_bytes())
    }

    /// Removes the entry and the app's icons of every size, also those of an older version.
    pub(crate) fn uninstall(&self, app: &AppDescription) -> Result<(), String> {
        remove_file(&self.entry(app))?;
        for (_, icon) in icon_files(&self.icon_theme(), &app.identifier)? {
            remove_file(&icon)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{demo, png};

    struct Fixture {
        root: tempfile::TempDir,
        home: DataHome,
        app: AppDescription,
    }

    impl Fixture {
        fn new() -> Fixture {
            let root = tempfile::tempdir().unwrap();
            let home = DataHome(root.path().join("data"));
            Fixture {
                root,
                home,
                app: demo(),
            }
        }

        fn program(&self, name: &str) -> Program {
            let file = self.root.path().join(name);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, "program").unwrap();
            Program { file, mount: None }
        }

        fn state(&self, program: &Program) -> MenuEntryState {
            self.home.installed(&self.app, &program.file).state
        }

        fn icon(&self, size: &str, name: &str) -> PathBuf {
            let folder = self.home.icon_theme().join(size).join("apps");
            folder.join(format!("{name}.png"))
        }

        fn write_entry(&self, text: &[u8]) {
            write_atomically(&self.home.entry(&self.app), text).unwrap();
        }
    }

    #[test]
    fn the_state_follows_the_entry() {
        let fixture = Fixture::new();
        let program = fixture.program("demo");
        assert_eq!(fixture.state(&program), MenuEntryState::NotInstalled);
        fixture.home.install(&fixture.app, &program).unwrap();
        assert_eq!(fixture.state(&program), MenuEntryState::Installed);
        let moved = fixture.program("My Apps/Demo.AppImage");
        assert_eq!(
            fixture.state(&moved),
            MenuEntryState::OtherProgram {
                program: Some(program.file.display().to_string())
            }
        );
        fixture.home.install(&fixture.app, &moved).unwrap();
        assert_eq!(fixture.state(&moved), MenuEntryState::Installed);
    }

    #[test]
    fn install_writes_entry_and_icons_and_uninstall_removes_only_them() {
        let fixture = Fixture::new();
        let program = fixture.program("demo");
        // An icon size of an older version, and other apps' files.
        let older = fixture.icon("256x256@2", "org.example.demo");
        let other_icon = fixture.icon("32x32", "other");
        let other_entry = fixture.home.applications().join("other.desktop");
        for path in [&older, &other_icon, &other_entry] {
            write_atomically(path, b"x").unwrap();
        }

        fixture.home.install(&fixture.app, &program).unwrap();
        for size in [32, 128] {
            let icon = fixture.icon(&format!("{size}x{size}"), "org.example.demo");
            assert_eq!(std::fs::read(icon).unwrap(), png(size, size));
        }
        let entries = std::fs::read_dir(fixture.home.applications()).unwrap();
        assert_eq!(entries.count(), 2, "no temporary file is left");

        fixture.home.uninstall(&fixture.app).unwrap();
        assert!(!fixture.home.entry(&fixture.app).exists() && !older.exists());
        assert!(!fixture.icon("32x32", "org.example.demo").exists());
        assert!(other_icon.exists() && other_entry.exists());
        fixture.home.uninstall(&fixture.app).unwrap();
    }

    #[test]
    fn an_appimage_installs_its_own_icons() {
        let fixture = Fixture::new();
        let mount = fixture.root.path().join("mount");
        let bundled = mount.join("usr/share/icons/hicolor/64x64/apps/demo.png");
        write_atomically(&bundled, b"own").unwrap();
        let program = Program {
            mount: Some((mount, "demo".into())),
            ..fixture.program("Demo.AppImage")
        };
        fixture.home.install(&fixture.app, &program).unwrap();
        let own = fixture.icon("64x64", "org.example.demo");
        assert_eq!(std::fs::read(own).unwrap(), b"own");
        assert!(!fixture.icon("32x32", "org.example.demo").exists());
    }

    /// An entry written by hand counts as installed when it starts the running program (through
    /// a link too), install replaces it, and links it does not name are missing.
    #[test]
    fn an_entry_written_by_hand_is_recognised_and_replaced() {
        let fixture = Fixture::new();
        let program = fixture.program("bin/demo");
        let link = fixture.root.path().join("demo-link");
        std::os::unix::fs::symlink(&program.file, &link).unwrap();
        let by_hand = format!(
            "[Desktop Entry]\nName=Demo\nExec={} %u\nMimeType=x-scheme-handler/mailto;\n",
            link.display()
        );
        fixture.write_entry(by_hand.as_bytes());
        let installed = fixture.home.installed(&fixture.app, &program.file);
        assert_eq!(installed.state, MenuEntryState::Installed);
        assert!(installed.opens("x-scheme-handler/mailto"));
        assert!(!installed.opens("message/rfc822"));
        let elsewhere = fixture.home.installed(&fixture.app, Path::new("/opt/demo"));
        assert!(!elsewhere.opens("x-scheme-handler/mailto"));

        fixture.home.install(&fixture.app, &program).unwrap();
        let installed = fixture.home.installed(&fixture.app, &program.file);
        assert!(installed.opens("message/rfc822"));
    }

    #[test]
    fn odd_entries_start_no_known_program() {
        let fixture = Fixture::new();
        let unknown = MenuEntryState::OtherProgram { program: None };
        let program = Program {
            file: "/opt/demo".into(),
            mount: None,
        };
        fixture.write_entry(b"[Desktop Entry]\nName=Demo\n");
        assert_eq!(fixture.state(&program), unknown);
        // No text: read as far as it goes.
        fixture.write_entry(b"[Desktop Entry]\nName=\xff\xfe\nExec=/opt/demo %u\n");
        assert_eq!(fixture.state(&program), MenuEntryState::Installed);
        // A folder in the entry's place stays and is reported.
        fixture.home.uninstall(&fixture.app).unwrap();
        let entry = fixture.home.entry(&fixture.app);
        std::fs::create_dir_all(entry.join("keep")).unwrap();
        assert_eq!(fixture.state(&program), unknown);
        assert!(fixture.home.uninstall(&fixture.app).is_err());
        assert!(fixture.home.install(&fixture.app, &program).is_err());
        assert!(entry.join("keep").exists());
    }
}
