//! A driver that runs a swap to completion against the chain, taking from the
//! server only what the chain can verify: its cancel report, its preimage and
//! its key. The loop is in `tick.rs`, what a pass reads in `observe.rs`, what
//! it decides in `decide/`, what fixes a swap's terms in `accept.rs`, what
//! survives a crash in `record.rs`, the knobs in `config.rs`, and what an
//! integrator implements for the chain in `chain.rs` and for the server in
//! `server.rs`.

mod accept;
mod chain;
mod clock;
mod config;
mod decide;
mod error;
mod integrator;
mod observe;
mod record;
mod rt;
mod server;
mod tick;

use std::{
    collections::HashMap,
    future::Future,
    sync::{Arc, Mutex, OnceLock, Weak},
    time::Duration,
};

use anyswap_core::{
    PROTOCOL_VERSION,
    api::{CancelRequest, CreateSwapRequest},
    fee, invoice,
    types::{Chain, NATIVE_ASSET, SwapNetwork, SwapType},
    utils::validate_user_address,
};
use async_trait::async_trait;
use tokio::sync::{
    Notify,
    broadcast::{self, error::RecvError},
    watch,
};
use uuid::Uuid;

pub use self::{
    accept::{Quote, RestoreReport, TargetAmount, check_invoice, quote},
    chain::{ChainClient, ChainError, History, HistoryTx},
    clock::{Clock, SystemClock},
    config::{ChainConfig, Config},
    decide::{Action, Decision, Message, Path, Spend, decide, funds},
    error::{DriverError, DriverErrorCode, Refusal},
    integrator::{Integrator, IntegratorError, IntegratorTerms},
    observe::{Observed, Output, Report, Server, Spender},
    record::{
        CancelReason, Endpoint, Fund, FundState, Height, MemoryStore, Sent, ServerCancel,
        ServerStatus, Status, StoreError, SwapRecord, SwapStore, Timestamp,
    },
    rt::{MaybeSend, MaybeSync, spawn},
    server::{ServerClient, Signals},
};
use self::{decide::replacement_rate, observe::Tips};
use crate::{
    context::SwapContext,
    swap_script::Side,
    utxo,
    wallet::{SwapWallet, SwapWalletExt},
};

pub(crate) fn wallet_error(e: impl std::fmt::Display) -> DriverError {
    DriverError::Wallet(e.to_string())
}

#[derive(Clone)]
pub(crate) struct Registered {
    client: Arc<dyn ChainClient>,
    config: ChainConfig,
    /// The last fee rate and when it was read, shared by every clone.
    rate: Arc<Mutex<Option<(f64, Timestamp)>>>,
    /// The rate a failed read takes instead of failing.
    fallback_rate: Option<f64>,
}

impl Registered {
    /// The chain's estimate at `target` as of `now`, read again once `ttl`
    /// has passed since the last read. A failed read gives `fallback_rate`,
    /// kept as an estimate is, and without one fails and is not kept.
    async fn fee_rate(
        &self,
        target: u32,
        ttl: Duration,
        now: Timestamp,
    ) -> Result<f64, ChainError> {
        let cached = *self.rate.lock().unwrap();
        if let Some((rate, _)) = cached.filter(|(_, at)| now < at + ttl.as_secs()) {
            return Ok(rate);
        }
        let rate = match self.client.fee_rate(target).await {
            Ok(rate) => rate,
            Err(e) => self.fallback_rate.ok_or(e)?,
        };
        *self.rate.lock().unwrap() = Some((rate, now));
        Ok(rate)
    }
}

/// The store, with the quiet swaps this process leaves out of the sweep. A
/// save takes its swap up again, and parking happens under the swap's lock,
/// so a parked swap is one nothing in this process changed since it was
/// found quiet.
struct Store {
    inner: Arc<dyn SwapStore>,
    parked: Mutex<HashMap<Uuid, Parked>>,
}

impl Store {
    async fn save(&self, record: &SwapRecord) -> Result<(), StoreError> {
        self.parked.lock().unwrap().remove(&record.swap_id);
        self.inner.save(record).await
    }

    async fn load(&self, swap_id: &Uuid) -> Result<Option<SwapRecord>, StoreError> {
        self.inner.load(swap_id).await
    }

    async fn list(&self) -> Result<Vec<Uuid>, StoreError> {
        self.inner.list().await
    }

    fn parked(&self, swap_id: Uuid) -> Option<Parked> {
        self.parked.lock().unwrap().get(&swap_id).copied()
    }

    fn park(&self, swap_id: Uuid, parked: Parked) {
        self.parked.lock().unwrap().insert(swap_id, parked);
    }
}

/// Why a quiet swap sits out the sweep.
#[derive(Clone, Copy)]
enum Parked {
    /// Nothing a pass could move.
    Done,
    /// SwapIn: its largest `Dust` fund, taken up again once the rate makes it
    /// worth its refund.
    Dust { chain: Chain, largest: u64 },
}

pub(crate) struct Core<W: SwapWallet> {
    ctx: SwapContext<W>,
    client: Arc<dyn ServerClient>,
    store: Store,
    locks: Mutex<HashMap<Uuid, Arc<tokio::sync::Mutex<()>>>>,
    errors: Mutex<HashMap<Uuid, DriverError>>,
    server_errors: Mutex<HashMap<Uuid, DriverError>>,
    signals: broadcast::Sender<Uuid>,
    /// Wakes `run` for a swap created or restored here, without the gap a
    /// signal waits out.
    wake: Notify,
    updates: broadcast::Sender<Handle<W>>,
    /// The push channel, until the listener takes it.
    source: Mutex<Option<Box<dyn Signals>>>,
    listener: OnceLock<()>,
    /// Where `run` is; `stop` and the loop move it.
    state: watch::Sender<RunState>,
}

/// A swap's lock, held from load to save. The store-wide lock is let go
/// before the one in this process.
struct SwapLock {
    _shared: rt::Exclusive,
    _local: tokio::sync::OwnedMutexGuard<()>,
}

/// Where `run` is: never started, looping, told to stop and finishing its
/// pass, or exited. Stopped is final.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum RunState {
    Idle,
    Running,
    Stopping,
    Stopped,
}

/// Resolves once the driver is `Stopped`, or gone.
async fn stopped(state: &mut watch::Receiver<RunState>) {
    let _ = state.wait_for(|state| *state == RunState::Stopped).await;
}

/// Drives every swap in its store. Cheap to clone; every clone shares the
/// store, the server client, the loop's channels and its run state.
pub struct Driver<W: SwapWallet> {
    core: Arc<Core<W>>,
    chains: HashMap<Chain, Registered>,
    config: Config,
    destinations: Option<Arc<dyn Destinations>>,
    clock: Arc<dyn Clock>,
    /// The integrator's ID and its server.
    integrator: Option<(String, Arc<dyn Integrator>)>,
}

/// Where funds land when a swap is created without an address.
#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
pub trait Destinations: MaybeSend + MaybeSync {
    /// The address a SwapOut on `chain` claims to; asked at creation.
    async fn claim_address(&self, chain: Chain) -> Result<String, String>;
    /// The address a SwapIn on `chain` refunds to; asked once it has
    /// something spendable under the script, and kept as its refund address
    /// once a refund to it is out. An address of another network, or on
    /// Liquid one that is not confidential, fails the refund, and the next
    /// pass asks again.
    async fn refund_address(&self, chain: Chain) -> Result<String, String>;
}

impl<W: SwapWallet> Clone for Driver<W> {
    fn clone(&self) -> Self {
        Self {
            core: self.core.clone(),
            chains: self.chains.clone(),
            config: self.config.clone(),
            destinations: self.destinations.clone(),
            clock: self.clock.clone(),
            integrator: self.integrator.clone(),
        }
    }
}

impl<W: SwapWallet + MaybeSend + MaybeSync + 'static> Driver<W> {
    pub fn new(
        ctx: SwapContext<W>,
        client: impl ServerClient + 'static,
        store: impl SwapStore + 'static,
    ) -> Self {
        Self {
            core: Arc::new(Core {
                ctx,
                client: Arc::new(client),
                store: Store {
                    inner: Arc::new(store),
                    parked: Mutex::default(),
                },
                locks: Mutex::default(),
                errors: Mutex::default(),
                server_errors: Mutex::default(),
                signals: broadcast::channel(64).0,
                wake: Notify::new(),
                updates: broadcast::channel(256).0,
                source: Mutex::new(None),
                listener: OnceLock::new(),
                state: watch::channel(RunState::Idle).0,
            }),
            chains: HashMap::new(),
            config: Config::default(),
            destinations: None,
            clock: Arc::new(SystemClock),
            integrator: None,
        }
    }

    /// Registers a chain with its policy; a chain without one cannot be swapped on.
    pub fn with_chain(
        mut self,
        chain: Chain,
        client: impl ChainClient + 'static,
        config: ChainConfig,
    ) -> Result<Self, DriverError> {
        if config.min_confs == 0 {
            return Err(DriverError::InvalidChainConfig(
                chain,
                "min_confs must be at least 1",
            ));
        }
        if !(config.max_fee_rate.is_finite() && config.max_fee_rate > 0.0) {
            return Err(DriverError::InvalidChainConfig(
                chain,
                "max_fee_rate must be finite and positive",
            ));
        }
        // Regtest has no fee estimates, and no fee market for them to miss, so
        // a failed read there takes the chain's relay minimum.
        let fallback_rate =
            (self.core.ctx.network() == SwapNetwork::Regtest).then(|| fee::min_fee_rate(chain));
        self.chains.insert(
            chain,
            Registered {
                client: Arc::new(client),
                config,
                rate: Arc::default(),
                fallback_rate,
            },
        );
        Ok(self)
    }

    pub fn with_config(mut self, config: Config) -> Self {
        self.config = config;
        self
    }

    pub fn with_destinations(mut self, destinations: impl Destinations + 'static) -> Self {
        self.destinations = Some(Arc::new(destinations));
        self
    }

    /// Attributes every swap this driver creates to the integrator
    /// `integrator_id`, with a JWT `integrator` gets for each, and quotes on
    /// the terms it gives.
    pub fn with_integrator(
        mut self,
        integrator_id: impl Into<String>,
        integrator: impl Integrator + 'static,
    ) -> Self {
        self.integrator = Some((integrator_id.into(), Arc::new(integrator)));
        self
    }

    /// Counts every wall-clock deadline on `clock` instead of the system's,
    /// such as a test's clock that it moves itself.
    pub fn with_clock(mut self, clock: impl Clock + 'static) -> Self {
        self.clock = Arc::new(clock);
        self
    }

    /// Takes a push channel to pace the loops by; without one they pace on
    /// `poll_interval` alone. `HttpClient::signals` is the server's WebSocket.
    pub fn with_signals(self, signals: impl Signals + 'static) -> Self {
        *self.core.source.lock().unwrap() = Some(Box::new(signals));
        self
    }

    /// Wakes any loop waiting on `swap_id`, as a signal from the channel
    /// would. For a push source the driver cannot pump itself, a webhook
    /// receiver or a browser's socket.
    pub fn signal(&self, swap_id: Uuid) {
        let _ = self.core.signals.send(swap_id);
    }

    /// The [`quote`] of the server's `/v1/info` read now, refused as
    /// [`swap_in`](Self::swap_in) and [`swap_out`](Self::swap_out) would refuse
    /// it. A SwapOut's claim fee rate is the chain's estimate at
    /// `fee_conf_target`, at most its `max_fee_rate`, so quoting one fails
    /// while the chain backend is unreachable.
    pub async fn quote(
        &self,
        source: Option<Chain>,
        dest: Option<Chain>,
        target: TargetAmount,
    ) -> Result<Quote, DriverError> {
        for chain in [source, dest].into_iter().flatten() {
            self.chain(chain)?;
        }
        let claim_fee_rate = match (source, dest) {
            (None, Some(chain)) => {
                let registered = self.chain(chain)?;
                let rate = registered
                    .fee_rate(
                        self.config.fee_conf_target,
                        self.config.fee_rate_cache_ttl,
                        self.clock.now(),
                    )
                    .await?;
                if !accept::is_fee_rate(rate) {
                    return Err(ChainError(format!("fee estimate {rate} is not a fee rate")).into());
                }
                Some(rate.min(registered.config.max_fee_rate))
            }
            _ => None,
        };
        let info = rt::bounded(self.config.server_timeout, self.core.client.get_info()).await?;
        let terms = match &self.integrator {
            Some((_, integrator)) => {
                Some(rt::bounded(self.config.server_timeout, integrator.terms(source, dest)).await?)
            }
            None => None,
        };
        let quote = accept::quote(&info, source, dest, target, claim_fee_rate, terms)?;
        let swap_type = match quote.source_chain {
            Some(_) => SwapType::SwapIn,
            None => SwapType::SwapOut,
        };
        self.check_quote(&quote, swap_type)?;
        Ok(quote)
    }

    /// Creates a SwapIn against `quote` with the invoice minted for its
    /// `receive_amount`. The handle carries where and how much to deposit.
    /// A `refund_address` is signed with the request and paid by any refund;
    /// without one the destinations hook is asked when there is something to
    /// take, or `refund` is called with one. Refused unless the server waits
    /// out the chain's `funding_timeout` and `min_confs + 1` blocks more, and
    /// the invoice passes [`check_invoice`] with the chain's config.
    pub async fn swap_in(
        &self,
        quote: Quote,
        claim_invoice: String,
        refund_address: Option<String>,
    ) -> Result<Handle<W>, DriverError> {
        let chain = self.check_quote(&quote, SwapType::SwapIn)?;
        let chain_config = &self.chain(chain)?.config;
        let refused =
            accept::check_invoice_at(&quote, &claim_invoice, chain_config, self.clock.now());
        if let Some(refusal) = refused.into_iter().next() {
            return Err(refusal);
        }
        let funding_timeout = chain_config.funding_timeout.as_secs();
        let confirm = (u64::from(chain_config.min_confs) + 1) * chain_config.block_time;
        if let Some(await_opening_tx) = quote
            .await_opening_tx
            .filter(|&wait| wait < funding_timeout + confirm)
        {
            return Err(Refusal::FundingTimeout {
                funding_timeout,
                confirm,
                await_opening_tx,
            }
            .into());
        }
        if let Some(refund_address) = &refund_address {
            validate_user_address(
                "user_refund_address",
                chain,
                refund_address,
                self.core.ctx.network(),
            )
            .map_err(|e| Refusal::Address(e.to_string()))?;
        }
        let wallet = self.core.ctx.wallet();
        let swap_id = Uuid::new_v4();
        let liquid = chain == Chain::Liquid;
        let user_id = wallet.user_id().map_err(wallet_error)?;
        let jwt = self.integrator_jwt(&quote, swap_id, &user_id).await?;
        let req = CreateSwapRequest {
            protocol_version: PROTOCOL_VERSION.into(),
            swap_id,
            user_id,
            source_chain: quote.source_chain,
            source_asset_id: quote.source_asset_id,
            dest_chain: quote.dest_chain,
            dest_asset_id: quote.dest_asset_id,
            receive_amount: quote.receive_amount,
            send_amount: quote.send_amount,
            quote_id: Some(quote.quote_id),
            claim_invoice: Some(claim_invoice),
            source_refund_pubkey: Some(
                wallet
                    .source_refund_pubkey(&swap_id)
                    .map_err(wallet_error)?
                    .to_string(),
            ),
            source_blinding_pubkey: liquid
                .then(|| {
                    wallet
                        .source_blinding_pubkey(&swap_id)
                        .map(|k| k.to_string())
                })
                .transpose()
                .map_err(wallet_error)?,
            dest_claim_pubkey: None,
            dest_blinding_pubkey: None,
            user_claim_address: None,
            user_refund_address: refund_address,
            payment_hash: None,
            integrator_id: self
                .integrator
                .as_ref()
                .map(|(integrator_id, _)| integrator_id.clone()),
            claim_fee_rate: None,
        };
        let started_at = self.clock.now();
        let limit = self.config.server_timeout;
        rt::bounded(limit, self.core.client.create_swap(&req, jwt.as_deref())).await?;
        let record = self.adopt(&req, started_at).await?;
        Handle::new(self.clone(), &record)
    }

    /// Creates a SwapOut against `quote` paying `claim_address`, or the
    /// destinations hook's address without one. The handle carries the hold
    /// invoice to pay. The claim pays the quote's `claim_fee_rate`, at most the
    /// chain's `max_fee_rate`, and a quote without a valid one fails with
    /// `InvalidQuote`. Refused, and canceled at the server, when the hold
    /// invoice outlasts the chain's `funding_timeout`.
    pub async fn swap_out(
        &self,
        quote: Quote,
        claim_address: Option<String>,
    ) -> Result<Handle<W>, DriverError> {
        let chain = self.check_quote(&quote, SwapType::SwapOut)?;
        let claim_fee_rate = quote
            .claim_fee_rate
            .filter(|rate| accept::is_fee_rate(*rate))
            .ok_or(DriverError::InvalidQuote("no claim fee rate"))?
            .min(self.chain(chain)?.config.max_fee_rate);
        let claim_address = match (claim_address, &self.destinations) {
            (Some(address), _) => address,
            (None, Some(destinations)) => destinations
                .claim_address(chain)
                .await
                .map_err(DriverError::Destination)?,
            (None, None) => return Err(Refusal::Address("none given".into()).into()),
        };
        validate_user_address(
            "user_claim_address",
            chain,
            &claim_address,
            self.core.ctx.network(),
        )
        .map_err(|e| Refusal::Address(e.to_string()))?;
        let wallet = self.core.ctx.wallet();
        let swap_id = Uuid::new_v4();
        let liquid = chain == Chain::Liquid;
        let user_id = wallet.user_id().map_err(wallet_error)?;
        let jwt = self.integrator_jwt(&quote, swap_id, &user_id).await?;
        let req = CreateSwapRequest {
            protocol_version: PROTOCOL_VERSION.into(),
            swap_id,
            user_id,
            source_chain: quote.source_chain,
            source_asset_id: quote.source_asset_id,
            dest_chain: quote.dest_chain,
            dest_asset_id: quote.dest_asset_id,
            receive_amount: quote.receive_amount,
            send_amount: quote.send_amount,
            quote_id: Some(quote.quote_id),
            claim_invoice: None,
            source_refund_pubkey: None,
            source_blinding_pubkey: None,
            dest_claim_pubkey: Some(
                wallet
                    .dest_claim_pubkey(&swap_id)
                    .map_err(wallet_error)?
                    .to_string(),
            ),
            dest_blinding_pubkey: liquid
                .then(|| wallet.dest_blinding_pubkey(&swap_id).map(|k| k.to_string()))
                .transpose()
                .map_err(wallet_error)?,
            user_claim_address: Some(claim_address),
            user_refund_address: None,
            payment_hash: Some(hex::encode(
                wallet.payment_hash(&swap_id).map_err(wallet_error)?,
            )),
            integrator_id: self
                .integrator
                .as_ref()
                .map(|(integrator_id, _)| integrator_id.clone()),
            claim_fee_rate: Some(claim_fee_rate),
        };
        let started_at = self.clock.now();
        let limit = self.config.server_timeout;
        rt::bounded(limit, self.core.client.create_swap(&req, jwt.as_deref())).await?;
        let record = self.adopt(&req, started_at).await?;
        Handle::new(self.clone(), &record)
    }

    /// The stored swap, as a fresh handle.
    pub async fn get(&self, swap_id: Uuid) -> Result<Option<Handle<W>>, DriverError> {
        self.core
            .store
            .load(&swap_id)
            .await?
            .map(|record| Handle::new(self.clone(), &record))
            .transpose()
    }

    /// Drives every swap in the store that is not quiet until `stop`. Spawn
    /// it. Every pass lists the store, so a swap created, restored or
    /// cancelled is driven from the next pass on, and creating one wakes the
    /// loop. A swap found quiet is not read again until this driver saves it
    /// or the rate makes a `Dust` fund of it worth its refund. A second call
    /// while the loop runs, or any call after `stop`, returns at once.
    pub fn run(&self) -> impl Future<Output = ()> + MaybeSend + 'static {
        let driver = self.clone();
        async move {
            let started = driver.core.state.send_if_modified(|state| match state {
                RunState::Idle => {
                    *state = RunState::Running;
                    true
                }
                _ => false,
            });
            if !started {
                return;
            }
            driver.ensure_listener();
            let mut signals = driver.core.signals.subscribe();
            let mut state = driver.core.state.subscribe();
            while *state.borrow() == RunState::Running {
                driver.sweep().await;
                tokio::select! {
                    _ = rt::sleep(driver.config.poll_interval) => {}
                    _ = signaled(&mut signals, None) => {}
                    _ = driver.core.wake.notified() => {}
                    _ = state.changed() => {}
                }
            }
            driver.core.state.send_replace(RunState::Stopped);
        }
    }

    /// Ends `run` after the pass in flight, if any; a loop never started is
    /// stopped outright. Final: a stopped driver does not run again, and its
    /// `Updates` end once drained. Handles still `step` and `advance`.
    pub fn stop(&self) {
        self.core.state.send_if_modified(|state| match state {
            RunState::Idle => {
                *state = RunState::Stopped;
                true
            }
            RunState::Running => {
                *state = RunState::Stopping;
                true
            }
            RunState::Stopping | RunState::Stopped => false,
        });
    }

    /// Resolves once `run` has exited and no pass is in flight, so the
    /// store is no longer written to.
    pub async fn wait_stopped(&self) {
        stopped(&mut self.core.state.subscribe()).await;
    }

    /// Where `run` is now.
    pub fn state(&self) -> RunState {
        *self.core.state.borrow()
    }

    /// Every swap a pass saw change, on chain or at the server, from `run`
    /// and from `step`.
    pub fn subscribe(&self) -> Updates<W> {
        Updates {
            updates: self.core.updates.subscribe(),
            state: self.core.state.subscribe(),
        }
    }

    async fn sweep(&self) {
        let Ok(ids) = self.core.store.list().await else {
            return;
        };
        let now = self.clock.now();
        let mut tips = Tips::new();
        for id in ids {
            if *self.core.state.borrow() != RunState::Running {
                return;
            }
            match self.core.store.parked(id) {
                Some(Parked::Done) => continue,
                Some(Parked::Dust { chain, largest }) if !self.dust_pays(chain, largest).await => {
                    continue;
                }
                _ => {}
            }
            let _guard = self.lock(id).await;
            let Ok(Some(mut record)) = self.core.store.load(&id).await else {
                continue;
            };
            if let Some(parked) = self.parking(&record, now).await {
                self.core.store.park(id, parked);
                continue;
            }
            if let Err(error) = self.tick(&mut record, &mut tips).await {
                self.core.errors.lock().unwrap().insert(id, error);
                self.emit(&record);
            }
        }
    }

    /// Why a quiet swap can sit out the sweep, or `None` while a pass could
    /// move it.
    async fn parking(&self, record: &SwapRecord, now: Timestamp) -> Option<Parked> {
        let window = self.config.refund_timeout.as_secs();
        if !record.is_quiet(now, window, self.destinations.is_some()) {
            return None;
        }
        let largest = record
            .funds
            .iter()
            .filter(|fund| fund.state == FundState::Dust)
            .map(|fund| fund.amount)
            .max();
        let Some((largest, chain)) = largest.zip(record.source.chain) else {
            return Some(Parked::Done);
        };
        if self.dust_pays(chain, largest).await {
            return None;
        }
        Some(Parked::Dust { chain, largest })
    }

    /// SwapIn: whether a `Dust` fund of `largest` sats on `chain` is worth its
    /// refund at the chain's cached rate, so a tick of the quiet swap would
    /// refund it, or with no destination show it `Refundable`.
    async fn dust_pays(&self, chain: Chain, largest: u64) -> bool {
        let Some(registered) = self.chains.get(&chain) else {
            return false;
        };
        let config = &self.config;
        let now = self.clock.now();
        match registered
            .fee_rate(config.fee_conf_target, config.fee_rate_cache_ttl, now)
            .await
        {
            Ok(rate) => utxo::refund_threshold(chain, rate.min(registered.config.max_fee_rate))
                .is_some_and(|threshold| largest > threshold),
            Err(_) => false,
        }
    }

    async fn adopt(
        &self,
        req: &CreateSwapRequest,
        started_at: Timestamp,
    ) -> Result<SwapRecord, DriverError> {
        let limit = self.config.server_timeout;
        let state = rt::bounded(limit, self.core.client.get_swap(req.swap_id)).await?;
        match self.accept(req, started_at, state).and_then(|record| {
            self.check_hold_invoice(&record, started_at)
                .map(|()| record)
        }) {
            Ok(record) => {
                self.core.store.save(&record).await?;
                self.core.wake.notify_one();
                Ok(record)
            }
            Err(error) => {
                let cancel = CancelRequest {
                    cancel_message: error.to_string(),
                };
                let _ = rt::bounded(limit, self.core.client.cancel(req.swap_id, &cancel)).await;
                Err(error)
            }
        }
    }

    /// A new SwapOut's hold invoice expires within its chain's
    /// `funding_timeout`, so the server stops waiting for the payment no later
    /// than the driver would. A restore never asks, since the user may have
    /// paid already.
    fn check_hold_invoice(
        &self,
        record: &SwapRecord,
        started_at: Timestamp,
    ) -> Result<(), DriverError> {
        let (Some(hold_invoice), Some(chain)) =
            (record.source.invoice.as_deref(), record.dest.chain)
        else {
            return Ok(());
        };
        let funding_timeout = self.chain(chain)?.config.funding_timeout.as_secs();
        let left = invoice::expiry_at(hold_invoice)
            .map_err(|e| Refusal::Invoice(e.to_string()))?
            .saturating_sub(started_at);
        if left > funding_timeout {
            return Err(Refusal::Invoice(format!(
                "expires in {left} s, after funding timeout {funding_timeout} s"
            ))
            .into());
        }
        Ok(())
    }

    /// The quote's on-chain end, once the quote is for `swap_type`, on the
    /// wallet's network, and for a chain with a client and the asset we trade
    /// on it.
    fn check_quote(&self, quote: &Quote, swap_type: SwapType) -> Result<Chain, DriverError> {
        let (chain, asset) = match (swap_type, quote.source_chain, quote.dest_chain) {
            (SwapType::SwapIn, Some(chain), None) => (chain, &quote.source_asset_id),
            (SwapType::SwapOut, None, Some(chain)) => (chain, &quote.dest_asset_id),
            _ => return Err(DriverError::WrongSwapType),
        };
        let network = self.core.ctx.network();
        if quote.network != network {
            return Err(Refusal::Network {
                expected: network,
                found: quote.network,
            }
            .into());
        }
        self.chain(chain)?;
        let ours = match chain {
            Chain::Bitcoin => NATIVE_ASSET.to_string(),
            Chain::Liquid => {
                let liquid = self.core.ctx.liquid().ok_or(Refusal::LiquidNotConfigured)?;
                liquid.policy_asset.to_string()
            }
        };
        if asset.as_deref() != Some(ours.as_str()) {
            return Err(Refusal::Asset(asset.clone().unwrap_or_default()).into());
        }
        Ok(chain)
    }

    /// The integrator's JWT for the swap `quote` creates as `swap_id` for
    /// `user_id`, or none without an integrator.
    async fn integrator_jwt(
        &self,
        quote: &Quote,
        swap_id: Uuid,
        user_id: &str,
    ) -> Result<Option<String>, DriverError> {
        let Some((_, integrator)) = &self.integrator else {
            return Ok(None);
        };
        let claim = quote.claim(swap_id, user_id.to_owned());
        let jwt = rt::bounded(self.config.server_timeout, integrator.jwt(&claim)).await?;
        Ok(Some(jwt))
    }

    fn chain(&self, chain: Chain) -> Result<&Registered, DriverError> {
        self.chains
            .get(&chain)
            .ok_or(DriverError::ChainNotConfigured(chain))
    }

    /// The swap's lock in this process, then across the store's other users.
    async fn lock(&self, swap_id: Uuid) -> SwapLock {
        let lock = self
            .core
            .locks
            .lock()
            .unwrap()
            .entry(swap_id)
            .or_default()
            .clone();
        let local = lock.lock_owned().await;
        SwapLock {
            _shared: rt::exclusive(&format!("anyswap-swap-{swap_id}")).await,
            _local: local,
        }
    }

    /// The stored record, or `Unknown`.
    async fn load(&self, swap_id: Uuid) -> Result<SwapRecord, DriverError> {
        self.core
            .store
            .load(&swap_id)
            .await?
            .ok_or(DriverError::Unknown(swap_id))
    }

    fn emit(&self, record: &SwapRecord) {
        if let Ok(handle) = Handle::new(self.clone(), record) {
            let _ = self.core.updates.send(handle);
        }
    }

    /// Starts pumping the push channel once per driver. Its signals only say
    /// that reading sooner is worthwhile; the loops are paced by them and
    /// never fed by them.
    fn ensure_listener(&self) {
        self.core.listener.get_or_init(|| {
            if let Some(source) = self.core.source.lock().unwrap().take() {
                rt::spawn(listen(
                    Arc::downgrade(&self.core),
                    source,
                    self.config.poll_interval,
                    self.core.state.subscribe(),
                ));
            }
        });
    }

    /// A signal for `swap_id` past `SIGNAL_GAP`, or `poll_interval`, whichever
    /// comes first.
    async fn wait_for(&self, swap_id: Uuid) {
        self.ensure_listener();
        let mut signals = self.core.signals.subscribe();
        tokio::select! {
            _ = rt::sleep(self.config.poll_interval) => {}
            _ = signaled(&mut signals, Some(swap_id)) => {}
        }
    }
}

/// The least time from the start of a wait to a pass a signal brings, so a
/// channel that floods ids costs at most one pass per gap.
const SIGNAL_GAP: Duration = Duration::from_secs(5);

/// The first signal for `swap_id`, or for any swap without one, once
/// `SIGNAL_GAP` has passed. One sent during the gap waits in `signals`.
async fn signaled(signals: &mut broadcast::Receiver<Uuid>, swap_id: Option<Uuid>) {
    rt::sleep(SIGNAL_GAP).await;
    loop {
        match signals.recv().await {
            Ok(id) if swap_id.is_none_or(|swap_id| swap_id == id) => return,
            Err(RecvError::Lagged(_)) if swap_id.is_none() => return,
            Ok(_) | Err(RecvError::Lagged(_)) => continue,
            Err(RecvError::Closed) => return,
        }
    }
}

/// Forwards each id the channel yields to the loops, waiting `retry` while
/// it is down, until the driver is stopped or dropped.
async fn listen<W: SwapWallet + MaybeSend + MaybeSync + 'static>(
    core: Weak<Core<W>>,
    mut source: Box<dyn Signals>,
    retry: Duration,
    mut state: watch::Receiver<RunState>,
) {
    loop {
        let next = tokio::select! {
            next = source.next() => next,
            _ = stopped(&mut state) => return,
        };
        match next {
            Some(id) => {
                let Some(core) = core.upgrade() else {
                    return;
                };
                let _ = core.signals.send(id);
            }
            None => {
                if core.strong_count() == 0 {
                    return;
                }
                tokio::select! {
                    _ = rt::sleep(retry) => {}
                    _ = stopped(&mut state) => return,
                }
            }
        }
    }
}

/// The answer to `cancel`: `Requested` means the swap is canceled or closes
/// when the server confirms it, and `TooLate` means the payment landed first
/// and the swap continues.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum Cancellation {
    Requested,
    TooLate,
}

/// A swap bound to its driver: its id and type, and the calls that act on
/// it. It keeps no copy of the swap, so every read is the store's or the
/// driver's newest.
pub struct Handle<W: SwapWallet> {
    driver: Driver<W>,
    swap_id: Uuid,
    swap_type: SwapType,
}

impl<W: SwapWallet> Clone for Handle<W> {
    fn clone(&self) -> Self {
        Self {
            driver: self.driver.clone(),
            swap_id: self.swap_id,
            swap_type: self.swap_type,
        }
    }
}

impl<W: SwapWallet + MaybeSend + MaybeSync + 'static> Handle<W> {
    fn new(driver: Driver<W>, record: &SwapRecord) -> Result<Self, DriverError> {
        let swap_type = match record.swap_type()? {
            swap_type @ (SwapType::SwapIn | SwapType::SwapOut) => swap_type,
            other => return Err(DriverError::Unsupported(other)),
        };
        Ok(Self {
            driver,
            swap_id: record.swap_id,
            swap_type,
        })
    }

    pub fn swap_id(&self) -> Uuid {
        self.swap_id
    }

    pub fn swap_type(&self) -> SwapType {
        self.swap_type
    }

    /// The stored record, as the last pass left it.
    pub async fn record(&self) -> Result<SwapRecord, DriverError> {
        self.driver.load(self.swap_id).await
    }

    pub async fn status(&self) -> Result<Status, DriverError> {
        Ok(self.record().await?.status)
    }

    /// The error of this swap's last failing tick under `run`, `None` after a
    /// working one.
    pub fn error(&self) -> Option<DriverError> {
        self.driver
            .core
            .errors
            .lock()
            .unwrap()
            .get(&self.swap_id)
            .cloned()
    }

    /// The error of the last pass that could not read this swap at the
    /// server, which leaves `record().server_status` as an earlier read left
    /// it; `None` once a read works or the swap has ended.
    pub fn server_error(&self) -> Option<DriverError> {
        self.driver
            .core
            .server_errors
            .lock()
            .unwrap()
            .get(&self.swap_id)
            .cloned()
    }

    /// SwapIn: the deposit address; `record().send_amount` goes here.
    pub async fn address(&self) -> Result<String, DriverError> {
        self.expect(SwapType::SwapIn)?;
        let record = self.record().await?;
        let terms = record.terms(Side::Source)?;
        let script = self.driver.core.ctx.script(&terms)?;
        Ok(script.address())
    }

    /// SwapOut: the hold invoice to pay; `record().send_amount` is its amount.
    pub async fn claim_invoice(&self) -> Result<String, DriverError> {
        self.expect(SwapType::SwapOut)?;
        let mut record = self.record().await?;
        record
            .source
            .invoice
            .take()
            .ok_or_else(|| record.missing("source invoice"))
    }

    /// One pass, now.
    pub async fn step(&self) -> Result<Status, DriverError> {
        let id = self.swap_id;
        let _guard = self.driver.lock(id).await;
        let mut record = self.driver.load(id).await?;
        self.driver.tick(&mut record, &mut Tips::new()).await?;
        Ok(record.status)
    }

    /// Waits for a server notification, though at least 5 s, or
    /// `poll_interval`, whichever comes first, then makes one pass.
    pub async fn advance(&self) -> Result<Status, DriverError> {
        self.driver.wait_for(self.swap_id).await;
        self.step().await
    }

    pub async fn cancel(&self) -> Result<Cancellation, DriverError> {
        let id = self.swap_id;
        let _guard = self.driver.lock(id).await;
        let mut record = self.driver.load(id).await?;
        if matches!(record.status, Status::Canceled { .. }) {
            return Ok(Cancellation::Requested);
        }
        let open = matches!(
            record.status,
            Status::Restoring | Status::Funding { .. } | Status::Confirming { .. }
        );
        if !open || record.sent.preimage {
            return Ok(Cancellation::TooLate);
        }
        let req = CancelRequest {
            cancel_message: "canceled by the user".into(),
        };
        let limit = self.driver.config.server_timeout;
        match rt::bounded(limit, self.driver.core.client.cancel(id, &req)).await {
            Ok(()) => {
                record.sent.cancel = true;
                self.driver.core.store.save(&record).await?;
                Ok(Cancellation::Requested)
            }
            Err(e) if e.transition_rejected() => Ok(Cancellation::TooLate),
            Err(e) => Err(e.into()),
        }
    }

    /// SwapIn: what under the script is ours, as the last pass left it.
    pub async fn funds(&self) -> Result<Vec<Fund>, DriverError> {
        self.expect(SwapType::SwapIn)?;
        Ok(self.record().await?.funds)
    }

    /// SwapIn: one pass that refunds the `Refundable` funds to
    /// `destination`, returning the refund's txid. An earlier refund still
    /// `Refunding` is replaced once the fee estimate is above its rate. `None`
    /// when nothing is refundable yet or the earlier refund stands.
    /// `destination` must be an address of the swap's network, confidential
    /// on Liquid, or the refund is refused.
    pub async fn refund(&self, destination: &str) -> Result<Option<String>, DriverError> {
        self.expect(SwapType::SwapIn)?;
        let id = self.swap_id;
        let _guard = self.driver.lock(id).await;
        let mut record = self.driver.load(id).await?;
        self.driver.refund(&mut record, destination).await
    }

    /// SwapOut only. Raises our claim's rate to `fee_rate` sat/vB, and the
    /// next pass replaces the claim in the mempool. `Ok` means the rate is
    /// kept, not that a node took the replacement. Fails with `NotBumpable`
    /// unless `fee_rate` is at least [`fee::min_bump_rate`] above our claim's
    /// rate and within `max_fee_rate`.
    pub async fn bump(&self, fee_rate: f64) -> Result<(), DriverError> {
        self.expect(SwapType::SwapOut)?;
        let id = self.swap_id;
        let _guard = self.driver.lock(id).await;
        let mut record = self.driver.load(id).await?;
        let chain = record.dest.chain.ok_or_else(|| record.missing("chain"))?;
        let max_fee_rate = self.driver.chain(chain)?.config.max_fee_rate;
        if !accept::is_fee_rate(fee_rate) {
            return Err(DriverError::NotBumpable("not a fee rate"));
        }
        if fee_rate > max_fee_rate {
            return Err(DriverError::NotBumpable("above max_fee_rate"));
        }
        let Some(planned) = record.claim_fee_rate else {
            return Err(DriverError::NotBumpable("the claim follows the estimate"));
        };
        if fee_rate <= planned {
            return Err(DriverError::NotBumpable(
                "not above the claim's rate already kept",
            ));
        }
        let pending = match record.status {
            Status::Claiming {
                fee_rate: Some(rate),
                ..
            } => Some(rate),
            _ => None,
        };
        if fee_rate < replacement_rate(chain, pending.unwrap_or(planned)) {
            return Err(DriverError::NotBumpable(
                "less than the smallest raise nodes relay above the claim's rate",
            ));
        }
        if record.status.is_terminal() {
            return Err(DriverError::NotBumpable("the swap has ended"));
        }
        record.claim_fee_rate = Some(fee_rate);
        self.driver.core.store.save(&record).await?;
        self.driver.core.wake.notify_one();
        Ok(())
    }

    fn expect(&self, swap_type: SwapType) -> Result<(), DriverError> {
        if self.swap_type == swap_type {
            Ok(())
        } else {
            Err(DriverError::WrongSwapType)
        }
    }
}

/// Every swap a pass saw change, on chain or at the server, as `run` and
/// `step` produce them, plus a handle for every failing tick under `run`.
pub struct Updates<W: SwapWallet> {
    updates: broadcast::Receiver<Handle<W>>,
    state: watch::Receiver<RunState>,
}

impl<W: SwapWallet> Updates<W> {
    /// The next changed swap, or `None` once the driver is stopped and
    /// drained, or gone.
    pub async fn next(&mut self) -> Option<Handle<W>> {
        loop {
            tokio::select! {
                biased;
                swap = self.updates.recv() => match swap {
                    Ok(swap) => return Some(swap),
                    Err(RecvError::Lagged(_)) => continue,
                    Err(RecvError::Closed) => return None,
                },
                _ = stopped(&mut self.state) => return None,
            }
        }
    }
}
