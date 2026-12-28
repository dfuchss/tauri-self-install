//! What the app tells about itself.

use tauri_self_install_protocol::LinkTarget;

use crate::validate;

/// The app to install: names, icons and the links it opens. The values become file names,
/// registry keys and lines of the desktop entry, so [`crate::SelfInstaller::new`] checks them.
#[derive(Debug, Clone)]
pub struct AppDescription {
    pub(crate) identifier: String,
    pub(crate) name: String,
    pub(crate) comment: Option<String>,
    pub(crate) categories: Vec<String>,
    pub(crate) entry_keys: Vec<(String, String)>,
    pub(crate) icons: Vec<Icon>,
    pub(crate) links: Vec<Link>,
}

/// A PNG for the app menu on Linux.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Icon {
    /// The icon theme's folder for its size, such as `128x128`.
    pub(crate) size: String,
    pub(crate) png: Vec<u8>,
}

/// A link scheme or file type and the MIME type that stands for it on Linux.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Link {
    pub(crate) target: LinkTarget,
    pub(crate) mime_type: String,
}

impl AppDescription {
    /// The app with the reverse-domain `identifier` (`org.example.demo`), shown as `name`.
    #[must_use]
    pub fn new(identifier: impl Into<String>, name: impl Into<String>) -> Self {
        AppDescription {
            identifier: identifier.into(),
            name: name.into(),
            comment: None,
            categories: Vec::new(),
            entry_keys: Vec::new(),
            icons: Vec::new(),
            links: Vec::new(),
        }
    }

    /// One sentence about the app: the entry's tooltip on Linux, the description in the
    /// default apps on Windows.
    #[must_use]
    pub fn comment(mut self, comment: impl Into<String>) -> Self {
        self.comment = Some(comment.into());
        self
    }

    /// The app menu categories on Linux, such as `Network` and `Email`.
    #[must_use]
    pub fn categories<C: Into<String>>(mut self, categories: impl IntoIterator<Item = C>) -> Self {
        self.categories = categories.into_iter().map(Into::into).collect();
        self
    }

    /// Another key of the Linux desktop entry, such as `GenericName` or `Name[de]`.
    #[must_use]
    pub fn entry_key(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.entry_keys.push((key.into(), value.into()));
        self
    }

    /// A square PNG for the app menu on Linux; its size is read from the file. Give one per
    /// size. An `AppImage` that brings icons uses its own instead.
    #[must_use]
    pub fn icon(mut self, png: &[u8]) -> Self {
        self.icons.push(Icon {
            size: png_size(png).unwrap_or_default(),
            png: png.to_vec(),
        });
        self
    }

    /// The app opens links of `scheme`, such as `mailto`.
    #[must_use]
    pub fn scheme(mut self, scheme: &str) -> Self {
        let scheme = scheme.to_ascii_lowercase();
        self.links.push(Link {
            mime_type: format!("x-scheme-handler/{scheme}"),
            target: LinkTarget::Scheme(scheme),
        });
        self
    }

    /// The app opens files with `extension` (without the dot), which have `mime_type`.
    #[must_use]
    pub fn file_type(mut self, extension: &str, mime_type: &str) -> Self {
        self.links.push(Link {
            mime_type: mime_type.to_ascii_lowercase(),
            target: LinkTarget::FileType(extension.to_ascii_lowercase()),
        });
        self
    }

    /// Whether every value may go into file names, registry keys and entry lines.
    pub(crate) fn check(&self) -> Result<(), String> {
        validate::identifier(&self.identifier)?;
        validate::name(&self.name)?;
        if let Some(comment) = &self.comment {
            validate::text("comment", comment)?;
        }
        for category in &self.categories {
            validate::category(category)?;
        }
        for (key, value) in &self.entry_keys {
            validate::entry_key(key)?;
            validate::text(key, value)?;
        }
        if self.icons.iter().any(|icon| icon.size.is_empty()) {
            return Err("an icon is not a square PNG".into());
        }
        for (index, link) in self.links.iter().enumerate() {
            validate::link(link)?;
            if self.links[..index]
                .iter()
                .any(|other| other.target == link.target)
            {
                return Err(format!("{:?} is declared twice", link.target));
            }
        }
        Ok(())
    }

    /// The declared link for `target`: the UI names one, but only what the app declared counts.
    pub(crate) fn link(&self, target: &LinkTarget) -> Result<&Link, String> {
        self.links
            .iter()
            .find(|link| link.target == *target)
            .ok_or_else(|| format!("{} does not declare {target:?}", self.name))
    }
}

/// `<width>x<height>` of a square PNG, from its header.
fn png_size(png: &[u8]) -> Option<String> {
    let header = png.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
    let number = |at: usize| {
        let bytes = header.get(at..at + 4)?.try_into().ok()?;
        Some(u32::from_be_bytes(bytes))
    };
    // After the length and the name of the first chunk, `IHDR`.
    let (width, height) = (number(8)?, number(12)?);
    (header.get(4..8)? == b"IHDR" && width == height && width > 0)
        .then(|| format!("{width}x{height}"))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The header of a PNG of this size, which is all that is read.
    pub(crate) fn png(width: u32, height: u32) -> Vec<u8> {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend(width.to_be_bytes());
        png.extend(height.to_be_bytes());
        png
    }

    /// A mail client, as the tests of every platform use it.
    pub(crate) fn demo() -> AppDescription {
        AppDescription::new("org.example.demo", "Demo Mail")
            .comment("A small mail client")
            .categories(["Network", "Email"])
            .entry_key("GenericName", "Mail Client")
            .icon(&png(32, 32))
            .icon(&png(128, 128))
            .scheme("mailto")
            .file_type("eml", "message/rfc822")
    }

    #[test]
    fn icons_know_their_size() {
        let sizes: Vec<_> = demo().icons.into_iter().map(|icon| icon.size).collect();
        assert_eq!(sizes, ["32x32", "128x128"]);
        for bad in [png(32, 16), png(0, 0), b"GIF89a".to_vec(), Vec::new()] {
            assert!(demo().icon(&bad).check().is_err());
        }
    }

    #[test]
    fn a_link_is_declared_once_in_lower_case() {
        demo().check().unwrap();
        assert!(demo().scheme("MAILTO").check().is_err());
        assert!(demo().file_type("EML", "message/rfc822").check().is_err());
    }

    #[test]
    fn only_declared_links_are_found() {
        let app = demo();
        let mailto = LinkTarget::Scheme("mailto".into());
        assert_eq!(
            app.link(&mailto).unwrap().mime_type,
            "x-scheme-handler/mailto"
        );
        for other in [
            LinkTarget::Scheme("https".into()),
            LinkTarget::FileType("mailto".into()),
        ] {
            assert!(app.link(&other).is_err());
        }
    }
}
