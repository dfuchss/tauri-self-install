//! Linux: a desktop entry and icons below the user's data folder. The entry also names the
//! links the app opens. Everything but [`system`] is plain text and files, so its tests run on
//! any Unix.

mod entry;
mod files;
mod program;
#[cfg(target_os = "linux")]
pub(crate) mod system;
