use std::sync::Arc;

use anyswap_sdk::{
    context::SwapContext as SdkSwapContext, types::SwapNetwork, wallet::Wallet as SdkWallet,
};

use crate::{client::AnySwapError, failed, wallet::Wallet};

/// The wallet and chain parameters shared by every swap of one driver. It
/// serves Bitcoin only until `withLiquid`.
#[derive(uniffi::Object)]
pub struct SwapContext {
    inner: SdkSwapContext<SdkWallet>,
}

#[uniffi::export]
impl SwapContext {
    #[uniffi::constructor]
    pub fn new(wallet: Arc<Wallet>) -> Arc<Self> {
        Arc::new(Self {
            inner: SdkSwapContext::new(wallet.inner().clone()),
        })
    }

    /// A context serving Liquid too, with the network's genesis block hash and
    /// policy asset, both hex. Read them from your own chain source, never
    /// from the swap server: a wrong genesis hash or policy asset gives
    /// transactions that never confirm. This one stays as it is.
    pub fn with_liquid(
        &self,
        genesis_hash: &str,
        policy_asset: &str,
    ) -> Result<Arc<Self>, Arc<AnySwapError>> {
        Ok(Arc::new(Self {
            inner: self
                .inner
                .clone()
                .with_liquid(genesis_hash, policy_asset)
                .map_err(failed)?,
        }))
    }

    pub fn network(&self) -> SwapNetwork {
        self.inner.network()
    }
}

impl SwapContext {
    pub(crate) fn inner(&self) -> &SdkSwapContext<SdkWallet> {
        &self.inner
    }
}
