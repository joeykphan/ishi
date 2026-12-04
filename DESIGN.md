# Hearth design: household budget, v1

Hearth is a self-hosted budget app for one household. Two people each link their bank accounts through Teller. Transactions sync automatically and get a category from rules or a local classifier. A dashboard shows where the month stands. This document is the contract that the backend and frontend both build against.

## Scope of v1

- Two user logins in one household. Each user links their own banks with Teller Connect.
- Transactions sync by polling Teller. Webhooks need a public URL, and v1 runs behind Tailscale, so polling is the only sync path.
- Users create categories. Each new transaction gets a category from a user rule, then the classifier, or lands in the review queue.
- Envelope budgets per month with rollover. Suggested budget amounts come from spending history. Pacing alerts flag categories that will overspend.
- One dashboard page plus pages for transactions, categories and rules, budget, and accounts.
- One Rust binary serves the API and the built frontend. Data lives in one SQLite file.

Out of scope for v1: push notifications, investments, bills, goals, CSV import, mobile app.

## Layout

```
Cargo.toml                 workspace
crates/hearth-core/        pure domain: types, classifier, budget math. No IO.
crates/hearth-server/      axum API, sqlx SQLite, Teller client, sync worker, auth
crates/fake-teller/        axum server that mimics the Teller API from fixtures. Used by Rust tests and e2e.
web/                       Vite + React + TypeScript
web/src/api/generated/     TypeScript types exported from Rust with ts-rs. Never edit by hand.
```

## Core types (hearth-core)

Money is `i64` minor units (cents) in a `Money` newtype. Outflow is negative and inflow is positive for every account type. The Teller adapter normalizes signs at the boundary, so nothing past the adapter knows how Teller signs amounts.

```rust
pub struct Money(pub i64);                // cents, outflow < 0
pub struct UserId(pub i64);
pub struct AccountId(pub i64);
pub struct TransactionId(pub i64);
pub struct CategoryId(pub i64);
pub struct RuleId(pub i64);
pub struct Month { year: i32, month: u32 } // "2026-12" on the wire

pub enum CategoryKind { Expense, Income, Transfer }  // Transfer is excluded from spending and budgets

pub struct Category {
    id: CategoryId, name: String, kind: CategoryKind,
    group: String,          // "Essentials", "Lifestyle", ... for dashboard grouping
    color: String,          // hex from the palette
    archived: bool,
}

pub enum TxStatus { Pending, Posted }

// Who decided the category. Manual is never overwritten by sync, rules, or the classifier.
pub enum Categorization {
    Uncategorized,                                  // in the review queue
    Manual { by: UserId },
    Rule { rule: RuleId },
    Model { confidence: f32 },                      // confidence >= threshold
}

pub struct Transaction {
    id: TransactionId, account: AccountId,
    provider_id: String,    // Teller transaction id, unique per account
    date: NaiveDate, amount: Money, status: TxStatus,
    merchant: String,       // normalized display name
    description: String,    // raw bank description
    provider_category: Option<String>,
    category: Option<CategoryId>, categorization: Categorization,
}

pub enum RuleMatch {
    MerchantEquals(String), MerchantContains(String), DescriptionContains(String),
}
pub struct Rule {
    id: RuleId, priority: i32, matcher: RuleMatch,
    amount_min: Option<Money>, amount_max: Option<Money>,
    account: Option<AccountId>, category: CategoryId,
}
```

### Categorizing a transaction

`categorize(tx, rules, model) -> Categorization` is a pure function:

1. If the transaction is already `Manual`, keep it.
2. The first matching rule by ascending `priority` wins.
3. Otherwise the classifier predicts. At or above `MODEL_THRESHOLD` (0.70), return `Model`.
4. Otherwise return `Uncategorized`.

The classifier is multinomial naive Bayes with Laplace smoothing. Features are lowercase tokens of `merchant` and `description` with digits stripped, plus `pc:<provider_category>`. It trains on transactions whose categorization is `Manual` or `Rule`. It rebuilds from the database at startup and after each manual change. A household has thousands of rows at most, so a full rebuild costs milliseconds and needs no stored model. Training never reads the classifier's own `Model` labels.

When a user sets a category by hand, the API offers "always categorize <merchant> as <category>", which creates a `MerchantEquals` rule.

### Budget math

```rust
pub struct BudgetLine {
    category: CategoryId, month: Month,
    assigned: Money,        // user-set; 0 if unset
    activity: Money,        // sum of amounts in month (expenses negative)
    rollover: Money,        // previous month's available, carried forward
    available: Money,       // rollover + assigned + activity
    pace: Pace,
}
pub enum Pace { NoBudget, OnTrack, AtRisk { projected_overspend: Money }, Over }
```

- `available(m) = available(m-1) + assigned(m) + activity(m)` for expense categories. Overspending carries forward as a negative amount, as in YNAB. The envelope opens at the category's first month with a nonzero assignment, so activity before that month never rolls over.
- `NoBudget` means nothing is assigned this month and nothing rolled over. Otherwise `Over` means `available < 0`.
- Pacing projects the month's spending as `projected = spent_so_far + expected_remaining`. `expected_remaining` is the median, over the last 6 complete months that have data, of that month's total spending minus its spending through the same day of month. A rent paid on day 1 therefore projects no more spending after day 1. With fewer than 2 such months, pacing falls back to `spent_so_far / days_elapsed * days_in_month`, and only after day 7. Before then it reports `OnTrack`. `AtRisk` means the projection exceeds `rollover + assigned`.
- `suggest(category, history)` returns the median of monthly spending over the last 6 complete months that have data, rounded up to the next $5. It returns nothing when fewer than 2 months have data.
- `Alert`s are derived on read from `Pace`. Nothing stores them.

## Storage (hearth-server, SQLite via sqlx migrations)

Tables: `users`, `sessions`, `enrollments` (Teller access token, owner user, institution, status), `accounts` (enrollment, provider id, name, type, subtype, last4, owner user, balance cache), `transactions` (unique `(account_id, provider_id)`), `categories`, `rules`, `budget_assignments` (`(category_id, month)` primary key), `sync_runs` (enrollment, started, finished, outcome, counts).

The database is the cache. The UI reads only from SQLite and never calls Teller.

## Teller integration

- `TellerClient` trait with `list_accounts`, `list_transactions(account, since)`, and `get_balances`. `HttpTeller` implements it with reqwest, mTLS (`TELLER_CERT_PATH`, `TELLER_KEY_PATH`, which sandbox does not need), and HTTP basic auth with the access token as the username. The base URL comes from `TELLER_BASE_URL` so tests point at fake-teller.
- Parse Teller JSON into private DTOs, then map them into domain types in one module. Unknown enum values become an error that the sync run records, not a panic.
- Sync is idempotent. For each active enrollment, it fetches transactions from the last 30 days, or all history on the first sync. It upserts each transaction on `(account_id, provider_id)` and deletes pending rows in the window that Teller no longer returns, because a pending transaction can be replaced when it posts. It categorizes only rows that are new or still `Uncategorized`. Running sync twice produces the same database.
- A background task syncs every `SYNC_INTERVAL_MINUTES` (default 60). `POST /api/sync` runs it on demand. One sync at a time: a second request while one runs returns the running sync's id.
- A 401 or `enrollment.disconnected` response marks the enrollment `Disconnected`. The UI then asks the owner to reconnect.

## HTTP API

JSON over `/api`, cookie session auth, and an `{ "error": { "code": "...", "message": "..." } }` error body. Request and response types live in Rust and export to `web/src/api/generated/` with ts-rs. Money serializes as an integer number of cents and dates as `YYYY-MM-DD`.

```
POST   /api/auth/login                 {email,password} -> Me
POST   /api/auth/logout
GET    /api/me                         -> Me {id,name,email}
POST   /api/users                      first run only, or by a logged-in user to add the spouse

GET    /api/enrollments                -> Enrollment[] {id,institution,owner,status,last_synced_at}
POST   /api/enrollments                {access_token,enrollment_id,institution} from Teller Connect
DELETE /api/enrollments/:id
POST   /api/sync                       -> SyncRun
GET    /api/accounts                   -> Account[] {id,name,type,last4,owner,balance}

GET    /api/transactions?month=&category=&account=&owner=&uncategorized=&q=&cursor=
PATCH  /api/transactions/:id           {category_id, create_rule?: bool}

GET/POST/PATCH/DELETE /api/categories
GET/POST/PATCH/DELETE /api/rules
POST   /api/rules/preview              Rule -> matching transactions (dry run)

GET    /api/budget?month=2026-12       -> BudgetMonth {month, lines: BudgetLine[], totals, alerts}
PUT    /api/budget/:month/:category    {assigned}
POST   /api/budget/:month/apply-suggestions

GET    /api/dashboard?month=           -> Dashboard {
         left_to_spend, income, spent, cumulative_daily: {day, this_month, last_month}[],
         by_category: {category, spent, assigned}[], alerts, needs_review_count,
         recent: Transaction[] }
```

## Frontend

Reference apps for look and flow are Copilot Money (dashboard density, cumulative spend line), Monarch (shared household view), YNAB and Actual Budget (envelope budget table), and Lunch Money (rules UX).

Dashboard, top to bottom:

1. A month switcher and an owner filter (Both, me, spouse).
2. A KPI row with left to spend, spent, income, and the number of items that need review.
3. Cumulative spending this month against last month as a line chart, with a dashed line for the budget total.
4. A category list. Each row has a progress bar for spent against assigned, a tick for where spending should be by today, and a color for pace.
5. A needs-review queue where one click accepts the suggested category or picks another.
6. Recent transactions.

Stack: React 19, Vite, TanStack Query, React Router, Tailwind, and Recharts. Use system light and dark themes.

## Tests

- hearth-core: unit tests for rule precedence, the classifier (learns from corrections, abstains below threshold), budget rollover, pacing, and suggestions.
- hearth-server: integration tests that boot the server on a temp SQLite file with fake-teller in the same process. They cover login, linking an enrollment, sync (first sync, re-sync, a pending transaction replaced by a posted one, a disconnected enrollment), categorization through the API, and budget and dashboard responses. No test needs a Teller token.
- web: Vitest and Testing Library with MSW for components. One Playwright test drives the real binary with fake-teller: log in, link, sync, categorize, and see the dashboard change.

## Running

`just dev` runs the server, fake-teller, and Vite. `just test` runs every test. For production, build one binary that embeds `web/dist`, run it on the home machine, and reach it over Tailscale.

## Deviations

The backend differs from the sections above in these ways. Each entry is the smallest choice that resolved a gap or conflict.

### Teller

- The Teller docs do not state the amount sign for each account type. The [transactions reference](https://teller.io/docs/api/account/transactions) calls `amount` "the signed amount of the transaction as a string". Its examples come from a credit account and show an ATM withdrawal as `"42.47"`, so a credit purchase is positive. The adapter keeps depository amounts as they are and negates credit amounts. It negates a credit ledger balance too, so a balance owed is negative.
- A disconnected enrollment returns 404 with a code that starts with `enrollment.disconnected`, such as `enrollment.disconnected.user_action.mfa_required`. A missing token returns 401 and a revoked token returns 403 ([errors reference](https://teller.io/docs/api/errors)). All three mark the enrollment `Disconnected`.
- Transactions are fetched with `count=250` and `start_date`, then paged with `from_id` until a page comes back short. Accounts with status `closed` are skipped, because Teller answers their transactions with 410.
- The merchant is `details.counterparty.name`, or the description when Teller has no counterparty.

### Domain types

- `Categorization` carries the category inside each variant, so an uncategorized transaction cannot hold a category. The API `Transaction` returns both `category` and `categorization`. The schema enforces the same rule with CHECK constraints.
- Rule amount bounds compare against the absolute amount, so "$10 to $50" reads the same for purchases and refunds. Negative bounds, `amount_min > amount_max`, and empty patterns are rejected. Matching ignores case. `RuleMatch` is `{"type": "merchant_equals", "value": "..."}` on the wire.
- The classifier abstains until it has seen at least two categories, and it abstains when none of a transaction's features appeared in training. With one category every posterior is 1.0, so a utility bill that shared the token "web" with the rent was labeled rent. Without the feature check an unknown merchant would get the most common category from the prior alone.

### Budget math

The Budget math section above now holds three changes. Rollover starts at the first month with a nonzero assignment, because 90 days of history from before budgeting began made every category `Over` on day one. `NoBudget` takes precedence over `Over`, so an unbudgeted category raises no alert. History-aware pacing replaces pure linear projection, because linear projection flagged a rent paid on day 1 as a large overspend on day 4.

### Sync and categorization

- `sync_runs` has one row per sync of every active enrollment, with counts and a JSON list of per-enrollment errors. Per-enrollment state lives in `enrollments.last_error`. Outcomes are `running`, `ok`, `partial`, `failed`, and `interrupted`. A run left `running` by a crash is marked `interrupted` at the next startup or the next sync.
- `POST /api/sync` waits for the run it starts. While a run is in progress it returns that run at once.
- Categorization runs after sync, at startup, and after any change to rules, categories, or a manual category. It categorizes `Uncategorized` rows, and it also moves a `Model` row to a rule that now matches it, because a rule outranks the model. It never re-predicts a `Model` row.
- When a pending row with a manual category disappears and a new row in the same account has the same merchant and amount, the new row keeps the manual category.
- `accounts` has no owner column. The owner is the enrollment's owner, joined on read.

### API

- `GET /api/users` returns every household member as `Me[]`.
- `GET /api/me` and other authenticated routes return 401 with code `setup_required` while no user exists, and `unauthenticated` otherwise. A wrong password returns `invalid_credentials`.
- Sessions last 30 days in an HttpOnly, SameSite=Lax cookie named `hearth_session`. The cookie is not marked Secure, because v1 runs over plain HTTP on Tailscale.
- `Enrollment` adds `last_error`. `owner` on enrollments and accounts is `{id, name}`. `Account` adds `subtype` and `institution`. Enum values on the wire are snake_case, such as `"active"` and `"depository"`.
- `GET /api/transactions` returns `{items, next_cursor}`, 100 per page, newest first. The cursor is opaque text. Every transaction has `suggested_category`, the classifier's top guess for an uncategorized row even below the threshold, and null otherwise.
- `PATCH /api/transactions/:id` with `create_rule: true` reuses an existing plain `MerchantEquals` rule for the merchant, or inserts one ahead of every other rule.
- `POST /api/rules` defaults `priority` to after every existing rule. `PATCH /api/rules/:id` replaces the whole rule and keeps the priority when it is omitted. `POST /api/rules/preview` returns up to 200 matches.
- `DELETE /api/categories/:id` returns the category's transactions to review and deletes its rules and assignments. The first migration seeds 14 starter categories.
- Budget lines add `suggested`. Totals are `{assigned, rollover, activity, available, income}`. An `Alert` is `{category, kind: "at_risk", projected_overspend}` or `{category, kind: "over", overspent}`. `PUT /api/budget/:month/:category` returns the whole `BudgetMonth`. `apply-suggestions` fills only lines with nothing assigned.
- The dashboard reports spending as positive cents. "Spent" is expense-category outflow net of refunds, plus uncategorized outflow. `by_category` adds `available` and `pace`. With `owner`, transaction figures cover that user's accounts, while budget figures stay household-wide. `recent` is the month's 10 newest transactions, and `needs_review_count` counts every uncategorized transaction.
- Unknown `/api` routes return the JSON error body with code `not_found`. Any other path serves `WEB_DIST`, with `index.html` as the fallback.

### Configuration

The server reads `BIND_ADDR` (default `127.0.0.1:8080`) and `DATABASE_PATH` (default `hearth.db`) in addition to `TELLER_BASE_URL`, `TELLER_CERT_PATH`, `TELLER_KEY_PATH`, `SYNC_INTERVAL_MINUTES`, and `WEB_DIST`. `SYNC_INTERVAL_MINUTES=0` turns off the background sync.
