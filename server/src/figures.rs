//! What the pages are worked out with: plain functions over items and months.

use crate::db::{CashFlow, HistoricalAsset, Trade};
use chrono::{Datelike, Months, NaiveDate};
use std::collections::HashSet;

/// Smaller unexplained amounts are treated as rounding.
const UNEXPLAINED_LIMIT: f64 = 1000.0;
/// How dividends and fund payouts, kept in `trades`, are shown among other rows.
pub const DIVIDENDS: &str = "Dividends";
const INTEREST: &str = "Interest Income";

/// A ledger row, or a trade shown as one.
#[derive(serde::Serialize, Clone, Debug)]
pub struct Item {
    #[serde(flatten)]
    pub row: CashFlow,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trade: Option<Trade>,
}

impl From<CashFlow> for Item {
    fn from(row: CashFlow) -> Self {
        Item { row, trade: None }
    }
}

/// A dividend is income like any other.
impl From<Trade> for Item {
    fn from(trade: Trade) -> Self {
        let dividend = trade.kind == "dividend";
        let what = match trade.kind.as_str() {
            "buy" => "bought",
            "sell" => "sold",
            "vest" => "vested",
            "option_premium" => "option premium",
            _ => "dividend",
        };
        let name = trade.note.clone().filter(|n| dividend && !n.is_empty());
        let row = CashFlow {
            id: trade.id.clone(),
            date: trade.date.clone(),
            description: name.unwrap_or_else(|| format!("{}, {what}", trade.ticker)),
            category: if dividend { DIVIDENDS } else { "Investments" }.into(),
            amount: trade.amount,
            currency: trade.currency.clone(),
            r#type: if trade.kind == "buy" {
                "outflow"
            } else {
                "inflow"
            }
            .into(),
            step: None,
            spending_type: None,
            tag: None,
            payment_source: None,
            purchase_date: None,
            account_id: None,
            cash_withdrawn: None,
        };
        Item {
            row,
            trade: Some(trade),
        }
    }
}

impl Item {
    pub fn month(&self) -> &str {
        month_of(&self.row.date)
    }
    pub fn is_dividend(&self) -> bool {
        self.trade.as_ref().is_some_and(|t| t.kind == "dividend")
    }
    pub fn is_step(&self, step: &str) -> bool {
        self.trade.is_none() && self.row.step.as_deref() == Some(step)
    }
}

pub fn month_of(date: &str) -> &str {
    date.get(..7).unwrap_or(date)
}

pub fn year_of(date: &str) -> &str {
    date.get(..4).unwrap_or(date)
}

/// Money in less money out, in the row's own currency.
pub fn signed(row: &CashFlow) -> f64 {
    if row.r#type == "inflow" {
        row.amount
    } else {
        -row.amount
    }
}

pub fn is_passive(row: &CashFlow) -> bool {
    row.r#type == "inflow" && [INTEREST, DIVIDENDS].contains(&row.category.as_str())
}

/// A row without a type counts as flexible until it gets one.
pub fn type_of(row: &CashFlow) -> &str {
    row.spending_type.as_deref().unwrap_or("flexible")
}

/// Where Spending counts a row: flexible spending on a trip is travel. One-offs
/// stay one-offs, even on a trip.
pub fn counted_category<'a>(row: &'a CashFlow, trips: &HashSet<&str>) -> &'a str {
    match &row.tag {
        Some(tag) if type_of(row) == "flexible" && trips.contains(tag.as_str()) => "Travel",
        _ => &row.category,
    }
}

/// What a month brought and took, in TWD.
#[derive(serde::Serialize, Default, Clone, Copy, Debug)]
pub struct Totals {
    pub income: f64,
    pub fixed: f64,
    pub flexible: f64,
    pub one_off: f64,
    pub left: f64,
}

impl Totals {
    /// `twd` turns an amount and its currency into TWD.
    pub fn of<'a>(
        rows: impl Iterator<Item = &'a CashFlow>,
        twd: impl Fn(f64, &str) -> f64,
    ) -> Self {
        let mut totals = Totals::default();
        for row in rows {
            let amount = twd(row.amount, &row.currency);
            if row.r#type == "inflow" {
                totals.income += amount;
                totals.left += amount;
                continue;
            }
            totals.left -= amount;
            match type_of(row) {
                "fixed" => totals.fixed += amount,
                "one_off" => totals.one_off += amount,
                _ => totals.flexible += amount,
            }
        }
        totals
    }

    pub fn spent(&self) -> f64 {
        self.fixed + self.flexible + self.one_off
    }
}

impl std::iter::Sum for Totals {
    fn sum<I: Iterator<Item = Totals>>(all: I) -> Totals {
        all.fold(Totals::default(), |a, b| Totals {
            income: a.income + b.income,
            fixed: a.fixed + b.fixed,
            flexible: a.flexible + b.flexible,
            one_off: a.one_off + b.one_off,
            left: a.left + b.left,
        })
    }
}

/// What a sale or a premium adds to cash plus cost of holdings. A vest is pay
/// in stock, not a gain, and a dividend is counted as income.
pub fn trade_gain(trade: &Trade) -> f64 {
    match trade.kind.as_str() {
        "sell" => trade.amount - trade.cost_basis.unwrap_or(0.0),
        "option_premium" => trade.amount,
        _ => 0.0,
    }
}

/// Stock from work, at its value that day. It raises the cost of holdings, but
/// no cash moved.
pub fn vest_value(trade: &Trade) -> f64 {
    if trade.kind == "vest" {
        trade.amount
    } else {
        0.0
    }
}

/// Cash and cost of holdings, per currency.
#[derive(Clone, Copy, Debug)]
pub struct Balances {
    pub bank_usd: f64,
    pub bank_twd: f64,
    pub cost_usd: f64,
    pub cost_twd: f64,
}

impl From<&HistoricalAsset> for Balances {
    fn from(m: &HistoricalAsset) -> Self {
        Balances {
            bank_usd: m.bank_usd,
            bank_twd: m.bank_twd,
            cost_usd: m.cost_basis_usd,
            cost_twd: m.cost_basis_twd,
        }
    }
}

/// Cost that came or went without any money moving, in TWD.
#[derive(Clone, Copy, Default, Debug)]
pub struct Unpaid {
    pub imported: f64,
    pub corrected: f64,
}

/// How the money between two months adds up, in TWD at one exchange rate.
#[derive(Clone, Copy, Debug)]
pub struct Reconciled {
    pub cash: f64,
    /// What he put in himself: vested and imported stock came without his money.
    pub invested: f64,
    /// Money that moved without a ledger row or a trade.
    pub unexplained: f64,
}

impl Reconciled {
    pub fn matters(&self) -> bool {
        self.unexplained.abs() >= UNEXPLAINED_LIMIT
    }
}

pub fn reconcile(
    before: &Balances,
    after: &Balances,
    rate: f64,
    left: f64,
    trades: f64,
    vested: f64,
    unpaid: Unpaid,
) -> Reconciled {
    let cash = (after.bank_usd - before.bank_usd) * rate + after.bank_twd - before.bank_twd;
    let invested = (after.cost_usd - before.cost_usd) * rate + after.cost_twd
        - before.cost_twd
        - vested
        - unpaid.imported
        - unpaid.corrected;
    Reconciled {
        cash,
        invested,
        unexplained: cash + invested - left - trades,
    }
}

/// A saved month, in TWD.
#[derive(serde::Serialize, Clone, Debug)]
pub struct MonthPoint {
    pub month: String,
    pub rate: f64,
    pub cash: f64,
    pub securities: f64,
    pub loan: f64,
    pub net: f64,
    /// Cash and cost of holdings, less the loan.
    pub put: f64,
    /// Cost of the shares imported that month. They were his before, so no change in net worth
    /// counts it.
    #[serde(skip)]
    pub imported: f64,
}

impl MonthPoint {
    pub fn new(m: &HistoricalAsset, loan: f64) -> Self {
        let rate = m.usd_twd_rate;
        let cash = m.bank_usd * rate + m.bank_twd;
        let securities = m.market_value_usd * rate + m.market_value_twd;
        let cost = m.cost_basis_usd * rate + m.cost_basis_twd;
        MonthPoint {
            month: m.month.clone(),
            rate,
            cash,
            securities,
            loan,
            net: cash + securities - loan,
            put: cash + cost - loan,
            imported: m.imported_usd * rate + m.imported_twd,
        }
    }

    /// How much net worth changed since the last saved month, `before`.
    pub fn change(&self, before: &MonthPoint) -> f64 {
        self.net - before.net - self.imported
    }
}

#[derive(serde::Serialize, Clone, Debug)]
pub struct BridgeRow {
    pub label: &'static str,
    pub value: f64,
    pub kind: &'static str, // 'part', 'unexplained' or 'total'
}

/// Why net worth changed between two saved months, one after the other.
pub fn bridge(
    (a, from): (&HistoricalAsset, &MonthPoint),
    (b, to): (&HistoricalAsset, &MonthPoint),
    left: f64,
    trades: f64,
    vested: f64,
) -> Vec<BridgeRow> {
    let rate = b.usd_twd_rate;
    let gain = (b.market_value_usd - b.cost_basis_usd - (a.market_value_usd - a.cost_basis_usd))
        * rate
        + (b.market_value_twd - b.cost_basis_twd - (a.market_value_twd - a.cost_basis_twd));
    let at = |usd: f64, twd: f64| usd * rate + twd;
    let dollar = (rate - a.usd_twd_rate) * (a.bank_usd + a.market_value_usd);
    let unpaid = Unpaid {
        imported: to.imported,
        corrected: at(b.corrected_usd, b.corrected_twd),
    };
    let gap = reconcile(&a.into(), &b.into(), rate, left, trades, vested, unpaid);
    [
        ("Income minus spending", left, "part"),
        ("Loan repaid", from.loan - to.loan, "part"),
        // A corrected cost is no gain or loss of this month.
        ("Unrealized gains", gain + unpaid.corrected, "part"),
        ("Stock vested", vested, "part"),
        ("Sales and premiums", trades, "part"),
        ("US dollar", dollar, "part"),
        ("Unexplained", gap.unexplained, "unexplained"),
        ("Total change", to.change(from), "total"),
    ]
    .map(|(label, value, kind)| BridgeRow { label, value, kind })
    .to_vec()
}

/// Several months' bridges added together, row by row, as they are shown: these
/// rows only when something happened.
pub fn add_bridges<'a>(bridges: impl Iterator<Item = &'a Vec<BridgeRow>>) -> Vec<BridgeRow> {
    let mut sum: Vec<BridgeRow> = Vec::new();
    for bridge in bridges {
        if sum.is_empty() {
            sum = bridge.clone();
            continue;
        }
        for (row, more) in sum.iter_mut().zip(bridge) {
            row.value += more.value;
        }
    }
    let optional = ["Stock vested", "Sales and premiums"];
    sum.retain(|r| r.value != 0.0 || !optional.contains(&r.label));
    sum
}

fn plain(name: &str) -> String {
    name.trim().to_lowercase()
}

/// What makes an item the same one every month.
pub fn regular_key(item: &Item) -> String {
    match &item.trade {
        Some(t) => format!("{}|{}|{}", t.kind, t.ticker, t.currency),
        None => format!(
            "{}|{}|{}",
            item.row.r#type,
            plain(&item.row.description),
            item.row.currency
        ),
    }
}

/// The newest of each item that came in at least two of the three months before.
pub fn regular_items<'a>(items: impl Iterator<Item = &'a Item>, month: &str) -> Vec<&'a Item> {
    let months = months_before(month, 3);
    let mut found: Vec<(String, HashSet<&str>, &Item)> = Vec::new();
    for item in items.filter(|i| months.iter().any(|m| m == i.month())) {
        let key = regular_key(item);
        match found.iter_mut().find(|(k, ..)| *k == key) {
            Some((_, seen, newest)) => {
                seen.insert(item.month());
                if item.row.date > newest.row.date {
                    *newest = item;
                }
            }
            None => found.push((key, HashSet::from([item.month()]), item)),
        }
    }
    let mut regular: Vec<&Item> = found
        .into_iter()
        .filter(|(_, seen, _)| seen.len() >= 2)
        .map(|(.., newest)| newest)
        .collect();
    regular.sort_by(|a, b| a.row.date.get(8..).cmp(&b.row.date.get(8..)));
    regular
}

/// Whether something came in each of the three months before, but not in `month`.
pub fn stopped<'a>(dates: impl Iterator<Item = &'a str>, month: &str) -> bool {
    let came: HashSet<&str> = dates.map(month_of).collect();
    !came.contains(month)
        && months_before(month, 3)
            .iter()
            .all(|m| came.contains(m.as_str()))
}

/// When a card's bill is due in `month`: the date its rows there already have,
/// or the day its last bill was due. None for a card that was never used.
pub fn card_due_date(rows: &[Item], card: &str, month: &str) -> Option<String> {
    let last = rows
        .iter()
        .filter(|i| i.row.payment_source.as_deref() == Some(card) && i.month() <= month)
        .map(|i| i.row.date.as_str())
        .max()?;
    Some(same_day(last, month))
}

// Months are text such as "2026-12" everywhere. They all come from checked dates.

fn first_day(month: &str) -> NaiveDate {
    NaiveDate::parse_from_str(&format!("{month}-01"), "%Y-%m-%d").unwrap_or_default()
}

pub fn next_month(month: &str) -> String {
    let next = first_day(month) + Months::new(1);
    next.format("%Y-%m").to_string()
}

pub fn month_end(month: &str) -> String {
    let next = first_day(month) + Months::new(1);
    let last = next.pred_opt().unwrap_or(next);
    last.to_string()
}

/// The month `count` months before another.
pub fn month_before(month: &str, count: u32) -> String {
    let then = first_day(month) - Months::new(count);
    then.format("%Y-%m").to_string()
}

/// The `count` months before `month`, newest first.
pub fn months_before(month: &str, count: u32) -> Vec<String> {
    (1..=count).map(|n| month_before(month, n)).collect()
}

/// Every month after one, up to and with another. Usually one: more if a month
/// in between was never saved.
pub fn months_between(after: &str, until: &str) -> Vec<String> {
    let next = |m: &String| Some(next_month(m));
    std::iter::successors(Some(next_month(after)), next)
        .take_while(|m| m.as_str() <= until)
        .collect()
}

/// The same day in another month, or its last day if it is shorter.
pub fn same_day(date: &str, month: &str) -> String {
    let day = format!("{month}-{}", date.get(8..10).unwrap_or("01"));
    day.min(month_end(month))
}

/// "December".
pub fn month_name(month: &str) -> String {
    first_day(month).format("%B").to_string()
}

/// "2026-12-12T09:30:00" as "12 December".
pub fn day_name(date: &str) -> String {
    let day = date.get(..10).unwrap_or(date);
    let day = NaiveDate::parse_from_str(day, "%Y-%m-%d").unwrap_or_default();
    format!("{} {}", day.day(), day.format("%B"))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A row or a trade, from only the fields that matter to a test.
    pub fn row(over: serde_json::Value) -> CashFlow {
        let mut row = serde_json::json!({
            "id": "r", "date": "2026-02-10", "description": "Lunch", "category": "Food & Dining",
            "amount": 100.0, "currency": "TWD", "type": "outflow", "spending_type": "flexible"
        });
        let fields = row.as_object_mut().unwrap();
        fields.extend(over.as_object().unwrap().clone());
        serde_json::from_value(row).unwrap()
    }
    fn paid(over: serde_json::Value) -> Trade {
        let mut trade = serde_json::json!({
            "id": "t", "date": "2026-02-15", "kind": "dividend", "ticker": "A", "amount": 9.0,
            "currency": "USD", "note": "A Dividend"
        });
        let fields = trade.as_object_mut().unwrap();
        fields.extend(over.as_object().unwrap().clone());
        serde_json::from_value(trade).unwrap()
    }
    use serde_json::json;

    fn saved(month: &str) -> HistoricalAsset {
        HistoricalAsset {
            month: month.into(),
            bank_usd: 100.0,
            bank_twd: 1000.0,
            market_value_usd: 50.0,
            market_value_twd: 500.0,
            cost_basis_usd: 40.0,
            cost_basis_twd: 400.0,
            usd_twd_rate: 30.0,
            updated_at: None,
            closed_at: None,
            imported_usd: 0.0,
            imported_twd: 0.0,
            corrected_usd: 0.0,
            corrected_twd: 0.0,
        }
    }

    #[test]
    fn a_month_is_split_by_spending_type() {
        let rows = [
            row(
                json!({"type": "inflow", "category": "Salary", "amount": 1000.0, "spending_type": null}),
            ),
            row(json!({"amount": 10.0, "currency": "USD"})),
            row(json!({"amount": 50.0, "spending_type": null})),
            row(json!({"amount": 200.0, "spending_type": "fixed"})),
        ];
        let twd = |amount, currency: &str| {
            if currency == "USD" {
                amount * 31.0
            } else {
                amount
            }
        };
        let t = Totals::of(rows.iter(), twd);
        // The row without a type counts as flexible.
        assert_eq!(
            (t.income, t.flexible, t.fixed, t.left),
            (1000.0, 360.0, 200.0, 440.0)
        );
        assert_eq!(t.spent(), 560.0);
    }

    #[test]
    fn the_whole_change_in_net_worth_is_explained() {
        let a = saved("2026-01");
        let b = HistoricalAsset {
            bank_usd: 120.0,
            bank_twd: 1300.0,
            market_value_usd: 70.0,
            cost_basis_usd: 45.0,
            usd_twd_rate: 32.0,
            imported_usd: 3.0,
            corrected_twd: -7.0,
            ..saved("2026-02")
        };
        let (from, to) = (MonthPoint::new(&a, 100.0), MonthPoint::new(&b, 90.0));
        let rows = bridge((&a, &from), (&b, &to), 250.0, 40.0, 15.0);
        let (total, parts) = rows.split_last().unwrap();
        let sum: f64 = parts.iter().map(|r| r.value).sum();
        assert!((sum - total.value).abs() < 1e-6);
        assert_eq!((parts[1].label, parts[1].value), ("Loan repaid", 10.0));
        // Two months together, without the rows where nothing happened.
        let quiet = bridge((&a, &from), (&b, &to), 250.0, 0.0, 0.0);
        let both = add_bridges([&quiet, &quiet].into_iter());
        assert_eq!((both.len(), both[0].value), (6, 500.0));
    }

    #[test]
    fn a_trade_counts_only_beyond_its_cost() {
        let trade = |kind: &str| paid(json!({"kind": kind, "amount": 100.0, "cost_basis": 60.0}));
        let gains =
            ["sell", "option_premium", "buy", "vest", "dividend"].map(|k| trade_gain(&trade(k)));
        assert_eq!(gains, [40.0, 100.0, 0.0, 0.0, 0.0]);
        assert_eq!(
            (vest_value(&trade("vest")), vest_value(&trade("sell"))),
            (100.0, 0.0)
        );
        let item = Item::from(paid(json!({"note": ""})));
        assert_eq!(item.row.description, "A, dividend");
        assert!(is_passive(&item.row));
    }

    #[test]
    fn vested_stock_is_not_money_put_in() {
        let before = Balances {
            bank_usd: 100.0,
            bank_twd: 0.0,
            cost_usd: 50.0,
            cost_twd: 0.0,
        };
        let bought = Balances {
            bank_usd: 80.0,
            cost_usd: 70.0,
            ..before
        };
        let vested = Balances {
            cost_usd: 91.0,
            ..bought
        };
        let plain = reconcile(&before, &bought, 30.0, 0.0, 0.0, 0.0, Unpaid::default());
        let with = reconcile(
            &before,
            &vested,
            30.0,
            0.0,
            0.0,
            21.0 * 30.0,
            Unpaid::default(),
        );
        let unpaid = Unpaid {
            imported: 20.0 * 30.0,
            corrected: 30.0,
        };
        let imported = reconcile(&before, &vested, 30.0, 0.0, 0.0, 0.0, unpaid);
        assert_eq!((plain.invested, plain.unexplained), (600.0, 0.0));
        assert_eq!((with.invested, with.unexplained), (600.0, 0.0));
        assert_eq!((imported.invested, imported.unexplained), (600.0, 0.0));
    }

    #[test]
    fn regular_items_came_in_two_of_the_last_three_months() {
        let rows = [
            json!({"date": "2026-10-31", "description": "Rent", "amount": 90.0}),
            json!({"date": "2026-11-30", "description": "rent ", "amount": 95.0}),
            json!({"date": "2026-11-02", "description": "Once"}),
            json!({"date": "2026-08-05", "description": "Gym"}),
            json!({"date": "2026-11-05", "description": "Gym"}),
        ];
        let mut items: Vec<Item> = rows.map(|r| row(r).into()).into();
        items.push(paid(json!({"date": "2026-09-15"})).into());
        items.push(paid(json!({"date": "2026-11-16", "note": "Renamed", "amount": 11.0})).into());
        let found = regular_items(items.iter(), "2026-12");
        let found: Vec<_> = found
            .iter()
            .map(|x| (x.row.description.as_str(), x.row.amount))
            .collect();
        assert_eq!(found, [("Renamed", 11.0), ("rent ", 95.0)]);
    }

    #[test]
    fn months() {
        assert_eq!(
            months_before("2027-02", 3),
            ["2027-01", "2026-12", "2026-11"]
        );
        assert_eq!(months_between("2026-11", "2027-01"), ["2026-12", "2027-01"]);
        assert_eq!(same_day("2026-10-31", "2027-02"), "2027-02-28");
        assert_eq!(month_end("2026-12"), "2026-12-31");
        assert_eq!(day_name("2026-12-02T08:00:00"), "2 December");
    }

    #[test]
    fn a_card_is_due_on_the_day_of_its_last_bill() {
        let bill =
            |date: &str, card: &str| Item::from(row(json!({"date": date, "payment_source": card})));
        let rows = [
            bill("2027-01-31", "Visa"),
            bill("2026-12-11", "Other"),
            bill("2027-02-20", ""),
        ];
        let due = |card, month| card_due_date(&rows, card, month);
        assert_eq!(due("Visa", "2027-01").unwrap(), "2027-01-31");
        assert_eq!(due("Visa", "2027-02").unwrap(), "2027-02-28");
        assert_eq!(due("Other", "2027-02").unwrap(), "2027-02-11");
        assert_eq!(
            (due("Visa", "2026-12"), due("Unused", "2027-02")),
            (None, None)
        );
    }

    #[test]
    fn flexible_spending_on_a_trip_is_travel() {
        let trips = HashSet::from(["Osaka"]);
        let on = |over| counted_category(&row(over), &trips).to_string();
        assert_eq!(on(json!({"tag": "Osaka"})), "Travel");
        assert_eq!(on(json!({"tag": "House"})), "Food & Dining");
        assert_eq!(
            on(json!({"tag": "Osaka", "spending_type": "one_off"})),
            "Food & Dining"
        );
    }
}
