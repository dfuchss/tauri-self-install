//! Removes the quarantine attribute from the copy of the app that goes to Applications.
//!
//! macOS runs a quarantined bundle from a random read-only path (App Translocation) until the
//! user moves it in Finder; a move by a program does not count, so without this the installed
//! app would be translocated again. The user has already opened this very bundle, past any check
//! by Gatekeeper, and the copy was compared with it. Nothing else loses the attribute.

use std::io;
use std::path::Path;

const QUARANTINE_ATTRIBUTE: &str = "com.apple.quarantine";

/// Removes the attribute from `path` and everything below it. Links are never followed.
pub(crate) fn remove_quarantine(path: &Path) -> io::Result<()> {
    if xattr::get(path, QUARANTINE_ATTRIBUTE)?.is_some() {
        xattr::remove(path, QUARANTINE_ATTRIBUTE)?;
    }
    if path.symlink_metadata()?.is_dir() {
        for entry in std::fs::read_dir(path)? {
            remove_quarantine(&entry?.path())?;
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const VALUE: &[u8] = b"0083;00000000;Demo;";

    pub(crate) fn quarantine(path: &Path) {
        xattr::set(path, QUARANTINE_ATTRIBUTE, VALUE).unwrap();
    }

    pub(crate) fn is_quarantined(path: &Path) -> bool {
        xattr::get(path, QUARANTINE_ATTRIBUTE).unwrap().is_some()
    }

    #[test]
    fn clears_the_whole_tree_without_following_links() {
        let root = tempfile::tempdir().unwrap();
        let outside = root.path().join("outside");
        std::fs::write(&outside, "keep").unwrap();
        let bundle = root.path().join("Demo.app");
        let file = bundle.join("Contents/file");
        std::fs::create_dir_all(bundle.join("Contents")).unwrap();
        std::fs::write(&file, "x").unwrap();
        std::os::unix::fs::symlink(&outside, bundle.join("link")).unwrap();
        for path in [&outside, &bundle, &file] {
            quarantine(path);
        }
        remove_quarantine(&bundle).unwrap();
        assert!(!is_quarantined(&bundle) && !is_quarantined(&file));
        assert!(is_quarantined(&outside));
        assert!(remove_quarantine(&root.path().join("missing")).is_err());
    }
}
