//! On-chain primitives and API types for AnySwap, shared by the server and the SDK.

pub mod api;
pub mod codec;
#[cfg(feature = "esplora")]
pub mod esplora;
pub mod fee;
pub mod invoice;
pub mod script;
pub mod transaction;
pub mod types;
pub mod utils;
pub mod wallet;

pub mod musig;

pub mod auth;

#[cfg(feature = "uniffi")]
mod ffi;

#[cfg(feature = "uniffi")]
uniffi::setup_scaffolding!("anyswap_core");

use std::sync::OnceLock;

use bitcoin::secp256k1::{All, Secp256k1};

/// The version of the wire protocol this build speaks: the crate's full version.
/// A server accepts SDKs of several versions, see [`protocol_compatible`], and
/// an SDK servers of several, see [`server_compatible`].
pub const PROTOCOL_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The oldest SDK version a server of this build accepts. It moves only when
/// the server drops a wire shape that older SDKs still use, and may name a
/// release not cut yet, which it waits for.
pub const MIN_SDK_VERSION: &str = "1.15.0";

/// Whether a server of this build accepts an SDK of `version`: any patch of
/// this build's minor version, since a patch release never changes the wire,
/// and any earlier one from [`MIN_SDK_VERSION`] on. A pre-release counts as
/// its release, and a version without a patch part is refused.
pub fn protocol_compatible(version: &str) -> bool {
    let (Some(sdk), Some(min), Some(own)) = (
        parse_version(version),
        parse_version(MIN_SDK_VERSION),
        parse_version(PROTOCOL_VERSION),
    ) else {
        return false;
    };
    let (sdk_minor, own_minor) = ((sdk.0, sdk.1), (own.0, own.1));
    sdk_minor == own_minor || (min <= sdk && sdk_minor < own_minor)
}

/// Whether an SDK of this build works with a server of `version`: one of this
/// build's minor version or later. A later server whose own
/// [`MIN_SDK_VERSION`] is above this build refuses its create requests instead.
pub fn server_compatible(version: &str) -> bool {
    let (Some(server), Some(own)) = (parse_version(version), parse_version(PROTOCOL_VERSION))
    else {
        return false;
    };
    (server.0, server.1) >= (own.0, own.1)
}

fn parse_version(version: &str) -> Option<(u64, u64, u64)> {
    let release = version.split(['-', '+']).next()?;
    let mut parts = release.split('.');
    let mut next = || parts.next()?.parse::<u64>().ok();
    let parsed = (next()?, next()?, next()?);
    parts.next().is_none().then_some(parsed)
}

/// Shared secp256k1 context, lazily initialized once per process.
pub fn secp() -> &'static Secp256k1<All> {
    static SECP: OnceLock<Secp256k1<All>> = OnceLock::new();
    SECP.get_or_init(Secp256k1::new)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAJOR: &str = env!("CARGO_PKG_VERSION_MAJOR");
    const MINOR: &str = env!("CARGO_PKG_VERSION_MINOR");

    #[test]
    fn the_minimum_is_a_version() {
        assert!(parse_version(MIN_SDK_VERSION).is_some());
    }

    #[test]
    fn any_patch_of_the_minor_version_is_compatible_whatever_the_minimum() {
        assert!(protocol_compatible(PROTOCOL_VERSION));
        assert!(protocol_compatible(&format!("{MAJOR}.{MINOR}.0")));
        assert!(protocol_compatible(&format!("{MAJOR}.{MINOR}.99-rc.1")));
        assert!(protocol_compatible(&format!("{MAJOR}.{MINOR}.1+build")));
    }

    #[test]
    fn an_older_sdk_a_later_minor_or_a_malformed_version_is_not() {
        let next_minor = MINOR.parse::<u64>().unwrap() + 1;
        assert!(!protocol_compatible("1.13.99"));
        assert!(!protocol_compatible("0.0.0"));
        assert!(!protocol_compatible(&format!("{MAJOR}.{next_minor}.0")));
        assert!(!protocol_compatible(&format!(
            "{MAJOR}.{next_minor}.0-rc.1"
        )));
        assert!(!protocol_compatible(&format!("{MAJOR}.{MINOR}")));
        assert!(!protocol_compatible(&format!("{MAJOR}.{MINOR}.")));
        assert!(!protocol_compatible(&format!("{MAJOR}.{MINOR}.0.1")));
        assert!(!protocol_compatible(""));
    }

    #[test]
    fn a_server_of_the_minor_version_or_later_is_compatible() {
        let next_minor = MINOR.parse::<u64>().unwrap() + 1;
        let next_major = MAJOR.parse::<u64>().unwrap() + 1;
        assert!(server_compatible(PROTOCOL_VERSION));
        assert!(server_compatible(&format!("{MAJOR}.{MINOR}.0")));
        assert!(server_compatible(&format!("{MAJOR}.{next_minor}.0")));
        assert!(server_compatible(&format!("{MAJOR}.{next_minor}.0-rc.1")));
        assert!(server_compatible(&format!("{next_major}.0.0")));
    }

    #[test]
    fn an_earlier_server_or_a_malformed_version_is_not() {
        assert!(!server_compatible("1.13.99"));
        assert!(!server_compatible("0.0.0"));
        assert!(!server_compatible(&format!("{MAJOR}.{MINOR}")));
        assert!(!server_compatible(""));
    }
}
