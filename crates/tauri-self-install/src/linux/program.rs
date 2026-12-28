//! The program a desktop entry starts: the `AppImage` the app runs from, or its executable.

use std::path::{Path, PathBuf};

use crate::app::Icon;

/// Where packages live, which bring their own entry: the system's, Flatpak's and Snap's.
const PACKAGE_FOLDERS: [&str; 3] = ["/usr", "/app", "/snap"];
/// The icons inside an `AppImage`.
const BUNDLED_ICONS: &str = "usr/share/icons/hicolor";

/// The running program, as the kernel and the `AppImage` runtime tell it.
pub(crate) struct ProgramEnv {
    pub(crate) executable: PathBuf,
    /// `$APPIMAGE`: the `AppImage` file that was started.
    pub(crate) appimage: Option<PathBuf>,
    /// `$APPDIR` without links: where the runtime mounted it.
    pub(crate) appdir: Option<PathBuf>,
}

/// The program to put into the app menu.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Program {
    /// The file to start.
    pub(crate) file: PathBuf,
    /// The mounted `AppImage`, if it is one, and the name of the executable inside.
    pub(crate) mount: Option<(PathBuf, String)>,
}

impl ProgramEnv {
    #[cfg(target_os = "linux")]
    pub(crate) fn from_process() -> std::io::Result<ProgramEnv> {
        let variable = |name: &str| std::env::var_os(name).map(PathBuf::from);
        Ok(ProgramEnv {
            executable: std::env::current_exe()?,
            appimage: variable("APPIMAGE"),
            appdir: variable("APPDIR").and_then(|folder| folder.canonicalize().ok()),
        })
    }

    /// The program to offer an entry for; `None` for a package, which brings its own, and for
    /// a file that is gone (an update may have replaced the running one).
    ///
    /// The `AppImage` variables count only if the executable lies in the mount: another
    /// program started from an `AppImage` inherits them.
    pub(crate) fn offered(self) -> Option<Program> {
        let mount = self
            .appdir
            .filter(|appdir| self.executable.starts_with(appdir));
        let program = match (self.appimage, mount) {
            (Some(file), Some(mount)) => {
                let name = self.executable.file_name()?.to_str()?.to_owned();
                Program {
                    file,
                    mount: Some((mount, name)),
                }
            }
            _ => Program {
                file: self.executable,
                mount: None,
            },
        };
        let packaged = PACKAGE_FOLDERS
            .iter()
            .any(|folder| program.file.starts_with(folder));
        (program.file.is_absolute() && program.file.is_file() && !packaged).then_some(program)
    }
}

impl Program {
    /// The icons the `AppImage` brings, named after its executable; none for a plain program.
    pub(crate) fn bundled_icons(&self) -> Result<Vec<Icon>, String> {
        let Some((mount, name)) = &self.mount else {
            return Ok(Vec::new());
        };
        icon_files(&mount.join(BUNDLED_ICONS), name)?
            .into_iter()
            .map(|(size, file)| {
                let png = std::fs::read(&file)
                    .map_err(|error| format!("Cannot read {}: {error}", file.display()))?;
                Ok(Icon { size, png })
            })
            .collect()
    }
}

/// The files `<theme>/<size>/apps/<name>.png`, with their size folder; none without `theme`.
pub(crate) fn icon_files(theme: &Path, name: &str) -> Result<Vec<(String, PathBuf)>, String> {
    let cannot = |error| format!("Cannot read {}: {error}", theme.display());
    let folders = match std::fs::read_dir(theme) {
        Ok(folders) => folders,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(cannot(error)),
    };
    let mut icons = Vec::new();
    for folder in folders {
        let folder = folder.map_err(cannot)?;
        let icon = folder.path().join("apps").join(format!("{name}.png"));
        if let (Ok(size), true) = (folder.file_name().into_string(), icon.is_file()) {
            icons.push((size, icon));
        }
    }
    icons.sort();
    Ok(icons)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn plain(executable: PathBuf) -> ProgramEnv {
        ProgramEnv {
            executable,
            appimage: None,
            appdir: None,
        }
    }

    #[test]
    fn an_appimage_is_offered_with_its_icons() {
        let root = tempfile::tempdir().unwrap();
        let mount = root.path().join("mount");
        let icons = mount.join(BUNDLED_ICONS);
        let file = root.path().join("Demo.AppImage");
        write(&file, "appimage");
        for size in ["32x32", "256x256@2"] {
            write(&icons.join(size).join("apps/demo.png"), size);
        }
        write(&icons.join("64x64/apps/other.png"), "x");
        write(&icons.join("index.theme"), "x");
        let env = |executable: PathBuf| ProgramEnv {
            executable,
            appimage: Some(file.clone()),
            appdir: Some(mount.clone()),
        };
        let program = env(mount.join("usr/bin/demo")).offered().unwrap();
        assert_eq!(program.file, file);
        let expected = ["256x256@2", "32x32"].map(|size| Icon {
            size: size.to_owned(),
            png: size.into(),
        });
        assert_eq!(program.bundled_icons().unwrap(), expected);

        // Started from an AppImage's terminal, say: the variables are another program's.
        let other = root.path().join("bin/other");
        write(&other, "program");
        let program = env(other.clone()).offered().unwrap();
        assert_eq!(program.file, other);
        assert!(program.bundled_icons().unwrap().is_empty());

        std::fs::remove_file(&file).unwrap();
        assert_eq!(env(mount.join("usr/bin/demo")).offered(), None);
    }

    #[test]
    fn packages_and_replaced_programs_are_not_offered() {
        assert_eq!(plain("/usr/bin/env".into()).offered(), None);
        let root = tempfile::tempdir().unwrap();
        assert_eq!(plain(root.path().join("demo (deleted)")).offered(), None);
    }

    #[test]
    fn a_theme_folder_that_is_missing_has_no_icons() {
        let root = tempfile::tempdir().unwrap();
        let missing = root.path().join("missing");
        assert!(icon_files(&missing, "demo").unwrap().is_empty());
    }
}
