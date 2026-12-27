import { Injectable, inject } from '@angular/core';
import { HttpClient } from '@angular/common/http';
import { Observable } from 'rxjs';
import { Page } from './pages';

export interface BankAccount {
  id?: string;
  name: string;
  currency: Currency;
  balance: number;
  updated_date?: string | null; // when the balance was last confirmed
}

/** One purchase or vest that is still held, or what is left of it. */
export interface HoldingItem {
  id?: string; // empty in older saved months
  date: string | null; // null if owned before Aura
  shares: number;
  cost_basis: number;
}

export type Currency = 'USD' | 'TWD';
export type SpendingType = 'fixed' | 'flexible' | 'one_off';

/** The step of Month close a ledger row belongs to. */
export type Step = 'paycheck' | 'cards' | 'banks';

export interface CashFlow {
  id?: string;
  date: string;
  description: string;
  category: string;
  amount: number;
  currency: Currency;
  type: 'inflow' | 'outflow';
  step?: Step;
  spending_type?: SpendingType | null;
  tag?: string | null;
  payment_source?: string | null;
  purchase_date?: string | null;
  account_id?: string | null; // its bank account, for a row of the step 'banks'
  cash_withdrawn?: boolean; // the row of its account's "Cash withdrawn" field
}

export interface Loan {
  id?: string;
  name: string;
  currency: Currency;
  balance: number;
  updated_date?: string | null; // when the balance was last confirmed
}

export type TradeKind = 'buy' | 'sell' | 'vest' | 'option_premium' | 'dividend';

/** Shares owned before Aura, with only their total cost. */
export interface Import {
  ticker: string;
  currency: Currency;
  shares: number;
  cost_basis: number;
  // Sent only for the first of a ticker
  name?: string;
  type?: string;
}

export interface Trade {
  id?: string;
  date: string;
  kind: TradeKind;
  ticker: string;
  shares: number;
  amount: number;
  cost_basis?: number | null; // sales only: what the sold units had cost, worked out by the server
  currency: Currency;
  note?: string | null; // for a dividend, its name
  // Sent only for the first trade of a ticker
  name?: string;
  holding_type?: 'stock' | 'etf' | 'fund';
}

/** A tag that is a trip. Every other tag is a project. */
export interface Trip {
  tag: string;
  start_date?: string | null;
  end_date?: string | null;
}

export interface SnapshotRequest {
  month: string;
  close: boolean; // also closes the month, from its last day on
  prices?: Record<string, number>;
  usd_twd_rate?: number;
}

export interface FxRate {
  pair: string;
  rate: number;
}

export interface TickerPrice {
  ticker: string;
  price: number;
  currency: string;
}

export interface ValuationData {
  rates: FxRate[];
  prices: TickerPrice[];
}

@Injectable({
  providedIn: 'root',
})
export class FinanceService {
  private http = inject(HttpClient);
  private apiUrl = '/api';

  /** What a tab shows. The address is its name, such as "spending?month=2026-12". */
  getPage<T>(address: string): Observable<Page<T>> {
    return this.http.get<Page<T>>(`${this.apiUrl}/pages/${address}`);
  }

  // Bank accounts
  createBankAccount(account: BankAccount): Observable<BankAccount> {
    return this.http.post<BankAccount>(`${this.apiUrl}/bank-accounts`, account);
  }

  updateBankAccount(id: string, account: BankAccount): Observable<void> {
    return this.http.put<void>(`${this.apiUrl}/bank-accounts/${id}`, account);
  }

  deleteBankAccount(id: string): Observable<void> {
    return this.http.delete<void>(`${this.apiUrl}/bank-accounts/${id}`);
  }

  // Cards
  createCard(name: string): Observable<void> {
    return this.http.post<void>(`${this.apiUrl}/cards`, { name });
  }

  /** Its items keep its name. */
  deleteCard(name: string): Observable<void> {
    return this.http.delete<void>(`${this.apiUrl}/cards/${encodeURIComponent(name)}`);
  }

  /** Corrects one purchase or vest that is held. */
  correctItem(id: string, item: { shares: number; cost_basis: number }): Observable<void> {
    return this.http.put<void>(`${this.apiUrl}/investments/items/${id}`, item);
  }

  /** Adds shares owned before Aura. */
  importShares(shares: Import): Observable<void> {
    return this.http.post<void>(`${this.apiUrl}/investments`, shares);
  }

  /** Takes them out again, until their month is closed. */
  removeImport(id: string): Observable<void> {
    return this.http.delete<void>(`${this.apiUrl}/investments/items/${id}`);
  }

  // Ledger rows
  createCashFlow(flow: CashFlow): Observable<CashFlow> {
    return this.http.post<CashFlow>(`${this.apiUrl}/cash-flow`, flow);
  }

  updateCashFlow(id: string, flow: CashFlow): Observable<void> {
    return this.http.put<void>(`${this.apiUrl}/cash-flow/${id}`, flow);
  }

  deleteCashFlow(id: string): Observable<void> {
    return this.http.delete<void>(`${this.apiUrl}/cash-flow/${id}`);
  }

  /** Fetches live prices. The pages use them from then on. */
  getValuation(): Observable<ValuationData> {
    return this.http.get<ValuationData>(`${this.apiUrl}/valuation`);
  }

  // Updates a month. Fails with 422 and what's missing when a price or the
  // exchange rate isn't known.
  createSnapshot(request: SnapshotRequest): Observable<void> {
    return this.http.post<void>(`${this.apiUrl}/snapshots`, request);
  }

  /** Replaces a month's paycheck with these lines, all together. */
  savePaycheck(month: string, lines: CashFlow[]): Observable<void> {
    return this.http.post<void>(`${this.apiUrl}/paychecks`, { month, lines });
  }

  // Loans
  createLoan(loan: Loan): Observable<Loan> {
    return this.http.post<Loan>(`${this.apiUrl}/loans`, loan);
  }

  updateLoan(id: string, loan: Loan): Observable<void> {
    return this.http.put<void>(`${this.apiUrl}/loans/${id}`, loan);
  }

  // Tags: trips and projects
  /** Makes a tag a trip, or changes its dates. */
  saveTrip(trip: Trip): Observable<void> {
    return this.http.post<void>(`${this.apiUrl}/trips`, trip);
  }

  /** Makes a trip a project. */
  deleteTrip(tag: string): Observable<void> {
    return this.http.delete<void>(`${this.apiUrl}/trips/${encodeURIComponent(tag)}`);
  }

  // Trades
  createTrade(trade: Trade): Observable<Trade> {
    return this.http.post<Trade>(`${this.apiUrl}/trades`, trade);
  }

  updateTrade(id: string, trade: Trade): Observable<void> {
    return this.http.put<void>(`${this.apiUrl}/trades/${id}`, trade);
  }

  deleteTrade(id: string): Observable<void> {
    return this.http.delete<void>(`${this.apiUrl}/trades/${id}`);
  }
}
