-- Every table of Aura. See docs/database.md for what they hold.

CREATE TABLE bank_accounts (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    currency TEXT NOT NULL CHECK (currency IN ('USD', 'TWD')),
    balance REAL NOT NULL DEFAULT 0.0,
    updated_date TEXT -- when the balance was last confirmed
);

CREATE TABLE loans (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    currency TEXT NOT NULL CHECK (currency IN ('USD', 'TWD')),
    balance REAL NOT NULL CHECK (balance >= 0),
    updated_date TEXT -- when the balance was last confirmed
);

CREATE TABLE cash_flow (
    id TEXT PRIMARY KEY,
    date TEXT NOT NULL,
    description TEXT NOT NULL,
    step TEXT NOT NULL CHECK (step IN ('paycheck', 'cards', 'banks')),
    category TEXT NOT NULL CHECK (category IN (
        'Salary', 'Bonus', 'Interest Income', 'Cashback Rewards', 'Other Income',
        'Loan Amortizations', 'Fixed Deductions', 'Food & Dining', 'Home', 'Transportation', 'Travel', 'Entertainment',
        'Children', 'Medical', 'Pet Supplies', 'Daily Living', 'Subscriptions', 'Insurance', 'Gifts', 'Taxation', 'Other Expense'
    )),
    amount REAL NOT NULL,
    currency TEXT NOT NULL CHECK (currency IN ('USD', 'TWD')),
    type TEXT NOT NULL CHECK (type IN ('inflow', 'outflow')),
    tag TEXT, -- a trip or a project
    payment_source TEXT, -- the card
    purchase_date TEXT, -- `date` is the statement's due date
    duplicate_ok INTEGER NOT NULL DEFAULT 0,
    account_id TEXT REFERENCES bank_accounts (id) ON DELETE SET NULL,
    cash_withdrawn INTEGER NOT NULL DEFAULT 0,
    spending_type TEXT CHECK (spending_type IN ('fixed', 'flexible', 'one_off'))
);

-- Tags that are trips. Every other tag is a project.
CREATE TABLE trips (
    tag TEXT PRIMARY KEY,
    start_date TEXT,
    end_date TEXT,
    CHECK (start_date <= end_date)
);

-- What a ticker is. It stays after the last unit is sold, for its past dividends.
CREATE TABLE securities (
    ticker TEXT NOT NULL,
    currency TEXT NOT NULL CHECK (currency IN ('USD', 'TWD')),
    name TEXT NOT NULL,
    type TEXT NOT NULL CHECK (type IN ('stock', 'etf', 'fund')),
    PRIMARY KEY (ticker, currency)
);

-- The items held now: one for each purchase, vest or import, so a sale can take units
-- from the oldest one first (FIFO).
CREATE TABLE investments (
    id TEXT PRIMARY KEY,
    ticker TEXT NOT NULL,
    currency TEXT NOT NULL,
    date TEXT, -- when it was bought or vested; empty if owned before Aura
    shares REAL NOT NULL CHECK (shares > 0),
    cost_basis REAL NOT NULL CHECK (cost_basis >= 0),
    FOREIGN KEY (ticker, currency) REFERENCES securities (ticker, currency)
);

CREATE TABLE trades (
    id TEXT PRIMARY KEY,
    date TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('buy', 'sell', 'vest', 'option_premium', 'dividend')),
    ticker TEXT NOT NULL,
    shares REAL NOT NULL DEFAULT 0.0,
    amount REAL NOT NULL,
    cost_basis REAL, -- sales only: what the sold units had cost
    duplicate_ok INTEGER NOT NULL DEFAULT 0,
    currency TEXT NOT NULL CHECK (currency IN ('USD', 'TWD')),
    note TEXT,
    CHECK (kind != 'sell' OR cost_basis IS NOT NULL)
);

-- Every change to `investments` since the last close, in the order they were made: one row
-- for each item that was imported or corrected by hand, or that a trade added to or took
-- from. An update can revert them from the last to the first.
CREATE TABLE investment_changes (
    id INTEGER PRIMARY KEY,
    trade_id TEXT, -- empty for an import and for a correction by hand
    kind TEXT NOT NULL CHECK (kind IN ('import', 'buy', 'vest', 'sell', 'edit')),
    date TEXT NOT NULL, -- of the trade, or the day of the import or correction
    ticker TEXT NOT NULL,
    currency TEXT NOT NULL,
    item_id TEXT NOT NULL, -- the item in `investments`; one that was sold is no longer there
    item_date TEXT, -- when it was bought or vested; empty if owned before Aura
    shares REAL NOT NULL, -- the change: below 0 for units that were sold
    cost REAL NOT NULL,
    shares_before REAL NOT NULL, -- the item before the change; 0 for a new one
    cost_before REAL NOT NULL,
    CHECK ((trade_id IS NULL) = (kind IN ('import', 'edit')))
);

-- The totals of each saved month.
CREATE TABLE historical_assets (
    month TEXT PRIMARY KEY,
    bank_usd REAL NOT NULL DEFAULT 0.0,
    bank_twd REAL NOT NULL DEFAULT 0.0,
    market_value_usd REAL NOT NULL DEFAULT 0.0,
    market_value_twd REAL NOT NULL DEFAULT 0.0,
    cost_basis_usd REAL NOT NULL DEFAULT 0.0,
    cost_basis_twd REAL NOT NULL DEFAULT 0.0,
    usd_twd_rate REAL NOT NULL DEFAULT 32.5,
    updated_at TEXT,
    closed_at TEXT,
    note TEXT, -- what explains the unexplained amount
    -- Cost that a month gained or lost without any money moving: shares that were imported,
    -- and corrections by hand that belong to no sale.
    imported_usd REAL NOT NULL DEFAULT 0.0,
    imported_twd REAL NOT NULL DEFAULT 0.0,
    corrected_usd REAL NOT NULL DEFAULT 0.0,
    corrected_twd REAL NOT NULL DEFAULT 0.0,
    -- The unexplained amount that the note was written for.
    note_usd REAL,
    note_twd REAL
);

CREATE TABLE balance_snapshots (
    month TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('account', 'loan')),
    ref_id TEXT NOT NULL,
    name TEXT NOT NULL,
    currency TEXT NOT NULL,
    balance REAL NOT NULL,
    PRIMARY KEY (month, kind, ref_id)
);

CREATE TABLE holding_snapshots (
    month TEXT NOT NULL,
    ticker TEXT NOT NULL,
    name TEXT NOT NULL,
    currency TEXT NOT NULL,
    shares REAL NOT NULL,
    price REAL NOT NULL,
    cost_basis REAL NOT NULL,
    items TEXT -- the items behind it, as JSON; empty for months saved before items existed
);

-- The open month's items as its last update sent them, as JSON.
CREATE TABLE sent_items (
    source TEXT NOT NULL CHECK (source IN ('cash_flow', 'trades')),
    id TEXT NOT NULL,
    item TEXT NOT NULL,
    PRIMARY KEY (source, id)
);
