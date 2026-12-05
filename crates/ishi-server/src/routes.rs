//! Handlers for enrollments, sync, accounts, transactions, categories, and rules.

use axum::extract::State;
use axum::http::StatusCode;
use ishi_core::{AccountId, Categorization, CategoryId, Rule, RuleId, TransactionId, UserId};
use sqlx::{FromRow, QueryBuilder, Sqlite};

use crate::api::{
    Account, Category, CreateCategoryRequest, Enrollment, EnrollmentId, LinkEnrollmentRequest,
    Owner, RuleInput, SyncRun, Transaction, TransactionPage, TransactionQuery,
    UpdateCategoryRequest, UpdateTransactionRequest,
};
use crate::auth::CurrentUser;
use crate::error::{ApiResult, AppError};
use crate::extract::{Json, Path, Query};
use crate::state::AppState;
use crate::store::{self, RuleRow, TxRow, matcher_columns, parse_enum, rule_columns, tx_columns};
use crate::sync;

type JsonOut<T> = axum::Json<T>;

fn unique_violation(e: sqlx::Error, what: &str) -> AppError {
    match e {
        sqlx::Error::Database(db) if db.is_unique_violation() => {
            AppError::Conflict(format!("{what} already exists"))
        }
        other => other.into(),
    }
}

/// A table a request may reference by id.
#[derive(Clone, Copy)]
enum Table {
    Accounts,
    Categories,
}

impl Table {
    const fn exists_sql(self) -> &'static str {
        match self {
            Table::Accounts => "SELECT EXISTS (SELECT 1 FROM accounts WHERE id = ?)",
            Table::Categories => "SELECT EXISTS (SELECT 1 FROM categories WHERE id = ?)",
        }
    }
}

async fn exists(state: &AppState, table: Table, id: i64) -> ApiResult<bool> {
    Ok(sqlx::query_scalar(table.exists_sql())
        .bind(id)
        .fetch_one(&state.db)
        .await?)
}

// Enrollments

#[derive(FromRow)]
struct EnrollmentRow {
    id: i64,
    institution: String,
    status: String,
    last_synced_at: Option<chrono::DateTime<chrono::Utc>>,
    last_error: Option<String>,
    owner_id: i64,
    owner_name: String,
}

/// The enrollment select with its owner, as a string literal for `concat!`.
macro_rules! enrollment_select {
    () => {
        "SELECT e.id, e.institution, e.status, e.last_synced_at, e.last_error, \
         u.id AS owner_id, u.name AS owner_name FROM enrollments e JOIN users u ON u.id = e.owner_id"
    };
}

impl TryFrom<EnrollmentRow> for Enrollment {
    type Error = sqlx::Error;
    fn try_from(r: EnrollmentRow) -> sqlx::Result<Enrollment> {
        Ok(Enrollment {
            id: EnrollmentId(r.id),
            institution: r.institution,
            owner: Owner {
                id: UserId(r.owner_id),
                name: r.owner_name,
            },
            status: parse_enum("enrollment status", &r.status)?,
            last_synced_at: r.last_synced_at,
            last_error: r.last_error,
        })
    }
}

pub(crate) async fn list_enrollments(
    State(state): State<AppState>,
    _: CurrentUser,
) -> ApiResult<JsonOut<Vec<Enrollment>>> {
    let rows: Vec<EnrollmentRow> = sqlx::query_as(concat!(enrollment_select!(), " ORDER BY e.id"))
        .fetch_all(&state.db)
        .await?;
    Ok(axum::Json(
        rows.into_iter()
            .map(Enrollment::try_from)
            .collect::<sqlx::Result<_>>()?,
    ))
}

pub(crate) async fn link_enrollment(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Json(req): Json<LinkEnrollmentRequest>,
) -> ApiResult<(StatusCode, JsonOut<Enrollment>)> {
    let (token, provider_id, institution) = (
        req.access_token.trim(),
        req.enrollment_id.trim(),
        req.institution.trim(),
    );
    if token.is_empty() || provider_id.is_empty() || institution.is_empty() {
        return Err(AppError::BadRequest(
            "access_token, enrollment_id, and institution are required".into(),
        ));
    }
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO enrollments (provider_id, access_token, owner_id, institution, status) VALUES (?, ?, ?, ?, 'active') \
         ON CONFLICT (provider_id) DO UPDATE SET access_token = excluded.access_token, \
         institution = excluded.institution, status = 'active', last_error = NULL RETURNING id",
    )
    .bind(provider_id)
    .bind(token)
    .bind(user.0)
    .bind(institution)
    .fetch_one(&state.db)
    .await?;
    let row: EnrollmentRow = sqlx::query_as(concat!(enrollment_select!(), " WHERE e.id = ?"))
        .bind(id)
        .fetch_one(&state.db)
        .await?;
    Ok((StatusCode::CREATED, axum::Json(row.try_into()?)))
}

pub(crate) async fn delete_enrollment(
    State(state): State<AppState>,
    _: CurrentUser,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    let done = sqlx::query("DELETE FROM enrollments WHERE id = ?")
        .bind(id)
        .execute(&state.db)
        .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound("enrollment"));
    }
    store::recategorize(&state).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) async fn run_sync(
    State(state): State<AppState>,
    _: CurrentUser,
) -> ApiResult<JsonOut<SyncRun>> {
    Ok(axum::Json(sync::trigger(&state).await?))
}

// Accounts

#[derive(FromRow)]
struct AccountRow {
    id: i64,
    name: String,
    #[sqlx(rename = "type")]
    kind: String,
    subtype: String,
    last4: String,
    balance: Option<i64>,
    institution: String,
    owner_id: i64,
    owner_name: String,
}

pub(crate) async fn list_accounts(
    State(state): State<AppState>,
    _: CurrentUser,
) -> ApiResult<JsonOut<Vec<Account>>> {
    let rows: Vec<AccountRow> = sqlx::query_as(
        "SELECT a.id, a.name, a.type, a.subtype, a.last4, a.balance, e.institution, u.id AS owner_id, \
         u.name AS owner_name FROM accounts a JOIN enrollments e ON e.id = a.enrollment_id \
         JOIN users u ON u.id = e.owner_id ORDER BY u.id, a.id",
    )
    .fetch_all(&state.db)
    .await?;
    let accounts = rows
        .into_iter()
        .map(|r| {
            Ok(Account {
                id: AccountId(r.id),
                name: r.name,
                kind: parse_enum("account type", &r.kind)?,
                subtype: parse_enum("account subtype", &r.subtype)?,
                last4: r.last4,
                institution: r.institution,
                owner: Owner {
                    id: UserId(r.owner_id),
                    name: r.owner_name,
                },
                balance: r.balance.map(ishi_core::Money),
            })
        })
        .collect::<sqlx::Result<_>>()?;
    Ok(axum::Json(accounts))
}

// Transactions

const PAGE_SIZE: usize = 100;

/// A keyset cursor, `"<date>_<id>"`, pointing at the last row of the previous page.
fn parse_cursor(raw: &str) -> ApiResult<(chrono::NaiveDate, i64)> {
    let bad = || AppError::BadRequest(format!("invalid cursor {raw:?}"));
    let (date, id) = raw.split_once('_').ok_or_else(bad)?;
    Ok((
        date.parse().map_err(|_| bad())?,
        id.parse().map_err(|_| bad())?,
    ))
}

pub(crate) async fn list_transactions(
    State(state): State<AppState>,
    _: CurrentUser,
    Query(q): Query<TransactionQuery>,
) -> ApiResult<JsonOut<TransactionPage>> {
    let mut sql: QueryBuilder<Sqlite> = QueryBuilder::new(concat!(
        "SELECT ",
        tx_columns!(),
        " FROM transactions t JOIN accounts a ON a.id = t.account_id \
         JOIN enrollments e ON e.id = a.enrollment_id WHERE 1 = 1"
    ));
    if let Some(m) = q.month {
        sql.push(" AND t.date >= ")
            .push_bind(m.first_day())
            .push(" AND t.date <= ")
            .push_bind(m.last_day());
    }
    if let Some(c) = q.category {
        sql.push(" AND t.category_id = ").push_bind(c.0);
    }
    if let Some(a) = q.account {
        sql.push(" AND t.account_id = ").push_bind(a.0);
    }
    if let Some(o) = q.owner {
        sql.push(" AND e.owner_id = ").push_bind(o.0);
    }
    match q.uncategorized {
        Some(true) => sql.push(" AND t.categorization = 'uncategorized'"),
        Some(false) => sql.push(" AND t.categorization <> 'uncategorized'"),
        None => &mut sql,
    };
    if let Some(text) = q.q.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        let escaped = text
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        let like = format!("%{escaped}%");
        sql.push(" AND (t.merchant LIKE ")
            .push_bind(like.clone())
            .push(" ESCAPE '\\' OR t.description LIKE ");
        sql.push_bind(like).push(" ESCAPE '\\')");
    }
    if let Some(raw) = &q.cursor {
        let (date, id) = parse_cursor(raw)?;
        sql.push(" AND (t.date < ")
            .push_bind(date)
            .push(" OR (t.date = ")
            .push_bind(date);
        sql.push(" AND t.id < ").push_bind(id).push("))");
    }
    sql.push(" ORDER BY t.date DESC, t.id DESC LIMIT ")
        .push_bind(i64::try_from(PAGE_SIZE + 1).unwrap_or(i64::MAX));
    let mut rows: Vec<TxRow> = sql.build_query_as().fetch_all(&state.db).await?;
    let next_cursor = if rows.len() > PAGE_SIZE {
        rows.truncate(PAGE_SIZE);
        rows.last().map(|r| format!("{}_{}", r.date, r.id))
    } else {
        None
    };
    let model = state.model();
    let items = rows
        .into_iter()
        .map(|r| r.into_api(&model))
        .collect::<sqlx::Result<_>>()?;
    Ok(axum::Json(TransactionPage { items, next_cursor }))
}

async fn load_transaction(state: &AppState, id: i64) -> ApiResult<Transaction> {
    let row: TxRow = sqlx::query_as(concat!(
        "SELECT ",
        tx_columns!(),
        " FROM transactions t WHERE t.id = ?"
    ))
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .ok_or(AppError::NotFound("transaction"))?;
    Ok(row.into_api(&state.model())?)
}

pub(crate) async fn update_transaction(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Path(id): Path<i64>,
    Json(req): Json<UpdateTransactionRequest>,
) -> ApiResult<JsonOut<Transaction>> {
    if !exists(&state, Table::Categories, req.category_id.0).await? {
        return Err(AppError::BadRequest(format!(
            "unknown category {}",
            req.category_id
        )));
    }
    let manual = Categorization::Manual {
        category: req.category_id,
        by: user,
    };
    let mut tx = state.db.begin().await?;
    if !store::set_categorization(&mut tx, TransactionId(id), manual, None).await? {
        return Err(AppError::NotFound("transaction"));
    }
    if req.create_rule.unwrap_or(false) {
        let merchant: String = sqlx::query_scalar("SELECT merchant FROM transactions WHERE id = ?")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        // "Always categorize <merchant> as <category>": reuse a plain merchant rule if one exists.
        let existing: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM rules WHERE match_type = 'merchant_equals' AND match_value = ? COLLATE NOCASE \
             AND amount_min IS NULL AND amount_max IS NULL AND account_id IS NULL ORDER BY priority, id LIMIT 1",
        )
        .bind(merchant.trim())
        .fetch_optional(&mut *tx)
        .await?;
        match existing {
            Some(rule) => {
                sqlx::query("UPDATE rules SET category_id = ? WHERE id = ?")
                    .bind(req.category_id.0)
                    .bind(rule)
                    .execute(&mut *tx)
                    .await?;
            }
            None => {
                // Exact merchant rules go first: they are the most specific.
                sqlx::query(
                    "INSERT INTO rules (priority, match_type, match_value, category_id) \
                     SELECT COALESCE(MIN(priority), 1) - 1, 'merchant_equals', ?, ? FROM rules",
                )
                .bind(merchant.trim())
                .bind(req.category_id.0)
                .execute(&mut *tx)
                .await?;
            }
        }
    }
    tx.commit().await?;
    store::recategorize(&state).await?;
    Ok(axum::Json(load_transaction(&state, id).await?))
}

// Categories

#[derive(FromRow)]
struct CategoryRow {
    id: i64,
    name: String,
    kind: String,
    grp: String,
    color: String,
    archived: bool,
}

impl TryFrom<CategoryRow> for Category {
    type Error = sqlx::Error;
    fn try_from(r: CategoryRow) -> sqlx::Result<Category> {
        Ok(Category {
            id: CategoryId(r.id),
            name: r.name,
            kind: parse_enum("category kind", &r.kind)?,
            group: r.grp,
            color: r.color,
            archived: r.archived,
        })
    }
}

async fn load_category(state: &AppState, id: i64) -> ApiResult<Category> {
    let row: CategoryRow =
        sqlx::query_as("SELECT id, name, kind, grp, color, archived FROM categories WHERE id = ?")
            .bind(id)
            .fetch_optional(&state.db)
            .await?
            .ok_or(AppError::NotFound("category"))?;
    Ok(row.try_into()?)
}

fn validate_category(name: &str, group: &str, color: &str) -> ApiResult<()> {
    if name.trim().is_empty() || group.trim().is_empty() {
        return Err(AppError::BadRequest(
            "name and group must not be empty".into(),
        ));
    }
    let hex = color.strip_prefix('#').unwrap_or("");
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(AppError::BadRequest(format!(
            "color {color:?} must look like #22c55e"
        )));
    }
    Ok(())
}

fn kind_str(kind: ishi_core::CategoryKind) -> &'static str {
    match kind {
        ishi_core::CategoryKind::Expense => "expense",
        ishi_core::CategoryKind::Income => "income",
        ishi_core::CategoryKind::Transfer => "transfer",
    }
}

pub(crate) async fn list_categories(
    State(state): State<AppState>,
    _: CurrentUser,
) -> ApiResult<JsonOut<Vec<Category>>> {
    let rows: Vec<CategoryRow> = sqlx::query_as(
        "SELECT id, name, kind, grp, color, archived FROM categories ORDER BY grp, name",
    )
    .fetch_all(&state.db)
    .await?;
    Ok(axum::Json(
        rows.into_iter()
            .map(Category::try_from)
            .collect::<sqlx::Result<_>>()?,
    ))
}

pub(crate) async fn create_category(
    State(state): State<AppState>,
    _: CurrentUser,
    Json(req): Json<CreateCategoryRequest>,
) -> ApiResult<(StatusCode, JsonOut<Category>)> {
    validate_category(&req.name, &req.group, &req.color)?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO categories (name, kind, grp, color) VALUES (?, ?, ?, ?) RETURNING id",
    )
    .bind(req.name.trim())
    .bind(kind_str(req.kind))
    .bind(req.group.trim())
    .bind(req.color.to_lowercase())
    .fetch_one(&state.db)
    .await
    .map_err(|e| unique_violation(e, "category"))?;
    Ok((
        StatusCode::CREATED,
        axum::Json(load_category(&state, id).await?),
    ))
}

pub(crate) async fn update_category(
    State(state): State<AppState>,
    _: CurrentUser,
    Path(id): Path<i64>,
    Json(req): Json<UpdateCategoryRequest>,
) -> ApiResult<JsonOut<Category>> {
    let current = load_category(&state, id).await?;
    let name = req.name.unwrap_or(current.name);
    let group = req.group.unwrap_or(current.group);
    let color = req.color.unwrap_or(current.color);
    validate_category(&name, &group, &color)?;
    sqlx::query(
        "UPDATE categories SET name = ?, kind = ?, grp = ?, color = ?, archived = ? WHERE id = ?",
    )
    .bind(name.trim())
    .bind(kind_str(req.kind.unwrap_or(current.kind)))
    .bind(group.trim())
    .bind(color.to_lowercase())
    .bind(req.archived.unwrap_or(current.archived))
    .bind(id)
    .execute(&state.db)
    .await
    .map_err(|e| unique_violation(e, "category"))?;
    Ok(axum::Json(load_category(&state, id).await?))
}

/// Deletes a category, its rules, and its assignments. Its transactions go back to review.
pub(crate) async fn delete_category(
    State(state): State<AppState>,
    _: CurrentUser,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    let mut tx = state.db.begin().await?;
    sqlx::query(
        "UPDATE transactions SET categorization = 'uncategorized', category_id = NULL, categorized_by = NULL, \
         rule_id = NULL, confidence = NULL, transfer_id = NULL WHERE category_id = ?",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    let done = sqlx::query("DELETE FROM categories WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound("category"));
    }
    tx.commit().await?;
    store::recategorize(&state).await?;
    Ok(StatusCode::NO_CONTENT)
}

// Rules

async fn load_rule(state: &AppState, id: i64) -> ApiResult<Rule> {
    let row: RuleRow = sqlx::query_as(concat!(
        "SELECT ",
        rule_columns!(),
        " FROM rules WHERE id = ?"
    ))
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .ok_or(AppError::NotFound("rule"))?;
    Ok(row.try_into()?)
}

async fn validate_rule(state: &AppState, input: &RuleInput) -> ApiResult<()> {
    if !exists(state, Table::Categories, input.category.0).await? {
        return Err(AppError::BadRequest(format!(
            "unknown category {}",
            input.category
        )));
    }
    if let Some(a) = input.account
        && !exists(state, Table::Accounts, a.0).await?
    {
        return Err(AppError::BadRequest(format!("unknown account {a}")));
    }
    Ok(())
}

pub(crate) async fn list_rules(
    State(state): State<AppState>,
    _: CurrentUser,
) -> ApiResult<JsonOut<Vec<Rule>>> {
    let mut conn = state.db.acquire().await?;
    Ok(axum::Json(store::load_rules(&mut conn).await?))
}

pub(crate) async fn create_rule(
    State(state): State<AppState>,
    _: CurrentUser,
    Json(input): Json<RuleInput>,
) -> ApiResult<(StatusCode, JsonOut<Rule>)> {
    validate_rule(&state, &input).await?;
    let (match_type, match_value) = matcher_columns(&input.matcher);
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO rules (priority, match_type, match_value, amount_min, amount_max, account_id, category_id) \
         SELECT COALESCE(?, (SELECT COALESCE(MAX(priority), -1) + 1 FROM rules)), ?, ?, ?, ?, ?, ? RETURNING id",
    )
    .bind(input.priority)
    .bind(match_type)
    .bind(match_value)
    .bind(input.amount.min().map(|m| m.0))
    .bind(input.amount.max().map(|m| m.0))
    .bind(input.account.map(|a| a.0))
    .bind(input.category.0)
    .fetch_one(&state.db)
    .await?;
    store::recategorize(&state).await?;
    Ok((
        StatusCode::CREATED,
        axum::Json(load_rule(&state, id).await?),
    ))
}

/// Replaces a rule. An omitted `priority` keeps the current one.
pub(crate) async fn update_rule(
    State(state): State<AppState>,
    _: CurrentUser,
    Path(id): Path<i64>,
    Json(input): Json<RuleInput>,
) -> ApiResult<JsonOut<Rule>> {
    validate_rule(&state, &input).await?;
    let (match_type, match_value) = matcher_columns(&input.matcher);
    let done = sqlx::query(
        "UPDATE rules SET priority = COALESCE(?, priority), match_type = ?, match_value = ?, amount_min = ?, \
         amount_max = ?, account_id = ?, category_id = ? WHERE id = ?",
    )
    .bind(input.priority)
    .bind(match_type)
    .bind(match_value)
    .bind(input.amount.min().map(|m| m.0))
    .bind(input.amount.max().map(|m| m.0))
    .bind(input.account.map(|a| a.0))
    .bind(input.category.0)
    .bind(id)
    .execute(&state.db)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound("rule"));
    }
    store::recategorize(&state).await?;
    Ok(axum::Json(load_rule(&state, id).await?))
}

pub(crate) async fn delete_rule(
    State(state): State<AppState>,
    _: CurrentUser,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    let done = sqlx::query("DELETE FROM rules WHERE id = ?")
        .bind(id)
        .execute(&state.db)
        .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound("rule"));
    }
    store::recategorize(&state).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Up to this many matches come back from a preview, newest first.
const PREVIEW_LIMIT: usize = 200;

/// Dry run: the transactions the rule would match, whatever their current category.
pub(crate) async fn preview_rule(
    State(state): State<AppState>,
    _: CurrentUser,
    Json(input): Json<RuleInput>,
) -> ApiResult<JsonOut<Vec<Transaction>>> {
    let rule = Rule {
        id: RuleId(0),
        priority: input.priority.unwrap_or(0),
        matcher: input.matcher,
        amount: input.amount,
        account: input.account,
        category: input.category,
    };
    let rows: Vec<TxRow> = sqlx::query_as(concat!(
        "SELECT ",
        tx_columns!(),
        " FROM transactions t ORDER BY t.date DESC, t.id DESC"
    ))
    .fetch_all(&state.db)
    .await?;
    let model = state.model();
    let mut out = Vec::new();
    for row in rows {
        if out.len() == PREVIEW_LIMIT {
            break;
        }
        if rule.matches(&row.details()?) {
            out.push(row.into_api(&model)?);
        }
    }
    Ok(axum::Json(out))
}
