import { Component, OnInit, inject } from '@angular/core';
import { RouterLink, RouterLinkActive, RouterOutlet } from '@angular/router';
import { FormDialogComponent } from './components/form-dialog/form-dialog';
import { Store } from './services/store';

@Component({
  selector: 'app-root',
  imports: [RouterOutlet, RouterLink, RouterLinkActive, FormDialogComponent],
  templateUrl: './app.html',
})
export class App implements OnInit {
  readonly store = inject(Store);

  readonly tabs = [
    {
      path: 'overview',
      label: 'Overview',
      icon: 'M4 13h6V4H4zM14 20h6V11h-6zM4 20h6v-3H4zM14 7h6V4h-6z',
    },
    { path: 'close', label: 'Month close', icon: 'M5 5h14v15H5zM5 9h14M9 3v4M15 3v4M9 14l2 2 4-4' },
    { path: 'spending', label: 'Spending', icon: 'M5 20v-6M12 20V6M19 20v-9' },
    { path: 'investments', label: 'Investments', icon: 'M3 17l6-6 4 4 8-8M15 7h6v6' },
    {
      path: 'history',
      label: 'History',
      icon: 'M12 4a8 8 0 1 1-7.4 5M4 4v5h5M12 8v4l3 2',
    },
  ];

  ngOnInit(): void {
    this.store.loadPrices();
  }

  reload(): void {
    this.store.status.set('loading');
    this.store.refresh();
    this.store.loadPrices();
  }
}
