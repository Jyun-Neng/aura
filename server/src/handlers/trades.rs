use crate::db::{Db, Trade};
use crate::error::{Problem, refuse};
use crate::handlers::{add_security, check_open, is_known};
use crate::holdings;
use crate::validate::check_date;
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
};
use sqlx::{SqliteConnection, SqlitePool};
use uuid::Uuid;

// A saved trade changes what is held at the next update of its month: see
// holdings.rs, which also works out what the units of a sale had cost. Bank
// balances are never touched.

const COLUMNS: &str = "id, date, kind, ticker, shares, amount, cost_basis, currency, note";

#[derive(serde::Deserialize)]
pub struct TradeRequest {
    #[serde(flatten)]
    pub trade: Trade,
    /// Needed only when a trade is the first of its ticker.
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub holding_type: Option<String>,
}

/// Puts a request in the form it's stored in, or says what's wrong with it.
fn tidy(mut trade: Trade) -> Result<Trade, Problem> {
    trade.ticker = trade.ticker.trim().to_uppercase();
    check_date("date", Some(&trade.date))?;
    if trade.ticker.is_empty() {
        return refuse("The ticker is missing.");
    }
    match trade.kind.as_str() {
        "opening" => return refuse("Import shares you already own on Investments."),
        "option_premium" | "dividend" => trade.shares = 0.0,
        _ if trade.shares <= 0.0 => return refuse("Units must be above 0."),
        _ => {}
    }
    if trade.amount <= 0.0 {
        return refuse("The amount must be above 0.");
    }
    // Worked out once the sale is stored.
    trade.cost_basis = (trade.kind == "sell").then_some(0.0);
    Ok(trade)
}

fn moves_units(trade: &Trade) -> bool {
    !matches!(trade.kind.as_str(), "option_premium" | "dividend")
}

/// Checks a trade that was saved or deleted against the others of its ticker.
async fn settle(conn: &mut SqliteConnection, trade: &Trade) -> Result<(), Problem> {
    if moves_units(trade) {
        holdings::check(conn, &trade.ticker, &trade.currency).await?;
        holdings::forget(conn, &trade.ticker, &trade.currency).await?;
    }
    Ok(())
}

async fn find(conn: &mut SqliteConnection, id: &str) -> Result<Trade, Problem> {
    sqlx::query_as(&format!("SELECT {} FROM trades WHERE id = ?", COLUMNS))
        .bind(id)
        .fetch_optional(conn)
        .await?
        .ok_or(Problem::Missing)
}

/// Saves a new trade, or a changed one when `replaces` has its id.
async fn store(
    pool: &SqlitePool,
    request: TradeRequest,
    replaces: Option<&str>,
) -> Result<Trade, Problem> {
    let mut trade = tidy(request.trade)?;
    let mut tx = pool.begin().await?;

    let mut old = None;
    if let Some(id) = replaces {
        old = Some(find(&mut tx, id).await?);
        trade.id = id.to_string();
    } else if trade.id.is_empty() {
        trade.id = Uuid::new_v4().to_string();
    }
    for t in old.iter().chain([&trade]) {
        check_open(&mut tx, &t.date).await?;
    }

    let known = (trade.ticker.as_str(), trade.currency.as_str());
    if moves_units(&trade) && !is_known(&mut tx, known).await? {
        if trade.kind == "sell" {
            return refuse(format!("You don't hold {}.", trade.ticker));
        }
        add_security(&mut tx, known, &request.name, &request.holding_type).await?;
    }

    let sql = if old.is_some() {
        "UPDATE trades SET date = ?, kind = ?, ticker = ?, shares = ?, amount = ?, cost_basis = ?, currency = ?, note = ? WHERE id = ?"
    } else {
        "INSERT INTO trades (date, kind, ticker, shares, amount, cost_basis, currency, note, id) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)"
    };
    sqlx::query(sql)
        .bind(&trade.date)
        .bind(&trade.kind)
        .bind(&trade.ticker)
        .bind(trade.shares)
        .bind(trade.amount)
        .bind(trade.cost_basis)
        .bind(&trade.currency)
        .bind(&trade.note)
        .bind(&trade.id)
        .execute(&mut *tx)
        .await?;

    for changed in old.iter().chain([&trade]) {
        settle(&mut tx, changed).await?;
    }
    let saved = find(&mut tx, &trade.id).await?;
    tx.commit().await?;
    Ok(saved)
}

async fn remove(pool: &SqlitePool, id: &str) -> Result<(), Problem> {
    let mut tx = pool.begin().await?;
    let trade = find(&mut tx, id).await?;
    check_open(&mut tx, &trade.date).await?;
    sqlx::query("DELETE FROM trades WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    settle(&mut tx, &trade).await?;
    tx.commit().await?;
    Ok(())
}

pub async fn list_trades(State(db): State<Db>) -> Result<Json<Vec<Trade>>, Problem> {
    let trades = sqlx::query_as(&format!(
        "SELECT {} FROM trades ORDER BY date DESC",
        COLUMNS
    ))
    .fetch_all(&db.pool)
    .await?;
    Ok(Json(trades))
}

pub async fn create_trade(
    State(db): State<Db>,
    Json(request): Json<TradeRequest>,
) -> Result<impl IntoResponse, Problem> {
    let trade = store(&db.pool, request, None).await?;
    Ok((StatusCode::CREATED, Json(trade)))
}

pub async fn update_trade(
    State(db): State<Db>,
    Path(id): Path<String>,
    Json(request): Json<TradeRequest>,
) -> Result<Json<Trade>, Problem> {
    Ok(Json(store(&db.pool, request, Some(&id)).await?))
}

pub async fn delete_trade(
    State(db): State<Db>,
    Path(id): Path<String>,
) -> Result<StatusCode, Problem> {
    remove(&db.pool, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_pool;

    fn request(date: &str, kind: &str, shares: f64, amount: f64) -> TradeRequest {
        TradeRequest {
            trade: Trade {
                id: String::new(),
                date: date.into(),
                kind: kind.into(),
                ticker: "aaa".into(),
                shares,
                amount,
                cost_basis: None,
                currency: "USD".into(),
                note: None,
            },
            name: Some("Triple A".into()),
            holding_type: Some("stock".into()),
        }
    }

    async fn held(pool: &SqlitePool) -> Option<(f64, f64)> {
        let mut conn = pool.acquire().await.unwrap();
        let all = holdings::all(&mut conn, true).await.unwrap();
        all.first().map(|h| (h.shares, h.cost_basis))
    }

    /// Items as the last update left them.
    async fn table(pool: &SqlitePool) -> Vec<(f64, f64)> {
        sqlx::query_as("SELECT shares, cost_basis FROM investments ORDER BY rowid")
            .fetch_all(pool)
            .await
            .unwrap()
    }

    async fn cost_of(pool: &SqlitePool, id: &str) -> f64 {
        sqlx::query_scalar("SELECT cost_basis FROM trades WHERE id = ?")
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn trades_move_the_holding() {
        let pool = test_pool().await;
        // A sale of something never held is refused, and leaves nothing behind.
        let never = store(&pool, request("2026-01-01", "sell", 1.0, 5.0), None).await;
        assert!(never.is_err());

        let owned = store(&pool, request("2026-01-01", "buy", 10.0, 100.0), None)
            .await
            .unwrap();
        store(&pool, request("2026-02-01", "vest", 10.0, 300.0), None)
            .await
            .unwrap();
        // A cost sent along is ignored: the oldest units decide it.
        let mut sale = request("2026-03-01", "sell", 12.0, 250.0);
        sale.trade.cost_basis = Some(999.0);
        let sale = store(&pool, sale, None).await.unwrap();
        assert_eq!(sale.cost_basis, Some(160.0));
        assert_eq!(held(&pool).await, Some((8.0, 240.0)));
        // Selling before anything was held can't be right.
        let early = store(&pool, request("2026-01-15", "sell", 15.0, 9.0), None).await;
        assert!(early.is_err());
        let premium = request("2026-04-02", "option_premium", 3.0, 40.0);
        store(&pool, premium, None).await.unwrap();
        // A dividend adds no units, needs no holding, and never moves one.
        for ticker in ["aaa", "gone"] {
            let mut paid = request("2026-04-03", "dividend", 3.0, 40.0);
            paid.trade.ticker = ticker.into();
            let paid = store(&pool, paid, None).await.unwrap();
            assert_eq!(paid.shares, 0.0);
        }
        assert_eq!(held(&pool).await, Some((8.0, 240.0)));

        // Changing a purchase also changes the cost of a sale that used it.
        let changed = request("2026-01-01", "buy", 10.0, 500.0);
        store(&pool, changed, Some(&owned.id)).await.unwrap();
        assert_eq!(cost_of(&pool, &sale.id).await, 560.0);
        assert_eq!(held(&pool).await, Some((8.0, 240.0)));
        // Deleting the sale puts everything back.
        remove(&pool, &sale.id).await.unwrap();
        assert_eq!(held(&pool).await, Some((20.0, 800.0)));
    }

    #[tokio::test]
    async fn a_sold_holding_can_come_back() {
        let pool = test_pool().await;
        let buy = store(&pool, request("2026-01-01", "buy", 3.0, 100.0), None)
            .await
            .unwrap();
        let sale = store(&pool, request("2026-02-01", "sell", 3.0, 200.0), None)
            .await
            .unwrap();
        assert_eq!(held(&pool).await, Some((0.0, 0.0)));
        assert!(remove(&pool, &buy.id).await.is_err()); // it was sold
        assert_eq!(held(&pool).await, Some((0.0, 0.0)));
        remove(&pool, &sale.id).await.unwrap();
        // Without any trade left, it was never held.
        remove(&pool, &buy.id).await.unwrap();
        assert_eq!(held(&pool).await, None);
    }

    #[tokio::test]
    async fn prices_cover_what_the_next_update_brings_back() {
        let pool = test_pool().await;
        let priced = || async {
            let mut conn = pool.acquire().await.unwrap();
            holdings::to_price(&mut conn).await.unwrap().len()
        };
        let update = || async {
            let mut tx = pool.begin().await.unwrap();
            holdings::update(&mut tx, "2026-12", false).await.unwrap();
            tx.commit().await.unwrap();
        };
        sqlx::query("INSERT INTO securities VALUES ('AAA', 'USD', 'Triple A', 'stock')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO investments VALUES ('i', 'AAA', 'USD', NULL, 10, 100)")
            .execute(&pool)
            .await
            .unwrap();
        let sale = |shares| request("2026-12-05", "sell", shares, 200.0);
        let all = store(&pool, sale(10.0), None).await.unwrap();
        assert_eq!(priced().await, 1); // still held on the other tabs
        update().await;
        assert_eq!(priced().await, 0);
        // The sale was smaller, or never happened: its units come back without a purchase.
        store(&pool, sale(6.0), Some(&all.id)).await.unwrap();
        assert_eq!(priced().await, 1);
        store(&pool, sale(10.0), Some(&all.id)).await.unwrap();
        assert_eq!(priced().await, 0);
        remove(&pool, &all.id).await.unwrap();
        assert_eq!(priced().await, 1);
        update().await;
        assert_eq!(table(&pool).await, [(10.0, 100.0)]);
        // A new holding, before its first update.
        let mut new = request("2026-12-06", "buy", 1.0, 5.0);
        new.trade.ticker = "bbb".into();
        store(&pool, new, None).await.unwrap();
        assert_eq!(priced().await, 2);
    }

    #[tokio::test]
    async fn a_close_settles_the_items() {
        let pool = test_pool().await;
        for (date, kind, shares, amount) in [
            ("2026-12-01", "buy", 10.0, 100.0),
            ("2026-12-10", "buy", 10.0, 200.0),
            ("2026-12-20", "sell", 5.0, 90.0),
            ("2027-01-02", "sell", 10.0, 90.0), // entered before December closes
        ] {
            let request = request(date, kind, shares, amount);
            store(&pool, request, None).await.unwrap();
        }
        // Nothing is held before an update.
        assert_eq!(table(&pool).await, []);
        for close in [false, true] {
            let mut tx = pool.begin().await.unwrap();
            holdings::update(&mut tx, "2026-12", close).await.unwrap();
            tx.commit().await.unwrap();
            assert_eq!(table(&pool).await, [(5.0, 50.0), (10.0, 200.0)]);
        }
        sqlx::query("INSERT INTO historical_assets (month) VALUES ('2026-12')")
            .execute(&pool)
            .await
            .unwrap();
        // January goes on from there, and December is never worked out again.
        let sale = store(&pool, request("2027-01-05", "sell", 4.0, 90.0), None)
            .await
            .unwrap();
        assert_eq!(sale.cost_basis, Some(80.0));
        assert_eq!(held(&pool).await, Some((1.0, 20.0)));
    }

    #[tokio::test]
    async fn a_closed_month_is_locked() {
        let pool = test_pool().await;
        let old = store(&pool, request("2026-11-30", "buy", 3.0, 100.0), None)
            .await
            .unwrap();
        for sql in [
            "INSERT INTO investments VALUES ('i', 'AAA', 'USD', '2026-11-30', 3, 100)",
            "INSERT INTO historical_assets (month) VALUES ('2026-11')",
        ] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }
        let new = store(&pool, request("2026-12-01", "buy", 1.0, 40.0), None)
            .await
            .unwrap();
        assert!(remove(&pool, &old.id).await.is_err());
        for (date, id) in [
            ("2026-12-01", Some(&old.id)), // out of the closed month
            ("2026-11-30", Some(&new.id)), // into it
            ("2026-10-01", None),
        ] {
            let request = request(date, "buy", 9.0, 9.0);
            let result = store(&pool, request, id.map(|x| x.as_str())).await;
            assert!(result.is_err());
        }
        assert_eq!(held(&pool).await, Some((4.0, 140.0)));
        remove(&pool, &new.id).await.unwrap();
        assert_eq!(held(&pool).await, Some((3.0, 100.0)));
    }

    #[tokio::test]
    async fn items_can_be_corrected() {
        let pool = test_pool().await;
        let mut conn = pool.acquire().await.unwrap();
        for sql in [
            "INSERT INTO securities VALUES ('AAA', 'USD', 'A', 'stock')",
            "INSERT INTO investments VALUES ('i', 'AAA', 'USD', NULL, 10, 100)",
        ] {
            sqlx::query(sql).execute(&mut *conn).await.unwrap();
        }
        drop(conn);
        let sale = store(&pool, request("2026-12-05", "sell", 5.0, 90.0), None)
            .await
            .unwrap();
        let correct = |id: &'static str, shares, cost| {
            let pool = pool.clone();
            async move {
                let mut tx = pool.begin().await.unwrap();
                holdings::correct(&mut tx, id, shares, cost).await?;
                Ok::<_, Problem>(tx.commit().await?)
            }
        };
        // A sale that waits takes its cost from the corrected item, and must fit.
        correct("i", 10.0, 120.0).await.unwrap();
        assert_eq!(cost_of(&pool, &sale.id).await, 60.0);
        assert!(correct("i", 4.0, 120.0).await.is_err());
        assert!(correct("gone", 4.0, 120.0).await.is_err());
        assert_eq!(table(&pool).await, [(10.0, 120.0)]);
        // A new ticker that is deleted after an update goes with the next one.
        let mut new = request("2026-12-06", "buy", 1.0, 9.0);
        new.trade.ticker = "bbb".into();
        let new = store(&pool, new, None).await.unwrap();
        for left in [2, 1] {
            let mut tx = pool.begin().await.unwrap();
            holdings::update(&mut tx, "2026-12", false).await.unwrap();
            let all = holdings::all(&mut tx, false).await.unwrap();
            assert_eq!(all.len(), left);
            tx.commit().await.unwrap();
            if left == 2 {
                remove(&pool, &new.id).await.unwrap();
            }
        }
        assert_eq!(table(&pool).await, [(5.0, 60.0)]);
    }
}
