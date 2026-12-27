use crate::db::{
    BalanceSnapshot, BankAccount, CashFlow, Db, HoldingSnapshot, Investment, Loan, Trade,
    send_items,
};
use crate::error::{Problem, refuse};
use crate::holdings;
use crate::pricing::{fetch_live_ticker_prices, fetch_usd_twd_rate, http_client};
use crate::validate::is_month;
use axum::{
    Json,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use chrono::{Local, Months, NaiveDate};
use sqlx::{SqliteConnection, SqlitePool};
use std::collections::HashMap;

#[derive(serde::Deserialize)]
pub struct SnapshotRequest {
    pub month: String,
    /// Also closes the month, which works from its last day on.
    #[serde(default)]
    pub close: bool,
    /// Prices typed in by hand, by ticker, for any the live fetch can't find.
    #[serde(default)]
    pub prices: HashMap<String, f64>,
    /// Exchange rate typed in by hand, used only if the live one is missing.
    #[serde(default)]
    pub usd_twd_rate: Option<f64>,
}

#[derive(serde::Serialize)]
pub struct Incomplete {
    message: String,
    missing_prices: Vec<String>,
    missing_rate: bool,
}

pub async fn list_holding_snapshots(
    State(db): State<Db>,
) -> Result<Json<Vec<HoldingSnapshot>>, Problem> {
    let holdings = sqlx::query_as(
        "SELECT month, ticker, name, currency, shares, price, cost_basis, items FROM holding_snapshots ORDER BY month",
    )
    .fetch_all(&db.pool)
    .await?;
    Ok(Json(holdings))
}

pub async fn list_balance_snapshots(
    State(db): State<Db>,
) -> Result<Json<Vec<BalanceSnapshot>>, Problem> {
    let balances = sqlx::query_as(
        "SELECT month, kind, ref_id, name, currency, balance FROM balance_snapshots ORDER BY month",
    )
    .fetch_all(&db.pool)
    .await?;
    Ok(Json(balances))
}

/// The newest closed month. It is locked, like every month before it.
pub async fn latest_closed(conn: &mut SqliteConnection) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT max(month) FROM historical_assets WHERE closed_at IS NOT NULL OR updated_at IS NULL",
    )
    .fetch_one(conn)
    .await
}

/// The newest closed month, if this date or month is in it or before it.
async fn locked_by(conn: &mut SqliteConnection, date: &str) -> Result<Option<String>, sqlx::Error> {
    let covers = |latest: &String| date.get(..7).is_some_and(|m| m <= latest.as_str());
    Ok(latest_closed(conn).await?.filter(covers))
}

pub async fn is_closed(conn: &mut SqliteConnection, date: &str) -> Result<bool, sqlx::Error> {
    Ok(locked_by(conn, date).await?.is_some())
}

/// Refuses a change on this date or in this month if it is closed.
pub async fn check_open(conn: &mut SqliteConnection, date: &str) -> Result<(), Problem> {
    match locked_by(conn, date).await? {
        None => Ok(()),
        Some(latest) => refuse(format!(
            "{latest} is closed, so items up to then can't be added, changed or deleted."
        )),
    }
}

/// Why a month can't be updated today, if it can't. Any month that has begun
/// can, but only one after the other: the one before must be closed. A closed
/// month never changes again.
fn refusal(month: &str, close: bool, today: NaiveDate, latest: Option<&str>) -> Option<String> {
    let Some(first) = NaiveDate::parse_from_str(&format!("{}-01", month), "%Y-%m-%d")
        .ok()
        .filter(|_| is_month(month))
    else {
        return Some(format!("month must be YYYY-MM, got {:?}", month));
    };
    if today < first {
        return Some(format!("{} hasn't begun", month));
    }
    let last_day = (first + Months::new(1)).pred_opt().unwrap_or(first);
    if close && today < last_day {
        return Some(format!("{} can be closed from {}", month, last_day));
    }
    match latest {
        Some(l) if l >= month => Some(format!("{} is already closed", l)),
        Some(l) if l != (first - Months::new(1)).format("%Y-%m").to_string() => {
            Some(format!("the month after {} has to be closed first", l))
        }
        _ => None,
    }
}

/// What the last update of the open month sent to the other tabs: its items as
/// they were then. A closed month never changes, so it needs no copy.
#[derive(Default)]
pub struct SentItems {
    pub cash_flow: Vec<CashFlow>,
    pub trades: Vec<Trade>,
}

pub async fn sent_items(conn: &mut SqliteConnection) -> Result<SentItems, sqlx::Error> {
    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT source, item FROM sent_items ORDER BY rowid")
            .fetch_all(conn)
            .await?;
    let mut items = SentItems::default();
    let unreadable = |e: serde_json::Error| sqlx::Error::Decode(e.into());
    for (source, item) in rows {
        if source == "trades" {
            items
                .trades
                .push(serde_json::from_str(&item).map_err(unreadable)?);
        } else {
            items
                .cash_flow
                .push(serde_json::from_str(&item).map_err(unreadable)?);
        }
    }
    Ok(items)
}

pub async fn create_snapshot(
    State(db): State<Db>,
    Json(request): Json<SnapshotRequest>,
) -> Result<Response, Problem> {
    let latest = latest_closed(&mut *db.pool.acquire().await?).await?;
    let today = Local::now().date_naive();
    if let Some(reason) = refusal(&request.month, request.close, today, latest.as_deref()) {
        return refuse(reason);
    }
    let client = http_client();
    let (live_rate, live_prices) = tokio::join!(
        fetch_usd_twd_rate(&client),
        fetch_live_ticker_prices(&client, &db.pool)
    );
    let live_prices: HashMap<String, f64> = live_prices?
        .into_iter()
        .map(|p| (p.ticker, p.price))
        .collect();

    let missing = save_snapshot(&db.pool, &request, live_rate, &live_prices).await?;
    if missing.is_none() {
        // The pages go on with the newest prices.
        let mut live = db.live.write().await;
        live.usd_twd_rate = live_rate;
        live.prices = live_prices;
    }
    Ok(match missing {
        None => StatusCode::CREATED.into_response(),
        Some(missing) => (StatusCode::UNPROCESSABLE_ENTITY, Json(missing)).into_response(),
    })
}

/// Applies the trades that wait, saves the month's totals, holdings and balances,
/// and sends its items to the other tabs: all together, or nothing at all.
/// Returns what's missing when a price or the exchange rate isn't known.
pub async fn save_snapshot(
    pool: &SqlitePool,
    request: &SnapshotRequest,
    live_rate: Option<f64>,
    live_prices: &HashMap<String, f64>,
) -> Result<Option<Incomplete>, Problem> {
    let mut tx = pool.begin().await?;
    let accounts: Vec<BankAccount> =
        sqlx::query_as("SELECT id, name, currency, balance, updated_date FROM bank_accounts")
            .fetch_all(&mut *tx)
            .await?;
    let unpaid = holdings::update(&mut tx, &request.month, request.close).await?;
    let holdings = holdings::all(&mut tx, false).await?;
    let loans: Vec<Loan> =
        sqlx::query_as("SELECT id, name, currency, balance, updated_date FROM loans")
            .fetch_all(&mut *tx)
            .await?;

    let positive = |value: f64| (value > 0.0).then_some(value);
    let price_of = |ticker: &str| {
        live_prices
            .get(ticker)
            .or_else(|| request.prices.get(ticker))
            .copied()
            .and_then(positive)
    };
    let mut missing_prices: Vec<String> = holdings
        .iter()
        .filter(|h| h.shares > 0.0 && price_of(&h.ticker).is_none())
        .map(|h| h.ticker.clone())
        .collect();
    missing_prices.sort();
    missing_prices.dedup();
    let rate = live_rate.or(request.usd_twd_rate).and_then(positive);
    let Some(rate) = rate.filter(|_| missing_prices.is_empty()) else {
        return Ok(Some(Incomplete {
            message: "Nothing was saved: a price or the exchange rate is missing.".to_string(),
            missing_prices,
            missing_rate: rate.is_none(),
        }));
    };

    let bank = |currency: &str| -> f64 {
        accounts
            .iter()
            .filter(|a| a.currency == currency)
            .map(|a| a.balance)
            .sum()
    };
    let held = |currency: &str, value: &dyn Fn(&Investment) -> f64| -> f64 {
        holdings
            .iter()
            .filter(|h| h.currency == currency)
            .map(value)
            .sum()
    };
    let market = |h: &Investment| h.shares * price_of(&h.ticker).unwrap_or(0.0);
    let cost = |h: &Investment| h.cost_basis;

    let now = Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    sqlx::query(
        "INSERT INTO historical_assets (month, bank_usd, bank_twd, market_value_usd, market_value_twd, cost_basis_usd, cost_basis_twd, usd_twd_rate, imported_usd, imported_twd, corrected_usd, corrected_twd, updated_at, closed_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(month) DO UPDATE SET
            bank_usd = excluded.bank_usd, bank_twd = excluded.bank_twd,
            market_value_usd = excluded.market_value_usd, market_value_twd = excluded.market_value_twd,
            cost_basis_usd = excluded.cost_basis_usd, cost_basis_twd = excluded.cost_basis_twd,
            usd_twd_rate = excluded.usd_twd_rate,
            imported_usd = excluded.imported_usd, imported_twd = excluded.imported_twd,
            corrected_usd = excluded.corrected_usd, corrected_twd = excluded.corrected_twd,
            updated_at = excluded.updated_at,
            closed_at = excluded.closed_at",
    )
    .bind(&request.month)
    .bind(bank("USD"))
    .bind(bank("TWD"))
    .bind(held("USD", &market))
    .bind(held("TWD", &market))
    .bind(held("USD", &cost))
    .bind(held("TWD", &cost))
    .bind(rate)
    .bind(unpaid.imported_usd)
    .bind(unpaid.imported_twd)
    .bind(unpaid.corrected_usd)
    .bind(unpaid.corrected_twd)
    .bind(&now)
    .bind(request.close.then_some(&now))
    .execute(&mut *tx)
    .await?;

    // Saving the balances confirms them, also those that didn't change.
    sqlx::query("UPDATE bank_accounts SET updated_date = ?")
        .bind(&now[..10])
        .execute(&mut *tx)
        .await?;

    sqlx::query("DELETE FROM sent_items")
        .execute(&mut *tx)
        .await?;
    if !request.close {
        send_items(&mut tx, &request.month).await?;
    }

    sqlx::query("DELETE FROM holding_snapshots WHERE month = ?")
        .bind(&request.month)
        .execute(&mut *tx)
        .await?;
    for h in holdings.iter().filter(|h| h.shares > 0.0) {
        sqlx::query(
            "INSERT INTO holding_snapshots (month, ticker, name, currency, shares, price, cost_basis, items) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&request.month)
        .bind(&h.ticker)
        .bind(&h.name)
        .bind(&h.currency)
        .bind(h.shares)
        .bind(price_of(&h.ticker))
        .bind(h.cost_basis)
        .bind(sqlx::types::Json(&h.items))
        .execute(&mut *tx)
        .await?;
    }

    let mut balances: Vec<BalanceSnapshot> = accounts
        .iter()
        .map(|a| BalanceSnapshot {
            month: request.month.clone(),
            kind: "account".to_string(),
            ref_id: a.id.clone(),
            name: a.name.clone(),
            currency: a.currency.clone(),
            balance: a.balance,
        })
        .collect();
    balances.extend(loans.iter().map(|l| BalanceSnapshot {
        month: request.month.clone(),
        kind: "loan".to_string(),
        ref_id: l.id.clone(),
        name: l.name.clone(),
        currency: l.currency.clone(),
        balance: l.balance,
    }));
    sqlx::query("DELETE FROM balance_snapshots WHERE month = ?")
        .bind(&request.month)
        .execute(&mut *tx)
        .await?;
    for b in &balances {
        sqlx::query(
            "INSERT INTO balance_snapshots (month, kind, ref_id, name, currency, balance) VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(&b.month)
        .bind(&b.kind)
        .bind(&b.ref_id)
        .bind(&b.name)
        .bind(&b.currency)
        .bind(b.balance)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_pool;

    fn request(prices: &[(&str, f64)]) -> SnapshotRequest {
        SnapshotRequest {
            month: "2026-12".to_string(),
            close: false,
            prices: prices.iter().map(|p| (p.0.to_string(), p.1)).collect(),
            usd_twd_rate: None,
        }
    }

    #[test]
    fn months_close_one_after_the_other() {
        let refused = |month: &str, close, (y, m, d), latest: Option<&str>| {
            let today = NaiveDate::from_ymd_opt(y, m, d).unwrap();
            refusal(month, close, today, latest).is_some()
        };
        let november = Some("2026-11");
        let december = Some("2026-12");
        assert!(!refused("2026-12", false, (2026, 12, 8), november)); // any day
        assert!(refused("2026-12", true, (2026, 12, 30), november));
        assert!(!refused("2026-12", true, (2026, 12, 31), november));
        assert!(!refused("2026-12", false, (2027, 1, 3), november)); // still open
        assert!(!refused("2026-12", true, (2027, 3, 5), november)); // late, but still next
        assert!(refused("2027-01", false, (2027, 1, 20), november)); // December comes first
        assert!(refused("2027-01", false, (2026, 12, 31), december)); // not begun
        assert!(refused("2026-12", false, (2026, 12, 31), december)); // closed for good
        assert!(refused("2026-10", false, (2026, 12, 31), november));
        assert!(!refused("2026-12", true, (2026, 12, 31), None));
        assert!(refused("2026-13", false, (2027, 12, 31), None));
    }

    #[tokio::test]
    async fn refuses_without_every_price_then_saves_everything() {
        let pool = test_pool().await;
        for sql in [
            "INSERT INTO bank_accounts VALUES ('a', 'Bank', 'TWD', 1000, NULL)",
            "INSERT INTO securities VALUES
                ('AAA', 'USD', 'A', 'stock'), ('FUND', 'TWD', 'F', 'fund')",
            "INSERT INTO investments VALUES
                ('i', 'AAA', 'USD', NULL, 4, 20), ('j', 'AAA', 'USD', '2026-11-05', 6, 30),
                ('k', 'FUND', 'TWD', NULL, 2, 30)",
            "INSERT INTO loans VALUES ('l', 'Loan', 'TWD', 900, NULL)",
            "INSERT INTO balance_snapshots VALUES
                ('2026-10', 'loan', 'l', 'Loan', 'TWD', 1100),
                ('2026-11', 'loan', 'l', 'Loan', 'TWD', 1000)",
            "INSERT INTO cash_flow (id, date, description, category, amount, currency, type, step) VALUES
                ('d', '2026-12-05', 'Lunch', 'Food & Dining', 5, 'TWD', 'outflow', 'cards'),
                ('e', '2027-01-05', 'Lunch', 'Food & Dining', 5, 'TWD', 'outflow', 'cards')",
            "INSERT INTO trades (id, date, kind, ticker, amount, currency) VALUES
                ('t', '2026-12-05', 'dividend', 'AAA', 5, 'USD')",
        ] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }
        let live = HashMap::from([("AAA".to_string(), 7.0)]);
        let count = || {
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM historical_assets").fetch_one(&pool)
        };

        let missing = save_snapshot(&pool, &request(&[]), None, &live)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(missing.missing_prices, ["FUND"]);
        assert!(missing.missing_rate);
        assert_eq!(count().await.unwrap(), 0);
        let sent = || async {
            let items = sent_items(&mut pool.acquire().await.unwrap())
                .await
                .unwrap();
            let flows = items.cash_flow.iter().map(|f| (f.id.clone(), f.amount));
            let trades = items.trades.iter().map(|t| (t.id.clone(), t.amount));
            flows.chain(trades).collect::<Vec<_>>()
        };
        assert!(sent().await.is_empty());
        let confirmed = || {
            sqlx::query_scalar::<_, bool>("SELECT updated_date IS NOT NULL FROM bank_accounts")
                .fetch_one(&pool)
        };
        assert!(!confirmed().await.unwrap());

        // Saving twice replaces the month instead of adding to it.
        for _ in 0..2 {
            let result = save_snapshot(&pool, &request(&[("FUND", 20.0)]), Some(32.0), &live).await;
            assert!(result.unwrap().is_none());
        }
        assert_eq!(count().await.unwrap(), 1);
        let both = [("d".to_string(), 5.0), ("t".to_string(), 5.0)];
        assert_eq!(sent().await, both);
        // A change waits for the next update, and so does a deletion.
        for sql in [
            "UPDATE cash_flow SET amount = 6 WHERE id = 'd'",
            "DELETE FROM trades",
        ] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }
        assert_eq!(sent().await, both);
        assert!(confirmed().await.unwrap());
        let totals: (f64, f64, f64) = sqlx::query_as(
            "SELECT bank_twd, market_value_usd, market_value_twd FROM historical_assets",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(totals, (1000.0, 70.0, 40.0));
        // The loan is saved as entered. Earlier months keep theirs.
        let loan: Vec<f64> = sqlx::query_scalar(
            "SELECT balance FROM balance_snapshots WHERE kind = 'loan' ORDER BY month",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(loan, [1100.0, 1000.0, 900.0]);

        // A correction shows in the open month at once. New units don't change the value.
        let correct = |shares, cost| {
            let pool = &pool;
            async move {
                let mut conn = pool.acquire().await.unwrap();
                holdings::correct(&mut conn, "j", shares, cost)
                    .await
                    .unwrap();
                sqlx::query_as::<_, (f64, f64, f64)>(
                    "SELECT market_value_usd, cost_basis_usd, cost_basis_twd FROM historical_assets",
                )
                .fetch_one(&mut *conn)
                .await
                .unwrap()
            }
        };
        assert_eq!(correct(7.0, 45.0).await, (70.0, 65.0, 30.0));

        // Updated twice, it is still open. Closed, it needs no copy of its items.
        let latest = || async {
            let mut conn = pool.acquire().await.unwrap();
            latest_closed(&mut conn).await.unwrap()
        };
        assert_eq!(latest().await, None);
        for (close, items) in [(false, vec![("d".to_string(), 6.0)]), (true, vec![])] {
            let request = SnapshotRequest {
                close,
                ..request(&[("FUND", 20.0)])
            };
            save_snapshot(&pool, &request, Some(32.0), &live)
                .await
                .unwrap();
            assert_eq!(latest().await, close.then(|| "2026-12".to_string()));
            assert_eq!(sent().await, items);
        }
        // A closed month never changes.
        assert_eq!(correct(8.0, 50.0).await, (77.0, 65.0, 30.0));
    }
}
