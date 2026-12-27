// What the server works out for each tab: see server/src/pages/.
import { BankAccount, CashFlow, Currency, HoldingItem, Loan, Trade, Trip } from './finance.service';

/** A ledger row, or a trade shown as one. */
export interface Item extends CashFlow {
  trade?: Trade;
}

/** A page, with what the whole window needs to know. */
export interface Page<T> {
  now: Now;
  page: T;
}

export interface Now {
  today: string;
  closing: string; // the month Month close is on
  closing_day: string; // today, or the nearest day of that month
  closing_end: string;
  closing_over: boolean; // whether it can be closed
  rate: number; // live, or the last saved one
  live_rate: number | null;
  latest_closed: string | null; // every month after it is open
  latest_month: string | null;
  updated: { month: string; on: string } | null; // the open month's last update
  waiting: number; // items added, changed or deleted since then
  waiting_trades: boolean;
  up_to_date: boolean; // nothing changed since the last update, balances neither
}

export interface BridgeRow {
  label: string;
  value: number;
  kind: 'part' | 'unexplained' | 'total';
}

export interface OverviewMonth {
  month: string;
  cash: number;
  securities: number;
  loan: number;
  net: number;
  put: number; // cash and cost of holdings, less the loan
  gain: number;
  change: number | null;
  change_since_first: number | null;
  bridge: BridgeRow[];
  parts: { name: string; value: number; share: number | null; gain: number | null }[];
}

/** How far back the growth chart goes. */
export type Range = 'ytd' | '1y' | '3y';

export interface Overview {
  months: OverviewMonth[]; // oldest first; the growth starts from the first
  has_1y: boolean; // whether a longer range has more to show
  has_3y: boolean;
  years: OverviewYear[]; // every year with a month shown
}

export interface OverviewYear {
  year: string;
  bridge: BridgeRow[];
  passive: {
    total: number;
    sources: { name: string; value: number }[];
    year_before: number;
  };
}

export interface Totals {
  income: number;
  fixed: number;
  flexible: number;
  one_off: number;
  left: number;
}

/** Largest first. */
export interface Ranked {
  total: number;
  items: { name: string; value: number }[];
}

export interface Category {
  name: string;
  total: number;
  values: number[]; // one for each month
}

/** Everything is about one year. */
export interface Spending {
  year: string;
  years: string[]; // to pick from, oldest first
  totals: Totals;
  months: (Totals & { month: string; spent: number })[];
  flexible: { months: string[]; total: number; lines: Category[]; rest: Category[] };
  tags: (Ranked & {
    tag: string;
    is_trip: boolean;
    rows: number;
    first: string;
    last: string;
    all_years: number | null; // when it has rows in another year too
  })[];
  one_offs: Ranked;
}

export interface Holding {
  ticker: string;
  name: string;
  currency: Currency;
  shares: number;
  cost_basis: number;
  price: number | null; // null when none was found
  value: number | null;
  gain: number | null;
  paid: number;
  items: (HoldingItem & {
    imported: boolean; // in the open month, so it can still be removed
    value: number | null;
    gain: number | null;
  })[];
}

/** Every amount is in the section's currency. */
export interface Section {
  currency: Currency;
  cost: number;
  market: number;
  gain: number | null;
  percent: number;
  paid: number;
  unpriced: string[];
  holdings: Holding[];
}

export interface Investments {
  paid_year: string;
  sections: Section[];
  year: string;
  earned: { label: string; usd: number | null; twd: number | null }[];
  vests: Trade[];
}

interface Money {
  amount: number;
  currency: Currency;
}

/** How a month's money adds up, line by line. */
export interface Summary {
  before: string;
  lines: {
    label: string;
    value: number;
    details: { label: string; value: Money }[];
    note: string | null;
  }[];
  unexplained: number;
  matters: boolean; // more than rounding
  apart: Money[];
  vests: Trade[];
}

/** A month in the list of History, newest first. */
export interface HistoryMonth {
  month: string;
  net: number;
  change: number | null;
  left: number;
}

export interface OpenedMonth {
  summary: Summary | null;
  rate: number;
  had: { name: string; value: number; parts: { name: string; value: number }[] }[];
  only_totals: boolean;
  happened: { name: string; total: number; rows: Item[] }[];
}

export interface Found {
  count: number;
  rows: Item[]; // the newest ones
}

export interface Card {
  name: string;
  rows: Item[];
  due: string | null;
  back: number;
  total: number;
}

export interface Bank extends BankAccount {
  cash: Item | null; // the one row for the cash taken out
  rows: Item[];
}

export interface Security {
  ticker: string;
  name: string;
  currency: Currency;
}

/** Month close, also with what waits for an update. */
export interface Close {
  paycheck: {
    rows: Item[];
    net: number;
    last_month: string | null;
    last: Item[];
    pay_day: string | null;
  };
  cards: Card[];
  suggested: Item[];
  trades: Item[];
  banks: Bank[];
  cash_bank: string | null; // where cash was last withdrawn
  no_bank: Item[];
  review: {
    loans: Loan[];
    balances_on: string | null;
    last_balances_on: string | null;
    moved_since: number;
    cash: number;
    net: number;
    summary: Summary | null;
    items: Item[];
    forgotten: { text: string; step: number }[];
    unpriced: Security[];
    next_month: string;
  };
  forms: {
    cards: string[];
    names: { name: string; category: string; spending_type: CashFlow['spending_type'] }[];
    tags: string[];
    settled_tags: string[];
    trips: Trip[];
    securities: Security[];
    dividends: { ticker: string; currency: Currency; note: string | null }[];
  };
}
