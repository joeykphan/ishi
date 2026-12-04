-- Rebuilds transactions to allow the 'transfer' categorization. transfer_id is
-- the other half of the pair. It has no foreign key: when a pending half is
-- replaced, the next categorization pass re-pairs or releases the survivor.
CREATE TABLE transactions_new (
    id INTEGER PRIMARY KEY,
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    provider_id TEXT NOT NULL,
    date TEXT NOT NULL,
    amount INTEGER NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('pending', 'posted')),
    merchant TEXT NOT NULL,
    description TEXT NOT NULL,
    provider_category TEXT,
    categorization TEXT NOT NULL CHECK (categorization IN ('uncategorized', 'manual', 'rule', 'model', 'provider', 'transfer')),
    category_id INTEGER REFERENCES categories(id),
    categorized_by INTEGER REFERENCES users(id),
    rule_id INTEGER,
    confidence REAL,
    transfer_id INTEGER,
    UNIQUE (account_id, provider_id),
    CHECK ((categorization = 'uncategorized') = (category_id IS NULL)),
    CHECK ((categorization = 'manual') = (categorized_by IS NOT NULL)),
    CHECK ((categorization = 'rule') = (rule_id IS NOT NULL)),
    CHECK ((categorization = 'model') = (confidence IS NOT NULL)),
    CHECK ((categorization = 'transfer') = (transfer_id IS NOT NULL))
);
INSERT INTO transactions_new (id, account_id, provider_id, date, amount, status, merchant, description,
    provider_category, categorization, category_id, categorized_by, rule_id, confidence)
SELECT id, account_id, provider_id, date, amount, status, merchant, description,
    provider_category, categorization, category_id, categorized_by, rule_id, confidence
FROM transactions;
DROP TABLE transactions;
ALTER TABLE transactions_new RENAME TO transactions;
CREATE INDEX transactions_by_date ON transactions (date, id);
CREATE INDEX transactions_by_category ON transactions (category_id, date);
CREATE INDEX transactions_uncategorized ON transactions (categorization) WHERE categorization = 'uncategorized';
