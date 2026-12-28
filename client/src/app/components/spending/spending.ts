import { Component, computed, inject, input, linkedSignal, signal } from '@angular/core';
import * as model from '../../services/model';
import { Ranked, Spending } from '../../services/pages';
import { Store } from '../../services/store';
import { RevealDirective } from '../reveal';

@Component({
  selector: 'app-spending',
  imports: [RevealDirective],
  templateUrl: './spending.html',
})
export class SpendingComponent {
  readonly store = inject(Store);
  readonly types = model.SPENDING_TYPES;
  readonly monthName = model.monthName;

  // From the address, so the Overview can open the month or year it was showing.
  readonly monthParam = input<string | undefined>(undefined, { alias: 'month' });
  readonly yearParam = input<string | undefined>(undefined, { alias: 'year' });
  private readonly year = linkedSignal(
    () => this.monthParam()?.slice(0, 4) ?? this.yearParam() ?? '',
  );
  readonly page = this.store.page<Spending>(() => `spending?year=${this.year()}`);

  /** The month whose figures show under the bars, instead of the year's. */
  private readonly picked = linkedSignal(() => this.monthParam() ?? null);
  private readonly shown = computed(() =>
    this.page()!.months.find((m) => m.month === this.picked()),
  );
  readonly month = computed(() => this.shown()?.month ?? null);
  readonly totals = computed(() => this.shown() ?? this.page()!.totals);

  pickYear(year: string): void {
    this.year.set(year);
    this.picked.set(null);
  }

  /** Picking the same month again goes back to the year. */
  pick(month: string): void {
    this.picked.update((current) => (current === month ? null : month));
  }

  readonly bars = computed(() => {
    const months = this.page()!.months;
    const max = Math.max(1, ...months.map((m) => Math.max(m.income, m.spent)));
    return months.map((m) => ({
      ...m,
      incomeAt: (m.income / max) * 100,
      // Top to bottom, so fixed sits at the base.
      parts: [...model.SPENDING_TYPES]
        .reverse()
        .map((type) => ({ ...type, height: (m[type.value] / max) * 100 }))
        .filter((part) => part.height > 0),
    }));
  });

  // Flexible spending: three lines and the rest
  readonly opened = signal<string | null>(null);
  toggle(name: string): void {
    this.opened.update((current) => (current === name ? null : name));
  }

  readonly flexible = computed(() => {
    const { months, total, lines, rest } = this.page()!.flexible;
    const all = lines.map((c) => {
      const max = Math.max(1, ...c.values);
      return {
        name: c.name,
        total: c.total,
        smaller: [] as { name: string; total: number }[],
        bars: c.values.map((value, i) => ({
          month: months[i],
          height: (Math.max(value, 0) / max) * 56,
          title: `${model.monthName(months[i])} ${this.store.money(value)}`,
        })),
      };
    });
    if (rest.length) {
      const others = total - lines.reduce((sum, c) => sum + c.total, 0);
      all.push({ name: 'Everything else', total: others, smaller: rest, bars: [] });
    }
    const widest = Math.max(1, ...all.map((l) => l.total));
    return {
      total,
      lines: all.map((l) => ({
        ...l,
        width: (l.total / widest) * 100,
        share: ((l.total / total) * 100).toFixed(0) + '%',
      })),
    };
  });

  /** Every tag with rows in the year, newest first. */
  readonly openedTag = signal<string | null>(null);
  readonly tags = computed(() => {
    const name = (date: string) => model.monthName(date.slice(0, 7), 'short', true);
    return this.page()!.tags.map((t) => ({
      ...t,
      items: this.sized(t.items),
      color: t.is_trip ? '#94e2d5' : '#cba6f7',
      detail:
        `${t.rows} ${t.rows === 1 ? 'row' : 'rows'}, ${name(t.first)}` +
        (name(t.first) !== name(t.last) ? ` to ${name(t.last)}` : '') +
        (t.all_years === null ? '' : `, ${this.store.money(t.all_years)} over all years`),
    }));
  });

  toggleTag(tag: string): void {
    this.openedTag.update((current) => (current === tag ? null : tag));
  }

  readonly oneOffs = computed(() => {
    const { total, items } = this.page()!.one_offs;
    return { total, items: this.sized(items) };
  });

  /** With the width of each bar. */
  private sized(items: Ranked['items']) {
    const max = Math.max(1, ...items.map((i) => i.value));
    return items.map((i) => ({ ...i, width: (i.value / max) * 100 }));
  }
}
