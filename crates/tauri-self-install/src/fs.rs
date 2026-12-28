//! File operations the platforms share.

#[cfg(any(windows, target_os = "linux", all(test, unix)))]
use std::io;
use std::path::Path;

/// The file Cargo puts into every target folder.
const CARGO_TARGET_MARKER: &str = "CACHEDIR.TAG";

/// Whether a Cargo target folder holds `path`: a build from source, not the downloaded app.
pub(crate) fn in_cargo_target(path: &Path) -> bool {
    path.ancestors()
        .skip(1)
        .any(|folder| folder.join(CARGO_TARGET_MARKER).is_file())
}

/// Whether two paths name the same file: equal, or equal once links, letter case and short
/// (8.3) names are resolved.
pub(crate) fn same_file(left: &Path, right: &Path) -> bool {
    left == right
        || matches!(
            (left.canonicalize(), right.canonicalize()),
            (Ok(left), Ok(right)) if left == right
        )
}

/// Removes the file at `path`; one that is already gone counts as removed. A folder in its
/// place stays and is an error.
#[cfg(any(windows, target_os = "linux", all(test, unix)))]
pub(crate) fn remove_file(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            Err(format!("Cannot remove {}: {error}", path.display()))
        }
        _ => Ok(()),
    }
}

/// Writes `bytes` to `path`, readable by everyone, through a temporary file beside it: nobody
/// sees half of it, and a failure leaves the old file. Creates missing folders.
#[cfg(any(target_os = "linux", all(test, unix)))]
pub(crate) fn write_atomically(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write as _;
    use std::os::unix::fs::PermissionsExt as _;

    const FILE_MODE: u32 = 0o644;

    let write = || -> io::Result<()> {
        let folder = path.parent().unwrap_or(Path::new("."));
        std::fs::create_dir_all(folder)?;
        let mut file = tempfile::Builder::new()
            .prefix(".self-install-")
            .tempfile_in(folder)?;
        file.write_all(bytes)?;
        // Whatever the umask is.
        file.as_file()
            .set_permissions(std::fs::Permissions::from_mode(FILE_MODE))?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        sync_folder(folder)
    };
    write().map_err(|error| format!("Cannot write {}: {error}", path.display()))
}

/// Syncs `folder`, so a file just renamed or created in it is on disk.
#[cfg(any(target_os = "linux", all(test, unix)))]
fn sync_folder(folder: &Path) -> io::Result<()> {
    std::fs::File::open(folder)?.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_cargo_target_folder_above_the_executable() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("target");
        std::fs::create_dir_all(target.join("release")).unwrap();
        std::fs::write(target.join(CARGO_TARGET_MARKER), "Signature").unwrap();
        assert!(in_cargo_target(&target.join("release/demo")));
        assert!(!in_cargo_target(&root.path().join("bin/demo")));
    }

    #[test]
    fn removes_files_but_no_folders() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("file");
        std::fs::write(&file, "x").unwrap();
        remove_file(&file).unwrap();
        assert!(!file.exists());
        remove_file(&file).unwrap();
        assert!(remove_file(root.path()).is_err());
        assert!(root.path().exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_names_the_same_file() {
        let root = tempfile::tempdir().unwrap();
        let (file, link) = (root.path().join("file"), root.path().join("link"));
        std::fs::write(&file, "x").unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        assert!(same_file(&file, &link));
        assert!(!same_file(&file, &root.path().join("other")));
        assert!(same_file(Path::new("/gone"), Path::new("/gone")));
    }

    #[cfg(unix)]
    #[test]
    fn writes_readable_files_and_leaves_nothing_else() {
        use std::os::unix::fs::PermissionsExt as _;

        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("nested/file");
        write_atomically(&path, b"first").unwrap();
        write_atomically(&path, b"second").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"second");
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o644);
        // A folder in the file's place: the write fails and cleans up.
        let nested = root.path().join("nested");
        assert!(write_atomically(&nested, b"x").is_err());
        assert_eq!(std::fs::read_dir(&nested).unwrap().count(), 1);
        assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 1);
    }
}
