//! How UniFFI carries the types the driver's records hold that it cannot
//! derive for. Keys and 32-byte values cross as hex.

use bitcoin::secp256k1::{PublicKey, SecretKey};
use hex::FromHex;
use uuid::Uuid;

uniffi::use_remote_type!(anyswap_core::Uuid);

uniffi::custom_type!(PublicKey, String, {
    remote,
    lower: |key| key.to_string(),
    try_lift: |s| Ok(s.parse()?),
});

uniffi::custom_type!(SecretKey, String, {
    remote,
    lower: |key| key.display_secret().to_string(),
    try_lift: |s| Ok(s.parse()?),
});

/// A hash or a preimage. UniFFI takes a custom type only by a plain name.
type Bytes32 = [u8; 32];

uniffi::custom_type!(Bytes32, String, {
    remote,
    lower: |bytes| hex::encode(bytes),
    try_lift: |s| Ok(Bytes32::from_hex(s)?),
});
