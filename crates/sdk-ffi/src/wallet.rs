use std::sync::Arc;

use anyswap_sdk::{
    auth::{AuthCore, AuthRequest},
    bitcoin::secp256k1::{Keypair, Secp256k1},
    codec,
    types::SwapNetwork,
    wallet::{SwapWallet, SwapWalletExt, Wallet as SdkWallet},
};
use bip39::Mnemonic;
use zeroize::Zeroizing;

use crate::{client::AnySwapError, failed};

/// The HD wallet every swap's keys and preimage come from. The driver signs
/// with them and `AnySwapClient` signs requests with its identity key, all
/// inside the SDK, so a caller keeps only the mnemonic. It holds no balance:
/// deposits go straight to the swap's address.
///
/// The BIP39 seed is domain-separated as
/// `HMAC-SHA512("anyswap/user-wallet/v2", seed)`, so no other BIP32 wallet on
/// the mnemonic shares a key with it. Every key role has its own hardened
/// branch `m/84'/COIN'/<branch>'`, and a swap's key is
/// `SHA-256(branch_secret || swap_id)` on it. `COIN` is 0 on mainnet, 1
/// otherwise.
#[derive(uniffi::Object)]
pub struct Wallet {
    inner: SdkWallet,
}

#[uniffi::export]
impl Wallet {
    /// Restores the wallet of a BIP39 `mnemonic` on `network`. The mnemonic
    /// is all a recovery needs: the server keeps every swap's signed request,
    /// which `Driver.restoreAll` reads back.
    #[uniffi::constructor]
    pub fn from_mnemonic(
        mnemonic: String,
        network: SwapNetwork,
    ) -> Result<Arc<Self>, Arc<AnySwapError>> {
        // Owned, so the copy of the words passed in is wiped on return.
        let words = Zeroizing::new(mnemonic);
        let mnemonic = Mnemonic::parse(words.as_str()).map_err(failed)?;
        Ok(Arc::new(Self {
            inner: SdkWallet::from_mnemonic(&mnemonic, network).map_err(failed)?,
        }))
    }

    /// The id the server files this wallet's swaps under: the hex SHA-256 of
    /// the identity pubkey, which links to no swap key.
    pub fn user_id(&self) -> Result<String, Arc<AnySwapError>> {
        self.inner.user_id().map_err(failed)
    }

    pub fn network(&self) -> SwapNetwork {
        self.inner.network()
    }

    /// The identity pubkey that signs this wallet's requests, hex-encoded.
    pub fn identity_pubkey(&self) -> Result<String, Arc<AnySwapError>> {
        Ok(hex::encode(
            self.inner.identity_pubkey().map_err(failed)?.serialize(),
        ))
    }

    /// Schnorr-signs the AnySwap auth digest of a request with the identity
    /// key, which never leaves the wallet. Returns the 64-byte signature
    /// hex-encoded. `target` is the request path with its query string, minus
    /// the query when it carries the auth fields.
    pub fn sign_request(
        &self,
        method: &str,
        target: &str,
        raw_body: Vec<u8>,
        swap_id: &str,
        timestamp: i64,
    ) -> Result<String, Arc<AnySwapError>> {
        let secret = self.inner.identity_privkey().map_err(failed)?;
        let keypair = Keypair::from_secret_key(&Secp256k1::new(), &secret);
        let signature = AuthCore::sign_request(
            &AuthRequest {
                method: &method.to_ascii_uppercase(),
                target,
                body: &raw_body,
                swap_id,
                timestamp,
            },
            &keypair,
        );
        Ok(hex::encode(signature.as_ref()))
    }

    /// Source refund public key (SwapIn), hex-encoded.
    pub fn source_refund_pubkey(&self, swap_id: &str) -> Result<String, Arc<AnySwapError>> {
        let id = codec::parse_uuid(swap_id).map_err(failed)?;
        Ok(hex::encode(
            self.inner
                .source_refund_pubkey(&id)
                .map_err(failed)?
                .serialize(),
        ))
    }

    /// Destination claim public key (SwapOut), hex-encoded.
    pub fn dest_claim_pubkey(&self, swap_id: &str) -> Result<String, Arc<AnySwapError>> {
        let id = codec::parse_uuid(swap_id).map_err(failed)?;
        Ok(hex::encode(
            self.inner
                .dest_claim_pubkey(&id)
                .map_err(failed)?
                .serialize(),
        ))
    }
}

impl Wallet {
    pub(crate) fn inner(&self) -> &SdkWallet {
        &self.inner
    }
}
