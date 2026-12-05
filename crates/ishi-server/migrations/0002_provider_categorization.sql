-- Starter categories get a stable key, so the bank category table still finds
-- them after a rename.
ALTER TABLE categories ADD COLUMN starter TEXT;
CREATE UNIQUE INDEX categories_by_starter ON categories (starter);
UPDATE categories SET starter = CASE name
    WHEN 'Rent & Mortgage' THEN 'rent_mortgage'
    WHEN 'Groceries' THEN 'groceries'
    WHEN 'Utilities' THEN 'utilities'
    WHEN 'Transportation' THEN 'transportation'
    WHEN 'Health' THEN 'health'
    WHEN 'Dining' THEN 'dining'
    WHEN 'Shopping' THEN 'shopping'
    WHEN 'Entertainment' THEN 'entertainment'
    WHEN 'Subscriptions' THEN 'subscriptions'
    WHEN 'Fitness' THEN 'fitness'
    WHEN 'Paycheck' THEN 'paycheck'
    WHEN 'Other Income' THEN 'other_income'
    WHEN 'Credit Card Payment' THEN 'credit_card_payment'
    WHEN 'Transfer' THEN 'transfer'
END;

-- SQLite cannot change a CHECK constraint in place, so the table is rebuilt to
-- allow the 'provider' categorization: a category filled in from the bank's label.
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
    categorization TEXT NOT NULL CHECK (categorization IN ('uncategorized', 'manual', 'rule', 'model', 'provider')),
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
INSERT INTO transactions_new SELECT * FROM transactions;
DROP TABLE transactions;
ALTER TABLE transactions_new RENAME TO transactions;
CREATE INDEX transactions_by_date ON transactions (date, id);
CREATE INDEX transactions_by_category ON transactions (category_id, date);
CREATE INDEX transactions_uncategorized ON transactions (categorization) WHERE categorization = 'uncategorized';
