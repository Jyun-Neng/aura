use super::{Book, at, ledger};
use crate::db::{CashFlow, Trade};
use crate::figures::*;

/// How a month's money adds up, line by line.
#[derive(serde::Serialize)]
pub struct Summary {
    /// The saved month it is compared with.
    before: String,
    lines: Vec<Line>,
    /// Money that moved without a record, in TWD and by currency.
    unexplained: f64,
    /// Whether that is more than rounding.
    matters: bool,
    apart: Vec<Money>,
    vests: Vec<Trade>,
}

#[derive(serde::Serialize)]
struct Line {
    label: &'static str,
    value: f64, // in TWD
    details: Vec<Detail>,
    note: Option<String>,
}

#[derive(serde::Serialize)]
struct Detail {
    label: String,
    value: Money,
}

#[derive(serde::Serialize)]
struct Money {
    amount: f64,
    currency: String,
}

fn detail(label: String, amount: f64, currency: &str) -> Detail {
    let currency = currency.to_string();
    Detail {
        label,
        value: Money { amount, currency },
    }
}

/// Whether an amount is more than what rounding leaves behind.
fn seen(amount: f64) -> bool {
    amount.abs() >= 0.005
}

/// The id, name, currency and balance of an account.
type Entry<'a> = (&'a str, &'a str, &'a str, f64);

impl Book {
    /// A month as it was last saved, or `live`, as it stands now with what the
    /// other tabs don't have yet. None without an earlier month to compare with.
    pub fn summary(&self, month: &str, live: bool) -> Option<Summary> {
        let before = self
            .months
            .iter()
            .rev()
            .find(|m| m.month.as_str() < month)?;
        let saved = self.saved(month).filter(|_| !live);
        let rate = saved.map_or(self.rate, |m| m.usd_twd_rate);
        let after = saved.map_or_else(|| self.balances_now(), Balances::from);
        let months = months_between(&before.month, month);
        let now = |date: &str| months.iter().any(|m| m == month_of(date));

        let items = if live { &self.all } else { &self.sent };
        let mut flows: Vec<&CashFlow> = ledger(items);
        flows.retain(|f| now(&f.date));
        let mut trades: Vec<&Trade> = items.iter().filter_map(|x| x.trade.as_ref()).collect();
        trades.retain(|t| now(&t.date));

        let twd = |amount: f64, currency: &str| at(rate, amount, currency);
        let totals = Totals::of(flows.iter().copied(), twd);
        let gains = trades.iter().map(|t| twd(trade_gain(t), &t.currency)).sum();
        let vested = trades.iter().map(|t| twd(vest_value(t), &t.currency)).sum();
        let from = Balances::from(before);
        let (imported, corrected) = match saved {
            Some(m) => (
                [m.imported_twd, m.imported_usd],
                [m.corrected_twd, m.corrected_usd],
            ),
            None => (
                [self.next_unpaid.imported_twd, self.next_unpaid.imported_usd],
                [
                    self.next_unpaid.corrected_twd,
                    self.next_unpaid.corrected_usd,
                ],
            ),
        };
        let unpaid = Unpaid {
            imported: imported[0] + imported[1] * rate,
            corrected: corrected[0] + corrected[1] * rate,
        };
        let gap = reconcile(&from, &after, rate, totals.left, gains, vested, unpaid);

        let parts = [
            ("Income", totals.income),
            ("Fixed spending", -totals.fixed),
            ("Flexible spending", -totals.flexible),
            ("One-off spending", -totals.one_off),
        ];
        let mut lines = vec![Line {
            label: "Income minus spending",
            value: totals.left,
            details: parts
                .map(|(label, value)| detail(label.into(), value, "TWD"))
                .into(),
            note: None,
        }];
        trades.sort_by(|a, b| a.date.cmp(&b.date));
        let sales: Vec<Detail> = trades
            .iter()
            .filter(|t| trade_gain(t) != 0.0)
            .map(|t| {
                let name = Item::from((*t).clone()).row.description;
                detail(
                    format!("{} {name}", &t.date[5..]),
                    trade_gain(t),
                    &t.currency,
                )
            })
            .collect();
        if !sales.is_empty() {
            lines.push(Line {
                label: "Sales and premiums",
                value: gains,
                details: sales,
                note: None,
            });
        }
        let (details, note) = self.cash_change(month, saved.is_some(), &from, &after);
        lines.push(Line {
            label: "Cash change",
            value: gap.cash,
            details,
            note,
        });
        // What each currency put in beyond the unpaid costs and vests, none of which was his money.
        let put = |currency: &str, cost: f64, unpaid: f64| {
            let mine = trades.iter().filter(|t| t.currency == currency);
            cost - unpaid - mine.map(|t| vest_value(t)).sum::<f64>()
        };
        let put = [
            (
                "TWD",
                put(
                    "TWD",
                    after.cost_twd - from.cost_twd,
                    imported[0] + corrected[0],
                ),
            ),
            (
                "USD",
                put(
                    "USD",
                    after.cost_usd - from.cost_usd,
                    imported[1] + corrected[1],
                ),
            ),
        ];
        let (details, note) = self.invested(&trades, put);
        let vests: Vec<Trade> = trades
            .iter()
            .filter(|t| vest_value(t) != 0.0)
            .map(|t| (*t).clone())
            .collect();
        lines.push(Line {
            label: if gap.invested < 0.0 {
                "Money taken out of investments"
            } else {
                "Money put into investments"
            },
            value: gap.invested,
            details,
            note,
        });

        let apart = [
            (
                "TWD",
                after.bank_twd - from.bank_twd + after.cost_twd
                    - from.cost_twd
                    - imported[0]
                    - corrected[0],
            ),
            (
                "USD",
                after.bank_usd - from.bank_usd + after.cost_usd
                    - from.cost_usd
                    - imported[1]
                    - corrected[1],
            ),
        ]
        .map(|(currency, moved)| {
            let flows = flows.iter().filter(|f| f.currency == currency);
            let trades = trades.iter().filter(|t| t.currency == currency);
            Money {
                amount: moved
                    - flows.map(|f| signed(f)).sum::<f64>()
                    - trades.map(|t| trade_gain(t) + vest_value(t)).sum::<f64>(),
                currency: currency.to_string(),
            }
        });
        Some(Summary {
            before: before.month.clone(),
            lines,
            unexplained: gap.unexplained,
            matters: gap.matters(),
            apart: apart.into(),
            vests,
        })
    }

    /// Balances and cost as they are now, with the trades that wait.
    fn balances_now(&self) -> Balances {
        let bank = |currency: &str| {
            let mine = self.accounts.iter().filter(|a| a.currency == currency);
            mine.map(|a| a.balance).sum()
        };
        let cost = |currency: &str| {
            let mine = self.next.iter().filter(|h| h.currency == currency);
            mine.map(|h| h.cost_basis).sum()
        };
        Balances {
            bank_usd: bank("USD"),
            bank_twd: bank("TWD"),
            cost_usd: cost("USD"),
            cost_twd: cost("TWD"),
        }
    }

    /// The holdings that money went into or came out of, each with that amount.
    /// Months from before trades were recorded have only `put`, their totals.
    fn invested(&self, trades: &[&Trade], put: [(&str, f64); 2]) -> (Vec<Detail>, Option<String>) {
        let mut moved: Vec<(&str, &str, f64)> = Vec::new();
        for t in trades {
            let amount = match t.kind.as_str() {
                "buy" => t.amount,
                "sell" => -t.cost_basis.unwrap_or(0.0),
                _ => continue,
            };
            match moved
                .iter_mut()
                .find(|m| (m.0, m.1) == (&t.ticker, &t.currency))
            {
                Some(m) => m.2 += amount,
                None => moved.push((&t.ticker, &t.currency, amount)),
            }
        }
        let mut rows: Vec<Detail> = moved
            .iter()
            .filter(|m| seen(m.2))
            .map(|&(ticker, currency, amount)| {
                let holding = self
                    .next
                    .iter()
                    .find(|h| (&*h.ticker, &*h.currency) == (ticker, currency));
                let name = holding.map_or(ticker, |h| &h.name);
                detail(format!("{name}, {currency}"), amount, currency)
            })
            .collect();
        for (currency, total) in put {
            let mine = moved.iter().filter(|m| m.1 == currency);
            let rest = total - mine.map(|m| m.2).sum::<f64>();
            if seen(rest) {
                rows.push(detail(
                    format!("Without a recorded trade, {currency}"),
                    rest,
                    currency,
                ));
            }
        }
        let note = if rows.is_empty() {
            Some("Nothing was bought or sold.")
        } else if trades.iter().any(|t| t.kind == "sell") {
            Some("A sale takes out what the units had cost. Its gain is in Sales and premiums.")
        } else {
            None
        };
        (rows, note.map(String::from))
    }

    /// The accounts whose balance changed since the saved month before, each with
    /// that change. Old months saved only totals: then it is one per currency.
    fn cash_change(
        &self,
        month: &str,
        saved: bool,
        from: &Balances,
        after: &Balances,
    ) -> (Vec<Detail>, Option<String>) {
        let before = self.months.iter().rev().find(|m| m.month.as_str() < month);
        let before = before.map_or("", |m| &m.month);
        let of = |month: &str| -> Vec<Entry> {
            let mine = self.balances.iter();
            mine.filter(|b| b.kind == "account" && b.month == month)
                .map(|b| (&*b.ref_id, &*b.name, &*b.currency, b.balance))
                .collect()
        };
        let earlier = of(before);
        let later = if saved {
            of(month)
        } else {
            let mine = self.accounts.iter();
            mine.map(|a| (&*a.id, &*a.name, &*a.currency, a.balance))
                .collect()
        };
        let balance = |list: &[Entry], id: &str| list.iter().find(|x| x.0 == id).map(|x| x.3);
        let mut note = None;
        let mut changes: Vec<(String, f64, &str)> = Vec::new();
        if earlier.is_empty() || later.is_empty() {
            changes.push((
                "Taiwan dollar accounts".into(),
                after.bank_twd - from.bank_twd,
                "TWD",
            ));
            changes.push((
                "US dollar accounts".into(),
                after.bank_usd - from.bank_usd,
                "USD",
            ));
            let without = month_name(if later.is_empty() { month } else { before });
            note = Some(format!(
                "{without} was saved without the balance of each account."
            ));
        } else {
            for x in &later {
                let old = balance(&earlier, x.0).unwrap_or(0.0);
                changes.push((format!("{}, {}", x.1, x.2), x.3 - old, x.2));
            }
            for x in earlier.iter().filter(|x| balance(&later, x.0).is_none()) {
                changes.push((format!("{}, {}", x.1, x.2), -x.3, x.2));
            }
        }
        changes.retain(|c| seen(c.1));
        let rows = changes.into_iter();
        (
            rows.map(|(label, amount, c)| detail(label, amount, c))
                .collect(),
            note,
        )
    }
}
