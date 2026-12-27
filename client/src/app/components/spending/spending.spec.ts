import { TestBed } from '@angular/core/testing';
import { of } from 'rxjs';
import { FinanceService } from '../../services/finance.service';
import { Spending } from '../../services/pages';
import { SpendingComponent } from './spending';

const totals = (income: number) => ({ income, fixed: 0, flexible: 0, one_off: 0, left: income });

const page = (year: string): Spending => ({
  year,
  years: ['2026', '2027'],
  totals: totals(300),
  months: [
    { month: `${year}-01`, spent: 0, ...totals(100) },
    { month: `${year}-02`, spent: 0, ...totals(200) },
  ],
  flexible: { months: [], total: 0, lines: [], rest: [] },
  tags: [
    {
      tag: 'Osaka',
      is_trip: true,
      rows: 1,
      first: `${year}-01-05`,
      last: `${year}-01-05`,
      all_years: 900,
      total: 400,
      items: [],
    },
  ],
  one_offs: { total: 0, items: [] },
});

describe('Spending', () => {
  async function open(month?: string) {
    const asked: string[] = [];
    const server = {
      getPage: (address: string) => {
        asked.push(address);
        return of({ now: {}, page: page(address.split('=')[1] || '2027') });
      },
    };
    TestBed.configureTestingModule({
      imports: [SpendingComponent],
      providers: [{ provide: FinanceService, useValue: server }],
    });
    const fixture = TestBed.createComponent(SpendingComponent);
    fixture.componentRef.setInput('month', month);
    await fixture.whenStable();
    const element = fixture.nativeElement as HTMLElement;
    const press = (name: string) => {
      const all = [...element.querySelectorAll('button')];
      all.find((b) => b.textContent!.trim() === name)!.click();
      TestBed.tick();
    };
    const text = () => element.textContent!.replace(/\s+/g, ' ');
    return { asked, press, text };
  }

  it('shows the newest year, and another one when picked', async () => {
    const { asked, press, text } = await open();
    expect(text()).toContain('Income in 2027NT$300');
    expect(text()).toContain('1 row, Jan 2027, NT$900 over all years');
    press('2026');
    expect(asked.at(-1)).toBe('spending?year=2026');
    expect(text()).toContain('Trips and projects in 2026');
  });

  it('shows one month, and the year again', async () => {
    const { asked, press, text } = await open();
    press('Feb');
    expect(text()).toContain('Income in FebNT$200');
    press('Feb');
    expect(text()).toContain('Income in 2027NT$300');
    expect(asked.length).toBe(1);
  });

  it('opens the month that Overview was showing', async () => {
    const { asked, text } = await open('2026-01');
    expect(asked).toEqual(['spending?year=2026']);
    expect(text()).toContain('Income in JanNT$100');
  });
});
