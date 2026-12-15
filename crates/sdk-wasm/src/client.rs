//! The server client: the driver's `ServerClient`, and the calls an app makes
//! itself, such as reading the server's terms.

use std::time::Duration;

use anyswap_sdk::{
    api::{
        CancelRequest, CreateSwapRequest, ErrorCode, InfoResponse, RevealClaimRequest,
        RevealPreimageRequest, SwapListResponse, SwapState,
    },
    client::{ClientError, DEFAULT_TIMEOUT, HttpClient, SwapFilter},
    codec::parse_uuid,
};
use tsify::{Ts, Tsify};
use uuid::Uuid;
use wasm_bindgen::prelude::*;

use crate::{js, wallet::Wallet};

#[wasm_bindgen(typescript_custom_section)]
const ANYSWAP_ERROR: &str = r#"
/**
 * What an `AnySwapClient` call failed with: an `Error` whose `status` is the
 * HTTP status the server answered with and `code` its error code, both
 * `undefined` when the failure is not an answer from the server. A
 * `ServerClient` of your own throws the same to tell the driver which is
 * which. It is no class, so tell one apart with `isAnySwapError`, not
 * `instanceof`.
 */
export interface AnySwapError extends Error {
  readonly name: "AnySwapError";
  readonly status: number | undefined;
  readonly code: ErrorCode | undefined;
}
"#;

/// What an `AnySwapClient` call failed with. It reaches the page as a
/// JavaScript `Error` named `AnySwapError`, with the fields declared above.
pub struct AnySwapError {
    message: String,
    status: Option<u16>,
    code: Option<ErrorCode>,
}

impl From<ClientError> for AnySwapError {
    fn from(e: ClientError) -> Self {
        match e {
            ClientError::Api {
                status,
                message,
                code,
            } => Self {
                message,
                status: Some(status),
                code,
            },
            e => Self::from(e.to_string()),
        }
    }
}

/// A failure on this side, such as a bad argument.
impl From<String> for AnySwapError {
    fn from(message: String) -> Self {
        Self {
            message,
            status: None,
            code: None,
        }
    }
}

impl From<AnySwapError> for JsValue {
    fn from(e: AnySwapError) -> Self {
        let error = js_sys::Error::new(&e.message);
        error.set_name("AnySwapError");
        let fields = [
            ("status", e.status.map_or(JsValue::UNDEFINED, JsValue::from)),
            // A unit variant serializes to its name, which cannot fail.
            (
                "code",
                e.code.map_or(JsValue::UNDEFINED, |code| {
                    js::to_js(&code).unwrap_or_default()
                }),
            ),
        ];
        for (key, value) in fields {
            // A data property on a fresh `Error` is always settable.
            let _ = js_sys::Reflect::set(&error, &key.into(), &value);
        }
        error.into()
    }
}

/// Whether `e` is an `AnySwapError`; narrows it in a `catch`.
#[wasm_bindgen(js_name = isAnySwapError, unchecked_return_type = "e is AnySwapError")]
pub fn is_anyswap_error(e: &JsValue) -> bool {
    e.dyn_ref::<js_sys::Error>()
        .is_some_and(|error| error.name() == "AnySwapError")
}

fn swap_id(swap_id: &str) -> Result<Uuid, AnySwapError> {
    parse_uuid(swap_id).map_err(|e| AnySwapError::from(e.to_string()))
}

fn typed<T: Tsify + serde::Serialize>(value: &T) -> Result<Ts<T>, AnySwapError> {
    Ok(js::typed(value)?)
}

fn rust<T: Tsify + serde::de::DeserializeOwned>(
    value: Ts<T>,
    what: &str,
) -> Result<T, AnySwapError> {
    Ok(js::rust(value, what)?)
}

/// HTTP client for the AnySwap server: the driver's `ServerClient`. Bodies are
/// the API's JSON objects as they are, amounts as decimal strings. The server
/// takes a swap's calls only when the wallet's identity key signs them, so
/// only `getInfo` works before `withWallet`.
#[wasm_bindgen]
pub struct AnySwapClient {
    url: String,
    timeout: Duration,
    inner: HttpClient,
}

impl AnySwapClient {
    fn build(
        url: &str,
        timeout: Duration,
        wallet: Option<&Wallet>,
    ) -> Result<AnySwapClient, AnySwapError> {
        let inner = HttpClient::new(url, wallet.map(Wallet::inner))
            .map_err(|e| AnySwapError::from(e.to_string()))?
            .with_timeout(timeout);
        Ok(AnySwapClient {
            url: url.into(),
            timeout,
            inner,
        })
    }
}

#[wasm_bindgen]
impl AnySwapClient {
    /// A client for the server at `url` that signs nothing. `timeout` is how
    /// long a request may go unanswered, in seconds, 30 without one.
    #[wasm_bindgen(constructor)]
    pub fn new(url: &str, timeout: Option<f64>) -> Result<AnySwapClient, AnySwapError> {
        Self::build(url, js::timeout(timeout, DEFAULT_TIMEOUT)?, None)
    }

    /// A client for the same server and timeout that signs with `wallet`'s
    /// identity key. This one stays as it is.
    #[wasm_bindgen(js_name = withWallet)]
    pub fn with_wallet(&self, wallet: &Wallet) -> Result<AnySwapClient, AnySwapError> {
        Self::build(&self.url, self.timeout, Some(wallet))
    }

    /// The server's terms: its policy, its base fee estimates, and the
    /// `quote_id` that locks them for `quote_ttl` seconds.
    #[wasm_bindgen(js_name = getInfo)]
    pub async fn get_info(&self) -> Result<Ts<InfoResponse>, AnySwapError> {
        typed(&self.inner.get_info().await?)
    }

    /// Sends `integratorJwt`, when there is one, in the
    /// `X-Anyswap-Integrator-Jwt` header.
    #[wasm_bindgen(js_name = createSwap)]
    pub async fn create_swap(
        &self,
        body: Ts<CreateSwapRequest>,
        #[wasm_bindgen(js_name = integratorJwt)] integrator_jwt: Option<String>,
    ) -> Result<(), AnySwapError> {
        Ok(self
            .inner
            .create_swap(&rust(body, "request")?, integrator_jwt.as_deref())
            .await?)
    }

    #[wasm_bindgen(js_name = getSwap)]
    pub async fn get_swap(
        &self,
        #[wasm_bindgen(js_name = swapId)] swap_id: String,
    ) -> Result<Ts<SwapState>, AnySwapError> {
        typed(&self.inner.get_swap(self::swap_id(&swap_id)?).await?)
    }

    /// One page of this wallet's swaps, newest first; `{}` is the first 20.
    #[wasm_bindgen(js_name = listSwaps)]
    pub async fn list_swaps(
        &self,
        filter: Ts<SwapFilter>,
    ) -> Result<Ts<SwapListResponse>, AnySwapError> {
        typed(&self.inner.list_swaps(&rust(filter, "filter")?).await?)
    }

    pub async fn cancel(
        &self,
        #[wasm_bindgen(js_name = swapId)] swap_id: String,
        body: Ts<CancelRequest>,
    ) -> Result<(), AnySwapError> {
        let body = rust(body, "request")?;
        Ok(self.inner.cancel(self::swap_id(&swap_id)?, &body).await?)
    }

    #[wasm_bindgen(js_name = revealClaim)]
    pub async fn reveal_claim(
        &self,
        #[wasm_bindgen(js_name = swapId)] swap_id: String,
        body: Ts<RevealClaimRequest>,
    ) -> Result<(), AnySwapError> {
        let body = rust(body, "request")?;
        Ok(self
            .inner
            .reveal_claim(self::swap_id(&swap_id)?, &body)
            .await?)
    }

    #[wasm_bindgen(js_name = revealPreimage)]
    pub async fn reveal_preimage(
        &self,
        #[wasm_bindgen(js_name = swapId)] swap_id: String,
        body: Ts<RevealPreimageRequest>,
    ) -> Result<(), AnySwapError> {
        let body = rust(body, "request")?;
        Ok(self
            .inner
            .reveal_preimage(self::swap_id(&swap_id)?, &body)
            .await?)
    }

    /// The URL of the server's WebSocket for this wallet's swaps, signed now.
    /// The server refuses a signature that has aged, so open a new one with
    /// every connection.
    #[wasm_bindgen(js_name = subscribeUrl)]
    pub fn subscribe_url(&self) -> Result<String, AnySwapError> {
        Ok(self.inner.subscribe_url()?)
    }
}
