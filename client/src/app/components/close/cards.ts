import { Component, computed, inject } from '@angular/core';
import { Forms } from '../../services/forms';
import { ClosePage } from './close-page';
import { ItemRowComponent } from './item-row';

/** Step 2 of Month close. */
@Component({
  selector: 'app-close-cards',
  imports: [ItemRowComponent],
  templateUrl: './cards.html',
  host: { style: 'display: contents' },
})
export class CardsComponent {
  readonly page = inject(ClosePage);
  readonly store = this.page.store;
  readonly forms = inject(Forms);

  /** The page also has any removed card with items in this month. */
  readonly cards = computed(() => this.page.data()!.forms.cards);

  /** The due date decides the month. It is the card's usual day, so nobody types it. */
  addPurchase(card: { name: string; due: string | null }): void {
    this.forms.editFlow(undefined, card.due ?? this.store.now().closing_day, { card: card.name });
  }
}
