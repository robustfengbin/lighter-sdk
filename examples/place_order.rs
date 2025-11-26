//! Lighter 交易示例
//!
//! 支持：
//! - 市价单/限价单开仓（按数量）
//! - 平仓（reduce_only 模式）
//! - 取消订单
//! - 设置杠杆
//! - 查询仓位
//!
//! 用法：
//!   cargo run --example place_order -- --help
//!
//! 示例：
//!   # 限价买入 0.5 个 HYPE，价格 25.0
//!   cargo run --example place_order -- limit buy HYPE 0.5 25.0
//!
//!   # 市价卖出 0.5 个 HYPE
//!   cargo run --example place_order -- market sell HYPE 0.5
//!
//!   # 平仓 HYPE
//!   cargo run --example place_order -- close HYPE
//!
//!   # 查询仓位
//!   cargo run --example place_order -- position HYPE

use anyhow::Result;
use lighter_sdk::{LighterClient, LighterSigner, MarketInfo};
use rust_decimal::Decimal;
use std::env;
use std::str::FromStr;
use tracing::info;

/// 价格精度对齐（向下取整）
fn align_price(price: Decimal, market: &MarketInfo) -> Decimal {
    let scale = Decimal::from(10_i64.pow(market.supported_price_decimals));
    (price * scale).floor() / scale
}

/// 数量精度对齐（向下取整）
fn align_quantity(quantity: Decimal, market: &MarketInfo) -> Decimal {
    let scale = Decimal::from(10_i64.pow(market.supported_size_decimals));
    (quantity * scale).floor() / scale
}

/// 配置
struct Config {
    api_key_private: String,
    api_key_index: u8,
    account_index: i64,
    is_mainnet: bool,
}

impl Config {
    fn from_env() -> Result<Self> {
        let api_key_private = env::var("LIGHTER_API_KEY_PRIVATE")
            .expect("需要设置 LIGHTER_API_KEY_PRIVATE 环境变量");

        let api_key_index: u8 = env::var("LIGHTER_API_KEY_INDEX")
            .unwrap_or_else(|_| "0".to_string())
            .parse()
            .expect("LIGHTER_API_KEY_INDEX 必须是数字");

        let account_index: i64 = env::var("LIGHTER_ACCOUNT_INDEX")
            .expect("需要设置 LIGHTER_ACCOUNT_INDEX 环境变量")
            .parse()
            .expect("LIGHTER_ACCOUNT_INDEX 必须是数字");

        let is_mainnet = env::var("LIGHTER_MAINNET")
            .map(|v| v == "true" || v == "1")
            .unwrap_or(true);

        Ok(Self {
            api_key_private,
            api_key_index,
            account_index,
            is_mainnet,
        })
    }
}

/// 打印帮助信息
fn print_help() {
    println!(r#"
Lighter 交易示例

用法:
    place_order <command> [options]

命令:
    limit <buy|sell> <symbol> <quantity> <price> [--reduce]
        下限价单
        示例: limit buy HYPE 0.5 25.0
              limit sell HYPE 0.5 26.0 --reduce

    market <buy|sell> <symbol> <quantity> [--reduce]
        下市价单
        示例: market buy HYPE 0.5
              market sell HYPE 0.5 --reduce

    close <symbol>
        平仓指定币种
        示例: close HYPE

    position [symbol]
        查询仓位
        示例: position HYPE
              position

    cancel <symbol> <order_index>
        取消订单
        示例: cancel HYPE 12345

    leverage <symbol> <leverage>
        设置杠杆
        示例: leverage HYPE 10

    account
        查询账户信息

    market_info <symbol>
        查询市场信息
        示例: market_info HYPE

环境变量:
    LIGHTER_API_KEY_PRIVATE  API Key 私钥 (必需, 40 字节十六进制)
    LIGHTER_API_KEY_INDEX    API Key 索引 (默认: 0)
    LIGHTER_ACCOUNT_INDEX    账户索引 (必需)
    LIGHTER_MAINNET          是否主网 (默认: true)
"#);
}

#[tokio::main]
async fn main() -> Result<()> {
    // 加载 .env 文件
    dotenv::dotenv().ok();

    // 初始化日志
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::from_default_env()
                .add_directive("place_order=info".parse()?)
                .add_directive("lighter_sdk=info".parse()?)
        )
        .init();

    let args: Vec<String> = env::args().collect();

    if args.len() < 2 || args[1] == "--help" || args[1] == "-h" {
        print_help();
        return Ok(());
    }

    let command = &args[1];

    // 加载配置
    let config = Config::from_env()?;

    info!("配置信息:");
    info!("  Network: {}", if config.is_mainnet { "Mainnet" } else { "Testnet" });
    info!("  Account Index: {}", config.account_index);
    info!("  API Key Index: {}", config.api_key_index);

    // 创建签名器
    let signer = LighterSigner::new(
        &config.api_key_private,
        config.api_key_index,
        config.account_index,
        config.is_mainnet,
    )?;

    info!("公钥: {}", signer.public_key_hex());

    // 创建客户端
    let client = if config.is_mainnet {
        LighterClient::mainnet(signer)
    } else {
        LighterClient::testnet(signer)
    };

    // 同步 nonce
    info!("同步 nonce...");
    client.sync_nonce().await?;
    info!("当前 nonce: {}", client.signer().current_nonce());

    match command.as_str() {
        "limit" => {
            // limit <buy|sell> <symbol> <quantity> <price> [--reduce]
            if args.len() < 6 {
                println!("用法: limit <buy|sell> <symbol> <quantity> <price> [--reduce]");
                return Ok(());
            }

            let side = &args[2];
            let symbol = &args[3];
            let quantity: Decimal = args[4].parse()?;
            let price: Decimal = args[5].parse()?;
            let reduce_only = args.get(6).map(|s| s == "--reduce").unwrap_or(false);
            let is_buy = side == "buy";

            // 获取市场信息并对齐精度
            let market = client.get_market_info(symbol).await?;
            let aligned_price = align_price(price, &market);
            let aligned_quantity = align_quantity(quantity, &market);

            info!("准备下限价单:");
            info!("  Symbol: {} (market_id={})", symbol, market.market_id);
            info!("  Side: {}", if is_buy { "BUY" } else { "SELL" });
            info!("  Quantity: {} -> {} (精度对齐)", quantity, aligned_quantity);
            info!("  Price: {} -> {} (精度对齐)", price, aligned_price);
            info!("  Reduce Only: {}", reduce_only);
            info!("  Price Decimals: {}, Size Decimals: {}",
                market.supported_price_decimals, market.supported_size_decimals);

            let result = client.place_limit_order(
                symbol,
                aligned_price,
                aligned_quantity,
                is_buy,
                reduce_only,
            ).await?;

            info!("✅ 限价单已提交:");
            info!("  Order ID: {}", result.order_id);
            info!("  TX Hash: {:?}", result.tx_hash);
            info!("  Status: {}", result.status);
        }

        "market" => {
            // market <buy|sell> <symbol> <quantity> [--reduce]
            if args.len() < 5 {
                println!("用法: market <buy|sell> <symbol> <quantity> [--reduce]");
                return Ok(());
            }

            let side = &args[2];
            let symbol = &args[3];
            let quantity: Decimal = args[4].parse()?;
            let reduce_only = args.get(5).map(|s| s == "--reduce").unwrap_or(false);
            let is_buy = side == "buy";

            // 获取市场信息和当前价格
            let market = client.get_market_info(symbol).await?;
            let (best_bid, best_ask) = client.get_best_prices(symbol).await?;

            // 计算滑点价格 (买入加2%，卖出减2%)
            let raw_slippage_price = if is_buy {
                best_ask * Decimal::from_str("1.02")?
            } else {
                best_bid * Decimal::from_str("0.98")?
            };

            let aligned_slippage_price = align_price(raw_slippage_price, &market);
            let aligned_quantity = align_quantity(quantity, &market);

            info!("准备下市价单:");
            info!("  Symbol: {} (market_id={})", symbol, market.market_id);
            info!("  Side: {}", if is_buy { "BUY" } else { "SELL" });
            info!("  Quantity: {} -> {} (精度对齐)", quantity, aligned_quantity);
            info!("  Best Bid: {}, Best Ask: {}", best_bid, best_ask);
            info!("  Slippage Price: {} -> {} (2%滑点)", raw_slippage_price, aligned_slippage_price);
            info!("  Reduce Only: {}", reduce_only);

            let result = client.place_market_order(
                symbol,
                aligned_quantity,
                is_buy,
                reduce_only,
                aligned_slippage_price,
            ).await?;

            info!("✅ 市价单已提交:");
            info!("  Order ID: {}", result.order_id);
            info!("  TX Hash: {:?}", result.tx_hash);
            info!("  Status: {}", result.status);
        }

        "close" => {
            // close <symbol>
            if args.len() < 3 {
                println!("用法: close <symbol>");
                return Ok(());
            }

            let symbol = &args[2];

            let position = client.get_position(symbol).await?;

            match position {
                Some((size, entry_price)) => {
                    let direction = if size > Decimal::ZERO { "多仓" } else { "空仓" };
                    info!("当前仓位:");
                    info!("  Size: {} ({})", size.abs(), direction);
                    info!("  Entry Price: {}", entry_price);

                    info!("平仓中...");
                    client.close_position(symbol).await?;
                    info!("✅ 平仓成功");
                }
                None => {
                    info!("当前没有 {} 仓位", symbol);
                }
            }
        }

        "position" => {
            // position [symbol]
            let symbol = args.get(2);

            let account = client.get_account_info().await?;

            info!("账户信息:");
            info!("  Account Index: {}", account.index);
            info!("  Collateral: {}", account.collateral);
            info!("  Available Balance: {}", account.available_balance);

            if account.positions.is_empty() {
                info!("当前没有持仓");
            } else {
                info!("持仓列表:");
                for pos in &account.positions {
                    let pos_symbol = pos.symbol.as_deref()
                        .or(pos.market_symbol.as_deref())
                        .unwrap_or("Unknown");

                    // 如果指定了 symbol，只显示该 symbol 的仓位
                    if let Some(s) = symbol {
                        if pos_symbol != s {
                            continue;
                        }
                    }

                    let size: Decimal = pos.position.parse().unwrap_or_default();
                    if size != Decimal::ZERO {
                        let direction = if pos.sign > 0 { "多" } else { "空" };
                        info!("  {} {} {} @ {} (PnL: {})",
                            pos_symbol, direction, size.abs(), pos.avg_entry_price, pos.unrealized_pnl);
                    }
                }
            }
        }

        "cancel" => {
            // cancel <symbol> <order_index>
            if args.len() < 4 {
                println!("用法: cancel <symbol> <order_index>");
                return Ok(());
            }

            let symbol = &args[2];
            let order_index: i64 = args[3].parse()?;

            info!("取消订单: {} order_index={}", symbol, order_index);

            client.cancel_order(symbol, order_index).await?;
            info!("✅ 订单已取消");
        }

        "leverage" => {
            // leverage <symbol> <leverage>
            if args.len() < 4 {
                println!("用法: leverage <symbol> <leverage>");
                return Ok(());
            }

            let symbol = &args[2];
            let leverage: u32 = args[3].parse()?;

            info!("设置杠杆: {} -> {}x (Cross Margin)", symbol, leverage);

            client.set_leverage(symbol, leverage, true).await?;
            info!("✅ 杠杆已设置");
        }

        "account" => {
            let account = client.get_account_info().await?;

            println!("\n========== 账户信息 ==========");
            println!("  Account Index: {}", account.index);
            println!("  L1 Address: {}", account.l1_address);
            println!("  Collateral: {}", account.collateral);
            println!("  Available Balance: {}", account.available_balance);
            println!("  Total Asset Value: {}", account.total_asset_value);
            println!("  Positions: {}", account.positions.len());
            println!("================================\n");
        }

        "market_info" => {
            // market_info <symbol>
            if args.len() < 3 {
                println!("用法: market_info <symbol>");
                return Ok(());
            }

            let symbol = &args[2];
            let market = client.get_market_info(symbol).await?;
            let (best_bid, best_ask) = client.get_best_prices(symbol).await?;

            println!("\n========== {} 市场信息 ==========", symbol);
            println!("  Market ID: {}", market.market_id);
            println!("  Symbol: {}", market.symbol);
            println!("  Price Decimals: {}", market.supported_price_decimals);
            println!("  Size Decimals: {}", market.supported_size_decimals);
            println!("  Min Base Amount: {}", market.min_base_amount);
            println!("  Min Quote Amount: {}", market.min_quote_amount);
            println!("  ---");
            println!("  Best Bid: {}", best_bid);
            println!("  Best Ask: {}", best_ask);
            println!("  Spread: {} ({:.4} bps)",
                best_ask - best_bid,
                (best_ask - best_bid) / best_bid * Decimal::from(10000));
            println!("===================================\n");
        }

        _ => {
            println!("未知命令: {}", command);
            print_help();
        }
    }

    Ok(())
}
