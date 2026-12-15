use std::time::Duration;
#[cfg(not(target_arch = "wasm32"))]
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Error;
use bitcoin::{
    Address,
    hashes::{Hash, sha256},
    secp256k1::{PublicKey, SecretKey},
};

use crate::types::Chain;

/// Returns the current time as seconds since the Unix epoch. On wasm32 the
/// system clock is absent and the browser's is read instead.
#[cfg(not(target_arch = "wasm32"))]
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock is broken")
        .as_secs()
}

/// Returns the current time as seconds since the Unix epoch. On wasm32 the
/// system clock is absent and the browser's is read instead.
#[cfg(target_arch = "wasm32")]
pub fn now() -> u64 {
    (js_sys::Date::now() / 1000.0) as u64
}

/// Waits `duration` on tokio's timer natively, and on wasm32 on the global
/// `setTimeout`, so it works in a worker as well as a window.
#[cfg(not(target_arch = "wasm32"))]
pub async fn sleep(duration: Duration) {
    tokio::time::sleep(duration).await;
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name = setTimeout)]
    fn set_timeout(handler: &js_sys::Function, millis: i32);
}

/// Waits `duration` on tokio's timer natively, and on wasm32 on the global
/// `setTimeout`, so it works in a worker as well as a window.
#[cfg(target_arch = "wasm32")]
pub async fn sleep(duration: Duration) {
    let millis = duration.as_millis().min(i32::MAX as u128) as i32;
    let promise = js_sys::Promise::new(&mut |resolve, _| set_timeout(&resolve, millis));
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

/// Generates a fresh keypair using the process-wide secp256k1 context.
pub fn generate_keypair() -> (SecretKey, PublicKey) {
    crate::secp().generate_keypair(&mut bitcoin::secp256k1::rand::thread_rng())
}

/// Returns the SHA-256 hash of `preimage` as a 32-byte array.
pub fn sha256_payment_hash(preimage: &[u8]) -> [u8; 32] {
    sha256::Hash::hash(preimage).to_byte_array()
}

pub fn validate_user_address(
    field: &'static str,
    chain: Chain,
    address: &str,
    network: crate::types::SwapNetwork,
) -> Result<(), Error> {
    match chain {
        Chain::Bitcoin => {
            address
                .parse::<Address<bitcoin::address::NetworkUnchecked>>()
                .map_err(|e| anyhow::anyhow!("invalid {field}: {e}"))?
                .require_network(network.bitcoin_network())
                .map_err(|e| anyhow::anyhow!("invalid {field}: {e}"))?;
        }
        Chain::Liquid => {
            let address = address
                .parse::<elements::Address>()
                .map_err(|e| anyhow::anyhow!("invalid {field}: {e}"))?;
            if address.params != network.liquid_address_params() {
                return Err(anyhow::anyhow!("invalid {field}: wrong Liquid network"));
            }
            if !address.is_blinded() {
                return Err(anyhow::anyhow!(
                    "invalid {field}: Liquid address must be confidential"
                ));
            }
        }
    }
    Ok(())
}
