use crate::db::{Db, Trip};
use crate::error::{Problem, found, refuse};
use crate::handlers::is_closed;
use crate::validate::is_date;
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use sqlx::{SqliteConnection, SqlitePool};

fn check(tag: &str, start: &Option<String>, end: &Option<String>) -> Result<(), Problem> {
    if tag.is_empty() {
        return refuse("The name is missing.");
    }
    if [start, end].into_iter().flatten().any(|d| !is_date(d)) {
        return refuse("Dates must be YYYY-MM-DD.");
    }
    match (start, end) {
        (Some(s), Some(e)) if s > e => refuse("The trip ends before it starts. Check the dates."),
        _ => Ok(()),
    }
}

pub async fn list_trips(State(db): State<Db>) -> Result<Json<Vec<Trip>>, Problem> {
    let trips = sqlx::query_as("SELECT tag, start_date, end_date FROM trips ORDER BY tag")
        .fetch_all(&db.pool)
        .await?;
    Ok(Json(trips))
}

pub async fn save_trip(
    State(db): State<Db>,
    Json(trip): Json<Trip>,
) -> Result<StatusCode, Problem> {
    store_trip(&db.pool, &trip).await?;
    Ok(StatusCode::CREATED)
}

async fn in_closed_month(conn: &mut SqliteConnection, tag: &str) -> Result<bool, sqlx::Error> {
    let first: Option<String> = sqlx::query_scalar("SELECT min(date) FROM cash_flow WHERE tag = ?")
        .bind(tag)
        .fetch_one(&mut *conn)
        .await?;
    match first {
        Some(date) => is_closed(conn, &date).await,
        None => Ok(false),
    }
}

/// Makes a tag a trip, or changes the dates of one. A project with items in a
/// closed month stays a project: as a trip, they would count as Travel.
async fn store_trip(pool: &SqlitePool, trip: &Trip) -> Result<(), Problem> {
    let tag = trip.tag.trim();
    let (start, end) = (&trip.start_date, &trip.end_date);
    check(tag, start, end)?;
    let mut tx = pool.begin().await?;
    let known: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM trips WHERE tag = ?")
        .bind(tag)
        .fetch_one(&mut *tx)
        .await?;
    if known == 0 && in_closed_month(&mut tx, tag).await? {
        return Err(Problem::Conflict(
            "This project has items in a closed month, so it can't become a trip.".into(),
        ));
    }
    sqlx::query(
        "INSERT INTO trips (tag, start_date, end_date) VALUES (?, ?, ?)
         ON CONFLICT(tag) DO UPDATE SET start_date = excluded.start_date, end_date = excluded.end_date",
    )
    .bind(tag)
    .bind(start)
    .bind(end)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Makes a trip a project. Its items keep the tag.
pub async fn delete_trip(
    State(db): State<Db>,
    Path(tag): Path<String>,
) -> Result<StatusCode, Problem> {
    remove_trip(&db.pool, &tag).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove_trip(pool: &SqlitePool, tag: &str) -> Result<(), Problem> {
    let mut tx = pool.begin().await?;
    if in_closed_month(&mut tx, tag).await? {
        return Err(Problem::Conflict(
            "This trip has items in a closed month, so it stays a trip.".into(),
        ));
    }
    let gone = sqlx::query("DELETE FROM trips WHERE tag = ?")
        .bind(tag)
        .execute(&mut *tx)
        .await?;
    found(gone)?;
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_pool;

    #[tokio::test]
    async fn a_project_of_a_closed_month_stays_one() {
        let pool = test_pool().await;
        for sql in [
            "INSERT INTO historical_assets (month) VALUES ('2026-11')",
            "INSERT INTO cash_flow (id, date, description, category, amount, currency, type, tag, step) VALUES
                ('a', '2026-12-01', 'Hotel', 'Travel', 5, 'TWD', 'outflow', 'Osaka', 'banks'),
                ('b', '2026-11-01', 'House', 'Home', 5, 'TWD', 'outflow', 'House', 'banks'),
                ('c', '2026-11-01', 'Hotel', 'Travel', 5, 'TWD', 'outflow', 'Kyoto', 'banks')",
            "INSERT INTO trips (tag) VALUES ('Kyoto')",
        ] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }
        let save = |tag: &str, days: Option<(&str, &str)>| {
            let trip = Trip {
                tag: tag.into(),
                start_date: days.map(|d| d.0.into()),
                end_date: days.map(|d| d.1.into()),
            };
            let pool = pool.clone();
            async move { store_trip(&pool, &trip).await.is_ok() }
        };
        assert!(!save("Osaka", Some(("2026-02-02", "2026-02-01"))).await);
        assert!(save("Osaka", None).await);
        assert!(!save("House", None).await);
        // A trip can still get its days.
        assert!(save("Kyoto", Some(("2026-11-01", "2026-11-02"))).await);
        let trips: Vec<(String, bool)> =
            sqlx::query_as("SELECT tag, start_date IS NOT NULL FROM trips ORDER BY tag")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(trips, [("Kyoto".into(), true), ("Osaka".into(), false)]);
        assert!(remove_trip(&pool, "Kyoto").await.is_err());
        assert!(remove_trip(&pool, "Osaka").await.is_ok());
    }
}
