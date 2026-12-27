use super::{Book, Page};
use crate::db::{Db, Item as HeldItem, Trade};
use crate::error::Problem;
use crate::figures::*;
use axum::{Json, extract::State};
use std::collections::HashMap;

#[derive(serde::Serialize)]
pub struct Investments {
    /// The year of what holdings paid.
    paid_year: String,
    sections: Vec<Section>,
    /// The year of `earned` and `vests`: this one, once it has a trade.
    year: String,
    earned: Vec<Earned>,
    vests: Vec<Trade>,
}

/// Everything held in one currency. Every amount is in that currency.
#[derive(serde::Serialize)]
struct Section {
    currency: &'static str,
    cost: f64,
    /// A holding that never had a price counts at cost.
    market: f64,
    gain: Option<f64>, // None without any price
    percent: f64,
    paid: f64,
    /// Those without a live price.
    unpriced: Vec<String>,
    holdings: Vec<Holding>,
}

#[derive(serde::Serialize)]
struct Holding {
    ticker: String,
    name: String,
    currency: String,
    shares: f64,
    cost_basis: f64,
    price: Option<f64>,
    value: Option<f64>,
    gain: Option<f64>,
    paid: f64,
    items: Vec<Valued>,
}

/// One purchase, vest or import.
#[derive(serde::Serialize)]
struct Valued {
    #[serde(flatten)]
    item: HeldItem,
    /// Imported in the open month, so it can still be taken out.
    imported: bool,
    value: Option<f64>,
    gain: Option<f64>,
}

/// What trades and dividends brought; None when nothing is recorded.
#[derive(serde::Serialize)]
struct Earned {
    label: &'static str,
    usd: Option<f64>,
    twd: Option<f64>,
}

pub async fn investments(State(db): State<Db>) -> Result<Json<Page<Investments>>, Problem> {
    let book = Book::load(&db).await?;
    Ok(Json(book.page(book.investments())))
}

impl Book {
    pub(super) fn investments(&self) -> Investments {
        let trades = self.sent_trades();
        let this_year = &self.today[..4];
        let recorded = trades.iter().any(|t| t.date.starts_with(this_year));
        let year = if recorded { this_year } else { self.year() };
        let mut of_year = trades;
        of_year.retain(|t| t.date.starts_with(year));

        let earned = |kinds: &[&str], currency: &str| {
            let mut of = of_year
                .iter()
                .filter(|t| kinds.contains(&t.kind.as_str()) && t.currency == currency)
                .map(|t| match t.kind.as_str() {
                    "dividend" => t.amount,
                    _ => trade_gain(t),
                })
                .peekable();
            of.peek().is_some().then(|| of.sum())
        };
        let rows: [(&str, &[&str]); 4] = [
            ("Dividends and fund payouts", &["dividend"]),
            ("Option premiums", &["option_premium"]),
            ("Gains from sales", &["sell"]),
            ("Total", &["dividend", "option_premium", "sell"]),
        ];
        let mut vests: Vec<Trade> = of_year
            .iter()
            .filter(|t| t.kind == "vest")
            .map(|t| (*t).clone())
            .collect();
        vests.sort_by(|a, b| b.date.cmp(&a.date));
        Investments {
            paid_year: self.year().to_string(),
            sections: ["USD", "TWD"]
                .map(|c| self.section(c))
                .into_iter()
                .filter(|s| !s.holdings.is_empty() || s.paid > 0.0)
                .collect(),
            year: year.to_string(),
            earned: rows
                .map(|(label, kinds)| Earned {
                    label,
                    usd: earned(kinds, "USD"),
                    twd: earned(kinds, "TWD"),
                })
                .into(),
            vests,
        }
    }

    fn section(&self, currency: &'static str) -> Section {
        // What has no live price keeps that of the last update, as on Overview.
        let newest = self.months.last().map_or("", |m| &m.month);
        let saved: HashMap<&str, f64> = self
            .saved_holdings
            .iter()
            .filter(|h| h.month == newest && h.currency == currency)
            .map(|h| (h.ticker.as_str(), h.price))
            .collect();
        let year = self.year();
        let paid: Vec<&Trade> = self
            .sent_trades()
            .into_iter()
            .filter(|t| t.kind == "dividend" && t.currency == currency && t.date.starts_with(year))
            .collect();
        let mut holdings: Vec<Holding> = self
            .held
            .iter()
            .filter(|h| h.shares > 0.0 && h.currency == currency)
            .map(|h| {
                let live = self.prices.get(&h.ticker);
                let price = live.or(saved.get(h.ticker.as_str())).copied();
                let value = price.map(|p| h.shares * p);
                let valued = |item: &HeldItem| {
                    let value = price.map(|p| item.shares * p);
                    Valued {
                        item: item.clone(),
                        imported: self.imports.contains(&item.id),
                        value,
                        gain: value.map(|v| v - item.cost_basis),
                    }
                };
                let paid = paid.iter().filter(|t| t.ticker == h.ticker);
                Holding {
                    ticker: h.ticker.clone(),
                    name: h.name.clone(),
                    currency: h.currency.clone(),
                    shares: h.shares,
                    cost_basis: h.cost_basis,
                    price,
                    value,
                    gain: value.map(|v| v - h.cost_basis),
                    paid: paid.map(|t| t.amount).sum(),
                    items: h.items.iter().map(valued).collect(),
                }
            })
            .collect();
        let counts = |h: &Holding| h.value.unwrap_or(h.cost_basis);
        holdings.sort_by(|a, b| counts(b).total_cmp(&counts(a)));

        let cost: f64 = holdings.iter().map(|h| h.cost_basis).sum();
        let market: f64 = holdings.iter().map(counts).sum();
        let without = holdings
            .iter()
            .filter(|h| !self.prices.contains_key(&h.ticker));
        Section {
            currency,
            cost,
            market,
            gain: holdings
                .iter()
                .any(|h| h.price.is_some())
                .then_some(market - cost),
            percent: if cost > 0.0 {
                (market - cost) / cost * 100.0
            } else {
                0.0
            },
            paid: paid.iter().map(|t| t.amount).sum(),
            unpriced: without.map(|h| h.name.clone()).collect(),
            holdings,
        }
    }
}
