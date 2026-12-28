## Core Rules

- The backend must be running for any API call to work.
- **Use the API Reference below when building a request body — don't guess shapes or the category enum from memory.**
- **Mutate data through the API, never edit the database file directly.** Every write (`POST`/`PUT`/`DELETE`) is checked — category, currency and type against the schema's allowed values, and dates (`YYYY-MM-DD`) and months (`YYYY-MM`) by format — and new records get their UUID server-side. Editing the SQLite file directly bypasses that and risks a CHECK constraint mismatch between rows. Use `curl` against the endpoints below for every data change, whether it's a one-off task or part of a larger change.

## Running the App

- Server config: copy `server/config.example.yaml` to `server/config.yaml`
  (gitignored) and set `database` to your SQLite file. Without `config.yaml`
  the server uses the example, which points at `server/example/sample.db`: a
  gitignored working copy of the committed sample `server/example/aura-example.db`,
  created on first use. A relative path resolves from `server/`; `~/` is expanded.
- Mac app: `./install.sh` checks the tools, installs the npm packages (`npm ci`), builds the pages and the app,
  and moves `Aura.app` to Applications. The server runs inside it on port 3000, so the API works the same
  while it is open. Its settings are in `~/Library/Application Support/io.github.jyun-neng.aura/config.yaml`, not `server/config.yaml`.
  The app writes `database` there: it asks at the first start, and in the File menu (`desktop/src/database.rs`).
- Personal rules: `CLAUDE.local.md` (gitignored; template: `CLAUDE.local.example.md`). Read it before logging or changing data; where it is more specific, it wins.
- Backend: `cd server && cargo run` — serves on `http://127.0.0.1:3000`, or on the port in `AURA_PORT`,
  runs the files in `server/migrations/` that the database hasn't had yet. Before it does, it saves a
  `<name>-backup-<time>.db` next to it and checks that the backup opens. It
  refuses to start if the database file is missing (it creates only the sample
  copy), or is from before 27 December 2026, when the migrations were combined into one file. It also
  serves the pages, from `client/dist`. Other websites can't read the API: there are no CORS headers, and requests
  to any host but `localhost` and `127.0.0.1` get a `403`.
- Pages: `cd client && npm run build`; the server shows the last build. For development, `npm start` (= `ng serve`)
  shows changes at once on `http://localhost:4200` and passes `/api` on to the server.

Checks:
- Backend: `cargo fmt && cargo clippy --all-targets && cargo test && cargo build`
- Mac app: `cd desktop && cargo fmt && cargo clippy`, after the pages are built
- Frontend: `npx ng build`, `npx ng test --watch=false`, `npx prettier --write <file>`

## Database

All personal financial data is stored in a SQLite database at the path set by `database` in `server/config.yaml` (or `server/config.example.yaml` if that's missing; the Mac app has its own, see above). Read it for the location; never commit `config.yaml`. Don't add database files to this repo other than the sample `server/example/aura-example.db`. Tables: `cash_flow`, `bank_accounts`, `cards`, `securities`, `investments`, `investment_changes`, `loans`, `trades`, `trips`, `historical_assets`, `holding_snapshots`, `balance_snapshots`, `sent_items`.

To change the tables, add the next numbered file to `server/migrations/`, such as `0004_what_it_does.sql`. Never edit or delete a file there once it has run: the server compares them and refuses to start. Then start the server once on a copy of the sample database and commit that copy too.

`category` classifies each `cash_flow` row by type of income/expense, so spending and income can be broken down and tracked by category (e.g. "how much did I spend on X this year"). It is constrained by the schema (`CHECK` constraint) to a fixed list — always pick from it, never invent a new category. `type` must match the category's direction below (Salary is always `inflow`, Food & Dining is always `outflow`, etc.) — infer it from the category, don't guess.

- Inflow: `Salary`, `Bonus`, `Interest Income`, `Cashback Rewards`, `Other Income`
- Outflow: `Loan Amortizations`, `Fixed Deductions`, `Food & Dining`, `Transportation`, `Travel`, `Entertainment`, `Home`, `Daily Living`, `Medical`, `Children`, `Pet Supplies`, `Subscriptions`, `Insurance`, `Gifts`, `Taxation`, `Other Expense`

### Open and Closed Months

Only the open month can change, and only in Month close. The other tabs are read-only, except Investments: shares I owned before Aura are imported there, and the units and cost of an item can be corrected there. Both show on every tab at once.

- **Update**: I update the open month on any day, as often as I like. Each update saves its snapshot again and sends its items to the other tabs. Until the next one, whatever is added, changed or deleted shows only in Month close: the other tabs show the last update, at live prices.
- **Close**: from the month's last day on I can close it, once nothing has changed since the last update. One button does both: it shows Update, or Close when the month is ready. Month close then moves on to the next month.
- **Closed months are locked.** The API refuses (`400`) to add, change or delete a row, paycheck or trade dated in a closed month or any month before it. There is no way to correct one, so check items before I close.

A month is closed when its snapshot has `closed_at`, or has no `updated_at`, as on old months. `sent_items` holds the open month's items as the last update sent them.

### Steps

Every item has one home. `step` says which step of Month close a `cash_flow` row belongs to:

- `paycheck`: salary, other pay on the payslip, and each deduction (`Fixed Deductions`). Income tax I pay from the bank is `banks`.
- `cards`: card purchases, and cashback on a card's bill. A row with `payment_source` is always `cards`.
- `banks`: all other money in and out, such as the loan payment, cash withdrawn and cashback paid into an account.

Everything from investments is in `trades` instead: buys, sales, vests, option premiums, dividends and fund payouts. Dividends still count as income.

Nothing is logged by itself. In Investments, Month close suggests a dividend or option premium that came in at least two of the last three months, and I confirm each one.

### Spending Type

`spending_type` says how much control I have over an outflow row; `category` says what it was for. Income rows leave it empty.

- `fixed`: comes regularly and is hard to change soon. The default for `Loan Amortizations`, `Fixed Deductions`, `Taxation`, `Insurance`, `Subscriptions`.
- `flexible`: changes with my choices each month. The default for every other outflow category.
- `one_off`: large or irregular, not part of a normal month (such as furniture, a big repair or an extra loan payment).

Left out of a `POST`, the type is copied from the newest row with the same description and category, so a phone bill in `Home` stays `fixed`. Only if there is none does the category's default apply.

Net worth excludes a home on both sides: don't add a home value or a mortgage balance anywhere. A monthly mortgage payment is ordinary `fixed` spending. Every loan in `loans` is subtracted.

### Tags: Trips and Projects

A category says what was bought; `tag` says what it was for. A row has at most one tag. A tag listed in `trips` is a **trip** (`Osaka 2027-04`); any other tag is a **project** (`Kitchen`).

- `flexible` rows with a trip tag count as Travel on the Spending tab. Their stored category stays what was bought: a meal on a trip is `Food & Dining`. Never change the category because of a trip.
- A trip's dates only suggest rows. The tag decides the cost.
- A row gets its tag when it is added. A tag with rows in a closed month stays the trip or project it is.
- Mark a new trip through the Trips API below. A new project needs no call: set `tag` on a row.

### Category Conventions

- **Travel**: flights, hotels and trip packages, at home or abroad. Other spending on a trip keeps its own category and gets the trip's tag.
- **Home**: rent, utilities, phone and home internet, cleaning, repairs and furniture.
- **Medical**: all medical care for people, adults and children, including vaccines. Pet care is `Pet Supplies`.
- **Children**: everything else for a child: supplies, childcare and education.
- **Gifts**: gift-giving expenses (e.g. Mother's Day, Red Envelope, duty-free purchases bought as a gift), not `Other Expense`.
- **Grocery purchases are not a category** — there's no `Groceries` entry in the enum. Route each one to either `Food & Dining` or `Daily Living` depending on what the trip was mostly for (food vs. household/personal-care items) — there's no single fixed rule here, and it's fine if it varies transaction to transaction.
- **Cash withdrawn**: cash is logged as the amount taken out of each account, one row per account and month, in `Food & Dining`. I enter it in Month close, so don't log single cash purchases.
- **Transfers between my own accounts** are neither spending nor income. Don't log them.
- **Pet Supplies**: pet-related medical/vet costs go here, not `Medical`.
- **Fixed Deductions vs. Insurance**: anything deducted via payroll withholding (tax, insurance premiums, pension, etc.) is `Fixed Deductions`. Insurance paid directly by you (not via payroll) is `Insurance`.

## Credit-Card Transaction Logging

**Trigger:** run this workflow when I say any of the following (or a close paraphrase), which all mean "log my card statement expenses into the DB":
- "Help me track my expenses this month"
- "Track / log my expenses for [month]"
- "Log my transactions" / "log my credit-card transactions [for month]"
- "Update the database with this/last month's expenses"

When no month is specified, default to the current month (Taipei time).

**Key convention — everything is keyed off the statement's payment due date (繳款截止日), not the actual purchase date.** A statement due 2026/07/06 belongs to July 2026, and every row logged from it gets `date` = that due date, even though the underlying purchases happened on different days in June. This is intentional: it tracks "which month did I pay this," not a purchase-date timeline.

**If logging the current month**, always download statements first. If the download produces no statements at all, stop the task immediately and notify me — that means the download itself is broken.

**If logging a month other than the current one**, skip the download — it only ever fetches the newest statement, so it can't retrieve an older month's file anyway. Instead, first ask me to confirm whether that month's statement file already exists. If it doesn't exist, stop — there's nothing to log yet. If it does, proceed using that file.

If you don't know where to download statements or where the statements are, ask me to confirm.

Then, for each statement:

1. **Month selection by due date:** include a statement only if its due date falls in the month I asked to log (see convention above).
2. **One row per purchase, fees merged:** merge each foreign-transaction fee into the purchase that caused it and log a single combined item. Never log fees as separate rows.
3. **Transaction date = due date:** stamp every logged row's `date` with the statement's due date (see convention above), so all rows land in the logging month.
4. **Description format — clean, not raw statement text.** Write each `description` as a short, human-readable merchant name matching the style of existing rows (e.g. `Netflix`, `Home Internet`, `Car Maintenance`). Specifically:
   - Use a normalized English merchant name. Translate/normalize Chinese names when a common English name exists (`好味道小吃店` → `Good Taste Eatery`).
   - Add a location qualifier in parentheses when useful for disambiguation — city, state, or airport code (`Target (Springfield IL)`, `Corner Bookstore (Portland)`, `Duty-Free Shop (JFK)`).
   - Strip country suffixes (`US`, `SG`), store/terminal numbers (`T-2725`, `#452`), and payment-channel noise.
   - Do NOT annotate the merged foreign-transaction fee in the description; the fee is folded silently into `amount`.
5. **Skip transactions already recorded.** Before inserting each statement line, check for a match:
   - `cash_flow` rows already logged in the same month (match by month only, not the exact date) — match by description and amount; skip if a match already exists, since it likely means this month has already been logged.
   If a row is similar but not clearly identical to an existing one (e.g. close but not exact description or amount) and you aren't sure whether it's the same transaction, don't decide either way — ask me to confirm before logging.

6. **Fill in the row details.** On every row set:
   - `step`: `cards`.
   - `payment_source`: the card's name exactly as listed at `GET /api/cards`. If the card isn't there, ask me before adding it.
   - `purchase_date`: the purchase date printed on the statement (`date` stays the due date).
   - `spending_type`: leave it out unless the default is wrong for that row.
   - `tag`: the trip's tag, when `purchase_date` falls on a trip's days in `GET /api/trips` and the purchase was made there, or when it's that trip's flight or hotel. Never tag a monthly bill such as Netflix, and never create a trip; if you're not sure, ask.
   Two lines on one statement with the same name and amount are both logged.
7. **Log cashback too.** A cashback or rebate line on the statement is a row with `type: "inflow"`, category `Cashback Rewards`, the card as `payment_source`, and the same due date.
8. **Check the total.** Purchases minus cashback should equal the statement's new charges for this period. Tell me the difference if not; don't add a row to make it fit.
9. **Log without per-item approval, then report:** writing these rows to the database does not require approval. Afterward, always summarize what was logged. Highlight any item whose category I guessed/was unsure about.

Exclude non-expense lines (bill autopay/payment of the prior balance, NT$0 reward/points entries). Record purchases as `type='outflow'`.

New rows wait in Month close until I update the month, so tell me to check them there. Rows for a closed month are refused: tell me instead.

## API Reference

All bodies are JSON. `id` is generated server-side on create — never send one.
Every error has its reason as a JSON string: `400` when something in the request is wrong or
its month is closed, `404` if no record has that id, `409` when it doesn't fit what is stored, and `500` for a
fault in the server. Only an incomplete snapshot answers differently, with `422`.

### Bank Accounts — `/api/bank-accounts`
`GET` list · `POST` create · `PUT /:id` update · `DELETE /:id`
```json
{ "name": "Mega Bank Checking", "currency": "USD" | "TWD", "balance": 12345.67, "updated_date": "2026-12-25" }
```
`updated_date` is when the balance was last confirmed: send today with a new balance. Left out of a `PUT`,
it stays. An update of the month sets it on every account.

### Cards — `/api/cards`
`GET` lists the names, in the order they were added · `POST` add · `DELETE /:name` remove
```json
{ "name": "Sample Visa" }
```
A card that is there already is refused (`409`), whatever its capitals. Rows link to a card by its name in `payment_source`,
which isn't checked against this list. They keep it when the card is removed, and Month close still shows a removed
card while the open month has rows for it.

### Investments — `/api/investments`
`GET` what I hold, as the last update left it · `PUT /items/:id` correct one item ·
`POST` import shares I owned before Aura · `DELETE /items/:id` remove an import of the open month
Every stock, ETF and fund, with its total units and cost, and its `items`: one for each purchase or vest still held,
oldest first. `date` is `null` if I owned it before Aura. One I sold has no items. Trades change it: see Trades.
To correct the units and cost of one item, such as after a split (it shows on every tab at once), send both: `{ "shares": 21, "cost_basis": 4000.00 }`.
If the open month sold units of an imported item, the difference between its new and old cost is shared by units with those
sales, so their cost and gain are corrected too.
To import, send `{ "ticker": "AAPL", "currency": "USD", "shares": 10, "cost_basis": 1500.00, "name": "Apple Inc.", "type": "stock" }`.
`name` and `type` are needed only for a ticker that isn't known yet. An import is no trade: it moves no money.
```json
{ "ticker": "AAPL", "name": "Apple Inc.", "type": "stock" | "etf" | "fund", "shares": 10.5, "cost_basis": 4000.00, "currency": "USD" | "TWD", "items": [{ "id": "…", "date": "2026-12-14", "shares": 10.5, "cost_basis": 4000.00 }] }
```
`currency` determines the trading market, not `ticker` alone — a TWD ticker without a
`.` in it (e.g. `0050`) gets a `.TW` suffix automatically when the server fetches its
live price from Yahoo Finance. Don't add `.TW` yourself.

### Cash Flow — `/api/cash-flow` (open month only)
`GET` list · `POST` create · `PUT /:id` update · `DELETE /:id`
```json
{
  "date": "2026-07-19",
  "description": "Dinner with friends",
  "category": "Food & Dining",
  "amount": 850.0,
  "currency": "USD" | "TWD",
  "type": "inflow" | "outflow",
  "step": "paycheck" | "cards" | "banks",
  "spending_type": "fixed" | "flexible" | "one_off",
  "tag": "Osaka 2027-04",
  "payment_source": "Sample Visa",
  "purchase_date": "2026-06-21",
  "account_id": "id from /api/bank-accounts",
  "cash_withdrawn": false
}
```
Everything from `step` on is optional. Left out of a `POST`, it gets the
default; left out of a `PUT`, the stored value stays. An empty string clears `tag`,
`payment_source`, `purchase_date` or `account_id`. The default `step` is `cards` with a `payment_source`,
`paycheck` for `Salary` and `Fixed Deductions`, and otherwise `banks`. Nothing checks
whether a row is there already, so look before you add one. `account_id` is the bank the money moved in or out of. Set it
on every `banks` row; other steps never have one. `cash_withdrawn` marks the one row a month
for the cash taken out of its `account_id`; Banks shows it on its own line. Dividends don't go here: see Trades.
`category` must be exactly one of the values listed under **Database** above
(case-sensitive, or the insert fails a CHECK constraint); `type` must match that
category's listed direction.

### Paychecks — `POST /api/paychecks`
Replaces a month's paycheck with these lines, all or nothing: a line left out is deleted.
Give a line its `id` to keep it. Every line gets `step: "paycheck"`.
```json
{ "month": "2026-12", "lines": [{ "id": "", "date": "2026-12-25", "description": "Salary", "category": "Salary", "amount": 100000.0, "currency": "TWD", "type": "inflow" }] }
```

### Historical Assets (Asset Growth Ledger Snapshots, read-only) — `GET /api/historical-assets`
One row per saved month: `month`, `bank_usd`, `bank_twd`, `market_value_usd`, `market_value_twd`,
`cost_basis_usd`, `cost_basis_twd`, `usd_twd_rate`, `imported_usd` and `imported_twd` (the cost of shares
imported that month), `corrected_usd` and `corrected_twd` (what corrections by hand added to the cost of what is held),
`updated_at` and `closed_at`. Only Snapshots below writes them.

Every USD amount elsewhere in the app that needs to be shown or summed in TWD is
converted using **that transaction's own month's** `usd_twd_rate` from this table (found
by matching `date[0:7]` to `month`), not a single live rate — this is what makes
historical charts accurate as the exchange rate drifts over time. Get this value right.

### Snapshots (Month close) — `POST /api/snapshots`
```json
{ "month": "2026-12", "close": false, "prices": { "TICKER": 12.3 }, "usd_twd_rate": 32.1 }
```
This updates the month, so only do it when I ask. Only `month` is required.
It works from the month's first day on. With `close: true` it also closes the month, for good, which works
from its last day on. The month before must be closed first, and a closed month can't be updated again.
It also copies the month's items for the other tabs. The server prices
every holding live, then saves the totals, each holding and each balance together,
replacing that month if it exists. If a price or the rate can't be found it saves
nothing and returns `422` with `missing_prices` and `missing_rate`. `prices` and
`usd_twd_rate` fill those gaps only; ask me for the values, never guess them.
Read the saved details at `GET /api/holding-snapshots` and `GET /api/balance-snapshots`.

### Loans — `/api/loans`
`GET` list · `POST` create · `PUT /:id` update · `DELETE /:id`
```json
{ "name": "Car Loan", "currency": "TWD", "balance": 100000.0, "updated_date": "2026-12-25" }
```
`updated_date` is when the balance was last confirmed: send today with a new balance. Left out of a `PUT`,
it stays. A balance is never estimated: an update saves the one stored here, and past months keep theirs.

### Trades — `/api/trades`
`GET` list · `POST` create · `PUT /:id` update · `DELETE /:id`
```json
{
  "date": "2026-11-25", "kind": "buy" | "sell" | "vest" | "option_premium" | "dividend",
  "ticker": "AAPL", "shares": 10, "amount": 3000.0,
  "currency": "USD", "note": "",
  "name": "Apple Inc.", "holding_type": "stock" | "etf" | "fund"
}
```
**A trade changes what I hold at the next update of its month.** Each `buy` and `vest` becomes an item of
its own in `investments`, with its date, units and cost. A `sell` takes units from the oldest item first (FIFO),
and an item with nothing left is deleted. The server writes what those units had cost in the sale's `cost_basis`.
An update applies each trade once and logs in `investment_changes` what it did to each item, so the next one skips it
and a corrected cost stays. If an applied trade was changed or deleted, or an older one was added since, the next update
reverts the log back to that date and applies the rest again, in order of date. Corrections by hand are in the log too and are
applied again, except one that followed a changed or deleted trade on the same item: that one is undone. A close empties the log. Selling more than I held on that
date is refused with `400`. Only trades of the open month can change.

| Kind | Units | Cost |
|---|---|---|
| `buy` | + `shares` | + `amount` paid |
| `vest` | + `shares` kept | + `amount`: their value that day |
| `sell` | − `shares`, oldest first | − what those units had cost |
| `option_premium` | no change | no change |
| `dividend`, also for fund payouts | no change | no change |

- Shares I owned before Aura aren't trades: import them, see Investments.
- Never send `cost_basis`: it is ignored.
- Splits and stock dividends aren't trades: correct the units of the items instead, after I confirm.
- `name` and `holding_type` are needed only when a `buy` or `vest` starts a new holding.
- `bank_accounts` don't follow trades; update them at Month close.
- A `dividend` has no `shares`. `amount` is what arrived, after withheld tax, and `note` is its
  name (`AAPL Dividend`).
- Log each event once: everything from investments here, everything else in `cash_flow`.

### Trips — `/api/trips`
`GET` lists `{ "tag", "start_date", "end_date" }`; the dates may be `null`. `POST` makes a tag a trip
or changes its dates. `DELETE /:tag` makes it a project; its rows keep the tag. A project with rows
in a closed month can't become a trip, nor such a trip a project (`409`).
```json
{ "tag": "Osaka 2027-04", "start_date": "2027-04-02", "end_date": "2027-04-07" }
```

### Valuation (read-only) — `GET /api/valuation`
Live-fetched, not cached: `{ "rates": [{ "pair": "USD_TWD", "rate": 32.13 }], "prices": [{ "ticker": "AAPL", "price": 213.5, "currency": "USD" }] }`
A price or rate that couldn't be fetched is left out, never replaced with a guess.

### Pages (read-only) — `GET /api/pages/…`
What each tab shows, worked out by the server: `overview?range=1y` (or `ytd`, `3y`),
`spending?year=2026`, `investments`, `history`, `history/2026-12`, `search?q=words` and `close`. Use them for totals instead of adding rows up. Every answer is
`{ "now": …, "page": … }`; the fields are described in `server/src/pages/`. `close` includes what waits for an
update, the other pages don't. They use the prices that `GET /api/valuation` or an update fetched last, also for
the open month on Overview and History, or those of the last update where none was found. A closed month keeps its own.
The browser calculates no figures itself: a new one belongs in `server/src/pages/` or `server/src/figures.rs`.

## Snapshotting Monthly Wealth

Updating is mine to do in the Month close tab. Before closing a month, the tab also
refuses while this month's balances aren't entered, and reminds me of what usually comes. Money without a record is
only shown, as "Not explained". The API checks none of this. If I ask you to do it, make sure bank and loan
balances are current, then `POST /api/snapshots` with the month.

## Keeping This File Accurate

This file owns everything above — Core Rules, run/check commands, the database schema
and category conventions, the credit-card logging workflow, the API reference, and the
snapshot recipe. If a change touches any of it — a new/renamed endpoint, a changed
field, an added/removed category, a changed run/check command, or a change to the
snapshot procedure — update this file in the same change. Run/check commands and the
feature set are also documented in `README.md` for human readers; this file never
reads from it, but if your change affects what's written there, update `README.md`
too, in the same change. The tables are documented for human readers in `docs/database.md`: update it with every migration. `docs/user-guide.md` describes how the app is used and what its figures mean, and `docs/architecture.md` how it is built: update them when a change makes them wrong. A stale doc is worse than no doc, since it actively misleads
whoever (or whatever) reads it next instead of just leaving them to check the source.
