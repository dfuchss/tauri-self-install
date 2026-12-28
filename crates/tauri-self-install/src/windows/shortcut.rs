//! Shell shortcuts (`.lnk` files) that start a program under an application user model id, so
//! Windows names notifications and taskbar buttons after the app.

#![expect(unsafe_code, reason = "calls the shell's COM objects")]

use std::path::{Path, PathBuf};

use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PropVariantClear};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ,
};
use windows::Win32::System::Variant::VT_LPWSTR;
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::{IShellLinkW, SHStrDupW, ShellLink};
use windows::core::{HSTRING, Interface as _};

use super::com::ComScope;

/// The longest path Windows uses, in UTF-16 units.
const MAX_LONG_PATH: usize = 32_768;

fn new_shell_link() -> windows::core::Result<IShellLinkW> {
    // SAFETY: `ShellLink` is the class id of the shell's link object, which implements
    // `IShellLinkW`; COM is initialised by the caller's `ComScope`.
    unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }
}

/// Writes the shortcut `link` (replacing one that is there) that starts `target` under the
/// application user model id `app_id`.
pub(crate) fn write_shortcut(
    link: &Path,
    target: &Path,
    app_id: &str,
) -> windows::core::Result<()> {
    let _com = ComScope::enter()?;
    let shell_link = new_shell_link()?;
    let mut app_id = string_value(app_id)?;
    // SAFETY: the strings are valid null-terminated UTF-16 for the duration of each call, the
    // property key is a static and `app_id` a valid `PROPVARIANT`, which `SetValue` copies.
    let saved = unsafe { save(&shell_link, link, target, &app_id) };
    // SAFETY: `app_id` comes from `string_value` and is cleared once.
    unsafe { PropVariantClear(&raw mut app_id)? };
    saved
}

/// # Safety
///
/// `app_id` is a valid `PROPVARIANT`.
unsafe fn save(
    shell_link: &IShellLinkW,
    link: &Path,
    target: &Path,
    app_id: &PROPVARIANT,
) -> windows::core::Result<()> {
    // SAFETY: the strings outlive their calls; `app_id` is valid as the caller promises.
    unsafe {
        shell_link.SetPath(&HSTRING::from(target.as_os_str()))?;
        let store: IPropertyStore = shell_link.cast()?;
        store.SetValue(&PKEY_AppUserModel_ID, app_id)?;
        store.Commit()?;
        shell_link
            .cast::<IPersistFile>()?
            .Save(&HSTRING::from(link.as_os_str()), true)
    }
}

/// A `VT_LPWSTR` value holding a COM allocated copy of `text`, as `InitPropVariantFromString`
/// makes it (the shell expects the string on the COM heap); clear it with `PropVariantClear`.
fn string_value(text: &str) -> windows::core::Result<PROPVARIANT> {
    // SAFETY: the string is valid null-terminated UTF-16 for the duration of the call.
    let copy = unsafe { SHStrDupW(&HSTRING::from(text))? };
    let mut value = PROPVARIANT::default();
    // SAFETY: writing the plain fields of a zeroed `PROPVARIANT` makes it a valid `VT_LPWSTR`
    // that owns `copy`.
    unsafe {
        let fields = &mut value.Anonymous.Anonymous;
        fields.vt = VT_LPWSTR;
        fields.Anonymous.pwszVal = copy;
    }
    Ok(value)
}

/// The program the shortcut `link` starts; `None` if it starts no file.
pub(crate) fn shortcut_target(link: &Path) -> windows::core::Result<Option<PathBuf>> {
    let _com = ComScope::enter()?;
    let shell_link = new_shell_link()?;
    let mut target = vec![0_u16; MAX_LONG_PATH];
    // SAFETY: the path is valid null-terminated UTF-16 during the call, `target` is a
    // writable buffer whose length `GetPath` receives, and no find data is asked for.
    unsafe {
        shell_link
            .cast::<IPersistFile>()?
            .Load(&HSTRING::from(link.as_os_str()), STGM_READ)?;
        shell_link.GetPath(&mut target, std::ptr::null_mut(), 0)?;
    }
    let length = target.iter().position(|&unit| unit == 0).unwrap_or(0);
    Ok((length > 0).then(|| String::from_utf16_lossy(&target[..length]).into()))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The application user model id of the shortcut `link`.
    pub(crate) fn shortcut_app_id(link: &Path) -> Option<String> {
        let _com = ComScope::enter().unwrap();
        let shell_link = new_shell_link().unwrap();
        // SAFETY: the path outlives the call and the property key is a static. `vt` says which
        // union field of the returned value is valid; a `VT_LPWSTR` holds a null-terminated
        // string (or null), read before `PropVariantClear` frees it.
        unsafe {
            let file: IPersistFile = shell_link.cast().unwrap();
            file.Load(&HSTRING::from(link.as_os_str()), STGM_READ)
                .unwrap();
            let store: IPropertyStore = shell_link.cast().unwrap();
            let mut value = store.GetValue(&PKEY_AppUserModel_ID).unwrap();
            let fields = &value.Anonymous.Anonymous;
            let text = fields.Anonymous.pwszVal;
            let app_id = (fields.vt == VT_LPWSTR && !text.is_null())
                .then(|| String::from_utf16_lossy(text.as_wide()));
            PropVariantClear(&raw mut value).unwrap();
            app_id
        }
    }

    #[test]
    fn a_missing_shortcut_is_an_error() {
        let root = tempfile::tempdir().unwrap();
        assert!(shortcut_target(&root.path().join("missing.lnk")).is_err());
    }
}
