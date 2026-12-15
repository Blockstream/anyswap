//! The driver's knobs as the page gives them: plain objects whose fields each
//! replace one default, durations in seconds, named in camelCase as a
//! JavaScript option is.

use std::time::Duration;

use anyswap_sdk::{
    driver::{ChainConfig as SdkChainConfig, Config as SdkConfig},
    types::Chain,
};
use serde::Deserialize;
use tsify::Tsify;

/// The knobs true of the driver whatever it swaps, for `Driver.withConfig`.
/// Each field left out keeps its default. Times are seconds on the driver's
/// own clock, never one the server reports.
#[derive(Default, Deserialize, Tsify)]
#[serde(default, rename_all = "camelCase")]
pub struct DriverConfig {
    /// The longest wait between passes without a signal. Defaults to 15.
    #[tsify(optional)]
    pub poll_interval: Option<u64>,
    /// How long a call to the server may go unanswered before it fails as
    /// `Transport`, and a call to the integrator before it fails as
    /// `Integrator`. Defaults to 30.
    #[tsify(optional)]
    pub server_timeout: Option<u64>,
    /// The target every fee estimate is read at, in blocks. Defaults to 3.
    #[tsify(optional)]
    pub fee_conf_target: Option<u32>,
    /// How long a chain's fee estimate is reused before it is read again;
    /// zero reads it every pass. Defaults to 30.
    #[tsify(optional)]
    pub fee_rate_cache_ttl: Option<u64>,
    /// From a swap-in's end, how long it keeps getting passes once nothing of
    /// the user's is left to move. Defaults to 3600.
    #[tsify(optional)]
    pub refund_timeout: Option<u64>,
    /// The longest a swap-out's hold invoice may hold the payment, in
    /// Lightning blocks. Defaults to 1008.
    #[tsify(optional)]
    pub max_htlc_hold: Option<u32>,
}

impl From<DriverConfig> for SdkConfig {
    fn from(given: DriverConfig) -> Self {
        let mut config = SdkConfig::default();
        if let Some(secs) = given.poll_interval {
            config.poll_interval = Duration::from_secs(secs);
        }
        if let Some(secs) = given.server_timeout {
            config.server_timeout = Duration::from_secs(secs);
        }
        if let Some(blocks) = given.fee_conf_target {
            config.fee_conf_target = blocks;
        }
        if let Some(secs) = given.fee_rate_cache_ttl {
            config.fee_rate_cache_ttl = Duration::from_secs(secs);
        }
        if let Some(secs) = given.refund_timeout {
            config.refund_timeout = Duration::from_secs(secs);
        }
        if let Some(blocks) = given.max_htlc_hold {
            config.max_htlc_hold = blocks;
        }
        config
    }
}

/// The knobs that mean something per chain, for `Driver.withChain`. Each
/// field left out keeps the chain's default. Depths are in blocks, counted
/// from a confirmation, since a timelock on an unconfirmed output has not
/// started.
#[derive(Default, Deserialize, Tsify)]
#[serde(default, rename_all = "camelCase")]
pub struct ChainConfig {
    /// The depth that releases a swap-out's preimage, and that a spend
    /// reaches before it closes a swap, at least 1. Defaults to 3 on Bitcoin,
    /// 2 on Liquid.
    #[tsify(optional)]
    pub min_confs: Option<u32>,
    /// How much CSV must remain when a swap-out's preimage goes out. Once less
    /// is left, the claim pays the estimate where it is above the quoted rate.
    /// Defaults to 252 on Bitcoin, 2520 on Liquid.
    #[tsify(optional)]
    pub claim_margin: Option<u32>,
    /// The longest CSV accepted on a swap-in deposit. Defaults to 1008 on
    /// Bitcoin, 10080 on Liquid.
    #[tsify(optional)]
    pub max_refund_csv: Option<u32>,
    /// The rate no spend goes above, in sat/vB, finite and positive. A
    /// swap-out holds its preimage while the estimate is above it. Defaults to
    /// 100 on Bitcoin, 1 on Liquid.
    #[tsify(optional)]
    pub max_fee_rate: Option<f64>,
    /// Expected block interval in seconds, to compare a block deadline with a
    /// wall-clock one. Defaults to 600 on Bitcoin, 60 on Liquid.
    #[tsify(optional)]
    pub block_time: Option<u64>,
    /// From creation, the most a swap with nothing on chain is given, in
    /// seconds. A swap-in asks the server to cancel at it, or at its claim
    /// invoice's expiry if sooner, and is refused unless the server waits
    /// this long and `minConfs + 1` blocks more and its claim invoice
    /// outlasts those blocks. A swap-out is refused when its hold invoice
    /// outlasts it. Defaults to 1200 on Bitcoin, 900 on Liquid.
    #[tsify(optional)]
    pub funding_timeout: Option<u64>,
}

impl ChainConfig {
    /// `chain`'s defaults with the fields given replacing theirs.
    pub(crate) fn over(self, chain: Chain) -> SdkChainConfig {
        let mut config = match chain {
            Chain::Bitcoin => SdkChainConfig::bitcoin(),
            Chain::Liquid => SdkChainConfig::liquid(),
        };
        if let Some(blocks) = self.min_confs {
            config.min_confs = blocks;
        }
        if let Some(blocks) = self.claim_margin {
            config.claim_margin = blocks;
        }
        if let Some(blocks) = self.max_refund_csv {
            config.max_refund_csv = blocks;
        }
        if let Some(rate) = self.max_fee_rate {
            config.max_fee_rate = rate;
        }
        if let Some(secs) = self.block_time {
            config.block_time = secs;
        }
        if let Some(secs) = self.funding_timeout {
            config.funding_timeout = Duration::from_secs(secs);
        }
        config
    }
}
