import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { of } from 'rxjs';
import { FinanceService } from '../../services/finance.service';
import { Forms } from '../../services/forms';
import { Holding, Investments } from '../../services/pages';
import { InvestmentsComponent } from './investments';

const holding: Holding = {
  ticker: 'AAA',
  name: 'Triple A',
  currency: 'USD',
  shares: 5,
  cost_basis: 50,
  price: 20,
  value: 100,
  gain: 50,
  paid: 0,
  items: [
    { id: 'o', date: null, shares: 2, cost_basis: 10, imported: true, value: 40, gain: 30 },
    {
      id: 'b',
      date: '2026-12-03',
      shares: 3,
      cost_basis: 40,
      imported: false,
      value: 60,
      gain: 20,
    },
  ],
};

describe('Investments', () => {
  async function open(over: Partial<Holding> = {}, waiting_trades = false) {
    const corrected: unknown[] = [];
    const page: Investments = {
      paid_year: '2026',
      sections: [
        {
          currency: 'USD',
          cost: 50,
          market: 100,
          gain: 50,
          percent: 100,
          paid: 0,
          unpriced: [],
          holdings: [{ ...holding, ...over }],
        },
      ],
      year: '2026',
      earned: [{ label: 'Total', usd: 40, twd: null }],
      vests: [],
    };
    const now = { today: '2026-12-26', closing: '2026-12', waiting_trades };
    const server = {
      getPage: () => of({ now, page }),
      importShares: (shares: object) => of(corrected.push(shares)),
      removeImport: (id: string) => of(corrected.push(`remove ${id}`)),
      correctItem: (id: string, item: object) => of(corrected.push({ id, ...item })),
    };
    TestBed.configureTestingModule({
      imports: [InvestmentsComponent],
      providers: [provideRouter([]), { provide: FinanceService, useValue: server }],
    });
    const fixture = TestBed.createComponent(InvestmentsComponent);
    await fixture.whenStable();
    const element = fixture.nativeElement as HTMLElement;
    return { element, text: element.textContent!, corrected };
  }

  it('says that trades wait for an update', async () => {
    expect((await open()).text).not.toContain('until you update');
    TestBed.resetTestingModule();
    expect((await open({}, true)).text).toContain('until you update December');
  });

  it('opens the purchases behind a holding', async () => {
    const { element, text } = await open();
    const [button, ...others] = element.querySelectorAll('button');
    expect(others.map((x) => x.textContent!.trim())).toEqual(['Import shares']);
    expect(text).toContain('US$100');
    expect(text).not.toContain('Owned before Aura');
    button.click();
    TestBed.tick();
    const rows = [...element.querySelectorAll('tr.item th')].map((x) => x.textContent);
    expect(rows).toEqual(['Owned before Aura', '2026-12-03']);
    button.click();
    TestBed.tick();
    expect(element.querySelector('tr.item')).toBeNull();
  });

  it('shows a holding without a price at its cost', async () => {
    const { text } = await open({ price: null, value: null, gain: null });
    expect(text).toContain('no price');
  });

  it('corrects one purchase', async () => {
    const { element, corrected } = await open();
    element.querySelector('button')!.click();
    TestBed.tick();
    element.querySelectorAll<HTMLElement>('tr.item button')[1].click();
    const form = TestBed.inject(Forms).dialog()!;
    expect(form.title).toBe('Edit Triple A, 2026-12-03');
    expect(form.value).toEqual({ shares: 3, cost_basis: 40 });
    form.save({ shares: 6, cost_basis: 40 }).subscribe();
    expect(corrected).toEqual([{ id: 'b', shares: 6, cost_basis: 40 }]);
  });

  it('imports shares, and removes them again', async () => {
    const { element, corrected } = await open();
    [...element.querySelectorAll('button')].at(-1)!.click();
    const forms = TestBed.inject(Forms);
    const form = forms.dialog()!;
    const value = { ...form.value, ticker: ' bbb', name: 'B', shares: 2, cost_basis: 9 };
    const names = (v: object) => form.fields.filter((f) => f.when?.(v)).map((f) => f.key);
    expect(names(value)).toEqual(['name', 'type']);
    expect(names({ ...value, ticker: 'aaa' })).toEqual([]);
    form.save(value).subscribe();
    const shares = { ticker: 'BBB', currency: 'USD', shares: 2, cost_basis: 9 };
    expect(corrected).toEqual([{ ...shares, name: 'B', type: 'stock' }]);

    forms.correctItem(holding, holding.items[1]);
    expect(forms.dialog()!.remove).toBeUndefined();
    forms.correctItem(holding, holding.items[0]);
    forms.dialog()!.remove!.run().subscribe();
    expect(corrected[1]).toBe('remove o');
  });
});
