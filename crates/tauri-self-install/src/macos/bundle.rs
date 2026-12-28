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

/// What the installer needs from the `Info.plist`.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct BundleInfo {
    pub(crate) identifier: Option<String>,
    version: Option<String>,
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
        let text = |key: &str| {
            info.get(key)
                .and_then(plist::Value::as_string)
                .map(str::to_owned)
        };
        Ok(BundleInfo {
            identifier: text("CFBundleIdentifier"),
            version: text("CFBundleShortVersionString"),
            schemes: strings(info, "CFBundleURLTypes", "CFBundleURLSchemes"),
            extensions: strings(info, "CFBundleDocumentTypes", "CFBundleTypeExtensions"),
        })
    }

    /// Whether this bundle has a higher version than `other`; `false` if one of them has none
    /// made of numbers.
    pub(crate) fn is_newer_than(&self, other: &BundleInfo) -> bool {
        let numbers = |info: &BundleInfo| version_numbers(info.version.as_deref()?);
        matches!((numbers(self), numbers(other)), (Some(own), Some(other)) if own > other)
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

/// The numbers of a version such as `1.10.0`, without zeros at the end (`1.0` is `1.0.0`).
fn version_numbers(version: &str) -> Option<Vec<u64>> {
    let numbers = version.split('.').map(|part| part.parse().ok());
    let mut numbers = numbers.collect::<Option<Vec<u64>>>()?;
    while numbers.last() == Some(&0) {
        numbers.pop();
    }
    Some(numbers)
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
pub(crate) mod tests {
    use super::*;

    /// Writes a small bundle with links, permissions and an attribute to copy; its executable
    /// holds `content`.
    pub(crate) fn fake_bundle(bundle: &Path, identifier: &str, content: &str) {
        use std::os::unix::fs::{PermissionsExt as _, symlink};

        let contents = bundle.join("Contents");
        std::fs::create_dir_all(contents.join("MacOS")).unwrap();
        std::fs::create_dir_all(contents.join("Resources")).unwrap();
        let executable = contents.join("MacOS/demo");
        std::fs::write(&executable, content).unwrap();
        std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o755)).unwrap();
        symlink("MacOS/demo", contents.join("link")).unwrap();
        xattr::set(&executable, "org.example.note", b"kept").unwrap();
        let info = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>{identifier}</string>
<key>CFBundleURLTypes</key><array>
<dict><key>CFBundleURLSchemes</key><array><string>mailto</string></array></dict></array>
<key>CFBundleDocumentTypes</key><array>
<dict><key>CFBundleTypeExtensions</key><array><string>EML</string></array></dict>
<dict><key>CFBundleTypeName</key><string>none</string></dict></array>
</dict></plist>"#
        );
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

    /// Gives a [`fake_bundle`] the version `version`.
    pub(crate) fn set_version(bundle: &Path, version: &str) {
        let path = bundle.join("Contents/Info.plist");
        let mut info = plist::Value::from_file(&path).unwrap();
        let dictionary = info.as_dictionary_mut().unwrap();
        dictionary.insert("CFBundleShortVersionString".into(), version.into());
        info.to_file_xml(&path).unwrap();
    }

    #[test]
    fn versions_compare_by_their_numbers() {
        let info = |version: &str| BundleInfo {
            version: Some(version.to_owned()),
            ..BundleInfo::default()
        };
        assert!(info("0.10.0").is_newer_than(&info("0.9.1")));
        assert!(!info("0.9.1").is_newer_than(&info("0.10.0")));
        assert!(!info("1.0.0").is_newer_than(&info("1.0")));
        assert!(!info("2.0-beta").is_newer_than(&info("1.0")));
        assert!(!info("2.0").is_newer_than(&BundleInfo::default()));
    }

    #[test]
    fn reads_what_the_bundle_declares() {
        let root = tempfile::tempdir().unwrap();
        let bundle = root.path().join("Demo.app");
        fake_bundle(&bundle, "org.example.demo", "x");
        let info = BundleInfo::read(&bundle).unwrap();
        assert_eq!(info.identifier.as_deref(), Some("org.example.demo"));
        assert!(info.opens(&LinkTarget::Scheme("mailto".into())));
        assert!(info.opens(&LinkTarget::FileType("eml".into())));
        assert!(!info.opens(&LinkTarget::Scheme("eml".into())));
        assert!(BundleInfo::read(root.path()).is_err());
    }
}
