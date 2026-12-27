use crate::db::{Db, Investment};
use crate::error::{Problem, refuse};
use crate::holdings;
use crate::pricing::{fetch_ticker_price, http_client};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use sqlx::SqliteConnection;

/// What is held, as the last update left it.
pub async fn list_investments(State(db): State<Db>) -> Result<Json<Vec<Investment>>, Problem> {
    let mut conn = db.pool.acquire().await?;
    Ok(Json(holdings::all(&mut conn, false).await?))
}

#[derive(serde::Deserialize)]
pub struct Correction {
    shares: f64,
    cost_basis: f64,
}

pub async fn correct_item(
    State(db): State<Db>,
    Path(id): Path<String>,
    Json(item): Json<Correction>,
) -> Result<StatusCode, Problem> {
    if item.shares <= 0.0 {
        return refuse("Units must be above 0. To take a holding out, record a sale.");
    }
    if item.cost_basis < 0.0 {
        return refuse("The cost can't be below 0.");
    }
    let mut tx = db.pool.begin().await?;
    holdings::correct(&mut tx, &id, item.shares, item.cost_basis).await?;
    let (ticker, currency): (String, String) =
        sqlx::query_as("SELECT ticker, currency FROM investments WHERE id = ?")
            .bind(&id)
            .fetch_one(&mut *tx)
            .await?;
    tx.commit().await?;
    // After a split, the price fetched before it would be far too high.
    let price = fetch_ticker_price(&http_client(), &ticker, &currency).await;
    let mut live = db.live.write().await;
    match price {
        Some(price) => live.prices.insert(ticker, price),
        None => live.prices.remove(&ticker),
    };
    Ok(StatusCode::NO_CONTENT)
}

/// Shares owned before Aura, with only their total cost.
#[derive(serde::Deserialize)]
pub struct Import {
    ticker: String,
    currency: String,
    shares: f64,
    cost_basis: f64,
    /// Needed only for the first of a ticker.
    #[serde(default)]
    name: Option<String>,
    #[serde(default, rename = "type")]
    holding_type: Option<String>,
}

/// Adds them to what is held, on every tab at once.
pub async fn import_shares(
    State(db): State<Db>,
    Json(import): Json<Import>,
) -> Result<StatusCode, Problem> {
    let ticker = import.ticker.trim().to_uppercase();
    if ticker.is_empty() {
        return refuse("The ticker is missing.");
    }
    if import.shares <= 0.0 {
        return refuse("Units must be above 0.");
    }
    if import.cost_basis < 0.0 {
        return refuse("The cost can't be below 0.");
    }
    let holding = (ticker.as_str(), import.currency.as_str());
    let price = fetch_ticker_price(&http_client(), &ticker, &import.currency).await;
    let mut tx = db.pool.begin().await?;
    if !is_known(&mut tx, holding).await? {
        add_security(&mut tx, holding, &import.name, &import.holding_type).await?;
    }
    holdings::import(&mut tx, holding, import.shares, import.cost_basis, price).await?;
    tx.commit().await?;
    if let Some(price) = price {
        db.live.write().await.prices.insert(ticker, price);
    }
    Ok(StatusCode::CREATED)
}

pub async fn remove_import(
    State(db): State<Db>,
    Path(id): Path<String>,
) -> Result<StatusCode, Problem> {
    let mut tx = db.pool.begin().await?;
    holdings::remove_import(&mut tx, &id).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn is_known(
    conn: &mut SqliteConnection,
    (ticker, currency): (&str, &str),
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT COUNT(*) > 0 FROM securities WHERE ticker = ? AND currency = ?")
        .bind(ticker)
        .bind(currency)
        .fetch_one(conn)
        .await
}

/// Adds a stock, ETF or fund that wasn't held before.
pub async fn add_security(
    conn: &mut SqliteConnection,
    (ticker, currency): (&str, &str),
    name: &Option<String>,
    holding_type: &Option<String>,
) -> Result<(), Problem> {
    let name = name.as_deref().unwrap_or("").trim();
    let holding_type = holding_type.as_deref().unwrap_or("");
    if name.is_empty() || holding_type.is_empty() {
        return refuse(format!("{ticker} is new. Enter its name and kind too."));
    }
    sqlx::query("INSERT INTO securities (ticker, currency, name, type) VALUES (?, ?, ?, ?)")
        .bind(ticker)
        .bind(currency)
        .bind(name)
        .bind(holding_type)
        .execute(conn)
        .await?;
    Ok(())
}
