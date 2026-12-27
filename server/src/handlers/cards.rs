use crate::db::Db;
use crate::error::{Problem, found, refuse};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};

#[derive(serde::Deserialize)]
pub struct NewCard {
    pub name: String,
}

pub async fn list_cards(State(db): State<Db>) -> Result<Json<Vec<String>>, Problem> {
    let cards = sqlx::query_scalar("SELECT name FROM cards ORDER BY rowid")
        .fetch_all(&db.pool)
        .await?;
    Ok(Json(cards))
}

pub async fn create_card(
    State(db): State<Db>,
    Json(card): Json<NewCard>,
) -> Result<StatusCode, Problem> {
    let name = card.name.trim();
    if name.is_empty() {
        return refuse("The name is missing.");
    }
    let added = sqlx::query("INSERT INTO cards (name) VALUES (?) ON CONFLICT DO NOTHING")
        .bind(name)
        .execute(&db.pool)
        .await?;
    if added.rows_affected() == 0 {
        return Err(Problem::Conflict(format!(
            "{name} is already one of your cards."
        )));
    }
    Ok(StatusCode::CREATED)
}

/// Its items keep its name.
pub async fn delete_card(
    State(db): State<Db>,
    Path(name): Path<String>,
) -> Result<StatusCode, Problem> {
    let deleted = sqlx::query("DELETE FROM cards WHERE name = ?")
        .bind(&name)
        .execute(&db.pool)
        .await?;
    found(deleted)?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{Database, test_pool};
    use std::sync::Arc;

    #[tokio::test]
    async fn a_card_is_added_once_and_can_come_back() {
        let db: Db = Arc::new(Database {
            pool: test_pool().await,
            live: Default::default(),
        });
        let add = async |name: &str| {
            let card = Json(NewCard { name: name.into() });
            create_card(State(db.clone()), card).await
        };
        let remove = async |name: &str| delete_card(State(db.clone()), Path(name.into())).await;
        let names = async || list_cards(State(db.clone())).await.unwrap().0;
        add(" Visa ").await.unwrap();
        add("Master").await.unwrap();
        assert!(matches!(add("visa").await, Err(Problem::Conflict(_))));
        assert!(matches!(add(" ").await, Err(Problem::Refused(_))));
        assert_eq!(names().await, ["Visa", "Master"]);
        remove("Visa").await.unwrap();
        assert!(matches!(remove("Visa").await, Err(Problem::Missing)));
        add("Visa").await.unwrap();
        assert_eq!(names().await, ["Master", "Visa"]);
    }
}
