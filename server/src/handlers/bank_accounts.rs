use crate::db::{BankAccount, Db};
use crate::error::{Problem, found};
use crate::validate::check_date;
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
};
use uuid::Uuid;

pub async fn list_bank_accounts(State(db): State<Db>) -> Result<Json<Vec<BankAccount>>, Problem> {
    let accounts =
        sqlx::query_as("SELECT id, name, currency, balance, updated_date FROM bank_accounts")
            .fetch_all(&db.pool)
            .await?;
    Ok(Json(accounts))
}

pub async fn create_bank_account(
    State(db): State<Db>,
    Json(mut account): Json<BankAccount>,
) -> Result<impl IntoResponse, Problem> {
    check_date("updated_date", account.updated_date.as_deref())?;
    account.name = account.name.trim().to_string();
    if account.id.is_empty() {
        account.id = Uuid::new_v4().to_string();
    }
    sqlx::query("INSERT INTO bank_accounts (id, name, currency, balance, updated_date) VALUES (?, ?, ?, ?, ?)")
        .bind(&account.id)
        .bind(&account.name)
        .bind(&account.currency)
        .bind(account.balance)
        .bind(&account.updated_date)
        .execute(&db.pool)
        .await?;
    Ok((StatusCode::CREATED, Json(account)))
}

pub async fn update_bank_account(
    State(db): State<Db>,
    Path(id): Path<String>,
    Json(account): Json<BankAccount>,
) -> Result<(), Problem> {
    check_date("updated_date", account.updated_date.as_deref())?;
    let updated = sqlx::query("UPDATE bank_accounts SET name = ?, currency = ?, balance = ?, updated_date = COALESCE(?, updated_date) WHERE id = ?")
        .bind(account.name.trim())
        .bind(&account.currency)
        .bind(account.balance)
        .bind(&account.updated_date)
        .bind(&id)
        .execute(&db.pool)
        .await?;
    found(updated)
}

pub async fn delete_bank_account(
    State(db): State<Db>,
    Path(id): Path<String>,
) -> Result<StatusCode, Problem> {
    let deleted = sqlx::query("DELETE FROM bank_accounts WHERE id = ?")
        .bind(&id)
        .execute(&db.pool)
        .await?;
    found(deleted)?;
    Ok(StatusCode::NO_CONTENT)
}
