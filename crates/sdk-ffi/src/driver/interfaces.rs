//! The driver's traits implemented in Kotlin or Swift. The app brings its own
//! store and, if it wants, its destinations and integrator, and the loop runs
//! in Rust over them.

use std::sync::Arc;

use anyswap_sdk::{
    api::SwapClaim,
    codec::parse_uuid,
    driver::{
        Destinations as SdkDestinations, Integrator as SdkIntegrator, IntegratorError,
        IntegratorTerms, StoreError, SwapRecord, SwapStore as SdkSwapStore,
    },
    types::Chain,
};
use async_trait::async_trait;
use uuid::Uuid;

/// What a method of the app's `SwapStore`, `Destinations` or `Integrator`
/// throws. Any other
/// error it throws reaches the driver as this one.
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum CallbackError {
    // Named `reason`, since Kotlin's exception has a `message` of its own.
    #[error("{reason}")]
    Failed { reason: String },
}

impl From<uniffi::UnexpectedUniFFICallbackError> for CallbackError {
    fn from(e: uniffi::UnexpectedUniFFICallbackError) -> Self {
        Self::Failed { reason: e.reason }
    }
}

/// Durable swap records, wanted by id and nothing else. Back it with anything
/// that outlives the app, keeping each record as the string given: the SDK
/// writes it as JSON in a form a later SDK can upgrade. Read a record's fields
/// through `SwapHandle.record` instead. Must return promptly: the driver waits
/// on each call while it holds the swap's lock.
#[uniffi::export(with_foreign)]
#[async_trait]
pub trait SwapStore: Send + Sync {
    /// Replaces any record already stored under the same `swapId`.
    async fn save(&self, swap_id: String, record: String) -> Result<(), CallbackError>;
    async fn load(&self, swap_id: String) -> Result<Option<String>, CallbackError>;
    /// Every stored `swapId`, without reading the records, so one that fails
    /// to load stops only its own swap.
    async fn list(&self) -> Result<Vec<String>, CallbackError>;
}

/// Where funds land when a swap is created without an address. A throw fails
/// whatever asked for one. Must return promptly: the loop ticks swaps one at
/// a time and waits on it.
#[uniffi::export(with_foreign)]
#[async_trait]
pub trait Destinations: Send + Sync {
    /// Where a SwapOut on `chain` claims to; asked at creation.
    async fn claim_address(&self, chain: Chain) -> Result<String, CallbackError>;
    /// Where a SwapIn on `chain` refunds to; asked once it has something
    /// spendable under the script, and kept as its refund address once a
    /// refund to it is out. An address of another network, or on Liquid one
    /// that is not confidential, fails the refund, and the next pass asks
    /// again.
    async fn refund_address(&self, chain: Chain) -> Result<String, CallbackError>;
}

/// Your server, as the driver asks it to attribute swaps to you. A throw, or
/// no answer within `serverTimeout`, fails the create or the quote that asked.
#[uniffi::export(with_foreign)]
#[async_trait]
pub trait Integrator: Send + Sync {
    /// A JWT your server signs for `swap`, asked right before each create.
    /// Send your server `swapClaimToJson(swap)`, and sign that JSON as the
    /// JWT's `swap` claim.
    async fn get_jwt(&self, swap: SwapClaim) -> Result<String, CallbackError>;
    /// The user's terms for a swap from `source` to `dest`, an end being
    /// Lightning when its chain is none; asked by each quote.
    async fn get_terms(
        &self,
        source: Option<Chain>,
        dest: Option<Chain>,
    ) -> Result<IntegratorTerms, CallbackError>;
}

/// `swap` as the JSON the server reads in a JWT's `swap` claim. Encoding it
/// any other way, such as with camelCase names, refuses the JWT.
#[uniffi::export]
pub fn swap_claim_to_json(swap: SwapClaim) -> String {
    serde_json::to_string(&swap).expect("a SwapClaim always serializes")
}

/// A user's terms from its integrator, in place of `/v1/info`'s, though a
/// price above the public one is never used.
// Exported from this crate rather than the SDK's: UniFFI's Kotlin bindings
// cannot return another crate's record from an async callback.
#[uniffi::remote(Record)]
pub struct IntegratorTerms {
    /// The price, in ppm.
    pub service_ppm: u64,
    /// The smallest and largest `receiveAmount`, in sats.
    pub min_amount: u64,
    pub max_amount: u64,
}

/// The app's `SwapStore` as the driver's.
pub(super) struct AppSwapStore(pub(super) Arc<dyn SwapStore>);

fn store_error(e: CallbackError) -> StoreError {
    StoreError(e.to_string())
}

#[async_trait]
impl SdkSwapStore for AppSwapStore {
    async fn save(&self, record: &SwapRecord) -> Result<(), StoreError> {
        let json = serde_json::to_string(record).map_err(|e| StoreError(e.to_string()))?;
        self.0
            .save(record.swap_id.to_string(), json)
            .await
            .map_err(store_error)
    }

    async fn load(&self, swap_id: &Uuid) -> Result<Option<SwapRecord>, StoreError> {
        let json = self
            .0
            .load(swap_id.to_string())
            .await
            .map_err(store_error)?;
        json.map(|json| {
            serde_json::from_str(&json)
                .map_err(|e| StoreError(format!("record {swap_id} does not parse: {e}")))
        })
        .transpose()
    }

    async fn list(&self) -> Result<Vec<Uuid>, StoreError> {
        let ids = self.0.list().await.map_err(store_error)?;
        ids.iter()
            .map(|id| parse_uuid(id).map_err(|e| StoreError(e.to_string())))
            .collect()
    }
}

/// The app's `Destinations` as the driver's.
pub(super) struct AppDestinations(pub(super) Arc<dyn Destinations>);

#[async_trait]
impl SdkDestinations for AppDestinations {
    async fn claim_address(&self, chain: Chain) -> Result<String, String> {
        self.0.claim_address(chain).await.map_err(|e| e.to_string())
    }

    async fn refund_address(&self, chain: Chain) -> Result<String, String> {
        self.0
            .refund_address(chain)
            .await
            .map_err(|e| e.to_string())
    }
}

/// The app's `Integrator` as the driver's.
pub(super) struct AppIntegrator(pub(super) Arc<dyn Integrator>);

fn integrator_error(e: CallbackError) -> IntegratorError {
    IntegratorError(e.to_string())
}

#[async_trait]
impl SdkIntegrator for AppIntegrator {
    async fn jwt(&self, swap: &SwapClaim) -> Result<String, IntegratorError> {
        self.0.get_jwt(swap.clone()).await.map_err(integrator_error)
    }

    async fn terms(
        &self,
        source: Option<Chain>,
        dest: Option<Chain>,
    ) -> Result<IntegratorTerms, IntegratorError> {
        self.0
            .get_terms(source, dest)
            .await
            .map_err(integrator_error)
    }
}
