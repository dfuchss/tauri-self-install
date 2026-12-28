//! Minimal bridge to `window.__TAURI__` (the app sets `withGlobalTauri`).

use js_sys::{Promise, Reflect};
use serde::Serialize;
use serde::de::DeserializeOwned;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["__TAURI__", "core"], js_name = invoke, catch)]
    fn invoke_raw(command: &str, args: JsValue) -> Result<Promise, JsValue>;
}

/// Whether the page runs inside a Tauri window (and not in a plain browser).
pub(crate) fn available() -> bool {
    web_sys::window()
        .and_then(|window| Reflect::get(&window, &JsValue::from_str("__TAURI__")).ok())
        .is_some_and(|tauri| !tauri.is_undefined() && !tauri.is_null())
}

/// Calls the backend command `command`. `Err` carries the backend's message or a description
/// of the transport failure.
pub(crate) async fn invoke<R: DeserializeOwned>(
    command: &str,
    arguments: impl Serialize,
) -> Result<R, String> {
    let serializer = serde_wasm_bindgen::Serializer::json_compatible();
    let arguments = arguments
        .serialize(&serializer)
        .map_err(|error| error.to_string())?;
    let promise = invoke_raw(command, arguments).map_err(|error| describe(command, &error))?;
    let payload = JsFuture::from(promise)
        .await
        .map_err(|error| describe(command, &error))?;
    serde_wasm_bindgen::from_value(payload).map_err(|error| error.to_string())
}

fn describe(command: &str, error: &JsValue) -> String {
    error
        .as_string()
        .unwrap_or_else(|| format!("{command} failed: {error:?}"))
}
