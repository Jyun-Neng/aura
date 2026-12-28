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

## Documentation

- [User guide](docs/user-guide.md): set up your data, enter and close a month, and how the figures
  are calculated
- [Architecture](docs/architecture.md): how the app is built, and where to change it
- [Database](docs/database.md): the tables, and how data moves between them
- [API reference](CLAUDE.md#api-reference): every address and request body

## Getting started

You need [Rust](https://rustup.rs) 1.86 or newer (1.93 for the Mac app) and [Node.js](https://nodejs.org)
22 (22.12 or newer) or 24 and newer. Windows isn't supported.

First get the code:

```bash
git clone https://github.com/Jyun-Neng/aura.git
cd aura
```

Then [build the Mac app](#build-the-mac-app), or run AURA in a browser:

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

### Build the Mac app

On a Mac, AURA can also be an app of its own, without a terminal or a browser. From the project
folder, run:

```bash
./desktop/build.sh
```

The script tells you if a tool is missing, such as Apple's command line tools
(`xcode-select --install`). Then it installs the packages and builds the pages, the server and the
app. The first time takes a few minutes.

Drag `desktop/target/release/bundle/macos/Aura.app` to Applications and open it. The server runs
while the app is open, on the same port as `cargo run`, so only one of them can run at a time.

### Use your own database

Set `database` to your SQLite file, in the settings of the way you start AURA:

- **`cargo run`**: copy `server/config.example.yaml` to `server/config.yaml`, and edit that.
  Git ignores it.
- **Mac app**: edit `~/Library/Application Support/io.github.jyun-neng.aura/config.yaml`. The app
  creates it the first time it opens. Open the app again after a change.

To start fresh, create an empty file first, such as `touch ~/aura.db`. AURA won't
start if the file is missing. The [user guide](docs/user-guide.md) explains what to enter first.

Changes to the tables are numbered files in `server/migrations/`. The server applies new ones
when it starts, after saving a backup next to the database.

### Update to a new version

Run `git pull`, build the pages again as in step 1, and restart the server. For the Mac app, run
`./desktop/build.sh` again, quit AURA, and replace the app in Applications. Your settings and data stay.

## Development

Run `npm start` in `client/` for live reload at <http://localhost:4200>, with the server
running too. The server calculates every figure (`server/src/pages/`), and the browser only
displays them.

| | Checks |
|---|---|
| Server | `cargo fmt && cargo clippy --all-targets && cargo test && cargo build` |
| Mac app | `cargo fmt && cargo clippy`, after the pages are built |
| Client | `npx ng build`, `npx ng test --watch=false`, `npx prettier --write <file>` |

## Exchange rates and prices

Live prices come from Yahoo Finance and exchange rates from ExchangeRate-API. Each closed
month keeps its own prices and rate, so history doesn't change when they move. If one can't be
fetched, AURA shows the last saved value, and a month can't be updated until you enter it.

## License

[MIT](LICENSE)
