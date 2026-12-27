import { Component, inject } from '@angular/core';
import { Forms } from '../../services/forms';
import * as model from '../../services/model';
import { Item } from '../../services/pages';
import { ClosePage } from './close-page';
import { ItemRowComponent } from './item-row';

/** Step 3 of Month close. */
@Component({
  selector: 'app-close-trades',
  imports: [ItemRowComponent],
  templateUrl: './trades.html',
  host: { style: 'display: contents' },
})
export class TradesComponent {
  readonly page = inject(ClosePage);
  readonly store = this.page.store;
  readonly forms = inject(Forms);
  readonly monthName = model.monthName;

  addSuggested(item: Item, field: HTMLInputElement): void {
    if (!(field.valueAsNumber > 0)) {
      this.page.error.set(`Enter an amount above 0 for ${item.description}.`);
      return;
    }
    const { id: _id, ...trade } = item.trade!;
    const { date } = item;
    this.page.run(this.store.api.createTrade({ ...trade, date, amount: field.valueAsNumber }));
  }
}
