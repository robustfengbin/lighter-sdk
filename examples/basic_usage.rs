//! Basic usage example for Lighter SDK
//!
//! This example demonstrates how to:
//! - Create a signer and client
//! - Query account information
//! - Get market data
//! - Check positions and open orders
//!
//! Run with: cargo run --example basic_usage

use anyhow::Result;
use lighter_sdk::{LighterClient, LighterSigner};
use std::env;

#[tokio::main]
async fn main() -> Result<()> {
    // Load configuration from environment variables
    let api_key = env::var("LIGHTER_API_KEY_PRIVATE")
        .expect("LIGHTER_API_KEY_PRIVATE environment variable not set");
    let api_key_index: u8 = env::var("LIGHTER_API_KEY_INDEX")
        .unwrap_or_else(|_| "0".to_string())
        .parse()
        .expect("Invalid LIGHTER_API_KEY_INDEX");
    let account_index: i64 = env::var("LIGHTER_ACCOUNT_INDEX")
        .expect("LIGHTER_ACCOUNT_INDEX environment variable not set")
        .parse()
        .expect("Invalid LIGHTER_ACCOUNT_INDEX");
    let is_mainnet = env::var("LIGHTER_MAINNET")
        .map(|v| v == "true" || v == "1")
        .unwrap_or(true);

    println!("=== Lighter SDK Basic Usage Example ===\n");

    // Create signer
    println!("Creating signer...");
    let signer = LighterSigner::new(&api_key, api_key_index, account_index, is_mainnet)?;
    println!("  Public key: {}", signer.public_key_hex());
    println!("  Account index: {}", signer.account_index());
    println!("  API key index: {}", signer.api_key_index());

    // Create client
    println!("\nCreating client...");
    let client = if is_mainnet {
        LighterClient::mainnet(signer)
    } else {
        LighterClient::testnet(signer)
    };
    println!("  Connected to: {}", if is_mainnet { "Mainnet" } else { "Testnet" });

    // Sync nonce from API
    println!("\nSyncing nonce...");
    client.sync_nonce().await?;
    println!("  Current nonce: {}", client.signer().current_nonce());

    // Get account information
    println!("\n--- Account Information ---");
    match client.get_account_info().await {
        Ok(account) => {
            println!("  Account index: {}", account.index);
            println!("  L1 address: {}", account.l1_address);
            println!("  Collateral: {}", account.collateral);
            println!("  Available balance: {}", account.available_balance);
            println!("  Total asset value: {}", account.total_asset_value);
        }
        Err(e) => {
            println!("  Error getting account info: {}", e);
        }
    }

    // Get market information
    println!("\n--- Market Information ---");
    let markets = vec!["HYPE", "BTC", "ETH", "SOL"];
    for symbol in markets {
        match client.get_market_info(symbol).await {
            Ok(info) => {
                println!("  {}: market_id={}, price_decimals={}, size_decimals={}",
                    info.symbol, info.market_id,
                    info.supported_price_decimals, info.supported_size_decimals);
            }
            Err(_) => {
                println!("  {}: Not available", symbol);
            }
        }
    }

    // Get best prices
    println!("\n--- Best Prices ---");
    for symbol in ["HYPE", "BTC", "ETH"] {
        match client.get_best_prices(symbol).await {
            Ok((bid, ask)) => {
                let spread = if bid > rust_decimal::Decimal::ZERO {
                    ((ask - bid) / bid * rust_decimal_macros::dec!(100)).round_dp(4)
                } else {
                    rust_decimal::Decimal::ZERO
                };
                println!("  {}: Bid={}, Ask={}, Spread={}%", symbol, bid, ask, spread);
            }
            Err(_) => {
                println!("  {}: Prices not available", symbol);
            }
        }
    }

    // Get positions
    println!("\n--- Positions ---");
    match client.get_account_info().await {
        Ok(account) => {
            if account.positions.is_empty() {
                println!("  No open positions");
            } else {
                for pos in &account.positions {
                    let symbol = pos.symbol.as_ref()
                        .or(pos.market_symbol.as_ref())
                        .map(|s| s.as_str())
                        .unwrap_or("Unknown");
                    let side = if pos.sign > 0 { "Long" } else { "Short" };
                    println!("  {}: {} {} @ {} (PnL: {})",
                        symbol, side, pos.position, pos.avg_entry_price, pos.unrealized_pnl);
                }
            }
        }
        Err(e) => {
            println!("  Error getting positions: {}", e);
        }
    }

    println!("\n=== Example Complete ===");
    Ok(())
}
