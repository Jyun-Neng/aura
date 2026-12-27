import { Component, computed, inject } from '@angular/core';
import { Forms } from '../../services/forms';
import * as model from '../../services/model';
import { ClosePage } from './close-page';
import { ItemRowComponent } from './item-row';

/** Step 1 of Month close. */
@Component({
  selector: 'app-close-paycheck',
  imports: [ItemRowComponent],
  templateUrl: './paycheck.html',
  host: { style: 'display: contents' },
})
export class PaycheckComponent {
  readonly page = inject(ClosePage);
  readonly store = this.page.store;
  readonly forms = inject(Forms);
  readonly monthName = model.monthName;

  readonly pay = computed(() => this.page.data()!.paycheck);

  addPay(): void {
    const { rows, pay_day } = this.pay();
    const date = rows[0]?.date ?? pay_day ?? this.store.now().closing_day;
    this.forms.editFlow(undefined, date, { paycheck: true });
  }
  /** Starts from the lines of the last paycheck. They are changed like any item. */
  copyPaycheck(): void {
    const { last, pay_day } = this.pay();
    const lines = last.map(({ description, category, amount, currency, type }) => ({
      id: '',
      date: pay_day!,
      description,
      category,
      amount,
      currency,
      type,
    }));
    this.page.run(this.store.api.savePaycheck(this.page.month(), lines));
  }
}
