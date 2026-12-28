//! The user's default apps. Windows tells them, but lets only the user change them.

#![expect(unsafe_code, reason = "calls the shell functions of Windows")]

use std::fmt::Write as _;

use tauri_self_install_protocol::{LinkStatus, LinkTarget};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_ASSOCIATION, WIN32_ERROR};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Shell::{
    AL_EFFECTIVE, AT_FILEEXTENSION, AT_URLPROTOCOL, ApplicationAssociationRegistration,
    IApplicationAssociationRegistration, SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify,
    ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, w};

use super::com::{ComScope, take_string};

/// `ShellExecuteW` returns more than this if it worked.
const SHELL_EXECUTE_ERROR_LIMIT: isize = 32;

/// Whether the class `program_id` of the app, which is registered for `target`, is the default.
pub(crate) fn status(target: &LinkTarget, program_id: &str) -> LinkStatus {
    match default_class(target) {
        Ok(class) if class == program_id => LinkStatus::Default,
        Ok(_) => LinkStatus::Registered,
        Err(error)
            if [ERROR_NO_ASSOCIATION, ERROR_FILE_NOT_FOUND]
                .map(WIN32_ERROR::to_hresult)
                .contains(&error.code()) =>
        {
            LinkStatus::Registered
        }
        Err(_) => LinkStatus::Unknown,
    }
}

/// The class that opens `target` for the user.
fn default_class(target: &LinkTarget) -> windows::core::Result<String> {
    let (query, kind) = match target {
        LinkTarget::Scheme(scheme) => (scheme.clone(), AT_URLPROTOCOL),
        LinkTarget::FileType(extension) => (format!(".{extension}"), AT_FILEEXTENSION),
    };
    let _com = ComScope::enter()?;
    // SAFETY: COM is initialised, the class id implements the interface, the query outlives the
    // call and the returned string belongs to the caller.
    unsafe {
        let associations: IApplicationAssociationRegistration = CoCreateInstance(
            &ApplicationAssociationRegistration,
            None,
            CLSCTX_INPROC_SERVER,
        )?;
        associations
            .QueryCurrentDefault(&HSTRING::from(query), kind, AL_EFFECTIVE)
            .map(|class| take_string(class))
    }
}

/// Tells the shell to read the programs for links and files again.
pub(crate) fn announce_changed_links() {
    // SAFETY: this event takes no items.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

/// Opens the page of the app registered as `name` in the settings for default apps. Windows
/// before 11 shows the general page.
pub(crate) fn open_settings(name: &str) -> Result<(), String> {
    let cannot = |error: String| format!("Cannot open the Windows settings: {error}");
    let _com = ComScope::enter().map_err(|error| cannot(error.to_string()))?;
    // SAFETY: the strings outlive the call; no window, parameters or folder are given.
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(settings_uri(name)),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize > SHELL_EXECUTE_ERROR_LIMIT {
        return Ok(());
    }
    Err(cannot(format!("error {}", result.0 as isize)))
}

/// The address of the settings page, with `name` percent-encoded.
fn settings_uri(name: &str) -> String {
    let mut uri = "ms-settings:defaultapps?registeredAppUser=".to_owned();
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            // Writing to a string cannot fail.
            let _ = write!(uri, "%{byte:02X}");
        }
    }
    uri
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_page_gets_the_encoded_name() {
        assert_eq!(
            settings_uri("Dämo & Mail"),
            "ms-settings:defaultapps?registeredAppUser=D%C3%A4mo%20%26%20Mail"
        );
    }

    /// Only asks; the defaults of the machine stay as they are.
    #[test]
    fn another_apps_default_is_not_ours() {
        for target in [
            LinkTarget::FileType("txt".into()),
            LinkTarget::Scheme("x-self-install-test".into()),
        ] {
            let status = status(&target, "org.example.demo.Document");
            assert_eq!(status, LinkStatus::Registered, "{target:?}");
        }
    }
}
