//! Request and response types for `/api`. Each exports to TypeScript with ts-rs.

use chrono::{DateTime, NaiveDate, Utc};
use hearth_core::{
    AccountId, Alert, AmountRange, BudgetLine, Categorization, CategoryId, CategoryKind, Money,
    Month, Pace, RuleMatch, TransactionId, TxStatus, UserId,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A Teller enrollment row id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS, sqlx::Type)]
#[serde(transparent)]
#[sqlx(transparent)]
#[ts(type = "number")]
pub struct EnrollmentId(pub i64);

/// A sync run id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS, sqlx::Type)]
#[serde(transparent)]
#[sqlx(transparent)]
#[ts(type = "number")]
pub struct SyncRunId(pub i64);

/// The error body of every failed request.
#[derive(Debug, Serialize, TS)]
pub struct ErrorBody {
    /// The error.
    pub error: ErrorDetail,
}

/// A machine-readable code and a human-readable message.
#[derive(Debug, Serialize, TS)]
pub struct ErrorDetail {
    /// Stable code: `unauthenticated`, `setup_required`, `invalid_credentials`,
    /// `bad_request`, `not_found`, `conflict`, or `internal`.
    pub code: String,
    /// Human-readable detail.
    pub message: String,
}

/// `POST /api/auth/login`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

/// The logged-in user.
#[derive(Debug, Clone, Serialize, TS)]
pub struct Me {
    pub id: UserId,
    pub name: String,
    pub email: String,
}

/// `POST /api/users`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct CreateUserRequest {
    pub name: String,
    pub email: String,
    /// At least 8 characters.
    pub password: String,
}

/// The household member who owns an enrollment or account.
#[derive(Debug, Clone, Serialize, TS)]
pub struct Owner {
    pub id: UserId,
    pub name: String,
}

/// Whether Hearth can still sync an enrollment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum EnrollmentStatus {
    Active,
    /// Teller rejected the access token. The owner must reconnect with Teller Connect.
    Disconnected,
}

/// A bank connection.
#[derive(Debug, Clone, Serialize, TS)]
pub struct Enrollment {
    pub id: EnrollmentId,
    pub institution: String,
    pub owner: Owner,
    pub status: EnrollmentStatus,
    pub last_synced_at: Option<DateTime<Utc>>,
    /// The last sync error for this enrollment, cleared by a successful sync.
    pub last_error: Option<String>,
}

/// `POST /api/enrollments`, from Teller Connect's `onSuccess`. Linking the same
/// `enrollment_id` again replaces its token and reactivates it.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct LinkEnrollmentRequest {
    pub access_token: String,
    pub enrollment_id: String,
    pub institution: String,
}

/// Teller account type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum AccountType {
    Depository,
    Credit,
}

/// Teller account subtype.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum AccountSubtype {
    Checking,
    Savings,
    MoneyMarket,
    CertificateOfDeposit,
    Treasury,
    Sweep,
    CreditCard,
}

/// A linked bank account.
#[derive(Debug, Clone, Serialize, TS)]
pub struct Account {
    pub id: AccountId,
    pub name: String,
    #[serde(rename = "type")]
    #[ts(rename = "type")]
    pub kind: AccountType,
    pub subtype: AccountSubtype,
    pub last4: String,
    pub institution: String,
    pub owner: Owner,
    /// Ledger balance in cents. A credit card balance owed is negative. Null before the first sync.
    pub balance: Option<Money>,
}

/// How a sync run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum SyncOutcome {
    Running,
    /// Every active enrollment synced.
    Ok,
    /// Some enrollments failed. See `errors`.
    Partial,
    /// Every enrollment failed.
    Failed,
    /// The server stopped mid-run.
    Interrupted,
}

/// One enrollment's failure within a run.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct SyncError {
    pub enrollment: EnrollmentId,
    pub message: String,
}

/// A sync of every active enrollment.
#[derive(Debug, Clone, Serialize, TS)]
pub struct SyncRun {
    pub id: SyncRunId,
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    pub outcome: SyncOutcome,
    /// Transactions inserted.
    pub added: u32,
    /// Existing transactions whose data changed.
    pub updated: u32,
    /// Pending transactions the bank no longer returns.
    pub removed: u32,
    pub errors: Vec<SyncError>,
}

/// A transaction as the API returns it.
#[derive(Debug, Clone, Serialize, TS)]
pub struct Transaction {
    pub id: TransactionId,
    pub account: AccountId,
    pub date: NaiveDate,
    /// Cents, outflow negative.
    pub amount: Money,
    pub status: TxStatus,
    pub merchant: String,
    pub description: String,
    pub provider_category: Option<String>,
    /// Same as `categorization.category`, repeated for convenience.
    pub category: Option<CategoryId>,
    pub categorization: Categorization,
    /// The classifier's best guess for an uncategorized transaction, even below the
    /// auto-categorize threshold. Null otherwise.
    pub suggested_category: Option<CategoryId>,
    /// For a transfer, the account that holds the other half. Null otherwise.
    pub transfer_account: Option<AccountId>,
}

/// `GET /api/transactions` query. Every filter is optional.
#[derive(Debug, Default, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(optional_fields)]
pub struct TransactionQuery {
    pub month: Option<Month>,
    pub category: Option<CategoryId>,
    pub account: Option<AccountId>,
    pub owner: Option<UserId>,
    pub uncategorized: Option<bool>,
    /// Case-insensitive substring of merchant or description.
    pub q: Option<String>,
    /// `next_cursor` from the previous page.
    pub cursor: Option<String>,
}

/// A page of transactions, newest first.
#[derive(Debug, Serialize, TS)]
pub struct TransactionPage {
    pub items: Vec<Transaction>,
    /// Pass as `cursor` for the next page. Null on the last page.
    pub next_cursor: Option<String>,
}

/// `PATCH /api/transactions/:id`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct UpdateTransactionRequest {
    pub category_id: CategoryId,
    /// Also create "always categorize <merchant> as <category>".
    #[serde(default)]
    #[ts(optional)]
    pub create_rule: Option<bool>,
}

/// A category.
#[derive(Debug, Clone, Serialize, TS)]
pub struct Category {
    pub id: CategoryId,
    pub name: String,
    pub kind: CategoryKind,
    /// Dashboard grouping such as "Essentials".
    pub group: String,
    /// `#rrggbb`.
    pub color: String,
    pub archived: bool,
}

/// `POST /api/categories`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct CreateCategoryRequest {
    pub name: String,
    pub kind: CategoryKind,
    pub group: String,
    pub color: String,
}

/// `PATCH /api/categories/:id`. Omitted fields stay unchanged.
#[derive(Debug, Default, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct UpdateCategoryRequest {
    #[ts(optional)]
    pub name: Option<String>,
    #[ts(optional)]
    pub kind: Option<CategoryKind>,
    #[ts(optional)]
    pub group: Option<String>,
    #[ts(optional)]
    pub color: Option<String>,
    #[ts(optional)]
    pub archived: Option<bool>,
}

/// Body of `POST /api/rules`, `PATCH /api/rules/:id` (full replacement), and
/// `POST /api/rules/preview`.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct RuleInput {
    /// Lower runs first. Defaults to after every existing rule.
    #[serde(default)]
    #[ts(optional)]
    pub priority: Option<i32>,
    pub matcher: RuleMatch,
    /// Bounds on the absolute amount in cents.
    #[serde(flatten)]
    #[ts(flatten)]
    pub amount: AmountRange,
    #[serde(default)]
    pub account: Option<AccountId>,
    pub category: CategoryId,
}

/// `GET /api/budget` and `GET /api/dashboard` query.
#[derive(Debug, Default, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(optional_fields)]
pub struct MonthQuery {
    /// Defaults to the current month.
    pub month: Option<Month>,
    /// Dashboard only: limit transaction figures to accounts this user owns.
    pub owner: Option<UserId>,
}

/// A budget line plus its suggested amount.
#[derive(Debug, Clone, Serialize, TS)]
pub struct BudgetLineView {
    #[serde(flatten)]
    #[ts(flatten)]
    pub line: BudgetLine,
    /// Median monthly spending over the last 6 complete months with data, rounded
    /// up to $5. Null with fewer than 2 such months.
    pub suggested: Option<Money>,
}

/// Sums across budget lines.
#[derive(Debug, Clone, Serialize, TS)]
pub struct BudgetTotals {
    pub assigned: Money,
    pub rollover: Money,
    pub activity: Money,
    pub available: Money,
    /// Income-category activity for the month.
    pub income: Money,
}

/// `GET /api/budget`.
#[derive(Debug, Clone, Serialize, TS)]
pub struct BudgetMonth {
    pub month: Month,
    /// One line per non-archived expense category.
    pub lines: Vec<BudgetLineView>,
    pub totals: BudgetTotals,
    pub alerts: Vec<Alert>,
}

/// `PUT /api/budget/:month/:category`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct AssignRequest {
    pub assigned: Money,
}

/// One day of cumulative spending. Spending is positive here.
#[derive(Debug, Clone, Serialize, TS)]
pub struct DailyPoint {
    /// Day of month, from 1.
    pub day: u32,
    /// Null for days that have not happened yet.
    pub this_month: Option<Money>,
    /// Null when last month had no such day.
    pub last_month: Option<Money>,
}

/// One expense category on the dashboard.
#[derive(Debug, Clone, Serialize, TS)]
pub struct CategorySpend {
    pub category: CategoryId,
    /// Positive for net spending.
    pub spent: Money,
    pub assigned: Money,
    /// `rollover + assigned + activity` for the household.
    pub available: Money,
    pub pace: Pace,
}

/// `GET /api/dashboard`. Spending figures are positive cents.
#[derive(Debug, Clone, Serialize, TS)]
pub struct Dashboard {
    pub month: Month,
    /// Budgeted (rollover plus assigned) minus spent.
    pub left_to_spend: Money,
    pub income: Money,
    /// Expense-category outflow net of refunds, plus uncategorized outflow.
    pub spent: Money,
    pub cumulative_daily: Vec<DailyPoint>,
    pub by_category: Vec<CategorySpend>,
    pub alerts: Vec<Alert>,
    pub needs_review_count: u32,
    /// The month's 10 newest transactions.
    pub recent: Vec<Transaction>,
}
