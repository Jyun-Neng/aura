import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { of } from 'rxjs';
import { FinanceService } from '../../services/finance.service';
import { Overview, OverviewMonth, OverviewYear } from '../../services/pages';
import { OverviewComponent } from './overview';

const month = (name: string, net: number): OverviewMonth => ({
  month: name,
  cash: net,
  securities: 0,
  loan: 0,
  net,
  put: net,
  gain: 0,
  change: 10,
  change_since_first: 10,
  bridge: [{ label: 'Income minus spending', value: 10, kind: 'part' }],
  parts: [{ name: 'Cash', value: net, share: 100, gain: null }],
});

const year = (name: string, total: number): OverviewYear => ({
  year: name,
  bridge: [{ label: 'Income minus spending', value: total, kind: 'part' }],
  passive: { total, sources: [{ name: 'Dividends', value: total }], year_before: 0 },
});

describe('Overview', () => {
  async function open() {
    const asked: string[] = [];
    const page: Overview = {
      months: [month('2026-12', 100), month('2027-01', 200)],
      has_1y: true,
      has_3y: false,
      years: [year('2026', 111), year('2027', 222)],
    };
    const now = { today: '2027-01-20', updated: { month: '2027-01', on: '20 January' } };
    const server = {
      getPage: (address: string) => {
        asked.push(address);
        return of({ now, page });
      },
    };
    TestBed.configureTestingModule({
      imports: [OverviewComponent],
      providers: [provideRouter([]), { provide: FinanceService, useValue: server }],
    });
    const fixture = TestBed.createComponent(OverviewComponent);
    await fixture.whenStable();
    const element = fixture.nativeElement as HTMLElement;
    const button = (name: string, card = '.hero') =>
      [...element.querySelectorAll<HTMLButtonElement>(card + ' button')].find(
        (b) => b.textContent!.trim() === name,
      )!;
    const press = (name: string, card?: string) => {
      button(name, card).click();
      TestBed.tick();
    };
    const text = () => element.textContent!.replace(/\s+/g, ' ');
    return { element, asked, button, press, text };
  }

  it('starts with this year, and asks for a longer range', async () => {
    const { asked, button, press, text } = await open();
    expect(asked).toEqual(['overview?range=ytd']);
    expect(text()).toContain('Net worth, January 2027');
    expect(text()).not.toContain('so far');
    expect(button('3 years').disabled).toBe(true);
    press('1 year');
    expect(asked.at(-1)).toBe('overview?range=1y');
  });

  it('follows the month picked on the chart', async () => {
    const { element, press, text } = await open();
    expect(text()).toContain('Why it changed in January 2027');
    expect(text()).toContain('Passive income in 2027NT$222');
    press('2027', '.card');
    expect(text()).toContain('Why it changed in 2027');
    const link = () => element.querySelector('a.bridge-row')!.getAttribute('href');
    expect(link()).toBe('/spending?year=2027');
    press('Dec');
    expect(text()).toContain('Why it changed in 2026');
    expect(text()).toContain('Passive income in 2026NT$111');
    press('Dec', '.card');
    expect(link()).toBe('/spending?month=2026-12');
  });
});
