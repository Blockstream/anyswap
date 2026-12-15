//! Esplora Bitcoin blockchain client for fetching on-chain data needed during
//! swap execution.

use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};

use bitcoin::{
    Address, Amount, OutPoint, ScriptBuf, Sequence, Transaction, TxIn, TxOut, Txid, Witness,
    absolute::LockTime, consensus::encode, transaction::Version,
};
use reqwest::{Response, StatusCode};
use serde::Deserialize;

use super::{
    ApiTxStatus, DEFAULT_TIMEOUT, EsploraError, EsploraUtxo, Http, Outspend, Tip, TxState,
};
use crate::{fee, types::Chain};

/// Confirmed transactions per page of the address history endpoint.
pub(crate) const HISTORY_PAGE: usize = 25;

#[derive(Debug, Clone)]
pub struct BitcoinEsplora {
    http: Http,
    base_url: String,
}

impl BitcoinEsplora {
    pub fn new(url: &str) -> Result<Self, EsploraError> {
        Ok(Self {
            http: Http {
                client: reqwest::Client::builder().build()?,
                timeout: DEFAULT_TIMEOUT,
            },
            base_url: url.trim_end_matches('/').to_owned(),
        })
    }

    /// The same client, with every try of a request failing once it goes
    /// unanswered for `timeout`.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.http.timeout = timeout;
        self
    }

    /// A read of `path` under the base URL.
    async fn get(&self, path: &str) -> Result<Response, reqwest::Error> {
        self.http.read(&format!("{}{path}", self.base_url)).await
    }

    pub async fn get_fee_rate(&self, target: usize) -> Result<f64, EsploraError> {
        let estimates: HashMap<u16, f64> = self
            .get("/fee-estimates")
            .await?
            .error_for_status()?
            .json()
            .await?;
        let estimate = estimates
            .into_iter()
            .filter(|(blocks, _)| *blocks as usize <= target)
            .max_by_key(|(blocks, _)| *blocks)
            .map(|(_, rate)| rate)
            .ok_or(EsploraError::NoFeeEstimate(target))?;

        if !estimate.is_finite() || estimate < 0.0 {
            return Err(EsploraError::InvalidFeeRate(estimate));
        }
        Ok(estimate.max(fee::min_fee_rate(Chain::Bitcoin)))
    }

    /// Where the explorer has `txid`, or `None` if it does not know it.
    pub async fn get_tx_state(&self, txid: &Txid) -> Result<Option<TxState>, EsploraError> {
        #[derive(Deserialize)]
        struct ApiTxState {
            status: ApiTxStatus,
        }

        // `/tx/:txid/status` reports an unknown txid as unconfirmed; `/tx/:txid` 404s.
        let response = self.get(&format!("/tx/{txid}")).await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let tx: ApiTxState = response.error_for_status()?.json().await?;
        Ok(Some(match tx.status.confirmation_height() {
            Some(height) => TxState::Confirmed(height),
            None => TxState::Mempool,
        }))
    }

    pub async fn get_tx(&self, txid: &Txid) -> Result<Option<Transaction>, EsploraError> {
        let response = self.get(&format!("/tx/{txid}/raw")).await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let bytes = response.error_for_status()?.bytes().await?;
        let tx = encode::deserialize(&bytes)
            .map_err(|e| EsploraError::InvalidResponse(format!("transaction: {e}")))?;
        Ok(Some(tx))
    }

    pub async fn broadcast(&self, tx: &Transaction) -> Result<Txid, EsploraError> {
        let url = format!("{}/tx", self.base_url);
        self.http.post_tx(&url, encode::serialize_hex(tx)).await?;
        Ok(tx.compute_txid())
    }

    pub async fn get_height(&self) -> Result<u32, EsploraError> {
        let raw = self
            .get("/blocks/tip/height")
            .await?
            .error_for_status()?
            .text()
            .await?;
        raw.trim()
            .parse()
            .map_err(|e| EsploraError::InvalidResponse(format!("block height: {e}")))
    }

    pub async fn get_tip(&self) -> Result<Tip, EsploraError> {
        #[derive(Deserialize)]
        struct ApiBlock {
            height: u32,
            timestamp: u64,
        }

        // Esplora lists the newest block first.
        let blocks: Vec<ApiBlock> = self
            .get("/blocks")
            .await?
            .error_for_status()?
            .json()
            .await?;
        let tip = blocks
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
        #[derive(Deserialize)]
        struct ApiOutspend {
            spent: bool,
            txid: Option<Txid>,
            vin: Option<u32>,
        }

        let response = self.get(&format!("/tx/{txid}/outspend/{vout}")).await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let outspend: ApiOutspend = response.error_for_status()?.json().await?;
        Ok(match (outspend.spent, outspend.txid, outspend.vin) {
            (true, Some(txid), Some(vin)) => Some(Outspend { txid, vin }),
            _ => None,
        })
    }

    pub async fn get_confirmation_height(&self, txid: &Txid) -> Result<Option<u32>, EsploraError> {
        let status: ApiTxStatus = self
            .get(&format!("/tx/{txid}/status"))
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(status.confirmation_height())
    }

    /// The address's full current UTXO set (confirmed and mempool), each output
    /// once. Unlike the tx-history endpoint there is no newest-N page cap, so a
    /// deposit can never be hidden behind unrelated transactions to the same
    /// address.
    pub async fn address_utxos(&self, address: &Address) -> Result<Vec<EsploraUtxo>, EsploraError> {
        #[derive(Deserialize)]
        struct ApiUtxo {
            txid: Txid,
            vout: u32,
            value: u64,
        }

        let utxos: Vec<ApiUtxo> = self
            .get(&format!("/address/{address}/utxo"))
            .await?
            .error_for_status()?
            .json()
            .await?;
        // electrs indexes a block before it updates its mempool, and until then
        // lists a transaction the block confirmed from both.
        let mut seen = HashSet::new();
        Ok(utxos
            .into_iter()
            .filter(|u| seen.insert((u.txid, u.vout)))
            .map(|u| EsploraUtxo {
                txid: u.txid,
                vout: u.vout,
                value: Amount::from_sat(u.value),
            })
            .collect())
    }

    /// Every transaction touching `address` with its confirmation height,
    /// newest first, paged to the end.
    pub async fn address_txs(
        &self,
        address: &Address,
    ) -> Result<Vec<(Transaction, Option<u32>)>, EsploraError> {
        self.history(address, true).await
    }

    /// Every confirmed transaction touching `address`, newest first, paged to
    /// the end. Its mempool is never asked.
    pub async fn confirmed_txs(&self, address: &Address) -> Result<Vec<Transaction>, EsploraError> {
        let txs = self.history(address, false).await?;
        Ok(txs.into_iter().map(|(tx, _)| tx).collect())
    }

    /// Every transaction touching `address` with its confirmation height,
    /// newest first: the mempool's when `mempool`, as many as the explorer
    /// lists, then the chain's, paged to the end. Bodies come with the listing,
    /// so each page is one request.
    async fn history(
        &self,
        address: &Address,
        mempool: bool,
    ) -> Result<Vec<(Transaction, Option<u32>)>, EsploraError> {
        let listing = format!("/address/{address}/txs");
        // Not `/address/:address/txs`: mempool's electrs fills that page's 50
        // with the mempool first, so a short confirmed count there is no end of
        // history. The mempool is read before the chain, so a transaction
        // confirming in between is listed by both, and kept as confirmed,
        // rather than missed by both.
        let mut pending: Vec<ApiTx> = if mempool {
            self.get(&format!("{listing}/mempool"))
                .await?
                .error_for_status()?
                .json()
                .await?
        } else {
            Vec::new()
        };
        let mut chain: Vec<ApiTx> = Vec::new();
        let mut last_seen: Option<Txid> = None;
        loop {
            let path = match last_seen {
                Some(txid) => format!("{listing}/chain/{txid}"),
                None => format!("{listing}/chain"),
            };
            let page: Vec<ApiTx> = self.get(&path).await?.error_for_status()?.json().await?;
            let confirmed = page.iter().filter(|tx| tx.status.confirmed).count();
            last_seen = page
                .iter()
                .rev()
                .find(|tx| tx.status.confirmed)
                .map(|tx| tx.txid);
            chain.extend(page);
            if confirmed < HISTORY_PAGE {
                break;
            }
        }
        let listed: HashSet<Txid> = chain.iter().map(|tx| tx.txid).collect();
        pending.retain(|tx| !listed.contains(&tx.txid));
        Ok(pending
            .into_iter()
            .chain(chain)
            .map(|tx| {
                let height = tx.status.confirmation_height();
                (tx.into_tx(), height)
            })
            .collect())
    }
}

/// A transaction as an address history lists it, body included.
#[derive(Deserialize)]
struct ApiTx {
    txid: Txid,
    version: u32,
    locktime: u32,
    vin: Vec<ApiTxIn>,
    vout: Vec<ApiTxOut>,
    status: ApiTxStatus,
}

#[derive(Deserialize)]
struct ApiTxIn {
    txid: Txid,
    vout: u32,
    scriptsig: ScriptBuf,
    #[serde(default)]
    witness: Witness,
    sequence: u32,
}

#[derive(Deserialize)]
struct ApiTxOut {
    value: u64,
    scriptpubkey: ScriptBuf,
}

impl ApiTx {
    fn into_tx(self) -> Transaction {
        Transaction {
            // Esplora writes the version unsigned, as Bitcoin Core does, and
            // rust-bitcoin holds it signed; the cast keeps its four bytes.
            version: Version(self.version as i32),
            lock_time: LockTime::from_consensus(self.locktime),
            input: self
                .vin
                .into_iter()
                .map(|input| TxIn {
                    previous_output: OutPoint::new(input.txid, input.vout),
                    script_sig: input.scriptsig,
                    sequence: Sequence(input.sequence),
                    witness: input.witness,
                })
                .collect(),
            output: self
                .vout
                .into_iter()
                .map(|output| TxOut {
                    value: Amount::from_sat(output.value),
                    script_pubkey: output.scriptpubkey,
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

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
    async fn reads_a_listed_top_bit_version_transaction() {
        let address = Address::from_str("bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4")
            .unwrap()
            .assume_checked();
        let mut listing = listed(0);
        listing["version"] = json!(u32::MAX);
        let server = serving(&format!("/address/{address}/txs/chain"), json!([listing])).await;

        let txs = BitcoinEsplora::new(&server.uri())
            .unwrap()
            .confirmed_txs(&address)
            .await
            .unwrap();

        let versions: Vec<Version> = txs.iter().map(|tx| tx.version).collect();
        assert_eq!(versions, [Version(-1)]);
    }

    #[tokio::test]
    async fn reads_the_mempool_apart_and_keeps_one_in_both_as_confirmed() {
        let address = Address::from_str("bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4")
            .unwrap()
            .assume_checked();
        let unconfirmed = |i: u32| {
            let mut listing = listed(i);
            listing["status"] = json!({ "confirmed": false });
            listing
        };
        let server = MockServer::start().await;
        for (route, page) in [
            ("mempool", json!([unconfirmed(1), unconfirmed(0)])),
            ("chain", json!([listed(0)])),
        ] {
            Mock::given(path(format!("/address/{address}/txs/{route}")))
                .respond_with(ResponseTemplate::new(200).set_body_json(page))
                .expect(1)
                .mount(&server)
                .await;
        }

        let txs = BitcoinEsplora::new(&server.uri())
            .unwrap()
            .address_txs(&address)
            .await
            .unwrap();

        let heights: Vec<(u32, Option<u32>)> = txs
            .iter()
            .map(|(tx, height)| (tx.lock_time.to_consensus_u32(), *height))
            .collect();
        assert_eq!(heights, [(1, None), (0, Some(100))]);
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
