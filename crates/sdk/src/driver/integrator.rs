//! What an integrator implements so the driver attributes swaps to it: a JWT
//! for each swap, and the terms its users get.

use std::time::Duration;

use anyswap_core::{api::SwapClaim, types::Chain};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_with::{DisplayFromStr, serde_as};
use thiserror::Error;

use super::rt::{MaybeSend, MaybeSync, Timeout};

#[derive(Clone, Debug, Error)]
#[error("integrator: {0}")]
pub struct IntegratorError(pub String);

impl Timeout for IntegratorError {
    fn timeout(limit: Duration) -> Self {
        Self(format!("no answer within {limit:?}"))
    }
}

/// The integrator's server, as the driver asks it.
#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
pub trait Integrator: MaybeSend + MaybeSync {
    /// A JWT the integrator's server signs for `swap`, asked right before
    /// each create. A failure, or no answer within the driver's
    /// `server_timeout`, refuses the create.
    async fn jwt(&self, swap: &SwapClaim) -> Result<String, IntegratorError>;

    /// The user's terms for a swap from `source` to `dest`, an end being
    /// Lightning when its chain is `None`. Asked by each quote; a failure, or
    /// no answer within the driver's `server_timeout`, refuses the quote.
    async fn terms(
        &self,
        source: Option<Chain>,
        dest: Option<Chain>,
    ) -> Result<IntegratorTerms, IntegratorError>;
}

/// A user's terms from its integrator, in place of `/v1/info`'s, though a
/// price above the public one is never used. Its fields are snake_case in
/// every SDK, as the integrator's server sends them.
#[serde_as]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
pub struct IntegratorTerms {
    /// The price, in ppm.
    pub service_ppm: u64,
    /// The smallest and largest `receive_amount`, in sats.
    #[serde_as(as = "DisplayFromStr")]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub min_amount: u64,
    #[serde_as(as = "DisplayFromStr")]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub max_amount: u64,
}
