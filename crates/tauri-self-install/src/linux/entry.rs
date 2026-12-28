//! The text of the desktop entry, written and read after the Desktop Entry specification.

use std::path::Path;

use crate::AppDescription;

const GROUP: &str = "[Desktop Entry]";

/// The entry that starts `program`. Its `TryExec` hides it once the program is gone.
pub(crate) fn render(
    app: &AppDescription,
    program: &Path,
    with_icon: bool,
) -> Result<String, String> {
    let program = program
        .to_str()
        .filter(|program| !program.chars().any(char::is_control))
        .ok_or_else(|| {
            format!(
                "The path of {} cannot go into a desktop entry: {}",
                app.name,
                program.display()
            )
        })?;
    // One link per start: tauri-plugin-deep-link reads a link only as the single argument.
    let field_code = if app.links.is_empty() { "" } else { " %u" };
    let mut lines = vec![
        GROUP.to_owned(),
        "Type=Application".to_owned(),
        format!("Name={}", escape_value(&app.name)),
        format!("Exec={}{field_code}", quote_program(program)),
        format!("TryExec={}", escape_value(program)),
        format!("StartupWMClass={}", app.identifier),
        "Terminal=false".to_owned(),
    ];
    if with_icon {
        lines.push(format!("Icon={}", app.identifier));
    }
    if let Some(comment) = &app.comment {
        lines.push(format!("Comment={}", escape_value(comment)));
    }
    if !app.categories.is_empty() {
        lines.push(format!("Categories={};", app.categories.join(";")));
    }
    if !app.links.is_empty() {
        let types: Vec<_> = app.links.iter().map(|link| &*link.mime_type).collect();
        lines.push(format!("MimeType={};", types.join(";")));
    }
    let keys = app.entry_keys.iter();
    lines.extend(keys.map(|(key, value)| format!("{key}={}", escape_value(value))));
    lines.push(String::new());
    Ok(lines.join("\n"))
}

/// The program the entry `text` starts, as its `Exec` says.
pub(crate) fn started_program(text: &str) -> Option<String> {
    value(text, "Exec").and_then(exec_program)
}

/// Whether the entry `text` says that its program opens `mime_type`.
pub(crate) fn opens(text: &str, mime_type: &str) -> bool {
    value(text, "MimeType").is_some_and(|types| {
        types
            .split(';')
            .any(|found| found.trim().eq_ignore_ascii_case(mime_type))
    })
}

/// The raw value of `key` in the entry's main group.
fn value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines()
        .skip_while(|line| line.trim() != GROUP)
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .find_map(|line| {
            let (found, value) = line.split_once('=')?;
            (found.trim_end() == key).then(|| value.trim_start())
        })
}

/// `program` quoted for `Exec`: in double quotes, with `"`, `` ` ``, `$` and `\` escaped by a
/// backslash and `%` doubled; then, as `Exec` is a string value, every backslash doubled again.
fn quote_program(program: &str) -> String {
    let mut quoted = String::from("\"");
    for character in program.chars() {
        match character {
            '"' | '`' | '$' | '\\' => {
                quoted.push('\\');
                quoted.push(character);
            }
            '%' => quoted.push_str("%%"),
            _ => quoted.push(character),
        }
    }
    quoted.push('"');
    escape_value(&quoted)
}

/// A string value: backslashes doubled (no other character the entry writes needs one).
fn escape_value(value: &str) -> String {
    value.replace('\\', "\\\\")
}

/// A string value as it reads: its escapes `\s`, `\n`, `\t`, `\r` and `\\` resolved.
fn unescape_value(value: &str) -> String {
    let mut text = String::with_capacity(value.len());
    let mut characters = value.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            text.push(character);
            continue;
        }
        match characters.next() {
            Some('s') => text.push(' '),
            Some('n') => text.push('\n'),
            Some('t') => text.push('\t'),
            Some('r') => text.push('\r'),
            Some(other) => text.push(other),
            None => text.push('\\'),
        }
    }
    text
}

/// The program an `Exec` value starts: its first argument, quoted or not, with `%%` read as
/// `%`. `None` for an empty or unterminated one.
fn exec_program(value: &str) -> Option<String> {
    let command = unescape_value(value);
    let command = command.trim_start();
    let program = if let Some(quoted) = command.strip_prefix('"') {
        let mut program = String::new();
        let mut characters = quoted.chars();
        loop {
            match characters.next()? {
                '"' => break,
                '\\' => program.push(characters.next()?),
                other => program.push(other),
            }
        }
        program
    } else {
        command.split_whitespace().next()?.to_owned()
    };
    Some(program.replace("%%", "%"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::demo;

    fn exec_line(entry: &str) -> &str {
        entry
            .lines()
            .find_map(|line| line.strip_prefix("Exec="))
            .unwrap()
    }

    #[test]
    fn the_entry_holds_everything_the_app_declares() {
        let program = Path::new("/home/u/My Apps/Demo.AppImage");
        assert_eq!(
            render(&demo(), program, true).unwrap(),
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=Demo Mail\n\
             Exec=\"/home/u/My Apps/Demo.AppImage\" %u\n\
             TryExec=/home/u/My Apps/Demo.AppImage\n\
             StartupWMClass=org.example.demo\n\
             Terminal=false\n\
             Icon=org.example.demo\n\
             Comment=A small mail client\n\
             Categories=Network;Email;\n\
             MimeType=x-scheme-handler/mailto;message/rfc822;\n\
             GenericName=Mail Client\n"
        );
        assert!(render(&demo(), Path::new("/a\nb"), true).is_err());
    }

    #[test]
    fn a_plain_app_takes_no_links() {
        let app = AppDescription::new("org.example.demo", "Demo");
        let entry = render(&app, Path::new("/opt/demo"), false).unwrap();
        assert_eq!(exec_line(&entry), "\"/opt/demo\"");
        for key in ["MimeType", "Icon", "Comment", "Categories"] {
            assert!(!entry.contains(key), "{key}");
        }
    }

    #[test]
    fn quoting_survives_special_characters() {
        let program = "/a b/\"q\"/`t`/$v/back\\slash/50%/demo";
        let entry = render(&demo(), Path::new(program), true).unwrap();
        assert_eq!(
            exec_line(&entry),
            r#""/a b/\\"q\\"/\\`t\\`/\\$v/back\\\\slash/50%%/demo" %u"#
        );
        assert_eq!(started_program(&entry).unwrap(), program);
    }

    #[test]
    fn the_program_is_the_first_argument_of_exec() {
        for (value, program) in [
            ("/home/u/bin/demo %u", Some("/home/u/bin/demo")),
            ("  demo", Some("demo")),
            // `\s` is a space, which separates arguments unless quoted.
            (r"/my\sapps/demo %u", Some("/my")),
            (r#""/my\sapps/demo" %u"#, Some("/my apps/demo")),
            (r#""/a \\"b" %u"#, Some("/a \"b")),
            ("", None),
            ("\"/unterminated", None),
        ] {
            assert_eq!(exec_program(value).as_deref(), program, "{value}");
        }
    }

    #[test]
    fn only_the_main_group_and_the_exact_key_count() {
        let text = "[Desktop Entry]\nExecX=/wrong\nExec[de]=/wrong\nExec = /opt/demo %u\n\
                    MimeType=text/html; X-Scheme-Handler/mailto\n\
                    [Desktop Action new]\nExec=/other\nMimeType=text/plain;\n";
        assert_eq!(started_program(text).unwrap(), "/opt/demo");
        assert!(opens(text, "x-scheme-handler/mailto") && opens(text, "text/html"));
        assert!(!opens(text, "text/plain") && !opens(text, "x-scheme-handler/mail"));
        assert_eq!(started_program("[Desktop Entry]\nExecX=/wrong\n"), None);
    }
}
