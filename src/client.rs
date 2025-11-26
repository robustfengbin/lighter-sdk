//! Lighter API Client
//!
//! HTTP client for interacting with Lighter DEX API.
//! Handles order placement, cancellation, account queries, and more.

use anyhow::{anyhow, Result};
use reqwest::Client;
use rust_decimal::Decimal;
use rust_decimal::prelude::FromStr;
use std::collections::HashMap;
use std::sync::Arc;
use parking_lot::RwLock;
use tracing::{debug, info, warn};

use crate::signer::LighterSigner;
use crate::types::{
    MarketInfo, SendTxResponse, OrderResponse, AccountResponse, AccountInfo,
    OrderBookDetailsResponse, MarketDetails, NonceResponse,
    OrderType, TimeInForce, tx_types, endpoints,
};

/// Maximum nonce retry attempts
const MAX_NONCE_RETRIES: u8 = 2;

/// Lighter API client
///
/// This client provides a high-level interface for interacting with
/// the Lighter DEX API. It handles authentication, request signing,
/// and automatic nonce management.
///
/// # Example
///
/// ```no_run
/// use lighter_sdk::{LighterClient, LighterSigner};
///
/// # async fn example() -> anyhow::Result<()> {
/// let signer = LighterSigner::new(
///     "your_private_key",
///     0,
///     12345,
///     true,
/// )?;
///
/// let client = LighterClient::mainnet(signer);
///
/// // Sync nonce before trading
/// client.sync_nonce().await?;
///
/// // Get account info
/// let account = client.get_account_info().await?;
/// println!("Balance: {}", account.available_balance);
/// # Ok(())
/// # }
/// ```
pub struct LighterClient {
    client: Client,
    base_url: String,
    signer: Arc<LighterSigner>,
    market_cache: Arc<RwLock<HashMap<String, MarketInfo>>>,
}

impl LighterClient {
    /// Create a new client for mainnet
    ///
    /// # Example
    ///
    /// ```no_run
    /// use lighter_sdk::{LighterClient, LighterSigner};
    ///
    /// let signer = LighterSigner::new("your_key", 0, 12345, true).unwrap();
    /// let client = LighterClient::mainnet(signer);
    /// ```
    pub fn mainnet(signer: LighterSigner) -> Self {
        Self::new(endpoints::MAINNET_API.to_string(), Arc::new(signer))
    }

    /// Create a new client for testnet
    ///
    /// # Example
    ///
    /// ```no_run
    /// use lighter_sdk::{LighterClient, LighterSigner};
    ///
    /// let signer = LighterSigner::new("your_key", 0, 12345, false).unwrap();
    /// let client = LighterClient::testnet(signer);
    /// ```
    pub fn testnet(signer: LighterSigner) -> Self {
        Self::new(endpoints::TESTNET_API.to_string(), Arc::new(signer))
    }

    /// Create a new client with custom base URL and shared signer
    ///
    /// Use this when you need to share the signer across multiple components.
    pub fn with_shared_signer(base_url: String, signer: Arc<LighterSigner>) -> Self {
        Self::new(base_url, signer)
    }

    /// Create a new client with custom base URL
    fn new(base_url: String, signer: Arc<LighterSigner>) -> Self {
        let client = Client::builder()
            .user_agent("lighter-sdk-rust/0.1.0")
            .build()
            .unwrap_or_else(|_| Client::new());

        Self {
            client,
            base_url,
            signer,
            market_cache: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Format symbol (remove -PERP or /USDC suffix)
    fn format_symbol(symbol: &str) -> String {
        let s = symbol.strip_suffix("-PERP").unwrap_or(symbol);
        let s = s.strip_suffix("/USDC").unwrap_or(s);
        s.to_string()
    }

    /// Get API path
    fn api_path(&self, path: &str) -> String {
        if self.base_url.ends_with("/api") {
            format!("{}{}", self.base_url, path)
        } else {
            format!("{}/api{}", self.base_url, path)
        }
    }

    /// Check if error is nonce-related
    fn is_nonce_error(error: &anyhow::Error) -> bool {
        let error_str = error.to_string().to_lowercase();
        error_str.contains("invalid nonce") || error_str.contains("nonce")
    }

    /// Sync nonce from server
    async fn sync_nonce_from_server(&self) -> Result<()> {
        warn!("Nonce error detected, syncing from server...");
        let nonce = self.fetch_nonce().await?;
        self.signer.sync_nonce(nonce);
        info!("Nonce synced: {}", nonce);
        Ok(())
    }

    /// Calculate raw order amounts from price and quantity
    fn calculate_order_amounts(
        market: &MarketInfo,
        price: f64,
        quantity: f64,
    ) -> Result<(i64, i64)> {
        let size_decimals = 10_i64.pow(market.supported_size_decimals);
        let price_decimals = 10_i64.pow(market.supported_price_decimals);

        let price_raw = (price * price_decimals as f64).floor() as i64;
        let base_amount_raw = (quantity * size_decimals as f64).floor() as i64;

        Ok((base_amount_raw, price_raw))
    }

    /// Get market information
    ///
    /// Returns cached market info if available, otherwise fetches from API.
    pub async fn get_market_info(&self, symbol: &str) -> Result<MarketInfo> {
        let symbol = Self::format_symbol(symbol);

        // Check cache first
        {
            let cache = self.market_cache.read();
            if let Some(market) = cache.get(&symbol) {
                return Ok(market.clone());
            }
        }

        // Fetch from API
        let url = self.api_path("/v1/orderBooks");
        let response = self.client.get(&url).send().await?;

        if !response.status().is_success() {
            return Err(anyhow!("Failed to get market info: {}", response.status()));
        }

        #[derive(serde::Deserialize)]
        struct OrderBooksResponse {
            order_books: Vec<OrderBookInfo>,
        }

        #[derive(serde::Deserialize)]
        struct OrderBookInfo {
            market_id: u16,
            symbol: String,
            #[serde(default)]
            supported_size_decimals: u32,
            #[serde(default)]
            supported_price_decimals: u32,
            #[serde(default)]
            min_base_amount: String,
            #[serde(default)]
            min_quote_amount: String,
        }

        let data: OrderBooksResponse = response.json().await?;

        // Update cache
        let mut cache = self.market_cache.write();
        for ob in data.order_books {
            let min_base: f64 = ob.min_base_amount.parse().unwrap_or(0.0);
            let min_quote: f64 = ob.min_quote_amount.parse().unwrap_or(0.0);
            let market = MarketInfo {
                market_id: ob.market_id,
                symbol: ob.symbol.clone(),
                supported_size_decimals: ob.supported_size_decimals,
                supported_price_decimals: ob.supported_price_decimals,
                min_base_amount: min_base,
                min_quote_amount: min_quote,
            };
            cache.insert(ob.symbol, market);
        }

        cache.get(&symbol).cloned().ok_or_else(|| anyhow!("Market not found: {}", symbol))
    }

    /// Fetch nonce from API
    pub async fn fetch_nonce(&self) -> Result<i64> {
        let auth_token = self.signer.create_auth_token(3600)?;
        let url = self.api_path(&format!(
            "/v1/nextNonce?account_index={}&api_key_index={}",
            self.signer.account_index(),
            self.signer.api_key_index()
        ));

        let response = self.client
            .get(&url)
            .header("authorization", auth_token)
            .send()
            .await?;

        if !response.status().is_success() {
            return Err(anyhow!("Failed to fetch nonce: {}", response.status()));
        }

        let data: NonceResponse = response.json().await?;
        if data.code != 200 {
            return Err(anyhow!("Failed to fetch nonce: {:?}", data.message));
        }

        Ok(data.nonce.unwrap_or(0))
    }

    /// Sync nonce with API
    ///
    /// Call this before placing orders to ensure nonce is synchronized.
    pub async fn sync_nonce(&self) -> Result<()> {
        let nonce = self.fetch_nonce().await?;
        self.signer.sync_nonce(nonce);
        info!("Nonce synced: {}", nonce);
        Ok(())
    }

    /// Send transaction to API
    async fn send_transaction(&self, tx_type: u8, tx_info: &str) -> Result<SendTxResponse> {
        let url = self.api_path("/v1/sendTx");
        debug!("Sending transaction: tx_type={}, url={}", tx_type, url);

        let form = reqwest::multipart::Form::new()
            .text("tx_type", tx_type.to_string())
            .text("tx_info", tx_info.to_string());

        let response = self.client.post(&url).multipart(form).send().await?;
        let status = response.status();

        if !status.is_success() {
            let text = response.text().await.unwrap_or_default();
            return Err(anyhow!("Transaction failed: {} - {}", status, text));
        }

        let data: SendTxResponse = response.json().await?;
        if data.code != 200 {
            return Err(anyhow!("Transaction failed (code={}): {:?}", data.code, data.message));
        }

        Ok(data)
    }

    /// Place a limit order
    ///
    /// # Arguments
    /// * `symbol` - Trading symbol (e.g., "HYPE", "BTC")
    /// * `price` - Order price
    /// * `quantity` - Order quantity
    /// * `is_buy` - true for buy, false for sell
    /// * `reduce_only` - Whether this is a reduce-only order
    ///
    /// # Example
    ///
    /// ```no_run
    /// use lighter_sdk::LighterClient;
    /// use rust_decimal_macros::dec;
    ///
    /// # async fn example(client: &LighterClient) -> anyhow::Result<()> {
    /// let result = client.place_limit_order(
    ///     "HYPE",
    ///     dec!(25.0),
    ///     dec!(0.5),
    ///     true,   // buy
    ///     false,  // not reduce only
    /// ).await?;
    /// println!("Order ID: {}", result.order_id);
    /// # Ok(())
    /// # }
    /// ```
    pub async fn place_limit_order(
        &self,
        symbol: &str,
        price: Decimal,
        quantity: Decimal,
        is_buy: bool,
        reduce_only: bool,
    ) -> Result<OrderResponse> {
        let market = self.get_market_info(symbol).await?;

        let price_f64: f64 = price.try_into().map_err(|_| anyhow!("Price conversion failed"))?;
        let quantity_f64: f64 = quantity.try_into().map_err(|_| anyhow!("Quantity conversion failed"))?;

        let (base_amount_raw, price_raw) =
            Self::calculate_order_amounts(&market, price_f64, quantity_f64)?;

        debug!(
            "Limit order: symbol={}, quantity={}, price={}, base_amount_raw={}, price_raw={}, is_buy={}, reduce_only={}",
            symbol, quantity, price, base_amount_raw, price_raw, is_buy, reduce_only
        );

        let client_order_index = chrono::Utc::now().timestamp_millis();

        let mut retry_count = 0;
        loop {
            let (_, nonce) = self.signer.next_nonce();
            debug!("Signing limit order: nonce={}, retry={}", nonce, retry_count);

            let tx_info = self.signer.sign_create_order(
                market.market_id,
                client_order_index,
                base_amount_raw,
                price_raw,
                !is_buy,
                OrderType::Limit as u8,
                TimeInForce::GoodTillTime as u8,
                reduce_only,
                0,
                -1,
                nonce,
            )?;

            match self.send_transaction(tx_types::CREATE_ORDER, &tx_info).await {
                Ok(response) => {
                    return Ok(OrderResponse {
                        order_id: client_order_index.to_string(),
                        tx_hash: response.tx_hash,
                        status: "NEW".to_string(),
                    });
                }
                Err(e) => {
                    if Self::is_nonce_error(&e) && retry_count < MAX_NONCE_RETRIES {
                        warn!(
                            "Nonce error, retrying ({}/{})",
                            retry_count + 1,
                            MAX_NONCE_RETRIES
                        );
                        if let Err(sync_err) = self.sync_nonce_from_server().await {
                            warn!("Nonce sync failed: {}", sync_err);
                            return Err(e);
                        }
                        retry_count += 1;
                        continue;
                    }
                    return Err(e);
                }
            }
        }
    }

    /// Place a market order
    ///
    /// # Arguments
    /// * `symbol` - Trading symbol
    /// * `quantity` - Order quantity
    /// * `is_buy` - true for buy, false for sell
    /// * `reduce_only` - Whether this is a reduce-only order
    /// * `slippage_price` - Maximum/minimum acceptable price for slippage protection
    pub async fn place_market_order(
        &self,
        symbol: &str,
        quantity: Decimal,
        is_buy: bool,
        reduce_only: bool,
        slippage_price: Decimal,
    ) -> Result<OrderResponse> {
        let market = self.get_market_info(symbol).await?;

        let price_f64: f64 = slippage_price.try_into().map_err(|_| anyhow!("Price conversion failed"))?;
        let quantity_f64: f64 = quantity.try_into().map_err(|_| anyhow!("Quantity conversion failed"))?;

        let (base_amount_raw, price_raw) =
            Self::calculate_order_amounts(&market, price_f64, quantity_f64)?;

        debug!(
            "Market order: symbol={}, quantity={}, slippage_price={}, is_buy={}, reduce_only={}",
            symbol, quantity, slippage_price, is_buy, reduce_only
        );

        let client_order_index = chrono::Utc::now().timestamp_millis();

        let mut retry_count = 0;
        loop {
            let (_, nonce) = self.signer.next_nonce();
            debug!("Signing market order: nonce={}, retry={}", nonce, retry_count);

            let tx_info = self.signer.sign_create_order(
                market.market_id,
                client_order_index,
                base_amount_raw,
                price_raw,
                !is_buy,
                OrderType::Market as u8,
                TimeInForce::ImmediateOrCancel as u8,
                reduce_only,
                0,
                0,
                nonce,
            )?;

            match self.send_transaction(tx_types::CREATE_ORDER, &tx_info).await {
                Ok(response) => {
                    return Ok(OrderResponse {
                        order_id: client_order_index.to_string(),
                        tx_hash: response.tx_hash,
                        status: "FILLED".to_string(),
                    });
                }
                Err(e) => {
                    if Self::is_nonce_error(&e) && retry_count < MAX_NONCE_RETRIES {
                        warn!(
                            "Nonce error, retrying ({}/{})",
                            retry_count + 1,
                            MAX_NONCE_RETRIES
                        );
                        if let Err(sync_err) = self.sync_nonce_from_server().await {
                            warn!("Nonce sync failed: {}", sync_err);
                            return Err(e);
                        }
                        retry_count += 1;
                        continue;
                    }
                    return Err(e);
                }
            }
        }
    }

    /// Cancel an order
    ///
    /// # Arguments
    /// * `symbol` - Trading symbol
    /// * `order_index` - Order index to cancel
    pub async fn cancel_order(&self, symbol: &str, order_index: i64) -> Result<()> {
        let market = self.get_market_info(symbol).await?;

        let mut retry_count = 0;
        loop {
            let (_, nonce) = self.signer.next_nonce();
            debug!(
                "Canceling order: order_index={}, nonce={}, retry={}",
                order_index, nonce, retry_count
            );

            let tx_info = self.signer.sign_cancel_order(market.market_id, order_index, nonce)?;

            match self.send_transaction(tx_types::CANCEL_ORDER, &tx_info).await {
                Ok(_) => return Ok(()),
                Err(e) => {
                    if Self::is_nonce_error(&e) && retry_count < MAX_NONCE_RETRIES {
                        warn!(
                            "Nonce error, retrying ({}/{})",
                            retry_count + 1,
                            MAX_NONCE_RETRIES
                        );
                        if let Err(sync_err) = self.sync_nonce_from_server().await {
                            warn!("Nonce sync failed: {}", sync_err);
                            return Err(e);
                        }
                        retry_count += 1;
                        continue;
                    }
                    return Err(e);
                }
            }
        }
    }

    /// Set leverage for a market
    ///
    /// # Arguments
    /// * `symbol` - Trading symbol
    /// * `leverage` - Leverage multiplier (e.g., 10 for 10x)
    /// * `is_cross` - true for cross margin, false for isolated
    pub async fn set_leverage(&self, symbol: &str, leverage: u32, is_cross: bool) -> Result<()> {
        let market = self.get_market_info(symbol).await?;

        let fraction = 10000 / leverage as i32;
        let margin_mode = if is_cross { 0 } else { 1 };

        let mut retry_count = 0;
        loop {
            let (_, nonce) = self.signer.next_nonce();
            debug!(
                "Setting leverage: leverage={}, nonce={}, retry={}",
                leverage, nonce, retry_count
            );

            let tx_info =
                self.signer
                    .sign_update_leverage(market.market_id, fraction, margin_mode, nonce)?;

            match self.send_transaction(tx_types::UPDATE_LEVERAGE, &tx_info).await {
                Ok(_) => {
                    info!("Leverage set: {} -> {}x", symbol, leverage);
                    return Ok(());
                }
                Err(e) => {
                    if Self::is_nonce_error(&e) && retry_count < MAX_NONCE_RETRIES {
                        warn!(
                            "Nonce error, retrying ({}/{})",
                            retry_count + 1,
                            MAX_NONCE_RETRIES
                        );
                        if let Err(sync_err) = self.sync_nonce_from_server().await {
                            warn!("Nonce sync failed: {}", sync_err);
                            return Err(e);
                        }
                        retry_count += 1;
                        continue;
                    }
                    return Err(e);
                }
            }
        }
    }

    /// Get market details (including last trade price)
    pub async fn get_market_details(&self, symbol: &str) -> Result<MarketDetails> {
        let market = self.get_market_info(symbol).await?;
        let url = self.api_path(&format!("/v1/orderBookDetails?market_id={}", market.market_id));

        let response = self.client.get(&url).send().await?;
        if !response.status().is_success() {
            return Err(anyhow!("Failed to get market details: {}", response.status()));
        }

        let data: OrderBookDetailsResponse = response.json().await?;
        data.order_book_details
            .into_iter()
            .next()
            .ok_or_else(|| anyhow!("Market details empty"))
    }

    /// Get best bid/ask prices
    pub async fn get_best_prices(&self, symbol: &str) -> Result<(Decimal, Decimal)> {
        let details = self.get_market_details(symbol).await?;
        let last_price = Decimal::try_from(details.last_trade_price)
            .map_err(|_| anyhow!("Price conversion failed"))?;

        Ok((last_price, last_price))
    }

    /// Get account information
    pub async fn get_account_info(&self) -> Result<AccountInfo> {
        let url = self.api_path(&format!(
            "/v1/account?by=index&value={}",
            self.signer.account_index()
        ));

        let response = self.client.get(&url).send().await?;

        if !response.status().is_success() {
            let text = response.text().await.unwrap_or_default();
            return Err(anyhow!("Failed to get account info: {}", text));
        }

        let data: AccountResponse = response.json().await?;

        if data.accounts.is_empty() {
            return Err(anyhow!("Account not found: index={}", self.signer.account_index()));
        }

        Ok(data.accounts.into_iter().next().unwrap())
    }

    /// Get position for a specific symbol
    ///
    /// Returns Some((size, entry_price)) if position exists, None otherwise.
    /// Size is negative for short positions.
    pub async fn get_position(&self, symbol: &str) -> Result<Option<(Decimal, Decimal)>> {
        let symbol = Self::format_symbol(symbol);
        let account = self.get_account_info().await?;

        for pos in account.positions {
            let pos_symbol = pos
                .symbol
                .as_deref()
                .or(pos.market_symbol.as_deref())
                .unwrap_or("");

            if pos_symbol == symbol {
                let size: Decimal = pos.position.parse().unwrap_or_default();
                if size != Decimal::ZERO {
                    let signed_size = if pos.sign < 0 { -size } else { size };
                    let entry_price: Decimal = pos.avg_entry_price.parse().unwrap_or_default();
                    return Ok(Some((signed_size, entry_price)));
                }
            }
        }

        Ok(None)
    }

    /// Close position for a symbol
    ///
    /// Places a market order to close the entire position.
    pub async fn close_position(&self, symbol: &str) -> Result<()> {
        if let Some((size, _entry_price)) = self.get_position(symbol).await? {
            let is_buy = size < Decimal::ZERO;
            let quantity = size.abs();

            let (best_bid, best_ask) = self.get_best_prices(symbol).await?;
            let slippage_price = if is_buy {
                best_ask * Decimal::from_str("1.01").unwrap()
            } else {
                best_bid * Decimal::from_str("0.99").unwrap()
            };

            self.place_market_order(symbol, quantity, is_buy, true, slippage_price)
                .await?;
            info!("Position closed: {} {}", symbol, size);
        }

        Ok(())
    }

    /// Get signer reference
    pub fn signer(&self) -> &Arc<LighterSigner> {
        &self.signer
    }
}
