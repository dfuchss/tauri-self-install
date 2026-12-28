//! Moves the running bundle to the Applications folder. At every moment a complete copy is on
//! disk: the bundle is copied beside the destination and compared, then renamed into place, and
//! only then the original is removed. An older copy of the app is kept until then.

use std::io;
use std::path::{Path, PathBuf};

use super::applications::Applications;
use super::bundle::BundleInfo;
use super::copy::{copy_bundle, same_tree};
use super::processes::is_running;
use super::quarantine::remove_quarantine;
use crate::fs::sync_folder;
use crate::{AppDescription, LogSink};

/// Renames a file or folder; the tests let it fail.
type Rename<'a> = &'a dyn Fn(&Path, &Path) -> io::Result<()>;

/// What to move.
pub(crate) struct Relocation<'a> {
    pub(crate) app: &'a AppDescription,
    /// The running bundle, to copy from.
    pub(crate) bundle: &'a Path,
    /// Where the user has it, to remove after the copy; `None` if unknown.
    pub(crate) original: Option<&'a Path>,
    pub(crate) log: &'a LogSink,
}

impl Relocation<'_> {
    /// Moves the bundle to the first Applications folder that is writable, as
    /// `<Product name>.app`, and returns its new path.
    pub(crate) fn run(&self, applications: &Applications) -> Result<PathBuf, String> {
        self.run_with(applications, &|from, to| std::fs::rename(from, to))
    }

    fn run_with(&self, applications: &Applications, rename: Rename) -> Result<PathBuf, String> {
        if BundleInfo::read(self.bundle)?.identifier.as_deref() != Some(&self.app.identifier) {
            return Err(format!("The running bundle is not {}.", self.app.name));
        }
        let (folder, staging) = applications.staging_folder()?;
        let name = format!("{}.app", self.app.name);
        let destination = folder.join(&name);
        self.older_copy(&destination)?;
        let staged = staging.path().join(&name);
        copy_bundle(self.bundle, &staged)?;
        remove_quarantine(&staged)
            .map_err(|error| format!("Cannot prepare the copy of {}: {error}", self.app.name))?;
        // Asked again: copying took a while.
        if self.older_copy(&destination)? {
            self.replace(&staged, &destination, rename)?;
        } else {
            rename(&staged, &destination).map_err(|error| cannot_place(&destination, &error))?;
        }
        (self.log)(&format!("moved to {}", destination.display()));
        // The rename is done; a folder that cannot be synced changes nothing about it.
        let _ = sync_folder(&folder);
        self.remove_original(&destination);
        Ok(destination)
    }

    /// Whether another copy of the app, not a newer one, is at `destination`. Anything else
    /// there, or a copy that is running, is an error.
    fn older_copy(&self, destination: &Path) -> Result<bool, String> {
        let at = destination.display();
        match destination.symlink_metadata() {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(format!("Cannot look at {at}: {error}")),
            Ok(meta) if !meta.is_dir() => {
                return Err(format!("{at} exists and is not an app."));
            }
            Ok(_) => {}
        }
        let installed = BundleInfo::read(destination)?;
        if installed.identifier.as_deref() != Some(&self.app.identifier) {
            return Err(format!("{at} is another app and is not replaced."));
        }
        if installed.is_newer_than(&BundleInfo::read(self.bundle)?) {
            return Err(format!("{at} is a newer version. Open that one instead."));
        }
        if is_running(destination)? {
            return Err(format!("{at} is running. Quit it first."));
        }
        Ok(true)
    }

    /// Puts `staged` in the place of the older copy, which comes back if that fails.
    fn replace(&self, staged: &Path, destination: &Path, rename: Rename) -> Result<(), String> {
        let previous = destination.with_file_name(format!("{}.app.previous", self.app.name));
        if previous.symlink_metadata().is_ok() {
            return Err(format!(
                "{} is left from an earlier attempt. Check it and remove it first.",
                previous.display()
            ));
        }
        rename(destination, &previous).map_err(|error| cannot_place(destination, &error))?;
        if let Err(error) = rename(staged, destination) {
            let reason = cannot_place(destination, &error);
            return Err(match rename(&previous, destination) {
                Ok(()) => reason,
                Err(_) => format!("{reason} The older copy is at {}.", previous.display()),
            });
        }
        if let Err(error) = std::fs::remove_dir_all(&previous) {
            (self.log)(&format!("cannot remove {}: {error}", previous.display()));
        }
        Ok(())
    }

    /// Removes the original once the same app is at `installed`. It stays if its place is
    /// unknown, it lies on a read-only volume or it is not what was copied.
    fn remove_original(&self, installed: &Path) {
        let Some(original) = self.original else {
            (self.log)("the original stays: macOS does not tell where it is");
            return;
        };
        if let Err(error) = remove_if_same(original, installed) {
            (self.log)(&format!(
                "the original {} stays: {error}",
                original.display()
            ));
        }
    }
}

fn cannot_place(destination: &Path, error: &io::Error) -> String {
    format!("Cannot put the app at {}: {error}.", destination.display())
}

/// Removes `original` if it equals `installed`. It is renamed first, which fails at once where
/// it cannot be removed, so it never stays behind half-deleted under its name.
fn remove_if_same(original: &Path, installed: &Path) -> io::Result<()> {
    if !same_tree(original, installed)? {
        return Err(io::Error::other("it differs from the installed app"));
    }
    let folder = original.parent().unwrap_or(Path::new("/"));
    let discarded = tempfile::Builder::new()
        .prefix(".self-install-")
        .tempdir_in(folder)?;
    std::fs::rename(original, discarded.path().join("original.app"))?;
    discarded.close()
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::sync::Arc;

    use super::*;
    use crate::macos::bundle::tests::{fake_bundle, set_version};
    use crate::macos::quarantine::tests::{is_quarantined, quarantine};

    const IDENTIFIER: &str = "org.example.demo";

    struct Fixture {
        root: tempfile::TempDir,
        app: AppDescription,
        applications: Applications,
        /// The running app, in `Downloads`.
        bundle: PathBuf,
        log: LogSink,
    }

    impl Fixture {
        fn new() -> Fixture {
            let root = tempfile::tempdir().unwrap();
            let applications = Applications {
                system: root.path().join("Applications"),
                user: root.path().join("home/Applications"),
            };
            std::fs::create_dir(&applications.system).unwrap();
            let bundle = root.path().join("Downloads/Demo 2.app");
            fake_bundle(&bundle, IDENTIFIER, "new");
            quarantine(&bundle);
            Fixture {
                app: AppDescription::new(IDENTIFIER, "Demo"),
                applications,
                bundle,
                log: Arc::new(|_| {}),
                root,
            }
        }

        fn destination(&self) -> PathBuf {
            self.applications.system.join("Demo.app")
        }

        fn relocation(&self) -> Relocation<'_> {
            Relocation {
                app: &self.app,
                bundle: &self.bundle,
                original: Some(&self.bundle),
                log: &self.log,
            }
        }

        /// Runs the move with the renames numbered in `failing` (from 1) failing.
        fn run_failing(&self, failing: &[usize]) -> Result<PathBuf, String> {
            let count = Cell::new(0);
            self.relocation().run_with(&self.applications, &|from, to| {
                count.set(count.get() + 1);
                if failing.contains(&count.get()) {
                    return Err(io::Error::other("injected"));
                }
                std::fs::rename(from, to)
            })
        }

        fn installed(&self) -> Vec<String> {
            let folder = std::fs::read_dir(&self.applications.system).unwrap();
            let mut names: Vec<_> = folder
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }
    }

    fn program(bundle: &Path) -> String {
        std::fs::read_to_string(bundle.join("Contents/MacOS/demo")).unwrap()
    }

    #[test]
    fn the_app_moves_without_its_quarantine() {
        let fixture = Fixture::new();
        let installed = fixture.relocation().run(&fixture.applications).unwrap();
        assert_eq!(installed, fixture.destination());
        assert_eq!(program(&installed), "new");
        assert!(!is_quarantined(&installed));
        assert_eq!(fixture.installed(), ["Demo.app"]);
        let downloads = std::fs::read_dir(fixture.root.path().join("Downloads"));
        assert_eq!(downloads.unwrap().count(), 0);
    }

    #[test]
    fn an_original_at_an_unknown_place_stays() {
        let fixture = Fixture::new();
        let relocation = Relocation {
            original: None,
            ..fixture.relocation()
        };
        relocation.run(&fixture.applications).unwrap();
        assert!(is_quarantined(&fixture.bundle));
        assert_eq!(program(&fixture.bundle), "new");
    }

    /// As on a disk image: nothing in the folder can be renamed or removed.
    #[test]
    fn an_original_in_a_read_only_folder_stays_complete() {
        use std::os::unix::fs::PermissionsExt as _;

        let fixture = Fixture::new();
        let folder = fixture.bundle.parent().unwrap();
        let mode = |mode| std::fs::set_permissions(folder, std::fs::Permissions::from_mode(mode));
        mode(0o555).unwrap();
        let moved = fixture.relocation().run(&fixture.applications);
        mode(0o755).unwrap();
        assert!(same_tree(&fixture.bundle, &moved.unwrap()).unwrap());
    }

    /// A disk image is a read-only volume of its own.
    #[test]
    fn an_app_on_a_disk_image_is_copied() {
        let hdiutil = |options: &[&str], paths: &[&Path]| {
            let mut command = std::process::Command::new("/usr/bin/hdiutil");
            let output = command.args(options).args(paths).output().unwrap();
            assert!(output.status.success(), "{output:?}");
        };
        let fixture = Fixture::new();
        let image = fixture.root.path().join("Demo.dmg");
        let volume = fixture.root.path().join("Volume");
        let folder = fixture.bundle.parent().unwrap();
        hdiutil(&["create", "-srcfolder"], &[folder, &image]);
        hdiutil(
            &["attach", "-nobrowse", "-readonly", "-mountpoint"],
            &[&volume, &image],
        );
        let bundle = volume.join("Demo 2.app");
        let relocation = Relocation {
            bundle: &bundle,
            original: Some(&bundle),
            ..fixture.relocation()
        };
        let moved = relocation.run(&fixture.applications);
        let complete = bundle.is_dir();
        hdiutil(&["detach", "-force"], &[&volume]);
        assert_eq!(program(&moved.unwrap()), "new");
        assert!(complete);
    }

    #[test]
    fn something_else_at_the_original_place_is_not_removed() {
        let fixture = Fixture::new();
        let other = fixture.root.path().join("Other.app");
        fake_bundle(&other, IDENTIFIER, "other");
        let relocation = Relocation {
            original: Some(&other),
            ..fixture.relocation()
        };
        relocation.run(&fixture.applications).unwrap();
        assert_eq!(program(&other), "other");
    }

    #[test]
    fn an_older_copy_is_replaced() {
        let fixture = Fixture::new();
        fake_bundle(&fixture.destination(), IDENTIFIER, "old");
        fixture.relocation().run(&fixture.applications).unwrap();
        assert_eq!(program(&fixture.destination()), "new");
        assert_eq!(fixture.installed(), ["Demo.app"]);
    }

    #[test]
    fn a_newer_copy_is_not_replaced() {
        let fixture = Fixture::new();
        fake_bundle(&fixture.destination(), IDENTIFIER, "newer");
        set_version(&fixture.destination(), "0.10.0");
        set_version(&fixture.bundle, "0.9.0");
        let error = fixture.relocation().run(&fixture.applications).unwrap_err();
        assert!(error.contains("newer version"), "{error}");
        assert_eq!(program(&fixture.destination()), "newer");
        assert_eq!(program(&fixture.bundle), "new");
        assert_eq!(fixture.installed(), ["Demo.app"]);
    }

    #[test]
    fn another_app_file_or_link_is_never_replaced() {
        let fixture = Fixture::new();
        let destination = fixture.destination();
        fake_bundle(&destination, "org.example.other", "other");
        let error = fixture.relocation().run(&fixture.applications).unwrap_err();
        assert!(error.contains("another app"), "{error}");
        assert_eq!(program(&destination), "other");

        std::fs::remove_dir_all(&destination).unwrap();
        std::os::unix::fs::symlink(&fixture.bundle, &destination).unwrap();
        assert!(fixture.relocation().run(&fixture.applications).is_err());
        assert_eq!(program(&fixture.bundle), "new");
        assert_eq!(fixture.installed(), ["Demo.app"]);
    }

    /// Set for the running copy in [`a_running_copy_is_not_replaced`].
    const RUNNING_COPY: &str = "TAURI_SELF_INSTALL_TEST_RUNNING_COPY";

    /// The running copy is this test program (macOS kills copies of its own programs).
    #[test]
    fn a_running_copy_is_not_replaced() {
        if std::env::var_os(RUNNING_COPY).is_some() {
            io::read_to_string(io::stdin()).unwrap();
            return;
        }
        let fixture = Fixture::new();
        // `ps` lists the path without links.
        let applications = Applications {
            system: fixture.applications.system.canonicalize().unwrap(),
            user: fixture.applications.user.clone(),
        };
        let destination = applications.system.join("Demo.app");
        fake_bundle(&destination, IDENTIFIER, "old");
        let running = destination.join("Contents/MacOS/running");
        std::fs::copy(std::env::current_exe().unwrap(), &running).unwrap();
        let test = "macos::relocate::tests::a_running_copy_is_not_replaced";
        let mut process = std::process::Command::new(&running)
            .args(["--exact", test])
            .env(RUNNING_COPY, "1")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let moved = fixture.relocation().run(&applications);
        // Ends its standard input, and so the process.
        assert!(process.wait().unwrap().success());
        assert!(moved.unwrap_err().contains("is running"));
        assert_eq!(program(&destination), "old");
        assert_eq!(program(&fixture.bundle), "new");
    }

    #[test]
    fn a_failed_move_changes_nothing() {
        let fixture = Fixture::new();
        assert!(fixture.run_failing(&[1]).is_err());
        assert!(fixture.installed().is_empty());

        // With an older copy: moving it aside fails, then putting the new one in its place.
        fake_bundle(&fixture.destination(), IDENTIFIER, "old");
        for failing in [1, 2] {
            assert!(fixture.run_failing(&[failing]).is_err());
            assert_eq!(program(&fixture.destination()), "old");
            assert_eq!(fixture.installed(), ["Demo.app"]);
            assert_eq!(program(&fixture.bundle), "new");
        }
    }

    #[test]
    fn a_failed_rollback_keeps_the_older_copy_and_says_where() {
        let fixture = Fixture::new();
        fake_bundle(&fixture.destination(), IDENTIFIER, "old");
        let error = fixture.run_failing(&[2, 3]).unwrap_err();
        assert!(error.contains("Demo.app.previous"), "{error}");
        let previous = fixture.applications.system.join("Demo.app.previous");
        assert_eq!(program(&previous), "old");
        // A leftover may be the only older copy: the next attempt does not delete it.
        fake_bundle(&fixture.destination(), IDENTIFIER, "older");
        assert!(fixture.relocation().run(&fixture.applications).is_err());
        assert_eq!(program(&previous), "old");
        assert_eq!(program(&fixture.bundle), "new");
    }

    #[test]
    fn a_bundle_of_another_app_is_not_moved() {
        let fixture = Fixture::new();
        std::fs::remove_dir_all(&fixture.bundle).unwrap();
        fake_bundle(&fixture.bundle, "org.example.other", "x");
        assert!(fixture.relocation().run(&fixture.applications).is_err());
        assert!(fixture.installed().is_empty() && fixture.bundle.exists());
    }
}
