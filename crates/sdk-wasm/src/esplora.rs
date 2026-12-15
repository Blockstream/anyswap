//! Esplora clients, the driver's `ChainClient` on each chain.

use anyswap_sdk::{
    driver::{ChainClient, ChainError, History, HistoryTx},
    esplora::{
        BitcoinEsplora as SdkBitcoinEsplora, DEFAULT_TIMEOUT, LiquidEsplora as SdkLiquidEsplora,
    },
};
use tsify::Ts;
use wasm_bindgen::prelude::*;

use crate::{js, to_js};

fn chain_error(e: ChainError) -> JsError {
    JsError::new(&e.0)
}

/// The `ChainClient` methods, the same over either chain's client.
macro_rules! chain_client {
    ($name:ident) => {
        #[wasm_bindgen]
        impl $name {
            #[wasm_bindgen(js_name = getHeight)]
            pub async fn get_height(&self) -> Result<u32, JsError> {
                ChainClient::height(&self.inner).await.map_err(chain_error)
            }

            /// The estimate for confirmation within `target` blocks, in
            /// sat/vB, floored at the chain's relay minimum.
            #[wasm_bindgen(js_name = getFeeRate)]
            pub async fn get_fee_rate(&self, target: u32) -> Result<f64, JsError> {
                ChainClient::fee_rate(&self.inner, target)
                    .await
                    .map_err(chain_error)
            }

            /// Every transaction paying or spending `address`: each confirmed
            /// one with its body, the mempool's by txid.
            #[wasm_bindgen(js_name = addressHistory)]
            pub async fn address_history(&self, address: String) -> Result<Ts<History>, JsError> {
                let history = ChainClient::address_history(&self.inner, &address)
                    .await
                    .map_err(chain_error)?;
                js::typed(&history).map_err(|e| JsError::new(&e))
            }

            /// The transaction spending output `vout` of `txid`, mempool
            /// included, or `undefined` while it is unspent.
            pub async fn outspend(
                &self,
                txid: String,
                vout: u32,
            ) -> Result<Option<Ts<HistoryTx>>, JsError> {
                let spend = ChainClient::outspend(&self.inner, &txid, vout)
                    .await
                    .map_err(chain_error)?;
                spend
                    .as_ref()
                    .map(js::typed)
                    .transpose()
                    .map_err(|e| JsError::new(&e))
            }

            /// Broadcasts a signed transaction and returns its txid.
            pub async fn broadcast(
                &self,
                #[wasm_bindgen(js_name = txHex)] tx_hex: String,
            ) -> Result<String, JsError> {
                ChainClient::broadcast(&self.inner, &tx_hex)
                    .await
                    .map_err(chain_error)
            }
        }
    };
}

/// Esplora client for Bitcoin.
#[wasm_bindgen]
pub struct BitcoinEsplora {
    inner: SdkBitcoinEsplora,
}

#[wasm_bindgen]
impl BitcoinEsplora {
    /// A client for the Esplora at `url`, path prefix included. `timeout` is
    /// how long each try of a request may go unanswered, in seconds, 30
    /// without one.
    #[wasm_bindgen(constructor)]
    pub fn new(url: &str, timeout: Option<f64>) -> Result<BitcoinEsplora, JsError> {
        let timeout = js::timeout(timeout, DEFAULT_TIMEOUT).map_err(to_js)?;
        let inner = SdkBitcoinEsplora::new(url)
            .map_err(to_js)?
            .with_timeout(timeout);
        Ok(BitcoinEsplora { inner })
    }
}

chain_client!(BitcoinEsplora);

/// Esplora client for Liquid.
#[wasm_bindgen]
pub struct LiquidEsplora {
    inner: SdkLiquidEsplora,
}

#[wasm_bindgen]
impl LiquidEsplora {
    /// A client for the Esplora at `url`, path prefix included. `timeout` is
    /// how long each try of a request may go unanswered, in seconds, 30
    /// without one.
    #[wasm_bindgen(constructor)]
    pub fn new(url: &str, timeout: Option<f64>) -> Result<LiquidEsplora, JsError> {
        let timeout = js::timeout(timeout, DEFAULT_TIMEOUT).map_err(to_js)?;
        let inner = SdkLiquidEsplora::new(url).with_timeout(timeout);
        Ok(LiquidEsplora { inner })
    }

    /// The hash of the block at `height`. Height 0 is the genesis hash a
    /// `SwapContext` needs for Liquid: read it here, from your own Esplora,
    /// never from the swap server, since every signature commits to it.
    #[wasm_bindgen(js_name = getBlockHash)]
    pub async fn get_block_hash(&self, height: u32) -> Result<String, JsError> {
        let hash = self.inner.get_block_hash(height).await.map_err(to_js)?;
        Ok(hash.to_string())
    }
}

chain_client!(LiquidEsplora);
