# AURA - Personal net worth tracker

[![Version](https://img.shields.io/github/v/tag/Jyun-Neng/aura?sort=semver&label=version&labelColor=313244&color=cba6f7)](https://github.com/Jyun-Neng/aura/tags)
[![License: MIT](https://img.shields.io/badge/license-MIT-94e2d5?labelColor=313244)](LICENSE)
[![Rust](https://img.shields.io/badge/server-Rust-fab387?labelColor=313244&logo=rust&logoColor=cdd6f4)](https://www.rust-lang.org)
[![Angular 21](https://img.shields.io/badge/client-Angular_21-f38ba8?labelColor=313244&logo=angular&logoColor=cdd6f4)](https://angular.dev)
[![SQLite](https://img.shields.io/badge/data-SQLite-89b4fa?labelColor=313244&logo=sqlite&logoColor=cdd6f4)](https://sqlite.org)
[![macOS and Linux](https://img.shields.io/badge/platform-macOS_%7C_Linux-a6e3a1?labelColor=313244)](#getting-started)

AURA is a local-first personal finance app that tracks net worth, spending and investments in
US and Taiwan dollars. Its guided month-end close reconciles recorded activity with account
balances, then shows how net worth changed, what drove the change, and how much passive
income came in.

Built with Rust (Axum), Angular and SQLite. Financial data stays in a database file you control.

![Overview: net worth over the year, and why it changed in the month picked](docs/screenshots/overview.jpg)

<p>
  <a href="docs/screenshots/month-close.jpg"><img src="docs/screenshots/month-close.jpg" width="32%" alt="Month close: the five steps, open at the paycheck"></a>
  <a href="docs/screenshots/spending.jpg"><img src="docs/screenshots/spending.jpg" width="32%" alt="Spending: fixed, flexible and one-off spending against income"></a>
  <a href="docs/screenshots/investments.jpg"><img src="docs/screenshots/investments.jpg" width="32%" alt="Investments: holdings in US and Taiwan dollars"></a>
</p>

Month close, Spending and Investments. All screenshots show the sample data.

## Features

- **Overview**: net worth this year, or over 1 or 3 years. Pick a month to see what changed it,
  the split between cash and investments, and that year's passive income.
- **Month close**: a guided workflow for paychecks, card statements, investments and bank
  activity. It reminds you of missing items, and shows any change in balances that your
  records don't explain. Closing a month locks it.
- **Spending**: fixed, flexible and one-off spending against income, trips and
  projects, for the year you pick.
- **Investments**: live value, cost, gains and income of stocks, ETFs and funds in each
  currency. Purchases and vests are tracked as separate lots, and sales use FIFO. Existing
  holdings can be imported with their total cost.
- **History**: every saved month, with search across all items.

Net worth excludes the value of a home and its mortgage. Other loans are subtracted.

## Getting started

You need [Rust](https://rustup.rs) and [Node.js](https://nodejs.org). Windows isn't supported.

1. Build the pages, the first time and after they change:

   ```bash
   cd client && npm install && npm run build
   ```

2. From the project folder, start the server and keep it running:

   ```bash
   cd server && cargo run
   ```

3. Open <http://localhost:3000>.

Without any configuration, AURA opens with sample data.

### Use your own database

Copy `server/config.example.yaml` to `server/config.yaml` and set `database` to your SQLite
file. To start fresh, create an empty file first, such as `touch ~/aura.db`. The server won't
start if the file is missing. Git ignores `config.yaml`.

Changes to the tables are numbered files in `server/migrations/`. The server applies new ones
when it starts, after saving a backup next to the database. See [Database](docs/database.md) for
the tables and how data moves between them.

## Development

Run `npm start` in `client/` for live reload at <http://localhost:4200>, with the server
running too. The server calculates every figure (`server/src/pages/`), and the browser only
displays them.

| | Checks |
|---|---|
| Server | `cargo fmt && cargo clippy --all-targets && cargo test && cargo build` |
| Client | `npx ng build`, `npx ng test --watch=false`, `npx prettier --write <file>` |

## Exchange rates and prices

Live prices come from Yahoo Finance and exchange rates from ExchangeRate-API. Each closed
month keeps its own prices and rate, so history doesn't change when they move. If one can't be
fetched, AURA shows the last saved value, and a month can't be updated until you enter it.

## License

[MIT](LICENSE)
