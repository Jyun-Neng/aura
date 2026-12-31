// Names, dates and lists the pages share. The figures come from the server.
import { CashFlow, SpendingType } from './finance.service';

export const INFLOW_CATEGORIES = [
  'Salary',
  'Bonus',
  'Interest Income',
  'Cashback Rewards',
  'Other Income',
];

export const OUTFLOW_CATEGORIES = [
  'Loan Amortizations',
  'Fixed Deductions',
  'Food & Dining',
  'Home',
  'Transportation',
  'Travel',
  'Entertainment',
  'Children',
  'Medical',
  'Pet Supplies',
  'Daily Living',
  'Subscriptions',
  'Insurance',
  'Gifts',
  'Taxation',
  'Other Expense',
];

/** The type a new row gets from its category. The server uses the same list. */
export const defaultType = (category: string): SpendingType =>
  ['Loan Amortizations', 'Fixed Deductions', 'Taxation', 'Insurance', 'Subscriptions'].includes(
    category,
  )
    ? 'fixed'
    : 'flexible';

export const SPENDING_TYPES: { value: SpendingType; label: string; color: string }[] = [
  { value: 'fixed', label: 'Fixed', color: '#89b4fa' },
  { value: 'flexible', label: 'Flexible', color: '#fab387' },
  { value: 'one_off', label: 'One-off', color: '#cba6f7' },
];

/** What a payslip holds. */
export const PAYCHECK_CATEGORIES = ['Salary', 'Bonus', 'Other Income', 'Fixed Deductions'];

export const cents = (amount: number): number => Math.round(amount * 100) / 100;

/** The shortest price per share that gives this total, to the cent. */
export function pricePerShare(total: number, shares: number): number {
  for (let digits = 2; digits < 8; digits++) {
    const price = Number((total / shares).toFixed(digits));
    if (cents(price * shares) === cents(total)) return price;
  }
  return total / shares;
}

export function monthName(month: string, style: 'short' | 'long' = 'long', year = false): string {
  const [y, m] = month.split('-').map(Number);
  return new Date(y, m - 1).toLocaleDateString('en-US', {
    month: style,
    year: year ? 'numeric' : undefined,
  });
}

export function isoDate(date: Date): string {
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

/** "2026-11-10" as "10 Nov". */
export const shortDay = (date: string): string =>
  `${Number(date.slice(8, 10))} ${monthName(date.slice(0, 7), 'short')}`;

/** When a card purchase was bought and paid; for anything else, its date. */
export function whenOf(row: CashFlow): string {
  if (row.step !== 'cards') return row.date;
  const paid = `aid ${shortDay(row.date)}`;
  return row.purchase_date ? `Bought ${shortDay(row.purchase_date)}, p${paid}` : `P${paid}`;
}

/** "2026-12-12" as "12 December". */
export const dayName = (date: string): string =>
  `${Number(date.slice(8, 10))} ${monthName(date.slice(0, 7))}`;
