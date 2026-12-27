use super::history::by_bill;
use super::summary::Summary;
use super::{Book, Page, at};
use crate::db::{BankAccount, CashFlow, Db, Investment, Loan, Trade, Trip};
use crate::error::Problem;
use crate::figures::*;
use axum::{Json, extract::State};
use std::collections::HashSet;

/// Month close works with every item, also those that wait for an update.
#[derive(serde::Serialize)]
pub struct Close {
    paycheck: Paycheck,
    cards: Vec<Card>,
    /// Regular items from investments that didn't come yet, dated in this
    /// month. Saved only when confirmed.
    suggested: Vec<Item>,
    trades: Vec<Item>,
    banks: Vec<Bank>,
    /// The one cash was last withdrawn from.
    cash_bank: Option<String>,
    /// Rows of the step Banks that don't say which bank they belong to.
    no_bank: Vec<Item>,
    review: Review,
    forms: ForForms,
}

#[derive(serde::Serialize)]
struct Paycheck {
    rows: Vec<Item>,
    net: f64, // in TWD
    /// The paycheck before this month's, to start from, and its day in this month.
    last_month: Option<String>,
    last: Vec<Item>,
    pay_day: Option<String>,
}

#[derive(serde::Serialize)]
struct Card {
    name: String,
    rows: Vec<Item>,
    due: Option<String>,
    back: f64,
    total: f64, // the amount on its bill
}

#[derive(serde::Serialize)]
struct Bank {
    #[serde(flatten)]
    account: BankAccount,
    /// The one row for the cash taken out.
    cash: Option<Item>,
    rows: Vec<Item>,
}

#[derive(serde::Serialize)]
struct Review {
    loans: Vec<Loan>,
    /// The day the balances are from. None until one is entered for this month.
    balances_on: Option<String>,
    /// The day the last saved month's balances were from.
    last_balances_on: Option<String>,
    /// Items since `balances_on`: the balances may be out of date.
    moved_since: usize,
    cash: f64,
    net: f64, // a holding without a price counts at cost
    summary: Option<Summary>,
    items: Vec<Item>, // newest first
    /// What usually comes, but didn't yet. Only a reminder.
    forgotten: Vec<Forgotten>,
    unpriced: Vec<Security>,
    next_month: String,
}

#[derive(serde::Serialize)]
struct Forgotten {
    text: String,
    step: u8,
}

#[derive(serde::Serialize)]
struct Security {
    ticker: String,
    name: String,
    currency: String,
}

impl Security {
    fn of(held: &Investment) -> Self {
        Security {
            ticker: held.ticker.clone(),
            name: held.name.clone(),
            currency: held.currency.clone(),
        }
    }
}

/// What the forms offer to pick from.
#[derive(serde::Serialize)]
struct ForForms {
    cards: Vec<String>,
    names: Vec<Name>,
    tags: Vec<String>,
    /// Tags with items in a closed month. They stay the trip or project they are.
    settled_tags: Vec<String>,
    trips: Vec<Trip>,
    securities: Vec<Security>,
    dividends: Vec<Dividend>,
}

/// A name used before, and how it was last filed.
#[derive(serde::Serialize)]
struct Name {
    name: String,
    category: String,
    spending_type: String,
}

/// The newest dividend of each ticker.
#[derive(serde::Serialize)]
struct Dividend {
    ticker: String,
    currency: String,
    note: Option<String>,
}

pub async fn close(State(db): State<Db>) -> Result<Json<Page<Close>>, Problem> {
    let book = Book::load(&db).await?;
    Ok(Json(book.page(book.close())))
}

fn cloned(items: impl IntoIterator<Item = impl std::ops::Deref<Target = Item>>) -> Vec<Item> {
    items.into_iter().map(|x| (*x).clone()).collect()
}

impl Book {
    pub(super) fn close(&self) -> Close {
        let month = self.closing();
        let items = self.closing_items();
        let mut newest: Vec<&Item> = items.clone();
        newest.sort_by(|a, b| b.row.date.cmp(&a.row.date));
        let suggested = self.suggested(&items);

        let known = |x: &Item| {
            let account = x.row.account_id.as_ref();
            account.is_some_and(|id| self.accounts.iter().any(|a| a.id == *id))
        };
        let banks = self.accounts.iter().map(|account| {
            let mine = |x: &&&Item| x.row.account_id.as_ref() == Some(&account.id);
            let cash = newest.iter().filter(mine);
            let cash = cash.copied().find(|x| x.row.cash_withdrawn == Some(true));
            let id = cash.map(|x| &x.row.id);
            let rows = newest.iter().filter(mine);
            Bank {
                account: account.clone(),
                rows: cloned(
                    rows.copied()
                        .filter(|x| x.is_step("banks") && Some(&x.row.id) != id),
                ),
                cash: cash.cloned(),
            }
        });
        let no_bank = newest.iter().copied();
        Close {
            paycheck: self.paycheck(&month, &newest),
            cards: self
                .cards_of(&items)
                .iter()
                .map(|c| self.card(c, &newest))
                .collect(),
            trades: cloned(items.iter().copied().filter(|x| x.trade.is_some())),
            banks: banks.collect(),
            cash_bank: self.cash_bank(),
            no_bank: cloned(no_bank.filter(|x| x.is_step("banks") && !known(x))),
            review: self.review(&month, &newest, &suggested),
            forms: self.for_forms(),
            suggested,
        }
    }

    fn cash_bank(&self) -> Option<String> {
        let taken = |x: &&Item| x.row.cash_withdrawn == Some(true) && x.row.account_id.is_some();
        let last = self.all.iter().filter(taken).max_by_key(|x| &x.row.date)?;
        last.row.account_id.clone()
    }

    fn paycheck(&self, month: &str, newest: &[&Item]) -> Paycheck {
        let is_pay = |x: &&Item| x.is_step("paycheck");
        let mut rows = cloned(newest.iter().copied().filter(is_pay));
        rows.sort_by(|a, b| {
            let kind = a.row.r#type.cmp(&b.row.r#type);
            kind.then(b.row.amount.total_cmp(&a.row.amount))
        });
        let older = |x: &&Item| x.is_step("paycheck") && x.month() < month;
        let last_month = self.all.iter().filter(older).map(|x| x.month()).max();
        let last = self.all.iter().filter(is_pay);
        let last = cloned(last.filter(|x| Some(x.month()) == last_month));
        let net = rows.iter();
        let net = net.map(|x| at(self.rate, signed(&x.row), &x.row.currency));
        Paycheck {
            net: net.sum(),
            rows,
            last_month: last_month.map(str::to_string),
            pay_day: last.first().map(|x| same_day(&x.row.date, month)),
            last,
        }
    }

    /// Every card, and any that was removed but still has some of these items.
    fn cards_of(&self, items: &[&Item]) -> Vec<String> {
        let mut cards = self.cards.clone();
        for card in items.iter().filter_map(|x| x.row.payment_source.as_ref()) {
            if !card.is_empty() && !cards.contains(card) {
                cards.push(card.clone());
            }
        }
        cards
    }

    fn card(&self, name: &str, newest: &[&Item]) -> Card {
        let mine = |x: &&Item| x.row.payment_source.as_deref() == Some(name);
        let mut rows = cloned(newest.iter().copied().filter(mine));
        rows.sort_by(by_bill);
        let of = |kind: &str| -> f64 {
            let rows = rows.iter().filter(|x| x.row.r#type == kind);
            rows.map(|x| at(self.rate, x.row.amount, &x.row.currency))
                .sum()
        };
        let (bought, back) = (of("outflow"), of("inflow"));
        Card {
            name: name.to_string(),
            due: card_due_date(&self.all, name, &self.closing()),
            back,
            total: ((bought - back) * 100.0).round() / 100.0,
            rows,
        }
    }

    fn suggested(&self, items: &[&Item]) -> Vec<Item> {
        let month = self.closing();
        let is_held = |t: &Trade| {
            let mut held = self.next.iter().filter(|h| h.shares > 0.0);
            held.any(|h| h.ticker == t.ticker)
        };
        let usual = |x: &&Item| {
            x.trade
                .as_ref()
                .is_some_and(|t| t.kind == "option_premium" || (t.kind == "dividend" && is_held(t)))
        };
        let here: HashSet<String> = items.iter().map(|x| regular_key(x)).collect();
        let mut suggested = cloned(regular_items(self.all.iter().filter(usual), &month));
        suggested.retain(|x| !here.contains(&regular_key(x)));
        for x in &mut suggested {
            x.row.date = same_day(&x.row.date, &month);
        }
        suggested
    }

    fn review(&self, month: &str, newest: &[&Item], suggested: &[Item]) -> Review {
        let last = self.months.iter().rev().find(|m| m.month.as_str() < month);
        let last_balances_on = last.map(|m| match &m.updated_at {
            Some(at) => at[..10].to_string(),
            None => month_end(&m.month),
        });
        let entered = self.accounts.iter().map(|a| &a.updated_date);
        let entered = entered.chain(self.loans.iter().map(|l| &l.updated_date));
        let balances_on = entered
            .flatten()
            .max()
            .filter(|day| self.saved(month).is_some() || Some(*day) > last_balances_on.as_ref())
            .cloned();
        let moved_since = balances_on.as_ref().map_or(0, |since| {
            let moved = |x: &&&Item| x.row.date > *since && x.row.date <= self.today;
            newest.iter().filter(moved).count()
        });

        let accounts = self.accounts.iter();
        let cash: f64 = accounts
            .map(|a| at(self.rate, a.balance, &a.currency))
            .sum();
        let loans = self.loans.iter();
        let loan: f64 = loans.map(|l| at(self.rate, l.balance, &l.currency)).sum();
        let held = || self.next.iter().filter(|h| h.shares > 0.0);
        let securities: f64 = held()
            .map(|h| {
                let price = self.prices.get(&h.ticker);
                let value = price.map_or(h.cost_basis, |p| h.shares * p);
                at(self.rate, value, &h.currency)
            })
            .sum();
        let mut unpriced: Vec<&Investment> = held()
            .filter(|h| !self.prices.contains_key(&h.ticker))
            .collect();
        let cost = |h: &Investment| at(self.rate, h.cost_basis, &h.currency);
        unpriced.sort_by(|a, b| cost(b).total_cmp(&cost(a)));
        Review {
            loans: self.loans.clone(),
            balances_on,
            last_balances_on,
            moved_since,
            cash,
            net: cash + securities - loan,
            summary: self.summary(month, true),
            items: cloned(newest.iter().copied()),
            forgotten: self.forgotten(month, suggested),
            unpriced: unpriced.iter().map(|h| Security::of(h)).collect(),
            next_month: next_month(month),
        }
    }

    /// What came in each of the last three months, but not yet in this one.
    /// It may really not have come.
    fn forgotten(&self, month: &str, suggested: &[Item]) -> Vec<Forgotten> {
        let missed = |is_one: &dyn Fn(&CashFlow) -> bool| {
            let rows = self.all.iter().filter(|x| x.trade.is_none());
            let rows = rows.map(|x| &x.row).filter(|row| is_one(row));
            stopped(rows.map(|row| row.date.as_str()), month)
        };
        let every = "in each of the last three months";
        let name = month_name(month);
        let mut list = Vec::new();
        if missed(&|row| row.step.as_deref() == Some("paycheck")) {
            list.push(Forgotten {
                text: format!("No paycheck in {name}. There was one {every}."),
                step: 1,
            });
        }
        for card in &self.cards {
            if missed(&|row| row.payment_source.as_ref() == Some(card)) {
                list.push(Forgotten {
                    text: format!("No purchases for {card} in {name}. It had some {every}."),
                    step: 2,
                });
            }
        }
        list.extend(suggested.iter().map(|x| Forgotten {
            text: format!("{} isn't added. It usually comes.", x.row.description),
            step: 3,
        }));
        for a in &self.accounts {
            if missed(&|row| row.account_id.as_ref() == Some(&a.id)) {
                let bank = format!("{} {}", a.name, a.currency);
                list.push(Forgotten {
                    text: format!("Nothing in or out of {bank} in {name}. It had some {every}."),
                    step: 4,
                });
            }
        }
        list
    }

    fn for_forms(&self) -> ForForms {
        let rows = || self.all.iter().filter(|x| x.trade.is_none());
        // Newest first, so the first of each name is its last use.
        let mut names: Vec<Name> = Vec::new();
        let mut seen = HashSet::new();
        for x in rows() {
            if seen.insert(x.row.description.to_lowercase()) {
                names.push(Name {
                    name: x.row.description.clone(),
                    category: x.row.category.clone(),
                    spending_type: type_of(&x.row).to_string(),
                });
            }
        }
        names.sort_by(|a, b| a.name.cmp(&b.name));
        let (mut tags, mut settled_tags): (Vec<String>, Vec<String>) = (vec![], vec![]);
        for x in rows() {
            let Some(tag) = &x.row.tag else { continue };
            if !tags.contains(tag) {
                tags.push(tag.clone());
            }
            if !self.is_open(x.month()) && !settled_tags.contains(tag) {
                settled_tags.push(tag.clone());
            }
        }
        let mut dividends: Vec<Dividend> = Vec::new();
        for t in self.all.iter().filter_map(|x| x.trade.as_ref()) {
            if t.kind == "dividend" && !dividends.iter().any(|d| d.ticker == t.ticker) {
                dividends.push(Dividend {
                    ticker: t.ticker.clone(),
                    currency: t.currency.clone(),
                    note: t.note.clone(),
                });
            }
        }
        ForForms {
            cards: self.cards.clone(),
            names,
            tags,
            settled_tags,
            trips: self.trips.clone(),
            securities: self.next.iter().map(Security::of).collect(),
            dividends,
        }
    }
}
