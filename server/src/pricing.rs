// Live FX rate and ticker price fetching. Nothing here is cached in the DB —
// every call hits the external API fresh, per the app's live-fetch design.

use crate::error::Problem;
use crate::holdings;

#[derive(serde::Serialize, Clone)]
pub struct FxRate {
    pub pair: String,
    pub rate: f64,
}

#[derive(serde::Serialize, Clone)]
pub struct TickerPrice {
    pub ticker: String,
    pub price: f64,
    pub currency: String,
}

/// The last answer of the price services. Empty where they had none.
#[derive(Default)]
pub struct Live {
    pub usd_twd_rate: Option<f64>,
    pub prices: std::collections::HashMap<String, f64>,
}

pub fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .unwrap_or_default()
}

// Live USD -> TWD exchange rate, fetched fresh on every call (no DB caching).
// None if the fetch fails, so callers never save or show a made-up rate.
pub async fn fetch_usd_twd_rate(client: &reqwest::Client) -> Option<f64> {
    match client
        .get("https://open.er-api.com/v6/latest/USD")
        .send()
        .await
    {
        Ok(resp) => {
            let rate = resp
                .json::<serde_json::Value>()
                .await
                .ok()
                .and_then(|json| json["rates"]["TWD"].as_f64());
            if rate.is_none() {
                eprintln!("Live FX fetch returned no TWD rate.");
            }
            rate
        }
        Err(e) => {
            eprintln!("Live FX fetch failed: {}", e);
            None
        }
    }
}

pub fn yahoo_symbol(ticker: &str, currency: &str) -> String {
    if currency == "TWD" && !ticker.contains('.') {
        format!("{}.TW", ticker)
    } else {
        ticker.to_string()
    }
}

// Live closing price for a single ticker; returns None if the fetch fails so
// callers can say it's missing instead of showing a fabricated price.
pub async fn fetch_ticker_price(
    client: &reqwest::Client,
    ticker: &str,
    currency: &str,
) -> Option<f64> {
    let symbol = yahoo_symbol(ticker, currency);
    let url = format!(
        "https://query1.finance.yahoo.com/v8/finance/chart/{}",
        symbol
    );
    match client
        .get(&url)
        .header(
            "User-Agent",
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36",
        )
        .send()
        .await
    {
        Ok(resp) => resp
            .json::<serde_json::Value>()
            .await
            .ok()
            .and_then(|json| json["chart"]["result"][0]["meta"]["regularMarketPrice"].as_f64()),
        Err(e) => {
            eprintln!("Live price fetch failed for ticker {}: {}", ticker, e);
            None
        }
    }
}

// Fetches a live closing price for every ticker that is held, or will be after
// the next update. Tickers whose fetch fails are simply omitted from the result.
pub async fn fetch_live_ticker_prices(
    client: &reqwest::Client,
    pool: &sqlx::SqlitePool,
) -> Result<Vec<TickerPrice>, Problem> {
    let holdings = holdings::to_price(&mut *pool.acquire().await?).await?;

    let mut handles = Vec::with_capacity(holdings.len());
    for (ticker, currency) in holdings {
        let client = client.clone();
        handles.push(tokio::spawn(async move {
            let price = fetch_ticker_price(&client, &ticker, &currency).await;
            price.map(|price| TickerPrice {
                ticker,
                price,
                currency,
            })
        }));
    }

    let mut prices = Vec::new();
    for handle in handles {
        if let Ok(Some(price)) = handle.await {
            prices.push(price);
        }
    }
    Ok(prices)
}
