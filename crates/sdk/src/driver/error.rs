use anyswap_core::{
    PROTOCOL_VERSION,
    api::ErrorCode,
    transaction::TxError,
    types::{Chain, SwapNetwork, SwapType},
};
use serde::Serialize;
use thiserror::Error;
use uuid::Uuid;

use super::{chain::ChainError, integrator::IntegratorError, record::StoreError};
use crate::{client::ClientError, swap_script::ScriptError, utxo::UtxoError};

#[derive(Clone, Debug, Error)]
pub enum DriverError {
    #[error(transparent)]
    Chain(#[from] ChainError),

    #[error("server: {0}")]
    Server(#[from] ClientError),

    #[error(transparent)]
    Store(#[from] StoreError),

    #[error("destination: {0}")]
    Destination(String),

    #[error(transparent)]
    Integrator(#[from] IntegratorError),

    #[error("wallet: {0}")]
    Wallet(String),

    #[error("refused: {0}")]
    Refused(#[from] Refusal),

    #[error(transparent)]
    Tx(#[from] TxError),

    #[error(transparent)]
    Utxo(#[from] UtxoError),

    #[error("chain {0} is not configured")]
    ChainNotConfigured(Chain),

    #[error("chain {0} config: {1}")]
    InvalidChainConfig(Chain, &'static str),

    #[error("swap {0} is not in the store")]
    Unknown(Uuid),

    #[error("the record of swap {0} has no {1}")]
    MissingField(Uuid, String),

    #[error("the record of swap {0} is version {1}, which this SDK does not drive")]
    RecordVersion(Uuid, u32),

    #[error("swap type {0} is not driven")]
    Unsupported(SwapType),

    #[error("the server holds no signed request for swap {0}")]
    Unsigned(Uuid),

    #[error("the signed request of swap {0} does not verify")]
    BadSignature(Uuid),

    #[error("the swap type does not match")]
    WrongSwapType,

    #[error("the quote is invalid: {0}")]
    InvalidQuote(&'static str),

    #[error("the server offers no quote: {0}")]
    NotQuotable(&'static str),

    #[error("amount outside {min}..={max}")]
    AmountOutOfRange { min: u64, max: u64 },

    #[error("cannot bump: {0}")]
    NotBumpable(&'static str),

    /// The server is on an earlier minor version than this SDK.
    #[error("server version {0} is earlier than this SDK's {sdk}", sdk = PROTOCOL_VERSION)]
    UnsupportedVersion(String),
}

impl DriverError {
    /// Chain or server unreachable, or the server asking to slow down: the
    /// next pass sees the same world. Anything else means nothing may act
    /// before it is understood.
    pub fn retryable(&self) -> bool {
        match self {
            Self::Chain(_) | Self::Server(ClientError::Transport(_)) => true,
            Self::Server(ClientError::Api { status, .. }) => *status == 429 || *status >= 500,
            _ => false,
        }
    }

    /// What to handle the failure by: the server's code when it answered with
    /// one, otherwise what failed.
    pub fn code(&self) -> DriverErrorCode {
        match self {
            Self::Server(e) => match e {
                ClientError::Api {
                    code: Some(code), ..
                } => (*code).into(),
                ClientError::Api { status, .. } if *status < 500 => DriverErrorCode::BadRequest,
                ClientError::Api { .. } | ClientError::Header(_) | ClientError::Json(_) => {
                    DriverErrorCode::Internal
                }
                ClientError::Transport(_) => DriverErrorCode::Transport,
                ClientError::MissingPrivateKey => DriverErrorCode::Wallet,
            },
            Self::Chain(_) => DriverErrorCode::Chain,
            Self::Store(_) | Self::RecordVersion(..) => DriverErrorCode::Store,
            Self::Wallet(_) => DriverErrorCode::Wallet,
            Self::Destination(_) => DriverErrorCode::Destination,
            Self::Integrator(_) => DriverErrorCode::Integrator,
            Self::Refused(refusal) => match refusal {
                Refusal::InvoiceUnreadable(_) => DriverErrorCode::InvoiceUnreadable,
                Refusal::InvoiceNetwork { .. } => DriverErrorCode::InvoiceNetwork,
                Refusal::InvoiceAmount { .. } => DriverErrorCode::InvoiceAmount,
                Refusal::InvoiceExpiry { .. } => DriverErrorCode::InvoiceExpiry,
                _ => DriverErrorCode::Refused,
            },
            Self::Unsigned(_) => DriverErrorCode::Unsigned,
            Self::BadSignature(_) => DriverErrorCode::BadSignature,
            Self::ChainNotConfigured(_) => DriverErrorCode::ChainNotConfigured,
            Self::InvalidChainConfig(..) => DriverErrorCode::Invalid,
            Self::Unknown(_) => DriverErrorCode::UnknownSwap,
            Self::Unsupported(_) => DriverErrorCode::Unsupported,
            Self::WrongSwapType => DriverErrorCode::WrongSwapType,
            Self::InvalidQuote(_) => DriverErrorCode::InvalidQuote,
            Self::NotQuotable(_) => DriverErrorCode::NotQuotable,
            Self::AmountOutOfRange { .. } => DriverErrorCode::AmountOutOfRange,
            Self::NotBumpable(_) => DriverErrorCode::NotBumpable,
            Self::UnsupportedVersion(_) => DriverErrorCode::UnsupportedVersion,
            Self::Tx(_) | Self::Utxo(_) | Self::MissingField(..) => DriverErrorCode::Internal,
        }
    }

    /// The status the server answered with, when it answered.
    pub fn http_status(&self) -> Option<u16> {
        match self {
            Self::Server(ClientError::Api { status, .. }) => Some(*status),
            _ => None,
        }
    }
}

/// The kind of a `DriverError`. The server's codes keep the server's names;
/// the rest name what failed on this side. `Internal` is a fault on the
/// server, or on this side what should never happen; `Invalid` a bad argument,
/// such as a chain config, or one a binding cannot convert.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum DriverErrorCode {
    Internal,
    BadRequest,
    NotImplemented,
    QuoteExpired,
    SwapNotFound,
    SwapAlreadyExists,
    TransitionRejected,
    PolicyError,
    TooManyConnections,
    Unavailable,
    Forbidden,
    PayloadTooLarge,
    InsufficientLiquidity,
    UnsupportedVersion,
    InvalidIntegratorJwt,
    Transport,
    Chain,
    Store,
    Wallet,
    Destination,
    /// The integrator failed to give a JWT or terms.
    Integrator,
    Refused,
    InvoiceUnreadable,
    InvoiceNetwork,
    InvoiceAmount,
    InvoiceExpiry,
    Unsigned,
    BadSignature,
    ChainNotConfigured,
    UnknownSwap,
    Unsupported,
    WrongSwapType,
    InvalidQuote,
    NotQuotable,
    AmountOutOfRange,
    NotBumpable,
    Invalid,
}

impl From<ErrorCode> for DriverErrorCode {
    fn from(code: ErrorCode) -> Self {
        match code {
            ErrorCode::Internal => Self::Internal,
            ErrorCode::BadRequest => Self::BadRequest,
            ErrorCode::NotImplemented => Self::NotImplemented,
            ErrorCode::QuoteExpired => Self::QuoteExpired,
            ErrorCode::SwapNotFound => Self::SwapNotFound,
            ErrorCode::SwapAlreadyExists => Self::SwapAlreadyExists,
            ErrorCode::TransitionRejected => Self::TransitionRejected,
            ErrorCode::PolicyError => Self::PolicyError,
            ErrorCode::TooManyConnections => Self::TooManyConnections,
            ErrorCode::Unavailable => Self::Unavailable,
            ErrorCode::Forbidden => Self::Forbidden,
            ErrorCode::PayloadTooLarge => Self::PayloadTooLarge,
            ErrorCode::InsufficientLiquidity => Self::InsufficientLiquidity,
            ErrorCode::UnsupportedVersion => Self::UnsupportedVersion,
            ErrorCode::InvalidIntegratorJwt => Self::InvalidIntegratorJwt,
        }
    }
}

impl From<ScriptError> for DriverError {
    fn from(e: ScriptError) -> Self {
        Self::Refused(e.into())
    }
}

/// An acceptance check the server's copy of a swap failed.
#[derive(Clone, Debug, PartialEq, Error)]
pub enum Refusal {
    #[error("the server is on {found}, this wallet on {expected}")]
    Network {
        expected: SwapNetwork,
        found: SwapNetwork,
    },

    /// The server's copy of the swap names another protocol version than the
    /// request.
    #[error("protocol version {found}, asked {expected}")]
    ProtocolVersion { expected: String, found: String },

    #[error("swap type {0}")]
    SwapType(SwapType),

    #[error("swap id {0}")]
    SwapId(Uuid),

    #[error("chain {0}")]
    Chain(Chain),

    #[error("asset {0}")]
    Asset(String),

    #[error("receive amount {found}, asked {expected}")]
    ReceiveAmount { expected: u64, found: u64 },

    #[error(
        "send amount {found} as {receive_amount} + {base_fee} + {service_fee}, asked {expected}"
    )]
    SendAmount {
        expected: u64,
        found: u64,
        receive_amount: u64,
        base_fee: u64,
        service_fee: u64,
    },

    #[error("script: {0}")]
    Script(String),

    #[error("address: {0}")]
    Address(String),

    #[error("blinding pubkey")]
    BlindingPubkey,

    #[error("our pubkey")]
    OurPubkey,

    #[error("claim invoice differs from the one submitted")]
    ClaimInvoice,

    #[error("payment hash")]
    PaymentHash,

    #[error("invoice: {0}")]
    Invoice(String),

    /// The SwapIn's invoice is not a BOLT11 invoice, or one no other check can
    /// read.
    #[error("invoice: {0}")]
    InvoiceUnreadable(String),

    /// The SwapIn's invoice is on another network than the quote.
    #[error("invoice is on {found}, the quote on {expected}")]
    InvoiceNetwork {
        expected: SwapNetwork,
        found: SwapNetwork,
    },

    /// The SwapIn's invoice is not for the quote's `receive_amount`, in msat;
    /// `found` is `None` when it names no amount.
    #[error("invoice is for {}, the quote for {expected} msat", msat(.found))]
    InvoiceAmount { expected: u64, found: Option<u64> },

    /// The SwapIn's invoice expires in `left` seconds, within the `needed` a
    /// deposit takes to confirm.
    #[error("invoice expires in {left} s, within the {needed} s a deposit takes to confirm")]
    InvoiceExpiry { left: u64, needed: u64 },

    #[error("csv {csv} outside {min}..={max}")]
    Csv { csv: u32, min: u32, max: u32 },

    #[error(
        "funding timeout {funding_timeout} s and {confirm} s to confirm outlast the server's wait of {await_opening_tx} s"
    )]
    FundingTimeout {
        funding_timeout: u64,
        confirm: u64,
        await_opening_tx: u64,
    },

    #[error("wallet: {0}")]
    Wallet(String),

    #[error("Liquid is not configured")]
    LiquidNotConfigured,

    #[error("malformed: {0}")]
    Malformed(String),
}

impl From<ScriptError> for Refusal {
    fn from(e: ScriptError) -> Self {
        match e {
            ScriptError::LiquidNotConfigured => Self::LiquidNotConfigured,
            ScriptError::UnexpectedAsset { found, .. } => Self::Asset(found),
            ScriptError::MissingField(_) => Self::BlindingPubkey,
            ScriptError::Wallet(e) => Self::Wallet(e),
            ScriptError::Script(e) => Self::Script(e),
        }
    }
}

fn msat(amount: &Option<u64>) -> String {
    amount.map_or_else(|| "no amount".to_owned(), |msat| format!("{msat} msat"))
}
