import { Component, inject } from '@angular/core';
import { Forms } from '../../services/forms';
import * as model from '../../services/model';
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
  readonly forms = inject(Forms);
  readonly monthName = model.monthName;
}
