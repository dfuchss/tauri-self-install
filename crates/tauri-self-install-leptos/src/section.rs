//! The ready-made settings section.

use leptos::prelude::*;
use tauri_self_install_protocol::{InstallState, LinkState, LinkStatus, MenuEntryState, System};

use crate::labels::Labels;
use crate::state::{Action, SelfInstall, provide_self_install, use_self_install};

/// The section: a row for the menu entry, one per link scheme and file type, and one for the
/// move to Applications, each only where the app offers it. Renders nothing while the state is
/// unknown or when there is nothing to offer (a development build, say).
///
/// Styling hooks (stable class names): `install-title`, `form`, `frow`, `flabel`, `fctl`,
/// `install-state` (with `ready`), `install-actions`, `btn` (with `primary`), `note` (with
/// `error`).
#[component]
#[expect(
    clippy::must_use_candidate,
    reason = "the component macro generates the function; it cannot be annotated"
)]
pub fn SelfInstallSection(
    /// The texts; default: English, for an app called "The app".
    #[prop(optional)]
    labels: Labels,
) -> impl IntoView {
    provide_self_install();
    let install = use_self_install();
    let labels = StoredValue::new(labels);
    // Reading the state again on every focus must not rebuild rows that did not change.
    let state = Memo::new(move |_| install.state().get().unwrap_or_default());
    view! {
        <Show when=move || state.with(InstallState::offers_anything)>
            <h2 class="install-title">{move || labels.with_value(|labels| labels.title.clone())}</h2>
            <div class="form">
                {move || state.with(|state| rows(install, labels, state))}
            </div>
        </Show>
        {move || install.error().get().map(|message| view! {
            <div class="note error" role="alert">{message}</div>
        })}
    }
}

fn rows(
    install: SelfInstall,
    labels: StoredValue<Labels>,
    state: &InstallState,
) -> impl IntoView + use<> {
    labels.with_value(|labels| {
        let menu = state
            .menu_entry
            .as_ref()
            .map(|entry| menu_row(install, labels, state, entry));
        let links = state
            .links
            .iter()
            .map(|link| link_row(install, labels, state.system, link))
            .collect_view();
        let applications = state
            .can_move_to_applications
            .then(|| applications_row(install, labels));
        view! { {menu} {links} {applications} }
    })
}

fn menu_row(
    install: SelfInstall,
    labels: &Labels,
    state: &InstallState,
    entry: &MenuEntryState,
) -> impl IntoView + use<> {
    let is_there = *entry != MenuEntryState::NotInstalled;
    let install_label = if is_there {
        &labels.update
    } else {
        &labels.install
    };
    let install_button = state
        .needs_install()
        .then(|| button(install, install_label, true, Action::Install));
    let uninstall_button =
        is_there.then(|| button(install, &labels.uninstall, false, Action::Uninstall));
    row(
        labels.menu_entry.clone(),
        labels.menu_entry_text(state.system, entry),
        *entry == MenuEntryState::Installed,
        view! { {install_button} {uninstall_button} },
    )
}

fn link_row(
    install: SelfInstall,
    labels: &Labels,
    system: System,
    link: &LinkState,
) -> impl IntoView + use<> {
    let label = match system {
        System::Windows => &labels.open_settings,
        System::Linux | System::MacOs => &labels.make_default,
    };
    let can_change = matches!(link.status, LinkStatus::Registered | LinkStatus::Unknown);
    let make_default = can_change.then(|| {
        let action = Action::MakeDefault(link.target.clone());
        button(install, label, false, action)
    });
    row(
        labels.link_name(&link.target),
        labels.link_text(link),
        link.status == LinkStatus::Default,
        make_default,
    )
}

fn applications_row(install: SelfInstall, labels: &Labels) -> impl IntoView + use<> {
    let label = &labels.move_to_applications;
    row(
        labels.applications.clone(),
        labels.fill(&labels.not_in_applications, &[]),
        false,
        button(install, label, true, Action::MoveToApplications),
    )
}

/// A labelled row of the form with its text and buttons.
fn row(label: String, text: String, ready: bool, buttons: impl IntoView) -> impl IntoView {
    view! {
        <div class="frow">
            <span class="flabel">{label}</span>
            <div class="fctl">
                <span class="install-state" class:ready=ready role="status">{text}</span>
                <div class="install-actions">{buttons}</div>
            </div>
        </div>
    }
}

fn button(
    install: SelfInstall,
    label: &str,
    primary: bool,
    action: Action,
) -> impl IntoView + use<> {
    let label = label.to_owned();
    view! {
        <button type="button" class="btn" class:primary=primary
            disabled=move || install.busy().get()
            on:click=move |_| install.run(action.clone())>
            {label}
        </button>
    }
}
