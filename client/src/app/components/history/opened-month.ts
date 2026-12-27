import { Component, inject, input, signal } from '@angular/core';
import { TradeKind } from '../../services/finance.service';
import * as model from '../../services/model';
import { OpenedMonth } from '../../services/pages';
import { Store } from '../../services/store';
import { SummaryComponent } from '../summary/summary';
import { HistoryRowComponent } from './history-row';

const KINDS: Record<TradeKind, [one: string, more: string]> = {
  buy: ['buy', 'buys'],
  sell: ['sale', 'sales'],
  vest: ['vest', 'vests'],
  option_premium: ['option premium', 'option premiums'],
  dividend: ['dividend', 'dividends'],
};

type Happened = OpenedMonth['happened'][number];

const several = (n: number, one: string, more: string) => `${n} ${n === 1 ? one : more}`;

/** A saved month: how it adds up, what it held and what happened in it. */
@Component({
  selector: 'app-opened-month',
  imports: [HistoryRowComponent, SummaryComponent],
  templateUrl: './opened-month.html',
  host: { style: 'display: contents' },
})
export class OpenedMonthComponent {
  readonly store = inject(Store);
  readonly monthName = model.monthName;

  readonly month = input.required<string>();
  readonly page = this.store.page<OpenedMonth>(() => `history/${this.month()}`);

  private readonly opened = signal<string[]>([]);
  isOpen(list: string): boolean {
    return this.opened().includes(list);
  }
  setOpen(list: string, open: boolean): void {
    if (open === this.isOpen(list)) return;
    this.opened.update((all) => (open ? [...all, list] : all.filter((n) => n !== list)));
  }

  count({ name, rows }: Happened): string {
    return name === 'Investments'
      ? several(rows.length, 'record', 'records')
      : several(rows.length, 'item', 'items');
  }
  /** Trades don't add up to one amount, so these say what they were. */
  total({ name, rows, total }: Happened): string {
    if (name !== 'Investments') return this.store.signed(total);
    return (Object.keys(KINDS) as TradeKind[])
      .map((kind) => ({ kind, n: rows.filter((x) => x.trade!.kind === kind).length }))
      .filter((x) => x.n)
      .map((x) => several(x.n, ...KINDS[x.kind]))
      .join(', ');
  }
}
