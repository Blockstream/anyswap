//! What a driver call fails with, and the code an app picks its handling by.

use std::{fmt::Display, sync::Arc};

use anyswap_sdk::driver::{DriverError as SdkDriverError, DriverErrorCode};

/// What a driver call failed with: a `code` to act on and a `message` to
/// show. `retryable` means the chain or server was unreachable, or the server
/// asked to slow down, and the next call sees the same world; anything else
/// needs attention before acting again.
#[derive(Debug, thiserror::Error, uniffi::Object)]
#[uniffi::export(Debug, Display)]
#[error("{message}")]
pub struct DriverError {
    message: String,
    code: DriverErrorCode,
    http_status: Option<u16>,
    retryable: bool,
}

#[uniffi::export]
impl DriverError {
    pub fn message(&self) -> String {
        self.message.clone()
    }

    pub fn code(&self) -> DriverErrorCode {
        self.code
    }

    pub fn retryable(&self) -> bool {
        self.retryable
    }

    /// The HTTP status the server answered with, none when the failure is not
    /// an answer from the server.
    pub fn http_status(&self) -> Option<u16> {
        self.http_status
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

pub(super) fn driver_error(e: SdkDriverError) -> Arc<DriverError> {
    Arc::new(DriverError::from(&e))
}

/// A bad argument: never retryable.
pub(super) fn invalid(e: impl Display) -> Arc<DriverError> {
    Arc::new(DriverError {
        message: e.to_string(),
        code: DriverErrorCode::Invalid,
        http_status: None,
        retryable: false,
    })
}
