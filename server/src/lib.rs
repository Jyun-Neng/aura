//! Aura's server: the API and the pages. `main.rs` runs it in a terminal, and
//! `desktop/` runs it inside the Mac app.

use axum::{
    Router,
    extract::Request,
    http::{HeaderValue, StatusCode, header::CACHE_CONTROL, header::HOST},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{any, delete, get, post, put},
};
use std::path::Path;
use std::sync::Arc;
use tower_http::{
    services::{ServeDir, ServeFile},
    set_header::SetResponseHeader,
};

pub mod config;
mod db;
mod error;
mod figures;
mod handlers;
mod holdings;
mod pages;
mod pricing;
mod validate;

use config::Config;
pub use db::check as check_database;
use db::{Database, Db};
use handlers::*;

/// `npm start` looks for the API on this port.
pub const PORT: u16 = 3000;

/// A server that is ready: its port is taken and its database is open.
pub struct Server {
    listener: tokio::net::TcpListener,
    app: Router,
}

impl Server {
    /// `pages` is the folder `ng build` wrote.
    pub async fn open(config: &Config, pages: &Path, port: u16) -> Result<Self, String> {
        // The port first: a second Aura must stop before it upgrades the
        // database under the one that is running.
        let address = format!("127.0.0.1:{port}");
        let listener = tokio::net::TcpListener::bind(&address).await.map_err(|e| {
            format!("Can't listen on {address}: {e}. Is another AURA server already running?")
        })?;
        let db = Database::init(&config.database)
            .await
            .map_err(|e| format!("Failed to initialize database: {e}"))?;
        let app = router(Arc::new(db), pages);
        Ok(Self { listener, app })
    }

    pub async fn run(self) -> Result<(), String> {
        axum::serve(self.listener, self.app)
            .await
            .map_err(|e| format!("Server error: {e}"))
    }
}

fn router(db: Db, pages: &Path) -> Router {
    Router::new()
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
        .fallback_service(files(pages))
        .layer(middleware::from_fn(only_this_computer))
        .with_state(db)
}

/// Refuses a request that was sent to any other name than this computer's own.
/// A website can point its own name at 127.0.0.1, and the browser would then
/// let it read the answers (DNS rebinding), but the name stays in the request.
async fn only_this_computer(request: Request, next: Next) -> Response {
    let host = request.headers().get(HOST).and_then(|h| h.to_str().ok());
    if host.is_some_and(is_this_computer) {
        next.run(request).await
    } else {
        (
            StatusCode::FORBIDDEN,
            "Aura only answers on localhost and 127.0.0.1",
        )
            .into_response()
    }
}

fn is_this_computer(host: &str) -> bool {
    let name = host.split_once(':').map_or(host, |(name, _port)| name);
    name.eq_ignore_ascii_case("localhost") || name == "127.0.0.1"
}

/// The app itself, as `ng build` left it. Every tab has an address of its own
/// that is no file: the page works out which one to show.
///
/// The pages come from the same address as the API, so nothing here allows
/// other websites to read it, and browsers refuse them.
fn files(folder: &Path) -> SetResponseHeader<ServeDir<ServeFile>, HeaderValue> {
    let index = folder.join("index.html");
    // Browsers ask each time whether a file changed, so a new build shows at once.
    SetResponseHeader::overriding(
        ServeDir::new(folder).fallback(ServeFile::new(index)),
        CACHE_CONTROL,
        HeaderValue::from_static("no-cache"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_its_own_names_reach_the_server() {
        for host in ["localhost:3000", "127.0.0.1:3000", "LOCALHOST", "localhost"] {
            assert!(is_this_computer(host), "{host}");
        }
        for host in [
            "evil.example:3000",
            "localhost.evil.example",
            "127.0.0.1.evil.example:3000",
            "",
        ] {
            assert!(!is_this_computer(host), "{host}");
        }
    }
}
