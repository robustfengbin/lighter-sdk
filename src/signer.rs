//! Lighter Transaction Signer
//!
//! Pure Rust implementation of Lighter's transaction signing,
//! using ECgFp5 elliptic curve and Poseidon2 hash function.

use anyhow::{anyhow, Result};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::crypto::{
    GoldilocksField, GFp5, ECgFp5Scalar,
    schnorr_pk_from_sk, schnorr_sign_hashed_message,
    poseidon2::hash_to_quintic_extension,
    goldilocks::array_from_le_bytes,
};
use crate::nonce::NonceManager;
use crate::types::{
    CreateOrderTxInfo, CancelOrderTxInfo, UpdateLeverageTxInfo,
    chain_ids, tx_types,
};

/// Lighter transaction signer
///
/// This signer handles all transaction signing operations using pure Rust
/// cryptographic implementations. No external libraries or .so files required.
///
/// # Example
///
/// ```no_run
/// use lighter_sdk::LighterSigner;
///
/// let signer = LighterSigner::new(
///     "your_private_key_hex",
///     0,      // api_key_index
///     12345,  // account_index
///     true,   // is_mainnet
/// ).expect("Failed to create signer");
///
/// println!("Public key: {}", signer.public_key_hex());
/// ```
pub struct LighterSigner {
    private_key: ECgFp5Scalar,
    public_key: GFp5,
    chain_id: u32,
    api_key_index: u8,
    account_index: i64,
    nonce_manager: Arc<NonceManager>,
}

impl LighterSigner {
    /// Create a new signer
    ///
    /// # Arguments
    /// * `api_key_private` - Hex-encoded 40-byte private key (with or without 0x prefix)
    /// * `api_key_index` - API key index
    /// * `account_index` - Account index
    /// * `is_mainnet` - Whether to use mainnet chain ID
    ///
    /// # Example
    ///
    /// ```no_run
    /// use lighter_sdk::LighterSigner;
    ///
    /// let signer = LighterSigner::new(
    ///     "dbe3718bc95ab7f937ba0f7af9d66d9966fa8870207b2b7a2ba7a3995eb69252baa3d3d5522a4007",
    ///     2,
    ///     281474976640824,
    ///     true,
    /// ).expect("Failed to create signer");
    /// ```
    pub fn new(
        api_key_private: &str,
        api_key_index: u8,
        account_index: i64,
        is_mainnet: bool,
    ) -> Result<Self> {
        // Parse private key from hex
        let key_hex = api_key_private.strip_prefix("0x").unwrap_or(api_key_private);
        let key_bytes = hex::decode(key_hex)
            .map_err(|e| anyhow!("Invalid private key hex: {}", e))?;

        if key_bytes.len() != 40 {
            return Err(anyhow!("Private key must be 40 bytes, got {}", key_bytes.len()));
        }

        let private_key = ECgFp5Scalar::from_le_bytes(&key_bytes);
        let public_key = schnorr_pk_from_sk(&private_key);
        let chain_id = if is_mainnet { chain_ids::MAINNET } else { chain_ids::TESTNET };

        Ok(Self {
            private_key,
            public_key,
            chain_id,
            api_key_index,
            account_index,
            nonce_manager: Arc::new(NonceManager::new(api_key_index, 0)),
        })
    }

    /// Get public key as hex string
    pub fn public_key_hex(&self) -> String {
        hex::encode(self.public_key.to_le_bytes())
    }

    /// Get account index
    pub fn account_index(&self) -> i64 {
        self.account_index
    }

    /// Get API key index
    pub fn api_key_index(&self) -> u8 {
        self.api_key_index
    }

    /// Get nonce manager
    pub fn nonce_manager(&self) -> Arc<NonceManager> {
        Arc::clone(&self.nonce_manager)
    }

    /// Get and increment nonce
    pub fn next_nonce(&self) -> (u8, i64) {
        self.nonce_manager.next_nonce()
    }

    /// Set nonce
    pub fn set_nonce(&self, nonce: i64) {
        self.nonce_manager.set_nonce(nonce);
    }

    /// Sync nonce from API
    pub fn sync_nonce(&self, api_nonce: i64) {
        self.nonce_manager.sync_nonce(api_nonce);
    }

    /// Get current nonce
    pub fn current_nonce(&self) -> i64 {
        self.nonce_manager.current_nonce()
    }

    /// Get default expiry timestamp (10 minutes from now)
    fn default_expiry() -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64 + 10 * 60 * 1000
    }

    /// Hash create order transaction
    fn hash_create_order(&self, tx: &CreateOrderTxInfo) -> Vec<GoldilocksField> {
        vec![
            GoldilocksField::from_u32(self.chain_id),
            GoldilocksField::from_u32(tx_types::CREATE_ORDER as u32),
            GoldilocksField::from_i64(tx.nonce),
            GoldilocksField::from_i64(tx.expired_at),
            GoldilocksField::from_i64(tx.account_index),
            GoldilocksField::from_u32(tx.api_key_index as u32),
            GoldilocksField::from_u32(tx.market_index as u32),
            GoldilocksField::from_i64(tx.client_order_index),
            GoldilocksField::from_i64(tx.base_amount),
            GoldilocksField::from_u32(tx.price),
            GoldilocksField::from_u32(tx.is_ask as u32),
            GoldilocksField::from_u32(tx.order_type as u32),
            GoldilocksField::from_u32(tx.time_in_force as u32),
            GoldilocksField::from_u32(tx.reduce_only as u32),
            GoldilocksField::from_u32(tx.trigger_price),
            GoldilocksField::from_i64(tx.order_expiry),
        ]
    }

    /// Hash cancel order transaction
    fn hash_cancel_order(&self, tx: &CancelOrderTxInfo) -> Vec<GoldilocksField> {
        vec![
            GoldilocksField::from_u32(self.chain_id),
            GoldilocksField::from_u32(tx_types::CANCEL_ORDER as u32),
            GoldilocksField::from_i64(tx.nonce),
            GoldilocksField::from_i64(tx.expired_at),
            GoldilocksField::from_i64(tx.account_index),
            GoldilocksField::from_u32(tx.api_key_index as u32),
            GoldilocksField::from_u32(tx.market_index as u32),
            GoldilocksField::from_i64(tx.index),
        ]
    }

    /// Hash update leverage transaction
    fn hash_update_leverage(&self, tx: &UpdateLeverageTxInfo) -> Vec<GoldilocksField> {
        vec![
            GoldilocksField::from_u32(self.chain_id),
            GoldilocksField::from_u32(tx_types::UPDATE_LEVERAGE as u32),
            GoldilocksField::from_i64(tx.nonce),
            GoldilocksField::from_i64(tx.expired_at),
            GoldilocksField::from_i64(tx.account_index),
            GoldilocksField::from_u32(tx.api_key_index as u32),
            GoldilocksField::from_u32(tx.market_index as u32),
            GoldilocksField::from_u32(tx.initial_margin_fraction as u32),
            GoldilocksField::from_u32(tx.margin_mode as u32),
        ]
    }

    /// Sign and return transaction info
    fn sign_tx(&self, elements: &[GoldilocksField]) -> (String, String) {
        use base64::Engine;

        // Hash to quintic extension
        let msg_hash = hash_to_quintic_extension(elements);

        // Sign
        let sig = schnorr_sign_hashed_message(msg_hash, &self.private_key);

        // Convert signature to base64
        let sig_base64 = base64::engine::general_purpose::STANDARD.encode(sig.to_bytes());

        // Convert hash to hex
        let hash_hex = hex::encode(msg_hash.to_le_bytes());

        (sig_base64, hash_hex)
    }

    /// Sign create order transaction
    ///
    /// # Arguments
    /// * `market_index` - Market ID
    /// * `client_order_index` - Client-generated order ID
    /// * `base_amount` - Order quantity in base units
    /// * `price` - Order price in price units
    /// * `is_ask` - true for sell, false for buy
    /// * `order_type` - Order type (0=Limit, 1=Market, etc.)
    /// * `time_in_force` - Time in force (0=IOC, 1=GoodTillTime, 2=PostOnly)
    /// * `reduce_only` - Whether this is a reduce-only order
    /// * `trigger_price` - Trigger price for stop/take-profit orders
    /// * `order_expiry` - Order expiration timestamp (-1 for 28 days)
    /// * `nonce` - Transaction nonce
    ///
    /// # Returns
    /// JSON string of the signed transaction
    pub fn sign_create_order(
        &self,
        market_index: u16,
        client_order_index: i64,
        base_amount: i64,
        price: i64,
        is_ask: bool,
        order_type: u8,
        time_in_force: u8,
        reduce_only: bool,
        trigger_price: i64,
        order_expiry: i64,
        nonce: i64,
    ) -> Result<String> {
        let expired_at = Self::default_expiry();

        // Convert -1 to 28 days from now
        let actual_order_expiry = if order_expiry == -1 {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_millis() as i64 + 28 * 24 * 60 * 60 * 1000
        } else {
            order_expiry
        };

        let mut tx = CreateOrderTxInfo {
            account_index: self.account_index,
            api_key_index: self.api_key_index,
            market_index: market_index as u8,
            client_order_index,
            base_amount,
            price: price as u32,
            is_ask: if is_ask { 1 } else { 0 },
            order_type,
            time_in_force,
            reduce_only: if reduce_only { 1 } else { 0 },
            trigger_price: trigger_price as u32,
            order_expiry: actual_order_expiry,
            expired_at,
            nonce,
            sig: String::new(),
            signed_hash: String::new(),
        };

        let elements = self.hash_create_order(&tx);
        let (sig_hex, hash_hex) = self.sign_tx(&elements);

        tx.sig = sig_hex;
        tx.signed_hash = hash_hex;

        serde_json::to_string(&tx)
            .map_err(|e| anyhow!("Failed to serialize create order: {}", e))
    }

    /// Sign cancel order transaction
    ///
    /// # Arguments
    /// * `market_index` - Market ID
    /// * `order_index` - Order index to cancel
    /// * `nonce` - Transaction nonce
    ///
    /// # Returns
    /// JSON string of the signed transaction
    pub fn sign_cancel_order(
        &self,
        market_index: u16,
        order_index: i64,
        nonce: i64,
    ) -> Result<String> {
        let expired_at = Self::default_expiry();

        let mut tx = CancelOrderTxInfo {
            account_index: self.account_index,
            api_key_index: self.api_key_index,
            market_index: market_index as u8,
            index: order_index,
            expired_at,
            nonce,
            sig: String::new(),
            signed_hash: String::new(),
        };

        let elements = self.hash_cancel_order(&tx);
        let (sig_hex, hash_hex) = self.sign_tx(&elements);

        tx.sig = sig_hex;
        tx.signed_hash = hash_hex;

        serde_json::to_string(&tx)
            .map_err(|e| anyhow!("Failed to serialize cancel order: {}", e))
    }

    /// Sign update leverage transaction
    ///
    /// # Arguments
    /// * `market_index` - Market ID
    /// * `initial_margin_fraction` - Initial margin fraction (10000 / leverage)
    /// * `margin_mode` - Margin mode (0=Cross, 1=Isolated)
    /// * `nonce` - Transaction nonce
    ///
    /// # Returns
    /// JSON string of the signed transaction
    pub fn sign_update_leverage(
        &self,
        market_index: u16,
        initial_margin_fraction: i32,
        margin_mode: i32,
        nonce: i64,
    ) -> Result<String> {
        let expired_at = Self::default_expiry();

        let mut tx = UpdateLeverageTxInfo {
            account_index: self.account_index,
            api_key_index: self.api_key_index,
            market_index: market_index as u8,
            initial_margin_fraction: initial_margin_fraction as u16,
            margin_mode: margin_mode as u8,
            expired_at,
            nonce,
            sig: String::new(),
            signed_hash: String::new(),
        };

        let elements = self.hash_update_leverage(&tx);
        let (sig_hex, hash_hex) = self.sign_tx(&elements);

        tx.sig = sig_hex;
        tx.signed_hash = hash_hex;

        serde_json::to_string(&tx)
            .map_err(|e| anyhow!("Failed to serialize update leverage: {}", e))
    }

    /// Create authentication token for WebSocket or private API calls
    ///
    /// # Arguments
    /// * `deadline_seconds` - Token validity duration in seconds
    ///
    /// # Returns
    /// Authentication token string in format "deadline:account_index:api_key_index:signature"
    pub fn create_auth_token(&self, deadline_seconds: i64) -> Result<String> {
        let deadline = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64 + deadline_seconds;

        // Message format: "deadline:account_index:api_key_index"
        let message = format!("{}:{}:{}", deadline, self.account_index, self.api_key_index);

        // Convert message to field elements
        let msg_bytes = message.as_bytes();
        let msg_elements = array_from_le_bytes(msg_bytes);

        // Hash to quintic extension
        let msg_hash = hash_to_quintic_extension(&msg_elements);

        // Sign
        let sig = schnorr_sign_hashed_message(msg_hash, &self.private_key);

        // Format: "message:signature"
        Ok(format!("{}:{}", message, hex::encode(sig.to_bytes())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_create_signer() {
        // Test with a dummy 40-byte key
        let key = "00".repeat(40);
        let result = LighterSigner::new(&key, 0, 12345, true);
        assert!(result.is_ok());
    }

    #[test]
    fn test_sign_create_order() {
        let key = "00".repeat(40);
        let signer = LighterSigner::new(&key, 0, 12345, true).unwrap();

        let result = signer.sign_create_order(
            1,      // market_index
            1000,   // client_order_index
            10000,  // base_amount
            25000,  // price
            false,  // is_ask (buy)
            0,      // order_type (limit)
            1,      // time_in_force (GoodTillTime)
            false,  // reduce_only
            0,      // trigger_price
            -1,     // order_expiry
            0,      // nonce
        );

        assert!(result.is_ok());
        let json = result.unwrap();
        assert!(json.contains("Sig"));
        assert!(json.contains("AccountIndex"));
    }

    #[test]
    fn test_create_auth_token() {
        let key = "00".repeat(40);
        let signer = LighterSigner::new(&key, 0, 12345, true).unwrap();

        let result = signer.create_auth_token(3600);
        assert!(result.is_ok());

        let token = result.unwrap();
        let parts: Vec<&str> = token.split(':').collect();
        assert_eq!(parts.len(), 4);
    }
}
