use crate::db::{Db, Loan};
use crate::error::{Problem, found};
use crate::validate::check_date;
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
};
use uuid::Uuid;

pub async fn list_loans(State(db): State<Db>) -> Result<Json<Vec<Loan>>, Problem> {
    let loans = sqlx::query_as("SELECT id, name, currency, balance, updated_date FROM loans")
        .fetch_all(&db.pool)
        .await?;
    Ok(Json(loans))
}

pub async fn create_loan(
    State(db): State<Db>,
    Json(mut loan): Json<Loan>,
) -> Result<impl IntoResponse, Problem> {
    check_date("updated_date", loan.updated_date.as_deref())?;
    if loan.id.is_empty() {
        loan.id = Uuid::new_v4().to_string();
    }
    sqlx::query(
        "INSERT INTO loans (id, name, currency, balance, updated_date) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(&loan.id)
    .bind(&loan.name)
    .bind(&loan.currency)
    .bind(loan.balance)
    .bind(&loan.updated_date)
    .execute(&db.pool)
    .await?;
    Ok((StatusCode::CREATED, Json(loan)))
}

pub async fn update_loan(
    State(db): State<Db>,
    Path(id): Path<String>,
    Json(loan): Json<Loan>,
) -> Result<(), Problem> {
    check_date("updated_date", loan.updated_date.as_deref())?;
    let updated = sqlx::query(
        "UPDATE loans SET name = ?, currency = ?, balance = ?, updated_date = COALESCE(?, updated_date) WHERE id = ?",
    )
    .bind(&loan.name)
    .bind(&loan.currency)
    .bind(loan.balance)
    .bind(&loan.updated_date)
    .bind(&id)
    .execute(&db.pool)
    .await?;
    found(updated)
}

pub async fn delete_loan(
    State(db): State<Db>,
    Path(id): Path<String>,
) -> Result<StatusCode, Problem> {
    let deleted = sqlx::query("DELETE FROM loans WHERE id = ?")
        .bind(&id)
        .execute(&db.pool)
        .await?;
    found(deleted)?;
    Ok(StatusCode::NO_CONTENT)
}
