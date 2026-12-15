//! What a driver call fails with, and the code a page picks its handling by.

use anyswap_sdk::driver::{DriverError as SdkDriverError, DriverErrorCode};
use wasm_bindgen::prelude::*;

/// What a driver call failed with. It reaches the page as a JavaScript
/// `Error` named `DriverError`, with the fields `interfaces.ts` declares, so
/// an uncaught one prints its message and stack.
#[derive(Clone)]
pub struct DriverError {
    message: String,
    code: DriverErrorCode,
    http_status: Option<u16>,
    retryable: bool,
}

impl From<DriverError> for JsValue {
    fn from(e: DriverError) -> Self {
        let error = js_sys::Error::new(&e.message);
        error.set_name("DriverError");
        let fields = [
            // A unit variant serializes to its name, which cannot fail.
            ("code", crate::js::to_js(&e.code).unwrap_or_default()),
            ("retryable", JsValue::from(e.retryable)),
            (
                "httpStatus",
                e.http_status.map_or(JsValue::UNDEFINED, JsValue::from),
            ),
        ];
        for (key, value) in fields {
            // A data property on a fresh `Error` is always settable.
            let _ = js_sys::Reflect::set(&error, &key.into(), &value);
        }
        error.into()
    }
}

/// Whether `e` is a `DriverError`; narrows it in a `catch`.
#[wasm_bindgen(js_name = isDriverError, unchecked_return_type = "e is DriverError")]
pub fn is_driver_error(e: &JsValue) -> bool {
    e.dyn_ref::<js_sys::Error>()
        .is_some_and(|error| error.name() == "DriverError")
}

impl From<SdkDriverError> for DriverError {
    fn from(e: SdkDriverError) -> Self {
        Self::from(&e)
    }
}

impl From<&SdkDriverError> for DriverError {
    fn from(e: &SdkDriverError) -> Self {
        Self {
            message: e.to_string(),
            code: e.code(),
            http_status: e.http_status(),
            retryable: e.retryable(),
        }
    }
}

/// A bad argument or an unconvertible value: never retryable.
pub(super) fn invalid(e: impl std::fmt::Display) -> DriverError {
    DriverError {
        message: e.to_string(),
        code: DriverErrorCode::Invalid,
        http_status: None,
        retryable: false,
    }
}
