use crate::db::{Db, HistoricalAsset};
use crate::error::Problem;
use axum::{Json, extract::State};

// Only an update or close of the month writes them: see snapshots.rs.
pub async fn list_historical_assets(
    State(db): State<Db>,
) -> Result<Json<Vec<HistoricalAsset>>, Problem> {
    let months = sqlx::query_as("SELECT * FROM historical_assets ORDER BY month DESC")
        .fetch_all(&db.pool)
        .await?;
    Ok(Json(months))
}
