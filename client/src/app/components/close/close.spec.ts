import { TestBed } from '@angular/core/testing';
import { By } from '@angular/platform-browser';
import { provideRouter } from '@angular/router';
import { Observable, defer, of, throwError } from 'rxjs';
import {
  BankAccount,
  CashFlow,
  FinanceService,
  SnapshotRequest,
  Trade,
  Trip,
} from '../../services/finance.service';
import { Forms } from '../../services/forms';
import { Bank, Close, Item, Now, Page, Summary } from '../../services/pages';
import { Store } from '../../services/store';
import { FormDialogComponent } from '../form-dialog/form-dialog';
import { CloseComponent } from './close';
import { ReviewComponent } from './review';

const bank = (over: Partial<Bank> = {}): Bank => ({
  id: 'a',
  name: 'Bank',
  currency: 'TWD',
  balance: 1000,
  cash: null,
  rows: [],
  ...over,
});

const summary = (unexplained: number, usd = 0): Summary => ({
  before: '2026-11',
  lines: [],
  unexplained,
  matters: Math.abs(unexplained) >= 1000,
  apart: [
    { currency: 'TWD', amount: unexplained - usd * 30 },
    { currency: 'USD', amount: usd },
  ],
  vests: [],
});

const row = (over: Partial<Item>): Item => ({
  id: 'r',
  date: '2026-12-05',
  description: 'Lunch',
  category: 'Food & Dining',
  amount: 100,
  currency: 'TWD',
  type: 'outflow',
  step: 'banks',
  spending_type: 'flexible',
  ...over,
});

/** A server that answers with these pages. `calls` lists the writes, in order. */
class FakeServer {
  calls: string[] = [];
  loads: string[] = [];
  added: (CashFlow | Trade)[] = [];
  balance = 1000;
  request: SnapshotRequest | null = null;
  refuse: unknown = null;
  now: Now = {
    today: '2026-12-31',
    closing: '2026-12',
    closing_day: '2026-12-31',
    closing_end: '2026-12-31',
    closing_over: true,
    rate: 30,
    live_rate: 30,
    latest_closed: '2026-11',
    latest_month: '2026-11',
    updated: null,
    waiting: 0,
    waiting_trades: false,
    up_to_date: true,
  };
  close: Close = {
    paycheck: { rows: [], net: 0, last_month: null, last: [], pay_day: null },
    cards: [],
    suggested: [],
    trades: [],
    banks: [bank()],
    cash_bank: null,
    no_bank: [],
    review: {
      loans: [],
      balances_on: '2026-12-31',
      last_balances_on: '2026-11-30',
      moved_since: 0,
      cash: 1000,
      net: 1000,
      summary: summary(0),
      items: [],
      forgotten: [],
      unpriced: [],
      next_month: '2027-01',
    },
    forms: {
      cards: ['Visa'],
      names: [],
      tags: [],
      settled_tags: [],
      trips: [],
      securities: [],
      dividends: [],
    },
  };

  private write(call: string, change: () => void = () => undefined): Observable<any> {
    return defer(() => {
      this.calls.push(call);
      change();
      return of(null);
    });
  }

  getPage = (address: string) =>
    defer(() => {
      this.loads.push(address);
      return of(structuredClone({ now: this.now, page: this.close }) as Page<any>);
    });
  getValuation = () => of({ rates: [], prices: [] });

  updateBankAccount = (_id: string, account: BankAccount) =>
    this.write(`balance ${account.balance}`, () => {
      this.close.banks[0].balance = account.balance;
    });
  createCashFlow = (flow: CashFlow) =>
    this.write(`add ${flow.amount}`, () => {
      this.added.push(flow);
      if (flow.cash_withdrawn) this.setCash(flow);
    });
  updateCashFlow = (_id: string, flow: CashFlow) =>
    this.write(`change ${flow.amount}`, () => {
      if (flow.cash_withdrawn) this.setCash(flow);
    });
  deleteCashFlow = (id: string) => this.write('delete', () => this.setCash({ id }));
  /** Cash has one row for each bank, and moves with its row. */
  private setCash(flow: Partial<CashFlow>) {
    for (const bank of this.close.banks) {
      if (bank.cash?.id === flow.id) bank.cash = null;
      if (bank.id === flow.account_id) bank.cash = flow as Item;
    }
  }
  createCard = (name: string) =>
    this.write(`card ${name}`, () => this.close.forms.cards.push(name));
  deleteCard = (name: string) =>
    this.write(`no card ${name}`, () => {
      this.close.forms.cards = this.close.forms.cards.filter((c) => c !== name);
    });
  saveTrip = (trip: Trip) => this.write(`trip ${trip.tag}`);
  deleteTrip = (tag: string) => this.write(`project ${tag}`);
  createTrade = (trade: Trade) => this.write('trade', () => this.added.push(trade));
  updateTrade = (id: string, trade: Trade) =>
    this.write(`change ${id}`, () => this.added.push(trade));
  deleteTrade = (id: string) => this.write(`delete ${id}`);
  createSnapshot = (request: SnapshotRequest) =>
    defer(() => {
      this.request = request;
      return this.refuse
        ? throwError(() => ({ error: this.refuse }))
        : this.write(request.close ? 'close' : 'update');
    });
}

describe('Month close', () => {
  let server: FakeServer;

  beforeEach(() => {
    // Node 25 has a localStorage of its own, which doesn't work without a file.
    vi.stubGlobal('localStorage', sessionStorage);
    localStorage.clear();
    server = new FakeServer();
  });

  async function open(step = '5') {
    TestBed.configureTestingModule({
      imports: [CloseComponent, FormDialogComponent],
      providers: [provideRouter([]), { provide: FinanceService, useValue: server }],
    });
    const store = TestBed.inject(Store);
    store.loadPrices();
    const fixture = TestBed.createComponent(CloseComponent);
    fixture.componentRef.setInput('step', step);
    await fixture.whenStable();
    const page = fixture.nativeElement as HTMLElement;
    const review = fixture.debugElement.query(By.directive(ReviewComponent))?.componentInstance;
    const type = async (label: string, value: string) => {
      const field = page.querySelector<HTMLInputElement>(`[aria-label="${label}"]`)!;
      field.value = value;
      field.dispatchEvent(new Event('input'));
      field.dispatchEvent(new Event('change'));
      await fixture.whenStable();
    };
    const refresh = async () => {
      store.refresh();
      await fixture.whenStable();
    };
    return {
      close: review as ReviewComponent, // only on the last step
      state: fixture.componentInstance.page,
      forms: TestBed.inject(Forms),
      page,
      type,
      store,
      refresh,
    };
  }

  it('saves a typed balance before it updates the month', async () => {
    const { close, state, type } = await open();
    await type('Balance of Bank TWD', '1200');
    close.update();
    expect(server.calls).toEqual(['balance 1200', 'update']);
    expect(server.close.banks[0].balance).toBe(1200);
    expect(state.message()).toBe('December is updated');
  });

  it('sends a balance again when it was not saved the first time', async () => {
    const { close, state, type } = await open();
    const save = server.updateBankAccount;
    server.updateBankAccount = () => throwError(() => ({}));
    await type('Balance of Bank TWD', '1200');
    expect(state.error()).toContain("wasn't saved");
    close.update();
    expect(server.request).toBeNull(); // never with the old balance
    server.updateBankAccount = save;
    close.update();
    expect(server.calls).toEqual(['balance 1200', 'update']);
  });

  it('says what is missing when a month can’t be updated', async () => {
    server.refuse = { missing_prices: ['AAA'], missing_rate: true };
    const { close, page } = await open();
    const shown = (role: string) => page.querySelector(`#part-update [role=${role}]`)?.textContent;
    close.update();
    TestBed.tick();
    expect(shown('alert')).toContain("wasn't updated. Missing: AAA, the exchange rate.");
    server.refuse = null;
    close.update();
    TestBed.tick();
    expect(shown('alert')).toBeUndefined();
    expect(shown('status')).toContain('December is updated');
    expect(page.querySelectorAll('[role=status]').length).toBe(1);
  });

  it('opens each step, and keeps what was typed between them', async () => {
    const { state, page } = await open('5');
    state.typedRate.set(31);
    for (const [step, title] of [
      [1, 'Enter your paycheck'],
      [2, 'Add your card bills'],
      [3, 'Add everything from your investments'],
      [4, 'Go through your banks'],
      [5, '1. What you have now'],
    ] as const) {
      state.go(step);
      TestBed.tick();
      expect(page.querySelector('h2')!.textContent).toBe(title);
    }
    expect(state.typedRate()).toBe(31);
  });

  it('updates nothing while a balance is empty', async () => {
    const { close, state, type } = await open();
    await type('Balance of Bank TWD', '');
    close.update();
    expect(server.request).toBeNull();
    expect(state.updateError()).toContain('A balance is empty');
    expect(server.calls).toEqual([]);
  });

  it('loads only its own page after a change', async () => {
    const { type } = await open();
    server.loads = [];
    await type('Balance of Bank TWD', '1200');
    expect(server.loads).toEqual(['close']);
  });

  it('keeps one row for the cash withdrawn from an account', async () => {
    const { type } = await open('4');
    const cash = 'Cash withdrawn from Bank TWD';
    await type(cash, '500');
    expect(server.added[0]).toMatchObject({ amount: 500, account_id: 'a', cash_withdrawn: true });
    await type(cash, '700');
    await type(cash, '');
    expect(server.calls).toEqual(['add 500', 'change 700', 'delete']);
  });

  it('has one line for cash, from the bank of last time', async () => {
    server.close.banks.push(bank({ id: 'b', name: 'Other' }));
    server.close.cash_bank = 'b';
    const { page, type } = await open('4');
    const fields = () =>
      [...page.querySelectorAll('input[aria-label^="Cash withdrawn"]')].map((x) =>
        x.getAttribute('aria-label')!.slice('Cash withdrawn from '.length),
      );
    expect(fields()).toEqual(['Other TWD']);
    await type('Cash withdrawn from Other TWD', '500');
    expect(server.added[0]).toMatchObject({ amount: 500, account_id: 'b' });

    // Picking another bank moves it, and cash can come from both.
    const select = page.querySelector<HTMLSelectElement>('label select')!;
    select.value = [...select.options].find((o) => o.text.trim() === 'Bank TWD')!.value;
    select.dispatchEvent(new Event('change'));
    TestBed.tick();
    await Promise.resolve();
    expect(fields()).toEqual(['Bank TWD']);
    const more = [...page.querySelectorAll('button')].find((b) =>
      b.textContent!.includes('Cash from another bank'),
    )!;
    more.click();
    TestBed.tick();
    await type('Cash withdrawn from Other TWD', '200');
    expect(fields()).toEqual(['Bank TWD', 'Other TWD']);
    expect(server.calls).toEqual(['add 500', 'change 500', 'add 200']);
  });

  it('adds cash again after its row was deleted in the form', async () => {
    const { type, refresh } = await open('4');
    const cash = 'Cash withdrawn from Bank TWD';
    await type(cash, '500');
    server.close.banks[0].cash = null;
    await refresh();
    await type(cash, '300');
    expect(server.calls).toEqual(['add 500', 'add 300']);
  });

  it('closes only from the last day, with its balances', async () => {
    // Money without a record is only shown.
    server.close.review.summary = summary(8000);
    const { close, refresh } = await open();
    expect(close.canClose()).toBe(true);
    server.close.review.balances_on = null;
    await refresh();
    expect(close.canClose()).toBe(false);
    server.close.review.balances_on = '2026-12-30';
    server.now.closing_over = false;
    await refresh();
    expect(close.canClose()).toBe(false);
    expect(close.canUpdate()).toBe(true);
  });

  it('needs every price before an update', async () => {
    server.close.review.unpriced = [{ ticker: 'AAA', name: 'A', currency: 'USD' }];
    const { close } = await open();
    expect(close.noPrices()).toEqual(['No price for AAA']);
    close.setPrice('AAA', 12);
    expect(close.canUpdate()).toBe(true);
    close.update();
    expect(server.request!.prices).toEqual({ AAA: 12 });
  });

  const buttons = (page: HTMLElement) => [
    ...page.querySelectorAll<HTMLButtonElement>('#part-update button'),
  ];
  const pressIn = (page: HTMLElement) => async (text: string) => {
    buttons(page)
      .find((b) => b.textContent!.trim() === text)!
      .click();
    TestBed.tick();
    await Promise.resolve();
  };

  it('has one button, which closes once nothing is left to update', async () => {
    const { page, refresh, type } = await open();
    const shown = () => buttons(page).map((b) => b.textContent!.trim());
    expect(shown()).toEqual(['Close December']);
    server.now.up_to_date = false; // an item or a balance changed
    await refresh();
    expect(shown()).toEqual(['Update December']);
    await pressIn(page)('Update December');
    expect(server.request).toMatchObject({ close: false });
    server.now.up_to_date = true;
    await refresh();
    expect(shown()).toEqual(['Close December']);
    // A balance that is typed but empty isn't saved, so it can't close.
    await type('Balance of Bank TWD', '');
    expect(shown()).toEqual(['Update December']);
    await type('Balance of Bank TWD', '5');
    server.now.closing_over = false;
    await refresh();
    expect(shown()).toEqual(['Update December']);
  });

  it('asks once more before it closes a month', async () => {
    const { state, page } = await open();
    const press = pressIn(page);
    await press('Close December');
    expect(state.confirming()).toBe(true);
    expect(server.request).toBeNull();
    await press('Close December for good');
    expect(server.request).toMatchObject({ month: '2026-12', close: true });
  });

  it('adds and removes cards, and keeps one with items this month', async () => {
    const card = { name: 'Visa', due: null, back: 0, total: 5, rows: [row({})] };
    server.close.cards = [card];
    const { forms, page, refresh } = await open('2');
    const has = (label: string) => !!page.querySelector(`[aria-label="${label}"]`);
    expect(has('Add a row, Visa')).toBe(true);
    forms.addCard();
    forms.dialog()!.save({ name: 'Amex' }).subscribe();
    forms.removeCard();
    const form = forms.dialog()!;
    expect(form.warn!({ name: '' })).toBeNull();
    expect(form.warn!({ name: 'Visa' })).toContain('until the month is closed');
    expect(form.warn!({ name: 'Amex' })).not.toContain('until the month is closed');
    form.save({ name: 'Visa' }).subscribe();
    expect(server.calls).toEqual(['card Amex', 'no card Visa']);
    await refresh();
    expect(page.querySelector('.bank')!.textContent).toContain('Removed');
    expect(has('Add a row, Visa')).toBe(false);
  });

  it('asks what a new tag is, and leaves one of a closed month alone', async () => {
    Object.assign(server.close.forms, {
      tags: ['Kyoto', 'House', 'Nara'],
      settled_tags: ['Kyoto', 'House'],
      trips: [
        { tag: 'Kyoto', start_date: '2026-10-01', end_date: '2026-10-03' },
        { tag: 'Nara', start_date: null, end_date: null },
      ],
    });
    const { forms } = await open('4');
    forms.editFlow(undefined, '2026-12-05', { account: bank() });
    const form = forms.dialog()!;
    const shown = (tag: string, kind?: string) => {
      const typed = { ...form.value, category: 'Travel', tag };
      const v = { ...typed, ...form.follow!('tag', typed), ...(kind ? { tag_kind: kind } : {}) };
      const keys = ['tag_kind', 'start_date'];
      return {
        value: { ...v, description: tag, amount: 5 } as Record<string, any>,
        keys: form.fields.filter((f) => keys.includes(f.key) && f.when!(v)).map((f) => f.key),
      };
    };
    expect(shown('').keys).toEqual([]);
    expect(shown('Kyoto').keys).toEqual([]);
    expect(shown('House').keys).toEqual([]);
    expect(shown('Osaka').keys).toEqual(['tag_kind', 'start_date']);
    expect(shown('Garden', 'project').keys).toEqual(['tag_kind']);

    for (const v of [shown('Kyoto'), shown('House'), shown('Garden', 'project'), shown('Osaka')]) {
      form.save(v.value).subscribe();
    }
    expect(server.calls).toEqual(['add 5', 'add 5', 'add 5', 'trip Osaka', 'add 5']);
    expect(server.added.at(-1)).toMatchObject({ tag: 'Osaka', account_id: 'a' });
    expect(server.added.at(-1)).not.toHaveProperty('tag_kind');
    // While its month is open, it can still become a project.
    forms.editFlow(row({ tag: 'Nara', amount: 5 }));
    const edit = forms.dialog()!;
    expect(edit.value['tag_kind']).toBe('trip');
    edit.save({ ...edit.value, tag_kind: 'project' }).subscribe();
    expect(server.calls.slice(-2)).toEqual(['project Nara', 'change 5']);
  });

  it('files a known name the way it was last filed', async () => {
    server.close.forms.names = [{ name: 'PX Mart', category: 'Home', spending_type: 'fixed' }];
    const { forms } = await open('4');
    forms.editFlow(undefined, '2026-12-05', { account: bank() });
    const { follow, value } = forms.dialog()!;
    const named = (description: string) => follow!('description', { ...value, description });
    expect(named(' px mart ')).toEqual({ category: 'Home', spending_type: 'fixed' });
    expect(named('PX')).toEqual({});
  });

  it('leaves the cost of a sale to the server', async () => {
    const { forms } = await open('3');
    forms.editTrade(undefined, 'USD', '2026-12-05');
    const { fields, value, save } = forms.dialog()!;
    expect(fields.some((f) => f.key === 'cost_basis')).toBe(false);
    save({ ...value, kind: 'sell', ticker: 'aaa', shares: 2, amount: 50 }).subscribe();
    expect(server.added[0]).toMatchObject({ kind: 'sell', ticker: 'AAA', shares: 2, amount: 50 });
    expect(server.added[0]).not.toHaveProperty('cost_basis');
    forms.editTrade({ ...(server.added[0] as Trade), id: 's', cost_basis: 30 });
    expect(forms.dialog()!.hint).toContain('had cost US$30.00');
  });

  it('enters a vest by its price per share, and stores the total', async () => {
    const { forms } = await open('3');
    forms.editTrade(undefined, 'USD', '2026-12-05');
    const { fields, value, save, result } = forms.dialog()!;
    const shown = (kind: string) =>
      fields.filter((f) => f.when?.({ ...value, kind }) ?? true).map((f) => f.key);
    expect(shown('vest')).toContain('price');
    expect(shown('vest')).not.toContain('amount');
    expect(shown('buy')).toContain('amount');
    expect(shown('buy')).not.toContain('price');
    const vest = { ...value, kind: 'vest', ticker: 'aaa', shares: 2.5, price: 10.25 };
    expect(result!(vest)).toBe('Total of the vest: US$25.63');
    expect(result!({ ...vest, price: null })).toBeNull();
    expect(result!({ ...vest, kind: 'buy' })).toBeNull();
    save(vest).subscribe();
    expect(server.added[0]).toMatchObject({ kind: 'vest', shares: 2.5, amount: 25.63 });
    expect(server.added[0]).not.toHaveProperty('price');
  });

  it('shows the price of a stored vest, and keeps its total unless it changes', async () => {
    const { forms } = await open('3');
    const vest = { id: 'v', date: '2026-12-05', kind: 'vest', ticker: 'AAA', currency: 'USD' };
    forms.editTrade({ ...vest, shares: 3, amount: 100.0004 } as Trade);
    const { value, save } = forms.dialog()!;
    expect(value['price']).toBe(33.333);
    save(value).subscribe();
    save({ ...value, price: 40 }).subscribe();
    save({ ...value, shares: 6 }).subscribe();
    expect(server.added.map((t) => t.amount)).toEqual([100.0004, 120, 200]);
  });

  it('loads prices again when a trade can bring back a holding', async () => {
    const { forms, store } = await open('3');
    let loads = 0;
    store.loadPrices = () => void loads++;
    const trade = { date: '2026-12-05', ticker: 'AAA', shares: 2, amount: 50, currency: 'USD' };
    const sale = { ...trade, id: 's', kind: 'sell' } as Trade;
    const add = (kind: string) => {
      forms.editTrade(undefined, 'USD', '2026-12-05');
      const { value, save } = forms.dialog()!;
      save({ ...value, ...trade, kind }).subscribe();
    };
    add('sell');
    add('dividend');
    expect(loads).toBe(0);
    add('buy');
    expect(loads).toBe(1);
    forms.editTrade(sale);
    const { value, save, remove } = forms.dialog()!;
    save({ ...value, shares: 1 }).subscribe();
    expect(loads).toBe(2);
    remove!.run().subscribe();
    expect(loads).toBe(3);
  });
});
