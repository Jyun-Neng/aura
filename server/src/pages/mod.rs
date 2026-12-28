//! What each tab shows, worked out here. A page loads what it needs in one
//! request, and again after a change. The browser only formats and draws.
//!
//! Every tab but Month close shows what the last update sent: closed months, and
//! the open one as it was then.

mod close;
mod history;
mod investments;
mod overview;
mod spending;
mod summary;
#[cfg(test)]
mod tests;

pub use close::close;
pub use history::{history, history_month, search};
pub use investments::investments;
pub use overview::overview;
pub use spending::spending;

use crate::db::{
    BalanceSnapshot, BankAccount, CashFlow, Db, HistoricalAsset, HoldingSnapshot, Investment, Loan,
    Trade, Trip,
};
use crate::error::Problem;
use crate::figures::*;
use crate::handlers::sent_items;
use crate::holdings;
use std::collections::{BTreeMap, HashMap, HashSet};

/// A page, with what the whole window needs to know.
#[derive(serde::Serialize)]
pub struct Page<T> {
    now: Now,
    page: T,
}

#[derive(serde::Serialize)]
struct Now {
    today: String,
    /// The month Month close is on: see `Book::closing`.
    closing: String,
    /// Today, or the nearest day of that month: the date a new item starts with.
    closing_day: String,
    closing_end: String,
    /// Whether it has reached its last day, so it can be closed.
    closing_over: bool,
    /// Live, or the last saved one until it arrives.
    rate: f64,
    live_rate: Option<f64>,
    /// Every month after it is open.
    latest_closed: Option<String>,
    latest_month: Option<String>,
    /// The day of the open month's last update.
    updated: Option<Updated>,
    /// Items added, changed or deleted since then, and whether a trade is one.
    waiting: usize,
    waiting_trades: bool,
    /// Whether the last update still has every item and balance as it is now, so
    /// there is nothing to update before a close.
    up_to_date: bool,
}

#[derive(serde::Serialize)]
struct Updated {
    month: String,
    on: String, // such as "12 December"
}

/// Everything the pages are worked out from, read together.
struct Book {
    today: String,
    rate: f64,
    live_rate: Option<f64>,
    prices: HashMap<String, f64>,
    cards: Vec<String>,
    months: Vec<HistoricalAsset>, // oldest first
    accounts: Vec<BankAccount>,
    loans: Vec<Loan>,
    balances: Vec<BalanceSnapshot>,
    saved_holdings: Vec<HoldingSnapshot>,
    trips: Vec<Trip>,
    /// What is held as the last update left it, with corrections since.
    held: Vec<Investment>,
    /// What is held once the trades that wait are applied. Only Month close uses it.
    next: Vec<Investment>,
    /// Cost that changes in the open month without money, once they are applied.
    next_unpaid: holdings::Unpaid,
    /// Items that were imported since the last close, by id.
    imports: HashSet<String>,
    /// Every ledger row and trade, also those that wait for an update. Only
    /// Month close shows them.
    all: Vec<Item>,
    /// The open month's items as its last update sent them.
    sent_open: Vec<Item>,
    /// What the other tabs work with.
    sent: Vec<Item>,
}

impl Book {
    async fn load(db: &Db) -> Result<Book, Problem> {
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        Book::load_on(db, today).await
    }

    async fn load_on(db: &Db, today: String) -> Result<Book, Problem> {
        let mut tx = db.pool.begin().await?;
        let flows: Vec<CashFlow> = sqlx::query_as("SELECT * FROM cash_flow ORDER BY date DESC")
            .fetch_all(&mut *tx)
            .await?;
        let trades: Vec<Trade> = sqlx::query_as("SELECT * FROM trades ORDER BY date DESC")
            .fetch_all(&mut *tx)
            .await?;
        let months: Vec<HistoricalAsset> =
            sqlx::query_as("SELECT * FROM historical_assets ORDER BY month")
                .fetch_all(&mut *tx)
                .await?;
        let accounts = sqlx::query_as("SELECT * FROM bank_accounts")
            .fetch_all(&mut *tx)
            .await?;
        let cards = sqlx::query_scalar("SELECT name FROM cards ORDER BY rowid")
            .fetch_all(&mut *tx)
            .await?;
        let loans = sqlx::query_as("SELECT * FROM loans")
            .fetch_all(&mut *tx)
            .await?;
        let balances = sqlx::query_as("SELECT * FROM balance_snapshots ORDER BY month")
            .fetch_all(&mut *tx)
            .await?;
        let saved_holdings = sqlx::query_as("SELECT * FROM holding_snapshots ORDER BY month")
            .fetch_all(&mut *tx)
            .await?;
        let trips = sqlx::query_as("SELECT * FROM trips ORDER BY tag")
            .fetch_all(&mut *tx)
            .await?;
        let held = holdings::all(&mut tx, false).await?;
        let next = holdings::all(&mut tx, true).await?;
        let next_unpaid = holdings::unpaid(&mut tx, true).await?;
        let imports = holdings::imports(&mut tx).await?;
        let sent = sent_items(&mut tx).await?;
        tx.commit().await?;

        let live = db.live.read().await;
        let saved_rate = months.last().map_or(0.0, |m| m.usd_twd_rate);
        let mut book = Book {
            today,
            rate: live.usd_twd_rate.unwrap_or(saved_rate),
            live_rate: live.usd_twd_rate,
            prices: live.prices.clone(),
            cards,
            months,
            accounts,
            loans,
            balances,
            saved_holdings,
            trips,
            held,
            next,
            next_unpaid,
            imports,
            all: as_items(flows, trades),
            sent_open: as_items(sent.cash_flow, sent.trades),
            sent: vec![],
        };
        book.use_live_prices();
        let closed = book.all.iter().filter(|x| !book.is_open(x.month()));
        book.sent = closed.chain(&book.sent_open).cloned().collect();
        Ok(book)
    }

    /// The open month's investments at live prices, as on Investments. What has
    /// none keeps the price of the last update. A closed month keeps its own.
    fn use_live_prices(&mut self) {
        let open = self.months.last().filter(|m| self.is_open(&m.month));
        let Some(month) = open.map(|m| m.month.clone()) else {
            return;
        };
        let (mut usd, mut twd) = (0.0, 0.0); // what live prices add to its totals
        for h in self.saved_holdings.iter_mut().filter(|h| h.month == month) {
            let Some(&price) = self.prices.get(&h.ticker) else {
                continue;
            };
            let more = h.shares * (price - h.price);
            match h.currency.as_str() {
                "USD" => usd += more,
                _ => twd += more,
            }
            h.price = price;
        }
        if let Some(m) = self.months.last_mut() {
            m.market_value_usd += usd;
            m.market_value_twd += twd;
            m.usd_twd_rate = self.rate;
        }
    }

    /// Puts a page together.
    fn page<T>(&self, page: T) -> Page<T> {
        let waiting = self.waiting();
        let closing = self.closing();
        let closing_end = month_end(&closing);
        let first = format!("{closing}-01");
        let updated = self.months.last().filter(|m| self.is_open(&m.month));
        let now = Now {
            closing_day: self.today.clone().max(first).min(closing_end.clone()),
            closing_over: self.today >= closing_end,
            closing_end,
            closing,
            today: self.today.clone(),
            rate: self.rate,
            live_rate: self.live_rate,
            latest_closed: self.latest_closed().map(str::to_string),
            latest_month: self.months.last().map(|m| m.month.clone()),
            updated: updated.and_then(|m| {
                Some(Updated {
                    month: m.month.clone(),
                    on: day_name(m.updated_at.as_ref()?),
                })
            }),
            waiting: waiting.len(),
            waiting_trades: waiting.iter().any(|x| x.trade.is_some()),
            up_to_date: updated.is_some_and(|m| waiting.is_empty() && self.has_balances(&m.month)),
        };
        Page { now, page }
    }

    /// The newest closed month. An old month, or one saved by hand, was never
    /// updated and counts as closed.
    fn latest_closed(&self) -> Option<&str> {
        let closed = |m: &&HistoricalAsset| m.closed_at.is_some() || m.updated_at.is_none();
        self.months
            .iter()
            .rev()
            .find(closed)
            .map(|m| m.month.as_str())
    }

    fn is_open(&self, month: &str) -> bool {
        self.latest_closed().is_none_or(|closed| month > closed)
    }

    /// The month after the newest closed one. Before the first close it is the
    /// first month with an update, or else with an item, so a month that ended
    /// can still be closed. A new user starts with the current month.
    fn closing(&self) -> String {
        if let Some(closed) = self.latest_closed() {
            return next_month(closed);
        }
        let current = month_of(&self.today);
        let first = match self.months.first() {
            Some(m) => Some(m.month.as_str()),
            None => self.all.iter().map(Item::month).min(),
        };
        first.map_or(current, |m| m.min(current)).to_string()
    }

    fn saved(&self, month: &str) -> Option<&HistoricalAsset> {
        self.months.iter().find(|m| m.month == month)
    }

    /// The year the yearly figures are about: that of the newest month.
    fn year(&self) -> &str {
        &self.months.last().map_or(&self.today, |m| &m.month)[..4]
    }

    /// In TWD, at the rate saved for that month, or the newest if there is none.
    fn twd(&self, amount: f64, currency: &str, month: &str) -> f64 {
        match currency {
            "USD" => amount * self.saved(month).map_or(self.rate, |m| m.usd_twd_rate),
            _ => amount,
        }
    }

    fn in_twd(&self, row: &CashFlow) -> f64 {
        self.twd(row.amount, &row.currency, month_of(&row.date))
    }

    fn trip_tags(&self) -> HashSet<&str> {
        self.trips.iter().map(|t| t.tag.as_str()).collect()
    }

    /// Ledger rows and dividends that the other tabs know, newest first.
    fn flows(&self) -> Vec<&CashFlow> {
        ledger(&self.sent)
    }

    fn sent_trades(&self) -> Vec<&Trade> {
        self.sent.iter().filter_map(|x| x.trade.as_ref()).collect()
    }

    /// Every month with rows, oldest first.
    fn totals(&self) -> BTreeMap<&str, Totals> {
        let mut months: BTreeMap<&str, Vec<&CashFlow>> = BTreeMap::new();
        for row in self.flows() {
            months.entry(month_of(&row.date)).or_default().push(row);
        }
        months
            .into_iter()
            .map(|(month, rows)| {
                let twd = |amount, currency: &str| self.twd(amount, currency, month);
                (month, Totals::of(rows.into_iter(), twd))
            })
            .collect()
    }

    /// Every saved month, oldest first. Each saved its own loan balances.
    fn points(&self) -> Vec<MonthPoint> {
        let loan = |m: &HistoricalAsset| {
            self.balances
                .iter()
                .filter(|b| b.kind == "loan" && b.month == m.month)
                .map(|b| at(m.usd_twd_rate, b.balance, &b.currency))
                .sum()
        };
        self.months
            .iter()
            .map(|m| MonthPoint::new(m, loan(m)))
            .collect()
    }

    /// Whether a month's snapshot has every balance as it is now.
    fn has_balances(&self, month: &str) -> bool {
        let accounts = self.accounts.iter().map(|a| ("account", &a.id, a.balance));
        let loans = self.loans.iter().map(|l| ("loan", &l.id, l.balance));
        let now: HashMap<(&str, &str), f64> = accounts
            .chain(loans)
            .map(|(kind, id, balance)| ((kind, id.as_str()), balance))
            .collect();
        let saved = self.balances.iter().filter(|b| b.month == month);
        let saved = saved.map(|b| ((b.kind.as_str(), b.ref_id.as_str()), b.balance));
        now == saved.collect()
    }

    /// Items of the month being closed: ledger rows and trades.
    fn closing_items(&self) -> Vec<&Item> {
        let closing = self.closing();
        self.all.iter().filter(|x| x.month() == closing).collect()
    }

    /// Items of that month that were added, changed or deleted since its last update.
    fn waiting(&self) -> Vec<&Item> {
        // Both come from the same table, so an unchanged item reads the same.
        let text = |x: &Item| serde_json::to_string(x).unwrap_or_default();
        let now = self.closing_items();
        let before: HashMap<&str, String> = self
            .sent_open
            .iter()
            .map(|x| (x.row.id.as_str(), text(x)))
            .collect();
        let ids: HashSet<&str> = now.iter().map(|x| x.row.id.as_str()).collect();
        let changed = |x: &&&Item| before.get(x.row.id.as_str()) != Some(&text(x));
        let gone = |x: &&Item| !ids.contains(x.row.id.as_str());
        now.iter()
            .filter(changed)
            .copied()
            .chain(self.sent_open.iter().filter(gone))
            .collect()
    }
}

fn as_items(flows: Vec<CashFlow>, trades: Vec<Trade>) -> Vec<Item> {
    let flows = flows.into_iter().map(Item::from);
    flows.chain(trades.into_iter().map(Item::from)).collect()
}

/// Ledger rows, and dividends among them. Newest first.
fn ledger(items: &[Item]) -> Vec<&CashFlow> {
    let mut rows: Vec<&CashFlow> = items
        .iter()
        .filter(|x| x.trade.is_none() || x.is_dividend())
        .map(|x| &x.row)
        .collect();
    rows.sort_by(|a, b| b.date.cmp(&a.date));
    rows
}

fn at(rate: f64, amount: f64, currency: &str) -> f64 {
    if currency == "USD" {
        amount * rate
    } else {
        amount
    }
}
