use crate::db::Db;
use crate::error::Problem;
use crate::pricing::{
    FxRate, Live, TickerPrice, fetch_live_ticker_prices, fetch_usd_twd_rate, http_client,
};
use axum::{Json, extract::State};

// Valuation Data — fetched live on every request, nothing is cached in the DB.
// The pages use the last answer.
#[derive(serde::Serialize)]
pub struct ValuationResponse {
    rates: Vec<FxRate>,
    prices: Vec<TickerPrice>,
}

pub async fn get_valuation(State(db): State<Db>) -> Result<Json<ValuationResponse>, Problem> {
    let client = http_client();
    let (rate, prices) = tokio::join!(
        fetch_usd_twd_rate(&client),
        fetch_live_ticker_prices(&client, &db.pool)
    );

    let prices = prices?;
    *db.live.write().await = Live {
        usd_twd_rate: rate,
        prices: prices.iter().map(|p| (p.ticker.clone(), p.price)).collect(),
    };

    // Empty when the rate couldn't be fetched, like a missing ticker price.
    let rates = rate
        .map(|rate| FxRate {
            pair: "USD_TWD".to_string(),
            rate,
        })
        .into_iter()
        .collect();

    Ok(Json(ValuationResponse { rates, prices }))
}
