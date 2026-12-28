# Architecture

AURA is one Rust server on your own computer. It serves the pages, answers the API and keeps
everything in one SQLite file.

```mermaid
%%{init: {"theme": "base", "themeVariables": {"primaryColor": "#313244", "primaryTextColor": "#cdd6f4", "primaryBorderColor": "#cba6f7", "lineColor": "#7f849c", "edgeLabelBackground": "#313244", "textColor": "#cdd6f4"}}}%%
flowchart LR
    browser["Browser<br/>Angular pages"] -- "/api" --> server["Server<br/>Rust, Axum"]
    server -- SQLx --> db[("SQLite file")]
    server -. "stock prices" .-> yahoo["Yahoo Finance"]
    server -. "USD to TWD" .-> fx["ExchangeRate-API"]
```

The server listens only on `127.0.0.1`, so other devices can't reach it. There is no login. It
refuses requests sent to any name but `localhost` and `127.0.0.1`, so a website that points its own
name at your computer can't read your data. Outside requests are only for prices and the exchange
rate. They contain the tickers you hold, but no amounts.

## Where things are

| Path | Contents |
|---|---|
| `client/src/app/components/` | One folder for each tab, and the form dialog |
| `client/src/app/services/` | API calls, shared state and forms. See the [client README](../client/README.md) |
| `server/src/lib.rs` | Every API address, and serving the built pages |
| `server/src/main.rs` | Starting the server with `cargo run` |
| `server/src/handlers/` | Reads and writes of the records, one file for each kind |
| `server/src/pages/` | What each tab shows, one file for each tab |
| `server/src/figures.rs` | Calculations the tabs share, such as net worth and what explains a change |
| `server/src/holdings.rs` | Trades, lots and FIFO sales |
| `server/src/pricing.rs` | Live prices and the exchange rate |
| `server/src/db.rs` | Opening, backing up and migrating the database |
| `server/migrations/` | The tables. See [Database](database.md) |
| `server/example/` | The sample database |
| `desktop/` | The Mac app |

## The Mac app

`desktop/` is a small [Tauri](https://tauri.app) program. It uses `server/` as a library, starts it
on port 3000 and shows `http://localhost:3000` in a window. Closing the window stops both. The pages
are packed inside the app, and its `config.yaml` is outside, so a new build
doesn't replace it. `install.sh` builds it all, with Tauri's command from npm, and puts the app in
Applications.

`desktop/src/database.rs` asks which database to use, at the first start and in the File menu. It
checks the file, writes its location to `config.yaml`, and starts the app again. The sample data is only
for `cargo run`, in `server/` or `desktop/`.

The window has no title bar, and the glass fills it. `desktop/src/title-bar.js` leaves room for the
window buttons and adds the strip at the top that moves the window. That strip is all the pages may
use of Tauri. Everything else goes through the API, so the pages work the same in a browser.

## How a request works

**Opening a tab.** The page asks for one address, such as `/api/pages/overview`. The server reads
the database, calculates every figure and returns them ready to show.

**Saving an entry.** The form calls that record's address, such as `POST /api/cash-flow`. The handler
checks the values, refuses a closed month and saves. The page then loads its tab again.

**Updating a month.** `POST /api/snapshots` fetches live prices, then applies the trades and saves
the month in one transaction. [Database](database.md#how-a-month-moves-through-the-database) has the
steps.

The addresses and request bodies are in the [API reference](../CLAUDE.md#api-reference).

## Design choices

- **The server calculates, the browser displays.** Every tab uses the same calculations, and they
  can be tested without a browser.
- **Months are saved as snapshots.** A closed month keeps its own balances, prices and exchange
  rate, so later changes don't rewrite history.
- **The open month has two versions.** Month close shows every entry, and the other tabs show the
  last update, so a half-entered month doesn't distort them.
- **Prices are never guessed.** Live prices stay in memory. If one is missing, a month can't be
  saved until it is typed in.
- **One database file.** SQLite's journal mode is `DELETE` rather than `WAL`, so a synced folder
  never holds a database without its latest changes.

## Making a change

| To change | Start in |
|---|---|
| A figure | `server/src/figures.rs` if tabs share it, otherwise the tab's file in `server/src/pages/`. Then the tab's component |
| A form | `client/src/app/services/forms.ts`, and the handler that saves it |
| A category | A new migration for the list in `cash_flow`, and `client/src/app/services/model.ts` |
| A table | A new migration. See [Changing the tables](database.md#changing-the-tables) |

Server tests are next to the code they test, and those of the tabs are in
`server/src/pages/tests.rs`. Client tests are the `*.spec.ts` files. The commands are in the
[README](../README.md#development).
