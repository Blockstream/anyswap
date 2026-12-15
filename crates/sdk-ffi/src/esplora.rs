//! Esplora clients, the driver's `ChainClient` on each chain.

use std::sync::Arc;

use anyswap_sdk::{
    driver::{ChainClient as SdkChainClient, History, HistoryTx},
    esplora::{
        BitcoinEsplora as SdkBitcoinEsplora, DEFAULT_TIMEOUT, LiquidEsplora as SdkLiquidEsplora,
    },
};

use crate::{client::AnySwapError, failed, rt};

/// The `ChainClient` methods, the same over either chain's client. Each calls
/// the driver's trait by name, since the clients' own methods of the same
/// names take and give typed values.
macro_rules! chain_client {
    ($name:ident) => {
        #[uniffi::export]
        impl $name {
            pub async fn get_height(&self) -> Result<u32, Arc<AnySwapError>> {
                let client = self.inner.clone();
                rt::run(async move { SdkChainClient::height(&client).await })
                    .await
                    .map_err(failed)
            }

            /// The estimate for confirmation within `target` blocks, in
            /// sat/vB, floored at the chain's relay minimum.
            pub async fn get_fee_rate(&self, target: u32) -> Result<f64, Arc<AnySwapError>> {
                let client = self.inner.clone();
                rt::run(async move { SdkChainClient::fee_rate(&client, target).await })
                    .await
                    .map_err(failed)
            }

            /// Every transaction paying or spending `address`: each confirmed
            /// one with its body, the mempool's by txid.
            pub async fn address_history(
                &self,
                address: String,
            ) -> Result<History, Arc<AnySwapError>> {
                let client = self.inner.clone();
                rt::run(async move { SdkChainClient::address_history(&client, &address).await })
                    .await
                    .map_err(failed)
            }

            /// The transaction spending output `vout` of `txid`, mempool
            /// included, or none while it is unspent.
            pub async fn outspend(
                &self,
                txid: String,
                vout: u32,
            ) -> Result<Option<HistoryTx>, Arc<AnySwapError>> {
                let client = self.inner.clone();
                rt::run(async move { SdkChainClient::outspend(&client, &txid, vout).await })
                    .await
                    .map_err(failed)
            }

            /// Broadcasts a signed transaction and returns its txid.
            pub async fn broadcast(&self, tx_hex: String) -> Result<String, Arc<AnySwapError>> {
                let client = self.inner.clone();
                rt::run(async move { SdkChainClient::broadcast(&client, &tx_hex).await })
                    .await
                    .map_err(failed)
            }
        }
    };
}

/// Esplora client for Bitcoin.
#[derive(uniffi::Object)]
pub struct BitcoinEsplora {
    inner: SdkBitcoinEsplora,
}

#[uniffi::export]
impl BitcoinEsplora {
    /// A client for the Esplora at `url`, path prefix included. `timeout` is
    /// how long each try of a request may go unanswered, in seconds, 30
    /// without one.
    #[uniffi::constructor(default(timeout = None))]
    pub fn new(url: &str, timeout: Option<f64>) -> Result<Arc<Self>, Arc<AnySwapError>> {
        let timeout = crate::timeout(timeout, DEFAULT_TIMEOUT).map_err(failed)?;
        let inner = SdkBitcoinEsplora::new(url)
            .map_err(failed)?
            .with_timeout(timeout);
        Ok(Arc::new(Self { inner }))
    }
}

impl BitcoinEsplora {
    pub(crate) fn inner(&self) -> &SdkBitcoinEsplora {
        &self.inner
    }
}

chain_client!(BitcoinEsplora);

/// Esplora client for Liquid.
#[derive(uniffi::Object)]
pub struct LiquidEsplora {
    inner: SdkLiquidEsplora,
}

#[uniffi::export]
impl LiquidEsplora {
    /// A client for the Esplora at `url`, path prefix included. `timeout` is
    /// how long each try of a request may go unanswered, in seconds, 30
    /// without one.
    #[uniffi::constructor(default(timeout = None))]
    pub fn new(url: &str, timeout: Option<f64>) -> Result<Arc<Self>, Arc<AnySwapError>> {
        let timeout = crate::timeout(timeout, DEFAULT_TIMEOUT).map_err(failed)?;
        let inner = SdkLiquidEsplora::new(url).with_timeout(timeout);
        Ok(Arc::new(Self { inner }))
    }

    /// The hash of the block at `height`. Height 0 is the genesis hash a
    /// `SwapContext` needs for Liquid: read it here, from your own Esplora,
    /// never from the swap server, since every signature commits to it.
    pub async fn get_block_hash(&self, height: u32) -> Result<String, Arc<AnySwapError>> {
        let client = self.inner.clone();
        let hash = rt::run(async move { client.get_block_hash(height).await })
            .await
            .map_err(failed)?;
        Ok(hash.to_string())
    }
}

impl LiquidEsplora {
    pub(crate) fn inner(&self) -> &SdkLiquidEsplora {
        &self.inner
    }
}

chain_client!(LiquidEsplora);

/// The client a driver reads and broadcasts on for one chain, for
/// `Driver.withChain`; the chain is the client's.
#[derive(uniffi::Enum)]
pub enum ChainClient {
    Bitcoin(Arc<BitcoinEsplora>),
    Liquid(Arc<LiquidEsplora>),
}
