use crate::pricing::Live;
use sqlx::SqliteConnection;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePool};
use std::path::Path;
use std::sync::Arc;
use tokio::sync::RwLock;

/// The numbered files in migrations/: each runs once, in order, all or nothing.
/// To change the tables, add a file. Never edit one that has run.
static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!();

#[derive(serde::Serialize, serde::Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct BankAccount {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub currency: String,
    pub balance: f64,
    #[serde(default)]
    pub updated_date: Option<String>, // when the balance was last confirmed
}

/// One purchase or vest that is still held, or what is left of it.
#[derive(serde::Serialize, serde::Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct Item {
    #[serde(default)]
    pub id: String, // empty in months saved before items could be corrected
    pub date: Option<String>, // None if owned before Aura
    pub shares: f64,
    pub cost_basis: f64,
}

/// A stock, ETF or fund, with everything held of it: see holdings.rs.
#[derive(serde::Serialize, Clone, Debug)]
pub struct Investment {
    pub ticker: String,
    pub name: String,
    pub r#type: String, // 'stock', 'etf', or 'fund'
    pub shares: f64,
    pub cost_basis: f64,
    pub currency: String, // 'USD' or 'TWD' - also determines the trading market
    pub items: Vec<Item>, // oldest first
}

#[derive(serde::Serialize, serde::Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct CashFlow {
    #[serde(default)]
    pub id: String,
    pub date: String,
    pub description: String,
    pub category: String,
    pub amount: f64,
    pub currency: String,
    pub r#type: String, // 'inflow' or 'outflow'
    /// The step of Month close it belongs to: 'paycheck', 'cards' or 'banks'.
    /// Worked out when left out; a row with a card always belongs to 'cards'.
    #[serde(default)]
    pub step: Option<String>,
    // Everything below may be left out of a request body: a create then uses
    // the default, and an update keeps what is stored. An empty string clears
    // a text field.
    #[serde(default)]
    pub spending_type: Option<String>, // see default_spending_type; None for income
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(default)]
    pub payment_source: Option<String>, // the card whose statement the row came from
    #[serde(default)]
    pub purchase_date: Option<String>, // YYYY-MM-DD; `date` is the statement's due date
    #[serde(default)]
    pub account_id: Option<String>, // its bank account; only for rows of the step 'banks'
    /// The one row a month for the cash taken out of its account, which Banks
    /// shows in a field of its own.
    #[serde(default)]
    pub cash_withdrawn: Option<bool>,
}

#[derive(serde::Serialize, sqlx::FromRow, Clone, Debug)]
pub struct HistoricalAsset {
    pub month: String,
    pub bank_usd: f64,
    pub bank_twd: f64,
    pub market_value_usd: f64,
    pub market_value_twd: f64,
    pub cost_basis_usd: f64,
    pub cost_basis_twd: f64,
    pub usd_twd_rate: f64,
    pub updated_at: Option<String>, // the last POST /api/snapshots
    /// When it was closed there. A month without either date is closed too: it
    /// was saved by hand, or before updates existed.
    pub closed_at: Option<String>,
    /// Cost that came or went without any money moving: imported shares, and
    /// corrections by hand that belong to no sale.
    pub imported_usd: f64,
    pub imported_twd: f64,
    pub corrected_usd: f64,
    pub corrected_twd: f64,
}

/// A debt subtracted from net worth. The mortgage is left out on purpose.
#[derive(serde::Serialize, serde::Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct Loan {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub currency: String,
    pub balance: f64,
    #[serde(default)]
    pub updated_date: Option<String>, // when the balance was last confirmed
}

#[derive(serde::Serialize, serde::Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct Trade {
    #[serde(default)]
    pub id: String,
    pub date: String,
    /// 'buy', 'sell', 'vest', 'option_premium' or 'dividend', which also covers fund payouts
    pub kind: String,
    pub ticker: String,
    #[serde(default)]
    pub shares: f64,
    #[serde(default)]
    pub amount: f64, // cash paid or received; for a vest, the value of the shares kept
    #[serde(default)]
    pub cost_basis: Option<f64>, // sells only: what the sold shares had cost; worked out by holdings.rs
    pub currency: String,
    #[serde(default)]
    pub note: Option<String>, // for a dividend, its name
}

#[derive(serde::Serialize, sqlx::FromRow, Clone, Debug)]
pub struct HoldingSnapshot {
    pub month: String,
    pub ticker: String,
    pub name: String,
    pub currency: String,
    pub shares: f64,
    pub price: f64,
    pub cost_basis: f64,
    pub items: Option<sqlx::types::Json<Vec<Item>>>, // None on months saved before items existed
}

#[derive(serde::Serialize, sqlx::FromRow, Clone, Debug)]
pub struct BalanceSnapshot {
    pub month: String,
    pub kind: String, // 'account' or 'loan'
    pub ref_id: String,
    pub name: String,
    pub currency: String,
    pub balance: f64,
}

/// A tag that is a trip. Every other tag is a project.
#[derive(serde::Serialize, serde::Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct Trip {
    pub tag: String,
    #[serde(default)]
    pub start_date: Option<String>, // YYYY-MM-DD; None while unknown
    #[serde(default)]
    pub end_date: Option<String>,
}

/// Categories that are fixed spending unless a row says otherwise.
const FIXED_CATEGORIES: &str =
    "'Loan Amortizations', 'Fixed Deductions', 'Taxation', 'Insurance', 'Subscriptions'";

/// The step a row belongs to when nobody says.
pub fn default_step(category: &str) -> &'static str {
    match category {
        "Salary" | "Fixed Deductions" => "paycheck",
        _ => "banks",
    }
}

pub fn default_spending_type(category: &str) -> &'static str {
    if FIXED_CATEGORIES.contains(&format!("'{}'", category)) {
        "fixed"
    } else {
        "flexible"
    }
}

pub struct Database {
    pub pool: SqlitePool,
    /// Prices and the exchange rate as last fetched, for the pages. Never stored:
    /// an update fetches its own.
    pub live: RwLock<Live>,
}

pub type Db = Arc<Database>;

impl Database {
    pub async fn init(path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        // Never create the file here: a missing path (e.g. Google Drive not mounted)
        // must fail instead of silently starting a fresh, empty database.
        // DELETE journal mode keeps everything in one file, so a synced folder
        // never uploads the main file without its WAL.
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(false)
            .journal_mode(SqliteJournalMode::Delete);
        let pool = SqlitePool::connect_with(options).await?;

        let waiting = upgrades_waiting(&pool).await?;
        // A new file is empty: there is nothing to back up.
        if !waiting.is_empty() && std::fs::metadata(path)?.len() > 0 {
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            let backup = path.with_file_name(format!(
                "{}-backup-{}.db",
                stem,
                chrono::Local::now().format("%Y%m%d-%H%M%S")
            ));
            std::fs::copy(path, &backup)
                .map_err(|e| format!("can't back up to {}: {}", backup.display(), e))?;
            let checked: String = {
                let copy = SqliteConnectOptions::new()
                    .filename(&backup)
                    .read_only(true);
                let copy = SqlitePool::connect_with(copy).await?;
                let result = sqlx::query_scalar("PRAGMA integrity_check")
                    .fetch_one(&copy)
                    .await?;
                copy.close().await;
                result
            };
            if checked != "ok" {
                return Err(format!(
                    "the backup {} is damaged ({}), so nothing was upgraded",
                    backup.display(),
                    checked
                )
                .into());
            }
            println!(
                "Upgrading the database. Backup saved and checked: {}",
                backup.display()
            );
        }

        MIGRATOR.run(&pool).await?;
        let live = RwLock::default();
        Ok(Self { pool, live })
    }
}

/// Whether Aura can use this file: its own database, or an empty one. Changes
/// nothing in it.
pub async fn check(path: &Path) -> Result<(), String> {
    let not_aura = |e: Box<dyn std::error::Error>| format!("{}: {e}", path.display());
    let options = SqliteConnectOptions::new().filename(path).read_only(true);
    let pool = SqlitePool::connect_with(options)
        .await
        .map_err(|e| not_aura(e.into()))?;
    let result = check_tables(&pool).await.map_err(not_aura);
    pool.close().await;
    result
}

async fn check_tables(pool: &SqlitePool) -> Result<(), Box<dyn std::error::Error>> {
    upgrades_waiting(pool).await?;
    let tables: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table'")
        .fetch_one(pool)
        .await?;
    if tables == 0 {
        return Ok(());
    }
    if !has_table(pool, "_sqlx_migrations").await? || !has_table(pool, "cash_flow").await? {
        return Err("this isn't a database of Aura".into());
    }
    let newest: i64 = sqlx::query_scalar("SELECT MAX(version) FROM _sqlx_migrations")
        .fetch_one(pool)
        .await?;
    if !MIGRATOR.version_exists(newest) {
        return Err("this database is from a newer version of Aura: update Aura first".into());
    }
    Ok(())
}

/// The numbers of the files in migrations/ that haven't run on this database yet.
async fn upgrades_waiting(pool: &SqlitePool) -> Result<Vec<i64>, Box<dyn std::error::Error>> {
    let all = MIGRATOR.iter().map(|m| m.version);
    if !has_table(pool, "_sqlx_migrations").await? {
        // The first file expects a new database.
        if has_table(pool, "cash_flow").await? {
            return Err(
                "this database is from an older version of Aura, too old to upgrade".into(),
            );
        }
        return Ok(all.collect());
    }
    let done: Vec<i64> = sqlx::query_scalar("SELECT version FROM _sqlx_migrations WHERE success")
        .fetch_all(pool)
        .await?;
    Ok(all.filter(|version| !done.contains(version)).collect())
}

async fn has_table(pool: &SqlitePool, table: &str) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT COUNT(*) > 0 FROM sqlite_master WHERE type = 'table' AND name = ?")
        .bind(table)
        .fetch_one(pool)
        .await
}

/// Copies a month's items for the other tabs, as they are now.
pub async fn send_items(conn: &mut SqliteConnection, month: &str) -> Result<(), sqlx::Error> {
    let flows: Vec<CashFlow> =
        sqlx::query_as("SELECT * FROM cash_flow WHERE substr(date, 1, 7) = ? ORDER BY rowid")
            .bind(month)
            .fetch_all(&mut *conn)
            .await?;
    let trades: Vec<Trade> =
        sqlx::query_as("SELECT * FROM trades WHERE substr(date, 1, 7) = ? ORDER BY rowid")
            .bind(month)
            .fetch_all(&mut *conn)
            .await?;
    let items = flows
        .iter()
        .map(|f| ("cash_flow", &f.id, serde_json::to_string(f)))
        .chain(
            trades
                .iter()
                .map(|t| ("trades", &t.id, serde_json::to_string(t))),
        );
    for (source, id, item) in items {
        sqlx::query("INSERT INTO sent_items (source, id, item) VALUES (?, ?, ?)")
            .bind(source)
            .bind(id)
            .bind(item.map_err(|e| sqlx::Error::Encode(e.into()))?)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

#[cfg(test)]
pub async fn test_pool() -> SqlitePool {
    // One connection, so every query sees the same in-memory database.
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    MIGRATOR.run(&pool).await.unwrap();
    pool
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_types() {
        assert_eq!(default_spending_type("Taxation"), "fixed");
        assert_eq!(default_spending_type("Food & Dining"), "flexible");
        assert_eq!(default_spending_type("Home"), "flexible");
    }

    /// A database file of its own, in a folder of its own.
    async fn file_with(sql: &[&str]) -> (std::path::PathBuf, SqlitePool) {
        let folder = std::env::temp_dir().join(format!("aura-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&folder).unwrap();
        let path = folder.join("aura.db");
        let options = SqliteConnectOptions::new()
            .filename(&path)
            .create_if_missing(true);
        let pool = SqlitePool::connect_with(options).await.unwrap();
        for sql in sql {
            sqlx::raw_sql(sql).execute(&pool).await.unwrap();
        }
        (path, pool)
    }

    #[tokio::test]
    async fn sets_up_an_empty_file_once_after_a_backup() {
        let (path, empty) = file_with(&["PRAGMA user_version = 1"]).await;
        empty.close().await;
        for _ in 0..2 {
            let db = Database::init(&path).await.unwrap();
            assert!(has_table(&db.pool, "sent_items").await.unwrap());
            db.pool.close().await;
            let files = std::fs::read_dir(path.parent().unwrap()).unwrap().count();
            assert_eq!(files, 2); // the database and one backup
        }
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[tokio::test]
    async fn leaves_a_database_that_is_too_old_alone() {
        let (path, old) = file_with(&["CREATE TABLE cash_flow (id TEXT PRIMARY KEY)"]).await;
        assert!(Database::init(&path).await.is_err());
        assert!(!has_table(&old, "loans").await.unwrap());
        old.close().await;
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[tokio::test]
    async fn accepts_only_its_own_databases() {
        let (path, pool) = file_with(&[]).await;
        assert!(check(&path).await.is_ok()); // empty
        MIGRATOR.run(&pool).await.unwrap();
        assert!(check(&path).await.is_ok());
        sqlx::raw_sql("UPDATE _sqlx_migrations SET version = 9999 WHERE version = 1")
            .execute(&pool)
            .await
            .unwrap();
        assert!(check(&path).await.unwrap_err().contains("newer version"));
        pool.close().await;
        std::fs::write(&path, "This is a text file, not a database. ".repeat(50)).unwrap();
        assert!(check(&path).await.is_err());
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();

        let (path, other) = file_with(&["CREATE TABLE songs (name TEXT)"]).await;
        assert!(check(&path).await.unwrap_err().contains("isn't a database"));
        other.close().await;
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[tokio::test]
    async fn starts_with_the_cards_that_have_items() {
        let (path, pool) = file_with(&[]).await;
        let first = sqlx::migrate::Migrator {
            migrations: MIGRATOR.migrations[..1].to_vec().into(),
            ..sqlx::migrate::Migrator::DEFAULT
        };
        first.run(&pool).await.unwrap();
        for (id, card) in [("a", "Visa"), ("b", ""), ("c", "Amex"), ("d", "Visa")] {
            sqlx::query(
                "INSERT INTO cash_flow (id, date, description, step, category, amount, currency, type, payment_source)
                 VALUES (?, '2026-12-01', 'Lunch', 'cards', 'Food & Dining', 1, 'TWD', 'outflow', ?)",
            )
            .bind(id)
            .bind(card)
            .execute(&pool)
            .await
            .unwrap();
        }
        pool.close().await;
        let db = Database::init(&path).await.unwrap();
        let cards: Vec<String> = sqlx::query_scalar("SELECT name FROM cards ORDER BY rowid")
            .fetch_all(&db.pool)
            .await
            .unwrap();
        assert_eq!(cards, ["Visa", "Amex"]);
        db.pool.close().await;
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[tokio::test]
    async fn a_deleted_bank_leaves_its_rows() {
        let pool = test_pool().await;
        for sql in [
            "INSERT INTO bank_accounts VALUES ('b', 'Bank', 'TWD', 1, NULL)",
            "INSERT INTO cash_flow (id, date, description, step, category, amount, currency, type, account_id)
                VALUES ('a', '2026-12-01', 'Rent', 'banks', 'Home', 1, 'TWD', 'outflow', 'b')",
            "DELETE FROM bank_accounts",
        ] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }
        let left: Vec<Option<String>> = sqlx::query_scalar("SELECT account_id FROM cash_flow")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(left, [None]);
    }
}
