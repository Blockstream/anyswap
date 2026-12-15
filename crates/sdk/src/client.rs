//! HTTP client for the AnySwap server API.
//!
//! The server is the responder; the user always initiates. POST methods trigger
//! server-side transitions and return no body - the resulting state is always
//! read back via [`HttpClient::get_swap`] and parsed into a typed
//! [`SwapIn`](crate::swap_in::SwapIn) via `TryFrom`. Poll on a timer; WebSocket
//! signals only shorten the wait, they never replace the snapshot.
//!
//! ## Swap-in (on-chain to Lightning)
//!
//! After [`HttpClient::create_swap`], poll with [`HttpClient::get_swap`]:
//!
//! 1. `AwaitOpeningTxConfirmation` - deposit to the swap script address; the server watches the
//!    address for the opening tx and its confirmations.
//! 3. `PayInvoice` - the server pays the user's `claim_invoice`.
//! 4. `AwaitClaimKeyRevealMessage` - the invoice is paid; check that with
//!    [`SwapIn::verify_payment`](crate::swap_in::SwapIn::verify_payment), then reveal the refund
//!    key via [`HttpClient::reveal_claim`] so the server can claim cooperatively via the keypath
//!    instead of the preimage script path.
//! 5. `AwaitClaimTxConfirmation` then `Claimed` - swap finished.
//!
//! [`HttpClient::cancel`] before a successful claim results in `Canceled`,
//! where the server reveals its claim privkey so a deposited user refunds
//! immediately via [`SwapIn::refund_by_keypath`](crate::swap_in::SwapIn::refund_by_keypath).
//!
//! ## Swap-out (Lightning to on-chain)
//!
//! The user holds the preimage. After [`HttpClient::create_swap`], poll with
//! [`HttpClient::get_swap`] and parse into a typed
//! [`SwapOut`](crate::swap_out::SwapOut):
//!
//! 1. `AwaitClaimInvoicePay` - pay the held `claim_invoice` over Lightning.
//! 2. `OpeningTxBroadcast` - the server funds the destination opening tx.
//! 3. `AwaitPreimageRevealed` - once the opening tx has enough confirmations, claim either
//!    cooperatively (reveal the preimage off-chain via [`HttpClient::reveal_preimage`], then
//!    keypath spend) or unilaterally on-chain via
//!    [`SwapOut::claim_by_preimage`](crate::swap_out::SwapOut::claim_by_preimage).
//! 4. `Claimed` - the held invoice is settled. After an off-chain reveal the server exposes its
//!    refund key; finish with
//!    [`SwapOut::claim_by_keypath`](crate::swap_out::SwapOut::claim_by_keypath).
//!
//! If the user never claims, the server refunds the destination output after
//! the CSV timeout (`AwaitRefundTxConfirmation` then `Refunded`). There is no
//! way to abort a swap-out once its opening tx is broadcast.

use std::time::Duration;

use anyswap_core::{
    api::{
        CancelRequest, CreateSwapRequest, ErrorCode, INTEGRATOR_JWT_HEADER, InfoResponse,
        RevealClaimRequest, RevealPreimageRequest, SwapListQuery, SwapListResponse, SwapState,
    },
    auth::{AuthCore, AuthRequest, IDENTITY_PUBKEY_HEADER, SIGNATURE_HEADER, TIMESTAMP_HEADER},
    types::SwapType,
    utils::now,
};
use bitcoin::{
    hashes::{Hash, sha256},
    secp256k1::Keypair,
};
use futures_util::StreamExt;
use reqwest::{
    Method, RequestBuilder,
    header::{CONTENT_TYPE, HeaderMap, HeaderValue},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_with::{DisplayFromStr, serde_as};
use thiserror::Error;
use uuid::Uuid;

use crate::wallet::{Wallet, WalletError};

/// The largest body read from the server. A full restore page, 100 swaps with
/// their create requests, is under half a MiB.
const MAX_RESPONSE_BYTES: usize = 4 << 20;

/// How long a request may go unanswered, its body included, before it fails,
/// for a client built with [`HttpClient::new`].
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, Error)]
pub enum ClientError {
    /// The server could not be reached, or the exchange broke before an
    /// answer.
    #[error("transport: {0}")]
    Transport(String),

    #[error("server ({status}): {message}")]
    Api {
        status: u16,
        message: String,
        /// Machine-readable error code, absent on responses without a known one.
        code: Option<ErrorCode>,
    },

    #[error("invalid auth header value: {0}")]
    Header(String),

    #[error("json: {0}")]
    Json(String),

    #[error("missing identity private key")]
    MissingPrivateKey,
}

impl From<reqwest::Error> for ClientError {
    fn from(e: reqwest::Error) -> Self {
        Self::Transport(e.to_string())
    }
}

impl From<reqwest::header::InvalidHeaderValue> for ClientError {
    fn from(e: reqwest::header::InvalidHeaderValue) -> Self {
        Self::Header(e.to_string())
    }
}

impl From<serde_json::Error> for ClientError {
    fn from(e: serde_json::Error) -> Self {
        Self::Json(e.to_string())
    }
}

impl ClientError {
    /// The server's FSM refused a message it is past; the outcome is the same
    /// as having delivered it.
    pub fn transition_rejected(&self) -> bool {
        matches!(
            self,
            Self::Api {
                code: Some(ErrorCode::TransitionRejected),
                ..
            }
        )
    }
}

/// Which of this wallet's swaps a listing returns, newest first. The filters
/// intersect and apply before `limit` and `offset`, so the page's `total`
/// counts what they matched. A filter left out or empty keeps every swap.
#[serde_as]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
// The wire carries `SwapListQuery`; this JSON form is what TypeScript passes.
#[cfg_attr(feature = "tsify", serde(rename_all = "camelCase"))]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct SwapFilter {
    /// Page size, at most 100. Defaults to 20.
    #[serde(default = "default_limit")]
    pub limit: u32,
    /// How many matching swaps to skip.
    #[serde(default)]
    pub offset: u32,
    /// `true` keeps only active swaps, `false` only finished ones.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_active: Option<bool>,
    /// Keeps only swaps of this type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swap_type: Option<SwapType>,
    /// Keeps swaps in any of these statuses, such as `Claimed` and `Refunded`.
    #[serde(default)]
    pub status: Vec<String>,
    /// Keeps swaps canceled for any of these reasons, such as `Timeout`. Only
    /// a canceled swap has one, so this drops every other swap.
    #[serde(default)]
    pub error_type: Vec<String>,
    /// Keeps swaps created at or after this unix timestamp, in seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_after: Option<u64>,
    /// Keeps swaps created at or before this unix timestamp, in seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_before: Option<u64>,
    /// Keeps swaps whose `receive_amount` is at least this many sats.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde_as(as = "Option<DisplayFromStr>")]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub min_amount: Option<u64>,
    /// Keeps swaps whose `receive_amount` is at most this many sats.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde_as(as = "Option<DisplayFromStr>")]
    #[cfg_attr(feature = "tsify", tsify(type = "string"))]
    pub max_amount: Option<u64>,
    /// Keeps swaps where `swap_id`, `payment_hash`, `claim_invoice`,
    /// `source_txid`, `dest_txid` or `user_claim_address` equals this value.
    /// The match ignores case but is exact, not a prefix.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search: Option<String>,
    /// `true` carries each swap's `create_request_*` fields, as a read of one
    /// swap does.
    #[serde(default)]
    pub with_create_request: bool,
}

fn default_limit() -> u32 {
    20
}

impl Default for SwapFilter {
    fn default() -> Self {
        Self {
            limit: default_limit(),
            offset: 0,
            is_active: None,
            swap_type: None,
            status: Vec::new(),
            error_type: Vec::new(),
            created_after: None,
            created_before: None,
            min_amount: None,
            max_amount: None,
            search: None,
            with_create_request: false,
        }
    }
}

impl SwapFilter {
    /// The filter as `GET /v1/swap` takes it: for one user, each list joined
    /// with commas.
    fn query(&self, user_id: String) -> SwapListQuery {
        let joined = |values: &[String]| (!values.is_empty()).then(|| values.join(","));
        SwapListQuery {
            user_id,
            limit: self.limit,
            offset: self.offset,
            is_active: self.is_active,
            swap_type: self.swap_type.map(|swap_type| swap_type.to_string()),
            status: joined(&self.status),
            error_type: joined(&self.error_type),
            created_after: self.created_after,
            created_before: self.created_before,
            min_amount: self.min_amount,
            max_amount: self.max_amount,
            search: self.search.clone(),
            with_create_request: self.with_create_request,
        }
    }
}

/// The id the server files a wallet's swaps under: the SHA-256 of its
/// identity key.
fn user_id(identity: &Keypair) -> String {
    sha256::Hash::hash(&identity.public_key().serialize()).to_string()
}

/// HTTP client for the AnySwap server API. See the [module docs](self) for swap flows.
#[derive(Clone)]
pub struct HttpClient {
    http: reqwest::Client,
    base_url: String,
    identity: Option<Keypair>,
    timeout: Duration,
}

impl HttpClient {
    /// A client for the server at `base_url`. It signs protected requests with
    /// `wallet`'s identity key; without a wallet, only the public endpoints
    /// work. A request fails once it goes unanswered for [`DEFAULT_TIMEOUT`].
    pub fn new(base_url: &str, wallet: Option<&Wallet>) -> Result<Self, WalletError> {
        let identity = wallet
            .map(Wallet::identity_privkey)
            .transpose()?
            .map(|secret| Keypair::from_secret_key(anyswap_core::secp(), &secret));
        Ok(Self {
            http: reqwest::Client::new(),
            base_url: base_url.trim_end_matches('/').to_string(),
            identity,
            timeout: DEFAULT_TIMEOUT,
        })
    }

    /// The same client, with a request failing once it goes unanswered for
    /// `timeout`, its body included.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// A request to `path` under the base URL. The timeout goes on every
    /// request, since reqwest on wasm32 takes none on the client.
    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        self.http
            .request(method, format!("{}{path}", self.base_url))
            .timeout(self.timeout)
    }

    fn identity(&self) -> Result<&Keypair, ClientError> {
        self.identity.as_ref().ok_or(ClientError::MissingPrivateKey)
    }

    /// The signed `/v1/subscribe/{user_id}` WebSocket URL, auth in the query.
    pub fn subscribe_url(&self) -> Result<String, ClientError> {
        let keypair = self.identity()?;
        let pubkey = keypair.public_key();
        let target = format!("/v1/subscribe/{}", user_id(keypair));
        // The server checks the timestamp against its own clock.
        #[allow(clippy::disallowed_methods)]
        let timestamp = now() as i64;
        let signature = AuthCore::sign_request(
            &AuthRequest {
                method: Method::GET.as_str(),
                target: &target,
                body: &[],
                swap_id: "",
                timestamp,
            },
            keypair,
        );
        let base = self.base_url.replacen("http", "ws", 1);
        Ok(format!(
            "{base}{target}?{IDENTITY_PUBKEY_HEADER}={}&{TIMESTAMP_HEADER}={timestamp}&{SIGNATURE_HEADER}={}",
            hex::encode(pubkey.serialize()),
            hex::encode(signature.as_ref()),
        ))
    }

    /// Fetches server info: protocol version, network, and per-chain policies
    /// (amount limits, confirmation requirements, swap_fee rates).
    pub async fn get_info(&self) -> Result<InfoResponse, ClientError> {
        let resp = self.request(Method::GET, "/v1/info").send().await?;
        json(check(resp).await?).await
    }

    /// Initiates a swap, with the integrator's JWT for it when the request
    /// names an integrator. The server may cancel the swap right after
    /// creation; the actual state is discovered via [`HttpClient::get_swap`].
    pub async fn create_swap(
        &self,
        req: &CreateSwapRequest,
        integrator_jwt: Option<&str>,
    ) -> Result<(), ClientError> {
        let path = "/v1/swap";
        let body = serde_json::to_vec(req)?;
        let headers = self.prepare_headers(
            &req.swap_id.to_string(),
            &Method::POST,
            path,
            &body,
            self.identity()?,
        )?;

        let mut request = self
            .request(Method::POST, path)
            .headers(headers)
            .header(CONTENT_TYPE, "application/json")
            .body(body);
        if let Some(jwt) = integrator_jwt {
            request = request.header(INTEGRATOR_JWT_HEADER, jwt);
        }
        check(request.send().await?).await?;
        Ok(())
    }

    /// Polls the current state of a swap. Convert the response to a typed
    /// [`SwapIn`](crate::swap_in::SwapIn) via [`TryFrom`].
    pub async fn get_swap(&self, swap_id: Uuid) -> Result<SwapState, ClientError> {
        let path = format!("/v1/swap/{swap_id}");
        let headers = self.prepare_headers(
            &swap_id.to_string(),
            &Method::GET,
            &path,
            &[],
            self.identity()?,
        )?;

        let resp = self
            .request(Method::GET, &path)
            .headers(headers)
            .send()
            .await?;
        json(check(resp).await?).await
    }

    /// One page of this wallet's swaps, newest first.
    pub async fn list_swaps(&self, filter: &SwapFilter) -> Result<SwapListResponse, ClientError> {
        let path = "/v1/swap";
        let identity = self.identity()?;

        let mut request = self
            .request(Method::GET, path)
            .query(&filter.query(user_id(identity)))
            .build()?;
        let target = match request.url().query() {
            Some(query) => format!("{path}?{query}"),
            None => path.to_owned(),
        };
        let headers = self.prepare_headers("", &Method::GET, &target, &[], identity)?;
        request.headers_mut().extend(headers);

        let resp = self.http.execute(request).await?;
        json(check(resp).await?).await
    }

    /// Requests swap cancellation. The outcome is observed via
    /// [`HttpClient::get_swap`]: `Canceled` reveals the server's claim privkey
    /// for an immediate keypath refund of any deposit.
    pub async fn cancel(&self, swap_id: Uuid, req: &CancelRequest) -> Result<(), ClientError> {
        self.post_protected(swap_id, "/cancel", req).await
    }

    /// Reveals the user's refund privkey after the claim invoice was paid
    /// (swap-in only), letting the server claim cooperatively via the keypath
    /// instead of the preimage script path.
    pub async fn reveal_claim(
        &self,
        swap_id: Uuid,
        req: &RevealClaimRequest,
    ) -> Result<(), ClientError> {
        self.post_protected(swap_id, "/reveal/claim", req).await
    }

    /// Reveals the preimage off-chain (swap-out only) instead of claiming via
    /// the script path. The server settles the held invoice and exposes its
    /// refund privkey, letting the user finish with a cheap cooperative keypath
    /// claim. Reveal only after the opening tx has the required confirmations.
    pub async fn reveal_preimage(
        &self,
        swap_id: Uuid,
        req: &RevealPreimageRequest,
    ) -> Result<(), ClientError> {
        self.post_protected(swap_id, "/reveal/preimage", req).await
    }

    async fn post_protected(
        &self,
        swap_id: Uuid,
        path_suffix: &str,
        req: &impl serde::Serialize,
    ) -> Result<(), ClientError> {
        let body = serde_json::to_vec(req)?;
        let path = format!("/v1/swap/{swap_id}{path_suffix}");
        let headers = self.prepare_headers(
            &swap_id.to_string(),
            &Method::POST,
            &path,
            &body,
            self.identity()?,
        )?;

        let resp = self
            .request(Method::POST, &path)
            .headers(headers)
            .header(CONTENT_TYPE, "application/json")
            .body(body)
            .send()
            .await?;
        check(resp).await?;
        Ok(())
    }

    // Builds the exact auth payload the server verifies.
    fn prepare_headers(
        &self,
        swap_id: &str,
        method: &Method,
        target: &str,
        raw_body: &[u8],
        identity_keypair: &Keypair,
    ) -> Result<HeaderMap, ClientError> {
        // The server checks the timestamp against its own clock.
        #[allow(clippy::disallowed_methods)]
        let timestamp = now() as i64;
        let pubkey = identity_keypair.public_key();
        let signature = AuthCore::sign_request(
            &AuthRequest {
                method: method.as_str(),
                target,
                body: raw_body,
                swap_id,
                timestamp,
            },
            identity_keypair,
        );

        let mut headers = HeaderMap::new();
        headers.insert(
            IDENTITY_PUBKEY_HEADER,
            HeaderValue::from_str(&hex::encode(pubkey.serialize()))?,
        );
        headers.insert(
            TIMESTAMP_HEADER,
            HeaderValue::from_str(&timestamp.to_string())?,
        );
        headers.insert(
            SIGNATURE_HEADER,
            HeaderValue::from_str(&hex::encode(signature.as_ref()))?,
        );

        Ok(headers)
    }
}

async fn check(resp: reqwest::Response) -> Result<reqwest::Response, ClientError> {
    let status = resp.status();
    if status.is_success() {
        return Ok(resp);
    }

    #[derive(Deserialize)]
    struct ErrorBody {
        message: String,
        #[serde(default)]
        code: Option<String>,
    }

    let (message, code) = match json::<ErrorBody>(resp).await {
        Ok(body) => (body.message, body.code.and_then(|c| c.parse().ok())),
        Err(_) => (
            status
                .canonical_reason()
                .unwrap_or("unknown error")
                .to_string(),
            None,
        ),
    };
    Err(ClientError::Api {
        status: status.as_u16(),
        message,
        code,
    })
}

/// `resp`'s body as `T`, read up to [`MAX_RESPONSE_BYTES`] so that one answer
/// cannot exhaust the client's memory. A body that does not parse fails as
/// transport, as `reqwest`'s own decoding does.
async fn json<T: DeserializeOwned>(resp: reqwest::Response) -> Result<T, ClientError> {
    let mut body = Vec::new();
    let mut chunks = resp.bytes_stream();
    while let Some(chunk) = chunks.next().await {
        let chunk = chunk?;
        if body.len() + chunk.len() > MAX_RESPONSE_BYTES {
            return Err(ClientError::Transport(format!(
                "response over {MAX_RESPONSE_BYTES} bytes"
            )));
        }
        body.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&body)
        .map_err(|e| ClientError::Transport(format!("error decoding response body: {e}")))
}

#[cfg(test)]
mod tests {
    use std::{
        collections::HashMap,
        io::{Read, Write},
        net::{TcpListener, TcpStream},
        time::Duration,
    };

    use anyswap_core::{
        api::Pagination,
        types::{Chain, SwapNetwork},
    };
    use bitcoin::{
        hashes::{Hash, sha256},
        secp256k1::{SecretKey, schnorr::Signature},
    };

    use super::*;
    use crate::wallet::SwapWalletExt;

    struct RecordedRequest {
        method: String,
        path: String,
        headers: HashMap<String, String>,
        body: Vec<u8>,
    }

    fn test_keypair() -> Keypair {
        let secret = SecretKey::from_slice(&[1; 32]).unwrap();
        Keypair::from_secret_key(anyswap_core::secp(), &secret)
    }

    fn read_request(stream: &mut TcpStream) -> RecordedRequest {
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();

        let mut data = Vec::new();
        let mut buf = [0; 1024];
        let header_end = loop {
            let n = stream.read(&mut buf).unwrap();
            assert!(n > 0, "client closed connection before sending headers");
            data.extend_from_slice(&buf[..n]);

            if let Some(pos) = data.windows(4).position(|window| window == b"\r\n\r\n") {
                break pos;
            }
        };

        let headers = String::from_utf8(data[..header_end].to_vec()).unwrap();
        let content_length = headers
            .lines()
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case("content-length")
                    .then(|| value.trim().parse::<usize>().unwrap())
            })
            .unwrap_or(0);
        let body_start = header_end + 4;
        let total_len = body_start + content_length;

        while data.len() < total_len {
            let n = stream.read(&mut buf).unwrap();
            assert!(n > 0, "client closed connection before sending body");
            data.extend_from_slice(&buf[..n]);
        }

        let mut lines = headers.lines();
        let request_line = lines.next().unwrap();
        let mut request_parts = request_line.split_whitespace();
        let method = request_parts.next().unwrap().to_string();
        let path = request_parts.next().unwrap().to_string();
        let headers = lines
            .filter_map(|line| {
                let (name, value) = line.split_once(':')?;
                Some((name.to_ascii_lowercase(), value.trim().to_string()))
            })
            .collect();

        RecordedRequest {
            method,
            path,
            headers,
            body: data[body_start..total_len].to_vec(),
        }
    }

    fn auth_header<'a>(headers: &'a HashMap<String, String>, name: &str) -> &'a str {
        headers.get(name).map(String::as_str).unwrap()
    }

    fn signature_and_timestamp(headers: &HeaderMap) -> (Signature, i64) {
        let signature_hex = headers.get(SIGNATURE_HEADER).unwrap().to_str().unwrap();
        let timestamp = headers.get(TIMESTAMP_HEADER).unwrap().to_str().unwrap();

        (
            Signature::from_slice(&hex::decode(signature_hex).unwrap()).unwrap(),
            timestamp.parse().unwrap(),
        )
    }

    #[test]
    fn prepare_headers_signs_the_target_including_its_query() {
        let client = HttpClient::new("http://localhost:8083", None).unwrap();
        let keypair = test_keypair();
        let pubkey = keypair.public_key();
        let target = "/v1/swap?user_id=alice&limit=20";

        let headers = client
            .prepare_headers("", &Method::GET, target, &[], &keypair)
            .unwrap();
        let (signature, timestamp) = signature_and_timestamp(&headers);
        let signed = AuthRequest {
            method: Method::GET.as_str(),
            target,
            body: &[],
            swap_id: "",
            timestamp,
        };

        assert!(AuthCore::validate_signature(
            &AuthCore::request_digest(&signed, &pubkey),
            &signature,
            &pubkey
        ));

        let widened = AuthRequest {
            target: "/v1/swap?user_id=alice&limit=500",
            ..signed
        };
        assert!(!AuthCore::validate_signature(
            &AuthCore::request_digest(&widened, &pubkey),
            &signature,
            &pubkey
        ));
    }

    #[test]
    fn prepare_headers_sets_verifiable_signature() {
        let client = HttpClient::new("http://localhost:8083", None).unwrap();
        let keypair = test_keypair();
        let pubkey = keypair.public_key();

        let headers = client
            .prepare_headers("swap-1", &Method::GET, "/v1/swap/swap-1", &[], &keypair)
            .unwrap();

        assert_eq!(
            headers.get(IDENTITY_PUBKEY_HEADER).unwrap(),
            hex::encode(pubkey.serialize()).as_str()
        );
        let (signature, timestamp) = signature_and_timestamp(&headers);
        assert!(timestamp > 0);

        let signed = AuthRequest {
            method: Method::GET.as_str(),
            target: "/v1/swap/swap-1",
            body: &[],
            swap_id: "swap-1",
            timestamp,
        };

        assert!(AuthCore::validate_signature(
            &AuthCore::request_digest(&signed, &pubkey),
            &signature,
            &pubkey
        ));
    }

    #[tokio::test]
    async fn create_swap_signature_verifies_against_body_swap_id() {
        let swap_id = Uuid::from_u128(0x1234567890abcdef1234567890abcdef);
        let (wallet, _) = Wallet::generate(SwapNetwork::Regtest).unwrap();
        let pubkey =
            Keypair::from_secret_key(anyswap_core::secp(), &wallet.identity_privkey().unwrap())
                .public_key();
        let req = CreateSwapRequest {
            protocol_version: "3.0.0".into(),
            swap_id,
            user_id: sha256::Hash::hash(&pubkey.serialize()).to_string(),
            source_chain: Some(Chain::Bitcoin),
            source_asset_id: Some(anyswap_core::types::NATIVE_ASSET.to_string()),
            dest_chain: None,
            dest_asset_id: None,
            receive_amount: 10_000,
            send_amount: 11_000,
            quote_id: None,
            claim_invoice: Some("lnbc1test".to_string()),
            source_refund_pubkey: Some(hex::encode(pubkey.serialize())),
            source_blinding_pubkey: None,
            dest_claim_pubkey: None,
            dest_blinding_pubkey: None,
            user_claim_address: None,
            user_refund_address: None,
            payment_hash: None,
            integrator_id: None,
            claim_fee_rate: None,
        };
        let expected_body = serde_json::to_vec(&req).unwrap();
        let expected_user_id = req.user_id.clone();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base_url = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let request = read_request(&mut stream);

            assert_eq!(request.method, Method::POST.as_str());
            assert_eq!(request.path, "/v1/swap");
            assert_eq!(request.body, expected_body);

            let auth_params = anyswap_core::auth::AuthParams::from_fields(
                auth_header(&request.headers, IDENTITY_PUBKEY_HEADER),
                auth_header(&request.headers, TIMESTAMP_HEADER),
                auth_header(&request.headers, SIGNATURE_HEADER),
            )
            .unwrap();
            assert!(AuthCore::validate_pubkey(
                &auth_params.pubkey,
                &expected_user_id
            ));

            let signed = AuthRequest {
                method: Method::POST.as_str(),
                target: &request.path,
                body: &request.body,
                swap_id: &swap_id.to_string(),
                timestamp: auth_params.timestamp,
            };
            assert!(AuthCore::validate_signature(
                &AuthCore::request_digest(&signed, &auth_params.pubkey),
                &auth_params.signature,
                &auth_params.pubkey
            ));

            let wrong_swap_id = AuthRequest {
                swap_id: "",
                ..signed
            };
            assert!(!AuthCore::validate_signature(
                &AuthCore::request_digest(&wrong_swap_id, &auth_params.pubkey),
                &auth_params.signature,
                &auth_params.pubkey
            ));

            stream
                .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\n\r\n")
                .unwrap();
        });

        let client = HttpClient::new(&base_url, Some(&wallet)).unwrap();
        let result = client.create_swap(&req, None).await;
        let server_result = server.join();

        assert!(result.is_ok(), "{result:?}");
        server_result.unwrap();
    }

    #[tokio::test]
    async fn list_swaps_sends_the_filter_for_this_wallet_with_lists_joined() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base_url = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let request = read_request(&mut stream);
            let body =
                br#"{"swaps":[],"pagination":{"total":0,"limit":20,"offset":0,"has_next":false}}"#;
            let head = format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\n\r\n", body.len());
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(body).unwrap();
            request.path
        });

        let (wallet, _) = Wallet::generate(SwapNetwork::Regtest).unwrap();
        let client = HttpClient::new(&base_url, Some(&wallet)).unwrap();
        let filter = SwapFilter {
            swap_type: Some(SwapType::SwapIn),
            status: vec!["Claimed".into(), "Refunded".into()],
            min_amount: Some(10_000),
            ..SwapFilter::default()
        };
        client.list_swaps(&filter).await.unwrap();

        assert_eq!(
            server.join().unwrap(),
            format!(
                "/v1/swap?user_id={}&limit=20&offset=0&swap_type=SwapIn&status=Claimed%2CRefunded\
                 &min_amount=10000",
                wallet.user_id().unwrap()
            )
        );
    }

    #[test]
    fn subscribe_url_signs_the_subscribe_path_in_its_query() {
        let (wallet, _) = Wallet::generate(SwapNetwork::Regtest).unwrap();
        let client = HttpClient::new("https://anyswap.example/", Some(&wallet)).unwrap();

        let url = client.subscribe_url().unwrap();

        let target = format!("/v1/subscribe/{}", wallet.user_id().unwrap());
        let (base, query) = url.split_once('?').unwrap();
        assert_eq!(base, format!("wss://anyswap.example{target}"));
        let auth = anyswap_core::auth::AuthParams::from_query_params(query).unwrap();
        assert!(AuthCore::validate_pubkey(
            &auth.pubkey,
            &wallet.user_id().unwrap()
        ));
        let signed = AuthRequest {
            method: Method::GET.as_str(),
            target: &target,
            body: &[],
            swap_id: "",
            timestamp: auth.timestamp,
        };
        assert!(AuthCore::validate_signature(
            &AuthCore::request_digest(&signed, &auth.pubkey),
            &auth.signature,
            &auth.pubkey
        ));
    }

    #[tokio::test]
    async fn get_info_sends_no_auth_even_with_a_wallet() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base_url = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let request = read_request(&mut stream);
            stream
                .write_all(b"HTTP/1.1 503 Service Unavailable\r\ncontent-length: 0\r\n\r\n")
                .unwrap();
            request
        });

        let (wallet, _) = Wallet::generate(SwapNetwork::Regtest).unwrap();
        let client = HttpClient::new(&base_url, Some(&wallet)).unwrap();
        let _ = client.get_info().await;

        let request = server.join().unwrap();
        assert_eq!(request.path, "/v1/info");
        for header in [IDENTITY_PUBKEY_HEADER, TIMESTAMP_HEADER, SIGNATURE_HEADER] {
            assert!(!request.headers.contains_key(header), "{header}");
        }
    }

    #[tokio::test]
    async fn refuses_a_response_over_the_size_limit() {
        let page = SwapListResponse {
            swaps: Vec::new(),
            pagination: Pagination {
                total: 0,
                limit: 100,
                offset: 0,
                has_next: false,
            },
        };
        let mut body = serde_json::to_vec(&page).unwrap();
        body.resize(MAX_RESPONSE_BYTES + 1, b' ');

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base_url = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            read_request(&mut stream);
            let head = format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\n\r\n", body.len());
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
        });

        let (wallet, _) = Wallet::generate(SwapNetwork::Regtest).unwrap();
        let client = HttpClient::new(&base_url, Some(&wallet)).unwrap();
        let result = client.list_swaps(&SwapFilter::default()).await;
        server.join().unwrap();

        assert!(
            matches!(&result, Err(ClientError::Transport(message)) if message.contains("over")),
            "{result:?}"
        );
    }

    #[tokio::test]
    async fn fails_a_request_unanswered_past_its_timeout() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base_url = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            read_request(&mut stream);
            stream
        });

        let client = HttpClient::new(&base_url, None)
            .unwrap()
            .with_timeout(Duration::from_millis(200));
        let result = tokio::time::timeout(Duration::from_secs(5), client.get_info()).await;
        let _open = server.join().unwrap();

        assert!(
            matches!(&result, Ok(Err(ClientError::Transport(_)))),
            "{result:?}"
        );
    }
}
