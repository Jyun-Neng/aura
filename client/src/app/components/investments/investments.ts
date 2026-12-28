import { Component, computed, inject, signal } from '@angular/core';
import { RouterLink } from '@angular/router';
import * as model from '../../services/model';
import { Currency } from '../../services/finance.service';
import { Forms } from '../../services/forms';
import { Investments } from '../../services/pages';
import { Store } from '../../services/store';
import { RevealDirective } from '../reveal';

@Component({
  selector: 'app-investments',
  imports: [RouterLink, RevealDirective],
  templateUrl: './investments.html',
})
export class InvestmentsComponent {
  readonly store = inject(Store);
  readonly forms = inject(Forms);
  readonly monthName = model.monthName;
  readonly abs = Math.abs;
  readonly titles = { USD: 'US dollar investments', TWD: 'Taiwan dollar investments' };
  readonly page = this.store.page<Investments>(() => 'investments');

  readonly held = computed(() => this.page()?.sections.flatMap((s) => s.holdings) ?? []);

  /** Holdings opened to show each purchase and vest, by ticker and currency. */
  private readonly opened = signal(new Set<string>());
  isOpen(h: { ticker: string; currency: Currency }): boolean {
    return this.opened().has(`${h.ticker} ${h.currency}`);
  }
  toggle(h: { ticker: string; currency: Currency }): void {
    const key = `${h.ticker} ${h.currency}`;
    this.opened.update(
      (all) => new Set(all.has(key) ? [...all].filter((x) => x !== key) : [...all, key]),
    );
  }

  plus(value: number | null, currency: Currency): string {
    if (value === null) return '–';
    return (value > 0 ? '+' : '') + this.store.exact(value, currency);
  }

  price(value: number): string {
    return value.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 });
  }

  units(value: number): string {
    return this.store.hidden()
      ? '••••'
      : value.toLocaleString('en-US', { maximumFractionDigits: 4 });
  }
}
