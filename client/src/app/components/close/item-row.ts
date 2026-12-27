import { Component, computed, inject, input } from '@angular/core';
import { Forms } from '../../services/forms';
import * as model from '../../services/model';
import { Item } from '../../services/pages';
import { Store } from '../../services/store';

/** One item in a list. A click opens its form. */
@Component({
  selector: 'app-item-row',
  templateUrl: './item-row.html',
  host: { style: 'display: contents' },
})
export class ItemRowComponent {
  private readonly store = inject(Store);
  readonly forms = inject(Forms);
  readonly whenOf = model.whenOf;

  readonly row = input.required<Item>();
  /** On a card's bill: shows the day it was bought, not the day it is paid. */
  readonly bill = input(false);

  readonly day = computed(() => {
    const { date, purchase_date } = this.row();
    if (!this.bill()) return date.slice(5);
    return purchase_date ? model.shortDay(purchase_date) : 'No date';
  });
  readonly amount = computed(() => {
    const { type, amount, currency } = this.row();
    return (type === 'inflow' ? '+' : '−') + this.store.exact(amount, currency);
  });
}
