import { CashFlow } from './finance.service';
import * as m from './model';

describe('model', () => {
  it('writes months and days out', () => {
    expect(m.monthName('2026-12')).toBe('December');
    expect(m.monthName('2026-12', 'short', true)).toBe('Dec 2026');
    expect(m.shortDay('2026-11-10')).toBe('10 Nov');
    expect(m.dayName('2026-12-02')).toBe('2 December');
  });

  it('shows both dates of a card purchase', () => {
    const bought = (purchase_date: string, step: CashFlow['step'] = 'cards') =>
      m.whenOf({ date: '2026-02-11', purchase_date, step } as CashFlow);
    expect(bought('2026-01-05')).toBe('Bought 5 Jan, paid 11 Feb');
    expect(bought('')).toBe('Paid 11 Feb');
    expect(bought('', 'banks')).toBe('2026-02-11');
  });
});
