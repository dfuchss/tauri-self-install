//! Checks the values that become file names, registry keys and lines of the desktop entry.

use tauri_self_install_protocol::LinkTarget;

use crate::app::Link;

/// The keys of the desktop entry that the installer writes itself.
const OWN_ENTRY_KEYS: [&str; 11] = [
    "Type",
    "Name",
    "Comment",
    "Exec",
    "TryExec",
    "Icon",
    "StartupWMClass",
    "Categories",
    "MimeType",
    "Terminal",
    "Hidden",
];
/// Windows accepts no longer `AppUserModelID`.
const MAX_IDENTIFIER_LENGTH: usize = 128;
/// What Windows forbids in file names; the slashes separate folders and registry keys.
const FORBIDDEN_IN_NAMES: &str = "/\\:*?\"<>|";

fn refuse(what: &str, value: &str) -> Result<(), String> {
    Err(format!("the {what} {value:?} is not valid"))
}

/// Whether `value` starts with a letter or digit and holds only these and `others`.
fn is_word(value: &str, others: &str) -> bool {
    value.starts_with(|first: char| first.is_ascii_alphanumeric())
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || others.contains(character))
}

/// A reverse-domain identifier: ASCII letters, digits, `-` and `_` between single dots.
pub(crate) fn identifier(value: &str) -> Result<(), String> {
    let parts_are_words = value.split('.').all(|part| is_word(part, "-_"));
    if parts_are_words && value.contains('.') && value.len() <= MAX_IDENTIFIER_LENGTH {
        return Ok(());
    }
    refuse("identifier", value)
}

/// A product name that is a file name on every system.
pub(crate) fn name(value: &str) -> Result<(), String> {
    let allowed = !value.is_empty()
        && !value.starts_with(['.', ' '])
        && !value.ends_with(['.', ' '])
        && !value
            .chars()
            .any(|character| character.is_control() || FORBIDDEN_IN_NAMES.contains(character));
    if allowed {
        return Ok(());
    }
    refuse("product name", value)
}

/// A text on one line.
pub(crate) fn text(what: &str, value: &str) -> Result<(), String> {
    if value.is_empty() || value.chars().any(char::is_control) {
        return refuse(what, value);
    }
    Ok(())
}

/// A category of the desktop entry.
pub(crate) fn category(value: &str) -> Result<(), String> {
    if is_word(value, "-") {
        return Ok(());
    }
    refuse("category", value)
}

/// A key of the desktop entry, with an optional locale, that the installer does not write.
pub(crate) fn entry_key(value: &str) -> Result<(), String> {
    let (key, locale) = match value
        .strip_suffix(']')
        .and_then(|value| value.split_once('['))
    {
        Some((key, locale)) => (key, Some(locale)),
        None => (value, None),
    };
    let valid = is_word(key, "-")
        && locale.is_none_or(|locale| is_word(locale, "_@.-"))
        && !OWN_ENTRY_KEYS.contains(&value);
    if valid {
        return Ok(());
    }
    refuse("desktop entry key", value)
}

/// A link scheme (RFC 3986) or file extension with its MIME type.
pub(crate) fn link(link: &Link) -> Result<(), String> {
    match &link.target {
        LinkTarget::Scheme(scheme) => {
            if !scheme.starts_with(|first: char| first.is_ascii_alphabetic())
                || !is_word(scheme, "+-.")
            {
                return refuse("link scheme", scheme);
            }
        }
        LinkTarget::FileType(extension) => {
            if !is_word(extension, "+-_") {
                return refuse("file extension", extension);
            }
        }
    }
    let is_mime_type = link
        .mime_type
        .split_once('/')
        .is_some_and(|(kind, subtype)| is_word(kind, "-") && is_word(subtype, "+-._"));
    if is_mime_type {
        return Ok(());
    }
    refuse("MIME type", &link.mime_type)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AppDescription;

    #[test]
    fn identifiers_are_safe_file_names_and_registry_keys() {
        for good in ["org.example.demo", "org.example.demo-mail.dev", "a.b_c"] {
            identifier(good).unwrap();
        }
        let long = format!("org.{}", "a".repeat(MAX_IDENTIFIER_LENGTH));
        for bad in [
            "",
            "demo",
            ".demo",
            "org..demo",
            "org.demo.",
            "org/demo.x",
            "..\\demo",
            "org.a b",
            "org.demo\n",
            "-org.demo",
            "org.dämo",
            &long,
        ] {
            assert!(identifier(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn names_are_safe_file_names() {
        for good in ["Demo", "Demo Mail 2", "Dämo & Söhne", "A.B"] {
            name(good).unwrap();
        }
        for bad in [
            "",
            ".Demo",
            "Demo.",
            "Demo ",
            " Demo",
            "a/b",
            "a\\b",
            "a:b",
            "a\nExec=x",
            "a\0b",
            "..",
        ] {
            assert!(name(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn extra_entry_keys_cannot_replace_the_installers_own() {
        for good in [
            "GenericName",
            "Name[de]",
            "X-GNOME-UsesNotifications",
            "Comment[sr@latin]",
        ] {
            entry_key(good).unwrap();
        }
        for bad in [
            "", "Exec", "TryExec", "Hidden", "A=B", "A B", "Name[", "Name[]", "[x]", "A\nB",
        ] {
            assert!(entry_key(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn values_cannot_add_lines_to_the_entry() {
        let app = || AppDescription::new("org.example.demo", "Demo");
        app().check().unwrap();
        for bad in [
            app().comment("one\nExec=evil"),
            app().entry_key("GenericName", "one\rtwo"),
            app().categories(["Network;Evil"]),
            app().scheme("mail to"),
            app().scheme("1mail"),
            app().scheme("a\\b"),
            app().scheme(""),
            app().file_type(".eml", "message/rfc822"),
            app().file_type("e\\ml", "message/rfc822"),
            app().file_type("eml", "message"),
            app().file_type("eml", "message/rfc822;text/html"),
        ] {
            assert!(bad.check().is_err(), "{bad:?}");
        }
    }
}
