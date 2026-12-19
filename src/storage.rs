//! Key-value storage for wasm builds.
//!
//! Browsers expose `localStorage`; the mini game adapter installs a shim backed
//! by `wx.*StorageSync`. Non-wasm targets are no-ops so save/load calls can
//! stay in shared game code.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::{JsCast, JsValue};

/// Global installed by the mini game storage bridge; must match the export package.
#[cfg(target_arch = "wasm32")]
const STORAGE_GLOBAL: &str = "localStorage";

/// Load a UTF-8 string, or `None` when missing/unavailable.
pub fn load(key: &str) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        let storage = storage()?;
        if let Ok(get_item) = js_sys::Reflect::get(&storage, &JsValue::from_str("getItem")) {
            if let Some(function) = get_item.dyn_ref::<js_sys::Function>() {
                if let Ok(value) = function.call1(&storage, &JsValue::from_str(key)) {
                    return value.as_string();
                }
            }
        }
        js_sys::Reflect::get(&storage, &JsValue::from_str(key))
            .ok()?
            .as_string()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = key;
        None
    }
}

/// Save a UTF-8 string. Missing storage is ignored.
pub fn save(key: &str, text: &str) {
    #[cfg(target_arch = "wasm32")]
    {
        let Some(storage) = storage() else {
            return;
        };
        if let Ok(set_item) = js_sys::Reflect::get(&storage, &JsValue::from_str("setItem")) {
            if let Some(function) = set_item.dyn_ref::<js_sys::Function>() {
                let _ = function.call2(&storage, &JsValue::from_str(key), &JsValue::from_str(text));
                return;
            }
        }
        let _ = js_sys::Reflect::set(&storage, &JsValue::from_str(key), &JsValue::from_str(text));
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (key, text);
    }
}

#[cfg(target_arch = "wasm32")]
fn storage() -> Option<JsValue> {
    let storage = js_sys::Reflect::get(&js_sys::global(), &JsValue::from_str(STORAGE_GLOBAL)).ok()?;
    (!storage.is_null() && !storage.is_undefined()).then_some(storage)
}
