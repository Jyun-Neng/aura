# Database

AURA stores everything in one SQLite file. This document describes its tables and how data moves
between them. The exact definitions are in
[`server/migrations/`](../server/migrations).

## Overview

| Group | Tables | Purpose |
|---|---|---|
| Records | `cash_flow`, `trades`, `trips` | What happened: income, spending and investment activity |
| Current state | `bank_accounts`, `loans`, `cards`, `securities`, `investments` | What is owned and owed now, and the cards in use |
| Monthly snapshots | `historical_assets`, `balance_snapshots`, `holding_snapshots` | What was owned and owed at each month's last update |
| Open month | `sent_items`, `investment_changes` | Working data, cleared when a month closes |

SQLx, the database library, also keeps `_sqlx_migrations`, the list of migrations that have run.

```mermaid
erDiagram
    bank_accounts |o--o{ cash_flow : "account_id"
    securities ||--o{ investments : "ticker, currency"
```

These are the only two links that the database enforces. The others are matched by value:

| From | To |
|---|---|
| `cash_flow.tag` | `trips.tag`. A tag that isn't there is a project |
| `cash_flow.payment_source` | `cards.name`. A removed card isn't there, but its items keep the name |
| `trades.ticker`, `currency` | `securities` |
| `investment_changes.trade_id`, `item_id` | `trades.id`, `investments.id` |
| `balance_snapshots.ref_id` | `bank_accounts.id` or `loans.id`, depending on `kind` |
| `sent_items.id` | `cash_flow.id` or `trades.id`, depending on `source` |

## How a month moves through the database

1. **Record.** Entries go into `cash_flow` and `trades`, and balances into `bank_accounts` and
   `loans`. A trade doesn't change `investments` yet.
2. **Update.** In one transaction, the server:
   - applies new trades to `investments` and logs each change in `investment_changes`
   - saves the month in the three snapshot tables, replacing its previous update
   - copies the month's entries to `sent_items`, which the other tabs read
3. **Close.** The same as an update, but it also sets `closed_at` and empties `sent_items` and
   `investment_changes`. The server then refuses changes to the month.

If a trade is added late, changed or deleted, the next update uses `investment_changes` to undo
the later steps and apply them again in date order.

Imports and manual corrections don't wait for an update: they change `investments` right away, along
with the open month's snapshot if it has one.

## Conventions

- **Dates** are text: `YYYY-MM-DD` for days, `YYYY-MM` for months, and
  `YYYY-MM-DDTHH:MM:SS` in local time for timestamps.
- **Amounts** are `REAL`, in the row's own `currency`: `USD` or `TWD`. For `cash_flow`, `type`
  gives the direction.
- **Exchange rates** are saved per month, in `historical_assets.usd_twd_rate`.
- **IDs** are UUIDs created by the server.
- **Yes/no fields** are `0` or `1`.

## Records

### `cash_flow`

One row for each income or spending item. Investment activity is in `trades` instead.

| Column | Description |
|---|---|
| `id` | Primary key |
| `date` | The month it counts in. For card purchases, the statement's due date |
| `description` | Name of the item |
| `step` | Where it is entered in Month close: `paycheck`, `cards` or `banks` |
| `category` | One of a fixed list, such as `Salary` or `Food & Dining` |
| `amount`, `currency` | Amount of the item |
| `type` | `inflow` or `outflow` |
| `spending_type` | `fixed`, `flexible` or `one_off`. Empty for income |
| `tag` | Trip or project it belongs to |
| `payment_source` | Card it was paid with |
| `purchase_date` | Purchase date on the card statement |
| `account_id` | Bank account the money moved in or out of. Only for `banks` items |
| `cash_withdrawn` | Marks the month's cash withdrawal from an account |

Deleting a bank account keeps its items and empties their `account_id`.

### `trades`

One row for each investment event.

| Column | Description |
|---|---|
| `id` | Primary key |
| `date` | Date of the event |
| `kind` | `buy`, `sell`, `vest`, `option_premium` or `dividend` (also fund payouts) |
| `ticker`, `currency` | The security |
| `shares` | Units bought, sold or vested. `0` for dividends and option premiums |
| `amount` | Money paid or received. For a vest, the value of the shares kept |
| `cost_basis` | Sales only: what the sold units had cost, calculated by the server |
| `note` | For a dividend, its name |

### `trips`

Tags that are trips. Every other tag in `cash_flow` is a project.

| Column | Description |
|---|---|
| `tag` | Primary key |
| `start_date`, `end_date` | Dates of the trip. Empty while unknown |

## Current state

### `bank_accounts` and `loans`

One row for each account or loan. Both tables have the same columns. A home and its mortgage are
left out of net worth, so they aren't stored.

| Column | Description |
|---|---|
| `id` | Primary key |
| `name` | Name of the account or loan |
| `currency` | `USD` or `TWD` |
| `balance` | Current balance. For a loan, what is still owed |
| `updated_date` | When the balance was last confirmed |

### `cards`

One row for each credit card in use, in the order they were added. Month close shows a section for
each.

| Column | Description |
|---|---|
| `name` | Primary key. Upper and lower case count as the same |

### `securities`

One row for each stock, ETF or fund. It stays after the last unit is sold.

| Column | Description |
|---|---|
| `ticker`, `currency` | Primary key. The currency also decides the market used for live prices |
| `name` | Full name |
| `type` | `stock`, `etf` or `fund` |

### `investments`

One row for each lot still held: a purchase, a vest, or an import of units owned before AURA.
Sales use the oldest lot first (FIFO), and a lot with nothing left is deleted.

| Column | Description |
|---|---|
| `id` | Primary key |
| `ticker`, `currency` | The security |
| `date` | When it was bought or vested. Empty for an import |
| `shares` | Units left in the lot |
| `cost_basis` | Total cost of those units |

## Monthly snapshots

### `historical_assets`

One row of totals for each month. Older months may have only this row, without the details in the
other two tables.

| Column | Description |
|---|---|
| `month` | Primary key |
| `bank_usd`, `bank_twd` | Total of the bank accounts |
| `market_value_usd`, `market_value_twd` | Market value of the investments |
| `cost_basis_usd`, `cost_basis_twd` | Cost of the investments |
| `usd_twd_rate` | TWD for one USD |
| `imported_usd`, `imported_twd` | Cost of holdings imported that month |
| `corrected_usd`, `corrected_twd` | Cost added or removed by manual corrections |
| `updated_at` | Last update |
| `closed_at` | When the month was closed. Empty while it is open |

A month with neither `updated_at` nor `closed_at` was saved before those columns existed and
counts as closed.

### `balance_snapshots`

One row for each account and loan in a month. The primary key is `month`, `kind` and `ref_id`.

| Column | Description |
|---|---|
| `month` | Month of the snapshot |
| `kind` | `account` or `loan` |
| `ref_id` | ID of the account or loan |
| `name`, `currency`, `balance` | Copied at the update |

### `holding_snapshots`

One row for each security held in a month.

| Column | Description |
|---|---|
| `month` | Month of the snapshot |
| `ticker`, `name`, `currency` | The security |
| `shares` | Units held |
| `price` | Price of one unit |
| `cost_basis` | Total cost |
| `items` | The lots behind it, as JSON. Empty for months saved before lots existed |

## Open month

### `sent_items`

The open month's entries as the last update sent them. The other tabs read this copy, so later
edits don't show there until the next update. The primary key is `source` and `id`.

| Column | Description |
|---|---|
| `source` | `cash_flow` or `trades` |
| `id` | ID of the entry |
| `item` | The whole entry, as JSON |

### `investment_changes`

A log of every change to `investments` since the last close, in order. One sale can have several
rows, one for each lot it used.

| Column | Description |
|---|---|
| `id` | Primary key, in the order the changes were made |
| `trade_id` | The trade behind the change. Empty for an import or a manual correction |
| `kind` | `import`, `buy`, `vest`, `sell` or `edit` |
| `date` | Date of the trade, or the day of the import or correction |
| `ticker`, `currency` | The security |
| `item_id`, `item_date` | The lot, and when it was bought or vested |
| `shares`, `cost` | The change. Negative for a sale |
| `shares_before`, `cost_before` | The lot before the change |

## Changing the tables

1. Add the next numbered file to `server/migrations/`, such as `0004_what_it_does.sql`. Never edit
   or delete one that has run: the server compares them and won't start.
2. Start the server. It backs up the database next to the original, checks the backup, then runs
   the new file.
3. Apply it to the sample database, `server/example/aura-example.db`, too, and update this document.
