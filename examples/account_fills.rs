//! Account fills (trades) monitoring example for Lighter SDK
//!
//! This example demonstrates how to:
//! - Subscribe to real-time account fill/trade notifications
//! - Authenticate WebSocket connection
//! - Handle fill events
//!
//! Run with: cargo run --example account_fills
//!
//! Required environment variables:
//!   LIGHTER_API_KEY_PRIVATE  - Your API private key (40-byte hex)
//!   LIGHTER_API_KEY_INDEX    - API key index (default: 0)
//!   LIGHTER_ACCOUNT_INDEX    - Your account index
//!   LIGHTER_MAINNET          - "true" for mainnet, "false" for testnet (default: true)

use anyhow::Result;
use lighter_sdk::{LighterClient, LighterSigner, LighterWebSocket, FillEvent};
use std::collections::HashMap;
use std::env;
use tokio::sync::mpsc;

/// Fetch market symbols mapping from API
async fn fetch_market_symbols(client: &LighterClient) -> Result<HashMap<i64, String>> {
    // Try to get common markets
    let symbols = ["HYPE", "BTC", "ETH", "SOL", "ARB", "DOGE", "PEPE", "WIF"];
    let mut market_symbols = HashMap::new();

    for symbol in symbols {
        if let Ok(info) = client.get_market_info(symbol).await {
            market_symbols.insert(info.market_id as i64, info.symbol);
        }
    }

    Ok(market_symbols)
}

fn print_help() {
    println!(r#"
Lighter Account Fills Monitor
=============================

Usage:
    cargo run --example account_fills

Description:
    Subscribe to real-time fill/trade notifications for your account.
    This is useful for monitoring order executions and building trading bots.

Environment Variables:
    LIGHTER_API_KEY_PRIVATE  API Key private key (40-byte hex, required)
    LIGHTER_API_KEY_INDEX    API Key index (default: 0)
    LIGHTER_ACCOUNT_INDEX    Account index (required)
    LIGHTER_MAINNET          "true" for mainnet, "false" for testnet (default: true)

Example:
    export LIGHTER_API_KEY_PRIVATE="your_40_byte_hex_key"
    export LIGHTER_ACCOUNT_INDEX="12345"
    cargo run --example account_fills
"#);
}

#[tokio::main]
async fn main() -> Result<()> {
    // Initialize logging
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::from_default_env()
                .add_directive("account_fills=info".parse()?)
                .add_directive("lighter_sdk=info".parse()?)
        )
        .init();

    // Check for help flag
    let args: Vec<String> = env::args().collect();
    if args.len() > 1 && (args[1] == "--help" || args[1] == "-h") {
        print_help();
        return Ok(());
    }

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

    println!("=== Lighter SDK Account Fills Monitor ===\n");
    println!("Configuration:");
    println!("  Network: {}", if is_mainnet { "Mainnet" } else { "Testnet" });
    println!("  Account Index: {}", account_index);
    println!("  API Key Index: {}", api_key_index);
    println!();

    // Create signer
    let signer = LighterSigner::new(&api_key, api_key_index, account_index, is_mainnet)?;
    println!("Signer created. Public key: {}", signer.public_key_hex());

    // Create auth token (valid for 1 hour)
    let auth_token = signer.create_auth_token(3600)?;
    println!("Auth token created (valid for 1 hour)");

    // Create HTTP client to fetch market symbols
    let client = if is_mainnet {
        LighterClient::mainnet(LighterSigner::new(&api_key, api_key_index, account_index, is_mainnet)?)
    } else {
        LighterClient::testnet(LighterSigner::new(&api_key, api_key_index, account_index, is_mainnet)?)
    };

    // Fetch market symbols
    println!("\nFetching market symbols...");
    let market_symbols = fetch_market_symbols(&client).await?;
    println!("Loaded {} markets: {:?}", market_symbols.len(),
        market_symbols.values().collect::<Vec<_>>());

    // Create WebSocket client
    let ws = if is_mainnet {
        LighterWebSocket::mainnet()
    } else {
        LighterWebSocket::testnet()
    };

    // Create channel for fill events
    let (tx, mut rx) = mpsc::unbounded_channel::<FillEvent>();

    // Subscribe to account fills
    println!("\nSubscribing to account fills...");
    ws.subscribe_fills(account_index, auth_token, market_symbols.clone(), tx).await?;

    println!("\n========================================");
    println!("  Monitoring account fills...");
    println!("  Press Ctrl+C to exit");
    println!("========================================\n");

    // Header for fill output
    println!("{:<10} {:>8} {:>6} {:>12} {:>12} {:>10} {:>8}",
        "Time", "Symbol", "Side", "Size", "Price", "USD", "Role");
    println!("{}", "-".repeat(75));

    // Receive and display fill events
    while let Some(fill) = rx.recv().await {
        let time = chrono::Local::now().format("%H:%M:%S");

        // Get symbol name
        let symbol = market_symbols
            .get(&fill.market_id)
            .map(|s| s.as_str())
            .unwrap_or(&fill.symbol);

        // Determine role
        let role = if fill.is_maker { "Maker" } else { "Taker" };

        // Format side with color indicator
        let side_str = if fill.side == "buy" { "BUY " } else { "SELL" };

        println!("{:<10} {:>8} {:>6} {:>12} {:>12} {:>10} {:>8}",
            time,
            symbol,
            side_str,
            fill.quantity,
            fill.price,
            format!("${}", fill.usd_amount),
            role,
        );
    }

    println!("\nFills stream ended.");
    Ok(())
}
