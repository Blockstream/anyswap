//! The server client the driver runs on, the calls an app makes itself, such
//! as reading the server's terms, and the server's WebSocket.

use std::{sync::Arc, time::Duration};

use anyswap_sdk::{
    api::{
        CancelRequest, CreateSwapRequest, ErrorCode, InfoResponse, RevealClaimRequest,
        RevealPreimageRequest, SwapListResponse, SwapState,
    },
    client::{ClientError, DEFAULT_TIMEOUT, HttpClient, SwapFilter},
    codec::parse_uuid,
};
use uuid::Uuid;

use crate::{failed, rt, wallet::Wallet};

/// What an `AnySwapClient` call failed with: `status` is the HTTP status the
/// server answered with and `code` its error code, both none when the failure
/// is not an answer from the server. What has no class of its own, a wallet,
/// context, Esplora or free function failure, comes as one with a message
/// alone.
#[derive(Debug, thiserror::Error, uniffi::Object)]
#[uniffi::export(Debug, Display)]
#[error("{message}")]
pub struct AnySwapError {
    message: String,
    status: Option<u16>,
    code: Option<ErrorCode>,
}

#[uniffi::export]
impl AnySwapError {
    pub fn message(&self) -> String {
        self.message.clone()
    }

    pub fn status(&self) -> Option<u16> {
        self.status
    }

    pub fn code(&self) -> Option<ErrorCode> {
        self.code
    }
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

fn client_error(e: ClientError) -> Arc<AnySwapError> {
    Arc::new(e.into())
}

fn swap_id(swap_id: &str) -> Result<Uuid, Arc<AnySwapError>> {
    parse_uuid(swap_id).map_err(failed)
}

/// HTTP client for the AnySwap server, the one a `Driver` runs on. The server
/// takes a swap's calls only when the wallet's identity key signs them, so
/// only `getInfo` works before `withWallet`.
#[derive(uniffi::Object)]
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
    ) -> Result<Arc<Self>, Arc<AnySwapError>> {
        let inner = HttpClient::new(url, wallet.map(Wallet::inner))
            .map_err(failed)?
            .with_timeout(timeout);
        Ok(Arc::new(Self {
            url: url.into(),
            timeout,
            inner,
        }))
    }

    pub(crate) fn inner(&self) -> &HttpClient {
        &self.inner
    }
}

#[uniffi::export]
impl AnySwapClient {
    /// A client for the server at `url` that signs nothing. `timeout` is how
    /// long a request may go unanswered, in seconds, 30 without one.
    #[uniffi::constructor(default(timeout = None))]
    pub fn new(url: &str, timeout: Option<f64>) -> Result<Arc<Self>, Arc<AnySwapError>> {
        let timeout = crate::timeout(timeout, DEFAULT_TIMEOUT).map_err(failed)?;
        Self::build(url, timeout, None)
    }

    /// A client for the same server and timeout that signs with `wallet`'s
    /// identity key. This one stays as it is.
    pub fn with_wallet(&self, wallet: Arc<Wallet>) -> Result<Arc<Self>, Arc<AnySwapError>> {
        Self::build(&self.url, self.timeout, Some(&wallet))
    }

    /// The server's terms: its policy, its base fee estimates, and the
    /// `quoteId` that locks them for `quoteTtl` seconds.
    pub async fn get_info(&self) -> Result<InfoResponse, Arc<AnySwapError>> {
        let client = self.inner.clone();
        rt::run(async move { client.get_info().await })
            .await
            .map_err(client_error)
    }

    /// Sends `integratorJwt`, when there is one, in the
    /// `X-Anyswap-Integrator-Jwt` header.
    #[uniffi::method(default(integrator_jwt = None))]
    pub async fn create_swap(
        &self,
        body: CreateSwapRequest,
        integrator_jwt: Option<String>,
    ) -> Result<(), Arc<AnySwapError>> {
        let client = self.inner.clone();
        rt::run(async move { client.create_swap(&body, integrator_jwt.as_deref()).await })
            .await
            .map_err(client_error)
    }

    pub async fn get_swap(&self, swap_id: String) -> Result<SwapState, Arc<AnySwapError>> {
        let swap_id = self::swap_id(&swap_id)?;
        let client = self.inner.clone();
        rt::run(async move { client.get_swap(swap_id).await })
            .await
            .map_err(client_error)
    }

    /// One page of this wallet's swaps, newest first; an empty filter is the
    /// first 20.
    pub async fn list_swaps(
        &self,
        filter: SwapFilter,
    ) -> Result<SwapListResponse, Arc<AnySwapError>> {
        let client = self.inner.clone();
        rt::run(async move { client.list_swaps(&filter).await })
            .await
            .map_err(client_error)
    }

    pub async fn cancel(
        &self,
        swap_id: String,
        body: CancelRequest,
    ) -> Result<(), Arc<AnySwapError>> {
        let swap_id = self::swap_id(&swap_id)?;
        let client = self.inner.clone();
        rt::run(async move { client.cancel(swap_id, &body).await })
            .await
            .map_err(client_error)
    }

    pub async fn reveal_claim(
        &self,
        swap_id: String,
        body: RevealClaimRequest,
    ) -> Result<(), Arc<AnySwapError>> {
        let swap_id = self::swap_id(&swap_id)?;
        let client = self.inner.clone();
        rt::run(async move { client.reveal_claim(swap_id, &body).await })
            .await
            .map_err(client_error)
    }

    pub async fn reveal_preimage(
        &self,
        swap_id: String,
        body: RevealPreimageRequest,
    ) -> Result<(), Arc<AnySwapError>> {
        let swap_id = self::swap_id(&swap_id)?;
        let client = self.inner.clone();
        rt::run(async move { client.reveal_preimage(swap_id, &body).await })
            .await
            .map_err(client_error)
    }

    /// The URL of the server's WebSocket for this wallet's swaps, signed now.
    /// The server refuses a signature that has aged, so open a new one with
    /// every connection.
    pub fn subscribe_url(&self) -> Result<String, Arc<AnySwapError>> {
        self.inner.subscribe_url().map_err(client_error)
    }
}

/// The server's WebSocket as a push channel for `Driver.withSignals`: it
/// names the swaps worth reading sooner, and reconnects on the driver's next
/// wait when it drops.
#[derive(uniffi::Object)]
pub struct WebSocketSignals {
    client: HttpClient,
}

#[uniffi::export]
impl WebSocketSignals {
    /// Signals for `client`'s wallet; refused for a client without one.
    #[uniffi::constructor]
    pub fn new(client: Arc<AnySwapClient>) -> Result<Arc<Self>, Arc<AnySwapError>> {
        client.inner.subscribe_url().map_err(client_error)?;
        Ok(Arc::new(Self {
            client: client.inner.clone(),
        }))
    }
}

impl WebSocketSignals {
    pub(crate) fn client(&self) -> &HttpClient {
        &self.client
    }
}
