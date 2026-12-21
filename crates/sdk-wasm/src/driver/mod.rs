//! The driver in the browser: the Rust SDK's loop, unchanged, over a server
//! client, a chain client, a store, a signal channel and an integrator, each
//! the SDK's own or the page's. Quotes, statuses and records cross as the JSON form of the
//! Rust types, typed in the `.d.ts` by the declarations the SDK derives, with
//! amounts in sats as decimal strings and every integer a number.

mod error;
mod interfaces;
mod store;
mod types;

use anyswap_sdk::{
    api::InfoResponse,
    driver::{
        self, Config as SdkConfig, Driver as SdkDriver, Fund, Handle as SdkHandle, IntegratorTerms,
        Quote, Status, SwapRecord, TargetAmount, Updates as SdkUpdates, spawn,
    },
    types::Chain,
    wallet::Wallet as SdkWallet,
};
use serde::{Serialize, de::DeserializeOwned};
use tsify::{Ts, Tsify};
use wasm_bindgen::prelude::*;

use self::error::invalid;
pub use self::{
    error::{DriverError, is_driver_error},
    interfaces::{
        JsChainClient, JsDestinations, JsIntegrator, JsServerClient, JsSignals, JsSwapStore,
    },
    store::MemoryStore,
    types::{Cancellation, RestoreFailure, RestoreReport, RunState},
};
use crate::{
    config::{ChainConfig, DriverConfig},
    context::SwapContext,
    js,
};

fn parse_uuid(swap_id: &str) -> Result<uuid::Uuid, DriverError> {
    anyswap_sdk::codec::parse_uuid(swap_id).map_err(invalid)
}

fn typed<T: Tsify + Serialize>(value: &T) -> Result<Ts<T>, DriverError> {
    js::typed(value).map_err(invalid)
}

fn rust<T: Tsify + DeserializeOwned>(value: Ts<T>, what: &str) -> Result<T, DriverError> {
    js::rust(value, what).map_err(invalid)
}

/// A quote for a swap from `source` to `dest` from `info`, a `getInfo`
/// answer, an end being Lightning when its chain is `null`. `target` pins
/// either end, `{ receive }` or `{ send }`. A swap-out's claim pays
/// `claimFeeRate`, in sat/vB, which `Driver.swapOut` caps at the chain's
/// `maxFeeRate`; it refuses a quote without one as `InvalidQuote`.
///
/// Needs no wallet and sends no request, so an app can price an amount as the
/// user types it from the `getInfo` answer it keeps. Create the swap within
/// the server's `quote_ttl` of that read, which refuses an older quote as
/// `QuoteExpired`. `terms` are the user's from `Integrator.getTerms`, left out
/// without an integrator.
#[wasm_bindgen]
pub fn quote(
    info: Ts<InfoResponse>,
    source: Option<Ts<Chain>>,
    dest: Option<Ts<Chain>>,
    target: Ts<TargetAmount>,
    #[wasm_bindgen(js_name = claimFeeRate)] claim_fee_rate: Option<f64>,
    terms: Option<Ts<IntegratorTerms>>,
) -> Result<Ts<Quote>, DriverError> {
    let info = rust(info, "info")?;
    let source = source.map(|chain| rust(chain, "chain")).transpose()?;
    let dest = dest.map(|chain| rust(chain, "chain")).transpose()?;
    let target = rust(target, "target amount")?;
    let terms = terms.map(|terms| rust(terms, "terms")).transpose()?;
    typed(&driver::quote(
        &info,
        source,
        dest,
        target,
        claim_fee_rate,
        terms,
    )?)
}

/// Every check `claimInvoice` fails for a swap-in against `quote`, none when
/// `Driver.swapIn` would take it: it must be on the quote's network, for its
/// `receiveAmount`, and outlast the `minConfs + 1` blocks a deposit takes to
/// confirm. Each failure's `code` names the check, and an invoice that does
/// not parse fails only `InvoiceUnreadable`. `config` is the chain's config as
/// given to `Driver.withChain`. Lets an app show everything wrong with an
/// invoice as the user enters it; throws only for an argument it cannot read.
#[wasm_bindgen(js_name = checkInvoice, unchecked_return_type = "DriverError[]")]
pub fn check_invoice(
    quote: Ts<Quote>,
    #[wasm_bindgen(js_name = claimInvoice)] claim_invoice: &str,
    config: Option<Ts<ChainConfig>>,
) -> Result<Vec<JsValue>, DriverError> {
    let quote = rust(quote, "quote")?;
    let refused = match quote.source_chain {
        Some(chain) => {
            let config = match config {
                Some(config) => rust(config, "chain config")?,
                None => ChainConfig::default(),
            };
            driver::check_invoice(&quote, claim_invoice, &config.over(chain))
        }
        None => vec![driver::DriverError::WrongSwapType],
    };
    Ok(refused
        .iter()
        .map(|e| DriverError::from(e).into())
        .collect())
}

/// Runs swaps to completion: creates each from a quote, funds or pays it,
/// claims or refunds it, and saves every change to the store, so a restart
/// resumes where it left off. Build one at startup and register a chain client
/// per chain, then either call `run` and watch `subscribe`, or drive one swap
/// at a time through its `SwapHandle`.
///
/// The `with` methods take the driver over and return the one to use, so
/// chain them or assign the result: `driver = driver.withChain(...)`. The
/// driver they were called on is gone.
#[wasm_bindgen]
pub struct Driver {
    inner: SdkDriver<SdkWallet>,
}

#[wasm_bindgen]
impl Driver {
    /// A driver over `server`, typically an `AnySwapClient` with a wallet,
    /// and `store`, where records live between passes and across restarts.
    /// Throws an `Invalid` error outside a secure context: a page served over
    /// plain HTTP has no Web Locks, so tabs over one store could not take
    /// turns on a swap.
    #[wasm_bindgen(constructor)]
    pub fn new(
        ctx: &SwapContext,
        server: JsServerClient,
        store: JsSwapStore,
    ) -> Result<Driver, DriverError> {
        let secure = js_sys::Reflect::get(&js_sys::global(), &"isSecureContext".into())
            .ok()
            .and_then(|secure| secure.as_bool());
        if secure == Some(false) {
            return Err(invalid(
                "the driver needs a secure context, HTTPS or localhost, for the Web Locks \
                 that let tabs over one store take turns on a swap",
            ));
        }
        Ok(Driver {
            inner: SdkDriver::new(ctx.inner().clone(), server, store),
        })
    }

    /// Registers `chain` with its client, under the chain's defaults with
    /// `config` applied over them; a chain without a client cannot be swapped
    /// on. Throws an `Invalid` error for a `minConfs` of 0, or a `maxFeeRate`
    /// that is not finite and positive.
    #[wasm_bindgen(js_name = withChain)]
    pub fn with_chain(
        self,
        chain: Ts<Chain>,
        client: JsChainClient,
        config: Option<Ts<ChainConfig>>,
    ) -> Result<Driver, DriverError> {
        let chain = rust(chain, "chain")?;
        let config = match config {
            Some(config) => rust(config, "chain config")?,
            None => ChainConfig::default(),
        };
        Ok(Driver {
            inner: self.inner.with_chain(chain, client, config.over(chain))?,
        })
    }

    /// Sets the driver-wide knobs, each one left out at its default.
    #[wasm_bindgen(js_name = withConfig)]
    pub fn with_config(self, config: Ts<DriverConfig>) -> Result<Driver, DriverError> {
        let config: SdkConfig = rust(config, "config")?.into();
        Ok(Driver {
            inner: self.inner.with_config(config),
        })
    }

    /// Takes a push channel to pace the loops by, typically
    /// `WebSocketSignals`; without one they pace on the poll interval alone.
    #[wasm_bindgen(js_name = withSignals)]
    pub fn with_signals(self, signals: JsSignals) -> Driver {
        Driver {
            inner: self.inner.with_signals(signals),
        }
    }

    /// Takes the hook asked for an address when a swap is created without
    /// one: `swapOut` with no `claimAddress`, and a swap-in with no refund
    /// address once there is something to take.
    #[wasm_bindgen(js_name = withDestinations)]
    pub fn with_destinations(self, destinations: JsDestinations) -> Driver {
        Driver {
            inner: self.inner.with_destinations(destinations),
        }
    }

    /// Attributes every swap this driver creates to the integrator
    /// `integratorId`, with a JWT `integrator` gets for each, and quotes on
    /// the terms it gives.
    #[wasm_bindgen(js_name = withIntegrator)]
    pub fn with_integrator(
        self,
        #[wasm_bindgen(js_name = integratorId)] integrator_id: String,
        integrator: JsIntegrator,
    ) -> Driver {
        Driver {
            inner: self
                .inner
                .with_integrator(integrator_id, interfaces::AppIntegrator(integrator)),
        }
    }

    /// Wakes any loop waiting on `swapId`, as a signal from the channel
    /// would.
    pub fn signal(
        &self,
        #[wasm_bindgen(js_name = swapId)] swap_id: &str,
    ) -> Result<(), DriverError> {
        self.inner.signal(parse_uuid(swap_id)?);
        Ok(())
    }

    /// A quote for a swap from `source` to `dest`, an end being Lightning
    /// when its chain is `null`: one read of the server's terms for one
    /// amount, with the `quoteId` that locks its base fee for the server's
    /// `quote_ttl`.
    /// `target` pins either end, `{ receive }` or `{ send }`. Show it, and
    /// create the swap when the user accepts. A swap-out quote also reads the
    /// chain's fee estimate for its claim, so it fails while Esplora is
    /// unreachable.
    pub async fn quote(
        &self,
        source: Option<Ts<Chain>>,
        dest: Option<Ts<Chain>>,
        target: Ts<TargetAmount>,
    ) -> Result<Ts<Quote>, DriverError> {
        let source = source.map(|chain| rust(chain, "chain")).transpose()?;
        let dest = dest.map(|chain| rust(chain, "chain")).transpose()?;
        let target = rust(target, "target amount")?;
        typed(&self.inner.quote(source, dest, target).await?)
    }

    /// Creates a swap-in against `quote` with the invoice minted for its
    /// `receiveAmount`. The handle carries where and how much to deposit. A
    /// `refundAddress` is signed with the request and paid by any refund;
    /// without one the `Destinations` hook is asked when there is something to
    /// take, or `SwapHandle.refund` is called with an address. Refused unless
    /// the server waits out the chain's `fundingTimeout` and `minConfs + 1`
    /// blocks more, and the invoice outlasts those blocks.
    #[wasm_bindgen(js_name = swapIn)]
    pub async fn swap_in(
        &self,
        quote: Ts<Quote>,
        #[wasm_bindgen(js_name = claimInvoice)] claim_invoice: String,
        #[wasm_bindgen(js_name = refundAddress)] refund_address: Option<String>,
    ) -> Result<SwapHandle, DriverError> {
        let quote = rust(quote, "quote")?;
        let swap = self
            .inner
            .swap_in(quote, claim_invoice, refund_address)
            .await?;
        Ok(SwapHandle { inner: swap })
    }

    /// Creates a swap-out against `quote` paying `claimAddress`, or the
    /// address the `Destinations` hook gives without one. The handle carries
    /// the hold invoice to pay. The claim pays the quote's `claimFeeRate`, at
    /// most the chain's `maxFeeRate`, and a quote without a valid one fails
    /// with `InvalidQuote`. Refused, and canceled at the server, when the hold
    /// invoice outlasts the chain's `fundingTimeout`.
    #[wasm_bindgen(js_name = swapOut)]
    pub async fn swap_out(
        &self,
        quote: Ts<Quote>,
        #[wasm_bindgen(js_name = claimAddress)] claim_address: Option<String>,
    ) -> Result<SwapHandle, DriverError> {
        let quote = rust(quote, "quote")?;
        let swap = self.inner.swap_out(quote, claim_address).await?;
        Ok(SwapHandle { inner: swap })
    }

    /// The stored swap as a fresh handle, or `undefined`.
    pub async fn get(
        &self,
        #[wasm_bindgen(js_name = swapId)] swap_id: String,
    ) -> Result<Option<SwapHandle>, DriverError> {
        let swap = self.inner.get(parse_uuid(&swap_id)?).await?;
        Ok(swap.map(|inner| SwapHandle { inner }))
    }

    /// Rebuilds one swap from the server's copy of the signed request that
    /// created it, verified against this wallet's identity key, for a store
    /// that lost it. It is `Restoring` until its first pass, which `run`
    /// makes, or `step`. A record already stored is returned as it is.
    pub async fn restore(
        &self,
        #[wasm_bindgen(js_name = swapId)] swap_id: String,
    ) -> Result<SwapHandle, DriverError> {
        let inner = self.inner.restore(parse_uuid(&swap_id)?).await?;
        Ok(SwapHandle { inner })
    }

    /// Rebuilds every swap the server lists for this wallet that the store
    /// lacks, as `restore` does one. Resolves to the ids restored and, for
    /// each swap that failed a check, which one; a swap the server holds no
    /// signed request for fails as unsigned.
    #[wasm_bindgen(js_name = restoreAll)]
    pub async fn restore_all(&self) -> Result<RestoreReport, DriverError> {
        let report = self.inner.restore_all().await?;
        Ok(report.into())
    }

    /// Drives every swap in the store that is not quiet, in the background,
    /// until `stop`. Every pass lists the store, so a swap created or
    /// restored is driven from the next pass on; a second call is a no-op. A
    /// swap found quiet is not read again until this driver saves it or the
    /// rate makes a `Dust` fund of it worth its refund.
    /// Watch `subscribe` for what changed.
    pub fn run(&self) {
        spawn(self.inner.run());
    }

    /// Ends `run` after the pass in flight. Final: a stopped driver does not
    /// run again, and its `Updates` end once drained. Handles still `step` and
    /// `advance`.
    pub fn stop(&self) {
        self.inner.stop();
    }

    /// Resolves once `run` has exited and no pass writes to the store.
    #[wasm_bindgen(js_name = waitStopped)]
    pub async fn wait_stopped(&self) {
        self.inner.wait_stopped().await;
    }

    /// Where `run` is: `Idle` before it, then `Running`, `Stopping` and
    /// `Stopped`.
    #[wasm_bindgen(getter)]
    pub fn state(&self) -> RunState {
        self.inner.state().into()
    }

    /// Every swap a pass changed, from `run` and from `SwapHandle.step`.
    pub fn subscribe(&self) -> Updates {
        Updates {
            inner: self.inner.subscribe(),
        }
    }
}

/// A swap bound to its driver: its id and type, and the calls that act on
/// it. It keeps no copy of the swap, so every read is the store's or the
/// driver's newest.
#[wasm_bindgen]
pub struct SwapHandle {
    inner: SdkHandle<SdkWallet>,
}

#[wasm_bindgen]
impl SwapHandle {
    #[wasm_bindgen(getter, js_name = swapId)]
    pub fn swap_id(&self) -> String {
        self.inner.swap_id().to_string()
    }

    /// `SwapIn` or `SwapOut`.
    #[wasm_bindgen(getter, js_name = swapType, unchecked_return_type = "SwapType")]
    pub fn swap_type(&self) -> String {
        self.inner.swap_type().to_string()
    }

    /// The stored status, as the last pass left it: the variant under
    /// `status`, its fields beside it.
    pub async fn status(&self) -> Result<Ts<Status>, DriverError> {
        typed(&self.inner.status().await?)
    }

    /// `Completed` or `Canceled`: the deal is settled. A swap-in's `funds`
    /// may still be moving.
    #[wasm_bindgen(js_name = isTerminal)]
    pub async fn is_terminal(&self) -> Result<bool, DriverError> {
        Ok(self.inner.status().await?.is_terminal())
    }

    /// The stored record, in the form a `SwapStore` keeps.
    pub async fn record(&self) -> Result<Ts<SwapRecord>, DriverError> {
        typed(&self.inner.record().await?)
    }

    /// The error of this swap's last failing pass under `run`, `undefined`
    /// after a working one.
    #[wasm_bindgen(getter, unchecked_return_type = "DriverError | undefined")]
    pub fn error(&self) -> JsValue {
        self.inner
            .error()
            .map_or(JsValue::UNDEFINED, |e| DriverError::from(&e).into())
    }

    /// The error of the last pass that could not read this swap at the
    /// server, which leaves the record's `serverStatus` as an earlier read
    /// left it; `undefined` once a read works or the swap has ended.
    #[wasm_bindgen(
        getter,
        js_name = serverError,
        unchecked_return_type = "DriverError | undefined"
    )]
    pub fn server_error(&self) -> JsValue {
        self.inner
            .server_error()
            .map_or(JsValue::UNDEFINED, |e| DriverError::from(&e).into())
    }

    /// SwapIn: the deposit address; the record's `sendAmount` goes here.
    pub async fn address(&self) -> Result<String, DriverError> {
        Ok(self.inner.address().await?)
    }

    /// SwapOut: the hold invoice to pay; the record's `sendAmount` is its
    /// amount.
    #[wasm_bindgen(js_name = claimInvoice)]
    pub async fn claim_invoice(&self) -> Result<String, DriverError> {
        Ok(self.inner.claim_invoice().await?)
    }

    /// One pass, now. Resolves to the status it left.
    pub async fn step(&self) -> Result<Ts<Status>, DriverError> {
        typed(&self.inner.step().await?)
    }

    /// Waits for a signal, though at least 5 s, or the poll interval, whichever
    /// comes first, then makes one pass. Resolves to the status it left.
    pub async fn advance(&self) -> Result<Ts<Status>, DriverError> {
        typed(&self.inner.advance().await?)
    }

    /// Asks the server to cancel: `Requested` means the swap is canceled or
    /// closes when the server confirms it, and `TooLate` means the payment
    /// landed first and the swap continues.
    pub async fn cancel(&self) -> Result<Cancellation, DriverError> {
        Ok(self.inner.cancel().await?.into())
    }

    /// SwapIn: what under the script is ours, as the last pass left it.
    pub async fn funds(&self) -> Result<Vec<Ts<Fund>>, DriverError> {
        self.inner.funds().await?.iter().map(typed).collect()
    }

    /// SwapIn: one pass that refunds the `Refundable` funds to
    /// `destination`, in any status. An earlier refund still `Refunding` is
    /// replaced once the fee estimate is above its rate. The txid, or
    /// `undefined` with nothing refundable yet or the earlier refund standing.
    /// `destination` must be an address of the swap's network, confidential
    /// on Liquid, or the refund is refused.
    pub async fn refund(&self, destination: String) -> Result<Option<String>, DriverError> {
        Ok(self.inner.refund(&destination).await?)
    }

    /// SwapOut only. Raises the claim's rate to `feeRate` sat/vB, and the next
    /// pass replaces the claim in the mempool. Resolving means the rate is
    /// kept, not that a node took the replacement. Fails with `WrongSwapType`
    /// on a swap-in, and with `NotBumpable` unless `feeRate` is at least 1
    /// sat/vB on Bitcoin, or 0.8 on Liquid, above the claim's rate and within
    /// `maxFeeRate`.
    pub async fn bump(
        &self,
        #[wasm_bindgen(js_name = feeRate)] fee_rate: f64,
    ) -> Result<(), DriverError> {
        Ok(self.inner.bump(fee_rate).await?)
    }
}

#[wasm_bindgen(typescript_custom_section)]
const UPDATES_ITERABLE: &str = r#"
export interface Updates extends AsyncIterable<SwapHandle> {}
"#;

/// Every swap a pass changed, as `run` and `step` produce them, plus a
/// handle for every failing pass under `run`. Iterate it with `for await`.
#[wasm_bindgen]
pub struct Updates {
    inner: SdkUpdates<SdkWallet>,
}

#[wasm_bindgen]
impl Updates {
    /// The next changed swap, or `undefined` once the driver is stopped and
    /// drained, or gone.
    pub async fn next(&mut self) -> Option<SwapHandle> {
        self.inner.next().await.map(|inner| SwapHandle { inner })
    }
}
