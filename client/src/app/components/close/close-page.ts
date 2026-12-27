import { Injectable, computed, effect, inject, signal } from '@angular/core';
import { Observable } from 'rxjs';
import { Forms } from '../../services/forms';
import { Close } from '../../services/pages';
import { Store } from '../../services/store';

/** What the steps of Month close share. It lives as long as the tab is open, so
 *  nothing typed is lost between steps. */
@Injectable()
export class ClosePage {
  readonly store = inject(Store);
  readonly data = this.store.page<Close>(() => 'close');
  readonly month = computed(() => this.store.now().closing);
  /** False when the month before was closed on its last day. */
  readonly begun = computed(() => this.store.now().today >= `${this.month()}-01`);

  constructor() {
    // The forms offer what this page knows.
    const forms = inject(Forms);
    effect(() => forms.page.set(this.data()));
  }

  readonly step = signal(1);
  readonly busy = signal(false);
  readonly error = signal('');
  /** What the last update or close did, or why it didn't work. */
  readonly message = signal('');
  readonly updateError = signal('');

  /** Asks once more before a close: a closed month can't be changed. */
  readonly confirming = signal(false);
  readonly showItems = signal(false);
  readonly typedPrices = signal<Record<string, number | null>>({});
  readonly typedRate = signal<number | null>(null);
  /** Cash rows just added, until they are loaded, so a second change can't log
   *  them twice. */
  readonly cashIds = new Map<string, string>();

  go(step: number, part?: string): void {
    this.confirming.set(false);
    this.step.set(step);
    this.error.set('');
    this.message.set('');
    this.updateError.set('');
    if (part) this.show(part);
  }

  /** Scrolls to a part of the page, once it is on the page. */
  show(part: string): void {
    setTimeout(() => document.getElementById(`part-${part}`)?.scrollIntoView({ block: 'start' }));
  }

  run(action: Observable<unknown>, done?: () => void): void {
    this.busy.set(true);
    this.error.set('');
    this.message.set('');
    this.updateError.set('');
    action.subscribe({
      next: () => {
        this.busy.set(false);
        done?.();
        this.store.refresh();
      },
      error: (err) => {
        this.busy.set(false);
        this.error.set(
          typeof err.error === 'string' ? err.error : "That didn't save. Is the server running?",
        );
        this.store.refresh();
      },
    });
  }
}
