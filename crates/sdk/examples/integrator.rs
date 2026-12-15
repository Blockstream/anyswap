//! Swaps an integrator's backend runs for its customers: attributed to the
//! integrator, priced on its terms, and read back from the integrator API.
//! The backend is its own `Integrator`, signing each swap's JWT with its key
//! rather than asking a server for one.
//!
//! ```text
//! cargo run --example integrator --features esplora -- bcrt1q... 50000 lnbcrt1...
//! ```
//!
//! Bitcoin regtest. The address takes SwapOut claims and SwapIn refunds; every
//! amount after it is a SwapOut receiving that many sats, everything else a
//! SwapIn invoice. `ANYSWAP_INTEGRATOR_KEY` is the integrator's ES256 key as
//! PKCS#8 DER in hex; the local stack's `demo` key is in `deploy/local`.
//! `ANYSWAP_SERVER_URL` and `ANYSWAP_BITCOIN_ESPLORA_URL` name the server and
//! the Esplora API to run against.

use std::env;

use anyswap_sdk::{
    api::{IntegratorSwapListResponse, SwapClaim},
    client::HttpClient,
    context::SwapContext,
    driver::{
        ChainConfig, Clock, Destinations, Driver, Integrator, IntegratorError, IntegratorTerms,
        MemoryStore, SystemClock, TargetAmount,
    },
    esplora::BitcoinEsplora,
    invoice,
    types::{Chain, SwapNetwork},
    wallet::Wallet,
};
use async_trait::async_trait;
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use serde_json::{Value, json};

const ID: &str = "demo";
const KID: &str = "demo";
const SWAP_AUDIENCE: &str = "anyswap";
const API_AUDIENCE: &str = "anyswap/integrator";

/// Every customer's terms: within the integrator's policy, and below the
/// public price of both directions.
const TERMS: IntegratorTerms = IntegratorTerms {
    service_ppm: 2500,
    min_amount: 25_000,
    max_amount: 500_000,
};

struct Backend(EncodingKey);

impl Backend {
    fn swap_jwt(&self, swap: &SwapClaim) -> jsonwebtoken::errors::Result<String> {
        self.sign(json!({ "aud": SWAP_AUDIENCE, "swap": serde_json::to_value(swap)? }))
    }

    fn api_jwt(&self) -> jsonwebtoken::errors::Result<String> {
        self.sign(json!({ "aud": API_AUDIENCE }))
    }

    /// Signs `claims` with `iss` and an `exp` 5 minutes ahead.
    fn sign(&self, mut claims: Value) -> jsonwebtoken::errors::Result<String> {
        claims["iss"] = json!(ID);
        claims["exp"] = json!(SystemClock.now() + 300);
        let mut header = Header::new(Algorithm::ES256);
        header.kid = Some(KID.into());
        jsonwebtoken::encode(&header, &claims, &self.0)
    }
}

#[async_trait]
impl Integrator for Backend {
    async fn terms(
        &self,
        _source: Option<Chain>,
        _dest: Option<Chain>,
    ) -> Result<IntegratorTerms, IntegratorError> {
        Ok(TERMS)
    }

    async fn jwt(&self, swap: &SwapClaim) -> Result<String, IntegratorError> {
        self.swap_jwt(swap)
            .map_err(|e| IntegratorError(e.to_string()))
    }
}

/// One address for claims and refunds alike.
struct Address(String);

#[async_trait]
impl Destinations for Address {
    async fn claim_address(&self, _chain: Chain) -> Result<String, String> {
        Ok(self.0.clone())
    }

    async fn refund_address(&self, _chain: Chain) -> Result<String, String> {
        Ok(self.0.clone())
    }
}

fn env_var(name: &str) -> anyhow::Result<String> {
    env::var(name).map_err(|_| anyhow::anyhow!("{name} is not set"))
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mut args = env::args().skip(1);
    let (Some(address), swaps) = (args.next(), args.collect::<Vec<_>>()) else {
        anyhow::bail!("usage: integrator <bitcoin address> <sats or bolt11>...");
    };
    let key = EncodingKey::from_ec_der(&hex::decode(env_var("ANYSWAP_INTEGRATOR_KEY")?)?);
    let server = env_var("ANYSWAP_SERVER_URL")?;

    let (wallet, _mnemonic) = Wallet::generate(SwapNetwork::Regtest)?;
    let client = HttpClient::new(&server, Some(&wallet))?;
    let driver = Driver::new(
        SwapContext::new(wallet),
        client.clone(),
        MemoryStore::default(),
    )
    .with_chain(
        Chain::Bitcoin,
        BitcoinEsplora::new(&env_var("ANYSWAP_BITCOIN_ESPLORA_URL")?)?,
        ChainConfig::bitcoin(),
    )?
    .with_destinations(Address(address))
    .with_signals(client.signals())
    .with_integrator(ID, Backend(key.clone()));

    for spec in swaps {
        if let Ok(receive_amount) = spec.parse::<u64>() {
            let quote = driver
                .quote(
                    None,
                    Some(Chain::Bitcoin),
                    TargetAmount::Receive(receive_amount),
                )
                .await?;
            println!("SwapOut at {} ppm", quote.service_ppm);
            let swap = driver.swap_out(quote, None).await?;
            println!("pay {}", swap.claim_invoice().await?);
        } else {
            let receive_amount = invoice::amount_msat(&spec)? / 1000;
            let quote = driver
                .quote(
                    Some(Chain::Bitcoin),
                    None,
                    TargetAmount::Receive(receive_amount),
                )
                .await?;
            println!("SwapIn at {} ppm", quote.service_ppm);
            let swap = driver.swap_in(quote, spec, None).await?;
            let deposit = swap.record().await?.send_amount;
            println!("deposit {deposit} sats to {}", swap.address().await?);
        }
    }

    // What the integrator's API shows of its swaps: no keys, addresses or
    // invoices, only what it settles on.
    let list: IntegratorSwapListResponse = reqwest::Client::new()
        .get(format!("{server}/v1/integrator/swaps"))
        .bearer_auth(Backend(key).api_jwt()?)
        .query(&[("limit", "100"), ("offset", "0")])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    for swap in list.swaps {
        println!(
            "{} {:?} {}: user {}, fee {} sats",
            swap.swap_id, swap.swap_type, swap.status, swap.user_id, swap.service_fee
        );
    }

    let mut updates = driver.subscribe();
    tokio::spawn(driver.run());
    while let Some(swap) = updates.next().await {
        match swap.error() {
            Some(error) => println!("{} error: {error}", swap.swap_id()),
            None => println!("{} {:?}", swap.swap_id(), swap.record().await?.status),
        }
    }
    Ok(())
}
