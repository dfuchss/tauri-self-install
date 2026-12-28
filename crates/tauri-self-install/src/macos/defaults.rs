//! The user's default apps for links and files, through `NSWorkspace`.

use std::path::Path;
use std::sync::mpsc;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSError, NSString, NSURL};
use objc2_uniform_type_identifiers::UTType;
use tauri_self_install_protocol::{LinkStatus, LinkTarget};

use crate::fs::same_file;

/// Whether the app at `bundle`, which declares `target`, is the default for it.
pub(crate) fn status(target: &LinkTarget, bundle: &Path) -> LinkStatus {
    if !objc2::available!(macos = 12.0) {
        return LinkStatus::Unknown;
    }
    let default = default_app(target).and_then(|url| url.to_file_path());
    match default {
        Some(default) if same_file(&default, bundle) => LinkStatus::Default,
        _ => LinkStatus::Registered,
    }
}

fn default_app(target: &LinkTarget) -> Option<Retained<NSURL>> {
    let workspace = NSWorkspace::sharedWorkspace();
    match target {
        LinkTarget::Scheme(scheme) => {
            let url = NSURL::URLWithString(&NSString::from_str(&format!("{scheme}:")))?;
            workspace.URLForApplicationToOpenURL(&url)
        }
        LinkTarget::FileType(extension) => {
            let content_type = content_type(extension)?;
            workspace.URLForApplicationToOpenContentType(&content_type)
        }
    }
}

fn content_type(extension: &str) -> Option<Retained<UTType>> {
    UTType::typeWithFilenameExtension(&NSString::from_str(extension))
}

/// Makes the app at `bundle` the default for `target`. macOS may ask the user first; this
/// waits for the answer.
pub(crate) fn make_default(target: &LinkTarget, bundle: &Path) -> Result<(), String> {
    if !objc2::available!(macos = 12.0) {
        return Err("Setting the default app needs macOS 12 or later.".into());
    }
    let app = NSURL::from_directory_path(bundle)
        .ok_or_else(|| format!("Cannot use the path {}", bundle.display()))?;
    let (sender, answer) = mpsc::channel();
    // macOS calls it once, on a thread of its own.
    let completion = RcBlock::new(move |error: *mut NSError| {
        // SAFETY: macOS passes null or an error that is valid during the call.
        #[expect(unsafe_code, reason = "the block receives a raw pointer")]
        let error = unsafe { error.as_ref() };
        let _ = sender.send(error.map(|error| error.localizedDescription().to_string()));
    });
    let workspace = NSWorkspace::sharedWorkspace();
    match target {
        LinkTarget::Scheme(scheme) => workspace
            .setDefaultApplicationAtURL_toOpenURLsWithScheme_completionHandler(
                &app,
                &NSString::from_str(scheme),
                Some(&completion),
            ),
        LinkTarget::FileType(extension) => {
            let content_type = content_type(extension)
                .ok_or_else(|| format!("macOS does not know the file type {extension}"))?;
            workspace.setDefaultApplicationAtURL_toOpenContentType_completionHandler(
                &app,
                &content_type,
                Some(&completion),
            );
        }
    }
    // Only macOS holds the block now: should it drop it without a call, the wait ends.
    drop(completion);
    match answer.recv() {
        Ok(None) => Ok(()),
        Ok(Some(error)) => Err(format!("macOS did not change the default app: {error}")),
        Err(_) => Err("macOS did not change the default app.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only asks; the defaults of the machine stay as they are.
    #[test]
    fn another_apps_default_is_not_ours() {
        let bundle = Path::new("/nowhere/Demo.app");
        for target in [
            LinkTarget::Scheme("https".into()),
            LinkTarget::Scheme("x-self-install-test".into()),
            LinkTarget::FileType("txt".into()),
        ] {
            assert_eq!(
                status(&target, bundle),
                LinkStatus::Registered,
                "{target:?}"
            );
        }
        assert!(default_app(&LinkTarget::Scheme("https".into())).is_some());
    }
}
