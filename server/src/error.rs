use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use sqlx::error::ErrorKind;

/// Why a request failed. Every handler answers with it, so the same fault always
/// gets the same status, and the app can show the message as it is.
#[derive(Debug)]
pub enum Problem {
    /// Something in the request is wrong: 400.
    Refused(String),
    /// The request is fine, but not for what is stored: 409.
    Conflict(String),
    /// There is no such record: 404.
    Missing,
    /// 400 if a rule of the tables refused a value, otherwise a server fault: 500.
    Database(sqlx::Error),
}

impl From<sqlx::Error> for Problem {
    fn from(e: sqlx::Error) -> Self {
        Problem::Database(e)
    }
}

impl IntoResponse for Problem {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            Problem::Refused(message) => (StatusCode::BAD_REQUEST, message),
            Problem::Conflict(message) => (StatusCode::CONFLICT, message),
            Problem::Missing => (StatusCode::NOT_FOUND, "It doesn't exist any more.".into()),
            Problem::Database(e) => {
                let status = if broke_a_rule(&e) {
                    StatusCode::BAD_REQUEST
                } else {
                    eprintln!("Database error: {}", e);
                    StatusCode::INTERNAL_SERVER_ERROR
                };
                (status, e.to_string())
            }
        };
        (status, Json(message)).into_response()
    }
}

/// Such as a category that isn't in the list, or a bank that doesn't exist.
fn broke_a_rule(e: &sqlx::Error) -> bool {
    e.as_database_error()
        .is_some_and(|e| !matches!(e.kind(), ErrorKind::Other))
}

pub fn refuse<T>(message: impl Into<String>) -> Result<T, Problem> {
    Err(Problem::Refused(message.into()))
}

/// `Missing` when an update or a deletion found nothing to change.
pub fn found(result: sqlx::sqlite::SqliteQueryResult) -> Result<(), Problem> {
    match result.rows_affected() {
        0 => Err(Problem::Missing),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_pool;

    #[tokio::test]
    async fn only_a_broken_rule_is_the_requests_fault() {
        let pool = test_pool().await;
        let status = |sql: &'static str| {
            let run = sqlx::query(sql).execute(&pool);
            async {
                Problem::from(run.await.unwrap_err())
                    .into_response()
                    .status()
            }
        };
        let bad_currency = "INSERT INTO loans VALUES ('l', 'Loan', 'EUR', 1, NULL)";
        assert_eq!(status(bad_currency).await, StatusCode::BAD_REQUEST);
        let fault = "SELECT * FROM no_such_table";
        assert_eq!(status(fault).await, StatusCode::INTERNAL_SERVER_ERROR);
    }
}
