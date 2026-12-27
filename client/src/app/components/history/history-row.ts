import { Component, inject, input } from '@angular/core';
import * as model from '../../services/model';
import { Item } from '../../services/pages';
import { Store } from '../../services/store';

/** One item of a month that has passed. */
@Component({
  selector: 'app-history-row',
  templateUrl: './history-row.html',
  host: { style: 'display: contents' },
})
export class HistoryRowComponent {
  private readonly store = inject(Store);
  readonly shortDay = model.shortDay;

  readonly row = input.required<Item>();
  /** Among items of other months: shows the year too. */
  readonly dated = input(false);

  /** Under an item's name. */
  about(row: Item): string {
    return [
      row.category,
      row.payment_source,
      row.tag,
      row.step === 'cards' ? model.whenOf(row) : '',
    ]
      .filter(Boolean)
      .join(' · ');
  }

  amount(row: Item): string {
    // No cash moves in a vest, so it has no sign.
    const sign = row.trade?.kind === 'vest' ? '' : row.type === 'inflow' ? '+' : '−';
    return sign + this.store.exact(row.amount, row.currency);
  }
}
