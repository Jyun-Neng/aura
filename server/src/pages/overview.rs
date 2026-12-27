use super::{Book, Page};
use crate::db::Db;
use crate::error::Problem;
use crate::figures::*;
use axum::{
    Json,
    extract::{Query, State},
};
use std::collections::HashMap;

/// How far back the growth chart goes.
#[derive(serde::Deserialize, Clone, Copy, Default, PartialEq)]
pub enum Range {
    #[default]
    #[serde(rename = "ytd")]
    Ytd,
    #[serde(rename = "1y")]
    Year,
    #[serde(rename = "3y")]
    ThreeYears,
}

#[derive(serde::Deserialize)]
pub struct Shown {
    #[serde(default)]
    range: Range,
}

#[derive(serde::Serialize)]
pub struct Overview {
    /// Oldest first. The first one is where the growth starts from: the last month
    /// of the year before, the same month one or three years ago, or the first saved.
    months: Vec<Month>,
    /// Whether there are enough months for a longer range to say more.
    has_1y: bool,
    has_3y: bool,
    /// Every year with a month shown.
    years: Vec<Year>,
}

/// A whole year, or the part of it that is saved.
#[derive(serde::Serialize)]
struct Year {
    year: String,
    /// Why net worth changed. In the year of the first saved month, since that one.
    bridge: Vec<BridgeRow>,
    passive: Passive,
}

#[derive(serde::Serialize)]
struct Month {
    #[serde(flatten)]
    point: MonthPoint,
    gain: f64,
    /// Since the month before. None for the first saved month.
    change: Option<f64>,
    /// None for the first one shown.
    change_since_first: Option<f64>,
    /// Empty for the first saved month: there is nothing to compare it with.
    bridge: Vec<BridgeRow>,
    parts: Vec<Part>,
}

/// Cash or investments at market value.
#[derive(serde::Serialize)]
struct Part {
    name: &'static str,
    value: f64,
    share: Option<f64>, // percent
    gain: Option<f64>,
}

#[derive(serde::Serialize)]
struct Passive {
    total: f64,
    sources: Vec<Source>,
    year_before: f64,
}

#[derive(serde::Serialize)]
struct Source {
    name: &'static str,
    value: f64,
}

pub async fn overview(
    State(db): State<Db>,
    Query(shown): Query<Shown>,
) -> Result<Json<Page<Overview>>, Problem> {
    let book = Book::load(&db).await?;
    Ok(Json(book.page(book.overview(shown.range))))
}

impl Book {
    pub(super) fn overview(&self, range: Range) -> Overview {
        let points = self.points();
        let bridges = self.bridges(&points);
        let start = range_start(&points, range);
        let shown = &points[start..];
        let mut since = 0.0;
        let months: Vec<Month> = shown
            .iter()
            .enumerate()
            .map(|(i, point)| {
                // The first one shown can have a saved month before it too.
                let before = (start + i).checked_sub(1);
                let change = before.map(|b| point.change(&points[b]));
                if i > 0 {
                    since += change.unwrap_or(0.0);
                }
                Month {
                    gain: point.net - point.put,
                    change,
                    change_since_first: (i > 0).then_some(since),
                    bridge: add_bridges(bridges.get(point.month.as_str()).into_iter()),
                    parts: self.parts(point),
                    point: point.clone(),
                }
            })
            .collect();
        let mut names: Vec<&str> = shown.iter().map(|p| year_of(&p.month)).collect();
        names.dedup();
        let first = points.first().map_or("", |p| &p.month);
        let years = names.into_iter().map(|year| {
            let of_year = points.iter().filter(|p| year_of(&p.month) == year);
            Year {
                year: year.to_string(),
                bridge: add_bridges(of_year.filter_map(|p| bridges.get(p.month.as_str()))),
                passive: self.passive_income(year),
            }
        });
        let a_year = range_start(&points, Range::Year);
        let newest = points.last().map_or("", |p| &p.month);
        Overview {
            months,
            has_1y: a_year < range_start(&points, Range::Ytd)
                || (!points.is_empty() && first <= month_before(newest, 12).as_str()),
            has_3y: range_start(&points, Range::ThreeYears) < a_year,
            years: years.collect(),
        }
    }

    /// One for every saved month after the first.
    fn bridges<'a>(&self, points: &'a [MonthPoint]) -> HashMap<&'a str, Vec<BridgeRow>> {
        let totals = self.totals();
        let trades = self.sent_trades();
        let saved: Vec<_> = self.months.iter().zip(points).collect();
        saved
            .windows(2)
            .map(|pair| {
                let (before, after) = (pair[0], pair[1]);
                let months = months_between(&before.0.month, &after.0.month);
                let left = months.iter().filter_map(|m| totals.get(m.as_str()));
                let left = left.map(|t| t.left).sum();
                let (mut gains, mut vested) = (0.0, 0.0);
                for t in &trades {
                    let month = month_of(&t.date);
                    if months.iter().any(|m| m == month) {
                        gains += self.twd(trade_gain(t), &t.currency, month);
                        vested += self.twd(vest_value(t), &t.currency, month);
                    }
                }
                let rows = bridge(before, after, left, gains, vested);
                (after.1.month.as_str(), rows)
            })
            .collect()
    }

    fn parts(&self, point: &MonthPoint) -> Vec<Part> {
        let Some(m) = self.saved(&point.month) else {
            return vec![];
        };
        let usd = m.market_value_usd * m.usd_twd_rate;
        let twd = m.market_value_twd;
        let usd_gain = usd - m.cost_basis_usd * m.usd_twd_rate;
        let twd_gain = twd - m.cost_basis_twd;
        let total = point.cash + usd + twd;
        [
            ("Cash", point.cash, None),
            ("Investments", usd + twd, Some(usd_gain + twd_gain)),
            ("In US dollars", usd, Some(usd_gain)),
            ("In Taiwan dollars", twd, Some(twd_gain)),
        ]
        .map(|(name, value, gain)| Part {
            name,
            value,
            share: (total > 0.0).then(|| value / total * 100.0),
            gain,
        })
        .into()
    }

    /// A year's passive income, by source.
    fn passive_income(&self, year: &str) -> Passive {
        let is_fund = |ticker: &str| {
            let held = self.held.iter().find(|h| h.ticker == ticker);
            held.is_some_and(|h| h.r#type == "fund")
        };
        let of = |year: &str| {
            let (mut dividends, mut funds, mut interest) = (0.0, 0.0, 0.0);
            for x in &self.sent {
                if !is_passive(&x.row) || !x.row.date.starts_with(year) {
                    continue;
                }
                let source = match &x.trade {
                    None if x.row.category != DIVIDENDS => &mut interest,
                    Some(t) if is_fund(&t.ticker) => &mut funds,
                    _ => &mut dividends,
                };
                *source += self.in_twd(&x.row);
            }
            [dividends, funds, interest]
        };
        let values = of(year);
        let before = year.parse().map_or(0, |y: i32| y - 1).to_string();
        let names = ["Dividends", "Fund distributions", "Bank interest"];
        let sources = names.into_iter().zip(values);
        Passive {
            total: values.iter().sum(),
            sources: sources
                .map(|(name, value)| Source { name, value })
                .collect(),
            year_before: of(&before).iter().sum(),
        }
    }
}

/// The month a range starts from, as its place in `points`.
fn range_start(points: &[MonthPoint], range: Range) -> usize {
    let Some(newest) = points.last().map(|p| p.month.as_str()) else {
        return 0;
    };
    let back = match range {
        Range::Ytd => {
            let first = points
                .iter()
                .position(|p| year_of(&p.month) == year_of(newest));
            return first.unwrap_or(0).saturating_sub(1);
        }
        Range::Year => month_before(newest, 12),
        Range::ThreeYears => month_before(newest, 36),
    };
    points.iter().position(|p| p.month >= back).unwrap_or(0)
}
