use crate::db::Db;
use crate::error::{Problem, refuse};
use crate::handlers::check_open;
use crate::validate::{is_date, is_month};
use axum::{Json, extract::State};
use sqlx::SqlitePool;
use uuid::Uuid;

#[derive(serde::Deserialize)]
pub struct Paycheck {
    pub month: String,
    pub lines: Vec<PayLine>,
}

#[derive(serde::Deserialize)]
pub struct PayLine {
    /// Empty for a new line.
    #[serde(default)]
    pub id: String,
    pub date: String,
    pub description: String,
    pub category: String,
    pub amount: f64,
    pub currency: String,
    pub r#type: String,
}

fn check(paycheck: &Paycheck) -> Result<(), Problem> {
    let month = &paycheck.month;
    if !is_month(month) {
        return refuse(format!("month must be YYYY-MM, got {month:?}"));
    }
    for line in &paycheck.lines {
        let name = line.description.trim();
        if name.is_empty() {
            return refuse("A line has no name.");
        }
        if !is_date(&line.date) || !line.date.starts_with(month) {
            return refuse(format!("{name} needs a date in {month}."));
        }
        if !line.amount.is_finite() || line.amount <= 0.0 {
            return refuse(format!("{name} needs an amount above 0."));
        }
    }
    Ok(())
}

/// Replaces a month's paycheck with these lines, all or nothing. A line left
/// out is removed.
pub async fn save_paycheck(
    State(db): State<Db>,
    Json(paycheck): Json<Paycheck>,
) -> Result<(), Problem> {
    check(&paycheck)?;
    replace(&db.pool, &paycheck).await
}

async fn replace(pool: &SqlitePool, paycheck: &Paycheck) -> Result<(), Problem> {
    let mut tx = pool.begin().await?;
    check_open(&mut tx, &paycheck.month).await?;
    let old: Vec<String> = sqlx::query_scalar(
        "SELECT id FROM cash_flow WHERE step = 'paycheck' AND substr(date, 1, 7) = ?",
    )
    .bind(&paycheck.month)
    .fetch_all(&mut *tx)
    .await?;
    for id in &old {
        if !paycheck.lines.iter().any(|line| &line.id == id) {
            sqlx::query("DELETE FROM cash_flow WHERE id = ?")
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
    }
    for line in &paycheck.lines {
        let id = if old.contains(&line.id) {
            line.id.clone()
        } else {
            Uuid::new_v4().to_string()
        };
        // Changing a line keeps what isn't on the form, such as its tag.
        sqlx::query(
            "INSERT INTO cash_flow (id, date, description, category, amount, currency, type, step, spending_type)
             VALUES (?, ?, ?, ?, ?, ?, ?, 'paycheck', CASE WHEN ? = 'outflow' THEN 'fixed' END)
             ON CONFLICT(id) DO UPDATE SET date = excluded.date, description = excluded.description,
                category = excluded.category, amount = excluded.amount, currency = excluded.currency,
                type = excluded.type, spending_type = CASE WHEN excluded.type = 'outflow'
                    THEN COALESCE(cash_flow.spending_type, 'fixed') END",
        )
        .bind(&id)
        .bind(&line.date)
        .bind(line.description.trim())
        .bind(&line.category)
        .bind(line.amount)
        .bind(&line.currency)
        .bind(&line.r#type)
        .bind(&line.r#type)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_pool;

    #[tokio::test]
    async fn saves_a_paycheck_whole() {
        let pool = test_pool().await;
        sqlx::query(
            "INSERT INTO cash_flow (id, date, description, category, amount, currency, type, step) VALUES
                ('n', '2026-11-25', 'Pay', 'Salary', 9, 'TWD', 'inflow', 'paycheck'),
                ('b', '2026-12-25', 'Rent', 'Home', 9, 'TWD', 'outflow', 'banks')",
        )
        .execute(&pool)
        .await
        .unwrap();
        let line = |id: &str, name: &str, category: &str, amount: f64, kind: &str| PayLine {
            id: id.into(),
            date: "2026-12-25".into(),
            description: name.into(),
            category: category.into(),
            amount,
            currency: "TWD".into(),
            r#type: kind.into(),
        };
        let save = |lines| {
            let pool = pool.clone();
            let month = "2026-12".into();
            async move { replace(&pool, &Paycheck { month, lines }).await }
        };
        let rows = || {
            sqlx::query_as::<_, (String, String, f64)>(
                "SELECT id, description, amount FROM cash_flow WHERE step = 'paycheck'
                    AND date LIKE '2026-12%' ORDER BY amount DESC",
            )
            .fetch_all(&pool)
        };
        // An id from another month or step is never taken over.
        save(vec![
            line("n", "Pay", "Salary", 100.0, "inflow"),
            line("", "Pension", "Fixed Deductions", 6.0, "outflow"),
        ])
        .await
        .unwrap();
        let first = rows().await.unwrap();
        assert_eq!(first.len(), 2);
        let id = first[0].0.clone();

        // One changed, one left out.
        save(vec![line(&id, "Pay", "Salary", 120.0, "inflow")])
            .await
            .unwrap();
        assert_eq!(rows().await.unwrap(), [(id, "Pay".into(), 120.0)]);
        // A line that can't be saved changes nothing.
        let bad = save(vec![line("", "Pay", "Lottery", 1.0, "inflow")]).await;
        assert!(bad.is_err());
        assert_eq!(rows().await.unwrap().len(), 1);
        let others: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM cash_flow")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(others, 3);

        // Nothing changes once the month is closed.
        sqlx::query("INSERT INTO historical_assets (month) VALUES ('2026-12')")
            .execute(&pool)
            .await
            .unwrap();
        assert!(save(vec![]).await.is_err());
        assert_eq!(rows().await.unwrap().len(), 1);
    }
}
