//! WebSocket orderbook streaming example for Lighter SDK
//!
//! This example demonstrates how to:
//! - Subscribe to real-time orderbook updates via channel
//! - Handle streaming data
//! - Get correct market_id from API
//!
//! Run with: cargo run --example websocket_orderbook

use anyhow::Result;
use lighter_sdk::LighterWebSocket;
use reqwest::Client;
use serde::Deserialize;
use std::collections::HashMap;
use std::env;
use tokio::sync::mpsc;

/// Order book info from API
#[derive(Debug, Deserialize)]
struct OrderBooksResponse {
    order_books: Vec<OrderBookInfo>,
}

#[derive(Debug, Deserialize)]
struct OrderBookInfo {
    market_id: i64,
    symbol: String,
}

/// Fetch market symbols mapping from API
async fn fetch_market_ids(is_mainnet: bool) -> Result<HashMap<String, i64>> {
    let base_url = if is_mainnet {
        "https://mainnet.zklighter.elliot.ai"
    } else {
        "https://testnet.zklighter.elliot.ai"
    };

    let client = Client::new();
    let url = format!("{}/api/v1/orderBooks", base_url);
    let response = client.get(&url).send().await?;

    if !response.status().is_success() {
        return Err(anyhow::anyhow!("Failed to fetch markets: {}", response.status()));
    }

    let data: OrderBooksResponse = response.json().await?;
    let mut market_ids = HashMap::new();
    for ob in data.order_books {
        market_ids.insert(ob.symbol, ob.market_id);
    }

    Ok(market_ids)
}

#[tokio::main]
async fn main() -> Result<()> {
    println!("=== Lighter SDK WebSocket Example ===\n");

    // Load network configuration
    let is_mainnet = env::var("LIGHTER_MAINNET")
        .map(|v| v == "true" || v == "1")
        .unwrap_or(true);

    println!("Network: {}\n", if is_mainnet { "Mainnet" } else { "Testnet" });

    // Fetch market IDs from API
    println!("Fetching market IDs from API...");
    let market_ids = fetch_market_ids(is_mainnet).await?;
    println!("Loaded {} markets\n", market_ids.len());

    // --- Example 1: Orderbook Stream ---
    let symbol = "HYPE";
    let market_id = market_ids.get(symbol)
        .copied()
        .ok_or_else(|| anyhow::anyhow!("Market {} not found", symbol))?;

    println!("--- Example 1: Orderbook Stream ---");
    println!("Subscribing to {} (market_id={}) orderbook updates...", symbol, market_id);
    println!("(Will show 20 updates then stop)\n");

    let ws = if is_mainnet {
        LighterWebSocket::mainnet()
    } else {
        LighterWebSocket::testnet()
    };

    // Create channel for orderbook updates
    let (tx, mut rx) = mpsc::unbounded_channel();

    // Subscribe to orderbook with correct market_id
    ws.subscribe_orderbook(symbol.to_string(), market_id, tx).await?;

    // Receive updates
    let mut update_count = 0;
    let max_updates = 20;

    println!("{:>3} {:>6} | {:>12} {:>14} | {:>12} {:>14}",
        "#", "Symbol", "Bid", "Bid Depth", "Ask", "Ask Depth");
    println!("{}", "-".repeat(75));

    while let Some(update) = rx.recv().await {
        update_count += 1;

        println!("{:>3} {:>6} | {:>12} {:>14} | {:>12} {:>14}",
            update_count,
            update.symbol,
            update.best_bid,
            update.bid_depth,
            update.best_ask,
            update.ask_depth,
        );

        if update_count >= max_updates {
            println!("\nReached {} updates, stopping...", max_updates);
            break;
        }
    }

    // --- Example 2: Multiple Symbols ---
    println!("\n--- Example 2: Quick Price Check ---");
    println!("Getting latest prices for multiple symbols...\n");

    let symbols = ["HYPE", "BTC", "ETH", "SOL"];

    for symbol in symbols {
        let market_id = match market_ids.get(symbol) {
            Some(&id) => id,
            None => {
                println!("{:>6}: Market not found", symbol);
                continue;
            }
        };

        let ws = if is_mainnet {
            LighterWebSocket::mainnet()
        } else {
            LighterWebSocket::testnet()
        };

        let (tx, mut rx) = mpsc::unbounded_channel();

        // Subscribe to orderbook with correct market_id
        if let Err(e) = ws.subscribe_orderbook(symbol.to_string(), market_id, tx).await {
            println!("{:>6}: Error - {}", symbol, e);
            continue;
        }

        // Wait for first update with timeout
        match tokio::time::timeout(
            tokio::time::Duration::from_secs(5),
            rx.recv()
        ).await {
            Ok(Some(update)) => {
                let spread = if update.best_bid > rust_decimal::Decimal::ZERO {
                    ((update.best_ask - update.best_bid) / update.best_bid
                        * rust_decimal_macros::dec!(100)).round_dp(4)
                } else {
                    rust_decimal::Decimal::ZERO
                };
                println!("{:>6}: Bid={:>12} Ask={:>12} Spread={}%",
                    symbol,
                    update.best_bid,
                    update.best_ask,
                    spread
                );
            }
            Ok(None) => {
                println!("{:>6}: Channel closed", symbol);
            }
            Err(_) => {
                println!("{:>6}: Timeout", symbol);
            }
        }
    }

    println!("\n=== Example Complete ===");
    Ok(())
}
