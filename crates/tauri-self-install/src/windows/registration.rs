//! The registration as a program for links and files, below `HKEY_CURRENT_USER\Software`:
//!
//! - `Classes\<identifier>.Link` and `Classes\<identifier>.Document`: how the app is started.
//! - `<identifier>\Capabilities`: which schemes and extensions it opens.
//! - `RegisteredApplications`: the app's name with the path of its capabilities.
//! - `Classes\.<extension>\OpenWithProgids`: offers the app in "Open with".
//!
//! With that Windows lists the app in the settings for default apps. The keys of the schemes
//! and extensions themselves, which other apps share, keep their values.

use std::path::Path;

use tauri_self_install_protocol::LinkTarget;
use windows_registry::{CURRENT_USER, Key};

use crate::AppDescription;
use crate::fs::same_file;

type Result<T> = windows_registry::Result<T>;

/// The registration of an app below the key `root`.
pub(crate) struct Registration<'a> {
    app: &'a AppDescription,
    root: String,
}

impl<'a> Registration<'a> {
    /// The real one of the current user.
    pub(crate) fn of_user(app: &'a AppDescription) -> Self {
        Registration {
            app,
            root: "Software".to_owned(),
        }
    }

    /// The class that starts the app for `target`.
    pub(crate) fn program_id(&self, target: &LinkTarget) -> String {
        match target {
            LinkTarget::Scheme(_) => self.link_class(),
            LinkTarget::FileType(_) => self.document_class(),
        }
    }

    fn link_class(&self) -> String {
        format!("{}.Link", self.app.identifier)
    }

    fn document_class(&self) -> String {
        format!("{}.Document", self.app.identifier)
    }

    fn class_key(&self, class: &str) -> String {
        format!(r"{}\Classes\{class}", self.root)
    }

    fn open_with_key(&self, extension: &str) -> String {
        self.class_key(&format!(r"{extension}\OpenWithProgids"))
    }

    fn app_key(&self) -> String {
        format!(r"{}\{}", self.root, self.app.identifier)
    }

    fn capabilities_key(&self) -> String {
        format!(r"{}\Capabilities", self.app_key())
    }

    fn registered_applications_key(&self) -> String {
        format!(r"{}\RegisteredApplications", self.root)
    }

    /// Whether Windows knows that `executable` opens `target`.
    pub(crate) fn is_registered(&self, target: &LinkTarget, executable: &Path) -> bool {
        let class = self.program_id(target);
        let (associations, name) = association(target);
        let associations = format!(r"{}\{associations}", self.capabilities_key());
        let command = value(
            &format!(r"{}\shell\open\command", self.class_key(&class)),
            "",
        );
        self.is_listed()
            && value(&associations, &name).as_deref() == Some(&class)
            && command
                .as_deref()
                .and_then(started_program)
                .is_some_and(|program| same_file(Path::new(program), executable))
    }

    /// Whether the app's name in `RegisteredApplications` stands for this app.
    fn is_listed(&self) -> bool {
        value(&self.registered_applications_key(), &self.app.name).as_deref()
            == Some(&self.capabilities_key())
    }

    /// Registers `executable` for every link the app declares, and for no other.
    pub(crate) fn write(&self, executable: &Path) -> std::result::Result<(), String> {
        if self.app.links.is_empty() {
            return self.remove();
        }
        let command = command_line(executable)?;
        self.remove()?;
        if value(&self.registered_applications_key(), &self.app.name).is_some() {
            return Err(format!(
                "Another app called {} is registered already.",
                self.app.name
            ));
        }
        self.write_keys(&command, &icon_of(executable))
            .map_err(|error| format!("Cannot register {}: {error}", self.app.name))
    }

    fn write_keys(&self, command: &str, icon: &str) -> Result<()> {
        let app = self.app;
        let has = |wanted: fn(&LinkTarget) -> bool| app.links.iter().any(|l| wanted(&l.target));
        if has(|target| matches!(target, LinkTarget::Scheme(_))) {
            let class = self.write_class(&self.link_class(), command, icon)?;
            class.set_string("", format!("URL:{}", app.name))?;
            class.set_string("URL Protocol", "")?;
        }
        if has(|target| matches!(target, LinkTarget::FileType(_))) {
            let class = self.write_class(&self.document_class(), command, icon)?;
            class.set_string("", &app.name)?;
        }
        let capabilities = CURRENT_USER.create(self.capabilities_key())?;
        capabilities.set_string("ApplicationName", &app.name)?;
        // Windows leaves out an app without a description.
        let description = app.comment.as_ref().unwrap_or(&app.name);
        capabilities.set_string("ApplicationDescription", description)?;
        capabilities.set_string("ApplicationIcon", icon)?;
        for link in &app.links {
            let class = self.program_id(&link.target);
            let (associations, name) = association(&link.target);
            capabilities
                .create(associations)?
                .set_string(&name, &class)?;
            if matches!(link.target, LinkTarget::FileType(_)) {
                let open_with = CURRENT_USER.create(self.open_with_key(&name))?;
                open_with.set_string(&class, "")?;
            }
        }
        // Last, so Windows never reads half of it.
        CURRENT_USER
            .create(self.registered_applications_key())?
            .set_string(&app.name, self.capabilities_key())
    }

    fn write_class(&self, class: &str, command: &str, icon: &str) -> Result<Key> {
        let class = CURRENT_USER.create(self.class_key(class))?;
        class.create("DefaultIcon")?.set_string("", icon)?;
        class
            .create(r"shell\open\command")?
            .set_string("", command)?;
        Ok(class)
    }

    /// Removes what [`write`](Self::write) wrote, also for links an older version declared.
    pub(crate) fn remove(&self) -> std::result::Result<(), String> {
        self.remove_keys()
            .map_err(|error| format!("Cannot unregister {}: {error}", self.app.name))
    }

    fn remove_keys(&self) -> Result<()> {
        if self.is_listed() {
            CURRENT_USER
                .create(self.registered_applications_key())?
                .remove_value(&self.app.name)?;
        }
        for extension in self.registered_extensions()? {
            let open_with = self.open_with_key(&extension);
            if value(&open_with, &self.document_class()).is_some() {
                CURRENT_USER
                    .create(&open_with)?
                    .remove_value(self.document_class())?;
                remove_if_empty(&open_with)?;
                remove_if_empty(&self.class_key(&extension))?;
            }
        }
        remove_tree(&self.capabilities_key())?;
        // The app may keep other things there.
        remove_if_empty(&self.app_key())?;
        remove_tree(&self.class_key(&self.link_class()))?;
        remove_tree(&self.class_key(&self.document_class()))
    }

    /// The extensions (with the dot) in the registered capabilities.
    fn registered_extensions(&self) -> Result<Vec<String>> {
        match open(&format!(r"{}\FileAssociations", self.capabilities_key())) {
            Some(associations) => Ok(associations.values()?.map(|(name, _)| name).collect()),
            None => Ok(Vec::new()),
        }
    }
}

/// The key below the capabilities and the value name that stand for `target`.
fn association(target: &LinkTarget) -> (&'static str, String) {
    match target {
        LinkTarget::Scheme(scheme) => ("UrlAssociations", scheme.clone()),
        LinkTarget::FileType(extension) => ("FileAssociations", format!(".{extension}")),
    }
}

/// The command that starts `executable` with a link. The quotes keep a path with spaces and the
/// link, which comes from a stranger, one argument each. Windows replaces `%1` anywhere in the
/// command and knows no escape for it, so a path with `%` is refused.
fn command_line(executable: &Path) -> std::result::Result<String, String> {
    executable
        .to_str()
        .filter(|path| !path.contains(['"', '%']) && !path.chars().any(char::is_control))
        .map(|path| format!(r#""{path}" "%1""#))
        .ok_or_else(|| {
            format!(
                "Windows cannot open links with a program at {}. Move it to another folder.",
                executable.display()
            )
        })
}

/// The program that a command written by [`command_line`] starts.
fn started_program(command: &str) -> Option<&str> {
    command
        .strip_prefix('"')?
        .split_once('"')
        .map(|(path, _)| path)
}

/// The first icon of `executable`.
fn icon_of(executable: &Path) -> String {
    format!("\"{}\",0", executable.display())
}

/// The key at `path`, if there is one.
fn open(path: &str) -> Option<Key> {
    CURRENT_USER.open(path).ok()
}

/// The text in the value `name` of the key at `path`, if there is one.
fn value(path: &str, name: &str) -> Option<String> {
    open(path)?.get_string(name).ok()
}

fn remove_tree(path: &str) -> Result<()> {
    match open(path) {
        Some(_) => CURRENT_USER.remove_tree(path),
        None => Ok(()),
    }
}

/// Removes the key at `path` if it holds neither keys nor values.
fn remove_if_empty(path: &str) -> Result<()> {
    let is_empty = match open(path) {
        Some(key) => key.keys()?.next().is_none() && key.values()?.next().is_none(),
        None => false,
    };
    if is_empty {
        return CURRENT_USER.remove_tree(path);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::app::tests::demo;

    /// A key of its own below `Software` in place of the user's real ones; removed at the end.
    struct TestRoot(String);

    impl TestRoot {
        fn new(test: &str) -> TestRoot {
            let id = std::process::id();
            TestRoot(format!(r"Software\tauri-self-install-test-{id}-{test}"))
        }

        fn registration<'a>(&self, app: &'a AppDescription) -> Registration<'a> {
            Registration {
                app,
                root: self.0.clone(),
            }
        }

        fn value(&self, path: &str, name: &str) -> Option<String> {
            value(&format!(r"{}\{path}", self.0), name)
        }

        fn set(&self, path: &str, name: &str, text: &str) {
            let key = CURRENT_USER.create(format!(r"{}\{path}", self.0)).unwrap();
            key.set_string(name, text).unwrap();
        }
    }

    impl Drop for TestRoot {
        fn drop(&mut self) {
            remove_tree(&self.0).unwrap();
        }
    }

    fn executable() -> PathBuf {
        PathBuf::from(r"C:\My Programs\Demo.exe")
    }

    fn mailto() -> LinkTarget {
        LinkTarget::Scheme("mailto".into())
    }

    fn eml() -> LinkTarget {
        LinkTarget::FileType("eml".into())
    }

    #[test]
    fn registers_the_declared_links() {
        let (root, app) = (TestRoot::new("write"), demo());
        let registration = root.registration(&app);
        assert!(!registration.is_registered(&mailto(), &executable()));
        registration.write(&executable()).unwrap();
        assert!(registration.is_registered(&mailto(), &executable()));
        assert!(registration.is_registered(&eml(), &executable()));
        let other = Path::new(r"C:\Other\Demo.exe");
        assert!(!registration.is_registered(&mailto(), other));

        let link = r"Classes\org.example.demo.Link";
        assert_eq!(root.value(link, "URL Protocol").as_deref(), Some(""));
        assert_eq!(
            root.value(&format!(r"{link}\shell\open\command"), "")
                .as_deref(),
            Some(r#""C:\My Programs\Demo.exe" "%1""#)
        );
        let capabilities = r"org.example.demo\Capabilities";
        assert_eq!(
            root.value(&format!(r"{capabilities}\UrlAssociations"), "mailto")
                .as_deref(),
            Some("org.example.demo.Link")
        );
        assert_eq!(
            root.value("RegisteredApplications", "Demo Mail"),
            Some(format!(r"{}\{capabilities}", root.0))
        );
        // The keys other apps share keep their values.
        assert_eq!(root.value(r"Classes\mailto", ""), None);
        assert_eq!(root.value(r"Classes\.eml", ""), None);
    }

    #[test]
    fn removing_leaves_everything_of_others() {
        let (root, app) = (TestRoot::new("remove"), demo());
        root.set("RegisteredApplications", "Other", "theirs");
        root.set(r"Classes\.eml", "", "Other.Document");
        root.set(r"Classes\.eml\OpenWithProgids", "Other.Document", "");
        root.set("org.example.demo", "Setting", "of the app");
        let registration = root.registration(&app);
        registration.write(&executable()).unwrap();
        registration.remove().unwrap();
        assert!(!registration.is_registered(&mailto(), &executable()));

        for class in ["Link", "Document"] {
            assert!(open(&registration.class_key(&format!("org.example.demo.{class}"))).is_none());
        }
        assert!(open(&registration.capabilities_key()).is_none());
        assert_eq!(root.value("RegisteredApplications", "Demo Mail"), None);
        let open_with = r"Classes\.eml\OpenWithProgids";
        assert_eq!(root.value(open_with, "org.example.demo.Document"), None);

        assert!(root.value("RegisteredApplications", "Other").is_some());
        assert_eq!(
            root.value(r"Classes\.eml", "").as_deref(),
            Some("Other.Document")
        );
        assert!(root.value(open_with, "Other.Document").is_some());
        assert!(root.value("org.example.demo", "Setting").is_some());
        registration.remove().unwrap();
    }

    #[test]
    fn removing_leaves_no_empty_keys() {
        let (root, app) = (TestRoot::new("empty"), demo());
        let registration = root.registration(&app);
        registration.write(&executable()).unwrap();
        registration.remove().unwrap();
        assert!(open(&registration.app_key()).is_none());
        assert!(open(&registration.class_key(".eml")).is_none());
    }

    #[test]
    fn a_new_version_drops_links_it_no_longer_declares() {
        let (root, app) = (TestRoot::new("update"), demo());
        root.registration(&app).write(&executable()).unwrap();
        let newer = AppDescription::new("org.example.demo", "Demo Mail").scheme("mailto");
        let registration = root.registration(&newer);
        registration.write(&executable()).unwrap();
        assert!(registration.is_registered(&mailto(), &executable()));
        assert!(!registration.is_registered(&eml(), &executable()));
        assert!(open(&registration.class_key(".eml")).is_none());
    }

    #[test]
    fn an_app_without_links_registers_nothing() {
        let (root, app) = (TestRoot::new("none"), demo());
        root.registration(&app).write(&executable()).unwrap();
        let plain = AppDescription::new("org.example.demo", "Demo Mail");
        let odd_path = Path::new(r"C:\100%\Demo.exe");
        root.registration(&plain).write(odd_path).unwrap();
        assert!(!root.registration(&app).is_listed());
        assert!(open(&root.registration(&app).app_key()).is_none());
    }

    #[test]
    fn an_app_of_the_same_name_is_not_replaced() {
        let (root, app) = (TestRoot::new("name"), demo());
        root.set("RegisteredApplications", "Demo Mail", "theirs");
        let registration = root.registration(&app);
        assert!(registration.write(&executable()).is_err());
        registration.remove().unwrap();
        let theirs = root.value("RegisteredApplications", "Demo Mail");
        assert_eq!(theirs.as_deref(), Some("theirs"));
    }

    #[test]
    fn paths_that_would_break_the_command_are_refused() {
        for path in [r"C:\100%1\Demo.exe", "C:\\a\"b\\Demo.exe", "C:\\a\nb.exe"] {
            assert!(command_line(Path::new(path)).is_err(), "{path}");
        }
        let command = command_line(&executable()).unwrap();
        assert_eq!(started_program(&command), executable().to_str());
        assert_eq!(started_program("demo.exe %1"), None);
    }
}
