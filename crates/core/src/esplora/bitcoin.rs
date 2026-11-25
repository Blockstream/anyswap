//! Esplora Bitcoin blockchain client for fetching on-chain data needed during
//! swap execution.
//!
//! [`BitcoinEsplora`] derefs to the underlying [`AsyncClient`] for direct access
//! to all esplora API methods.

use std::{collections::HashSet, time::Duration};

use bitcoin::{Address, Transaction, Txid};
use esplora_client::r#async::AsyncClient;

use super::{
    DEFAULT_TIMEOUT, EsploraError, EsploraUtxo, MAX_RETRIES, Outspend, Tip, TxState, read, retrying,
};
use crate::{fee, types::Chain};

/// Confirmed transactions per page of the address history endpoint.
pub(crate) const HISTORY_PAGE: usize = 25;

#[derive(Debug, Clone)]
pub struct BitcoinEsplora(AsyncClient);

impl std::ops::Deref for BitcoinEsplora {
    type Target = AsyncClient;

    fn deref(&self) -> &AsyncClient {
        &self.0
    }
}

impl BitcoinEsplora {
    pub fn new(url: &str) -> Result<Self, EsploraError> {
        Self::with_timeout(url, DEFAULT_TIMEOUT)
    }

    /// A client whose every try of a request fails once it goes unanswered for
    /// `timeout`, counted in whole seconds.
    pub fn with_timeout(url: &str, timeout: Duration) -> Result<Self, EsploraError> {
        let client = esplora_client::Builder::new(url)
            .timeout(timeout.as_secs())
            .max_retries(MAX_RETRIES)
            .build_async()?;
        Ok(Self(client))
    }

    pub async fn get_fee_rate(&self, target: usize) -> Result<f64, EsploraError> {
        let estimates = self.0.get_fee_estimates().await?;
        let estimate = esplora_client::convert_fee_rate(target, estimates)
            .map(f64::from)
            .ok_or(EsploraError::NoFeeEstimate(target))?;

        if !estimate.is_finite() || estimate < 0.0 {
            return Err(EsploraError::InvalidFeeRate(estimate));
        }
        Ok(estimate.max(fee::min_fee_rate(Chain::Bitcoin)))
    }

    /// Where the explorer has `txid`, or `None` if it does not know it.
    pub async fn get_tx_state(&self, txid: &Txid) -> Result<Option<TxState>, EsploraError> {
        // `/tx/:txid/status` reports an unknown txid as unconfirmed; `/tx/:txid` 404s.
        let Some(tx) = self.0.get_tx_info(txid).await? else {
            return Ok(None);
        };
        Ok(Some(match tx.status.block_height {
            Some(height) if tx.status.confirmed => TxState::Confirmed(height),
            _ => TxState::Mempool,
        }))
    }

    pub async fn get_tx(&self, txid: &Txid) -> Result<Option<Transaction>, EsploraError> {
        Ok(self.0.get_tx(txid).await?)
    }

    pub async fn broadcast(&self, tx: &Transaction) -> Result<Txid, EsploraError> {
        let txid = tx.compute_txid();
        retrying(
            || self.0.broadcast(tx),
            |result| {
                matches!(
                    result,
                    Err(esplora_client::Error::HttpResponse { status: 429, .. })
                )
            },
        )
        .await?;
        Ok(txid)
    }

    pub async fn get_height(&self) -> Result<u32, EsploraError> {
        Ok(self.0.get_height().await?)
    }

    pub async fn get_tip(&self) -> Result<Tip, EsploraError> {
        let tip = self
            .0
            .get_block_infos(None)
            .await?
            .into_iter()
            .next()
            .ok_or_else(|| EsploraError::InvalidResponse("no blocks".to_owned()))?;
        Ok(Tip {
            height: tip.height,
            time: tip.timestamp,
        })
    }

    pub async fn get_outspend(
        &self,
        txid: &Txid,
        vout: u32,
    ) -> Result<Option<Outspend>, EsploraError> {
        let Some(status) = self.0.get_output_status(txid, vout as u64).await? else {
            return Ok(None);
        };
        Ok(match (status.spent, status.txid, status.vin) {
            (true, Some(txid), Some(vin)) => Some(Outspend {
                txid,
                vin: vin as u32,
            }),
            _ => None,
        })
    }

    pub async fn get_confirmation_height(&self, txid: &Txid) -> Result<Option<u32>, EsploraError> {
        let status = self.0.get_tx_status(txid).await?;
        Ok(status.block_height.filter(|_| status.confirmed))
    }

    /// The address's full current UTXO set (confirmed and mempool), each output
    /// once. Unlike the tx-history endpoint there is no newest-N page cap, so a
    /// deposit can never be hidden behind unrelated transactions to the same
    /// address.
    pub async fn address_utxos(&self, address: &Address) -> Result<Vec<EsploraUtxo>, EsploraError> {
        let utxos = self.0.get_address_utxos(address).await?;
        // electrs indexes a block before it updates its mempool, and until then
        // lists a transaction the block confirmed from both.
        let mut seen = HashSet::new();
        Ok(utxos
            .into_iter()
            .filter(|u| seen.insert((u.txid, u.vout)))
            .map(|u| EsploraUtxo {
                txid: u.txid,
                vout: u.vout,
                value: u.value,
            })
            .collect())
    }

    /// Every transaction touching `address` with its confirmation height,
    /// newest first, paged to the end.
    pub async fn address_txs(
        &self,
        address: &Address,
    ) -> Result<Vec<(Transaction, Option<u32>)>, EsploraError> {
        let mut txs = Vec::new();
        let mut last_seen = None;
        loop {
            let page = self.0.get_address_txs(address, last_seen).await?;
            let confirmed = page.iter().filter(|tx| tx.status.confirmed).count();
            last_seen = page
                .iter()
                .rev()
                .find(|tx| tx.status.confirmed)
                .map(|tx| tx.txid);
            txs.extend(page.iter().map(|tx| {
                let height = tx.status.block_height.filter(|_| tx.status.confirmed);
                (tx.to_tx(), height)
            }));
            if confirmed < HISTORY_PAGE {
                return Ok(txs);
            }
        }
    }

    /// Every confirmed transaction touching `address`, newest first, paged to
    /// the end. Its mempool is never asked.
    pub async fn confirmed_txs(&self, address: &Address) -> Result<Vec<Transaction>, EsploraError> {
        let chain = format!("{}/address/{address}/txs/chain", self.0.url());
        let mut txs = Vec::new();
        let mut last_seen: Option<Txid> = None;
        loop {
            let url = match last_seen {
                Some(txid) => format!("{chain}/{txid}"),
                None => chain.clone(),
            };
            let page: Vec<esplora_client::Tx> = read(self.0.client(), &url)
                .await?
                .error_for_status()?
                .json()
                .await?;
            last_seen = page.last().map(|tx| tx.txid);
            txs.extend(page.iter().map(esplora_client::Tx::to_tx));
            if page.len() < HISTORY_PAGE {
                return Ok(txs);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use bitcoin::{absolute::LockTime, transaction::Version};
    use serde_json::json;
    use wiremock::{Mock, MockServer, ResponseTemplate, matchers::path};

    use super::*;
    use crate::esplora::tests::{answering, serving};

    fn tx() -> Transaction {
        Transaction {
            version: Version::TWO,
            lock_time: LockTime::ZERO,
            input: vec![],
            output: vec![],
        }
    }

    fn listed(i: u32) -> serde_json::Value {
        json!({
            "txid": format!("{i:064x}"),
            "version": 2,
            "locktime": i,
            "vin": [],
            "vout": [],
            "size": 10,
            "weight": 40,
            "status": { "confirmed": true, "block_height": 100 + i },
            "fee": 0,
        })
    }

    #[tokio::test]
    async fn pages_the_confirmed_history_without_asking_the_mempool() {
        let address = Address::from_str("bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4")
            .unwrap()
            .assume_checked();
        let chain = format!("/address/{address}/txs/chain");
        let first: Vec<_> = (0..HISTORY_PAGE as u32).map(listed).collect();
        let last = format!("{:064x}", HISTORY_PAGE - 1);
        let server = MockServer::start().await;
        for (route, page) in [
            (chain.clone(), first),
            (format!("{chain}/{last}"), vec![listed(HISTORY_PAGE as u32)]),
        ] {
            Mock::given(path(route))
                .respond_with(ResponseTemplate::new(200).set_body_json(page))
                .expect(1)
                .mount(&server)
                .await;
        }

        let txs = BitcoinEsplora::new(&server.uri())
            .unwrap()
            .confirmed_txs(&address)
            .await
            .unwrap();

        let locktimes: Vec<u32> = txs
            .iter()
            .map(|tx| tx.lock_time.to_consensus_u32())
            .collect();
        assert_eq!(locktimes, (0..=HISTORY_PAGE as u32).collect::<Vec<_>>());
    }

    #[tokio::test]
    async fn lists_an_output_reported_by_chain_and_mempool_once() {
        let address = Address::from_str("bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4")
            .unwrap()
            .assume_checked();
        let txid = "f3aa4b63d7efaab2d562b896d2dffb835ceb8eb4bd7f3a2605fe99152217b3bf";
        let confirmed = json!({
            "confirmed": true,
            "block_height": 114,
            "block_hash": "544d75543fd180e4f1f96c5c4c3d86b3b0df1c8609f968daf1c20dd78b3f7012",
            "block_time": 1793893214,
        });
        let server = serving(
            &format!("/address/{address}/utxo"),
            json!([
                { "txid": txid, "vout": 0, "status": confirmed, "value": 101000 },
                { "txid": txid, "vout": 1, "status": confirmed, "value": 5000 },
                { "txid": txid, "vout": 0, "status": { "confirmed": false }, "value": 101000 },
            ]),
        )
        .await;

        let utxos = BitcoinEsplora::new(&server.uri())
            .unwrap()
            .address_utxos(&address)
            .await
            .unwrap();

        let vouts: Vec<u32> = utxos.iter().map(|utxo| utxo.vout).collect();
        assert_eq!(vouts, [0, 1]);
    }

    #[tokio::test]
    async fn asks_again_when_a_read_is_rate_limited() {
        let server = answering("/blocks/tip/height", &[429, 200]).await;

        let esplora = BitcoinEsplora::new(&server.uri()).unwrap();

        assert_eq!(esplora.get_height().await.unwrap(), 7);
    }

    #[tokio::test]
    async fn reads_the_tip_from_the_newest_block() {
        let block = |height: u32, timestamp: u64| {
            json!({
                "id": "0000000000000000000149e3a4ba3d2e1f8e8d1a4c35aa7c1e94b5a1a4e7c6d2",
                "height": height,
                "version": 536870912,
                "timestamp": timestamp,
                "tx_count": 3021,
                "size": 1594617,
                "weight": 3993015,
                "merkle_root": "a1e1d1a4a6c4f0e6a3b2d4c5e6f7a8b9c0d1e2f3a4b5c6d7e8f9a0b1c2d3e4f5",
                "previousblockhash": "00000000000000000001b3a9d2c4e6f8a0b2c4d6e8f0a2b4c6d8e0f2a4b6c8d0",
                "mediantime": timestamp - 3600,
                "nonce": 2083236893,
                "bits": 386089497,
                "difficulty": 101_646_843_652_785.2,
            })
        };
        let server = serving(
            "/blocks",
            json!([block(870_001, 1_793_893_814), block(870_000, 1_793_893_214)]),
        )
        .await;

        let tip = BitcoinEsplora::new(&server.uri())
            .unwrap()
            .get_tip()
            .await
            .unwrap();

        assert_eq!(
            tip,
            Tip {
                height: 870_001,
                time: 1_793_893_814,
            }
        );
    }

    #[tokio::test]
    async fn sends_a_broadcast_again_when_rate_limited() {
        let server = answering("/tx", &[429, 200]).await;

        let esplora = BitcoinEsplora::new(&server.uri()).unwrap();

        assert_eq!(esplora.broadcast(&tx()).await.unwrap(), tx().compute_txid());
    }

    #[tokio::test]
    async fn does_not_send_a_broadcast_again_on_a_server_error() {
        for status in [500, 503] {
            let server = answering("/tx", &[status]).await;

            let esplora = BitcoinEsplora::new(&server.uri()).unwrap();

            assert!(esplora.broadcast(&tx()).await.is_err());
        }
    }
}
