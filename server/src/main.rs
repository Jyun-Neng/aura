use axum::{
    Router,
    http::{HeaderValue, StatusCode, header::CACHE_CONTROL},
    routing::{any, delete, get, post, put},
};
use std::path::Path;
use std::sync::Arc;
use tower_http::{
    services::{ServeDir, ServeFile},
    set_header::SetResponseHeader,
};

mod config;
mod db;
mod error;
mod figures;
mod handlers;
mod holdings;
mod pages;
mod pricing;
mod validate;

use db::Database;
use handlers::*;

#[tokio::main]
async fn main() {
    let config = match config::load() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{}", e);
            std::process::exit(1);
        }
    };
    println!("Connecting to database: {}", config.database.display());

    let db = match Database::init(&config.database).await {
        Ok(d) => Arc::new(d),
        Err(e) => {
            eprintln!("Failed to initialize database: {}", e);
            std::process::exit(1);
        }
    };

    // Build the Axum router
    let app = Router::new()
        // What each tab shows, worked out here
        .route("/api/pages/overview", get(pages::overview))
        .route("/api/pages/spending", get(pages::spending))
        .route("/api/pages/investments", get(pages::investments))
        .route("/api/pages/history", get(pages::history))
        .route("/api/pages/history/:month", get(pages::history_month))
        .route("/api/pages/search", get(pages::search))
        .route("/api/pages/close", get(pages::close))
        // Bank Accounts CRUD
        .route(
            "/api/bank-accounts",
            get(list_bank_accounts).post(create_bank_account),
        )
        .route(
            "/api/bank-accounts/:id",
            put(update_bank_account).delete(delete_bank_account),
        )
        // Cards: their items keep the name of one that is removed
        .route("/api/cards", get(list_cards).post(create_card))
        .route("/api/cards/:name", delete(delete_card))
        // Holdings: an update applies the trades. What was owned before Aura is
        // imported, and an item can be corrected
        .route(
            "/api/investments",
            get(list_investments).post(import_shares),
        )
        .route(
            "/api/investments/items/:id",
            put(correct_item).delete(remove_import),
        )
        // Cash Flow CRUD
        .route(
            "/api/cash-flow",
            get(list_cash_flows).post(create_cash_flow),
        )
        .route(
            "/api/cash-flow/:id",
            put(update_cash_flow).delete(delete_cash_flow),
        )
        // The month's paycheck, saved in one step
        .route("/api/paychecks", post(save_paycheck))
        // Saved months: read-only, written by /api/snapshots
        .route("/api/historical-assets", get(list_historical_assets))
        // Valuation Engine
        .route("/api/valuation", get(get_valuation))
        // Month close: prices everything and saves the month in one step
        .route("/api/snapshots", post(create_snapshot))
        .route("/api/holding-snapshots", get(list_holding_snapshots))
        .route("/api/balance-snapshots", get(list_balance_snapshots))
        // Loans CRUD
        .route("/api/loans", get(list_loans).post(create_loan))
        .route("/api/loans/:id", put(update_loan).delete(delete_loan))
        // Tags: trips have dates, every other tag is a project
        .route("/api/trips", get(list_trips).post(save_trip))
        .route("/api/trips/:tag", delete(delete_trip))
        // Trades CRUD
        .route("/api/trades", get(list_trades).post(create_trade))
        .route("/api/trades/:id", put(update_trade).delete(delete_trade))
        // An unknown address of the API is an error, never a page.
        .route("/api/*unknown", any(|| async { StatusCode::NOT_FOUND }))
        .fallback_service(files())
        .with_state(db);

    // `npm start` looks for the API on 3000.
    let port = std::env::var("AURA_PORT").unwrap_or_else(|_| "3000".into());
    let address = format!("127.0.0.1:{port}");
    let listener = match tokio::net::TcpListener::bind(&address).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!(
                "Can't listen on {address}: {}. Is another AURA server already running?",
                e
            );
            std::process::exit(1);
        }
    };
    println!("Aura is running on http://localhost:{port}");
    if let Err(e) = axum::serve(listener, app).await {
        eprintln!("Server error: {}", e);
        std::process::exit(1);
    }
}

/// The app itself, as `ng build` left it. Every tab has an address of its own
/// that is no file: the page works out which one to show.
///
/// The pages come from the same address as the API, so nothing here allows
/// other websites to read it, and browsers refuse them.
fn files() -> SetResponseHeader<ServeDir<ServeFile>, HeaderValue> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../client/dist/client/browser");
    let index = folder.join("index.html");
    if !index.is_file() {
        println!("The pages aren't built yet: run `npm run build` in client/.");
    }
    // Browsers ask each time whether a file changed, so a new build shows at once.
    SetResponseHeader::overriding(
        ServeDir::new(folder).fallback(ServeFile::new(index)),
        CACHE_CONTROL,
        HeaderValue::from_static("no-cache"),
    )
}
