import { Component, computed, effect, inject, signal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { Observable } from 'rxjs';
import { BankAccount, CashFlow } from '../../services/finance.service';
import { Forms } from '../../services/forms';
import { Bank } from '../../services/pages';
import { ClosePage } from './close-page';
import { ItemRowComponent } from './item-row';

const CASH = 'Cash withdrawn';

/** Step 4 of Month close. */
@Component({
  selector: 'app-close-banks',
  imports: [FormsModule, ItemRowComponent],
  templateUrl: './banks.html',
  host: { style: 'display: contents' },
})
export class BanksComponent {
  readonly page = inject(ClosePage);
  readonly store = this.page.store;
  readonly forms = inject(Forms);

  readonly banks = computed(() => this.page.data()!.banks);

  /** The bank picked for cash that isn't entered yet. */
  private readonly from = signal<string | null>(null);
  /** Whether cash from one more bank is being entered. */
  readonly another = signal(false);

  /** One for each bank with cash withdrawn, and an empty one where more can be typed. */
  readonly cashLines = computed(() => {
    const free = this.banks().filter((b) => !b.cash);
    const lines = this.banks()
      .filter((b) => b.cash)
      .map((bank) => ({ bank, choices: this.banks().filter((b) => b === bank || !b.cash) }));
    if (free.length && (!lines.length || this.another())) {
      const pick = (id: string | null) => free.find((b) => b.id === id);
      const bank = pick(this.from()) ?? pick(this.page.data()!.cash_bank) ?? free[0];
      lines.push({ bank, choices: free });
    }
    return lines;
  });
  readonly canAddCash = computed(
    () => !this.another() && this.banks().some((b) => b.cash) && this.banks().some((b) => !b.cash),
  );

  constructor() {
    // Once a new row is loaded, its bank has its id.
    effect(() => {
      for (const { id, cash } of this.banks()) {
        const key = this.cashKey(id!);
        if (cash && this.page.cashIds.get(key) === cash.id) this.page.cashIds.delete(key);
      }
    });
  }

  private cashKey(bank: string): string {
    return `${this.page.month()}|${bank}`;
  }

  /** Another bank for a line. Cash that is entered already moves there. */
  takeFrom(bank: Bank, id: string): void {
    const to = this.banks().find((b) => b.id === id)!;
    this.from.set(id);
    if (!bank.cash) return;
    const moved = { ...bank.cash, account_id: id, currency: to.currency };
    this.page.run(this.store.api.updateCashFlow(bank.cash.id!, moved));
  }

  banksFor(row: CashFlow): Bank[] {
    return this.banks().filter((a) => a.currency === row.currency);
  }
  setBank(row: CashFlow, id: string): void {
    if (id) this.page.run(this.store.api.updateCashFlow(row.id!, { ...row, account_id: id }));
  }

  addPayment(account: BankAccount): void {
    this.forms.editFlow(undefined, this.store.now().closing_day, { account });
  }

  saveCash(account: Bank, field: HTMLInputElement): void {
    const row = account.cash;
    const amount = field.value === '' ? 0 : field.valueAsNumber;
    this.page.error.set('');
    if (!(amount >= 0)) {
      field.value = String(row?.amount ?? '');
      this.page.error.set('Enter the cash withdrawn as a number, such as 3000.');
      return;
    }
    const key = this.cashKey(account.id!);
    this.from.set(account.id!);
    this.another.set(false);
    const known = row?.id ?? this.page.cashIds.get(key);
    let action: Observable<unknown>;
    if (!amount) {
      if (!known) return;
      this.page.cashIds.delete(key);
      action = this.store.api.deleteCashFlow(known);
    } else {
      const next: CashFlow = {
        description: CASH,
        category: 'Food & Dining',
        currency: account.currency,
        type: 'outflow',
        step: 'banks',
        spending_type: 'flexible',
        ...row,
        date: this.store.now().closing_day,
        amount,
        account_id: account.id,
        cash_withdrawn: true,
      };
      if (known) {
        action = this.store.api.updateCashFlow(known, next);
      } else {
        const id = crypto.randomUUID();
        this.page.cashIds.set(key, id);
        action = this.store.api.createCashFlow({ ...next, id });
      }
    }
    // The buttons stay usable: the next click may be one.
    action.subscribe({
      next: () => this.store.refresh(),
      error: () => {
        this.page.cashIds.clear();
        this.page.error.set("The cash withdrawn wasn't saved. Is the server running?");
        this.store.refresh();
      },
    });
  }
}
