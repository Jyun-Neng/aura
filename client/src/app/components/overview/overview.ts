import { Component, computed, inject, signal } from '@angular/core';
import { NgTemplateOutlet } from '@angular/common';
import { RouterLink } from '@angular/router';
import * as model from '../../services/model';
import { Overview, Range } from '../../services/pages';
import { Store } from '../../services/store';
import { RevealDirective } from '../reveal';

const CHART_HEIGHT = 220;

@Component({
  selector: 'app-overview',
  imports: [NgTemplateOutlet, RouterLink, RevealDirective],
  templateUrl: './overview.html',
})
export class OverviewComponent {
  readonly store = inject(Store);
  readonly monthName = model.monthName;
  readonly height = CHART_HEIGHT;

  readonly range = signal<Range>('ytd');
  readonly page = this.store.page<Overview>(() => `overview?range=${this.range()}`);
  readonly points = computed(() => this.page()?.months ?? []);
  private readonly picked = signal<string | null>(null);
  /** Whether the bridge shows the picked month's whole year. */
  readonly wholeYear = signal(false);

  readonly index = computed(() => {
    const at = this.points().findIndex((p) => p.month === this.picked());
    return at < 0 ? this.points().length - 1 : at;
  });
  readonly point = computed(() => this.points()[this.index()]);
  /** The year of the picked month. */
  readonly year = computed(() => {
    const year = this.point().month.slice(0, 4);
    return this.page()!.years.find((y) => y.year === year)!;
  });

  /** A longer range waits until it has more to show. */
  readonly ranges = computed(() => {
    const { has_1y, has_3y } = this.page()!;
    const all: { value: Range; label: string; short: boolean }[] = [
      { value: 'ytd', label: 'YTD', short: false },
      { value: '1y', label: '1 year', short: !has_1y },
      { value: '3y', label: '3 years', short: !has_3y },
    ];
    return all;
  });

  /** Under the chart. A long one names each third month, and January by its year. */
  readonly labels = computed(() => {
    const months = this.points().map((p) => p.month);
    return months.map((m) => {
      if (months.length <= 13) return model.monthName(m, 'short');
      if (m.endsWith('-01')) return m.slice(0, 4);
      return Number(m.slice(5)) % 3 === 1 ? model.monthName(m, 'short') : '';
    });
  });

  pick(month: string): void {
    this.picked.set(month);
  }

  /** Cash or investments, as a share of both. */
  share(name: string): string {
    const share = this.point().parts.find((p) => p.name === name)?.share;
    return `${(share ?? 0).toFixed(share ? 1 : 0)}%`;
  }

  // Trend chart: straight lines, because nothing is known between two months.
  readonly chart = computed(() => {
    const points = this.points();
    const values = points.flatMap((p) => [p.net, p.put]);
    const low = Math.min(0, ...values);
    const high = Math.max(1, ...values) * 1.08;
    const y = (value: number) => CHART_HEIGHT * (1 - (value - low) / (high - low));
    const x = (i: number) => ((i + 0.5) / points.length) * 1000;
    const line = (key: 'net' | 'put') =>
      points.map((p, i) => `${x(i).toFixed(1)} ${y(p[key]).toFixed(1)}`);
    const step = this.niceStep((high - low) / 3);
    const grid = [];
    for (let v = Math.ceil(low / step) * step; v < high; v += step) {
      if (v !== 0) grid.push({ top: y(v), label: this.compact(v) });
    }
    const net = line('net');
    // The stretch to a month that isn't closed is dashed.
    const done = net.slice(0, points.filter((p) => !this.store.isOpen(p.month)).length);
    const put = line('put');
    const picked = this.point();
    return {
      net: done.length ? 'M' + done.join('L') : '',
      netSoFar:
        done.length < net.length ? 'M' + net.slice(Math.max(done.length - 1, 0)).join('L') : '',
      put: 'M' + put.join('L'),
      gap: 'M' + net.join('L') + 'L' + [...put].reverse().join('L') + 'Z',
      grid,
      left: x(this.index()) / 10,
      netTop: y(picked.net),
      putTop: y(picked.put),
      gapTop: Math.min(y(picked.net), y(picked.put)),
      gapHeight: Math.abs(y(picked.net) - y(picked.put)),
      labelTop: (y(picked.net) + y(picked.put)) / 2,
    };
  });

  readonly abs = Math.abs;

  private niceStep(rough: number): number {
    const power = 10 ** Math.floor(Math.log10(rough));
    return ([1, 2, 5, 10].find((n) => n * power >= rough) ?? 10) * power;
  }

  private compact(value: number): string {
    return value.toLocaleString('en-US', { notation: 'compact', maximumFractionDigits: 1 });
  }

  // Bridge chart
  readonly bridge = computed(() => {
    const rows = this.wholeYear() ? this.year().bridge : this.point().bridge;
    let at = 0;
    const bars = rows.map((row) => {
      const start = row.kind === 'total' ? 0 : at;
      const end = start + row.value;
      at = end;
      return { ...row, from: Math.min(start, end), to: Math.max(start, end) };
    });
    const low = Math.min(0, ...bars.map((b) => b.from));
    const span = Math.max(0, ...bars.map((b) => b.to)) - low || 1;
    return bars.map((b) => ({
      ...b,
      // The row that opens Spending, on the picked month
      opens: b.label === 'Income minus spending',
      left: ((b.from - low) / span) * 100,
      width: ((b.to - b.from) / span) * 100,
      zero: (-low / span) * 100,
      color:
        b.kind === 'total'
          ? '#a6adc8'
          : b.kind === 'unexplained'
            ? '#f9e2af'
            : b.value < 0
              ? '#fab387'
              : '#89b4fa',
    }));
  });

  // Cash and investments at market value, in the picked month
  readonly split = computed(() => {
    const colors = ['#a6e3a1', '', '#89b4fa', '#fab387'];
    const rows = this.point().parts.map((p, i) => ({ ...p, color: colors[i] }));
    return { rows, bar: rows.filter((r) => r.color && r.value > 0) };
  });

  // Passive income of the picked month's whole year
  readonly passive = computed(() => {
    const colors = ['#b4befe', '#fab387', '#a6e3a1'];
    const { sources, ...rest } = this.year().passive;
    return { ...rest, sources: sources.map((s, i) => ({ ...s, color: colors[i] })) };
  });
}
