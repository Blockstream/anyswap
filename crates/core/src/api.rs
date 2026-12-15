//! HTTP API request and response types shared between the server and the SDK.
//!
//! Amounts in sats are 64-bit and cross as decimal strings, so a reader whose
//! numbers are doubles keeps every bit.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_with::{DisplayFromStr, serde_as};
use tracing::error;
use uuid::Uuid;

use crate::types::{Chain, SwapInStatus, SwapNetwork, SwapOutStatus, SwapType};

/// The TypeScript name of the foreign type the API carries, the string its
/// serde form is.
#[cfg(feature = "tsify")]
#[wasm_bindgen::prelude::wasm_bindgen(typescript_custom_section)]
const FOREIGN_TYPES: &str = "export type Uuid = string;";

#[derive(Serialize, Deserialize, Debug)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct InfoResponse {
    /// Whether the Lightning node pays and receives; `false` while it runs in
    /// offline mode.
    pub online: bool,
    pub policy: Policy,
    #[serde(default)]
    #[cfg_attr(feature = "tsify", tsify(type = "Partial<Record<Chain, FeeEstimate>>"))]
    pub fee_estimates: HashMap<Chain, FeeEstimate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote_id: Option<Uuid>,
    /// Seconds a `quote_id` stays valid once issued.
    pub quote_ttl: u64,
}

#[derive(Serialize, Deserialize, Debug)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct Policy {
    pub protocol_version: String,
    pub network: SwapNetwork,
    pub invoice_expiry: u64,
    #[cfg_attr(
        feature = "tsify",
        tsify(type = "Partial<Record<Chain, ChainPolicyResponse>>")
    )]
    pub chain: HashMap<Chain, ChainPolicyResponse>,
    pub lightning: LightningPolicyResponse,
}

#[serde_as]
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct FeeEstimate {
    #[serde_as(as = "DisplayFromStr")]
    #[cfg_attr(feature = "openapi", schema(value_type = String))]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub source: u64,
    #[serde_as(as = "DisplayFromStr")]
    #[cfg_attr(feature = "openapi", schema(value_type = String))]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub dest: u64,
}

#[serde_as]
#[derive(Serialize, Deserialize, Debug)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct LightningPolicyResponse {
    #[serde_as(as = "DisplayFromStr")]
    #[cfg_attr(feature = "openapi", schema(value_type = String))]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub min_amount: u64,
    #[serde_as(as = "DisplayFromStr")]
    #[cfg_attr(feature = "openapi", schema(value_type = String))]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub max_amount: u64,
    pub service_ppm: u64,
}

#[derive(Serialize, Deserialize, Debug)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct ChainPolicyResponse {
    /// CSV timelock on a swap-in opening tx, in this chain's blocks.
    pub source_csv: u32,
    /// CSV timelock on a swap-out opening tx, in this chain's blocks.
    pub dest_csv: u32,
    pub confs: u32,
    pub block_time: u32,
    pub timeouts: TimeoutResponse,
    pub service_ppm: u64,
    /// Dust-guard floor: minimum receive amount as a multiple of this chain's
    /// base fee.
    pub min_base_fee_multiplier: u64,
    #[cfg_attr(
        feature = "tsify",
        tsify(type = "Partial<Record<string, AssetPolicyResponse>>")
    )]
    pub asset: HashMap<String, AssetPolicyResponse>,
}

/// Deadlines this chain enforces as a SwapIn source, in seconds. A swap left in
/// the matching status past its deadline is canceled. SwapOut has no deadline
/// here: once its opening tx confirms, the bound is the `dest_csv` timelock
/// in blocks.
#[derive(Serialize, Deserialize, Debug)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct TimeoutResponse {
    /// Maximum wait for the opening tx to appear at the swap address and
    /// confirm. The claim invoice expiry may end it sooner.
    pub await_opening_tx: u64,
    /// Deadline to reveal the cooperative claim key.
    pub await_claim_key_reveal_message: u64,
}

#[serde_as]
#[derive(Serialize, Deserialize, Debug)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct AssetPolicyResponse {
    pub asset_id: String,
    #[serde_as(as = "DisplayFromStr")]
    #[cfg_attr(feature = "openapi", schema(value_type = String))]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub min_amount: u64,
    #[serde_as(as = "DisplayFromStr")]
    #[cfg_attr(feature = "openapi", schema(value_type = String))]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub max_amount: u64,
}

#[serde_as]
#[derive(Serialize, Deserialize, Debug)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct CreateSwapRequest {
    pub protocol_version: String,
    pub swap_id: Uuid,
    pub user_id: String,
    pub source_chain: Option<Chain>,
    pub source_asset_id: Option<String>,
    pub dest_chain: Option<Chain>,
    pub dest_asset_id: Option<String>,
    #[serde_as(as = "DisplayFromStr")]
    #[cfg_attr(feature = "openapi", schema(value_type = String))]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub receive_amount: u64,
    #[serde_as(as = "DisplayFromStr")]
    #[cfg_attr(feature = "openapi", schema(value_type = String))]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub send_amount: u64,
    /// Optional `GET /v1/info` quote locking the base fee.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote_id: Option<Uuid>,
    /// swap-in only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub claim_invoice: Option<String>,
    /// swap-in and swap-chain.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_refund_pubkey: Option<String>,
    /// swap-in and swap-chain, Liquid only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_blinding_pubkey: Option<String>,
    /// swap-out and swap-chain.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dest_claim_pubkey: Option<String>,
    /// swap-out and swap-chain, Liquid only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dest_blinding_pubkey: Option<String>,
    /// swap-out and swap-chain.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_claim_address: Option<String>,
    /// swap-in and swap-chain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_refund_address: Option<String>,
    /// swap-out and swap-chain: preimage hash for the destination HTLC.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payment_hash: Option<String>,
    /// The ID Blockstream issued the integrator whose app creates the swap.
    /// Sent exactly when the request carries that integrator's JWT for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub integrator_id: Option<String>,
    /// swap-out only: the claim's quoted rate in sat/vB. The server ignores it
    /// and keeps it in the signed body, so a restore gets it back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claim_fee_rate: Option<f64>,
}

/// The request header that carries an integrator JWT.
pub const INTEGRATOR_JWT_HEADER: &str = "x-anyswap-integrator-jwt";

/// The swap an integrator JWT is for: the JWT's `swap` claim, named and
/// encoded as in the `POST /v1/swap` body. An unknown field refuses the JWT.
#[serde_as]
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
#[serde(deny_unknown_fields)]
pub struct SwapClaim {
    pub swap_id: Uuid,
    pub user_id: String,
    #[serde_as(as = "DisplayFromStr")]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub receive_amount: u64,
    /// `null` for Lightning. Read through `Option` itself, so a missing chain
    /// is refused rather than read as Lightning.
    #[serde(deserialize_with = "Option::deserialize")]
    pub source_chain: Option<Chain>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub dest_chain: Option<Chain>,
    /// The price the swap was quoted at: the public one, or the integrator's
    /// when its terms set one.
    pub service_ppm: u64,
}

#[serde_as]
#[derive(Serialize, Deserialize, Debug, Clone)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct SwapState {
    pub protocol_version: String,
    pub swap_id: Uuid,
    pub swap_type: SwapType,
    pub status: String,
    #[serde_as(as = "DisplayFromStr")]
    #[cfg_attr(feature = "openapi", schema(value_type = String))]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub receive_amount: u64,
    #[serde_as(as = "DisplayFromStr")]
    #[cfg_attr(feature = "openapi", schema(value_type = String))]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub send_amount: u64,
    #[serde_as(as = "DisplayFromStr")]
    #[cfg_attr(feature = "openapi", schema(value_type = String))]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub base_fee: u64,
    #[serde_as(as = "DisplayFromStr")]
    #[cfg_attr(feature = "openapi", schema(value_type = String))]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub service_fee: u64,
    /// Server-only, as are the other fees and the fields marked so below:
    /// `into_api_response` leaves them out of every HTTP response.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde_as(as = "Option<DisplayFromStr>")]
    #[cfg_attr(feature = "openapi", schema(ignore))]
    #[cfg_attr(feature = "tsify", tsify(type = "never"))]
    pub invoice_fee: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde_as(as = "Option<DisplayFromStr>")]
    #[cfg_attr(feature = "openapi", schema(ignore))]
    #[cfg_attr(feature = "tsify", tsify(type = "never"))]
    pub opening_tx_fee: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde_as(as = "Option<DisplayFromStr>")]
    #[cfg_attr(feature = "openapi", schema(ignore))]
    #[cfg_attr(feature = "tsify", tsify(type = "never"))]
    pub claim_tx_fee: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde_as(as = "Option<DisplayFromStr>")]
    #[cfg_attr(feature = "openapi", schema(ignore))]
    #[cfg_attr(feature = "tsify", tsify(type = "never"))]
    pub refund_tx_fee: Option<u64>,
    pub payment_hash: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preimage: Option<String>,
    pub transitioned_at: u64,
    pub created_at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cancel_message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_chain: Option<Chain>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_asset: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_csv: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_txid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_vout: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_refund_pubkey: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_claim_pubkey: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_claim_privkey: Option<String>,
    /// Liquid: the user's blinding pubkey for the source output.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_user_blinding_pubkey: Option<String>,
    /// Liquid: anyswap's blinding pubkey for the source output.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_service_blinding_pubkey: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dest_chain: Option<Chain>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dest_asset: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dest_csv: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dest_txid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dest_vout: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dest_refund_pubkey: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dest_claim_pubkey: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dest_refund_privkey: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_claim_address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_refund_address: Option<String>,
    /// Address the server's swap-in claim pays. Server-only, as the fees.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(ignore))]
    #[cfg_attr(feature = "tsify", tsify(type = "never"))]
    pub server_claim_address: Option<String>,
    /// Address the server's swap-out refund pays. Server-only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(ignore))]
    #[cfg_attr(feature = "tsify", tsify(type = "never"))]
    pub server_refund_address: Option<String>,
    /// The server's swap-in claim txid. Server-only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(ignore))]
    #[cfg_attr(feature = "tsify", tsify(type = "never"))]
    pub source_claim_txid: Option<String>,
    /// The server's swap-out refund txid. Server-only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(ignore))]
    #[cfg_attr(feature = "tsify", tsify(type = "never"))]
    pub dest_refund_txid: Option<String>,
    /// Liquid: the user's blinding pubkey for the destination output.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dest_user_blinding_pubkey: Option<String>,
    /// Liquid: anyswap's blinding pubkey for the destination output.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dest_service_blinding_pubkey: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub claim_invoice: Option<String>,
    /// The `POST /v1/swap` body this swap was created from, verbatim. With the
    /// two fields below it lets a client verify the swap's terms against its own
    /// signature rather than against this response. Returned by
    /// `GET /v1/swap/{id}`, and by the listing under `with_create_request`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub create_request_body: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub create_request_timestamp: Option<i64>,
    /// Hex of the 64-byte Schnorr signature over that request.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub create_request_signature: Option<String>,
    /// The integrator the swap is attributed to. Server-only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(ignore))]
    #[cfg_attr(feature = "tsify", tsify(type = "never"))]
    pub integrator_id: Option<String>,
    /// The user ID the swap was created with. Server-only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(ignore))]
    #[cfg_attr(feature = "tsify", tsify(type = "never"))]
    pub user_id: Option<String>,
}

/// A swap as `GET /v1/integrator/swaps` returns it: what the integrator
/// settles on, never the user's keys, scripts, addresses, transactions,
/// invoice or payment hash.
#[serde_as]
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct IntegratorSwap {
    pub protocol_version: String,
    pub swap_id: Uuid,
    pub swap_type: SwapType,
    pub status: String,
    #[serde_as(as = "DisplayFromStr")]
    #[cfg_attr(feature = "openapi", schema(value_type = String))]
    pub receive_amount: u64,
    #[serde_as(as = "DisplayFromStr")]
    #[cfg_attr(feature = "openapi", schema(value_type = String))]
    pub send_amount: u64,
    #[serde_as(as = "DisplayFromStr")]
    #[cfg_attr(feature = "openapi", schema(value_type = String))]
    pub base_fee: u64,
    #[serde_as(as = "DisplayFromStr")]
    #[cfg_attr(feature = "openapi", schema(value_type = String))]
    pub service_fee: u64,
    pub transitioned_at: u64,
    pub created_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_chain: Option<Chain>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_asset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dest_chain: Option<Chain>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dest_asset: Option<String>,
    /// The user the integrator created the swap for.
    pub user_id: String,
}

impl SwapState {
    /// Redacts private keys not disclosed in the current status.
    pub fn blind(mut self) -> Self {
        match self.swap_type {
            SwapType::SwapIn => self.blind_swap_in(),
            SwapType::SwapOut => self.blind_swap_out(),
            SwapType::SwapChain => {}
        }
        self
    }

    /// Redacts fields that must not be returned by public HTTP responses.
    pub fn into_api_response(mut self) -> Self {
        self = self.blind();
        self.invoice_fee = None;
        self.opening_tx_fee = None;
        self.claim_tx_fee = None;
        self.refund_tx_fee = None;
        self.server_claim_address = None;
        self.server_refund_address = None;
        self.source_claim_txid = None;
        self.dest_refund_txid = None;
        self.integrator_id = None;
        self.user_id = None;
        self
    }

    /// What an integrator sees of its swap. Every field is named, so a new
    /// one does not compile until it is decided here.
    pub fn into_integrator_response(self) -> IntegratorSwap {
        let Self {
            protocol_version,
            swap_id,
            swap_type,
            status,
            receive_amount,
            send_amount,
            base_fee,
            service_fee,
            invoice_fee: _,
            opening_tx_fee: _,
            claim_tx_fee: _,
            refund_tx_fee: _,
            payment_hash: _,
            preimage: _,
            transitioned_at,
            created_at,
            error_type,
            cancel_message: _,
            source_chain,
            source_asset,
            source_csv: _,
            source_txid: _,
            source_vout: _,
            source_refund_pubkey: _,
            source_claim_pubkey: _,
            source_claim_privkey: _,
            source_user_blinding_pubkey: _,
            source_service_blinding_pubkey: _,
            dest_chain,
            dest_asset,
            dest_csv: _,
            dest_txid: _,
            dest_vout: _,
            dest_refund_pubkey: _,
            dest_claim_pubkey: _,
            dest_refund_privkey: _,
            user_claim_address: _,
            user_refund_address: _,
            server_claim_address: _,
            server_refund_address: _,
            source_claim_txid: _,
            dest_refund_txid: _,
            dest_user_blinding_pubkey: _,
            dest_service_blinding_pubkey: _,
            claim_invoice: _,
            create_request_body: _,
            create_request_timestamp: _,
            create_request_signature: _,
            integrator_id: _,
            user_id,
        } = self;
        IntegratorSwap {
            protocol_version,
            swap_id,
            swap_type,
            status,
            receive_amount,
            send_amount,
            base_fee,
            service_fee,
            transitioned_at,
            created_at,
            error_type,
            source_chain,
            source_asset,
            dest_chain,
            dest_asset,
            user_id: user_id.unwrap_or_default(),
        }
    }

    /// Drops the signed create request. A history page reads tens of swaps at a
    /// time and each body is the size of the swap itself, so a page carries
    /// them only when asked.
    pub fn without_create_request(mut self) -> Self {
        self.create_request_body = None;
        self.create_request_timestamp = None;
        self.create_request_signature = None;
        self
    }

    fn blind_swap_in(&mut self) {
        match SwapInStatus::try_from(self.status.as_str()) {
            Ok(SwapInStatus::Canceled) => {}
            Ok(_) => self.source_claim_privkey = None,
            Err(_) => {
                error!(
                    swap_id = %self.swap_id, status = %self.status,
                    "unknown swap-in status; redacting claim privkey",
                );
                self.source_claim_privkey = None;
            }
        }
    }

    fn blind_swap_out(&mut self) {
        match SwapOutStatus::try_from(self.status.as_str()) {
            Ok(SwapOutStatus::Claimed) => {}
            Ok(_) => self.dest_refund_privkey = None,
            Err(_) => {
                error!(
                    swap_id = %self.swap_id, status = %self.status,
                    "unknown swap-out status; redacting refund privkey",
                );
                self.dest_refund_privkey = None;
            }
        }
    }
}

/// The server keeps this many bytes of a cancel message and drops the rest.
pub const MAX_CANCEL_MESSAGE_BYTES: usize = 256;

#[derive(Serialize, Deserialize, Debug)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct CancelRequest {
    pub cancel_message: String,
}

#[derive(Serialize, Deserialize, Debug)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct RevealClaimRequest {
    pub source_refund_privkey: String,
}

#[derive(Serialize, Deserialize, Debug)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct RevealPreimageRequest {
    pub preimage: String,
}

/// The largest page `GET /v1/swap` serves. A history page reads tens of swaps
/// at a time; the cap is what stops a client asking for the whole table in one
/// response, and it bounds how much the server holds in memory to answer.
pub const MAX_SWAP_LIST_LIMIT: u32 = 100;

/// Machine-readable `code` carried beside `message` in every error response,
/// so a client never infers semantics from the HTTP status.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    strum::Display,
    strum::IntoStaticStr,
    strum::EnumString,
)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum ErrorCode {
    Internal,
    BadRequest,
    NotImplemented,
    QuoteExpired,
    SwapNotFound,
    SwapAlreadyExists,
    /// The FSM refused a message it is past. A client treats it the same as
    /// having delivered the message.
    TransitionRejected,
    PolicyError,
    TooManyConnections,
    Unavailable,
    Forbidden,
    PayloadTooLarge,
    InsufficientLiquidity,
    /// The request's `protocol_version` is of an earlier minor version than
    /// the server's and below its minimum SDK version, or of a later one.
    UnsupportedVersion,
    /// The integrator JWT is missing, invalid, expired, or not for this swap
    /// and user. An app fetches a new one.
    InvalidIntegratorJwt,
}

/// The body of every `4xx`/`5xx` response.
#[derive(Serialize, Deserialize, Debug)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct ErrorResponse {
    pub message: String,
    pub code: ErrorCode,
}

/// Filters for `GET /v1/swap`. They intersect, and all of them apply before
/// `limit` and `offset`, so `Pagination::total` counts what they matched. A
/// filter sent with nothing in it means the same as one left out.
#[derive(Serialize, Deserialize, Debug, Default)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema, utoipa::IntoParams))]
#[cfg_attr(feature = "openapi", into_params(parameter_in = Query))]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct SwapListQuery {
    /// The signer's user ID, which the signature covers.
    pub user_id: String,
    /// Page size, at most 100. A larger one is rejected, not clamped.
    #[cfg_attr(feature = "openapi", param(maximum = 100), schema(maximum = 100))]
    pub limit: u32,
    pub offset: u32,
    /// `true` keeps only active swaps, `false` only finished ones; omit for both.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_active: Option<bool>,
    /// Keeps only swaps of this type: `SwapIn`, `SwapOut`, or `SwapChain`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swap_type: Option<String>,
    /// Comma-separated FSM statuses to keep, e.g. `Claimed,Refunded`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// Comma-separated cancellation reasons to keep, e.g. `UserCanceled,Timeout`.
    /// Only a cancelled swap has one, so this filters out every other swap too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_type: Option<String>,
    /// Keeps swaps created at or after this unix timestamp, in seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_after: Option<u64>,
    /// Keeps swaps created at or before this unix timestamp, in seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_before: Option<u64>,
    /// Keeps swaps whose `receive_amount` is at least this many sats.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_amount: Option<u64>,
    /// Keeps swaps whose `receive_amount` is at most this many sats.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_amount: Option<u64>,
    /// Keeps swaps where `swap_id`, `payment_hash`, `claim_invoice`,
    /// `source_txid`, `dest_txid`, or `user_claim_address` equals this value.
    /// The match ignores case but is exact, not a prefix.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search: Option<String>,
    /// `true` carries each swap's `create_request_*` fields as
    /// `GET /v1/swap/{id}` does; a page omits them otherwise.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub with_create_request: bool,
}

/// Filters for `GET /v1/integrator/swaps`, kept to the API JWT's integrator, with the paging of
/// `GET /v1/swap`. An unknown parameter is refused rather than ignored.
#[derive(Serialize, Deserialize, Debug, Default, Clone)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema, utoipa::IntoParams))]
#[cfg_attr(feature = "openapi", into_params(parameter_in = Query))]
pub struct IntegratorSwapListQuery {
    /// Page size, at most 100. A larger one is rejected, not clamped.
    #[cfg_attr(feature = "openapi", param(maximum = 100), schema(maximum = 100))]
    pub limit: u32,
    pub offset: u32,
    /// Keeps only this swap.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swap_id: Option<Uuid>,
    /// Keeps only this user's swaps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    /// `true` keeps only active swaps, `false` only finished ones; omit for both.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_active: Option<bool>,
    /// Keeps swaps created at or after this unix timestamp, in seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_after: Option<u64>,
}

#[derive(Serialize, Deserialize, Debug)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct SwapListResponse {
    pub swaps: Vec<SwapState>,
    pub pagination: Pagination,
}

/// `GET /v1/integrator/swaps`: a page of the integrator's swaps, newest first.
#[derive(Serialize, Deserialize, Debug)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct IntegratorSwapListResponse {
    pub swaps: Vec<IntegratorSwap>,
    pub pagination: Pagination,
}

/// `GET /v1/integrator`: the policy of the integrator whose API JWT asked.
/// The operator may change it at any time. A suspended integrator cannot ask.
#[serde_as]
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct IntegratorPolicyResponse {
    /// The lowest price its JWTs may set, in ppm.
    pub min_service_ppm: u64,
    /// The smallest and largest `receive_amount` its JWTs may pin, in sats.
    #[serde_as(as = "DisplayFromStr")]
    #[cfg_attr(feature = "openapi", schema(value_type = String))]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub min_amount: u64,
    #[serde_as(as = "DisplayFromStr")]
    #[cfg_attr(feature = "openapi", schema(value_type = String))]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub max_amount: u64,
    /// Its swaps holding user money at which a new swap of its is refused.
    pub max_locked_swaps: u32,
}

#[derive(Serialize, Deserialize, Debug)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct Pagination {
    pub total: u32,
    pub limit: u32,
    pub offset: u32,
    pub has_next: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct SwapStateUpdate {
    pub swap_id: Uuid,
    pub status: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn swap_state(swap_type: SwapType, status: String) -> SwapState {
        SwapState {
            protocol_version: "1.0.0".into(),
            swap_id: Uuid::nil(),
            swap_type,
            status,
            receive_amount: 100_000,
            send_amount: 101_000,
            base_fee: 1_000,
            service_fee: 0,
            invoice_fee: Some(10),
            opening_tx_fee: Some(20),
            claim_tx_fee: Some(30),
            refund_tx_fee: Some(40),
            payment_hash: "00".repeat(32),
            preimage: None,
            transitioned_at: 0,
            created_at: 0,
            error_type: None,
            cancel_message: None,
            source_chain: None,
            source_asset: None,
            source_csv: None,
            source_txid: None,
            source_vout: None,
            source_refund_pubkey: None,
            source_claim_pubkey: None,
            source_claim_privkey: Some("source-claim-secret".into()),
            source_user_blinding_pubkey: None,
            source_service_blinding_pubkey: None,
            dest_chain: None,
            dest_asset: None,
            dest_csv: None,
            dest_txid: None,
            dest_vout: None,
            dest_refund_pubkey: None,
            dest_claim_pubkey: None,
            dest_refund_privkey: Some("dest-refund-secret".into()),
            user_claim_address: None,
            user_refund_address: None,
            server_claim_address: Some("bc1qserver".into()),
            server_refund_address: Some("bc1qserver2".into()),
            source_claim_txid: Some("00".repeat(32)),
            dest_refund_txid: Some("11".repeat(32)),
            dest_user_blinding_pubkey: None,
            dest_service_blinding_pubkey: None,
            claim_invoice: None,
            create_request_body: None,
            create_request_timestamp: None,
            create_request_signature: None,
            integrator_id: Some("acme".into()),
            user_id: Some("user".into()),
        }
    }

    #[test]
    fn an_integrator_sees_its_users_swap_without_keys_addresses_or_transactions() {
        let mut state = swap_state(SwapType::SwapIn, "Claimed".into());
        state.user_id = Some("alice".into());
        state.integrator_id = Some("acme".into());
        state.preimage = Some("aa".into());
        state.source_claim_privkey = Some("bb".into());
        state.user_claim_address = Some("bcrt1q".into());
        state.source_txid = Some("cc".into());
        state.claim_invoice = Some("lnbcrt1".into());
        state.create_request_body = Some("{}".into());

        let seen = serde_json::to_value(state.into_integrator_response()).unwrap();

        assert_eq!(seen["user_id"], "alice");
        assert_eq!(seen["status"], "Claimed");
        assert_eq!(seen["receive_amount"], "100000");
        for hidden in [
            "integrator_id",
            "preimage",
            "source_claim_privkey",
            "user_claim_address",
            "source_txid",
            "claim_invoice",
            "create_request_body",
        ] {
            assert!(seen.get(hidden).is_none(), "{hidden} is shown");
        }
    }

    #[test]
    fn swap_in_claim_privkey_is_only_visible_after_cancel() {
        let active = swap_state(
            SwapType::SwapIn,
            SwapInStatus::AwaitOpeningTxConfirmation.to_string(),
        )
        .blind();
        assert_eq!(active.source_claim_privkey, None);

        let canceled = swap_state(SwapType::SwapIn, SwapInStatus::Canceled.to_string()).blind();
        assert_eq!(
            canceled.source_claim_privkey.as_deref(),
            Some("source-claim-secret")
        );
    }

    #[test]
    fn swap_out_refund_privkey_is_only_visible_after_claim() {
        let before_open = swap_state(
            SwapType::SwapOut,
            SwapOutStatus::OpeningTxBroadcast.to_string(),
        )
        .blind();
        assert_eq!(before_open.dest_refund_privkey, None);

        let awaiting_preimage = swap_state(
            SwapType::SwapOut,
            SwapOutStatus::AwaitPreimageRevealed.to_string(),
        )
        .blind();
        assert_eq!(awaiting_preimage.dest_refund_privkey, None);

        let claimed = swap_state(SwapType::SwapOut, SwapOutStatus::Claimed.to_string()).blind();
        assert_eq!(
            claimed.dest_refund_privkey.as_deref(),
            Some("dest-refund-secret")
        );
    }

    #[test]
    fn unknown_statuses_are_redacted() {
        let swap_in = swap_state(SwapType::SwapIn, "Surprise".into()).blind();
        assert_eq!(swap_in.source_claim_privkey, None);

        let swap_out = swap_state(SwapType::SwapOut, "Surprise".into()).blind();
        assert_eq!(swap_out.dest_refund_privkey, None);
    }

    #[test]
    fn api_response_hides_internal_fields() {
        let state = swap_state(
            SwapType::SwapIn,
            SwapInStatus::AwaitOpeningTxConfirmation.to_string(),
        );
        assert!(
            serde_json::to_value(&state)
                .expect("json")
                .get("server_claim_address")
                .is_some()
        );

        let json = serde_json::to_value(state.into_api_response()).expect("json");
        assert!(json.get("invoice_fee").is_none());
        assert!(json.get("opening_tx_fee").is_none());
        assert!(json.get("claim_tx_fee").is_none());
        assert!(json.get("refund_tx_fee").is_none());
        assert!(json.get("server_claim_address").is_none());
        assert!(json.get("server_refund_address").is_none());
        assert!(json.get("source_claim_txid").is_none());
        assert!(json.get("dest_refund_txid").is_none());
        assert!(json.get("integrator_id").is_none());
        assert!(json.get("user_id").is_none());
    }
}

#[cfg(all(test, feature = "openapi"))]
mod openapi_tests {
    use utoipa::{IntoParams, PartialSchema};

    use super::*;

    fn maximum(value: &serde_json::Value) -> f64 {
        value
            .get("maximum")
            .and_then(serde_json::Value::as_f64)
            .expect("limit carries a maximum")
    }

    #[test]
    fn openapi_limit_maximum_matches_the_cap() {
        let expected = f64::from(MAX_SWAP_LIST_LIMIT);

        for (schema, params) in [
            (
                serde_json::to_value(SwapListQuery::schema()),
                serde_json::to_value(SwapListQuery::into_params(|| None)),
            ),
            (
                serde_json::to_value(IntegratorSwapListQuery::schema()),
                serde_json::to_value(IntegratorSwapListQuery::into_params(|| None)),
            ),
        ] {
            let schema = schema.expect("schema");
            assert_eq!(maximum(&schema["properties"]["limit"]), expected);

            let params = params.expect("params");
            let limit = params
                .as_array()
                .expect("params array")
                .iter()
                .find(|param| param["name"] == "limit")
                .expect("limit param");
            assert_eq!(maximum(&limit["schema"]), expected);
        }
    }
}
