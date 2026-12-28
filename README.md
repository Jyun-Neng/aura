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

This is for using AURA. To change its code, see [Development](#development).

You need [Rust](https://rustup.rs) 1.93 or newer and [Node.js](https://nodejs.org) 22 (22.12 or newer)
or 24 and newer. Windows isn't supported.

### On a Mac

```bash
git clone https://github.com/Jyun-Neng/aura.git
cd aura
./install.sh
```

The script tells you if a tool is missing, such as Apple's command line tools
(`xcode-select --install`). Then it installs the packages, builds the app and puts it in
Applications. The first time takes a few minutes.

Open AURA from Applications. The first time, it asks you to create a new database or open one you
already have.

### On Linux, or in a browser

```bash
git clone https://github.com/Jyun-Neng/aura.git
cd aura
(cd client && npm ci && npm run build)
cd server && cargo run
```

Keep it running, and open <http://localhost:3000>. It shows sample data until you
[use your own database](#use-your-own-database).

### Use your own database

AURA keeps everything in one SQLite file. You choose where it is, such as a folder that syncs with
Google Drive, and AURA uses it there without making a copy.

- **Mac app**: choose **New Database…** or **Open Database…** when it first opens, or later in
  the File menu.
- **`cargo run`**: copy `server/config.example.yaml` to `server/config.yaml`, which Git ignores, and
  set `database` to your file. To start fresh, create an empty file first, such as `touch ~/aura.db`.

The app saves the location in `~/Library/Application Support/io.github.jyun-neng.aura/config.yaml`.
If the file isn't there when AURA starts, it tells you instead of creating a new one. Don't open the
same database on two computers at once. The [user guide](docs/user-guide.md) explains what to enter first.

### Update to a new version

- **Mac app**: quit AURA, then run `git pull` and `./install.sh`.
- **Browser**: stop the server, then run `git pull` and the last two commands above again.

Your settings and data stay. If the new version changes the tables, AURA first saves a backup next to
the database.

### Uninstall

Quit AURA, then run this in the project folder:

```bash
./uninstall.sh
```

It moves the app and its settings to the Trash, and deletes what was built in the project folder. Your
database stays where it is, and so does `server/config.yaml`.

## Development

To work on the code, run the server and the pages separately, each in its own terminal. Quit the Mac
app first, because it uses the same port.

1. Start the server, which is also the API, on port 3000. After a change in `server/`, stop it with
   Ctrl+C and run it again:

   ```bash
   cd server && cargo run
   ```

2. Start the pages. A change in `client/` shows at once:

   ```bash
   cd client && npm ci && npm start
   ```

3. Open <http://localhost:4200>. Port 3000 shows the pages of the last `npm run build` instead.

This uses the sample data, even if the Mac app has your own, unless you create `server/config.yaml`.

To try a change in the Mac app without installing it, stop the server, then run
`(cd client && npm run build)` and `cd desktop && cargo run`. This uses the settings of `server/`
too, not those of the installed app.

The server calculates every figure (`server/src/pages/`), and the browser only displays them. A change
to the tables is a new numbered file in `server/migrations/`. The
[architecture page](docs/architecture.md) shows where everything is.

Before you commit, run the checks in the folder that you changed:

| Folder | Checks |
|---|---|
| `server/` | `cargo fmt && cargo clippy --all-targets && cargo test && cargo build` |
| `client/` | `npx ng build`, `npx ng test --watch=false`, `npx prettier --write <file>` |
| `desktop/` | `cargo fmt && cargo clippy`, after the pages are built |

## Exchange rates and prices

Live prices come from Yahoo Finance and exchange rates from ExchangeRate-API. Each closed
month keeps its own prices and rate, so history doesn't change when they move. If one can't be
fetched, AURA shows the last saved value, and a month can't be updated until you enter it.

## License

[MIT](LICENSE)
