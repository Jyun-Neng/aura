import { Component, computed, inject, signal } from '@angular/core';
import { RouterLink } from '@angular/router';
import * as model from '../../services/model';
import { Found, HistoryMonth } from '../../services/pages';
import { Store } from '../../services/store';
import { HistoryRowComponent } from './history-row';
import { OpenedMonthComponent } from './opened-month';
import { RevealDirective } from '../reveal';

/** Looking back, month by month. Nothing is changed here. */
@Component({
  selector: 'app-history',
  imports: [RouterLink, HistoryRowComponent, OpenedMonthComponent, RevealDirective],
  templateUrl: './history.html',
})
export class HistoryComponent {
  readonly store = inject(Store);
  readonly monthName = model.monthName;

  readonly query = signal('');
  private readonly opened = signal<string[]>([]);
  isOpen(month: string): boolean {
    return this.opened().includes(month);
  }
  toggle(month: string): void {
    this.opened.update((all) =>
      all.includes(month) ? all.filter((m) => m !== month) : [...all, month],
    );
  }

  private readonly months = this.store.page<HistoryMonth[]>(() => 'history');
  /** One group per year, newest first. */
  readonly years = computed(() => {
    const months = this.months() ?? [];
    return [...new Set(months.map((m) => m.month.slice(0, 4)))].map((year) => ({
      year,
      months: months.filter((m) => m.month.startsWith(year)),
    }));
  });
  readonly loaded = computed(() => this.months() !== null);

  /** Found items of every month, newest first; null while nothing is typed. */
  readonly found = this.store.page<Found>(() => {
    const words = this.query().trim();
    return words ? `search?q=${encodeURIComponent(words)}` : null;
  });
}
