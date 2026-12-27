import { DestroyRef, Injectable, Signal, effect, inject, signal } from '@angular/core';
import { Observable } from 'rxjs';
import { Currency, FinanceService } from './finance.service';
import * as model from './model';
import { Item, Now, Page } from './pages';

const HIDE_KEY = 'aura.hideAmounts';

export function readLocal(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

export function writeLocal(key: string, value: string): void {
  try {
    localStorage.setItem(key, value);
  } catch {
    // Storage is a convenience here; the app works without it.
  }
}

/** What every tab shares: the state of the window, and how it gets its page. */
@Injectable({ providedIn: 'root' })
export class Store {
  readonly api = inject(FinanceService);

  readonly status = signal<'loading' | 'ready' | 'error' | 'restart'>('loading');
  readonly priceStatus = signal<'loading' | 'ready' | 'error'>('loading');
  /** Comes with every page. */
  readonly now = signal<Now>({
    today: model.isoDate(new Date()),
    closing: model.isoDate(new Date()).slice(0, 7),
    closing_day: model.isoDate(new Date()),
    closing_end: '',
    closing_over: false,
    rate: 0,
    live_rate: null,
    latest_closed: null,
    latest_month: null,
    updated: null,
    waiting: 0,
    waiting_trades: false,
    up_to_date: false,
  });
  private readonly changes = signal(0);

  readonly hidden = signal(readLocal(HIDE_KEY) === '1');

  constructor() {
    // A page can stay open overnight.
    const read = () => model.isoDate(new Date()) !== this.now().today && this.refresh();
    window.addEventListener('focus', read);
    inject(DestroyRef).onDestroy(() => window.removeEventListener('focus', read));
  }

  /**
   * A page of the server, for the component that calls this: loaded now, again
   * when its address changes, and after each `refresh`. Null until it is there,
   * or without an address.
   */
  page<T>(address: () => string | null): Signal<T | null> {
    const page = signal<T | null>(null);
    effect((onCleanup) => {
      this.changes();
      const at = address();
      if (at === null) return page.set(null);
      const loading = this.api.getPage<T>(at).subscribe({
        next: (res: Page<T>) => {
          this.now.set(res.now);
          page.set(res.page);
          this.status.set('ready');
        },
        // A server from before this version keeps running until it is restarted.
        error: (err) => this.status.set(err?.status === 404 ? 'restart' : 'error'),
      });
      onCleanup(() => loading.unsubscribe());
    });
    return page.asReadonly();
  }

  /** Loads what is on the screen again, after a change. */
  refresh(): void {
    this.changes.update((n) => n + 1);
  }

  /** Live prices load on their own, so nothing else waits for them. */
  loadPrices(): void {
    this.priceStatus.set('loading');
    this.api.getValuation().subscribe({
      next: () => {
        this.priceStatus.set('ready');
        this.refresh();
      },
      error: () => this.priceStatus.set('error'),
    });
  }

  toggleHidden(): void {
    this.hidden.update((hidden) => !hidden);
    writeLocal(HIDE_KEY, this.hidden() ? '1' : '0');
  }

  money(value: number, currency: Currency = 'TWD'): string {
    const symbol = currency === 'USD' ? 'US$' : 'NT$';
    if (this.hidden()) return symbol + '••••';
    const sign = Math.round(value) < 0 ? '−' : '';
    return sign + symbol + Math.abs(Math.round(value)).toLocaleString('en-US');
  }

  /** One item's amount, with its cents, to compare with a bill or a bank app. */
  exact(value: number, currency: Currency = 'TWD'): string {
    const digits = currency === 'USD' || !Number.isInteger(value) ? 2 : 0;
    if (this.hidden() || !digits) return this.money(value, currency);
    const text = Math.abs(value).toLocaleString('en-US', {
      minimumFractionDigits: digits,
      maximumFractionDigits: digits,
    });
    return (value < 0 ? '−' : '') + (currency === 'USD' ? 'US$' : 'NT$') + text;
  }

  signed(value: number, currency: Currency = 'TWD'): string {
    return (Math.round(value) > 0 ? '+' : '') + this.money(value, currency);
  }

  isOpen(month: string): boolean {
    return month > (this.now().latest_closed ?? '');
  }
  /** When a month was last updated, such as "12 December". Null once it is closed. */
  updatedOn(month: string): string | null {
    const updated = this.now().updated;
    return updated?.month === month ? updated.on : null;
  }
  /** What to say beside a month that isn't closed: "so far, updated 12 December". */
  soFar(month: string): string {
    const day = this.updatedOn(month);
    return day ? `so far, updated ${day}` : '';
  }
}
