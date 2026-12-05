CREATE TABLE users (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL CHECK (length(trim(name)) > 0),
    email TEXT NOT NULL UNIQUE COLLATE NOCASE,
    password_hash TEXT NOT NULL
);

CREATE TABLE sessions (
    token TEXT PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    -- Unix seconds.
    expires_at INTEGER NOT NULL
);

CREATE TABLE enrollments (
    id INTEGER PRIMARY KEY,
    provider_id TEXT NOT NULL UNIQUE,
    access_token TEXT NOT NULL,
    owner_id INTEGER NOT NULL REFERENCES users(id),
    institution TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('active', 'disconnected')),
    last_synced_at TEXT,
    last_error TEXT
);

-- The owner is the enrollment's owner. It is joined, not copied.
CREATE TABLE accounts (
    id INTEGER PRIMARY KEY,
    enrollment_id INTEGER NOT NULL REFERENCES enrollments(id) ON DELETE CASCADE,
    provider_id TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    type TEXT NOT NULL CHECK (type IN ('depository', 'credit')),
    subtype TEXT NOT NULL,
    last4 TEXT NOT NULL,
    -- Normalized cents: a credit card balance owed is negative.
    balance INTEGER
);

CREATE TABLE categories (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE CHECK (length(trim(name)) > 0),
    kind TEXT NOT NULL CHECK (kind IN ('expense', 'income', 'transfer')),
    grp TEXT NOT NULL,
    color TEXT NOT NULL,
    archived INTEGER NOT NULL DEFAULT 0 CHECK (archived IN (0, 1))
);

CREATE TABLE rules (
    id INTEGER PRIMARY KEY,
    priority INTEGER NOT NULL,
    match_type TEXT NOT NULL CHECK (match_type IN ('merchant_equals', 'merchant_contains', 'description_contains')),
    match_value TEXT NOT NULL CHECK (length(trim(match_value)) > 0),
    amount_min INTEGER CHECK (amount_min >= 0),
    amount_max INTEGER CHECK (amount_max >= 0),
    account_id INTEGER REFERENCES accounts(id) ON DELETE CASCADE,
    category_id INTEGER NOT NULL REFERENCES categories(id) ON DELETE CASCADE,
    CHECK (amount_min IS NULL OR amount_max IS NULL OR amount_min <= amount_max)
);

-- Each categorization kind owns exactly the columns it needs. rule_id is a
-- historical record and survives the rule's deletion, so it has no foreign key.
CREATE TABLE transactions (
    id INTEGER PRIMARY KEY,
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    provider_id TEXT NOT NULL,
    date TEXT NOT NULL,
    amount INTEGER NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('pending', 'posted')),
    merchant TEXT NOT NULL,
    description TEXT NOT NULL,
    provider_category TEXT,
    categorization TEXT NOT NULL CHECK (categorization IN ('uncategorized', 'manual', 'rule', 'model')),
    category_id INTEGER REFERENCES categories(id),
    categorized_by INTEGER REFERENCES users(id),
    rule_id INTEGER,
    confidence REAL,
    UNIQUE (account_id, provider_id),
    CHECK ((categorization = 'uncategorized') = (category_id IS NULL)),
    CHECK ((categorization = 'manual') = (categorized_by IS NOT NULL)),
    CHECK ((categorization = 'rule') = (rule_id IS NOT NULL)),
    CHECK ((categorization = 'model') = (confidence IS NOT NULL))
);
CREATE INDEX transactions_by_date ON transactions (date, id);
CREATE INDEX transactions_by_category ON transactions (category_id, date);
CREATE INDEX transactions_uncategorized ON transactions (categorization) WHERE categorization = 'uncategorized';

CREATE TABLE budget_assignments (
    category_id INTEGER NOT NULL REFERENCES categories(id) ON DELETE CASCADE,
    month TEXT NOT NULL,
    assigned INTEGER NOT NULL,
    PRIMARY KEY (category_id, month)
);

-- One row per sync of every active enrollment. errors is a JSON array of
-- {"enrollment": id, "message": text}.
CREATE TABLE sync_runs (
    id INTEGER PRIMARY KEY,
    started_at TEXT NOT NULL,
    finished_at TEXT,
    outcome TEXT NOT NULL CHECK (outcome IN ('running', 'ok', 'partial', 'failed', 'interrupted')),
    added INTEGER NOT NULL DEFAULT 0,
    updated INTEGER NOT NULL DEFAULT 0,
    removed INTEGER NOT NULL DEFAULT 0,
    errors TEXT NOT NULL DEFAULT '[]'
);

INSERT INTO categories (name, kind, grp, color) VALUES
    ('Rent & Mortgage', 'expense', 'Essentials', '#6366f1'),
    ('Groceries', 'expense', 'Essentials', '#22c55e'),
    ('Utilities', 'expense', 'Essentials', '#0ea5e9'),
    ('Transportation', 'expense', 'Essentials', '#f59e0b'),
    ('Health', 'expense', 'Essentials', '#ef4444'),
    ('Dining', 'expense', 'Lifestyle', '#f97316'),
    ('Shopping', 'expense', 'Lifestyle', '#ec4899'),
    ('Entertainment', 'expense', 'Lifestyle', '#a855f7'),
    ('Subscriptions', 'expense', 'Lifestyle', '#8b5cf6'),
    ('Fitness', 'expense', 'Lifestyle', '#14b8a6'),
    ('Paycheck', 'income', 'Income', '#10b981'),
    ('Other Income', 'income', 'Income', '#84cc16'),
    ('Credit Card Payment', 'transfer', 'Transfers', '#64748b'),
    ('Transfer', 'transfer', 'Transfers', '#94a3b8');
