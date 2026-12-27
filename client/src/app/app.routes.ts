import { Routes } from '@angular/router';
import { OverviewComponent } from './components/overview/overview';
import { CloseComponent } from './components/close/close';
import { SpendingComponent } from './components/spending/spending';
import { InvestmentsComponent } from './components/investments/investments';
import { HistoryComponent } from './components/history/history';

export const routes: Routes = [
  { path: '', redirectTo: 'overview', pathMatch: 'full' },
  { path: 'overview', component: OverviewComponent },
  { path: 'close', component: CloseComponent },
  { path: 'spending', component: SpendingComponent },
  { path: 'investments', component: InvestmentsComponent },
  { path: 'history', component: HistoryComponent },
  { path: '**', redirectTo: 'overview' },
];
