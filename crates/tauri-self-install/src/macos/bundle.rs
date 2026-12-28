//! App bundles and what their `Info.plist` says.

use std::path::{Path, PathBuf};

use tauri_self_install_protocol::LinkTarget;

/// The bundle `<name>.app` of `<name>.app/Contents/MacOS/<executable>`.
pub(crate) fn bundle_of(executable: &Path) -> Option<PathBuf> {
    let macos = executable.parent()?;
    let contents = macos.parent()?;
    let bundle = contents.parent()?;
    let is_bundle = macos.file_name()? == "MacOS"
        && contents.file_name()? == "Contents"
        && bundle.extension()? == "app";
    is_bundle.then(|| bundle.to_path_buf())
}

/// Whether `bundle` is the read-only view macOS makes of a downloaded app (App Translocation).
pub(crate) fn is_translocated(bundle: &Path) -> bool {
    bundle
        .components()
        .any(|component| component.as_os_str() == "AppTranslocation")
}

/// What the installer needs from the `Info.plist`.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct BundleInfo {
    schemes: Vec<String>,
    extensions: Vec<String>,
}

impl BundleInfo {
    /// Reads `<bundle>/Contents/Info.plist`.
    pub(crate) fn read(bundle: &Path) -> Result<BundleInfo, String> {
        let cannot = |error| {
            format!(
                "Cannot read the Info.plist of {}: {error}",
                bundle.display()
            )
        };
        let plist = plist::Value::from_file(bundle.join("Contents/Info.plist"))
            .map_err(|error| cannot(error.to_string()))?;
        let info = plist
            .as_dictionary()
            .ok_or_else(|| cannot("no dictionary".to_owned()))?;
        Ok(BundleInfo {
            schemes: strings(info, "CFBundleURLTypes", "CFBundleURLSchemes"),
            extensions: strings(info, "CFBundleDocumentTypes", "CFBundleTypeExtensions"),
        })
    }

    /// Whether the bundle declares `target`, which registers it with macOS.
    pub(crate) fn opens(&self, target: &LinkTarget) -> bool {
        let (declared, name) = match target {
            LinkTarget::Scheme(scheme) => (&self.schemes, scheme),
            LinkTarget::FileType(extension) => (&self.extensions, extension),
        };
        declared
            .iter()
            .any(|found| found.eq_ignore_ascii_case(name))
    }
}

/// The strings in the array `inner` of every dictionary in the array `outer` of `info`.
fn strings(info: &plist::Dictionary, outer: &str, inner: &str) -> Vec<String> {
    let array = |value: Option<&plist::Value>| {
        value
            .and_then(plist::Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    array(info.get(outer))
        .iter()
        .filter_map(plist::Value::as_dictionary)
        .flat_map(|item| array(item.get(inner)))
        .filter_map(plist::Value::into_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes the `Info.plist` of a bundle that opens `mailto:` links and `.EML` files.
    fn fake_bundle(bundle: &Path) {
        let contents = bundle.join("Contents");
        std::fs::create_dir_all(&contents).unwrap();
        let info = r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleURLTypes</key><array>
<dict><key>CFBundleURLSchemes</key><array><string>mailto</string></array></dict></array>
<key>CFBundleDocumentTypes</key><array>
<dict><key>CFBundleTypeExtensions</key><array><string>EML</string></array></dict>
<dict><key>CFBundleTypeName</key><string>none</string></dict></array>
</dict></plist>"#;
        std::fs::write(contents.join("Info.plist"), info).unwrap();
    }

    #[test]
    fn only_an_executable_in_a_bundle_has_one() {
        for (executable, bundle) in [
            (
                "/Users/t/Demo.app/Contents/MacOS/demo",
                Some("/Users/t/Demo.app"),
            ),
            ("/Users/t/Demo/Contents/MacOS/demo", None),
            ("/Users/t/Demo.app/Contents/Helpers/demo", None),
            ("/usr/local/bin/demo", None),
        ] {
            assert_eq!(bundle_of(Path::new(executable)), bundle.map(PathBuf::from));
        }
    }

    #[test]
    fn recognises_the_translocated_path() {
        let translocated = "/private/var/folders/x/AppTranslocation/1-2/d/Demo.app";
        assert!(is_translocated(Path::new(translocated)));
        assert!(!is_translocated(Path::new("/Applications/Demo.app")));
    }

    #[test]
    fn reads_what_the_bundle_declares() {
        let root = tempfile::tempdir().unwrap();
        let bundle = root.path().join("Demo.app");
        fake_bundle(&bundle);
        let info = BundleInfo::read(&bundle).unwrap();
        assert!(info.opens(&LinkTarget::Scheme("mailto".into())));
        assert!(info.opens(&LinkTarget::FileType("eml".into())));
        assert!(!info.opens(&LinkTarget::Scheme("eml".into())));
        assert!(BundleInfo::read(root.path()).is_err());
    }
}
