import { Component, computed, inject, signal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { Observable, concat, last, tap } from 'rxjs';
import { BankAccount, Loan } from '../../services/finance.service';
import { Forms } from '../../services/forms';
import * as model from '../../services/model';
import { SummaryComponent } from '../summary/summary';
import { ClosePage } from './close-page';
import { ItemRowComponent } from './item-row';

/** Step 5 of Month close. */
@Component({
  selector: 'app-close-review',
  imports: [FormsModule, ItemRowComponent, SummaryComponent],
  templateUrl: './review.html',
  host: { style: 'display: contents' },
})
export class ReviewComponent {
  readonly page = inject(ClosePage);
  readonly store = this.page.store;
  readonly forms = inject(Forms);
  readonly monthName = model.monthName;
  readonly dayName = model.dayName;

  readonly banks = computed(() => this.page.data()!.banks);
  readonly review = computed(() => this.page.data()!.review);

  /** Balances typed here that aren't saved yet; null when emptied. */
  private readonly typed = signal<Record<string, number | null>>({});
  balanceOf(of: BankAccount | Loan): number | null {
    const typed = this.typed()[of.id!];
    return typed === undefined ? of.balance : typed;
  }

  /** Saves a balance as soon as it's typed. It shows in the other tabs only
   *  after an update: they work from the month's snapshot. */
  typeBalance(id: string, field: HTMLInputElement): void {
    const value = Number.isNaN(field.valueAsNumber) ? null : field.valueAsNumber;
    this.page.error.set('');
    this.typed.update((all) => ({ ...all, [id]: value }));
    if (this.badBalance([id])) return;
    this.saveBalance(id, value!).subscribe({
      next: () => this.store.refresh(),
      error: () => this.page.error.set("The balance wasn't saved. Is the server running?"),
    });
  }

  private saveBalance(id: string, balance: number): Observable<unknown> {
    const { today, closing_day } = this.store.now();
    const bank = this.banks().find((a) => a.id === id);
    const loan = this.review().loans.find((l) => l.id === id);
    const saved = { balance, updated_date: bank ? today : closing_day };
    const { name, currency } = (bank ?? loan)!;
    const action = bank
      ? this.store.api.updateBankAccount(id, { name, currency, ...saved })
      : this.store.api.updateLoan(id, { name, currency, ...saved });
    return action.pipe(
      tap(() => {
        // The page shows it once it is loaded again. Unless it was changed meanwhile.
        (bank ?? loan)!.balance = balance;
        if (this.typed()[id] === balance) {
          this.typed.update(({ [id]: _saved, ...others }) => others);
        }
      }),
    );
  }

  /** Says what is wrong with a typed balance, if anything. */
  private badBalance(ids: string[], error = this.page.error): boolean {
    if (ids.some((id) => this.typed()[id] === null)) {
      error.set('A balance is empty. Enter 0 if there is nothing left.');
      return true;
    }
    const loans = this.review().loans.filter((l) => ids.includes(l.id!));
    if (loans.some((l) => (this.typed()[l.id!] ?? 0) < 0)) {
      error.set('Enter what is left to pay as a positive number.');
      return true;
    }
    return false;
  }

  // Update and close
  readonly stillMissing = computed(() =>
    this.review()
      .unpriced.map((h) => h.ticker)
      .filter((t) => !((this.page.typedPrices()[t] ?? 0) > 0)),
  );
  readonly rateMissing = computed(
    () => this.store.now().live_rate === null && !((this.page.typedRate() ?? 0) > 0),
  );
  /** A snapshot is never saved with a guess in it. */
  readonly noPrices = computed(() => {
    if (this.store.priceStatus() === 'loading') return ['Prices are still loading'];
    const missing = this.stillMissing();
    return [
      ...(missing.length ? [`No price for ${missing.join(', ')}`] : []),
      ...(this.rateMissing() ? ['No exchange rate'] : []),
    ];
  });
  readonly canUpdate = computed(() => this.page.begun() && !this.noPrices().length);
  readonly canClose = computed(
    () => this.canUpdate() && this.store.now().closing_over && !!this.review().balances_on,
  );
  /** Whether the button closes the month: nothing changed since its last update. */
  readonly closes = computed(
    () => this.canClose() && this.store.now().up_to_date && !Object.keys(this.typed()).length,
  );
  /** The month ended a while ago, but balances and prices are always today's. */
  readonly late = computed(() => this.store.now().today > this.store.now().closing_end);

  setPrice(ticker: string, value: number | null): void {
    this.page.typedPrices.update((all) => ({ ...all, [ticker]: value }));
  }

  /** Saves the month as it stands now, and sends its items to the other tabs.
   *  Closing does that too, and moves on to the next month. */
  update(close = false): void {
    const month = this.page.month();
    this.page.confirming.set(false);
    const prices = Object.fromEntries(
      Object.entries(this.page.typedPrices()).filter((e): e is [string, number] => (e[1] ?? 0) > 0),
    );
    this.page.error.set('');
    this.page.updateError.set('');
    this.page.message.set('');
    // Balances still on their way to the server go first.
    const typed = Object.keys(this.typed());
    if (this.badBalance(typed, this.page.updateError)) return;
    const balances = typed.map((id) => this.saveBalance(id, this.typed()[id]!));
    this.page.busy.set(true);
    const snapshot = this.store.api.createSnapshot({
      month,
      close,
      prices,
      usd_twd_rate: this.page.typedRate() ?? undefined,
    });
    concat(...balances, snapshot)
      .pipe(last())
      .subscribe({
        next: () => {
          this.page.busy.set(false);
          if (close) {
            this.page.step.set(1);
            this.page.show('top');
          }
          this.page.message.set(`${model.monthName(month)} is ${close ? 'closed' : 'updated'}`);
          this.store.refresh();
        },
        error: (err) => {
          this.page.busy.set(false);
          const missing = [
            ...(err.error?.missing_prices ?? []),
            ...(err.error?.missing_rate ? ['the exchange rate'] : []),
          ];
          this.page.updateError.set(
            missing.length
              ? `${model.monthName(month)} wasn't updated. Missing: ${missing.join(', ')}.`
              : typeof err.error === 'string'
                ? `${model.monthName(month)} wasn't updated: ${err.error}.`
                : `${model.monthName(month)} wasn't updated. Is the server running?`,
          );
          // The day may have changed since this page opened.
          this.store.refresh();
          this.store.loadPrices();
        },
      });
  }
}
