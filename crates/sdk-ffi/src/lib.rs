//! UniFFI bindings for the AnySwap client SDK.
//!
//! Thin UniFFI wrapper over [`anyswap_sdk`] for Kotlin and Swift callers,
//! under the TypeScript SDK's names. The [`driver`] runs whole swaps over the
//! SDK's [`client::AnySwapClient`], its [`esplora`] clients and the app's own
//! store, on a Tokio runtime the bindings start. Beside them are the key
//! derivation and request signing ([`wallet::Wallet`]), the client-wide
//! [`context::SwapContext`], and free functions for BOLT11 invoice parsing,
//! the swap and claim fees, mnemonic handling, swap id minting and the
//! protocol version.
//! The values the driver hands over are the core and SDK types themselves,
//! derived behind their `uniffi` feature.

pub mod client;
pub mod config;
pub mod context;
pub mod driver;
pub mod esplora;
mod rt;
pub mod wallet;

use std::{fmt::Display, sync::Arc, time::Duration};

use anyswap_sdk::types::{Chain, SwapNetwork};

use self::client::AnySwapError;

uniffi::setup_scaffolding!("anyswap");

/// Maps any error into an `AnySwapError` carrying its `Display` message.
pub(crate) fn failed(e: impl Display) -> Arc<AnySwapError> {
    Arc::new(AnySwapError::from(e.to_string()))
}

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

#[uniffi::export]
pub fn payment_hash_from_invoice(bolt11: &str) -> Result<String, Arc<AnySwapError>> {
    let hash = anyswap_sdk::invoice::payment_hash(bolt11).map_err(failed)?;
    Ok(hex::encode(hash))
}

#[uniffi::export]
pub fn amount_msat_from_invoice(bolt11: &str) -> Result<u64, Arc<AnySwapError>> {
    anyswap_sdk::invoice::amount_msat(bolt11).map_err(failed)
}

#[uniffi::export]
pub fn expiry_at_from_invoice(bolt11: &str) -> Result<u64, Arc<AnySwapError>> {
    anyswap_sdk::invoice::expiry_at(bolt11).map_err(failed)
}

#[uniffi::export]
pub fn network_from_invoice(bolt11: &str) -> Result<SwapNetwork, Arc<AnySwapError>> {
    anyswap_sdk::invoice::network(bolt11).map_err(failed)
}

/// The total swap fee: `baseFee + receiveAmount * servicePpm / 1_000_000`,
/// saturating at `2^64 - 1`.
#[uniffi::export]
pub fn swap_fee(receive_amount: u64, service_ppm: u32, base_fee: u64) -> u64 {
    anyswap_sdk::fee::swap_fee(receive_amount, service_ppm.into(), base_fee)
}

/// The fee in sats of a SwapOut claim on `chain` at `feeRate` sat/vB, as a
/// quote's `claimFee`. Fails for a negative or non-finite rate.
#[uniffi::export]
pub fn claim_fee(chain: Chain, fee_rate: f64) -> Result<u64, Arc<AnySwapError>> {
    anyswap_sdk::fee::claim_fee(chain, fee_rate)
        .ok_or_else(|| failed(format!("fee rate {fee_rate} is negative or not finite")))
}

/// Generates a random mnemonic; `wordCount` must be 12, 15, 18, 21, or 24.
#[uniffi::export]
pub fn generate_mnemonic(word_count: u8) -> Result<String, Arc<AnySwapError>> {
    Ok(anyswap_sdk::wallet::Wallet::generate_mnemonic(word_count)
        .map_err(failed)?
        .to_string())
}

#[uniffi::export]
pub fn validate_mnemonic(mnemonic: &str) -> bool {
    bip39::Mnemonic::parse(mnemonic).is_ok()
}

/// Mints a fresh random swap id (UUID v4) for a new swap.
#[uniffi::export]
pub fn new_swap_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// The protocol version this SDK speaks, for a create request's
/// `protocolVersion`.
#[uniffi::export]
pub fn protocol_version() -> String {
    anyswap_sdk::PROTOCOL_VERSION.into()
}
