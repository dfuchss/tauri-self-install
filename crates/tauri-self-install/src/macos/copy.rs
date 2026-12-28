//! Copying a bundle, and proving that the copy is complete.

use std::fs::{File, Metadata};
use std::io;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::{Command, Stdio};

/// Copies the bundle `from` to `to` with the system's `ditto`, which keeps links, permissions,
/// extended attributes and so the signature; then checks that the copy equals the original.
pub(crate) fn copy_bundle(from: &Path, to: &Path) -> Result<(), String> {
    let cannot = |error: String| format!("Cannot copy {}: {error}", from.display());
    let status = Command::new("/usr/bin/ditto")
        .arg(from)
        .arg(to)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|error| cannot(error.to_string()))?;
    if !status.success() {
        return Err(cannot(format!("ditto failed ({status})")));
    }
    match same_tree(from, to) {
        Ok(true) => sync_tree(to).map_err(|error| cannot(error.to_string())),
        Ok(false) => Err(cannot("the copy differs from the original".into())),
        Err(error) => Err(cannot(error.to_string())),
    }
}

/// Whether two trees hold the same folders, files (content and permissions) and links. Links
/// are compared, never followed.
pub(crate) fn same_tree(left: &Path, right: &Path) -> io::Result<bool> {
    let (left_meta, right_meta) = (left.symlink_metadata()?, right.symlink_metadata()?);
    if left_meta.file_type() != right_meta.file_type() {
        return Ok(false);
    }
    if left_meta.is_symlink() {
        return Ok(left.read_link()? == right.read_link()?);
    }
    let mode = |meta: &Metadata| meta.permissions().mode() & 0o7777;
    if mode(&left_meta) != mode(&right_meta) {
        return Ok(false);
    }
    if !left_meta.is_dir() {
        return Ok(
            left_meta.len() == right_meta.len() && std::fs::read(left)? == std::fs::read(right)?
        );
    }
    let names = names_in(left)?;
    if names != names_in(right)? {
        return Ok(false);
    }
    for name in names {
        if !same_tree(&left.join(&name), &right.join(&name))? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn names_in(folder: &Path) -> io::Result<Vec<std::ffi::OsString>> {
    let names = std::fs::read_dir(folder)?.map(|entry| Ok(entry?.file_name()));
    let mut names = names.collect::<io::Result<Vec<_>>>()?;
    names.sort();
    Ok(names)
}

/// Puts the copy on disk, as the original may be removed next.
fn sync_tree(path: &Path) -> io::Result<()> {
    let meta = path.symlink_metadata()?;
    if meta.is_symlink() {
        return Ok(());
    }
    if meta.is_dir() {
        for name in names_in(path)? {
            sync_tree(&path.join(name))?;
        }
    }
    File::open(path)?.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::macos::bundle::tests::fake_bundle;

    #[test]
    fn a_copy_keeps_links_permissions_and_attributes() {
        let root = tempfile::tempdir().unwrap();
        let (from, to) = (root.path().join("Demo.app"), root.path().join("Copy.app"));
        fake_bundle(&from, "org.example.demo", "program");
        copy_bundle(&from, &to).unwrap();
        let link = to.join("Contents/link").read_link().unwrap();
        assert_eq!(link, Path::new("MacOS/demo"));
        let executable = to.join("Contents/MacOS/demo");
        let mode = executable.metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
        let note = xattr::get(&executable, "org.example.note").unwrap();
        assert_eq!(note.as_deref(), Some(&b"kept"[..]));
        assert!(copy_bundle(&root.path().join("missing.app"), &to).is_err());
    }

    #[test]
    fn every_difference_is_noticed() {
        let root = tempfile::tempdir().unwrap();
        let original = root.path().join("Demo.app");
        fake_bundle(&original, "org.example.demo", "program");
        let changes: [fn(&Path); 5] = [
            |copy| std::fs::write(copy.join("Contents/MacOS/demo"), "PROGRAM").unwrap(),
            |copy| std::fs::remove_file(copy.join("Contents/MacOS/demo")).unwrap(),
            |copy| std::fs::write(copy.join("Contents/more"), "x").unwrap(),
            |copy| {
                let mode = std::fs::Permissions::from_mode(0o644);
                std::fs::set_permissions(copy.join("Contents/MacOS/demo"), mode).unwrap();
            },
            |copy| {
                std::fs::remove_file(copy.join("Contents/link")).unwrap();
                std::os::unix::fs::symlink("elsewhere", copy.join("Contents/link")).unwrap();
            },
        ];
        for (index, change) in changes.iter().enumerate() {
            let copy = root.path().join(format!("Copy{index}.app"));
            copy_bundle(&original, &copy).unwrap();
            assert!(same_tree(&original, &copy).unwrap());
            change(&copy);
            assert!(!same_tree(&original, &copy).unwrap(), "change {index}");
        }
    }
}
