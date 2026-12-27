use super::{Book, Page};
use crate::db::{CashFlow, Db};
use crate::error::Problem;
use crate::figures::*;
use axum::{
    Json,
    extract::{Query, State},
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(serde::Deserialize)]
pub struct Picked {
    #[serde(default)]
    year: String,
}

/// Everything is about one year.
#[derive(serde::Serialize)]
pub struct Spending {
    /// The picked one, or the newest.
    year: String,
    /// Every year to pick from, oldest first.
    years: Vec<String>,
    totals: Totals,
    months: Vec<Spent>,
    flexible: Flexible,
    /// Newest first.
    tags: Vec<Tag>,
    /// Those that belong to no trip or project.
    one_offs: Ranked,
}

#[derive(serde::Serialize)]
struct Spent {
    month: String,
    spent: f64,
    #[serde(flatten)]
    totals: Totals,
}

#[derive(serde::Serialize)]
struct Flexible {
    months: Vec<String>,
    total: f64,
    /// The three largest categories, and everything else.
    lines: Vec<Category>,
    rest: Vec<Category>,
}

#[derive(serde::Serialize)]
struct Category {
    name: String,
    total: f64,
    values: Vec<f64>, // one for each month
}

#[derive(serde::Serialize)]
struct Tag {
    tag: String,
    is_trip: bool,
    rows: usize,
    first: String,
    last: String,
    /// What it cost in every year together, if it has rows in another one too.
    all_years: Option<f64>,
    #[serde(flatten)]
    cost: Ranked,
}

/// Largest first.
#[derive(serde::Serialize)]
struct Ranked {
    total: f64,
    items: Vec<Named>,
}

#[derive(serde::Serialize)]
struct Named {
    name: String,
    value: f64,
}

pub async fn spending(
    State(db): State<Db>,
    Query(picked): Query<Picked>,
) -> Result<Json<Page<Spending>>, Problem> {
    let book = Book::load(&db).await?;
    Ok(Json(book.page(book.spending(&picked.year))))
}

/// Adds up amounts by name, largest first.
fn ranked<'a>(amounts: impl Iterator<Item = (&'a str, f64)>) -> Ranked {
    let mut items: Vec<Named> = Vec::new();
    for (name, value) in amounts {
        match items.iter_mut().find(|i| i.name == name) {
            Some(item) => item.value += value,
            None => items.push(Named {
                name: name.to_string(),
                value,
            }),
        }
    }
    items.sort_by(|a, b| b.value.total_cmp(&a.value));
    Ranked {
        total: items.iter().map(|i| i.value).sum(),
        items,
    }
}

impl Book {
    pub(super) fn spending(&self, picked: &str) -> Spending {
        let flows = self.flows();
        let totals = self.totals();
        let mut years: BTreeSet<&str> = totals.keys().map(|m| year_of(m)).collect();
        years.insert(self.year());
        let year = years.get(picked).copied().unwrap_or(self.year());
        let months: Vec<&str> = totals.keys().copied().collect();
        let months: Vec<&str> = months.into_iter().filter(|m| year_of(m) == year).collect();
        let of_year: Vec<&CashFlow> = flows
            .iter()
            .copied()
            .filter(|f| year_of(&f.date) == year)
            .collect();
        let mut lines = self.flexible_by_category(&of_year, &months);
        lines.retain(|c| c.total > 0.0);
        // A fourth line says more than "everything else" with one thing in it.
        let rest = lines.split_off(if lines.len() == 4 {
            4
        } else {
            lines.len().min(3)
        });

        Spending {
            totals: months.iter().map(|m| totals[m]).sum(),
            months: months
                .iter()
                .map(|m| Spent {
                    month: m.to_string(),
                    spent: totals[m].spent(),
                    totals: totals[m],
                })
                .collect(),
            flexible: Flexible {
                total: lines.iter().chain(&rest).map(|c| c.total).sum(),
                months: months.iter().map(|m| m.to_string()).collect(),
                lines,
                rest,
            },
            tags: self.tags(&flows, year),
            one_offs: ranked(
                of_year
                    .iter()
                    .filter(|f| f.r#type == "outflow" && type_of(f) == "one_off")
                    .filter(|f| f.tag.as_deref().unwrap_or("").is_empty())
                    .map(|f| (f.description.as_str(), self.in_twd(f))),
            ),
            year: year.to_string(),
            years: years.iter().map(|y| y.to_string()).collect(),
        }
    }

    /// Flexible spending per category for each month, largest total first.
    fn flexible_by_category(&self, flows: &[&CashFlow], months: &[&str]) -> Vec<Category> {
        let trips = self.trip_tags();
        let mut categories: Vec<Category> = Vec::new();
        for flow in flows {
            let Some(at) = months.iter().position(|m| *m == month_of(&flow.date)) else {
                continue;
            };
            if flow.r#type != "outflow" || type_of(flow) != "flexible" {
                continue;
            }
            let name = counted_category(flow, &trips);
            let known = categories.iter().position(|c| c.name == name);
            let known = known.unwrap_or_else(|| {
                categories.push(Category {
                    name: name.to_string(),
                    total: 0.0,
                    values: vec![0.0; months.len()],
                });
                categories.len() - 1
            });
            categories[known].values[at] += self.in_twd(flow);
        }
        for category in &mut categories {
            category.total = category.values.iter().sum();
        }
        categories.sort_by(|a, b| b.total.total_cmp(&a.total));
        categories
    }

    /// What each tag cost in one year.
    fn tags(&self, flows: &[&CashFlow], year: &str) -> Vec<Tag> {
        let trips = self.trip_tags();
        let mut by_tag: BTreeMap<&str, Vec<&CashFlow>> = BTreeMap::new();
        for flow in flows.iter().filter(|f| f.r#type == "outflow") {
            if let Some(tag) = flow.tag.as_deref().filter(|t| !t.is_empty()) {
                by_tag.entry(tag).or_default().push(flow);
            }
        }
        let mut tags: Vec<Tag> = by_tag
            .into_iter()
            .filter_map(|(tag, all)| {
                let of_year = |r: &&CashFlow| year_of(&r.date) == year;
                let rows: Vec<&CashFlow> = all.iter().copied().filter(of_year).collect();
                let total = || all.iter().map(|r| self.in_twd(r)).sum();
                Some(Tag {
                    tag: tag.to_string(),
                    is_trip: trips.contains(tag),
                    rows: rows.len(),
                    // Newest first, like every list of rows.
                    first: rows.last()?.date.clone(),
                    last: rows.first()?.date.clone(),
                    all_years: (rows.len() < all.len()).then(total),
                    cost: ranked(rows.iter().map(|r| (r.category.as_str(), self.in_twd(r)))),
                })
            })
            .collect();
        tags.sort_by(|a, b| b.last.cmp(&a.last));
        tags
    }
}
