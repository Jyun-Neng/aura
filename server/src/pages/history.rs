use super::summary::Summary;
use super::{Book, Page, at};
use crate::db::Db;
use crate::error::Problem;
use crate::figures::*;
use axum::{
    Json,
    extract::{Path, Query, State},
};

/// Search shows no more than this.
const SEARCH_LIMIT: usize = 200;

#[derive(serde::Serialize)]
pub struct Month {
    month: String,
    net: f64,
    change: Option<f64>, // None for the first saved month
    left: f64,
}

/// A month opened.
#[derive(serde::Serialize)]
pub struct Opened {
    summary: Option<Summary>, // None for the first saved month
    rate: f64,
    /// What it held, in TWD.
    had: Vec<Had>,
    /// Whether it was saved without each account and holding, as old ones were.
    only_totals: bool,
    happened: Vec<Happened>,
}

#[derive(serde::Serialize)]
struct Had {
    name: &'static str,
    value: f64,
    parts: Vec<Part>,
}

#[derive(serde::Serialize)]
struct Part {
    name: String,
    value: f64,
}

/// The items of one step, in the order they are entered.
#[derive(serde::Serialize)]
struct Happened {
    name: &'static str,
    total: f64,
    rows: Vec<Item>,
}

#[derive(serde::Deserialize)]
pub struct Words {
    #[serde(default)]
    q: String,
}

#[derive(serde::Serialize)]
pub struct Found {
    count: usize,
    rows: Vec<Item>, // the newest ones
}

/// Every saved month, newest first.
pub async fn history(State(db): State<Db>) -> Result<Json<Page<Vec<Month>>>, Problem> {
    let book = Book::load(&db).await?;
    let (points, totals) = (book.points(), book.totals());
    let months = points.iter().enumerate().map(|(i, p)| Month {
        month: p.month.clone(),
        net: p.net,
        change: (i > 0).then(|| p.change(&points[i - 1])),
        left: totals.get(p.month.as_str()).map_or(0.0, |t| t.left),
    });
    Ok(Json(book.page(months.rev().collect())))
}

pub async fn history_month(
    State(db): State<Db>,
    Path(month): Path<String>,
) -> Result<Json<Page<Opened>>, Problem> {
    let book = Book::load(&db).await?;
    let opened = book.opened(&month).ok_or(Problem::Missing)?;
    Ok(Json(book.page(opened)))
}

/// Items of every month with all of the words, newest first.
pub async fn search(
    State(db): State<Db>,
    Query(words): Query<Words>,
) -> Result<Json<Page<Found>>, Problem> {
    let book = Book::load(&db).await?;
    Ok(Json(book.page(book.search(&words.q))))
}

impl Book {
    fn opened(&self, month: &str) -> Option<Opened> {
        let saved = self.saved(month)?;
        let point = self.points().into_iter().find(|p| p.month == month)?;
        let rate = point.rate;
        let accounts: Vec<Part> = self
            .balances
            .iter()
            .filter(|b| b.kind == "account" && b.month == month)
            .map(|b| Part {
                name: format!("{}, {}", b.name, b.currency),
                value: at(rate, b.balance, &b.currency),
            })
            .collect();
        let holdings = |currency: &str| {
            let mut parts: Vec<Part> = self
                .saved_holdings
                .iter()
                .filter(|h| h.month == month && h.currency == currency)
                .map(|h| Part {
                    name: h.name.clone(),
                    value: at(rate, h.shares * h.price, currency),
                })
                .collect();
            parts.sort_by(|a, b| b.value.total_cmp(&a.value));
            parts
        };
        let had = [
            ("Cash", point.cash, accounts),
            (
                "US investments",
                saved.market_value_usd * rate,
                holdings("USD"),
            ),
            (
                "Taiwan investments",
                saved.market_value_twd,
                holdings("TWD"),
            ),
            ("Personal loan", -point.loan, vec![]),
        ]
        .map(|(name, value, parts)| Had { name, value, parts });
        Some(Opened {
            summary: self.summary(month, false),
            rate,
            only_totals: had.iter().all(|h| h.parts.is_empty()),
            had: had.into(),
            happened: self.happened(month),
        })
    }

    fn happened(&self, month: &str) -> Vec<Happened> {
        let mut items: Vec<&Item> = self.sent.iter().filter(|x| x.month() == month).collect();
        items.sort_by(|a, b| a.row.date.cmp(&b.row.date));
        let list = |name, is_in: &dyn Fn(&Item) -> bool| {
            let rows = items.iter().copied().filter(|x| is_in(x));
            let rows: Vec<Item> = rows.cloned().collect();
            Happened {
                name,
                total: rows
                    .iter()
                    .map(|x| self.twd(signed(&x.row), &x.row.currency, month))
                    .sum(),
                rows,
            }
        };
        let mut cards = list("Cards", &|x| x.is_step("cards"));
        cards.rows.sort_by(by_bill);
        vec![
            list("Paycheck", &|x| x.is_step("paycheck")),
            cards,
            list("Investments", &|x| x.trade.is_some()),
            list("Banks", &|x| x.is_step("banks")),
        ]
    }

    fn search(&self, words: &str) -> Found {
        // "1,099" and "NT$1099" find 1099.
        let bare = |word: &str| {
            if !word.contains(|c: char| c.is_ascii_digit()) {
                return word.to_string();
            }
            let sign = ["nt$", "us$", "$"].iter().find(|s| word.starts_with(**s));
            word[sign.map_or(0, |s| s.len())..].replace(',', "")
        };
        let words = words.to_lowercase();
        let words: Vec<String> = words.split_whitespace().map(bare).collect();
        let matches = |x: &&Item| {
            let ticker = x.trade.as_ref().map(|t| t.ticker.as_str());
            let text = [
                Some(x.row.date.as_str()),
                x.row.purchase_date.as_deref(),
                Some(&x.row.description),
                Some(&x.row.category),
                x.row.tag.as_deref(),
                ticker,
                x.row.payment_source.as_deref(),
                Some(&x.row.amount.to_string()),
            ]
            .map(|t| t.unwrap_or(""))
            .join(" ")
            .to_lowercase();
            words.iter().all(|w| text.contains(w))
        };
        let mut rows: Vec<&Item> = self.sent.iter().filter(matches).collect();
        rows.sort_by(|a, b| b.row.date.cmp(&a.row.date));
        Found {
            count: rows.len(),
            rows: rows.into_iter().take(SEARCH_LIMIT).cloned().collect(),
        }
    }
}

/// In the order of a card's bill. Old rows without a purchase date come last.
pub fn by_bill(a: &Item, b: &Item) -> std::cmp::Ordering {
    let day = |x: &Item| {
        let day = x.row.purchase_date.clone().filter(|d| !d.is_empty());
        day.unwrap_or("9".to_string())
    };
    day(a).cmp(&day(b))
}
