//! Esplora blockchain clients (behind the `esplora` feature flag), for Bitcoin
//! in [`bitcoin`] and for Liquid in [`liquid`].
//!
//! Both clients ask again when a read is answered 429, 500 or 503, or a broadcast
//! 429: up to 6 times, waiting from 256 ms and doubling, so a rate limit slows a
//! pass rather than failing it. A rate limit turns a broadcast away unread, while
//! a 500 or 503 may be its answer.

use std::time::Duration;

use ::bitcoin::{Amount, Txid};
use esplora_client::{
    RETRYABLE_ERROR_CODES,
    r#async::{DefaultSleeper, Sleeper},
};
use thiserror::Error;

pub mod bitcoin;
pub mod liquid;

pub use self::{bitcoin::BitcoinEsplora, liquid::LiquidEsplora};

/// How long each try of a request may go unanswered before it fails, for a
/// client built with `new`.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// Set for `esplora-client` too, not left to its default: a driver over a rate
/// limit relies on it to slow down rather than fail its swaps.
const MAX_RETRIES: usize = 6;

/// The wait `esplora-client` starts from, which it does not let us set.
const BASE_BACKOFF: Duration = Duration::from_millis(256);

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
        DefaultSleeper::sleep(delay).await;
        delay *= 2;
    }
    attempt().await
}

/// A GET, asked again on the answers `esplora-client` asks its reads again on.
async fn read(client: &reqwest::Client, url: &str) -> Result<reqwest::Response, reqwest::Error> {
    retrying(
        || client.get(url).send(),
        |result| {
            matches!(result, Ok(response)
                if RETRYABLE_ERROR_CODES.contains(&response.status().as_u16()))
        },
    )
    .await
}

#[derive(Debug, Error)]
pub enum EsploraError {
    #[error(transparent)]
    Client(#[from] esplora_client::Error),

    #[error(transparent)]
    Http(#[from] reqwest::Error),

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
}
