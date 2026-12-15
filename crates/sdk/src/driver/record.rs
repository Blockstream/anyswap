use std::{collections::BTreeMap, sync::Mutex};

use anyswap_core::types::{Chain, Outpoint, SwapInStatus, SwapOutStatus, SwapType};
use async_trait::async_trait;
use bitcoin::{
    constants::COINBASE_MATURITY,
    secp256k1::{PublicKey, SecretKey},
};
use serde::{Deserialize, Serialize};
use serde_with::{DisplayFromStr, serde_as};
use thiserror::Error;
use uuid::Uuid;

use super::{
    error::DriverError,
    rt::{MaybeSend, MaybeSync},
};
use crate::swap_script::{Side, Terms};

/// The TypeScript names of the foreign types the records carry, each the
/// string its serde form is. `Uuid` is core's.
#[cfg(feature = "tsify")]
#[wasm_bindgen::prelude::wasm_bindgen(typescript_custom_section)]
const FOREIGN_TYPES: &str = r#"
export type PublicKey = string;
export type SecretKey = string;
"#;

/// Unix seconds.
#[cfg_attr(feature = "tsify", tsify::declare)]
pub type Timestamp = u64;

/// A block height on the swap's chain.
#[cfg_attr(feature = "tsify", tsify::declare)]
pub type Height = u32;

/// One swap as the driver keeps it: both ends frozen at acceptance, the
/// status, and what the chain cannot report. Our own keys derive from the
/// swap ID. Amounts serialize as decimal strings, as the API's do.
#[serde_as]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
// TypeScript reads the driver's types camelCase. The aliases load a record
// that the TypeScript SDK saved before, with snake_case keys.
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[cfg_attr(feature = "tsify", serde(rename_all = "camelCase"))]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct SwapRecord {
    pub version: u32,
    #[cfg_attr(feature = "tsify", serde(alias = "swap_id"))]
    pub swap_id: Uuid,
    #[cfg_attr(feature = "tsify", serde(alias = "payment_hash"))]
    pub payment_hash: [u8; 32],
    pub source: Endpoint,
    pub dest: Endpoint,
    #[serde_as(as = "DisplayFromStr")]
    #[cfg_attr(feature = "tsify", serde(alias = "send_amount"))]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub send_amount: u64,
    #[serde_as(as = "DisplayFromStr")]
    #[cfg_attr(feature = "tsify", serde(alias = "receive_amount"))]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub receive_amount: u64,
    /// The server's split of what the user sends less what they receive: the
    /// base fee for its transactions, the service fee the rest.
    #[serde_as(as = "DisplayFromStr")]
    #[cfg_attr(feature = "tsify", serde(alias = "base_fee"))]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub base_fee: u64,
    #[serde_as(as = "DisplayFromStr")]
    #[cfg_attr(feature = "tsify", serde(alias = "service_fee"))]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub service_fee: u64,
    /// Our own clock at acceptance.
    #[cfg_attr(feature = "tsify", serde(alias = "started_at"))]
    pub started_at: Timestamp,
    pub status: Status,
    /// SwapIn: what under the script is ours, as the last pass left it.
    pub funds: Vec<Fund>,
    /// When the status was first seen final with nothing under the script
    /// waiting in the mempool: our clock, or the server's on restore. What the
    /// driver's refund timeout counts from.
    #[cfg_attr(feature = "tsify", serde(alias = "ended_at"))]
    pub ended_at: Option<Timestamp>,
    /// The preimage once seen and hashed to the payment hash: on a SwapIn the
    /// server's, from its report or its claim, on a SwapOut ours, from a claim
    /// of ours on chain.
    pub preimage: Option<[u8; 32]>,
    pub sent: Sent,
    /// The server's status as the last pass that reached it read it, unset
    /// before one. Shown, never decided on.
    #[cfg_attr(feature = "tsify", serde(alias = "server_status"))]
    pub server_status: Option<String>,
    /// The server's cancel, kept from the first pass that read one. Never
    /// cleared, since a cancel is final on the server.
    #[cfg_attr(feature = "tsify", serde(alias = "server_cancel"))]
    pub server_cancel: Option<ServerCancel>,
    /// SwapOut: our claim's rate in sat/vB, the quote's claim fee rate raised
    /// by bumps. A restore reads the quoted rate back from the signed
    /// request, without the bumps. Unset on a SwapIn, or on a SwapOut from
    /// before it, whose claim pays the estimate.
    #[serde(default)]
    #[cfg_attr(feature = "tsify", serde(alias = "claim_fee_rate"))]
    pub claim_fee_rate: Option<f64>,
}

// `claim_fee_rate` is checked finite before it is kept, so it is never NaN.
impl Eq for SwapRecord {}

/// The server's status by name, `In` for a SwapIn and `Out` for a SwapOut.
#[derive(Clone, Copy, Debug, PartialEq, Eq, strum::Display)]
pub enum ServerStatus {
    #[strum(default)]
    In(SwapInStatus),
    #[strum(default)]
    Out(SwapOutStatus),
}

impl ServerStatus {
    pub fn is_terminal(&self) -> bool {
        match self {
            Self::In(status) => matches!(status, SwapInStatus::Claimed | SwapInStatus::Canceled),
            Self::Out(status) => matches!(
                status,
                SwapOutStatus::Claimed | SwapOutStatus::Canceled | SwapOutStatus::Refunded
            ),
        }
    }
}

/// One end of a swap: on chain when `chain` is set, Lightning when it is
/// not. The server holds the opposite role on each end, the claim key of a
/// source and the refund key of a dest.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[cfg_attr(feature = "tsify", serde(rename_all = "camelCase"))]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct Endpoint {
    pub chain: Option<Chain>,
    pub asset: Option<String>,
    pub csv: Option<u32>,
    #[cfg_attr(feature = "tsify", serde(alias = "server_pubkey"))]
    pub server_pubkey: Option<PublicKey>,
    #[cfg_attr(feature = "tsify", serde(alias = "server_blinding_pubkey"))]
    pub server_blinding_pubkey: Option<PublicKey>,
    /// On chain, where the end pays out: the refund address of a source, the
    /// claim address of a dest.
    pub destination: Option<String>,
    /// Lightning: the invoice, paid to a SwapIn, paid by a SwapOut.
    pub invoice: Option<String>,
    /// The server's key, once it arrived and verified against its public key.
    #[cfg_attr(feature = "tsify", serde(alias = "server_privkey"))]
    pub server_privkey: Option<SecretKey>,
}

impl Endpoint {
    pub fn lightning(invoice: String) -> Self {
        Self {
            invoice: Some(invoice),
            ..Self::default()
        }
    }

    pub fn on_chain(terms: Terms, destination: Option<String>) -> Self {
        Self {
            chain: Some(terms.chain),
            asset: Some(terms.asset),
            csv: Some(terms.csv),
            server_pubkey: Some(terms.server_pubkey),
            server_blinding_pubkey: terms.server_blinding_pubkey,
            destination,
            invoice: None,
            server_privkey: None,
        }
    }
}

impl SwapRecord {
    /// The record form this SDK writes and drives.
    pub const VERSION: u32 = 1;

    /// Nothing a pass could move. A SwapOut once its status is final. A SwapIn
    /// once its status is final, no refund of ours is unconfirmed, nothing of
    /// ours is locked, so a fund is seen turn refundable even with no
    /// destination, nothing refundable waits for a destination to take it, and
    /// `window` has passed since it ended, so a deposit that crossed the end is
    /// still found. `hook` is whether the driver can ask for a refund address.
    pub fn is_quiet(&self, now: Timestamp, window: u64, hook: bool) -> bool {
        let destination = hook || self.source.destination.is_some();
        let busy = self.funds.iter().any(|fund| match fund.state {
            FundState::Refunding { .. } | FundState::Locked { .. } => true,
            FundState::Refundable => destination,
            FundState::Dust | FundState::Refunded { .. } => false,
        });
        let watched = self
            .ended_at
            .is_none_or(|ended| now < ended.saturating_add(window));
        let swap_in = matches!(self.swap_type(), Ok(SwapType::SwapIn));
        self.status.is_terminal() && !busy && !(swap_in && watched)
    }

    /// SwapIn: the server's key while our refund key is home, which is when a
    /// refund takes the keypath. Once our key leaves the server holds both, so
    /// a keypath spend from then on is read as the server's.
    pub(crate) fn refund_keypath(&self) -> Option<SecretKey> {
        self.source.server_privkey.filter(|_| !self.sent.refund_key)
    }
    /// SwapIn: whether an output with `confs` confirmations is out of our
    /// reach: unconfirmed, so a refund never spends a mempool chain, or still
    /// within its `refund_wait`.
    pub(crate) fn locked(&self, csv: u32, coinbase: bool, confs: u32) -> bool {
        confs == 0 || confs < self.refund_wait(csv, coinbase)
    }

    /// SwapIn: how many blocks after its confirmation a refund of an output
    /// can first be mined: its CSV with no keypath to refund it by, and the
    /// coinbase maturity for a coinbase output, which Elements keeps too.
    pub(crate) fn refund_wait(&self, csv: u32, coinbase: bool) -> u32 {
        let csv = self.refund_keypath().map_or(csv, |_| 0);
        let maturity = if coinbase { COINBASE_MATURITY } else { 0 };
        csv.max(maturity)
    }

    pub fn server_status(&self) -> Option<ServerStatus> {
        let label = self.server_status.as_deref()?;
        match self.swap_type().ok()? {
            SwapType::SwapIn => label.parse().ok().map(ServerStatus::In),
            SwapType::SwapOut => label.parse().ok().map(ServerStatus::Out),
            SwapType::SwapChain => None,
        }
    }

    /// What the ends make: one on chain is a SwapIn or a SwapOut, both a
    /// SwapChain.
    pub fn swap_type(&self) -> Result<SwapType, DriverError> {
        match (self.source.chain, self.dest.chain) {
            (Some(_), None) => Ok(SwapType::SwapIn),
            (None, Some(_)) => Ok(SwapType::SwapOut),
            (Some(_), Some(_)) => Ok(SwapType::SwapChain),
            (None, None) => Err(self.missing("chain")),
        }
    }

    pub fn endpoint(&self, side: Side) -> &Endpoint {
        match side {
            Side::Source => &self.source,
            Side::Dest => &self.dest,
        }
    }

    pub fn endpoint_mut(&mut self, side: Side) -> &mut Endpoint {
        match side {
            Side::Source => &mut self.source,
            Side::Dest => &mut self.dest,
        }
    }

    /// The script terms of the end on `side`. Every use of our keys starts
    /// here, so a record of another version stops here.
    pub fn terms(&self, side: Side) -> Result<Terms, DriverError> {
        if self.version != Self::VERSION {
            return Err(DriverError::RecordVersion(self.swap_id, self.version));
        }
        let end = self.endpoint(side);
        let missing = |name: &str| self.missing(&format!("{side} {name}"));
        Ok(Terms {
            swap_id: self.swap_id,
            side,
            chain: end.chain.ok_or_else(|| missing("chain"))?,
            asset: end.asset.clone().ok_or_else(|| missing("asset"))?,
            csv: end.csv.ok_or_else(|| missing("csv"))?,
            payment_hash: self.payment_hash,
            server_pubkey: end.server_pubkey.ok_or_else(|| missing("server pubkey"))?,
            server_blinding_pubkey: end.server_blinding_pubkey,
        })
    }

    pub(crate) fn missing(&self, what: &str) -> DriverError {
        DriverError::MissingField(self.swap_id, what.to_owned())
    }
}

/// The messages already delivered, since a message leaves no trace on chain.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[cfg_attr(feature = "tsify", serde(rename_all = "camelCase"))]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct Sent {
    pub cancel: bool,
    #[cfg_attr(feature = "tsify", serde(alias = "refund_key"))]
    pub refund_key: bool,
    pub preimage: bool,
}

/// Where a swap stands, resolved from the chain on every pass. Deadlines are
/// absolute so two quiet passes produce an equal status.
#[serde_as]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[cfg_attr(feature = "tsify", serde(rename_all_fields = "camelCase"))]
#[serde(tag = "status")]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum Status {
    /// Restored, before its first pass: where it stands is not known yet.
    Restoring,
    /// `expires_at` is the time to pay by: a SwapIn's is `min_confs + 1`
    /// blocks before its invoice expires, a SwapOut's no later than its claim
    /// invoice's expiry. `pending` while a transaction under the script waits
    /// in the mempool, which holds off the cancel past `expires_at`.
    Funding {
        #[cfg_attr(feature = "tsify", serde(alias = "expires_at"))]
        expires_at: Timestamp,
        #[cfg_attr(feature = "tsify", serde(alias = "cancel_sent"))]
        cancel_sent: bool,
        #[serde(default)]
        pending: bool,
    },
    /// From the first confirmation. `max_fee_rate` is the chain's, in sat/vB.
    /// SwapOut: `fee_rate_spike` is the fee estimate while it holds the
    /// preimage: above `max_fee_rate`, or more than a claim of the opening can
    /// pay.
    Confirming {
        txid: String,
        confs: u32,
        needed: u32,
        #[serde(default)]
        #[cfg_attr(feature = "tsify", serde(alias = "max_fee_rate"))]
        max_fee_rate: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "tsify", serde(alias = "fee_rate_spike"))]
        fee_rate_spike: Option<f64>,
    },
    /// SwapOut only. The preimage may have left: claiming the opening, with
    /// `claim`, its `fee` and its `fee_rate` in sat/vB once our claim is seen.
    /// `fee_rate_spike` is the fee estimate while a bump to it would replace
    /// our claim: the rate to offer.
    Claiming {
        opening: String,
        claim: Option<String>,
        confs: u32,
        #[serde(default)]
        #[serde_as(as = "Option<DisplayFromStr>")]
        #[cfg_attr(feature = "tsify", tsify(type = "string | null"))]
        fee: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "tsify", serde(alias = "fee_rate"))]
        fee_rate: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "tsify", serde(alias = "fee_rate_spike"))]
        fee_rate_spike: Option<f64>,
    },
    /// `fee` is our claim's on a SwapOut, and `None` on a SwapIn, whose
    /// payout is the server's.
    Completed {
        opening: String,
        payout: Option<String>,
        #[serde(default)]
        #[serde_as(as = "Option<DisplayFromStr>")]
        #[cfg_attr(feature = "tsify", tsify(type = "string | null"))]
        fee: Option<u64>,
    },
    /// The swap did not happen, for `reason`. On a SwapOut the server canceled
    /// before any opening, or `opening` is left to its CSV refund, and the
    /// invoice fails back, unless a server that took the preimage refunded as
    /// well, which only the payer's wallet can tell. On a SwapIn the deposit
    /// stays ours, with the rest of `funds`.
    Canceled {
        opening: Option<String>,
        reason: CancelReason,
    },
}

impl Status {
    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Completed { .. } | Self::Canceled { .. })
    }
}

// `max_fee_rate` is finite and `fee_rate_spike` is never set to NaN, so neither
// is NaN.
impl Eq for Status {}

/// Why a swap ended `Canceled`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[cfg_attr(feature = "tsify", serde(rename_all_fields = "camelCase"))]
#[serde(tag = "kind")]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum CancelReason {
    /// The server gave the swap up, in its words: a SwapIn's key, a SwapOut's
    /// report before any opening.
    ServerCanceled(ServerCancel),
    /// SwapIn: the deposit's CSV matured with neither the server's key nor
    /// its preimage.
    CsvMatured,
    /// SwapOut: the server's CSV refund took the opening.
    ServerRefunded,
    /// SwapOut: less than `claim_margin` of the CSV was left before the
    /// preimage went out, so it never will. The invoice fails back once the
    /// server's CSV refund takes the opening, from block `at`.
    ClaimWindowClosed { at: Height },
}

/// The server's cancel in its words: its `ErrorType` name and the message
/// the cancel came with. Shown, never verified.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[cfg_attr(feature = "tsify", serde(rename_all = "camelCase"))]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct ServerCancel {
    #[cfg_attr(feature = "tsify", serde(alias = "error_type"))]
    pub error_type: Option<String>,
    #[cfg_attr(feature = "tsify", serde(alias = "cancel_message"))]
    pub cancel_message: Option<String>,
}

/// SwapIn: one output under the script that is ours, and where its refund
/// stands. The deposit the server was paid for is not listed, nor is an
/// output the server took by its own path.
#[serde_as]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[cfg_attr(feature = "tsify", serde(rename_all = "camelCase"))]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct Fund {
    pub outpoint: Outpoint,
    /// In sats.
    #[serde_as(as = "DisplayFromStr")]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub amount: u64,
    pub state: FundState,
}

/// Where the refund of one `Fund` stands.
#[serde_as]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[cfg_attr(feature = "tsify", serde(rename_all_fields = "camelCase"))]
#[serde(tag = "state")]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum FundState {
    /// Under the CSV, or a coinbase output not yet mature, until `at`, which a
    /// pass always sets, since only confirmed outputs are listed.
    Locked { at: Option<Height> },
    /// Spendable now and worth its refund: the next refund takes it.
    Refundable,
    /// Spendable, but not worth its fee and the smallest output a refund
    /// address takes at the last rate. `run` takes the swap up again once
    /// the rate makes it worth its refund.
    Dust,
    /// In our refund `txid`, not yet in a block. `fee` is the whole
    /// transaction's, shared by every fund it took: group by `txid` before
    /// adding fees up.
    Refunding {
        txid: String,
        #[serde(default)]
        #[serde_as(as = "Option<DisplayFromStr>")]
        #[cfg_attr(feature = "tsify", tsify(type = "string | null"))]
        fee: Option<u64>,
    },
    /// In our refund `txid`, in a block, with `fee` as in `Refunding`.
    Refunded {
        txid: String,
        #[serde(default)]
        #[serde_as(as = "Option<DisplayFromStr>")]
        #[cfg_attr(feature = "tsify", tsify(type = "string | null"))]
        fee: Option<u64>,
    },
}

#[derive(Clone, Debug, Error)]
#[error("store: {0}")]
pub struct StoreError(pub String);

/// Durable records, wanted by id and nothing else.
#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
pub trait SwapStore: MaybeSend + MaybeSync {
    /// Replaces any record already stored under the same swap id.
    async fn save(&self, record: &SwapRecord) -> Result<(), StoreError>;
    async fn load(&self, swap_id: &Uuid) -> Result<Option<SwapRecord>, StoreError>;
    /// Every stored swap id, without reading the records, so one that fails
    /// to load stops only its own swap.
    async fn list(&self) -> Result<Vec<Uuid>, StoreError>;
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl<S: SwapStore + ?Sized> SwapStore for std::sync::Arc<S> {
    async fn save(&self, record: &SwapRecord) -> Result<(), StoreError> {
        (**self).save(record).await
    }

    async fn load(&self, swap_id: &Uuid) -> Result<Option<SwapRecord>, StoreError> {
        (**self).load(swap_id).await
    }

    async fn list(&self) -> Result<Vec<Uuid>, StoreError> {
        (**self).list().await
    }
}

/// Records kept in memory, for tests and short-lived tools.
#[derive(Default)]
pub struct MemoryStore(Mutex<BTreeMap<Uuid, SwapRecord>>);

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl SwapStore for MemoryStore {
    async fn save(&self, record: &SwapRecord) -> Result<(), StoreError> {
        self.0
            .lock()
            .unwrap()
            .insert(record.swap_id, record.clone());
        Ok(())
    }

    async fn load(&self, swap_id: &Uuid) -> Result<Option<SwapRecord>, StoreError> {
        Ok(self.0.lock().unwrap().get(swap_id).cloned())
    }

    async fn list(&self) -> Result<Vec<Uuid>, StoreError> {
        Ok(self.0.lock().unwrap().keys().copied().collect())
    }
}
