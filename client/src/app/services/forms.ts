import { Injectable, computed, inject, signal } from '@angular/core';
import { Observable, concat, last, map, tap } from 'rxjs';
import {
  BankAccount,
  CashFlow,
  Currency,
  HoldingItem,
  Step,
  Trade,
  TradeKind,
} from './finance.service';
import * as model from './model';
import { Close, Holding, Item } from './pages';
import { Store } from './store';

export interface Field {
  key: string;
  label: string | ((value: Record<string, any>) => string);
  type: 'text' | 'number' | 'date' | 'select';
  options?: { value: string; label: string }[]; // for text, only suggestions
  placeholder?: string;
  optional?: boolean | ((value: Record<string, any>) => boolean);
  when?: (value: Record<string, any>) => boolean;
}

export interface FormDialog {
  title: string;
  hint?: string;
  fields: Field[];
  value: Record<string, any>;
  /** Other fields to change when one field changes. */
  follow?: (key: string, value: Record<string, any>) => Record<string, any>;
  save: (value: any) => Observable<unknown>;
  /** Fields kept for the next one: the form stays open after saving. */
  keep?: string[];
  /** What the button says, when it isn't "Save". */
  action?: string;
  /** A figure worked out from the fields, shown below them. */
  result?: (value: Record<string, any>) => string | null;
  /** What to say before it is saved. It can still be saved. */
  warn?: (value: Record<string, any>) => string | null;
  remove?: { label: string; confirm: string; run: () => Observable<unknown> };
}

/** Every form that adds, changes or deletes something. One dialog shows them all. */
@Injectable({ providedIn: 'root' })
export class Forms {
  private readonly store = inject(Store);
  readonly dialog = signal<FormDialog | null>(null);
  /** Month close, once it is open: what the forms offer to pick from. */
  readonly page = signal<Close | null>(null);
  private readonly known = computed(() => this.page()?.forms);
  private readonly banks = computed(() => this.page()?.banks ?? []);

  private static currencies = [
    { value: 'TWD', label: 'TWD (NT$)' },
    { value: 'USD', label: 'USD (US$)' },
  ];
  private static types = model.SPENDING_TYPES.map(({ value, label }) => ({ value, label }));
  private static steps = [
    { value: 'paycheck', label: 'Paycheck' },
    { value: 'cards', label: 'Cards' },
    { value: 'banks', label: 'Banks' },
  ];
  private static categories = [...model.OUTFLOW_CATEGORIES, ...model.INFLOW_CATEGORIES].map(
    (c) => ({ value: c, label: c }),
  );

  /** The currency and usual name of a holding's dividends. */
  private dividendOf(ticker: string): { currency?: Currency; note?: string } {
    const wanted = ticker.trim().toUpperCase();
    const same = (x: { ticker: string }) => x.ticker.toUpperCase() === wanted;
    const holding = this.known()?.securities.find(same);
    const newest = this.known()?.dividends.find(same);
    const note = newest?.note || (holding && `${holding.name} Dividend`);
    return {
      ...(holding || newest ? { currency: (holding ?? newest)!.currency } : {}),
      ...(note ? { note } : {}),
    };
  }

  private static isOutflow = (v: Record<string, any>) =>
    model.OUTFLOW_CATEGORIES.includes(v['category']);

  private static withDirection<T extends { category: string }>(value: T) {
    const inflow = model.INFLOW_CATEGORIES.includes(value.category);
    return {
      ...value,
      type: inflow ? ('inflow' as const) : ('outflow' as const),
      ...(inflow ? { spending_type: null } : {}),
    };
  }

  /** What the form shows for a tag: whether it is a trip, and its days. */
  private aboutTag(tag: string) {
    const trip = this.known()?.trips.find((t) => t.tag === tag.trim());
    const project = !trip && !!this.known()?.tags.includes(tag.trim());
    return {
      tag_kind: project ? 'project' : 'trip',
      start_date: trip?.start_date ?? '',
      end_date: trip?.end_date ?? '',
    };
  }
  /** Saves what `aboutTag` showed, if it was changed. */
  private saveTag(tag: string, about: ReturnType<Forms['aboutTag']>): Observable<unknown>[] {
    const before = this.aboutTag(tag);
    const known = !!this.known()?.trips.some((t) => t.tag === tag);
    if (about.tag_kind === 'project') return known ? [this.store.api.deleteTrip(tag)] : [];
    const same = known && JSON.stringify(about) === JSON.stringify(before);
    const { start_date, end_date } = about;
    return same
      ? []
      : [
          this.store.api.saveTrip({
            tag,
            start_date: start_date || null,
            end_date: end_date || null,
          }),
        ];
  }

  editItem(item: Item): void {
    if (item.trade) this.editTrade(item.trade);
    else this.editFlow(item);
  }

  /** Changes a row, or adds one from Month close, under a card or an account. */
  editFlow(
    flow?: CashFlow,
    date = this.store.now().closing_day,
    { account, card, paycheck }: { account?: BankAccount; card?: string; paycheck?: boolean } = {},
  ): void {
    const under = account?.name ?? card ?? (paycheck ? 'Paycheck' : undefined);
    const outflow = Forms.isOutflow;
    // A row with its own field, such as cash withdrawn, already has its bank.
    const picksBank = !!flow && !(flow.cash_withdrawn && flow.account_id);
    const tagged = (v: Record<string, any>) => !paycheck && outflow(v) && !!v['tag']?.trim();
    const settled = (v: Record<string, any>) =>
      !!this.known()?.settled_tags.includes(v['tag']?.trim());
    const dated = (v: Record<string, any>) =>
      tagged(v) && v['tag_kind'] === 'trip' && (!settled(v) || !this.aboutTag(v['tag']).start_date);
    const step: Step = flow?.step ?? (card ? 'cards' : paycheck ? 'paycheck' : 'banks');
    const first = paycheck ? 'Salary' : 'Daily Living';
    const choices = paycheck
      ? Forms.categories.filter((c) => model.PAYCHECK_CATEGORIES.includes(c.value))
      : card && !flow
        ? Forms.categories.filter(
            (c) =>
              model.OUTFLOW_CATEGORIES.includes(c.value) ||
              ['Cashback Rewards', 'Other Income'].includes(c.value),
          )
        : Forms.categories;
    this.dialog.set({
      title: flow ? 'Edit row' : under ? `Add a row, ${under}` : 'Add a row',
      hint: flow
        ? undefined
        : card
          ? `Counts as ${model.monthName(date.slice(0, 7))} spending, when the bill is paid. Add a foreign fee to its purchase. For cashback, pick Cashback Rewards.`
          : paycheck
            ? 'Pay or a deduction, as on your payslip. For a deduction, pick Fixed Deductions.'
            : 'Money in or out that no other step has.',
      keep: flow ? undefined : ['date', 'currency', 'purchase_date'],
      fields: [
        {
          key: 'purchase_date',
          label: 'Bought on, as printed on the bill',
          type: 'date',
          // Cashback and older rows may have none.
          optional: (v) => !!flow || v['category'] === 'Cashback Rewards',
          when: (v) => !!card || v['step'] === 'cards' || !!v['payment_source'],
        },
        {
          key: 'date',
          label: (v) => (v['step'] === 'cards' || v['payment_source'] ? 'Bill paid on' : 'Date'),
          type: 'date',
          when: () => !card,
        },
        {
          key: 'description',
          label: 'Description',
          type: 'text',
          options: flow
            ? undefined
            : this.known()?.names.map(({ name }) => ({ value: name, label: name })),
        },
        { key: 'amount', label: 'Amount', type: 'number' },
        { key: 'currency', label: 'Currency', type: 'select', options: Forms.currencies },
        { key: 'category', label: 'Category', type: 'select', options: choices },
        {
          key: 'spending_type',
          label: 'Type',
          type: 'select',
          options: Forms.types,
          when: (v) => !paycheck && outflow(v),
        },
        {
          key: 'tag',
          label: 'Tag (optional)',
          type: 'text',
          optional: true,
          placeholder: 'A trip or project',
          options: this.known()?.tags.map((t) => ({ value: t, label: t })),
          when: (v) => !paycheck && outflow(v),
        },
        {
          key: 'tag_kind',
          label: 'The tag is a',
          type: 'select',
          options: [
            { value: 'trip', label: 'Trip' },
            { value: 'project', label: 'Project' },
          ],
          when: (v) => tagged(v) && !settled(v),
        },
        {
          key: 'start_date',
          label: 'First day of the trip (optional)',
          type: 'date',
          optional: true,
          when: dated,
        },
        {
          key: 'end_date',
          label: 'Last day of the trip (optional)',
          type: 'date',
          optional: true,
          when: dated,
        },
        {
          key: 'payment_source',
          label: 'Card (optional)',
          type: 'select',
          optional: true,
          options: [
            { value: '', label: 'None' },
            ...[
              ...new Set([
                ...(this.known()?.cards ?? []),
                ...(flow?.payment_source ? [flow.payment_source] : []),
              ]),
            ].map((c) => ({ value: c, label: c })),
          ],
          when: () => !!flow,
        },
        {
          key: 'step',
          label: 'Step in Month close',
          type: 'select',
          options: Forms.steps,
          when: (v) => !!flow && !v['payment_source'],
        },
        {
          key: 'account_id',
          label: 'Bank',
          type: 'select',
          optional: true,
          options: [
            { value: '', label: 'Not set' },
            ...this.banks().map((a) => ({
              value: a.id!,
              label: `${a.name} ${a.currency}`,
            })),
          ],
          when: (v) => picksBank && v['step'] === 'banks' && !v['payment_source'],
        },
      ],
      value: {
        date,
        description: '',
        amount: null,
        currency: account?.currency ?? 'TWD',
        category: first,
        ...flow,
        step,
        purchase_date: flow?.purchase_date ?? '',
        spending_type: flow?.spending_type ?? model.defaultType(first),
        tag: flow?.tag ?? '',
        payment_source: flow?.payment_source ?? card ?? '',
        account_id: flow?.account_id ?? '',
        ...this.aboutTag(flow?.tag ?? ''),
      },
      follow: (key, v) => {
        if (key === 'tag') return this.aboutTag(v['tag'] ?? '');
        if (key === 'category') return { spending_type: model.defaultType(v['category']) };
        // A name used before brings back how it was last filed.
        const named = String(v['description'] ?? '')
          .trim()
          .toLowerCase();
        const last =
          key === 'description' &&
          !flow &&
          this.known()?.names.find((n) => n.name.toLowerCase() === named);
        return last && choices.some((c) => c.value === last.category)
          ? { category: last.category, spending_type: last.spending_type }
          : {};
      },
      save: ({ tag_kind, start_date, end_date, ...value }) => {
        const row = Forms.withDirection(value as CashFlow);
        const tag = tagged(row) ? row.tag!.trim() : '';
        const about = { tag_kind, start_date, end_date };
        return concat(
          ...(tag ? this.saveTag(tag, about) : []),
          flow
            ? this.store.api.updateCashFlow(flow.id!, { ...row, tag })
            : this.store.api.createCashFlow({
                ...row,
                tag,
                account_id: account?.id,
              }),
        ).pipe(last());
      },
      remove: flow && {
        label: 'Delete row',
        confirm: `Delete ${flow.description}? This can't be undone.`,
        run: () => this.store.api.deleteCashFlow(flow.id!),
      },
    });
  }

  static readonly tradeKinds: { value: TradeKind; label: string }[] = [
    { value: 'buy', label: 'Bought' },
    { value: 'sell', label: 'Sold' },
    { value: 'vest', label: 'Stock vested' },
    { value: 'option_premium', label: 'Option premium' },
    { value: 'dividend', label: 'Dividend or fund payout' },
  ];
  private static holdingTypes = [
    { value: 'stock', label: 'Stock' },
    { value: 'etf', label: 'ETF' },
    { value: 'fund', label: 'Fund' },
  ];

  /** Changes a trade, or records one. */
  editTrade(trade?: Trade, currency: Currency = 'USD', date = this.store.now().closing_day): void {
    const dividend = (v: Record<string, any>) => v['kind'] === 'dividend';
    const units = (v: Record<string, any>) => v['kind'] !== 'option_premium' && !dividend(v);
    const vest = (v: Record<string, any>) => v['kind'] === 'vest';
    // A vest is entered by its price per share, but stored with its total.
    const price = trade?.shares ? model.pricePerShare(trade.amount, trade.shares) : null;
    const total = (v: Record<string, any>): number =>
      trade && v['price'] === price && v['shares'] === trade.shares
        ? trade.amount
        : model.cents(v['price'] * v['shares']);
    // The first trade of a ticker also creates its holding.
    const isNew = (v: Record<string, any>) => {
      const ticker = String(v['ticker'] ?? '')
        .trim()
        .toUpperCase();
      return (
        ['buy', 'vest'].includes(v['kind']) &&
        !!ticker &&
        !this.known()?.securities.some(
          (h) => h.ticker.toUpperCase() === ticker && h.currency === v['currency'],
        )
      );
    };
    // Only what the form showed: the server works out the rest.
    const tidy = (value: Record<string, any>): Trade => ({
      date: value['date'],
      kind: value['kind'],
      ticker: value['ticker'].trim().toUpperCase(),
      currency: value['currency'],
      shares: units(value) ? value['shares'] : 0,
      amount: vest(value) ? total(value) : value['amount'],
      note: value['note'],
      ...(isNew(value) ? { name: value['name'], holding_type: value['holding_type'] } : {}),
    });
    // A new holding needs its price, and so does one that a changed or deleted sale brings back.
    const newPrices = tap(() => this.store.loadPrices());
    const undone =
      trade?.kind === 'sell'
        ? ' Its units and cost are then as they were before the sale, without later corrections.'
        : '';
    this.dialog.set({
      title: trade ? 'Edit trade' : 'Record a trade or dividend',
      hint:
        trade?.kind === 'sell'
          ? `The units you sold had cost ${this.store.exact(trade.cost_basis ?? 0, trade.currency)}. ` +
            'Aura takes the oldest units first. If you change this sale, corrections you made to ' +
            'its holding after it are undone.'
          : 'The holding changes when you update the month. A sale takes the oldest units first. ' +
            'For a dividend, ' +
            'enter the amount paid into your account, after tax and fees.',
      fields: [
        { key: 'kind', label: 'What happened', type: 'select', options: Forms.tradeKinds },
        { key: 'date', label: 'Date', type: 'date' },
        {
          key: 'ticker',
          label: 'Ticker',
          type: 'text',
          options: this.known()?.securities.map((h) => ({ value: h.ticker, label: h.name })),
        },
        { key: 'currency', label: 'Currency', type: 'select', options: Forms.currencies },
        { key: 'name', label: 'Name of the new holding', type: 'text', when: isNew },
        {
          key: 'holding_type',
          label: 'Kind',
          type: 'select',
          options: Forms.holdingTypes,
          when: isNew,
        },
        {
          key: 'shares',
          label: (v) => (vest(v) ? 'Units you kept' : 'Units'),
          type: 'number',
          when: units,
        },
        { key: 'price', label: 'Vest price per share', type: 'number', when: vest },
        {
          key: 'amount',
          label: (v) =>
            v['kind'] === 'buy'
              ? 'Total paid'
              : dividend(v)
                ? 'Amount received, after tax and fees'
                : 'Total received',
          type: 'number',
          when: (v) => !vest(v),
        },
        {
          key: 'note',
          label: (v) => (dividend(v) ? 'Name' : 'Note'),
          type: 'text',
          optional: true,
        },
      ],
      value: {
        kind: 'buy',
        date,
        ticker: '',
        shares: null,
        price,
        amount: null,
        currency,
        name: '',
        holding_type: 'stock',
        ...trade,
        note: trade?.note ?? '',
      },
      result: (v) =>
        vest(v) && v['shares'] > 0 && v['price'] > 0
          ? `Total of the vest: ${this.store.exact(total(v), v['currency'])}`
          : null,
      follow: (key, v) => {
        if (trade || !['kind', 'ticker'].includes(key)) return {};
        if (dividend(v)) return { note: '', ...this.dividendOf(String(v['ticker'])) };
        return key === 'kind' ? { note: '' } : {};
      },
      save: (value) => {
        const body = tidy(value);
        const action: Observable<unknown> = trade
          ? this.store.api.updateTrade(trade.id!, body)
          : this.store.api.createTrade(body);
        return trade || ['buy', 'vest'].includes(body.kind) ? action.pipe(newPrices) : action;
      },
      remove: trade && {
        label: 'Delete trade',
        confirm: !units(trade)
          ? `Delete this ${trade.ticker} trade? This can't be undone.`
          : `Delete this ${trade.ticker} trade? The next update takes it back out of the holding.${undone} This can't be undone.`,
        run: () => this.store.api.deleteTrade(trade.id!).pipe(newPrices),
      },
    });
  }

  /** Imports shares owned before Aura. `held` are the holdings there are already. */
  importShares(held: Pick<Holding, 'ticker' | 'currency'>[], currency: Currency = 'USD'): void {
    const tickerOf = (v: Record<string, any>) =>
      String(v['ticker'] ?? '')
        .trim()
        .toUpperCase();
    const isNew = (v: Record<string, any>) =>
      !!tickerOf(v) &&
      !held.some((h) => h.ticker.toUpperCase() === tickerOf(v) && h.currency === v['currency']);
    this.dialog.set({
      title: 'Import shares you already own',
      hint:
        'For what you owned before Aura. It shows on every tab at once. ' +
        'Enter purchases in Month close.',
      fields: [
        { key: 'ticker', label: 'Ticker', type: 'text' },
        { key: 'currency', label: 'Currency', type: 'select', options: Forms.currencies },
        { key: 'name', label: 'Name', type: 'text', when: isNew },
        {
          key: 'type',
          label: 'Kind',
          type: 'select',
          options: Forms.holdingTypes,
          when: isNew,
        },
        { key: 'shares', label: 'Units', type: 'number' },
        { key: 'cost_basis', label: 'What they cost in total', type: 'number' },
      ],
      value: {
        ticker: '',
        currency,
        name: '',
        type: 'stock',
        shares: null,
        cost_basis: null,
      },
      action: 'Import',
      save: (v) =>
        this.store.api.importShares({
          ticker: tickerOf(v),
          currency: v['currency'],
          shares: v['shares'],
          cost_basis: v['cost_basis'],
          ...(isNew(v) ? { name: v['name'], type: v['type'] } : {}),
        }),
    });
  }

  /** Corrects the units and cost of one purchase, vest or import that is held. */
  correctItem(
    holding: Pick<Holding, 'name' | 'currency'>,
    item: HoldingItem & { imported: boolean },
  ): void {
    this.dialog.set({
      title: `Edit ${holding.name}, ${item.date ?? 'owned before Aura'}`,
      hint:
        'Use this for a split, a stock dividend or a wrong cost. It shows on every tab at once. ' +
        (item.date
          ? ''
          : 'After a sale this month, enter the cost that is left: the cost and gain of the sale ' +
            'follow. ') +
        'Enter purchases and sales in Month close.',
      fields: [
        { key: 'shares', label: 'Units', type: 'number' },
        { key: 'cost_basis', label: `Total cost, ${holding.currency}`, type: 'number' },
      ],
      // Without the tiny remainders that sales leave behind.
      value: {
        shares: Number(item.shares.toFixed(6)),
        cost_basis: Number(item.cost_basis.toFixed(2)),
      },
      save: ({ shares, cost_basis }) =>
        this.store.api.correctItem(item.id!, { shares, cost_basis }),
      remove: item.imported
        ? {
            label: 'Remove import',
            confirm: `Take these units of ${holding.name} out again? This can't be undone.`,
            run: () => this.store.api.removeImport(item.id!),
          }
        : undefined,
    });
  }

  addCard(): void {
    this.dialog.set({
      title: 'Add a card',
      fields: [{ key: 'name', label: 'Name', type: 'text' }],
      value: { name: '' },
      save: ({ name }) => this.store.api.createCard(name),
    });
  }

  removeCard(): void {
    this.dialog.set({
      title: 'Remove a card',
      fields: [
        {
          key: 'name',
          label: 'Card',
          type: 'select',
          options: [
            { value: '', label: 'Pick a card' },
            ...(this.known()?.cards ?? []).map((name) => ({ value: name, label: name })),
          ],
        },
      ],
      value: { name: '' },
      warn: ({ name }) => {
        if (!name) return null;
        const items = this.page()?.cards.find((c) => c.name === name)?.rows.length;
        return (
          'Its items stay, also in past months.' +
          (items ? ' It stays in this step until the month is closed, because it has items.' : '')
        );
      },
      action: 'Remove card',
      save: ({ name }) => this.store.api.deleteCard(name),
    });
  }

  addBank(): void {
    this.dialog.set({
      title: 'Add a bank',
      fields: [
        { key: 'name', label: 'Name', type: 'text' },
        { key: 'currency', label: 'Currency', type: 'select', options: Forms.currencies },
        { key: 'balance', label: 'Balance', type: 'number' },
      ],
      value: { name: '', currency: 'TWD', balance: null },
      save: (value) => this.store.api.createBankAccount(value),
    });
  }

  deleteBank(): void {
    this.dialog.set({
      title: 'Delete a bank',
      fields: [
        {
          key: 'id',
          label: 'Bank',
          type: 'select',
          options: [
            { value: '', label: 'Pick a bank' },
            ...this.banks().map((a) => ({
              value: a.id!,
              label: `${a.name} ${a.currency}`,
            })),
          ],
        },
      ],
      value: { id: '' },
      warn: ({ id }) => {
        const bank = this.banks().find((a) => a.id === id);
        if (!bank) return null;
        const items = bank.rows.length + (bank.cash ? 1 : 0);
        return (
          `This can't be undone. Its balance, ${this.store.exact(bank.balance, bank.currency)}, ` +
          'leaves your cash. Past months keep it.' +
          (items ? ` Its items stay, and ask which bank they belong to.` : '')
        );
      },
      action: 'Delete bank',
      save: ({ id }) => this.store.api.deleteBankAccount(id),
    });
  }

  addLoan(): void {
    this.dialog.set({
      title: 'Add a loan',
      hint: 'Leave the mortgage out: Aura leaves out the home value too.',
      fields: [
        { key: 'name', label: 'Name', type: 'text' },
        { key: 'balance', label: 'Left to pay, NT$', type: 'number' },
      ],
      value: { name: 'Personal Loan', balance: null },
      save: (value) =>
        this.store.api.createLoan({
          ...value,
          currency: 'TWD',
          updated_date: this.store.now().closing_day,
        }),
    });
  }
}
