//! Lighter WebSocket Client
//!
//! Real-time data streaming via WebSocket for orderbook updates and fills.

use anyhow::Result;
use futures_util::{SinkExt, StreamExt};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::mpsc;
use tokio::time::{interval, Duration};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tracing::{info, warn, error, debug};

use crate::types::{OrderBookUpdate, FillEvent, endpoints};

/// Lighter WebSocket client
///
/// Provides real-time streaming of orderbook updates and fill notifications.
///
/// # Example
///
/// ```no_run
/// use lighter_sdk::LighterWebSocket;
/// use tokio::sync::mpsc;
///
/// # async fn example() -> anyhow::Result<()> {
/// let ws = LighterWebSocket::new(true); // mainnet
/// let (tx, mut rx) = mpsc::unbounded_channel();
///
/// // Subscribe to HYPE orderbook (market_id = 0)
/// ws.subscribe_orderbook("HYPE".to_string(), 0, tx).await?;
///
/// // Receive updates
/// while let Some(update) = rx.recv().await {
///     println!("Best bid: {}, Best ask: {}", update.best_bid, update.best_ask);
/// }
/// # Ok(())
/// # }
/// ```
#[derive(Clone)]
pub struct LighterWebSocket {
    ws_url: String,
    connected: Arc<AtomicBool>,
    fills_connected: Arc<AtomicBool>,
}

#[derive(Debug, Serialize)]
struct SubscribeMessage {
    #[serde(rename = "type")]
    msg_type: String,
    channel: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    auth: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OrderBookEntry {
    price: String,
    size: String,
}

#[derive(Debug, Deserialize)]
struct OrderBookData {
    #[serde(default)]
    asks: Vec<OrderBookEntry>,
    #[serde(default)]
    bids: Vec<OrderBookEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum WsMessage {
    OrderBookMessage {
        #[allow(dead_code)]
        channel: String,
        order_book: OrderBookData,
    },
    Connected {
        #[serde(rename = "type")]
        #[allow(dead_code)]
        msg_type: String,
    },
    Ping {
        #[serde(rename = "type")]
        #[allow(dead_code)]
        msg_type: String,
    },
}

impl LighterWebSocket {
    /// Create a new WebSocket client for mainnet
    ///
    /// # Example
    ///
    /// ```no_run
    /// use lighter_sdk::LighterWebSocket;
    ///
    /// let ws = LighterWebSocket::mainnet();
    /// ```
    pub fn mainnet() -> Self {
        Self::new(true)
    }

    /// Create a new WebSocket client for testnet
    ///
    /// # Example
    ///
    /// ```no_run
    /// use lighter_sdk::LighterWebSocket;
    ///
    /// let ws = LighterWebSocket::testnet();
    /// ```
    pub fn testnet() -> Self {
        Self::new(false)
    }

    /// Create a new WebSocket client
    ///
    /// # Arguments
    /// * `is_mainnet` - true for mainnet, false for testnet
    pub fn new(is_mainnet: bool) -> Self {
        let ws_url = if is_mainnet {
            endpoints::MAINNET_WS.to_string()
        } else {
            endpoints::TESTNET_WS.to_string()
        };

        Self {
            ws_url,
            connected: Arc::new(AtomicBool::new(false)),
            fills_connected: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Check if orderbook WebSocket is connected
    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }

    /// Check if fills WebSocket is connected
    pub fn is_fills_connected(&self) -> bool {
        self.fills_connected.load(Ordering::Relaxed)
    }

    /// Subscribe to orderbook updates
    ///
    /// # Arguments
    /// * `symbol` - Trading symbol for logging
    /// * `market_id` - Market ID to subscribe to
    /// * `tx` - Channel sender for receiving updates
    ///
    /// # Example
    ///
    /// ```no_run
    /// use lighter_sdk::LighterWebSocket;
    /// use tokio::sync::mpsc;
    ///
    /// # async fn example() -> anyhow::Result<()> {
    /// let ws = LighterWebSocket::new(true);
    /// let (tx, mut rx) = mpsc::unbounded_channel();
    ///
    /// ws.subscribe_orderbook("HYPE".to_string(), 0, tx).await?;
    ///
    /// while let Some(update) = rx.recv().await {
    ///     println!("Bid: {} Ask: {}", update.best_bid, update.best_ask);
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub async fn subscribe_orderbook(
        &self,
        symbol: String,
        market_id: i64,
        tx: mpsc::UnboundedSender<OrderBookUpdate>,
    ) -> Result<()> {
        let ws_url = self.ws_url.clone();
        let connected = self.connected.clone();

        tokio::spawn(async move {
            let mut retry_delay = 1;

            loop {
                match Self::run_orderbook_subscription(&ws_url, &symbol, market_id, &tx, &connected).await {
                    Ok(_) => {
                        info!("WebSocket disconnected normally");
                        retry_delay = 1;
                    }
                    Err(e) => {
                        error!("WebSocket error: {}", e);
                    }
                }

                connected.store(false, Ordering::Relaxed);
                info!("Reconnecting in {}s...", retry_delay);
                tokio::time::sleep(tokio::time::Duration::from_secs(retry_delay)).await;
                retry_delay = (retry_delay * 2).min(60);
            }
        });

        Ok(())
    }

    async fn run_orderbook_subscription(
        ws_url: &str,
        symbol: &str,
        market_id: i64,
        tx: &mpsc::UnboundedSender<OrderBookUpdate>,
        connected: &Arc<AtomicBool>,
    ) -> Result<()> {
        info!("Connecting to WebSocket: {}", ws_url);

        let (ws_stream, _) = connect_async(ws_url).await?;
        let (mut write, mut read) = ws_stream.split();

        // Wait for connected message
        while let Some(msg) = read.next().await {
            match msg? {
                Message::Text(text) => {
                    if text.contains("\"type\":\"connected\"") {
                        info!("WebSocket connected");
                        connected.store(true, Ordering::Relaxed);
                        break;
                    }
                }
                _ => {}
            }
        }

        // Subscribe to orderbook
        let subscribe = SubscribeMessage {
            msg_type: "subscribe".to_string(),
            channel: format!("order_book/{}", market_id),
            auth: None,
        };
        let subscribe_json = serde_json::to_string(&subscribe)?;
        write.send(Message::Text(subscribe_json)).await?;
        info!("Subscribed to {} orderbook (market_id={})", symbol, market_id);

        // Local orderbook state
        let mut local_bids: BTreeMap<Decimal, Decimal> = BTreeMap::new();
        let mut local_asks: BTreeMap<Decimal, Decimal> = BTreeMap::new();

        // Heartbeat interval
        let mut heartbeat_interval = interval(Duration::from_secs(30));
        heartbeat_interval.tick().await;

        // Message loop
        loop {
            tokio::select! {
                msg_result = read.next() => {
                    match msg_result {
                        Some(Ok(msg)) => {
                            match msg {
                                Message::Text(text) => {
                                    // Handle ping
                                    if text.contains("\"type\":\"ping\"") {
                                        let _ = write.send(Message::Text(r#"{"type":"pong"}"#.to_string())).await;
                                        continue;
                                    }

                                    // Parse message
                                    match serde_json::from_str::<WsMessage>(&text) {
                                        Ok(ws_msg) => {
                                            match ws_msg {
                                                WsMessage::OrderBookMessage { order_book, .. } => {
                                                    // Update local orderbook
                                                    for entry in &order_book.bids {
                                                        if let (Ok(price), Ok(size)) = (entry.price.parse::<Decimal>(), entry.size.parse::<Decimal>()) {
                                                            if size == Decimal::ZERO {
                                                                local_bids.remove(&price);
                                                            } else {
                                                                local_bids.insert(price, size);
                                                            }
                                                        }
                                                    }
                                                    for entry in &order_book.asks {
                                                        if let (Ok(price), Ok(size)) = (entry.price.parse::<Decimal>(), entry.size.parse::<Decimal>()) {
                                                            if size == Decimal::ZERO {
                                                                local_asks.remove(&price);
                                                            } else {
                                                                local_asks.insert(price, size);
                                                            }
                                                        }
                                                    }

                                                    // Build update
                                                    if let Some(update) = Self::build_orderbook_update(symbol, &local_bids, &local_asks) {
                                                        let _ = tx.send(update);
                                                    }
                                                }
                                                _ => {}
                                            }
                                        }
                                        Err(e) => {
                                            error!("Failed to parse message: {}", e);
                                        }
                                    }
                                }
                                Message::Close(_) => {
                                    info!("WebSocket closed");
                                    break;
                                }
                                _ => {}
                            }
                        }
                        Some(Err(e)) => {
                            error!("WebSocket read error: {}", e);
                            break;
                        }
                        None => {
                            info!("WebSocket connection closed");
                            break;
                        }
                    }
                }
                _ = heartbeat_interval.tick() => {
                    if let Err(e) = write.send(Message::Text(r#"{"type":"ping"}"#.to_string())).await {
                        error!("Failed to send heartbeat: {}", e);
                        break;
                    }
                    debug!("Sent heartbeat");
                }
            }
        }

        connected.store(false, Ordering::Relaxed);
        Ok(())
    }

    fn build_orderbook_update(
        symbol: &str,
        bids: &BTreeMap<Decimal, Decimal>,
        asks: &BTreeMap<Decimal, Decimal>,
    ) -> Option<OrderBookUpdate> {
        // Best bid is highest, best ask is lowest
        let best_bid = *bids.iter().next_back()?.0;
        let best_ask = *asks.iter().next()?.0;

        // Calculate depth (top 5 levels)
        let bid_depth: Decimal = bids.iter().rev().take(5)
            .map(|(_, size)| *size)
            .sum();
        let ask_depth: Decimal = asks.iter().take(5)
            .map(|(_, size)| *size)
            .sum();

        Some(OrderBookUpdate {
            symbol: symbol.to_string(),
            best_bid,
            best_ask,
            bid_depth,
            ask_depth,
            timestamp: chrono::Utc::now().timestamp_millis(),
        })
    }

    /// Subscribe to account fills (trades)
    ///
    /// # Arguments
    /// * `account_index` - Account index to subscribe to
    /// * `auth_token` - Authentication token from signer
    /// * `market_symbols` - Map of market_id to symbol for labeling
    /// * `tx` - Channel sender for receiving fill events
    pub async fn subscribe_fills(
        &self,
        account_index: i64,
        auth_token: String,
        market_symbols: HashMap<i64, String>,
        tx: mpsc::UnboundedSender<FillEvent>,
    ) -> Result<()> {
        let ws_url = self.ws_url.clone();
        let connected = self.fills_connected.clone();

        tokio::spawn(async move {
            let mut retry_delay = 1;

            loop {
                match Self::run_fills_subscription(
                    &ws_url,
                    account_index,
                    &auth_token,
                    &market_symbols,
                    &tx,
                    &connected,
                ).await {
                    Ok(_) => {
                        info!("Fills WebSocket disconnected normally");
                        retry_delay = 1;
                    }
                    Err(e) => {
                        error!("Fills WebSocket error: {}", e);
                    }
                }

                connected.store(false, Ordering::Relaxed);
                info!("Fills WebSocket reconnecting in {}s...", retry_delay);
                tokio::time::sleep(tokio::time::Duration::from_secs(retry_delay)).await;
                retry_delay = (retry_delay * 2).min(60);
            }
        });

        Ok(())
    }

    async fn run_fills_subscription(
        ws_url: &str,
        account_index: i64,
        auth_token: &str,
        market_symbols: &HashMap<i64, String>,
        tx: &mpsc::UnboundedSender<FillEvent>,
        connected: &Arc<AtomicBool>,
    ) -> Result<()> {
        info!("Connecting to fills WebSocket: {}", ws_url);

        let (ws_stream, _) = connect_async(ws_url).await?;
        let (mut write, mut read) = ws_stream.split();

        // Wait for connected message
        while let Some(msg) = read.next().await {
            match msg? {
                Message::Text(text) => {
                    if text.contains("\"type\":\"connected\"") {
                        info!("Fills WebSocket connected");
                        connected.store(true, Ordering::Relaxed);
                        break;
                    }
                }
                _ => {}
            }
        }

        // Subscribe to account trades
        let subscribe = SubscribeMessage {
            msg_type: "subscribe".to_string(),
            channel: format!("account_all_trades/{}", account_index),
            auth: Some(auth_token.to_string()),
        };
        let subscribe_json = serde_json::to_string(&subscribe)?;
        write.send(Message::Text(subscribe_json)).await?;
        info!("Subscribed to account fills (account_index={})", account_index);

        // Heartbeat interval
        let mut heartbeat_interval = interval(Duration::from_secs(30));
        heartbeat_interval.tick().await;

        // Message loop
        loop {
            tokio::select! {
                msg_result = read.next() => {
                    match msg_result {
                        Some(Ok(msg)) => {
                            match msg {
                                Message::Text(text) => {
                                    // Handle ping
                                    if text.contains("\"type\":\"ping\"") {
                                        let _ = write.send(Message::Text(r#"{"type":"pong"}"#.to_string())).await;
                                        continue;
                                    }

                                    // Parse fills message
                                    if text.contains("account_all_trades") {
                                        if let Ok(msg) = serde_json::from_str::<AccountTradesMessage>(&text) {
                                            for (market_id_str, trades) in &msg.trades {
                                                let market_id: i64 = market_id_str.parse().unwrap_or(0);
                                                let symbol = market_symbols
                                                    .get(&market_id)
                                                    .cloned()
                                                    .unwrap_or_else(|| format!("UNKNOWN_{}", market_id));

                                                for trade in trades {
                                                    let is_my_ask = trade.ask_account_id == account_index;
                                                    let side = if is_my_ask { "sell" } else { "buy" };
                                                    let is_maker = (is_my_ask && trade.is_maker_ask)
                                                        || (!is_my_ask && !trade.is_maker_ask);

                                                    let price: Decimal = trade.price.parse().unwrap_or_default();
                                                    let quantity: Decimal = trade.size.parse().unwrap_or_default();
                                                    let usd_amount: Decimal = trade.usd_amount.parse().unwrap_or_default();

                                                    let fill_event = FillEvent {
                                                        trade_id: trade.trade_id,
                                                        symbol: symbol.clone(),
                                                        market_id,
                                                        side: side.to_string(),
                                                        price,
                                                        quantity,
                                                        usd_amount,
                                                        is_maker,
                                                        timestamp: trade.timestamp,
                                                    };

                                                    if let Err(e) = tx.send(fill_event.clone()) {
                                                        warn!("Failed to send fill event: {}", e);
                                                    } else {
                                                        info!(
                                                            "Fill: {} {} {} @ {} (${})",
                                                            symbol, side, quantity, price, usd_amount
                                                        );
                                                    }
                                                }
                                            }
                                        }
                                    } else if text.contains("\"error\"") {
                                        error!("WebSocket error: {}", text);
                                    }
                                }
                                Message::Close(_) => {
                                    info!("Fills WebSocket closed");
                                    break;
                                }
                                _ => {}
                            }
                        }
                        Some(Err(e)) => {
                            error!("Fills WebSocket read error: {}", e);
                            break;
                        }
                        None => {
                            info!("Fills WebSocket connection closed");
                            break;
                        }
                    }
                }
                _ = heartbeat_interval.tick() => {
                    if let Err(e) = write.send(Message::Text(r#"{"type":"ping"}"#.to_string())).await {
                        error!("Failed to send fills heartbeat: {}", e);
                        break;
                    }
                    debug!("Sent fills heartbeat");
                }
            }
        }

        connected.store(false, Ordering::Relaxed);
        Ok(())
    }
}

/// Trade info from WebSocket
#[derive(Debug, Deserialize)]
struct TradeInfo {
    trade_id: i64,
    #[serde(default)]
    #[allow(dead_code)]
    market_id: i64,
    size: String,
    price: String,
    #[serde(default)]
    usd_amount: String,
    #[serde(default)]
    is_maker_ask: bool,
    #[serde(default)]
    ask_account_id: i64,
    #[serde(default)]
    #[allow(dead_code)]
    bid_account_id: i64,
    #[serde(default)]
    timestamp: i64,
}

/// Account trades WebSocket message
#[derive(Debug, Deserialize)]
struct AccountTradesMessage {
    #[allow(dead_code)]
    channel: String,
    trades: HashMap<String, Vec<TradeInfo>>,
}
