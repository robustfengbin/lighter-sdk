//! Type definitions for Lighter API
//!
//! This module contains all the data types used by the Lighter API,
//! including request/response structures, market info, and order types.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

/// Order type
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum OrderType {
    /// Limit order - executed at specified price or better
    Limit = 0,
    /// Market order - executed immediately at best available price
    Market = 1,
    /// Stop loss order - triggered when price falls to specified level
    StopLoss = 2,
    /// Stop loss limit order - limit order triggered by stop loss
    StopLossLimit = 3,
    /// Take profit order - triggered when price rises to specified level
    TakeProfit = 4,
    /// Take profit limit order - limit order triggered by take profit
    TakeProfitLimit = 5,
    /// TWAP order - time-weighted average price execution
    TWAP = 6,
}

/// Time in force
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum TimeInForce {
    /// Immediate or cancel - fill what can be filled immediately, cancel rest
    ImmediateOrCancel = 0,
    /// Good till time - order remains active until specified time
    GoodTillTime = 1,
    /// Post only - only add liquidity, never take
    PostOnly = 2,
}

/// Order side
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Buy,
    Sell,
}

/// Market information
#[derive(Debug, Clone, Deserialize)]
pub struct MarketInfo {
    /// Market ID used in API calls
    pub market_id: u16,
    /// Trading symbol (e.g., "HYPE", "BTC")
    pub symbol: String,
    /// Number of decimal places for size/quantity
    pub supported_size_decimals: u32,
    /// Number of decimal places for price
    pub supported_price_decimals: u32,
    /// Minimum base amount for orders
    pub min_base_amount: f64,
    /// Minimum quote amount for orders
    pub min_quote_amount: f64,
}

/// Transaction response from API
#[derive(Debug, Deserialize)]
pub struct SendTxResponse {
    pub code: i32,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub tx_hash: Option<String>,
}

/// Order response
#[derive(Debug, Clone)]
pub struct OrderResponse {
    /// Client order ID
    pub order_id: String,
    /// Transaction hash (if available)
    pub tx_hash: Option<String>,
    /// Order status
    pub status: String,
}

/// Account response from API
#[derive(Debug, Clone, Deserialize)]
pub struct AccountResponse {
    pub code: i32,
    pub total: u32,
    pub accounts: Vec<AccountInfo>,
}

/// Account information
#[derive(Debug, Clone, Deserialize)]
pub struct AccountInfo {
    pub code: i32,
    /// Account index
    pub index: u64,
    /// L1 wallet address
    pub l1_address: String,
    /// Total collateral
    pub collateral: String,
    /// Available balance
    pub available_balance: String,
    /// Open positions
    #[serde(default)]
    pub positions: Vec<PositionInfo>,
    /// Total asset value
    pub total_asset_value: String,
}

/// Position information
#[derive(Debug, Clone, Deserialize)]
pub struct PositionInfo {
    /// Market ID
    pub market_id: u32,
    /// Symbol (optional, may use market_symbol)
    #[serde(default)]
    pub symbol: Option<String>,
    /// Market symbol (alternative to symbol)
    #[serde(default)]
    pub market_symbol: Option<String>,
    /// Direction: 1 = Long, -1 = Short
    #[serde(alias = "side")]
    pub sign: i8,
    /// Position size
    #[serde(alias = "size")]
    pub position: String,
    /// Average entry price
    #[serde(alias = "entry_price")]
    pub avg_entry_price: String,
    /// Unrealized PnL
    pub unrealized_pnl: String,
    /// Realized PnL
    pub realized_pnl: String,
    /// Number of open orders
    #[serde(default)]
    pub open_order_count: u32,
    /// Initial margin fraction
    #[serde(default)]
    pub initial_margin_fraction: Option<String>,
}

/// Market details response
#[derive(Debug, Clone, Deserialize)]
pub struct OrderBookDetailsResponse {
    pub code: i32,
    pub order_book_details: Vec<MarketDetails>,
}

/// Market details
#[derive(Debug, Clone, Deserialize)]
pub struct MarketDetails {
    pub symbol: String,
    pub market_id: i64,
    pub last_trade_price: f64,
    #[serde(default)]
    pub daily_price_low: f64,
    #[serde(default)]
    pub daily_price_high: f64,
}

/// Nonce response
#[derive(Debug, Deserialize)]
pub struct NonceResponse {
    pub code: i32,
    pub nonce: Option<i64>,
    pub message: Option<String>,
}

/// Open orders response
#[derive(Debug, Clone, Deserialize)]
pub struct OpenOrdersResponse {
    pub code: i32,
    #[serde(default)]
    pub total: u32,
    #[serde(default)]
    pub orders: Vec<OpenOrderInfo>,
}

/// Open order information
#[derive(Debug, Clone, Deserialize)]
pub struct OpenOrderInfo {
    /// Order index
    pub order_index: i64,
    /// Market ID
    #[serde(default)]
    pub market_id: u32,
    /// Symbol
    #[serde(default)]
    pub symbol: Option<String>,
    /// Market symbol
    #[serde(default)]
    pub market_symbol: Option<String>,
    /// Is this a sell (ask) order
    #[serde(default)]
    pub is_ask: bool,
    /// Order type (limit/market)
    #[serde(default, alias = "order_type")]
    pub r#type: String,
    /// Order price
    #[serde(default)]
    pub price: String,
    /// Original order size
    #[serde(default, alias = "size")]
    pub initial_base_amount: String,
    /// Filled size
    #[serde(default, alias = "filled_size")]
    pub filled_base_amount: String,
    /// Remaining size
    #[serde(default, alias = "remaining_size")]
    pub remaining_base_amount: String,
    /// Order expiry timestamp
    #[serde(default)]
    pub order_expiry: i64,
    /// Order status
    #[serde(default)]
    pub status: Option<String>,
    /// Client order index
    #[serde(default)]
    pub client_order_index: Option<i64>,
    /// Time in force
    #[serde(default)]
    pub time_in_force: Option<String>,
    /// Reduce only flag
    #[serde(default)]
    pub reduce_only: Option<bool>,
}

/// OrderBook update (for WebSocket)
#[derive(Debug, Clone)]
pub struct OrderBookUpdate {
    pub symbol: String,
    pub best_bid: Decimal,
    pub best_ask: Decimal,
    pub bid_depth: Decimal,
    pub ask_depth: Decimal,
    pub timestamp: i64,
}

/// Fill event (for WebSocket)
#[derive(Debug, Clone)]
pub struct FillEvent {
    pub trade_id: i64,
    pub symbol: String,
    pub market_id: i64,
    /// "buy" or "sell"
    pub side: String,
    pub price: Decimal,
    pub quantity: Decimal,
    pub usd_amount: Decimal,
    pub is_maker: bool,
    pub timestamp: i64,
}

/// Create order transaction info (for signing)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateOrderTxInfo {
    #[serde(rename = "AccountIndex")]
    pub account_index: i64,
    #[serde(rename = "ApiKeyIndex")]
    pub api_key_index: u8,
    #[serde(rename = "MarketIndex")]
    pub market_index: u8,
    #[serde(rename = "ClientOrderIndex")]
    pub client_order_index: i64,
    #[serde(rename = "BaseAmount")]
    pub base_amount: i64,
    #[serde(rename = "Price")]
    pub price: u32,
    #[serde(rename = "IsAsk")]
    pub is_ask: u8,
    #[serde(rename = "Type")]
    pub order_type: u8,
    #[serde(rename = "TimeInForce")]
    pub time_in_force: u8,
    #[serde(rename = "ReduceOnly")]
    pub reduce_only: u8,
    #[serde(rename = "TriggerPrice")]
    pub trigger_price: u32,
    #[serde(rename = "OrderExpiry")]
    pub order_expiry: i64,
    #[serde(rename = "ExpiredAt")]
    pub expired_at: i64,
    #[serde(rename = "Nonce")]
    pub nonce: i64,
    #[serde(rename = "Sig")]
    pub sig: String,
    #[serde(rename = "SignedHash", skip_serializing)]
    pub signed_hash: String,
}

/// Cancel order transaction info (for signing)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CancelOrderTxInfo {
    #[serde(rename = "AccountIndex")]
    pub account_index: i64,
    #[serde(rename = "ApiKeyIndex")]
    pub api_key_index: u8,
    #[serde(rename = "MarketIndex")]
    pub market_index: u8,
    #[serde(rename = "Index")]
    pub index: i64,
    #[serde(rename = "ExpiredAt")]
    pub expired_at: i64,
    #[serde(rename = "Nonce")]
    pub nonce: i64,
    #[serde(rename = "Sig")]
    pub sig: String,
    #[serde(rename = "SignedHash", skip_serializing)]
    pub signed_hash: String,
}

/// Update leverage transaction info (for signing)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateLeverageTxInfo {
    #[serde(rename = "AccountIndex")]
    pub account_index: i64,
    #[serde(rename = "ApiKeyIndex")]
    pub api_key_index: u8,
    #[serde(rename = "MarketIndex")]
    pub market_index: u8,
    #[serde(rename = "InitialMarginFraction")]
    pub initial_margin_fraction: u16,
    #[serde(rename = "MarginMode")]
    pub margin_mode: u8,
    #[serde(rename = "ExpiredAt")]
    pub expired_at: i64,
    #[serde(rename = "Nonce")]
    pub nonce: i64,
    #[serde(rename = "Sig")]
    pub sig: String,
    #[serde(rename = "SignedHash", skip_serializing)]
    pub signed_hash: String,
}

/// Transaction type constants
pub mod tx_types {
    /// Create order transaction
    pub const CREATE_ORDER: u8 = 14;
    /// Cancel order transaction
    pub const CANCEL_ORDER: u8 = 15;
    /// Cancel all orders transaction
    pub const CANCEL_ALL_ORDERS: u8 = 16;
    /// Update leverage transaction
    pub const UPDATE_LEVERAGE: u8 = 20;
}

/// Chain ID constants
pub mod chain_ids {
    /// Mainnet chain ID
    pub const MAINNET: u32 = 304;
    /// Testnet chain ID
    pub const TESTNET: u32 = 300;
}

/// API endpoints
pub mod endpoints {
    /// Mainnet API URL
    pub const MAINNET_API: &str = "https://mainnet.zklighter.elliot.ai";
    /// Testnet API URL
    pub const TESTNET_API: &str = "https://testnet.zklighter.elliot.ai";
    /// Mainnet WebSocket URL
    pub const MAINNET_WS: &str = "wss://mainnet.zklighter.elliot.ai/stream";
    /// Testnet WebSocket URL
    pub const TESTNET_WS: &str = "wss://testnet.zklighter.elliot.ai/stream";
}
