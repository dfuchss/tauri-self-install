//! The installer's state as a Leptos context, and the actions the UI asks for.

use leptos::ev;
use leptos::prelude::*;
use serde::Serialize;
use tauri_self_install_protocol::{
    INVOKE_GET_STATE, INVOKE_INSTALL, INVOKE_MAKE_DEFAULT, INVOKE_MOVE_TO_APPLICATIONS,
    INVOKE_UNINSTALL, InstallState, LinkTarget,
};

use crate::bridge;

/// What the user asks the installer to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Add the app to the menu and register its links, or update both.
    Install,
    /// Remove both.
    Uninstall,
    /// Make the app the default; on Windows this opens the settings.
    MakeDefault(LinkTarget),
    /// Move the app to Applications (macOS); it quits and starts again.
    MoveToApplications,
}

/// The installer: its state, the message of the last failure and whether an action runs.
#[derive(Clone, Copy)]
pub struct SelfInstall {
    state: RwSignal<Option<InstallState>>,
    error: RwSignal<Option<String>>,
    busy: RwSignal<bool>,
    online: bool,
}

#[derive(Serialize)]
struct MakeDefaultArguments {
    target: LinkTarget,
}

/// Provides the installer to this component and its children, unless an ancestor did. Its state
/// is `None` until the backend has answered, and it is read again whenever the window gets the
/// focus: the user may have changed a default elsewhere.
pub fn provide_self_install() {
    if use_context::<SelfInstall>().is_some() {
        return;
    }
    let install = SelfInstall::new(bridge::available());
    install.load();
    let focus = window_event_listener(ev::focus, move |_| install.load());
    on_cleanup(move || focus.remove());
    provide_context(install);
}

/// Provides an installer that shows `state` and never talks to the backend, for demo pages.
pub fn provide_offline_self_install(state: InstallState) {
    let install = SelfInstall::new(false);
    install.state.set(Some(state));
    provide_context(install);
}

/// The installer provided by [`provide_self_install`] or [`provide_offline_self_install`].
///
/// # Panics
///
/// If no ancestor component provided it.
#[must_use]
pub fn use_self_install() -> SelfInstall {
    expect_context::<SelfInstall>()
}

impl SelfInstall {
    fn new(online: bool) -> Self {
        SelfInstall {
            state: RwSignal::new(None),
            error: RwSignal::new(None),
            busy: RwSignal::new(false),
            online,
        }
    }

    /// What the app offers and what is installed; `None` while unknown.
    #[must_use]
    pub fn state(self) -> ReadSignal<Option<InstallState>> {
        self.state.read_only()
    }

    /// Why the last action failed, for the user.
    #[must_use]
    pub fn error(self) -> ReadSignal<Option<String>> {
        self.error.read_only()
    }

    /// Whether an action is running.
    #[must_use]
    pub fn busy(self) -> ReadSignal<bool> {
        self.busy.read_only()
    }

    /// Reads the state, unless an action is about to answer it.
    fn load(self) {
        if !self.online || self.busy.get_untracked() {
            return;
        }
        leptos::task::spawn_local(async move {
            let state = bridge::invoke(INVOKE_GET_STATE, ()).await;
            if self.busy.try_get_untracked() == Some(false) {
                self.show(state);
            }
        });
    }

    /// Carries out `action`; the result shows in [`state`](Self::state) and
    /// [`error`](Self::error). One at a time: does nothing while another one runs.
    pub fn run(self, action: Action) {
        if !self.online || self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.error.set(None);
        leptos::task::spawn_local(async move {
            match action {
                Action::Install => self.show(bridge::invoke(INVOKE_INSTALL, ()).await),
                Action::Uninstall => self.show(bridge::invoke(INVOKE_UNINSTALL, ()).await),
                Action::MakeDefault(target) => {
                    let arguments = MakeDefaultArguments { target };
                    self.show(bridge::invoke(INVOKE_MAKE_DEFAULT, arguments).await);
                }
                Action::MoveToApplications => {
                    if let Err(message) =
                        bridge::invoke::<()>(INVOKE_MOVE_TO_APPLICATIONS, ()).await
                    {
                        let _ = self.error.try_set(Some(message));
                    }
                }
            }
            let _ = self.busy.try_set(false);
        });
    }

    /// Shows the new state, or the error with the old state. The section may be gone by now.
    fn show(self, result: Result<InstallState, String>) {
        let _ = match result {
            Ok(state) => self.state.try_set(Some(state)).map(|_| ()),
            Err(message) => self.error.try_set(Some(message)).map(|_| ()),
        };
    }
}
