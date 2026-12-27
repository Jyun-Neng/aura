import { Component, computed, inject, input } from '@angular/core';
import { Summary } from '../../services/pages';
import { Store } from '../../services/store';

/** How a month's money adds up, line by line. In Month close and in History. */
@Component({
  selector: 'app-summary',
  templateUrl: './summary.html',
})
export class SummaryComponent {
  readonly store = inject(Store);

  readonly summary = input.required<Summary>();
  /** In Month close, what isn't explained is shown open. */
  readonly live = input(false);

  readonly vests = computed(() =>
    this.summary()
      .vests.map((t) => {
        const units = t.shares.toLocaleString('en-US', { maximumFractionDigits: 4 });
        return `${this.store.hidden() ? '••••' : units} ${t.shares === 1 ? 'unit' : 'units'} of ${t.ticker}, ${this.store.exact(t.amount, t.currency)}`;
      })
      .join('; '),
  );
}
