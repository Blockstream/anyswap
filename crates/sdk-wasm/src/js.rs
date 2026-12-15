//! Values crossing to JavaScript in the JSON form of their Rust types: amounts
//! in sats as decimal strings, every integer a number, `null` for a `None`.

use std::time::Duration;

use serde::{Serialize, de::DeserializeOwned};
use tsify::{Ts, Tsify};
use wasm_bindgen::prelude::*;

/// A timeout from the seconds given, `default` without them.
pub(crate) fn timeout(seconds: Option<f64>, default: Duration) -> Result<Duration, String> {
    match seconds {
        None => Ok(default),
        Some(seconds) if seconds > 0.0 => {
            Duration::try_from_secs_f64(seconds).map_err(|e| e.to_string())
        }
        Some(seconds) => Err(format!("timeout must be above zero, got {seconds}")),
    }
}

/// The thrown value's message: an `Error`'s own, else its string form.
pub(crate) fn message(e: &JsValue) -> String {
    if let Some(error) = e.dyn_ref::<js_sys::Error>() {
        return String::from(error.message());
    }
    e.as_string().unwrap_or_else(|| format!("{e:?}"))
}

pub(crate) fn to_js<T: Serialize>(value: &T) -> Result<JsValue, JsValue> {
    value
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(JsValue::from)
}

/// An integer may come as a number or a `BigInt`; an amount comes as a string.
pub(crate) fn from_js<T: DeserializeOwned>(value: JsValue) -> Result<T, JsValue> {
    serde_wasm_bindgen::from_value(value).map_err(JsValue::from)
}

/// A value in its JSON form, typed by its derived declaration.
pub(crate) fn typed<T: Tsify + Serialize>(value: &T) -> Result<Ts<T>, String> {
    let js = to_js(value).map_err(|e| message(&e))?;
    Ok(Ts::new_unchecked(js))
}

/// The value of an argument passed in its JSON form, named by `what` in the
/// error.
pub(crate) fn rust<T: Tsify + DeserializeOwned>(value: Ts<T>, what: &str) -> Result<T, String> {
    from_js(value.into()).map_err(|e| format!("invalid {what}: {}", message(&e)))
}
