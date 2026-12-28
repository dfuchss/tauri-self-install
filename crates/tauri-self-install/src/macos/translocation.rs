//! App Translocation: macOS runs a quarantined app from a random read-only path. The system
//! knows the original path; its function for that is exported but not in the public headers,
//! so it is looked up at run time and may be missing.

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::NonNull;

use objc2_core_foundation::{CFError, CFRetained, CFURL};

/// `SecTranslocateCreateOriginalPathForURL` of the Security framework.
type OriginalPathForUrl =
    unsafe extern "C-unwind" fn(url: &CFURL, error: *mut *mut CFError) -> Option<NonNull<CFURL>>;

/// Whether `bundle` is the read-only view macOS made of it.
pub(crate) fn is_translocated(bundle: &Path) -> bool {
    bundle
        .components()
        .any(|component| component.as_os_str() == "AppTranslocation")
}

/// Where the user has the translocated `bundle`; `None` if macOS does not tell.
pub(crate) fn original_path(bundle: &Path) -> Option<PathBuf> {
    let url = CFURL::from_directory_path(bundle)?;
    let original_path_for_url = lookup()?;
    // SAFETY: `lookup` returned the function of this signature; the URL is valid and the error
    // may be null. "Create" in its name says that the caller owns the result.
    #[expect(unsafe_code, reason = "a system function without a Rust binding")]
    let original = unsafe {
        original_path_for_url(&url, std::ptr::null_mut()).map(|url| CFRetained::from_raw(url))
    }?;
    let path = original.to_file_path()?;
    (path.is_dir() && !is_translocated(&path)).then_some(path)
}

fn lookup() -> Option<OriginalPathForUrl> {
    // SAFETY: both strings are null-terminated; the framework stays loaded for good.
    #[expect(
        unsafe_code,
        reason = "the function may be missing, so it cannot be linked"
    )]
    let symbol = unsafe {
        let security = libc::dlopen(
            c"/System/Library/Frameworks/Security.framework/Security".as_ptr(),
            libc::RTLD_LAZY,
        );
        if security.is_null() {
            return None;
        }
        libc::dlsym(security, c"SecTranslocateCreateOriginalPathForURL".as_ptr())
    };
    // SAFETY: a non-null symbol of this name is the function with this C signature, and an
    // `Option` of a function pointer is null for `None`.
    #[expect(unsafe_code, reason = "a symbol has no type")]
    unsafe {
        std::mem::transmute::<*mut c_void, Option<OriginalPathForUrl>>(symbol)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_the_translocated_path() {
        let translocated = "/private/var/folders/x/AppTranslocation/1-2/d/Demo.app";
        assert!(is_translocated(Path::new(translocated)));
        assert!(!is_translocated(Path::new("/Applications/Demo.app")));
    }

    /// No test can translocate an app, but the function has to be there and to cope with any
    /// path: for one that is not translocated it answers the path itself or nothing.
    #[test]
    fn the_system_function_answers() {
        assert!(lookup().is_some());
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().canonicalize().unwrap();
        let answer = original_path(&folder).map(|path| path.canonicalize().unwrap());
        assert!(answer.is_none_or(|path| path == folder));
        assert_eq!(original_path(Path::new("/nowhere/Demo.app")), None);
    }
}
