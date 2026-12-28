import { Component, computed, effect, inject, input, untracked } from '@angular/core';
import * as model from '../../services/model';
import { BanksComponent } from './banks';
import { CardsComponent } from './cards';
import { ClosePage } from './close-page';
import { PaycheckComponent } from './paycheck';
import { ReviewComponent } from './review';
import { TradesComponent } from './trades';
import { RevealDirective } from '../reveal';

@Component({
  selector: 'app-close',
  imports: [
    PaycheckComponent,
    CardsComponent,
    TradesComponent,
    BanksComponent,
    ReviewComponent,
    RevealDirective,
  ],
  templateUrl: './close.html',
  providers: [ClosePage],
})
export class CloseComponent {
  readonly page = inject(ClosePage);
  readonly store = this.page.store;
  readonly monthName = model.monthName;

  // From the address, so a link on another tab can open the right step.
  readonly stepParam = input<string | undefined>(undefined, { alias: 'step' });
  // The part of the last step to scroll to.
  readonly partParam = input<string | undefined>(undefined, { alias: 'part' });

  private readonly loaded = computed(() => this.page.data() !== null);

  constructor() {
    effect(() => {
      const step = Number(this.stepParam());
      this.page.step.set(step >= 1 && step <= 5 ? step : 1);
    });
    effect(() => {
      const part = this.partParam();
      if (part && this.loaded()) untracked(() => this.page.show(part));
    });
  }

  readonly steps = ['Paycheck', 'Cards', 'Investments', 'Banks', 'Review and update'].map(
    (name, i) => ({ name, number: i + 1 }),
  );
}
