use crate::db::{CashFlow, Db, default_spending_type, default_step};
use crate::error::{Problem, found};
use crate::handlers::check_open;
use crate::validate::check_date;
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
};
use uuid::Uuid;

const COLUMNS: &str = "id, date, description, category, amount, currency, type, spending_type, tag, payment_source, purchase_date, step, account_id, cash_withdrawn";

/// An empty purchase_date is allowed: it clears the stored one.
fn check_dates(flow: &CashFlow) -> Result<(), Problem> {
    let bought = flow.purchase_date.as_deref().filter(|d| !d.is_empty());
    check_date("date", Some(&flow.date))?;
    check_date("purchase_date", bought)
}

/// Refuses to add, change or delete a row when its month, or the one it would
/// move to, is closed.
async fn check_unlocked(db: &Db, id: &str, date: Option<&str>) -> Result<(), Problem> {
    let mut conn = db.pool.acquire().await?;
    let stored: Option<String> = sqlx::query_scalar("SELECT date FROM cash_flow WHERE id = ?")
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?;
    for date in [stored.as_deref(), date].into_iter().flatten() {
        check_open(&mut conn, date).await?;
    }
    Ok(())
}

pub async fn list_cash_flows(State(db): State<Db>) -> Result<Json<Vec<CashFlow>>, Problem> {
    let rows = sqlx::query_as(&format!(
        "SELECT {} FROM cash_flow ORDER BY date DESC",
        COLUMNS
    ))
    .fetch_all(&db.pool)
    .await?;
    Ok(Json(rows))
}

pub async fn create_cash_flow(
    State(db): State<Db>,
    Json(mut flow): Json<CashFlow>,
) -> Result<impl IntoResponse, Problem> {
    check_dates(&flow)?;
    check_unlocked(&db, &flow.id, Some(&flow.date)).await?;
    flow.description = flow.description.trim().to_string();
    if flow.id.is_empty() {
        flow.id = Uuid::new_v4().to_string();
    }
    if flow.r#type == "inflow" {
        flow.spending_type = None;
    } else if flow.spending_type.is_none() {
        // A name seen before in this category keeps its type: a phone bill
        // stays fixed even though most of Home is flexible.
        let last: Option<String> = sqlx::query_scalar(
            "SELECT spending_type FROM cash_flow WHERE description = ? AND category = ? AND spending_type IS NOT NULL ORDER BY date DESC LIMIT 1",
        )
        .bind(&flow.description)
        .bind(&flow.category)
        .fetch_optional(&db.pool)
        .await?;
        flow.spending_type =
            Some(last.unwrap_or_else(|| default_spending_type(&flow.category).to_string()));
    }
    for text in [
        &mut flow.tag,
        &mut flow.payment_source,
        &mut flow.purchase_date,
        &mut flow.account_id,
    ] {
        if text.as_deref() == Some("") {
            *text = None;
        }
    }
    if flow.payment_source.is_some() {
        flow.step = Some("cards".to_string());
    }
    flow.step
        .get_or_insert_with(|| default_step(&flow.category).to_string());
    if flow.step.as_deref() != Some("banks") {
        flow.account_id = None;
        flow.cash_withdrawn = None;
    }
    flow.cash_withdrawn.get_or_insert(false);
    sqlx::query(&format!(
        "INSERT INTO cash_flow ({}) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        COLUMNS
    ))
    .bind(&flow.id)
    .bind(&flow.date)
    .bind(&flow.description)
    .bind(&flow.category)
    .bind(flow.amount)
    .bind(&flow.currency)
    .bind(&flow.r#type)
    .bind(&flow.spending_type)
    .bind(&flow.tag)
    .bind(&flow.payment_source)
    .bind(&flow.purchase_date)
    .bind(&flow.step)
    .bind(&flow.account_id)
    .bind(flow.cash_withdrawn)
    .execute(&db.pool)
    .await?;
    Ok((StatusCode::CREATED, Json(flow)))
}

pub async fn update_cash_flow(
    State(db): State<Db>,
    Path(id): Path<String>,
    Json(flow): Json<CashFlow>,
) -> Result<(), Problem> {
    check_dates(&flow)?;
    check_unlocked(&db, &id, Some(&flow.date)).await?;
    let updated = sqlx::query(
        "UPDATE cash_flow SET date = ?, description = ?, category = ?, amount = ?, currency = ?, type = ?,
            spending_type = CASE WHEN ? = 'inflow' THEN NULL ELSE COALESCE(?, spending_type, ?) END,
            tag = NULLIF(COALESCE(?, tag), ''),
            payment_source = NULLIF(COALESCE(?, payment_source), ''),
            purchase_date = NULLIF(COALESCE(?, purchase_date), ''),
            step = CASE WHEN COALESCE(?, payment_source, '') != '' THEN 'cards' ELSE COALESCE(?, step) END,
            account_id = CASE WHEN COALESCE(?, payment_source, '') = '' AND COALESCE(?, step) = 'banks'
                THEN NULLIF(COALESCE(?, account_id), '') END,
            cash_withdrawn = CASE WHEN COALESCE(?, payment_source, '') = '' AND COALESCE(?, step) = 'banks'
                THEN COALESCE(?, cash_withdrawn) ELSE 0 END
         WHERE id = ?",
    )
    .bind(&flow.date)
    .bind(flow.description.trim())
    .bind(&flow.category)
    .bind(flow.amount)
    .bind(&flow.currency)
    .bind(&flow.r#type)
    .bind(&flow.r#type)
    .bind(&flow.spending_type)
    .bind(default_spending_type(&flow.category))
    .bind(&flow.tag)
    .bind(&flow.payment_source)
    .bind(&flow.purchase_date)
    .bind(&flow.payment_source)
    .bind(&flow.step)
    .bind(&flow.payment_source)
    .bind(&flow.step)
    .bind(&flow.account_id)
    .bind(&flow.payment_source)
    .bind(&flow.step)
    .bind(flow.cash_withdrawn)
    .bind(&id)
    .execute(&db.pool)
    .await?;
    found(updated)
}

pub async fn delete_cash_flow(
    State(db): State<Db>,
    Path(id): Path<String>,
) -> Result<StatusCode, Problem> {
    check_unlocked(&db, &id, None).await?;
    let deleted = sqlx::query("DELETE FROM cash_flow WHERE id = ?")
        .bind(&id)
        .execute(&db.pool)
        .await?;
    found(deleted)?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{Database, test_pool};
    use axum::response::Response;
    use std::sync::Arc;

    #[tokio::test]
    async fn a_row_keeps_its_bank_until_it_leaves_banks() {
        let pool = test_pool().await;
        sqlx::query("INSERT INTO bank_accounts VALUES ('b', 'Bank', 'TWD', 0, NULL)")
            .execute(&pool)
            .await
            .unwrap();
        let db: Db = Arc::new(Database {
            pool,
            live: Default::default(),
        });
        let row = |extra: serde_json::Value| {
            let mut row = serde_json::json!({ "id": "r", "date": "2026-12-01", "description": "Rent",
                "category": "Home", "amount": 1, "currency": "TWD", "type": "outflow" });
            row.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            Json(serde_json::from_value::<CashFlow>(row).unwrap())
        };
        let bank = || async {
            sqlx::query_scalar::<_, Option<String>>("SELECT account_id FROM cash_flow")
                .fetch_one(&db.pool)
                .await
                .unwrap()
        };
        let save = |extra| {
            let update = update_cash_flow(State(db.clone()), Path("r".into()), row(extra));
            async { update.await.into_response().status() }
        };
        let cash = || async {
            sqlx::query_scalar::<_, bool>("SELECT cash_withdrawn FROM cash_flow")
                .fetch_one(&db.pool)
                .await
                .unwrap()
        };
        let new = row(serde_json::json!({ "account_id": "b", "cash_withdrawn": true }));
        assert!(create_cash_flow(State(db.clone()), new).await.is_ok());
        assert_eq!(bank().await.as_deref(), Some("b"));
        assert_eq!(save(serde_json::json!({})).await, StatusCode::OK);
        assert_eq!(bank().await.as_deref(), Some("b"));
        assert!(cash().await);
        let unknown = serde_json::json!({ "account_id": "x" });
        assert_eq!(save(unknown).await, StatusCode::BAD_REQUEST);
        assert_eq!(bank().await.as_deref(), Some("b"));
        save(serde_json::json!({ "account_id": "" })).await;
        assert_eq!(bank().await, None);
        save(serde_json::json!({ "account_id": "b" })).await;
        save(serde_json::json!({ "payment_source": "Visa" })).await;
        assert_eq!(bank().await, None);
        assert!(!cash().await);
    }

    #[tokio::test]
    async fn a_closed_month_is_locked() {
        let pool = test_pool().await;
        for sql in [
            "INSERT INTO historical_assets (month) VALUES ('2026-11')",
            "INSERT INTO cash_flow (id, date, description, category, amount, currency, type, step) VALUES
                ('old', '2026-11-05', 'Lunch', 'Food & Dining', 5, 'TWD', 'outflow', 'banks'),
                ('new', '2026-12-05', 'Lunch', 'Food & Dining', 5, 'TWD', 'outflow', 'banks')",
        ] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }
        let db: Db = Arc::new(Database {
            pool,
            live: Default::default(),
        });
        let row = |id: &str, date: &str| {
            Json(CashFlow {
                id: id.into(),
                date: date.into(),
                description: "Dinner".into(),
                category: "Food & Dining".into(),
                amount: 9.0,
                currency: "TWD".into(),
                r#type: "outflow".into(),
                step: None,
                spending_type: None,
                tag: None,
                payment_source: None,
                purchase_date: None,
                account_id: None,
                cash_withdrawn: None,
            })
        };
        let status = |r: Response| r.status();
        let change = |id: &'static str, date: &'static str| {
            let action = update_cash_flow(State(db.clone()), Path(id.into()), row(id, date));
            async { status(action.await.into_response()) }
        };
        let refused = StatusCode::BAD_REQUEST;
        assert_eq!(change("old", "2026-11-05").await, refused);
        assert_eq!(change("old", "2026-12-05").await, refused);
        assert_eq!(change("new", "2026-11-05").await, refused);
        assert_eq!(change("new", "2026-12-06").await, StatusCode::OK);
        let added = create_cash_flow(State(db.clone()), row("", "2026-10-01")).await;
        assert_eq!(status(added.into_response()), refused);
        for (id, expected) in [("old", refused), ("new", StatusCode::NO_CONTENT)] {
            let deleted = delete_cash_flow(State(db.clone()), Path(id.into())).await;
            assert_eq!(status(deleted.into_response()), expected);
        }
        let left: Vec<String> = sqlx::query_scalar("SELECT description FROM cash_flow")
            .fetch_all(&db.pool)
            .await
            .unwrap();
        assert_eq!(left, ["Lunch"]);
    }
}
