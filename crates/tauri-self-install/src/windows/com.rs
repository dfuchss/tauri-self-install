//! COM on the calling thread, and the strings it hands out.

#![expect(unsafe_code, reason = "calls the COM functions of Windows")]

use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::core::PWSTR;

/// COM on the calling thread for as long as it lives.
pub(crate) struct ComScope {
    /// Whether this scope initialised COM and has to uninitialise it again.
    initialised: bool,
}

impl ComScope {
    pub(crate) fn enter() -> windows::core::Result<ComScope> {
        // SAFETY: no reserved pointer is passed; every successful call is balanced by
        // `CoUninitialize` in `drop` on the same thread (callers keep the scope on the stack).
        let result = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if result == RPC_E_CHANGED_MODE {
            // The thread already joined the multi-threaded apartment, where COM works as well.
            return Ok(ComScope { initialised: false });
        }
        result.ok()?;
        Ok(ComScope { initialised: true })
    }
}

impl Drop for ComScope {
    fn drop(&mut self) {
        if self.initialised {
            // SAFETY: balances the successful `CoInitializeEx` of `enter` on this thread.
            unsafe { CoUninitialize() };
        }
    }
}

/// The text of `string`, which is freed.
///
/// # Safety
///
/// `string` is null-terminated UTF-16 from the COM allocator that nothing else uses or frees.
pub(crate) unsafe fn take_string(string: PWSTR) -> String {
    // SAFETY: as the caller promises.
    unsafe {
        let text = String::from_utf16_lossy(string.as_wide());
        CoTaskMemFree(Some(string.0.cast_const().cast()));
        text
    }
}
