use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use anyswap::{
    client::{AnySwapClient, AnySwapError},
    context::SwapContext,
    driver::{CallbackError, Driver, SwapStore, memory_store},
    esplora::{BitcoinEsplora, ChainClient},
    generate_mnemonic, new_swap_id,
    wallet::Wallet,
};
use anyswap_core::{
    api::ErrorCode,
    types::{Chain, SwapNetwork, SwapType},
};
use anyswap_sdk::{
    client::ClientError,
    driver::{DriverErrorCode, Status, TargetAmount},
};
use async_trait::async_trait;

const MNEMONIC: &str =
    "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
const SERVER_KEY: &str = "0279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798";

fn opening() -> String {
    "aa".repeat(32)
}

fn completed_swap_in(swap_id: &str) -> String {
    let hash = serde_json::to_string(&[7u8; 32]).expect("hash");
    let opening = opening();
    format!(
        r#"{{"version":1,"swap_id":"{swap_id}","payment_hash":{hash},
        "source":{{"chain":"bitcoin","asset":null,"csv":144,"server_pubkey":"{SERVER_KEY}",
        "server_blinding_pubkey":null,"destination":null,"invoice":null,"server_privkey":null}},
        "dest":{{"chain":null,"asset":null,"csv":null,"server_pubkey":null,"server_blinding_pubkey":null,
        "destination":null,"invoice":"lnbcrt1","server_privkey":null}},
        "send_amount":"101500","receive_amount":"100000","base_fee":"500","service_fee":"100","started_at":1,
        "status":{{"status":"Completed","opening":"{opening}","payout":null,"fee":null}},
        "funds":[],"ended_at":2,"preimage":null,"sent":{{"cancel":false,"refund_key":false,"preimage":true}},
        "server_status":"Completed","server_cancel":null}}"#
    )
}

#[derive(Default)]
struct StringStore {
    records: Mutex<BTreeMap<String, String>>,
    fail_loads: bool,
}

impl StringStore {
    fn with(swap_id: &str, record: String) -> Self {
        let store = Self::default();
        store
            .records
            .lock()
            .expect("lock")
            .insert(swap_id.to_owned(), record);
        store
    }
}

#[async_trait]
impl SwapStore for StringStore {
    async fn save(&self, swap_id: String, record: String) -> Result<(), CallbackError> {
        self.records.lock().expect("lock").insert(swap_id, record);
        Ok(())
    }

    async fn load(&self, swap_id: String) -> Result<Option<String>, CallbackError> {
        if self.fail_loads {
            return Err(CallbackError::Failed {
                reason: "disk gone".into(),
            });
        }
        Ok(self.records.lock().expect("lock").get(&swap_id).cloned())
    }

    async fn list(&self) -> Result<Vec<String>, CallbackError> {
        Ok(self.records.lock().expect("lock").keys().cloned().collect())
    }
}

fn wallet() -> Arc<Wallet> {
    Wallet::from_mnemonic(MNEMONIC.into(), SwapNetwork::Regtest).expect("wallet")
}

fn bitcoin() -> ChainClient {
    ChainClient::Bitcoin(BitcoinEsplora::new("http://127.0.0.1:9", None).expect("esplora"))
}

fn driver(store: Arc<dyn SwapStore>) -> Arc<Driver> {
    let wallet = wallet();
    let client = AnySwapClient::new("http://127.0.0.1:9", None)
        .and_then(|client| client.with_wallet(wallet.clone()))
        .expect("client");
    Driver::new(SwapContext::new(wallet), client, store)
        .with_chain(bitcoin(), None)
        .expect("chain")
}

#[test]
fn bad_word_count_fails_without_status_or_code() {
    let e = generate_mnemonic(13).expect_err("13 words");
    assert_eq!((e.status(), e.code()), (None, None));
}

#[test]
fn server_refusal_keeps_its_status_code_and_message() {
    let e = AnySwapError::from(ClientError::Api {
        status: 403,
        message: "unauthorized".into(),
        code: Some(ErrorCode::Forbidden),
    });
    assert_eq!(e.status(), Some(403));
    assert_eq!(e.code(), Some(ErrorCode::Forbidden));
    assert_eq!(e.message(), "unauthorized");
}

#[tokio::test]
async fn unregistered_chain_fails_before_the_server_is_asked() {
    let e = driver(memory_store())
        .quote(Some(Chain::Liquid), None, TargetAmount::Receive(100_000))
        .await
        .expect_err("no Liquid client");
    assert_eq!(e.code(), DriverErrorCode::ChainNotConfigured);
    assert!(!e.retryable());
    assert_eq!(e.http_status(), None);
}

#[test]
fn wallet_keys_are_hex_and_differ_per_role() {
    let wallet = wallet();
    assert_eq!(wallet.user_id().expect("user id").len(), 64);
    assert_eq!(wallet.identity_pubkey().expect("identity").len(), 66);
    let swap_id = new_swap_id();
    assert_ne!(
        wallet.source_refund_pubkey(&swap_id).expect("refund key"),
        wallet.dest_claim_pubkey(&swap_id).expect("claim key")
    );
    let signature = wallet
        .sign_request("get", "/v1/swap", Vec::new(), "", 1)
        .expect("signature");
    assert_eq!(signature.len(), 128);
}

#[tokio::test]
async fn driver_reads_a_record_memory_store_keeps_as_given() {
    let store = memory_store();
    let driver = driver(store.clone());
    let swap_id = new_swap_id();
    assert!(driver.get(swap_id.clone()).await.expect("get").is_none());

    let json = completed_swap_in(&swap_id);
    store
        .save(swap_id.clone(), json.clone())
        .await
        .expect("save");
    assert_eq!(store.load(swap_id.clone()).await.expect("load"), Some(json));
    assert_eq!(
        store.list().await.expect("list"),
        std::slice::from_ref(&swap_id)
    );

    let handle = driver
        .get(swap_id.clone())
        .await
        .expect("get")
        .expect("swap");
    assert_eq!(handle.swap_id(), swap_id);
    assert_eq!(handle.swap_type(), SwapType::SwapIn);
    assert!(handle.is_terminal().await.expect("terminal"));
    let record = handle.record().await.expect("record");
    assert_eq!(record.payment_hash, [7; 32]);
    assert_eq!(record.send_amount, 101_500);
    assert!(matches!(
        record.status,
        Status::Completed { opening, payout: None, fee: None } if opening == self::opening()
    ));
}

#[tokio::test]
async fn app_store_reads_like_memory_store() {
    let swap_id = new_swap_id();
    let memory = memory_store();
    memory
        .save(swap_id.clone(), completed_swap_in(&swap_id))
        .await
        .expect("save");
    let app = Arc::new(StringStore::with(&swap_id, completed_swap_in(&swap_id)));

    let from_memory = driver(memory).get(swap_id.clone()).await.expect("get");
    let from_app = driver(app).get(swap_id).await.expect("get");
    assert_eq!(
        from_memory.expect("swap").record().await.expect("record"),
        from_app.expect("swap").record().await.expect("record")
    );
}

#[tokio::test]
async fn record_that_does_not_parse_is_a_store_error() {
    let swap_id = new_swap_id();
    let store = Arc::new(StringStore::with(&swap_id, r#"{"version":1}"#.into()));
    let e = driver(store).get(swap_id).await.err().expect("refused");
    assert_eq!(e.code(), DriverErrorCode::Store);
}

#[tokio::test]
async fn store_failure_reaches_the_caller_as_a_store_error() {
    let store = Arc::new(StringStore {
        fail_loads: true,
        ..StringStore::default()
    });
    let e = driver(store)
        .get(new_swap_id())
        .await
        .err()
        .expect("refused");
    assert_eq!(e.code(), DriverErrorCode::Store);
    assert!(e.message().contains("disk gone"), "{}", e.message());
}

#[test]
#[should_panic(expected = "taken over by a with method")]
fn driver_taken_over_by_a_with_method_panics() {
    let wallet = wallet();
    let client = AnySwapClient::new("http://127.0.0.1:9", None).expect("client");
    let fresh = Driver::new(SwapContext::new(wallet), client, memory_store());
    let _ = fresh.with_chain(bitcoin(), None);
    fresh.state();
}
