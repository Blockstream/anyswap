//! The driver in Kotlin and Swift: the Rust SDK's loop, unchanged, over the
//! SDK's server and Esplora clients and a store, the SDK's own or the app's.
//! Quotes, statuses and records cross as the SDK's own types, with keys,
//! hashes and preimages as hex; a store keeps each record as JSON.

mod error;
mod interfaces;
mod store;
mod types;

use std::sync::{Arc, Mutex};

use anyswap_sdk::{
    api::InfoResponse,
    driver::{
        self, Cancellation, Driver as SdkDriver, Fund, Handle as SdkHandle, IntegratorTerms, Quote,
        RunState, Status, SwapRecord, TargetAmount, Updates as SdkUpdates,
    },
    types::{Chain, SwapType},
    wallet::Wallet as SdkWallet,
};

pub use self::{
    error::DriverError,
    interfaces::{CallbackError, Destinations, Integrator, SwapStore},
    store::memory_store,
    types::{RestoreFailure, RestoreReport},
};
use self::{
    error::{driver_error, invalid},
    interfaces::{AppDestinations, AppIntegrator, AppSwapStore},
};
use crate::{
    client::{AnySwapClient, WebSocketSignals},
    config::{ChainConfig, DriverConfig},
    context::SwapContext,
    esplora::ChainClient,
    rt,
};

fn parse_uuid(swap_id: &str) -> Result<uuid::Uuid, Arc<DriverError>> {
    anyswap_sdk::codec::parse_uuid(swap_id).map_err(invalid)
}

/// A quote for a swap from `source` to `dest` from `info`, a `getInfo`
/// answer, an end being Lightning when its chain is none. `target` pins
/// either end, `receive` or `send`. A SwapOut's claim pays `claimFeeRate`,
/// in sat/vB, which `Driver.swapOut` caps at the chain's `maxFeeRate`; it
/// refuses a quote without one as `InvalidQuote`.
///
/// Needs no wallet and sends no request, so an app can price an amount as the
/// user types it from the `getInfo` answer it keeps. Create the swap within
/// the server's `quoteTtl` of that read, which refuses an older quote as
/// `QuoteExpired`. `terms` are the user's from `Integrator.getTerms`, left out
/// without an integrator.
#[uniffi::export(default(terms = None))]
pub fn quote(
    info: InfoResponse,
    source: Option<Chain>,
    dest: Option<Chain>,
    target: TargetAmount,
    claim_fee_rate: Option<f64>,
    terms: Option<IntegratorTerms>,
) -> Result<Quote, Arc<DriverError>> {
    driver::quote(&info, source, dest, target, claim_fee_rate, terms).map_err(driver_error)
}

/// Every check `claimInvoice` fails for a SwapIn against `quote`, none when
/// `Driver.swapIn` would take it: it must be on the quote's network, for its
/// `receiveAmount`, and outlast the `minConfs + 1` blocks a deposit takes to
/// confirm. Each failure's `code` names the check, and an invoice that does
/// not parse fails only `InvoiceUnreadable`. `config` is the chain's config as
/// given to `Driver.withChain`. Lets an app show everything wrong with an
/// invoice as the user enters it.
#[uniffi::export(default(config = None))]
pub fn check_invoice(
    quote: Quote,
    claim_invoice: &str,
    config: Option<ChainConfig>,
) -> Vec<Arc<DriverError>> {
    let refused = match quote.source_chain {
        Some(chain) => {
            let config = config.unwrap_or_default().over(chain);
            driver::check_invoice(&quote, claim_invoice, &config)
        }
        None => vec![driver::DriverError::WrongSwapType],
    };
    refused.into_iter().map(driver_error).collect()
}

/// What a call on a driver a `with` method took over panics with.
const TAKEN: &str = "this driver was taken over by a with method; use the one it returned";

/// Runs swaps to completion: creates each from a quote, funds or pays it,
/// claims or refunds it, and saves every change to the store, so a restart
/// resumes where it left off. Build one at startup and register a chain client
/// per chain, then either call `run` and watch `subscribe`, or drive one swap
/// at a time through its `SwapHandle`.
///
/// The `with` methods take the driver over and return the one to use, so
/// chain them or assign the result: `driver = driver.withChain(...)`. The
/// driver they were called on is gone: a call on it is a programming error,
/// which Kotlin throws as an `InternalException` and Swift traps on.
#[derive(uniffi::Object)]
pub struct Driver {
    // None once a `with` method took it over.
    inner: Mutex<Option<SdkDriver<SdkWallet>>>,
}

impl Driver {
    fn wrap(inner: SdkDriver<SdkWallet>) -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(Some(inner)),
        })
    }

    /// The driver, for a call: a clone shares everything a clone of the Rust
    /// driver does.
    fn driver(&self) -> SdkDriver<SdkWallet> {
        // Unlocked before the panic, so every later call panics the same way.
        let driver = self.inner.lock().unwrap().clone();
        driver.expect(TAKEN)
    }

    /// The driver, for a `with` method, which leaves none behind.
    fn take(&self) -> SdkDriver<SdkWallet> {
        let driver = self.inner.lock().unwrap().take();
        driver.expect(TAKEN)
    }
}

#[uniffi::export]
impl Driver {
    /// A driver over `server`, an `AnySwapClient` with a wallet, and `store`,
    /// where records live between passes and across restarts.
    #[uniffi::constructor]
    pub fn new(
        ctx: Arc<SwapContext>,
        server: Arc<AnySwapClient>,
        store: Arc<dyn SwapStore>,
    ) -> Arc<Self> {
        Self::wrap(SdkDriver::new(
            ctx.inner().clone(),
            server.inner().clone(),
            AppSwapStore(store),
        ))
    }

    /// Registers the client's chain with it, under the chain's defaults with
    /// `config` applied over them; a chain without a client cannot be swapped
    /// on. Throws an `Invalid` error for a `minConfs` of 0, or a `maxFeeRate`
    /// that is not finite and positive.
    #[uniffi::method(default(config = None))]
    pub fn with_chain(
        &self,
        client: ChainClient,
        config: Option<ChainConfig>,
    ) -> Result<Arc<Self>, Arc<DriverError>> {
        let config = config.unwrap_or_default();
        let driver = self.take();
        let driver = match client {
            ChainClient::Bitcoin(esplora) => driver.with_chain(
                Chain::Bitcoin,
                esplora.inner().clone(),
                config.over(Chain::Bitcoin),
            ),
            ChainClient::Liquid(esplora) => driver.with_chain(
                Chain::Liquid,
                esplora.inner().clone(),
                config.over(Chain::Liquid),
            ),
        };
        Ok(Self::wrap(driver.map_err(driver_error)?))
    }

    /// Sets the driver-wide knobs, each one left out at its default.
    pub fn with_config(&self, config: DriverConfig) -> Arc<Self> {
        Self::wrap(self.take().with_config(config.into()))
    }

    /// Takes the server's WebSocket to pace the loops by; without it they pace
    /// on the poll interval alone.
    pub fn with_signals(&self, signals: Arc<WebSocketSignals>) -> Arc<Self> {
        Self::wrap(self.take().with_signals(signals.client().signals()))
    }

    /// Takes the hook asked for an address when a swap is created without
    /// one: `swapOut` with no `claimAddress`, and a SwapIn with no refund
    /// address once there is something to take.
    pub fn with_destinations(&self, destinations: Arc<dyn Destinations>) -> Arc<Self> {
        Self::wrap(self.take().with_destinations(AppDestinations(destinations)))
    }

    /// Attributes every swap this driver creates to the integrator
    /// `integrator_id`, with a JWT `integrator` gets for each, and quotes on
    /// the terms it gives.
    pub fn with_integrator(
        &self,
        integrator_id: String,
        integrator: Arc<dyn Integrator>,
    ) -> Arc<Self> {
        Self::wrap(
            self.take()
                .with_integrator(integrator_id, AppIntegrator(integrator)),
        )
    }

    /// Wakes any loop waiting on `swapId`, as a signal from the channel
    /// would.
    pub fn signal(&self, swap_id: &str) -> Result<(), Arc<DriverError>> {
        self.driver().signal(parse_uuid(swap_id)?);
        Ok(())
    }

    /// A quote for a swap from `source` to `dest`, an end being Lightning
    /// when its chain is none: one read of the server's terms for one amount,
    /// with the `quoteId` that locks its base fee for the server's
    /// `quoteTtl`. `target` pins either end, `receive` or `send`. Show it, and
    /// create the swap when the user accepts. A SwapOut quote also reads the
    /// chain's fee estimate for its claim, so it fails while Esplora is
    /// unreachable.
    pub async fn quote(
        &self,
        source: Option<Chain>,
        dest: Option<Chain>,
        target: TargetAmount,
    ) -> Result<Quote, Arc<DriverError>> {
        let driver = self.driver();
        rt::run(async move { driver.quote(source, dest, target).await })
            .await
            .map_err(driver_error)
    }

    /// Creates a SwapIn against `quote` with the invoice minted for its
    /// `receiveAmount`. The handle carries where and how much to deposit. A
    /// `refundAddress` is signed with the request and paid by any refund;
    /// without one the `Destinations` hook is asked when there is something to
    /// take, or `SwapHandle.refund` is called with an address. Refused unless
    /// the server waits out the chain's `fundingTimeout` and `minConfs + 1`
    /// blocks more, and the invoice outlasts those blocks.
    #[uniffi::method(default(refund_address = None))]
    pub async fn swap_in(
        &self,
        quote: Quote,
        claim_invoice: String,
        refund_address: Option<String>,
    ) -> Result<Arc<SwapHandle>, Arc<DriverError>> {
        let driver = self.driver();
        let swap =
            rt::run(async move { driver.swap_in(quote, claim_invoice, refund_address).await })
                .await
                .map_err(driver_error)?;
        Ok(SwapHandle::wrap(swap))
    }

    /// Creates a SwapOut against `quote` paying `claimAddress`, or the
    /// address the `Destinations` hook gives without one. The handle carries
    /// the hold invoice to pay. The claim pays the quote's `claimFeeRate`, at
    /// most the chain's `maxFeeRate`, and a quote without a valid one fails
    /// with `InvalidQuote`. Refused, and canceled at the server, when the hold
    /// invoice outlasts the chain's `fundingTimeout`.
    #[uniffi::method(default(claim_address = None))]
    pub async fn swap_out(
        &self,
        quote: Quote,
        claim_address: Option<String>,
    ) -> Result<Arc<SwapHandle>, Arc<DriverError>> {
        let driver = self.driver();
        let swap = rt::run(async move { driver.swap_out(quote, claim_address).await })
            .await
            .map_err(driver_error)?;
        Ok(SwapHandle::wrap(swap))
    }

    /// The stored swap as a fresh handle, or none.
    pub async fn get(&self, swap_id: String) -> Result<Option<Arc<SwapHandle>>, Arc<DriverError>> {
        let swap_id = parse_uuid(&swap_id)?;
        let driver = self.driver();
        let swap = rt::run(async move { driver.get(swap_id).await })
            .await
            .map_err(driver_error)?;
        Ok(swap.map(SwapHandle::wrap))
    }

    /// Rebuilds one swap from the server's copy of the signed request that
    /// created it, verified against this wallet's identity key, for a store
    /// that lost it. It is `Restoring` until its first pass, which `run`
    /// makes, or `step`. A record already stored is returned as it is.
    pub async fn restore(&self, swap_id: String) -> Result<Arc<SwapHandle>, Arc<DriverError>> {
        let swap_id = parse_uuid(&swap_id)?;
        let driver = self.driver();
        let swap = rt::run(async move { driver.restore(swap_id).await })
            .await
            .map_err(driver_error)?;
        Ok(SwapHandle::wrap(swap))
    }

    /// Rebuilds every swap the server lists for this wallet that the store
    /// lacks, as `restore` does one. Returns the ids restored and, for each
    /// swap that failed a check, which one; a swap the server holds no signed
    /// request for fails as `Unsigned`.
    pub async fn restore_all(&self) -> Result<RestoreReport, Arc<DriverError>> {
        let driver = self.driver();
        let report = rt::run(async move { driver.restore_all().await })
            .await
            .map_err(driver_error)?;
        Ok(report.into())
    }

    /// Drives every swap in the store that is not quiet, in the background,
    /// until `stop`. Every pass lists the store, so a swap created or
    /// restored is driven from the next pass on; a second call is a no-op. A
    /// swap found quiet is not read again until this driver saves it or the
    /// rate makes a `Dust` fund of it worth its refund.
    /// Watch `subscribe` for what changed.
    pub fn run(&self) {
        rt::runtime().spawn(self.driver().run());
    }

    /// Ends `run` after the pass in flight. Final: a stopped driver does not
    /// run again, and its `Updates` end once drained. Handles still `step` and
    /// `advance`.
    pub fn stop(&self) {
        self.driver().stop();
    }

    /// Returns once `run` has exited and no pass writes to the store.
    pub async fn wait_stopped(&self) {
        let driver = self.driver();
        rt::run(async move { driver.wait_stopped().await }).await;
    }

    /// Where `run` is: `Idle` before it, then `Running`, `Stopping` and
    /// `Stopped`.
    pub fn state(&self) -> RunState {
        self.driver().state()
    }

    /// Every swap a pass changed, from `run` and from `SwapHandle.step`.
    pub fn subscribe(&self) -> Arc<Updates> {
        Arc::new(Updates {
            inner: Arc::new(tokio::sync::Mutex::new(self.driver().subscribe())),
        })
    }
}

/// A swap bound to its driver: its id and type, and the calls that act on
/// it. It keeps no copy of the swap, so every read is the store's or the
/// driver's newest.
#[derive(uniffi::Object)]
pub struct SwapHandle {
    inner: SdkHandle<SdkWallet>,
}

impl SwapHandle {
    fn wrap(inner: SdkHandle<SdkWallet>) -> Arc<Self> {
        Arc::new(Self { inner })
    }
}

#[uniffi::export]
impl SwapHandle {
    pub fn swap_id(&self) -> String {
        self.inner.swap_id().to_string()
    }

    /// `SwapIn` or `SwapOut`.
    pub fn swap_type(&self) -> SwapType {
        self.inner.swap_type()
    }

    /// The stored status, as the last pass left it.
    pub async fn status(&self) -> Result<Status, Arc<DriverError>> {
        let swap = self.inner.clone();
        rt::run(async move { swap.status().await })
            .await
            .map_err(driver_error)
    }

    /// `Completed` or `Canceled`: the deal is settled. A SwapIn's `funds` may
    /// still be moving.
    pub async fn is_terminal(&self) -> Result<bool, Arc<DriverError>> {
        let status: Status = self.status().await?;
        Ok(status.is_terminal())
    }

    /// The stored record, as a `SwapStore` keeps it.
    pub async fn record(&self) -> Result<SwapRecord, Arc<DriverError>> {
        let swap = self.inner.clone();
        rt::run(async move { swap.record().await })
            .await
            .map_err(driver_error)
    }

    /// The error of this swap's last failing pass under `run`, none after a
    /// working one.
    pub fn error(&self) -> Option<Arc<DriverError>> {
        self.inner.error().map(|e| Arc::new(DriverError::from(&e)))
    }

    /// The error of the last pass that could not read this swap at the
    /// server, which leaves the record's `serverStatus` as an earlier read
    /// left it; none once a read works or the swap has ended.
    pub fn server_error(&self) -> Option<Arc<DriverError>> {
        self.inner
            .server_error()
            .map(|e| Arc::new(DriverError::from(&e)))
    }

    /// SwapIn: the deposit address; the record's `sendAmount` goes here.
    pub async fn address(&self) -> Result<String, Arc<DriverError>> {
        let swap = self.inner.clone();
        rt::run(async move { swap.address().await })
            .await
            .map_err(driver_error)
    }

    /// SwapOut: the hold invoice to pay; the record's `sendAmount` is its
    /// amount.
    pub async fn claim_invoice(&self) -> Result<String, Arc<DriverError>> {
        let swap = self.inner.clone();
        rt::run(async move { swap.claim_invoice().await })
            .await
            .map_err(driver_error)
    }

    /// One pass, now. Returns the status it left.
    pub async fn step(&self) -> Result<Status, Arc<DriverError>> {
        let swap = self.inner.clone();
        rt::run(async move { swap.step().await })
            .await
            .map_err(driver_error)
    }

    /// Waits for a signal, though at least 5 s, or the poll interval, whichever
    /// comes first, then makes one pass. Returns the status it left.
    pub async fn advance(&self) -> Result<Status, Arc<DriverError>> {
        let swap = self.inner.clone();
        rt::run(async move { swap.advance().await })
            .await
            .map_err(driver_error)
    }

    /// Asks the server to cancel: `Requested` means the swap is canceled or
    /// closes when the server confirms it, and `TooLate` means the payment
    /// landed first and the swap continues.
    pub async fn cancel(&self) -> Result<Cancellation, Arc<DriverError>> {
        let swap = self.inner.clone();
        rt::run(async move { swap.cancel().await })
            .await
            .map_err(driver_error)
    }

    /// SwapIn: what under the script is ours, as the last pass left it.
    pub async fn funds(&self) -> Result<Vec<Fund>, Arc<DriverError>> {
        let swap = self.inner.clone();
        rt::run(async move { swap.funds().await })
            .await
            .map_err(driver_error)
    }

    /// SwapIn: one pass that refunds the `Refundable` funds to `destination`,
    /// in any status. An earlier refund still `Refunding` is replaced once the
    /// fee estimate is above its rate. The txid, or none with nothing
    /// refundable yet or the earlier refund standing. `destination` must be an
    /// address of the swap's network, confidential on Liquid, or the refund is
    /// refused.
    pub async fn refund(&self, destination: String) -> Result<Option<String>, Arc<DriverError>> {
        let swap = self.inner.clone();
        rt::run(async move { swap.refund(&destination).await })
            .await
            .map_err(driver_error)
    }

    /// SwapOut only. Raises the claim's rate to `feeRate` sat/vB, and the next
    /// pass replaces the claim in the mempool. Returning means the rate is
    /// kept, not that a node took the replacement. Fails with `WrongSwapType`
    /// on a SwapIn, and with `NotBumpable` unless `feeRate` is at least 1
    /// sat/vB on Bitcoin, or 0.8 on Liquid, above the claim's rate and within
    /// `maxFeeRate`.
    pub async fn bump(&self, fee_rate: f64) -> Result<(), Arc<DriverError>> {
        let swap = self.inner.clone();
        rt::run(async move { swap.bump(fee_rate).await })
            .await
            .map_err(driver_error)
    }
}

/// Every swap a pass changed, as `run` and `step` produce them, plus a handle
/// for every failing pass under `run`. Call `next` until it returns none.
#[derive(uniffi::Object)]
pub struct Updates {
    inner: Arc<tokio::sync::Mutex<SdkUpdates<SdkWallet>>>,
}

#[uniffi::export]
impl Updates {
    /// The next changed swap, or none once the driver is stopped and drained,
    /// or gone.
    pub async fn next(&self) -> Option<Arc<SwapHandle>> {
        let updates = self.inner.clone();
        let swap = rt::run(async move { updates.lock().await.next().await }).await;
        swap.map(SwapHandle::wrap)
    }
}
