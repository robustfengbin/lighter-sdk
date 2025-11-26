//! # Lighter SDK
//!
//! A pure Rust SDK for [Lighter DEX](https://lighter.xyz) - a zk-powered perpetual futures exchange.
//!
//! ## Features
//!
//! - **Pure Rust**: No external .so files or FFI dependencies required
//! - **Complete API Coverage**: HTTP REST API and WebSocket streaming
//! - **Transaction Signing**: Built-in ECgFp5/Poseidon2 cryptographic signing
//! - **Thread-safe**: Concurrent nonce management with atomic operations
//! - **Async/Await**: Built on tokio for high-performance async operations
//!
//! ## Quick Start
//!
//! ```no_run
//! use lighter_sdk::{LighterClient, LighterSigner};
//! use rust_decimal_macros::dec;
//!
//! #[tokio::main]
//! async fn main() -> anyhow::Result<()> {
//!     // Create a signer with your API key
//!     let signer = LighterSigner::new(
//!         "your_private_key_hex",
//!         0,              // api_key_index
//!         12345,          // account_index
//!         true,           // is_mainnet
//!     )?;
//!
//!     // Create a client
//!     let client = LighterClient::mainnet(signer);
//!
//!     // Get account info
//!     let account = client.get_account_info().await?;
//!     println!("Account balance: {}", account.available_balance);
//!
//!     // Place a limit order (symbol, price, quantity, is_buy, reduce_only)
//!     let response = client.place_limit_order(
//!         "HYPE",         // symbol
//!         dec!(25.50),    // price
//!         dec!(100.0),    // quantity
//!         true,           // is_buy (true = buy)
//!         false,          // reduce_only
//!     ).await?;
//!
//!     println!("Order placed: {:?}", response);
//!     Ok(())
//! }
//! ```
//!
//! ## WebSocket Streaming
//!
//! ```no_run
//! use lighter_sdk::LighterWebSocket;
//! use tokio::sync::mpsc;
//!
//! #[tokio::main]
//! async fn main() -> anyhow::Result<()> {
//!     let ws = LighterWebSocket::mainnet();
//!
//!     // Create a channel for orderbook updates
//!     let (tx, mut rx) = mpsc::unbounded_channel();
//!
//!     // Subscribe to orderbook updates (symbol, market_id, sender)
//!     ws.subscribe_orderbook("HYPE".to_string(), 0, tx).await?;
//!
//!     // Receive updates
//!     while let Some(update) = rx.recv().await {
//!         println!("Best bid: {}, Best ask: {}", update.best_bid, update.best_ask);
//!     }
//!
//!     Ok(())
//! }
//! ```
//!
//! ## Modules
//!
//! - [`client`] - HTTP REST API client
//! - [`signer`] - Transaction signing
//! - [`websocket`] - WebSocket streaming
//! - [`types`] - Data types and constants
//! - [`nonce`] - Nonce management
//! - [`crypto`] - Cryptographic primitives (advanced usage)

pub mod crypto;
pub mod types;
pub mod nonce;
pub mod signer;
pub mod client;
pub mod websocket;

// Re-export main types for convenience
pub use nonce::NonceManager;
pub use signer::LighterSigner;
pub use client::LighterClient;
pub use websocket::LighterWebSocket;

// Re-export commonly used types
pub use types::{
    // Enums
    OrderType,
    TimeInForce,
    Side,
    // Response types
    MarketInfo,
    AccountInfo,
    PositionInfo,
    OpenOrderInfo,
    OrderBookUpdate,
    FillEvent,
    // Constants
    chain_ids,
    endpoints,
};

/// Prelude module for convenient imports
///
/// ```
/// use lighter_sdk::prelude::*;
/// ```
pub mod prelude {
    pub use crate::LighterClient;
    pub use crate::LighterSigner;
    pub use crate::LighterWebSocket;
    pub use crate::NonceManager;
    pub use crate::types::{
        OrderType,
        TimeInForce,
        Side,
        MarketInfo,
        AccountInfo,
        PositionInfo,
        OpenOrderInfo,
        OrderBookUpdate,
        FillEvent,
    };
    pub use rust_decimal::Decimal;
    pub use rust_decimal_macros::dec;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_exports() {
        // Verify all public types are accessible
        let _ = std::mem::size_of::<LighterSigner>();
        let _ = std::mem::size_of::<NonceManager>();
        let _ = std::mem::size_of::<OrderType>();
        let _ = std::mem::size_of::<TimeInForce>();
        let _ = std::mem::size_of::<Side>();
    }
}
