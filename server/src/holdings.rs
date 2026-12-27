//! What is held, as separate items: one for each purchase or vest. A sale takes
//! units from the oldest item first (FIFO), so its cost is that of those units.
//!
//! A trade waits until its month is updated. The update applies it to
//! `investments` once, and logs in `investment_changes` what it did to each
//! item, so later updates skip it. The log is always in order of date. A trade
//! that belongs before others, was changed, or is gone, makes the update revert
//! the log back to that place and apply the rest again, in order.
//!
//! An item corrected by hand is logged too, after the trades before it. It is
//! applied again with them, except when a trade that it followed on the same
//! item was deleted or changed: then it is reverted for good.
//!
//! Shares owned before Aura are imported with only their total cost, and come
//! before every trade. What a sale of them had cost is an estimate, until the
//! cost of what is left is corrected: the difference then belongs to the sale.

use crate::db::{Investment, Item, Trade};
use crate::error::{Problem, refuse};
use crate::handlers::latest_closed;
use chrono::Local;
use sqlx::SqliteConnection;
use sqlx::types::Json;
use std::collections::{BTreeSet, HashMap, HashSet};
use uuid::Uuid;

// Fractional units leave tiny remainders behind.
const NOTHING: f64 = 1e-6;

/// Within a day, sales come last.
fn order(trade: &Trade) -> (&str, u8) {
    (&trade.date, (trade.kind == "sell").into())
}

/// At most four decimals: 12, or 3.25.
fn units(shares: f64) -> f64 {
    (shares * 1e4).round() / 1e4
}

fn adds_units(trade: &Trade) -> bool {
    matches!(trade.kind.as_str(), "buy" | "vest")
}

/// Puts an item in its place. No date sorts first, and items of one day stay in
/// the order they came.
fn insert(items: &mut Vec<Item>, item: Item) {
    let place = items.partition_point(|i| i.date <= item.date);
    items.insert(place, item);
}

/// What one trade, import or correction did to one item, as in `investment_changes`.
#[derive(sqlx::FromRow, Clone, Debug)]
struct Change {
    trade_id: Option<String>, // None for an import or a correction by hand
    kind: String,
    date: String,
    item_id: String,
    item_date: Option<String>,
    shares: f64, // below 0 for units that were sold
    cost: f64,
    shares_before: f64,
    cost_before: f64,
}

/// What one trade did, or one import or correction.
#[derive(Clone, Debug)]
struct Step {
    changes: Vec<Change>, // never empty
}

impl Step {
    fn first(&self) -> &Change {
        &self.changes[0]
    }

    fn is_sale(&self) -> bool {
        self.first().kind == "sell"
    }

    fn cost(&self) -> f64 {
        self.changes.iter().map(|c| c.cost).sum()
    }

    /// Whether this trade would do the same again.
    fn is_from(&self, trade: &Trade) -> bool {
        let first = self.first();
        let shares: f64 = self.changes.iter().map(|c| c.shares).sum();
        first.trade_id.as_ref() == Some(&trade.id)
            && first.kind == trade.kind
            && first.date == trade.date
            && (shares.abs() - trade.shares).abs() < NOTHING
            // What a sale brought doesn't matter to the units it took.
            && (self.is_sale() || self.cost() == trade.amount)
    }
}

/// Applies one trade to the items, oldest first. A purchase that is applied
/// again keeps the `id` of its item.
fn apply(items: &mut Vec<Item>, trade: &Trade, id: Option<String>) -> Result<Step, Problem> {
    let change = |item: &Item, shares, cost, shares_before, cost_before| Change {
        trade_id: Some(trade.id.clone()),
        kind: trade.kind.clone(),
        date: trade.date.clone(),
        item_id: item.id.clone(),
        item_date: item.date.clone(),
        shares,
        cost,
        shares_before,
        cost_before,
    };
    if adds_units(trade) {
        let item = Item {
            id: id.unwrap_or_else(|| Uuid::new_v4().to_string()),
            date: Some(trade.date.clone()),
            shares: trade.shares,
            cost_basis: trade.amount,
        };
        let changes = vec![change(&item, trade.shares, trade.amount, 0.0, 0.0)];
        insert(items, item);
        return Ok(Step { changes });
    }
    // Units bought after the sale can't have been sold in it.
    let there = |i: &Item| i.date.as_ref().is_none_or(|d| *d <= trade.date);
    let held: f64 = items.iter().filter(|i| there(i)).map(|i| i.shares).sum();
    if trade.shares > held + NOTHING {
        return refuse(format!(
            "You held {} units of {} on {}, so you can't sell {}.",
            units(held),
            trade.ticker,
            trade.date,
            units(trade.shares)
        ));
    }
    let (mut left, mut changes) = (trade.shares, Vec::new());
    for item in items.iter_mut().filter(|i| there(i)) {
        if left <= NOTHING {
            break;
        }
        let (mut shares, mut cost) = (item.shares, item.cost_basis);
        if item.shares > left + NOTHING {
            // Whole cents, so what was sold and what is left add up.
            cost = cost.min((item.cost_basis * left / item.shares * 100.0).round() / 100.0);
            shares = left;
        }
        changes.push(change(item, -shares, -cost, item.shares, item.cost_basis));
        left -= shares;
        item.shares -= shares;
        item.cost_basis -= cost;
    }
    items.retain(|i| i.shares > NOTHING);
    Ok(Step { changes })
}

/// Imports or corrects an item again after what came before it changed. Then a
/// correction counts in proportion: units that were doubled are doubled again.
/// None if the item has been sold meanwhile.
fn by_hand_again(items: &mut Vec<Item>, step: Step) -> Option<Step> {
    let mut change = step.changes.into_iter().next()?;
    if change.kind == "import" {
        let item = Item {
            id: change.item_id.clone(),
            date: None,
            shares: change.shares,
            cost_basis: change.cost,
        };
        insert(items, item);
        let changes = vec![change];
        return Some(Step { changes });
    }
    let item = items.iter_mut().find(|i| i.id == change.item_id)?;
    let again = |now: f64, before: f64, by: f64| match before {
        _ if now == before => by,
        0.0 => by,
        _ => now * by / before,
    };
    change.shares = again(item.shares, change.shares_before, change.shares);
    change.cost = again(item.cost_basis, change.cost_before, change.cost);
    change.cost = (change.cost * 100.0).round() / 100.0;
    (change.shares_before, change.cost_before) = (item.shares, item.cost_basis);
    item.shares += change.shares;
    item.cost_basis += change.cost;
    Some(Step {
        changes: vec![change],
    })
}

/// Puts the items back as they were before a step. Every later step must be
/// reverted already.
fn revert(items: &mut Vec<Item>, step: &Step) {
    for c in step.changes.iter().rev() {
        let at = items.iter().position(|i| i.id == c.item_id);
        if c.shares_before <= 0.0 {
            items.retain(|i| i.id != c.item_id);
        } else if let Some(at) = at {
            (items[at].shares, items[at].cost_basis) = (c.shares_before, c.cost_before);
        } else {
            // Sold completely, so it was the first of its day.
            let first = items.partition_point(|i| i.date < c.item_date);
            let item = Item {
                id: c.item_id.clone(),
                date: c.item_date.clone(),
                shares: c.shares_before,
                cost_basis: c.cost_before,
            };
            items.insert(first, item);
        }
    }
}

/// Brings the items and the log up to date with the trades. Returns whether
/// anything changed.
fn catch_up(items: &mut Vec<Item>, log: &mut Vec<Step>, trades: &[Trade]) -> Result<bool, Problem> {
    // A trade, if any, with the corrections that followed it. Imports come first.
    type Block<'a> = (Option<&'a Trade>, Vec<Step>);
    let mut blocks: Vec<Block> = vec![(None, vec![])];
    let mut touched = HashSet::new();
    let mut ids = HashMap::new();
    for step in log.iter() {
        let first = step.first();
        if first.kind == "import" {
            blocks[0].1.push(step.clone());
            continue;
        }
        if first.kind == "edit" {
            if !touched.contains(&first.item_id) {
                blocks.last_mut().unwrap().1.push(step.clone());
            }
            continue;
        }
        if first.kind != "sell" {
            ids.insert(first.trade_id.clone(), first.item_id.clone());
        }
        match trades.iter().find(|t| step.is_from(t)) {
            Some(trade) => blocks.push((Some(trade), vec![step.clone()])),
            None => touched.extend(step.changes.iter().map(|c| c.item_id.clone())),
        }
    }
    let known: HashSet<&str> = blocks
        .iter()
        .filter_map(|(trade, _)| trade.map(|t| t.id.as_str()))
        .collect();
    let new = trades.iter().filter(|t| !known.contains(t.id.as_str()));
    let new: Vec<Block> = new.map(|t| (Some(t), vec![])).collect();
    blocks.extend(new);
    // Stable, so trades of one moment stay in the order they were entered.
    blocks.sort_by_key(|(trade, _)| trade.map(order));

    // What is in the right place already stays as it is.
    let mut kept = 0;
    let mut again = Vec::new();
    for (trade, steps) in blocks {
        let mut steps = steps.into_iter();
        if let Some(trade) = trade {
            let applied = steps.next();
            let in_place = again.is_empty()
                && applied.is_some()
                && log.get(kept).is_some_and(|s| s.is_from(trade));
            match in_place {
                true => kept += 1,
                false => again.push((Some(trade), None)),
            }
        }
        for step in steps {
            let same = |s: &Step| {
                let (a, b) = (s.first(), step.first());
                (
                    &a.kind,
                    &a.item_id,
                    a.shares,
                    a.cost,
                    a.shares_before,
                    a.cost_before,
                ) == (
                    &b.kind,
                    &b.item_id,
                    b.shares,
                    b.cost,
                    b.shares_before,
                    b.cost_before,
                )
            };
            match again.is_empty() && log.get(kept).is_some_and(same) {
                true => kept += 1,
                false => again.push((None, Some(step))),
            }
        }
    }
    if again.is_empty() && kept == log.len() {
        return Ok(false);
    }
    for step in log.drain(kept..).rev() {
        revert(items, &step);
    }
    for next in again {
        match next {
            (Some(trade), _) => {
                let id = ids.get(&Some(trade.id.clone())).cloned();
                log.push(apply(items, trade, id)?);
            }
            (None, Some(step)) => log.extend(by_hand_again(items, step)),
            (None, None) => {}
        }
    }
    Ok(true)
}

/// What the log says about cost, besides that of what is held.
#[derive(Default)]
struct Settled {
    /// What each sale had cost, by its id.
    sales: HashMap<String, f64>,
    imported: f64,
    /// Corrections that belong to no sale.
    corrected: f64,
}

fn settle(log: &[Step]) -> Settled {
    let cents = |cost: f64| (cost * 100.0).round() / 100.0;
    let mut settled = Settled::default();
    let mut imports = HashSet::new();
    for (at, step) in log.iter().enumerate() {
        let first = step.first();
        match (first.kind.as_str(), &first.trade_id) {
            ("import", _) => {
                imports.insert(&first.item_id);
                settled.imported += first.cost;
            }
            ("sell", Some(id)) => {
                settled.sales.insert(id.clone(), -step.cost());
            }
            ("edit", _) => {
                // Only what was owned before Aura has an estimated cost.
                let sold: Vec<&Change> = log[..at]
                    .iter()
                    .filter(|s| s.is_sale() && first.item_date.is_none())
                    .flat_map(|s| &s.changes)
                    .filter(|c| c.item_id == first.item_id)
                    .collect();
                if sold.is_empty() {
                    match imports.contains(&first.item_id) {
                        true => settled.imported += first.cost,
                        false => settled.corrected += first.cost,
                    }
                    continue;
                }
                // Two sales share it by their units.
                let (mut cost, mut units) =
                    (first.cost, sold.iter().map(|c| c.shares).sum::<f64>());
                for c in sold {
                    let part = cents(cost * c.shares / units);
                    let sale = c.trade_id.as_ref().and_then(|id| settled.sales.get_mut(id));
                    if let Some(sale) = sale {
                        *sale -= part;
                    }
                    cost -= part;
                    units -= c.shares;
                }
            }
            _ => {}
        }
    }
    for cost in settled.sales.values_mut() {
        *cost = cents(*cost);
    }
    settled
}

async fn items_of(
    conn: &mut SqliteConnection,
    ticker: &str,
    currency: &str,
) -> Result<Vec<Item>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, date, shares, cost_basis FROM investments
         WHERE ticker = ? AND currency = ? ORDER BY rowid",
    )
    .bind(ticker)
    .bind(currency)
    .fetch_all(conn)
    .await
}

async fn log_of(
    conn: &mut SqliteConnection,
    ticker: &str,
    currency: &str,
) -> Result<Vec<Step>, sqlx::Error> {
    let changes: Vec<Change> = sqlx::query_as(
        "SELECT * FROM investment_changes WHERE ticker = ? AND currency = ? ORDER BY id",
    )
    .bind(ticker)
    .bind(currency)
    .fetch_all(conn)
    .await?;
    let mut log: Vec<Step> = Vec::new();
    for change in changes {
        match log.last_mut() {
            Some(step) if change.trade_id.is_some() && step.first().trade_id == change.trade_id => {
                step.changes.push(change)
            }
            _ => log.push(Step {
                changes: vec![change],
            }),
        }
    }
    Ok(log)
}

/// A ticker as it will be once its trades up to `until` (a month) are applied.
struct Plan {
    items: Vec<Item>,
    log: Vec<Step>,
    changed: bool,
}

async fn plan(
    conn: &mut SqliteConnection,
    ticker: &str,
    currency: &str,
    until: &str,
) -> Result<Plan, Problem> {
    let closed = latest_closed(conn).await?.unwrap_or_default();
    let mut items = items_of(conn, ticker, currency).await?;
    let mut log = log_of(conn, ticker, currency).await?;
    let trades: Vec<Trade> = sqlx::query_as(
        "SELECT * FROM trades WHERE ticker = ? AND currency = ?
            AND kind NOT IN ('option_premium', 'dividend')
            AND substr(date, 1, 7) > ? AND substr(date, 1, 7) <= ? ORDER BY rowid",
    )
    .bind(ticker)
    .bind(currency)
    .bind(&closed)
    .bind(until)
    .fetch_all(&mut *conn)
    .await?;
    let changed = catch_up(&mut items, &mut log, &trades)?;
    Ok(Plan {
        items,
        log,
        changed,
    })
}

/// Works out what each sale of a ticker had cost, also of those that wait.
/// Refuses trades that can't be right. Changes nothing that is held.
pub async fn check(
    conn: &mut SqliteConnection,
    ticker: &str,
    currency: &str,
) -> Result<(), Problem> {
    let plan = plan(conn, ticker, currency, "9999-12").await?;
    for (sale, cost) in settle(&plan.log).sales {
        sqlx::query("UPDATE trades SET cost_basis = ? WHERE id = ?")
            .bind(cost)
            .bind(sale)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

/// Forgets a security that was never held after all.
pub async fn forget(
    conn: &mut SqliteConnection,
    ticker: &str,
    currency: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "DELETE FROM securities WHERE ticker = ?1 AND currency = ?2
            AND NOT EXISTS (SELECT 1 FROM investments WHERE ticker = ?1 AND currency = ?2)
            AND NOT EXISTS (SELECT 1 FROM investment_changes WHERE ticker = ?1 AND currency = ?2)
            AND NOT EXISTS (SELECT 1 FROM trades WHERE ticker = ?1 AND currency = ?2
                AND kind NOT IN ('option_premium', 'dividend'))",
    )
    .bind(ticker)
    .bind(currency)
    .execute(conn)
    .await?;
    Ok(())
}

async fn tickers(conn: &mut SqliteConnection) -> Result<Vec<(String, String)>, sqlx::Error> {
    sqlx::query_as("SELECT ticker, currency FROM securities")
        .fetch_all(conn)
        .await
}

async fn log_step(
    conn: &mut SqliteConnection,
    (ticker, currency): (&str, &str),
    step: &Step,
) -> Result<(), sqlx::Error> {
    for c in &step.changes {
        sqlx::query(
            "INSERT INTO investment_changes (trade_id, kind, date, ticker, currency, item_id,
                item_date, shares, cost, shares_before, cost_before)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&c.trade_id)
        .bind(&c.kind)
        .bind(&c.date)
        .bind(ticker)
        .bind(currency)
        .bind(&c.item_id)
        .bind(&c.item_date)
        .bind(c.shares)
        .bind(c.cost)
        .bind(c.shares_before)
        .bind(c.cost_before)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// Replaces the items held of a ticker. Their order in the table is the order in
/// which they are sold.
async fn save_items(
    conn: &mut SqliteConnection,
    (ticker, currency): (&str, &str),
    items: &[Item],
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM investments WHERE ticker = ? AND currency = ?")
        .bind(ticker)
        .bind(currency)
        .execute(&mut *conn)
        .await?;
    for item in items {
        sqlx::query(
            "INSERT INTO investments (id, ticker, currency, date, shares, cost_basis)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(&item.id)
        .bind(ticker)
        .bind(currency)
        .bind(&item.date)
        .bind(item.shares)
        .bind(item.cost_basis)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// Cost that the open month gained or lost without any money moving.
#[derive(Default, Clone, Copy, Debug)]
pub struct Unpaid {
    pub imported_usd: f64,
    pub imported_twd: f64,
    /// Corrections by hand that belong to no sale.
    pub corrected_usd: f64,
    pub corrected_twd: f64,
}

/// As the last update left it, or as it will be after the next one.
pub async fn unpaid(conn: &mut SqliteConnection, next: bool) -> Result<Unpaid, Problem> {
    let mut unpaid = Unpaid::default();
    let month = next_update(conn).await?;
    for (ticker, currency) in tickers(conn).await? {
        let log = match next {
            true => plan(conn, &ticker, &currency, &month).await?.log,
            false => log_of(conn, &ticker, &currency).await?,
        };
        let settled = settle(&log);
        let (imported, corrected) = match currency.as_str() {
            "USD" => (&mut unpaid.imported_usd, &mut unpaid.corrected_usd),
            _ => (&mut unpaid.imported_twd, &mut unpaid.corrected_twd),
        };
        *imported += settled.imported;
        *corrected += settled.corrected;
    }
    Ok(unpaid)
}

/// Applies the trades of a month that aren't in `investments` yet. When it also
/// closes, none of them can change anymore, so the log starts empty again.
/// Call it before the month is marked closed.
pub async fn update(
    conn: &mut SqliteConnection,
    month: &str,
    close: bool,
) -> Result<Unpaid, Problem> {
    for (ticker, currency) in tickers(conn).await? {
        let plan = plan(conn, &ticker, &currency, month).await?;
        if !plan.changed {
            continue;
        }
        save_items(conn, (&ticker, &currency), &plan.items).await?;
        sqlx::query("DELETE FROM investment_changes WHERE ticker = ? AND currency = ?")
            .bind(&ticker)
            .bind(&currency)
            .execute(&mut *conn)
            .await?;
        for step in &plan.log {
            log_step(conn, (&ticker, &currency), step).await?;
        }
        check(conn, &ticker, &currency).await?;
        forget(conn, &ticker, &currency).await?;
    }
    let unpaid = unpaid(conn, false).await?;
    if close {
        sqlx::query("DELETE FROM investment_changes")
            .execute(&mut *conn)
            .await?;
    }
    Ok(unpaid)
}

/// The open month, if it was updated already.
async fn open_update(conn: &mut SqliteConnection) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT max(month) FROM historical_assets WHERE updated_at IS NOT NULL AND closed_at IS NULL",
    )
    .fetch_one(conn)
    .await
}

/// Imports shares owned before Aura, on every tab at once. `price` is live, if
/// there is one.
pub async fn import(
    conn: &mut SqliteConnection,
    (ticker, currency): (&str, &str),
    shares: f64,
    cost_basis: f64,
    price: Option<f64>,
) -> Result<(), Problem> {
    let item = Item {
        id: Uuid::new_v4().to_string(),
        date: None,
        shares,
        cost_basis,
    };
    let change = Change {
        trade_id: None,
        kind: "import".into(),
        date: Local::now().format("%Y-%m-%d").to_string(),
        item_id: item.id.clone(),
        item_date: None,
        shares,
        cost: cost_basis,
        shares_before: 0.0,
        cost_before: 0.0,
    };
    let changes = vec![change];
    log_step(conn, (ticker, currency), &Step { changes }).await?;
    let mut items = items_of(conn, ticker, currency).await?;
    insert(&mut items, item);
    save_items(conn, (ticker, currency), &items).await?;
    check(conn, ticker, currency).await?;
    show(conn, (ticker, currency), Units::Moved(price)).await
}

/// Takes out shares that were imported by mistake, on every tab at once.
pub async fn remove_import(conn: &mut SqliteConnection, id: &str) -> Result<(), Problem> {
    let (ticker, currency) = holding_of(conn, id).await?;
    let log = log_of(conn, &ticker, &currency).await?;
    let of_item = |s: &&Step| s.changes.iter().any(|c| c.item_id == id);
    if !log
        .iter()
        .filter(of_item)
        .any(|s| s.first().kind == "import")
    {
        return refuse("Only shares imported since the last closed month can be removed.");
    }
    if log.iter().filter(of_item).any(|s| s.is_sale()) {
        return refuse(
            "A sale took units from these shares. Delete it and update the month first.",
        );
    }
    sqlx::query("DELETE FROM investment_changes WHERE item_id = ?")
        .bind(id)
        .execute(&mut *conn)
        .await?;
    sqlx::query("DELETE FROM investments WHERE id = ?")
        .bind(id)
        .execute(&mut *conn)
        .await?;
    check(conn, &ticker, &currency).await?;
    show(conn, (&ticker, &currency), Units::Moved(None)).await?;
    Ok(forget(conn, &ticker, &currency).await?)
}

/// The items that `remove_import` can take out, by id.
pub async fn imports(conn: &mut SqliteConnection) -> Result<HashSet<String>, sqlx::Error> {
    let ids: Vec<String> =
        sqlx::query_scalar("SELECT item_id FROM investment_changes WHERE kind = 'import'")
            .fetch_all(conn)
            .await?;
    Ok(ids.into_iter().collect())
}

/// The ticker and currency of an item.
async fn holding_of(conn: &mut SqliteConnection, id: &str) -> Result<(String, String), Problem> {
    sqlx::query_as("SELECT ticker, currency FROM investments WHERE id = ?")
        .bind(id)
        .fetch_optional(conn)
        .await?
        .ok_or(Problem::Missing)
}

/// Corrects the units and cost of one item, on every tab at once. Trades that
/// wait still have to fit.
pub async fn correct(
    conn: &mut SqliteConnection,
    id: &str,
    shares: f64,
    cost_basis: f64,
) -> Result<(), Problem> {
    let (ticker, currency) = holding_of(conn, id).await?;
    let items = items_of(conn, &ticker, &currency).await?;
    let item = items.iter().find(|i| i.id == id).ok_or(Problem::Missing)?;
    let change = Change {
        trade_id: None,
        kind: "edit".into(),
        date: Local::now().format("%Y-%m-%d").to_string(),
        item_id: item.id.clone(),
        item_date: item.date.clone(),
        shares: shares - item.shares,
        cost: cost_basis - item.cost_basis,
        shares_before: item.shares,
        cost_before: item.cost_basis,
    };
    if (change.shares, change.cost) == (0.0, 0.0) {
        return Ok(());
    }
    let changes = vec![change];
    log_step(conn, (&ticker, &currency), &Step { changes }).await?;
    sqlx::query("UPDATE investments SET shares = ?, cost_basis = ? WHERE id = ?")
        .bind(shares)
        .bind(cost_basis)
        .bind(id)
        .execute(&mut *conn)
        .await?;
    check(conn, &ticker, &currency).await?;
    show(conn, (&ticker, &currency), Units::Corrected).await
}

/// Why the units of a holding changed outside of an update.
enum Units {
    /// Such as after a split: the value stays, so the price of a unit changes.
    Corrected,
    /// They came or went, at this price.
    Moved(Option<f64>),
}

/// Puts a holding that was imported or corrected in the open month's last update
/// too, with the sales whose cost that changed. A closed month stays as it is.
async fn show(
    conn: &mut SqliteConnection,
    (ticker, currency): (&str, &str),
    units: Units,
) -> Result<(), Problem> {
    let Some(month) = open_update(conn).await? else {
        return Ok(());
    };
    for (sale, cost) in settle(&log_of(conn, ticker, currency).await?).sales {
        sqlx::query(
            "UPDATE sent_items SET item = json_set(item, '$.cost_basis', ?)
             WHERE source = 'trades' AND id = ?",
        )
        .bind(cost)
        .bind(sale)
        .execute(&mut *conn)
        .await?;
    }
    let items = items_of(conn, ticker, currency).await?;
    let shares: f64 = items.iter().map(|i| i.shares).sum();
    let cost: f64 = items.iter().map(|i| i.cost_basis).sum();
    let saved: Option<(f64, f64)> = sqlx::query_as(
        "DELETE FROM holding_snapshots WHERE month = ? AND ticker = ? AND currency = ?
         RETURNING shares, price",
    )
    .bind(&month)
    .bind(ticker)
    .bind(currency)
    .fetch_optional(&mut *conn)
    .await?;
    let price = match (units, saved) {
        (Units::Corrected, Some((before, price))) => Some(price * before / shares),
        (Units::Corrected, None) => None,
        (Units::Moved(live), saved) => live.or(saved.map(|(_, price)| price)),
    };
    if !items.is_empty() {
        sqlx::query(
            "INSERT INTO holding_snapshots (month, ticker, name, currency, shares, price, cost_basis, items)
             SELECT ?, ticker, name, currency, ?, ?, ?, ? FROM securities
             WHERE ticker = ? AND currency = ?",
        )
        .bind(&month)
        .bind(shares)
        // Without any price it counts at cost, until the next update.
        .bind(price.unwrap_or(cost / shares))
        .bind(cost)
        .bind(Json(&items))
        .bind(ticker)
        .bind(currency)
        .execute(&mut *conn)
        .await?;
    }
    // `currency` is USD or TWD, so the names of the columns are known.
    let of = currency.to_lowercase();
    sqlx::query(&format!(
        "UPDATE historical_assets SET (market_value_{of}, cost_basis_{of}) =
            (SELECT coalesce(sum(shares * price), 0), coalesce(sum(cost_basis), 0)
             FROM holding_snapshots WHERE month = ?1 AND currency = ?2)
         WHERE month = ?1"
    ))
    .bind(&month)
    .bind(currency)
    .execute(&mut *conn)
    .await?;
    let unpaid = unpaid(conn, false).await?;
    sqlx::query(
        "UPDATE historical_assets SET imported_usd = ?, imported_twd = ?, corrected_usd = ?,
            corrected_twd = ? WHERE month = ?",
    )
    .bind(unpaid.imported_usd)
    .bind(unpaid.imported_twd)
    .bind(unpaid.corrected_usd)
    .bind(unpaid.corrected_twd)
    .bind(&month)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// The month to update next. Without a closed month, every trade counts.
async fn next_update(conn: &mut SqliteConnection) -> Result<String, sqlx::Error> {
    let month: Option<String> =
        sqlx::query_scalar("SELECT strftime('%Y-%m', ? || '-01', '+1 month')")
            .bind(latest_closed(conn).await?)
            .fetch_one(conn)
            .await?;
    Ok(month.unwrap_or("9999-12".to_string()))
}

/// Every security, with the items held of it: as the last update left them, or
/// as they will be after the next one. One that was sold has none.
pub async fn all(conn: &mut SqliteConnection, next: bool) -> Result<Vec<Investment>, Problem> {
    let securities: Vec<(String, String, String, String)> =
        sqlx::query_as("SELECT ticker, currency, name, type FROM securities ORDER BY rowid")
            .fetch_all(&mut *conn)
            .await?;
    let month = next_update(conn).await?;
    let mut all = Vec::new();
    for (ticker, currency, name, r#type) in securities {
        let items = if next {
            plan(conn, &ticker, &currency, &month).await?.items
        } else {
            items_of(conn, &ticker, &currency).await?
        };
        all.push(Investment {
            ticker,
            name,
            r#type,
            shares: items.iter().map(|i| i.shares).sum(),
            cost_basis: items.iter().map(|i| i.cost_basis).sum(),
            currency,
            items,
        });
    }
    Ok(all)
}

/// The ticker and currency of everything that needs a price: what is held, and
/// what will be after the next update. A trade that was changed or deleted can
/// bring back a holding that was sold.
pub async fn to_price(conn: &mut SqliteConnection) -> Result<BTreeSet<(String, String)>, Problem> {
    let mut held = all(conn, false).await?;
    held.extend(all(conn, true).await?);
    held.retain(|h| h.shares > 0.0);
    Ok(held.into_iter().map(|h| (h.ticker, h.currency)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trade(date: &str, kind: &str, shares: f64, amount: f64) -> Trade {
        Trade {
            id: Uuid::new_v4().to_string(),
            date: date.into(),
            kind: kind.into(),
            ticker: "AAA".into(),
            shares,
            amount,
            cost_basis: None,
            currency: "USD".into(),
            note: None,
        }
    }

    /// A ticker through several updates.
    #[derive(Default)]
    struct Held {
        items: Vec<Item>,
        log: Vec<Step>,
    }
    impl Held {
        fn owning(shares: f64, cost: f64) -> Self {
            let mut held = Held::default();
            held.import(shares, cost);
            held
        }
        fn import(&mut self, shares: f64, cost: f64) {
            let change = Change {
                trade_id: None,
                kind: "import".into(),
                date: "2026-12-30".into(),
                item_id: Uuid::new_v4().to_string(),
                item_date: None,
                shares,
                cost,
                shares_before: 0.0,
                cost_before: 0.0,
            };
            let changes = vec![change];
            self.log
                .extend(by_hand_again(&mut self.items, Step { changes }));
        }
        fn update(&mut self, trades: &[&Trade]) {
            let trades: Vec<Trade> = trades.iter().map(|t| (*t).clone()).collect();
            catch_up(&mut self.items, &mut self.log, &trades).unwrap();
            assert!(!catch_up(&mut self.items, &mut self.log, &trades).unwrap());
        }
        /// Items as (day, units, cost); day 0 has no date.
        fn items(&self) -> Vec<(u32, f64, f64)> {
            let day = |i: &Item| i.date.as_ref().map_or(0, |d| d[8..].parse().unwrap());
            let items = self.items.iter();
            items.map(|i| (day(i), i.shares, i.cost_basis)).collect()
        }
        fn cost_of(&self, sale: &Trade) -> f64 {
            settle(&self.log).sales[&sale.id]
        }
        fn correct(&mut self, at: usize, shares: f64, cost: f64) {
            let item = &mut self.items[at];
            let change = Change {
                trade_id: None,
                kind: "edit".into(),
                date: "2026-12-31".into(),
                item_id: item.id.clone(),
                item_date: item.date.clone(),
                shares: shares - item.shares,
                cost: cost - item.cost_basis,
                shares_before: item.shares,
                cost_before: item.cost_basis,
            };
            (item.shares, item.cost_basis) = (shares, cost);
            self.log.push(Step {
                changes: vec![change],
            });
        }
    }

    #[test]
    fn a_sale_takes_the_oldest_units_first() {
        let first = trade("2026-12-03", "buy", 10.0, 100.0);
        let second = trade("2026-12-20", "vest", 10.0, 150.0);
        let sale = trade("2026-12-22", "sell", 12.0, 240.0);
        let mut held = Held::default();
        held.update(&[&sale, &second, &first]); // the date decides, not the order entered
        assert_eq!(held.items(), [(20, 8.0, 120.0)]);
        assert_eq!(held.cost_of(&sale), 130.0);
        // What was owned before Aura is the oldest of all, whatever its date.
        let first = trade("2026-12-03", "buy", 12.0, 120.0);
        let mut held = Held::default();
        held.update(&[&first, &sale]);
        held.import(12.0, 60.0);
        held.update(&[&first, &sale]);
        assert_eq!(held.items(), [(3, 12.0, 120.0)]);
        assert_eq!(held.cost_of(&sale), 60.0);
    }

    #[test]
    fn a_trade_counts_once_so_a_correction_stays() {
        let sale = trade("2026-12-05", "sell", 5.0, 90.0);
        let mut held = Held::owning(10.0, 100.0);
        held.update(&[&sale]);
        assert_eq!(held.items(), [(0, 5.0, 50.0)]);
        held.correct(0, 5.0, 60.0);
        let mut buy = trade("2026-12-10", "buy", 1.0, 10.0);
        for _ in 0..2 {
            held.update(&[&sale, &buy]);
            assert_eq!(held.items(), [(0, 5.0, 60.0), (10, 1.0, 10.0)]);
        }
        // Changing or deleting a later purchase leaves the correction alone.
        buy.amount = 12.0;
        held.update(&[&sale, &buy]);
        assert_eq!(held.items(), [(0, 5.0, 60.0), (10, 1.0, 12.0)]);
        held.update(&[&sale]);
        assert_eq!(held.items(), [(0, 5.0, 60.0)]);
        assert_eq!(held.cost_of(&sale), 40.0);
        // Without the sale, everything is as it was before it.
        held.update(&[]);
        assert_eq!(held.items(), [(0, 10.0, 100.0)]);
        // A correction from before the sale stays.
        held.correct(0, 10.0, 120.0);
        held.update(&[&sale]);
        assert_eq!(held.items(), [(0, 5.0, 60.0)]);
        held.update(&[]);
        assert_eq!(held.items(), [(0, 10.0, 120.0)]);
    }

    #[test]
    fn a_deleted_sale_leaves_the_others_right() {
        let buy = trade("2026-12-02", "buy", 5.0, 75.0);
        let sales = [
            trade("2026-12-05", "sell", 5.0, 90.0),
            trade("2026-12-06", "sell", 7.0, 90.0),
        ];
        let mut held = Held::owning(10.0, 100.0);
        for trades in [vec![&buy, &sales[0]], vec![&buy, &sales[0], &sales[1]]] {
            held.update(&trades);
        }
        assert_eq!(held.items(), [(2, 3.0, 45.0)]);
        assert_eq!(held.cost_of(&sales[1]), 80.0);
        // The other sale now takes the oldest units.
        held.update(&[&buy, &sales[1]]);
        assert_eq!(held.items(), [(0, 3.0, 30.0), (2, 5.0, 75.0)]);
        assert_eq!(held.cost_of(&sales[1]), 70.0);
        held.update(&[&buy]);
        assert_eq!(held.items(), [(0, 10.0, 100.0), (2, 5.0, 75.0)]);
    }

    #[test]
    fn a_changed_purchase_also_changes_the_sales_that_used_it() {
        let mut first = trade("2026-12-01", "buy", 5.0, 50.0);
        let second = trade("2026-12-02", "buy", 5.0, 100.0);
        let sale = trade("2026-12-05", "sell", 6.0, 90.0);
        let mut held = Held::default();
        held.update(&[&first, &second, &sale]);
        assert_eq!(held.items(), [(2, 4.0, 80.0)]);
        first.amount = 60.0;
        held.update(&[&first, &second, &sale]);
        assert_eq!(held.items(), [(2, 4.0, 80.0)]);
        assert_eq!(held.cost_of(&sale), 80.0);
        // The sale needs the first purchase, so that one can't go.
        let left = [second.clone(), sale.clone()];
        assert!(catch_up(&mut held.items, &mut held.log, &left).is_err());
    }

    #[test]
    fn cents_and_fractions_add_up() {
        let buy = trade("2026-12-01", "buy", 0.3, 10.0);
        let sale = |day| trade(day, "sell", 0.1, 5.0);
        let sales = [sale("2026-12-02"), sale("2026-12-03"), sale("2026-12-04")];
        let mut held = Held::default();
        held.update(&[&buy, &sales[0], &sales[1], &sales[2]]);
        assert!(held.items.is_empty());
        let costs: Vec<f64> = sales.iter().map(|s| held.cost_of(s)).collect();
        assert_eq!(costs, [3.33, 3.34, 3.33]);
    }

    #[test]
    fn nobody_sells_more_than_they_held_that_day() {
        let sell = |shares| {
            let mut items = vec![];
            apply(&mut items, &trade("2026-12-03", "buy", 3.0, 9.0), None).unwrap();
            apply(&mut items, &trade("2026-12-05", "buy", 3.0, 9.0), None).unwrap();
            apply(&mut items, &trade("2026-12-04", "sell", shares, 9.0), None).map(|_| items.len())
        };
        assert!(sell(3.5).is_err());
        assert_eq!(sell(3.0).ok(), Some(1));
    }

    #[test]
    fn an_older_trade_added_later_is_applied_in_order() {
        let buy = trade("2026-12-02", "buy", 5.0, 75.0);
        let late = trade("2026-12-10", "sell", 10.0, 200.0);
        let mut held = Held::owning(10.0, 100.0);
        held.update(&[&buy, &late]);
        assert_eq!(held.items(), [(2, 5.0, 75.0)]);
        assert_eq!(held.cost_of(&late), 100.0);
        // The older sale takes the oldest units, so the later one gets others.
        let early = trade("2026-12-05", "sell", 4.0, 90.0);
        held.update(&[&buy, &late, &early]);
        assert_eq!(held.items(), [(2, 1.0, 15.0)]);
        assert_eq!((held.cost_of(&early), held.cost_of(&late)), (40.0, 120.0));
        held.update(&[&buy, &late]);
        assert_eq!(held.items(), [(2, 5.0, 75.0)]);
        assert_eq!(held.cost_of(&late), 100.0);
        // Two purchases of one day keep their order.
        let again = trade("2026-12-02", "vest", 5.0, 10.0);
        let mut held = Held::owning(10.0, 100.0);
        held.update(&[&buy, &again]);
        let all = trade("2026-12-10", "sell", 14.0, 200.0);
        held.update(&[&buy, &again, &all]);
        assert_eq!(held.items(), [(2, 1.0, 15.0), (2, 5.0, 10.0)]);
        held.update(&[&buy, &again, &all, &early]);
        assert_eq!(held.cost_of(&all), 141.0);
        held.update(&[&buy, &again]);
        assert_eq!(
            held.items(),
            [(0, 10.0, 100.0), (2, 5.0, 75.0), (2, 5.0, 10.0)]
        );
        // An older purchase counts in its place too.
        let first = trade("2026-12-01", "buy", 2.0, 10.0);
        let sale = trade("2026-12-12", "sell", 5.0, 90.0);
        let mut held = Held::default();
        held.update(&[&buy, &sale]);
        assert!(held.items.is_empty());
        held.update(&[&buy, &sale, &first]);
        assert_eq!(held.items(), [(2, 2.0, 30.0)]);
        assert_eq!(held.cost_of(&sale), 55.0);
    }

    #[test]
    fn a_correction_counts_again_after_an_older_trade() {
        let buy = trade("2026-12-02", "buy", 5.0, 75.0);
        let sale = trade("2026-12-10", "sell", 5.0, 90.0);
        let mut held = Held::owning(10.0, 100.0);
        held.update(&[&buy, &sale]);
        // A split: the 5 units left are 10 now. The purchase had cost $80.
        held.correct(0, 10.0, 50.0);
        held.correct(1, 5.0, 80.0);
        let early = trade("2026-12-05", "sell", 1.0, 20.0);
        held.update(&[&buy, &sale, &early]);
        assert_eq!(held.items(), [(0, 8.0, 40.0), (2, 5.0, 80.0)]);
        // Reverted with the sale it followed. The other item keeps its correction.
        held.update(&[&buy]);
        assert_eq!(held.items(), [(0, 10.0, 100.0), (2, 5.0, 80.0)]);
    }

    #[test]
    fn a_corrected_cost_also_corrects_the_sale() {
        let sale = |day, shares| trade(day, "sell", shares, 3000.0);
        let first = sale("2026-12-10", 40.0);
        let mut held = Held::owning(100.0, 5000.0);
        held.update(&[&first]);
        assert_eq!(held.cost_of(&first), 2000.0);
        held.correct(0, 60.0, 3800.0);
        assert_eq!(held.cost_of(&first), 1200.0);
        // Lowered again, the difference goes back. A split moves no cost.
        held.correct(0, 60.0, 3500.0);
        held.correct(0, 120.0, 3500.0);
        assert_eq!(held.cost_of(&first), 1500.0);
        // Two sales share a correction by their units. An older one is
        // estimated from the cost before it.
        let mut held = Held::owning(100.0, 5000.0);
        let second = sale("2026-12-12", 20.0);
        held.update(&[&first, &second]);
        held.correct(0, 40.0, 2600.0);
        assert_eq!(
            (held.cost_of(&first), held.cost_of(&second)),
            (1600.0, 800.0)
        );
        let settled = settle(&held.log);
        assert_eq!((settled.imported, settled.corrected), (5000.0, 0.0));
        // Whatever comes later, nothing gets lost.
        let older = sale("2026-12-05", 10.0);
        held.update(&[&first, &second, &older]);
        let sold: f64 = settle(&held.log).sales.values().sum();
        assert!((sold + held.items[0].cost_basis - 5000.0).abs() < 0.01);
    }

    #[test]
    fn a_correction_without_a_sale_stands_alone() {
        // What was bought in Aura has its real cost, so a sale of it keeps it.
        let buy = trade("2026-12-02", "buy", 10.0, 100.0);
        let sale = trade("2026-12-05", "sell", 5.0, 90.0);
        let mut held = Held::default();
        held.update(&[&buy, &sale]);
        held.correct(0, 5.0, 60.0);
        assert_eq!(held.cost_of(&sale), 50.0);
        let settled = settle(&held.log);
        assert_eq!((settled.imported, settled.corrected), (0.0, 10.0));
        // An import is worth what it was corrected to.
        let mut held = Held::owning(10.0, 100.0);
        held.correct(0, 10.0, 130.0);
        let settled = settle(&held.log);
        assert_eq!((settled.imported, settled.corrected), (130.0, 0.0));
    }
}
