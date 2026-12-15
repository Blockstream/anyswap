//! Liquid Esplora client.

use std::{
    collections::{HashMap, HashSet},
    str::FromStr,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use elements::{Address, AssetId, BlockHash, Transaction, TxOut, Txid, encode};
use reqwest::{Response, StatusCode};
use serde::Deserialize;

use super::{ApiTxStatus, DEFAULT_TIMEOUT, EsploraError, Http, Tip, TxState};
use crate::{fee, types::Chain, utils::now};

/// A spend as the explorer reports it, only when it names the spending txid
/// and input; anything less reads as unspent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiquidOutspend {
    pub txid: Txid,
    pub vin: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiquidUtxo {
    pub txid: Txid,
    pub vout: u32,
    pub value: Option<u64>,
    pub asset: Option<AssetId>,
}

/// How long a kept body may go unread before a history read drops it, in
/// seconds.
const KEEP_IDLE: u64 = 3600;

/// The confirmed transactions touching an address with their heights, and the
/// txids of the unconfirmed ones.
pub type AddressTxs = (Vec<(Transaction, u32)>, Vec<Txid>);

/// Kept bodies by txid and confirming block, each with its last use.
type Kept = HashMap<(Txid, BlockHash), (Transaction, u64)>;

#[derive(Debug, Clone)]
pub struct LiquidEsplora {
    http: Http,
    base_url: String,
    /// Confirmed bodies already fetched, by txid and the block that confirmed
    /// them, each with when a read last used it, in Unix seconds. A txid leaves
    /// out the witnesses but a block commits to them, so a body never changes
    /// under its txid and block, and one a reorganization confirms in another
    /// block is fetched again. Clones share it.
    txs: Arc<Mutex<Kept>>,
}

impl LiquidEsplora {
    /// Panics where `reqwest::Client::new` would: when the TLS backend cannot
    /// start.
    pub fn new(url: &str) -> Self {
        let client = reqwest::Client::builder()
            .build()
            .expect("TLS backend starts");
        Self {
            http: Http {
                client,
                timeout: DEFAULT_TIMEOUT,
            },
            base_url: url.trim_end_matches('/').to_owned(),
            txs: Arc::default(),
        }
    }

    /// The same client, with every try of a request failing once it goes
    /// unanswered for `timeout`.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.http.timeout = timeout;
        self
    }

    /// A read of `url`.
    async fn get(&self, url: &str) -> Result<Response, reqwest::Error> {
        self.http.read(url).await
    }

    pub async fn get_fee_rate(&self, target: usize) -> Result<f64, EsploraError> {
        let min = fee::min_fee_rate(Chain::Liquid);
        // Liquid blocks are never full, so its fee is the relay minimum
        // whether or not there is an estimate.
        let estimate = self
            .fee_estimates()
            .await
            .ok()
            .and_then(|estimates| convert_fee_rate(target, estimates))
            .unwrap_or(min);

        if !estimate.is_finite() || estimate < 0.0 {
            return Err(EsploraError::InvalidFeeRate(estimate));
        }
        Ok(estimate.max(min))
    }

    /// Not asked again: `get_fee_rate` takes the relay minimum without an answer.
    async fn fee_estimates(&self) -> Result<HashMap<u16, f64>, EsploraError> {
        Ok(self
            .http
            .get(&format!("{}/fee-estimates", self.base_url))
            .await?
            .error_for_status()?
            .json()
            .await?)
    }

    /// Where the explorer has `txid`, or `None` if it does not know it.
    pub async fn get_tx_state(&self, txid: &Txid) -> Result<Option<TxState>, EsploraError> {
        // `/tx/:txid/status` reports an unknown txid as unconfirmed; `/tx/:txid` 404s.
        let response = self.get(&format!("{}/tx/{txid}", self.base_url)).await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let tx = response
            .error_for_status()?
            .json::<serde_json::Value>()
            .await?;
        let status = serde_json::from_value::<ApiTxStatus>(tx["status"].clone())
            .map_err(|e| EsploraError::InvalidResponse(format!("transaction status: {e}")))?;
        Ok(Some(match status.confirmation_height() {
            Some(height) => TxState::Confirmed(height),
            None => TxState::Mempool,
        }))
    }

    pub async fn get_tx(&self, txid: &Txid) -> Result<Option<Transaction>, EsploraError> {
        let response = self
            .get(&format!("{}/tx/{txid}/hex", self.base_url))
            .await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let raw = response.error_for_status()?.text().await?;
        let bytes = hex::decode(raw.trim())
            .map_err(|e| EsploraError::InvalidResponse(format!("transaction hex: {e}")))?;
        let tx = encode::deserialize(&bytes)
            .map_err(|e| EsploraError::InvalidResponse(format!("transaction: {e}")))?;
        Ok(Some(tx))
    }

    pub async fn broadcast(&self, tx: &Transaction) -> Result<Txid, EsploraError> {
        let url = format!("{}/tx", self.base_url);
        self.http
            .post_tx(&url, hex::encode(encode::serialize(tx)))
            .await?;
        Ok(tx.txid())
    }

    pub async fn get_height(&self) -> Result<u32, EsploraError> {
        let raw = self
            .get(&format!("{}/blocks/tip/height", self.base_url))
            .await?
            .error_for_status()?
            .text()
            .await?;
        raw.trim()
            .parse()
            .map_err(|e| EsploraError::InvalidResponse(format!("block height: {e}")))
    }

    pub async fn get_tip(&self) -> Result<Tip, EsploraError> {
        #[derive(Debug, Deserialize)]
        struct ApiBlock {
            height: u32,
            timestamp: u64,
        }

        // Esplora lists the newest block first.
        let blocks = self
            .get(&format!("{}/blocks", self.base_url))
            .await?
            .error_for_status()?
            .json::<Vec<ApiBlock>>()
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

    /// Block hash at `height`, as reported by Esplora.
    pub async fn get_block_hash(&self, height: u32) -> Result<BlockHash, EsploraError> {
        let raw = self
            .get(&format!("{}/block-height/{height}", self.base_url))
            .await?
            .error_for_status()?
            .text()
            .await?;
        parse_block_hash(raw.trim(), height)
    }

    pub async fn get_outspend(
        &self,
        txid: &Txid,
        vout: u32,
    ) -> Result<Option<LiquidOutspend>, EsploraError> {
        #[derive(Debug, Deserialize)]
        struct ApiOutspend {
            spent: bool,
            txid: Option<Txid>,
            vin: Option<u32>,
        }

        let response = self
            .get(&format!("{}/tx/{txid}/outspend/{vout}", self.base_url))
            .await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let outspend = response.error_for_status()?.json::<ApiOutspend>().await?;
        Ok(match (outspend.spent, outspend.txid, outspend.vin) {
            (true, Some(txid), Some(vin)) => Some(LiquidOutspend { txid, vin }),
            _ => None,
        })
    }

    pub async fn get_confirmation_height(&self, txid: &Txid) -> Result<Option<u32>, EsploraError> {
        self.get_tx_status_optional(txid)
            .await?
            .ok_or_else(|| EsploraError::InvalidResponse(format!("transaction {txid} not found")))
            .map(ApiTxStatus::confirmation_height)
    }

    async fn get_tx_status_optional(
        &self,
        txid: &Txid,
    ) -> Result<Option<ApiTxStatus>, EsploraError> {
        let response = self
            .get(&format!("{}/tx/{txid}/status", self.base_url))
            .await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        Ok(Some(response.error_for_status()?.json().await?))
    }

    pub async fn address_utxos(&self, address: &Address) -> Result<Vec<LiquidUtxo>, EsploraError> {
        #[derive(Debug, Deserialize)]
        struct ApiUtxo {
            txid: Txid,
            vout: u32,
            #[serde(default)]
            value: Option<u64>,
            #[serde(default)]
            asset: Option<AssetId>,
        }

        let utxos = self
            .get(&format!("{}/address/{address}/utxo", self.base_url))
            .await?
            .error_for_status()?
            .json::<Vec<ApiUtxo>>()
            .await?;
        // electrs indexes a block before it updates its mempool, and until then
        // lists a transaction the block confirmed from both.
        let mut seen = HashSet::new();
        Ok(utxos
            .into_iter()
            .filter(|u| seen.insert((u.txid, u.vout)))
            .map(|u| LiquidUtxo {
                txid: u.txid,
                vout: u.vout,
                value: u.value,
                asset: u.asset,
            })
            .collect())
    }

    /// Every confirmed transaction touching `address` with its height, newest
    /// first, and the txids of the unconfirmed ones, whose bodies are never
    /// fetched. A body is kept until no read uses it for an hour. A confirmed
    /// entry the explorer lists but does not serve fails the read.
    pub async fn address_txs(&self, address: &Address) -> Result<AddressTxs, EsploraError> {
        let mut confirmed = Vec::new();
        let mut pending = Vec::new();
        for (txid, block) in self.history(address, true).await? {
            let Some((height, hash)) = block else {
                pending.push(txid);
                continue;
            };
            confirmed.push((self.confirmed_body(&txid, hash).await?, height));
        }
        self.sweep();
        Ok((confirmed, pending))
    }

    /// Every confirmed transaction touching `address`, newest first, paged to
    /// the end. Its mempool is never asked. Bodies are kept, and an entry not
    /// served fails the read, as in `address_txs`.
    pub async fn confirmed_txs(&self, address: &Address) -> Result<Vec<Transaction>, EsploraError> {
        let mut txs = Vec::new();
        for (txid, block) in self.history(address, false).await? {
            if let Some((_, hash)) = block {
                txs.push(self.confirmed_body(&txid, hash).await?);
            }
        }
        self.sweep();
        Ok(txs)
    }

    /// The body of `txid` as `block` confirmed it, fetched once and then kept.
    /// One the history listed but the explorer does not serve is an error, so
    /// no caller decides on a history with a confirmed transaction missing.
    async fn confirmed_body(
        &self,
        txid: &Txid,
        block: BlockHash,
    ) -> Result<Transaction, EsploraError> {
        let key = (*txid, block);
        let kept = self.kept().get_mut(&key).map(|(tx, used)| {
            *used = now();
            tx.clone()
        });
        if let Some(tx) = kept {
            return Ok(tx);
        }
        let tx = self.get_tx(txid).await?.ok_or_else(|| {
            EsploraError::InvalidResponse(format!(
                "confirmed transaction {txid} listed but not served"
            ))
        })?;
        self.kept().insert(key, (tx.clone(), now()));
        Ok(tx)
    }

    /// Drops the bodies no read used for `KEEP_IDLE`.
    fn sweep(&self) {
        let now = now();
        self.kept()
            .retain(|_, (_, used)| now.saturating_sub(*used) < KEEP_IDLE);
    }

    fn kept(&self) -> std::sync::MutexGuard<'_, Kept> {
        self.txs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Txid of every transaction touching `address`, with the height and hash
    /// of the block that confirmed it, newest first: the mempool's when
    /// `mempool`, as many as the explorer lists, then the chain's, paged to
    /// the end.
    async fn history(
        &self,
        address: &Address,
        mempool: bool,
    ) -> Result<Vec<(Txid, Option<(u32, BlockHash)>)>, EsploraError> {
        #[derive(Deserialize)]
        struct ApiTx {
            txid: Txid,
            status: ApiStatus,
        }

        /// A status claiming confirmation without a height or a block hash
        /// reads as unconfirmed.
        #[derive(Deserialize)]
        struct ApiStatus {
            confirmed: bool,
            block_height: Option<u32>,
            block_hash: Option<BlockHash>,
        }

        let listing = format!("{}/address/{address}/txs", self.base_url);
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
            if confirmed < super::bitcoin::HISTORY_PAGE {
                break;
            }
        }
        let listed: HashSet<Txid> = chain.iter().map(|tx| tx.txid).collect();
        pending.retain(|tx| !listed.contains(&tx.txid));
        Ok(pending
            .into_iter()
            .chain(chain)
            .map(|ApiTx { txid, status }| {
                let block = status
                    .block_height
                    .zip(status.block_hash)
                    .filter(|_| status.confirmed);
                (txid, block)
            })
            .collect())
    }

    pub async fn get_prevout(&self, txid: &Txid, vout: u32) -> Result<TxOut, EsploraError> {
        let tx = self.get_tx(txid).await?.ok_or_else(|| {
            EsploraError::InvalidResponse(format!("transaction {txid} not found"))
        })?;
        tx.output.get(vout as usize).cloned().ok_or_else(|| {
            EsploraError::InvalidResponse(format!("output {vout} not found in {txid}"))
        })
    }
}

fn parse_block_hash(value: &str, height: u32) -> Result<BlockHash, EsploraError> {
    BlockHash::from_str(value)
        .map_err(|e| EsploraError::InvalidResponse(format!("block hash at height {height}: {e}")))
}

fn convert_fee_rate(target: usize, estimates: HashMap<u16, f64>) -> Option<f64> {
    estimates
        .into_iter()
        .filter(|(blocks, rate)| *blocks as usize <= target && rate.is_finite() && *rate >= 0.0)
        .max_by_key(|(blocks, _)| *blocks)
        .map(|(_, rate)| rate)
}

#[cfg(test)]
mod tests {
    use elements::{AddressParams, LockTime, Script};
    use serde_json::json;
    use wiremock::{Mock, MockServer, ResponseTemplate, matchers::path};

    use super::*;
    use crate::esplora::tests::{answering, serving};

    fn tx() -> Transaction {
        Transaction {
            version: 2,
            lock_time: LockTime::ZERO,
            input: vec![],
            output: vec![],
        }
    }

    fn confirmed_status() -> serde_json::Value {
        json!({ "confirmed": true, "block_height": 7, "block_hash": format!("{:064x}", 7) })
    }

    #[tokio::test]
    async fn lists_an_output_reported_by_chain_and_mempool_once() {
        let address = Address::p2sh(&Script::new(), None, &AddressParams::LIQUID);
        let txid = tx().txid().to_string();
        let server = serving(
            &format!("/address/{address}/utxo"),
            json!([
                { "txid": txid, "vout": 0, "value": 101000 },
                { "txid": txid, "vout": 1, "value": 5000 },
                { "txid": txid, "vout": 0, "value": 101000 },
            ]),
        )
        .await;

        let utxos = LiquidEsplora::new(&server.uri())
            .address_utxos(&address)
            .await
            .unwrap();

        let vouts: Vec<u32> = utxos.iter().map(|utxo| utxo.vout).collect();
        assert_eq!(vouts, [0, 1]);
    }

    #[tokio::test]
    async fn reads_the_tip_from_the_newest_block() {
        let server = serving(
            "/blocks",
            json!([
                { "id": "aa", "height": 3_500_001, "timestamp": 1_793_893_274, "tx_count": 2 },
                { "id": "bb", "height": 3_500_000, "timestamp": 1_793_893_214, "tx_count": 3 },
            ]),
        )
        .await;

        let tip = LiquidEsplora::new(&server.uri()).get_tip().await.unwrap();

        assert_eq!(
            tip,
            Tip {
                height: 3_500_001,
                time: 1_793_893_274,
            }
        );
    }

    #[tokio::test]
    async fn tells_a_confirmed_transaction_from_a_mempool_and_an_unknown_one() {
        let txid = tx().txid();
        let state = |status: serde_json::Value| async move {
            let server = serving(&format!("/tx/{txid}"), json!({ "status": status })).await;
            LiquidEsplora::new(&server.uri())
                .get_tx_state(&txid)
                .await
                .unwrap()
        };
        let unknown = answering(&format!("/tx/{txid}"), &[404]).await;

        assert_eq!(
            state(json!({ "confirmed": true, "block_height": 7 })).await,
            Some(TxState::Confirmed(7))
        );
        assert_eq!(
            state(json!({ "confirmed": false })).await,
            Some(TxState::Mempool)
        );
        assert_eq!(
            LiquidEsplora::new(&unknown.uri())
                .get_tx_state(&txid)
                .await
                .unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn reads_the_confirmed_history_without_asking_the_mempool_and_fetches_a_body_once() {
        let address = Address::p2sh(&Script::new(), None, &AddressParams::LIQUID);
        let txid = tx().txid();
        let server = serving(
            &format!("/address/{address}/txs/chain"),
            json!([{ "txid": txid, "status": confirmed_status() }]),
        )
        .await;
        Mock::given(path(format!("/tx/{txid}/hex")))
            .respond_with(
                ResponseTemplate::new(200).set_body_string(hex::encode(encode::serialize(&tx()))),
            )
            .expect(1)
            .mount(&server)
            .await;
        let esplora = LiquidEsplora::new(&server.uri());

        let first = esplora.confirmed_txs(&address).await.unwrap();
        let second = esplora.confirmed_txs(&address).await.unwrap();

        assert_eq!(first, [tx()]);
        assert_eq!(second, [tx()]);
    }

    #[tokio::test]
    async fn fails_a_history_listing_a_confirmed_transaction_it_does_not_serve() {
        let address = Address::p2sh(&Script::new(), None, &AddressParams::LIQUID);
        let txid = tx().txid();
        let server = serving(&format!("/address/{address}/txs/mempool"), json!([])).await;
        Mock::given(path(format!("/address/{address}/txs/chain")))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([
                { "txid": txid, "status": confirmed_status() },
            ])))
            .mount(&server)
            .await;

        let read = LiquidEsplora::new(&server.uri())
            .address_txs(&address)
            .await;

        assert!(matches!(read, Err(EsploraError::InvalidResponse(_))));
    }

    #[tokio::test]
    async fn reads_the_mempool_apart_and_keeps_one_in_both_as_confirmed() {
        let address = Address::p2sh(&Script::new(), None, &AddressParams::LIQUID);
        let confirmed = tx().txid();
        let pending = Txid::from_str(&format!("{:064x}", 1)).unwrap();
        let unconfirmed = json!({ "confirmed": false });
        let server = MockServer::start().await;
        for (route, page) in [
            (
                "mempool",
                json!([
                    { "txid": pending, "status": unconfirmed },
                    { "txid": confirmed, "status": unconfirmed },
                ]),
            ),
            (
                "chain",
                json!([{ "txid": confirmed, "status": confirmed_status() }]),
            ),
        ] {
            Mock::given(path(format!("/address/{address}/txs/{route}")))
                .respond_with(ResponseTemplate::new(200).set_body_json(page))
                .expect(1)
                .mount(&server)
                .await;
        }
        Mock::given(path(format!("/tx/{confirmed}/hex")))
            .respond_with(
                ResponseTemplate::new(200).set_body_string(hex::encode(encode::serialize(&tx()))),
            )
            .mount(&server)
            .await;

        let read = LiquidEsplora::new(&server.uri())
            .address_txs(&address)
            .await
            .unwrap();

        assert_eq!(read, (vec![(tx(), 7)], vec![pending]));
    }

    #[tokio::test]
    async fn asks_a_read_again_on_429_500_and_503() {
        for status in [429, 500, 503] {
            let server = answering("/blocks/tip/height", &[status, 200]).await;

            let esplora = LiquidEsplora::new(&server.uri());

            assert_eq!(esplora.get_height().await.unwrap(), 7);
        }
    }

    #[tokio::test]
    async fn takes_any_other_answer_to_a_read_at_once() {
        let txid = tx().txid();
        let server = answering(&format!("/tx/{txid}/hex"), &[404]).await;

        let esplora = LiquidEsplora::new(&server.uri());

        assert_eq!(esplora.get_tx(&txid).await.unwrap(), None);
    }

    #[tokio::test]
    async fn sends_a_broadcast_again_when_rate_limited() {
        let server = answering("/tx", &[429, 200]).await;

        let esplora = LiquidEsplora::new(&server.uri());

        assert_eq!(esplora.broadcast(&tx()).await.unwrap(), tx().txid());
    }

    #[tokio::test]
    async fn does_not_send_a_broadcast_again_on_a_server_error() {
        for status in [500, 503] {
            let server = answering("/tx", &[status]).await;

            let esplora = LiquidEsplora::new(&server.uri());

            assert!(esplora.broadcast(&tx()).await.is_err());
        }
    }

    #[tokio::test]
    async fn takes_the_relay_minimum_at_once_when_a_fee_read_fails() {
        let server = answering("/fee-estimates", &[429]).await;

        let esplora = LiquidEsplora::new(&server.uri());

        assert_eq!(
            esplora.get_fee_rate(3).await.unwrap(),
            fee::min_fee_rate(Chain::Liquid)
        );
    }

    #[test]
    fn fee_estimate_uses_largest_target_not_exceeding_request() {
        let estimates = HashMap::from([(1, 5.0), (3, 2.0), (6, 1.0)]);
        assert_eq!(convert_fee_rate(1, estimates.clone()), Some(5.0));
        assert_eq!(convert_fee_rate(2, estimates.clone()), Some(5.0));
        assert_eq!(convert_fee_rate(3, estimates.clone()), Some(2.0));
        assert_eq!(convert_fee_rate(10, estimates), Some(1.0));
    }

    #[test]
    fn fee_estimate_ignores_invalid_rates() {
        let estimates = HashMap::from([(1, -1.0), (2, f64::NAN), (3, 2.0)]);
        assert_eq!(convert_fee_rate(2, estimates), None);
        assert_eq!(convert_fee_rate(3, HashMap::from([(3, 2.0)])), Some(2.0));
    }

    #[test]
    fn block_hash_parser_reports_the_height() {
        let error = parse_block_hash("not-a-block-hash", 0).unwrap_err();
        assert!(error.to_string().contains("block hash at height 0"));
    }
}
