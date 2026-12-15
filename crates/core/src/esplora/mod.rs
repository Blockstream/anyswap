//! Esplora blockchain clients (behind the `esplora` feature flag), for Bitcoin
//! in [`bitcoin`] and for Liquid in [`liquid`].
//!
//! Both clients ask again when a read is answered 429, 500 or 503, or a broadcast
//! 429: up to 6 times, waiting from 256 ms and doubling, so a rate limit slows a
//! pass rather than failing it. A rate limit turns a broadcast away unread, while
//! a 500 or 503 may be its answer.
//!
//! On wasm32 every read skips the browser's HTTP cache. Esplora lets it keep an
//! unconfirmed answer, such as an output being unspent, for seconds, which would
//! hide a spend the caller has just broadcast.

use std::time::Duration;

use ::bitcoin::{Amount, Txid};
use reqwest::StatusCode;
use serde::Deserialize;
use thiserror::Error;

pub mod bitcoin;
pub mod liquid;

pub use self::{bitcoin::BitcoinEsplora, liquid::LiquidEsplora};

/// How long each try of a request may go unanswered before it fails, for a
/// client built with `new`.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// A driver over a rate limit relies on it to slow down rather than fail its
/// swaps.
const MAX_RETRIES: usize = 6;

const BASE_BACKOFF: Duration = Duration::from_millis(256);

/// The answers a read is asked again on.
const RETRYABLE_STATUSES: [StatusCode; 3] = [
    StatusCode::TOO_MANY_REQUESTS,
    StatusCode::INTERNAL_SERVER_ERROR,
    StatusCode::SERVICE_UNAVAILABLE,
];

/// Runs `attempt` until `retry` accepts its result, at most [`MAX_RETRIES`] more
/// times, doubling the wait each time.
async fn retrying<T, Fut>(attempt: impl Fn() -> Fut, retry: impl Fn(&T) -> bool) -> T
where
    Fut: Future<Output = T>,
{
    let mut delay = BASE_BACKOFF;
    for _ in 0..MAX_RETRIES {
        let result = attempt().await;
        if !retry(&result) {
            return result;
        }
        drop(result);
        crate::utils::sleep(delay).await;
        delay *= 2;
    }
    attempt().await
}

/// What both clients send their requests over: one connection pool, and how
/// long each try of a request may go unanswered. The limit goes on every
/// request, since reqwest on wasm32 takes none on the client.
#[derive(Debug, Clone)]
struct Http {
    client: reqwest::Client,
    timeout: Duration,
}

impl Http {
    /// One GET, not asked again.
    async fn get(&self, url: &str) -> Result<reqwest::Response, reqwest::Error> {
        let request = self.client.get(url).timeout(self.timeout);
        #[cfg(target_arch = "wasm32")]
        let request = request.fetch_cache_no_store();
        request.send().await
    }

    /// A GET, asked again on [`RETRYABLE_STATUSES`].
    async fn read(&self, url: &str) -> Result<reqwest::Response, reqwest::Error> {
        retrying(
            || self.get(url),
            |result| matches!(result, Ok(response) if RETRYABLE_STATUSES.contains(&response.status())),
        )
        .await
    }

    /// Posts a transaction's hex to `url`, sent again only while rate limited.
    async fn post_tx(&self, url: &str, hex: String) -> Result<(), EsploraError> {
        let response = retrying(
            || {
                self.client
                    .post(url)
                    .body(hex.clone())
                    .timeout(self.timeout)
                    .send()
            },
            |result| {
                matches!(result, Ok(response) if response.status() == StatusCode::TOO_MANY_REQUESTS)
            },
        )
        .await?;
        let status = response.status();
        if status.is_success() {
            return Ok(());
        }
        Err(EsploraError::BroadcastRefused {
            status: status.as_u16(),
            reason: response.text().await.unwrap_or_default(),
        })
    }
}

/// A transaction's confirmation status as Esplora writes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
struct ApiTxStatus {
    confirmed: bool,
    block_height: Option<u32>,
}

impl ApiTxStatus {
    /// A response claiming confirmation without a height is treated as unconfirmed.
    fn confirmation_height(self) -> Option<u32> {
        self.block_height.filter(|_| self.confirmed)
    }
}

#[derive(Debug, Error)]
pub enum EsploraError {
    #[error(transparent)]
    Http(#[from] reqwest::Error),

    #[error("broadcast refused with {status}: {reason}")]
    BroadcastRefused { status: u16, reason: String },

    #[error("invalid fee rate: {0} sat/vB")]
    InvalidFeeRate(f64),

    #[error("no fee estimate within {0} blocks")]
    NoFeeEstimate(usize),

    #[error("invalid Esplora response: {0}")]
    InvalidResponse(String),
}

/// A spend as the explorer reports it, only when it names the spending txid
/// and input; anything less reads as unspent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outspend {
    pub txid: Txid,
    pub vin: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EsploraUtxo {
    pub txid: Txid,
    pub vout: u32,
    pub value: Amount,
}

/// The newest block an explorer has indexed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tip {
    pub height: u32,
    /// The block's timestamp in Unix seconds, as its miner set it.
    pub time: u64,
}

/// Where an explorer has a transaction it knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TxState {
    Mempool,
    /// Confirmed in the block at this height.
    Confirmed(u32),
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use tokio::time::Instant;
    use wiremock::{Mock, MockServer, ResponseTemplate, matchers::path};

    use super::*;

    pub(super) async fn answering(route: &str, statuses: &[u16]) -> MockServer {
        let server = MockServer::start().await;
        let mock = |status| {
            Mock::given(path(route))
                .respond_with(ResponseTemplate::new(status).set_body_string("7"))
                .expect(1)
        };
        let (last, first) = statuses.split_last().unwrap();
        for status in first {
            mock(*status).up_to_n_times(1).mount(&server).await;
        }
        mock(*last).mount(&server).await;
        server
    }

    pub(super) async fn serving(route: &str, body: serde_json::Value) -> MockServer {
        let server = MockServer::start().await;
        Mock::given(path(route))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .mount(&server)
            .await;
        server
    }

    #[tokio::test(start_paused = true)]
    async fn retrying_doubles_the_wait_and_gives_up_after_six_retries() {
        let attempts = AtomicUsize::new(0);
        let started = Instant::now();

        let result = retrying(
            || async { attempts.fetch_add(1, Ordering::SeqCst) + 1 },
            |_| true,
        )
        .await;

        assert_eq!(result, 7);
        let elapsed = started.elapsed().as_millis();
        assert!((16_128..16_140).contains(&elapsed), "{elapsed} ms");
    }

    #[tokio::test(start_paused = true)]
    async fn retrying_stops_at_the_first_accepted_result() {
        let attempts = AtomicUsize::new(0);
        let started = Instant::now();

        let result = retrying(
            || async { attempts.fetch_add(1, Ordering::SeqCst) + 1 },
            |attempt| *attempt < 3,
        )
        .await;

        assert_eq!(result, 3);
        let elapsed = started.elapsed().as_millis();
        assert!((768..780).contains(&elapsed), "{elapsed} ms");
    }

    fn http(timeout: Duration) -> Http {
        Http {
            client: reqwest::Client::new(),
            timeout,
        }
    }

    #[tokio::test]
    async fn fails_a_try_unanswered_past_the_timeout() {
        let server = MockServer::start().await;
        Mock::given(path("/slow"))
            .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(5)))
            .mount(&server)
            .await;

        let error = http(Duration::from_millis(100))
            .read(&format!("{}/slow", server.uri()))
            .await
            .unwrap_err();

        assert!(error.is_timeout(), "{error}");
    }

    #[tokio::test]
    async fn gives_each_try_its_own_timeout() {
        let server = MockServer::start().await;
        let slow = |status| ResponseTemplate::new(status).set_delay(Duration::from_millis(300));
        Mock::given(path("/tip"))
            .respond_with(slow(429))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        Mock::given(path("/tip"))
            .respond_with(slow(200))
            .mount(&server)
            .await;

        let response = http(Duration::from_millis(500))
            .read(&format!("{}/tip", server.uri()))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[test]
    fn api_status_maps_only_confirmed_blocks() {
        assert_eq!(
            ApiTxStatus {
                confirmed: true,
                block_height: Some(42),
            }
            .confirmation_height(),
            Some(42)
        );
        assert_eq!(
            ApiTxStatus {
                confirmed: false,
                block_height: Some(42),
            }
            .confirmation_height(),
            None
        );
    }
}
