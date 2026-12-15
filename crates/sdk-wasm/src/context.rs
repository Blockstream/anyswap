use anyswap_sdk::{context::SwapContext as SdkSwapContext, wallet::Wallet as SdkWallet};
use wasm_bindgen::prelude::*;

use crate::{to_js, wallet::Wallet};

/// The wallet and chain parameters shared by every swap of one driver. It
/// serves Bitcoin only until `withLiquid`.
#[wasm_bindgen]
pub struct SwapContext {
    inner: SdkSwapContext<SdkWallet>,
}

#[wasm_bindgen]
impl SwapContext {
    #[wasm_bindgen(constructor)]
    pub fn new(wallet: &Wallet) -> SwapContext {
        SwapContext {
            inner: SdkSwapContext::new(wallet.inner().clone()),
        }
    }

    /// Takes the context over and returns it serving Liquid too, with the
    /// network's genesis block hash and policy asset, both hex. Read them from
    /// your own chain source, never from the swap server: a wrong genesis hash
    /// or policy asset gives transactions that never confirm.
    #[wasm_bindgen(js_name = withLiquid)]
    pub fn with_liquid(
        self,
        #[wasm_bindgen(js_name = genesisHash)] genesis_hash: &str,
        #[wasm_bindgen(js_name = policyAsset)] policy_asset: &str,
    ) -> Result<SwapContext, JsError> {
        Ok(SwapContext {
            inner: self
                .inner
                .with_liquid(genesis_hash, policy_asset)
                .map_err(to_js)?,
        })
    }

    #[wasm_bindgen(getter, unchecked_return_type = "SwapNetwork")]
    pub fn network(&self) -> String {
        self.inner.network().to_string()
    }
}

#[cfg(target_arch = "wasm32")]
impl SwapContext {
    pub(crate) fn inner(&self) -> &SdkSwapContext<SdkWallet> {
        &self.inner
    }
}
