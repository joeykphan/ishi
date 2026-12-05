//! `GET /api/budget`, assignments, suggestions, and `GET /api/dashboard`.

use std::collections::{BTreeMap, HashMap};

use axum::extract::State;
use chrono::{Datelike, NaiveDate};
use ishi_core::{
    CategoryId, CategoryKind, Money, Month, MonthEntry, UserId, budget_line, first_complete_month,
    suggest,
};
use sqlx::FromRow;

use crate::api::{
    AssignRequest, BudgetLineView, BudgetMonth, BudgetTotals, CategorySpend, DailyPoint, Dashboard,
    MonthQuery,
};
use crate::auth::CurrentUser;
use crate::error::{ApiResult, AppError};
use crate::extract::{Json, Path, Query};
use crate::state::AppState;
use crate::store::{TxRow, parse_enum, tx_columns};

fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

/// Computes every non-archived expense category's line for `month`. Budgets are household-wide.
async fn budget_month(state: &AppState, month: Month, today: NaiveDate) -> ApiResult<BudgetMonth> {
    let categories: Vec<(i64, String)> =
        sqlx::query_as("SELECT id, kind FROM categories WHERE archived = 0 ORDER BY grp, name")
            .fetch_all(&state.db)
            .await?;
    let assignments: Vec<(i64, String, i64)> = sqlx::query_as(
        "SELECT category_id, month, assigned FROM budget_assignments WHERE month <= ?",
    )
    .bind(month.to_string())
    .fetch_all(&state.db)
    .await?;
    let activity: Vec<(i64, NaiveDate, i64)> = sqlx::query_as(
        "SELECT category_id, date, SUM(amount) FROM transactions \
         WHERE category_id IS NOT NULL AND date <= ? GROUP BY category_id, date",
    )
    .bind(month.last_day())
    .fetch_all(&state.db)
    .await?;

    let mut entries: HashMap<i64, BTreeMap<Month, MonthEntry>> = HashMap::new();
    for (category, m, assigned) in assignments {
        let m = m
            .parse::<Month>()
            .map_err(|e| AppError::Internal(e.into()))?;
        entries
            .entry(category)
            .or_default()
            .entry(m)
            .or_default()
            .assigned = Money(assigned);
    }
    for (category, date, sum) in activity {
        let entry = entries
            .entry(category)
            .or_default()
            .entry(Month::of(date))
            .or_default();
        *entry.daily.entry(date.day()).or_default() += Money(sum);
    }

    // Each account's history starts at its first transaction. A month counts as
    // complete only when every account's history covers all of it.
    let data_start: Option<NaiveDate> = sqlx::query_scalar(
        "SELECT MAX(first) FROM (SELECT MIN(date) AS first FROM transactions GROUP BY account_id)",
    )
    .fetch_one(&state.db)
    .await?;
    let complete_from = first_complete_month(data_start.unwrap_or(today));

    let suggest_before = month.min(Month::of(today));
    let mut lines = Vec::new();
    let mut income = Money::ZERO;
    for (id, kind) in categories {
        match parse_enum::<CategoryKind>("category kind", &kind)? {
            CategoryKind::Expense => {
                let history = entries.remove(&id).unwrap_or_default();
                let line = budget_line(CategoryId(id), month, &history, today, complete_from);
                let suggested = suggest(&history, suggest_before, complete_from);
                lines.push(BudgetLineView { line, suggested });
            }
            CategoryKind::Income => {
                income += entries
                    .get(&id)
                    .and_then(|h| h.get(&month))
                    .map_or(Money::ZERO, MonthEntry::activity);
            }
            CategoryKind::Transfer => {}
        }
    }
    let totals = BudgetTotals {
        assigned: lines.iter().map(|l| l.line.assigned).sum(),
        rollover: lines.iter().map(|l| l.line.rollover).sum(),
        activity: lines.iter().map(|l| l.line.activity).sum(),
        available: lines.iter().map(|l| l.line.available).sum(),
        income,
    };
    let alerts = lines.iter().filter_map(|l| l.line.alert()).collect();
    Ok(BudgetMonth {
        month,
        lines,
        totals,
        alerts,
    })
}

pub(crate) async fn get_budget(
    State(state): State<AppState>,
    _: CurrentUser,
    Query(q): Query<MonthQuery>,
) -> ApiResult<axum::Json<BudgetMonth>> {
    let today = today();
    Ok(axum::Json(
        budget_month(&state, q.month.unwrap_or_else(|| Month::of(today)), today).await?,
    ))
}

async fn upsert_assignment(
    state: &AppState,
    category: i64,
    month: Month,
    assigned: Money,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO budget_assignments (category_id, month, assigned) VALUES (?, ?, ?) \
         ON CONFLICT (category_id, month) DO UPDATE SET assigned = excluded.assigned",
    )
    .bind(category)
    .bind(month.to_string())
    .bind(assigned.0)
    .execute(&state.db)
    .await?;
    Ok(())
}

/// `PUT /api/budget/:month/:category`. Returns the whole month.
pub(crate) async fn assign(
    State(state): State<AppState>,
    _: CurrentUser,
    Path((month, category)): Path<(Month, i64)>,
    Json(req): Json<AssignRequest>,
) -> ApiResult<axum::Json<BudgetMonth>> {
    let kind: String = sqlx::query_scalar("SELECT kind FROM categories WHERE id = ?")
        .bind(category)
        .fetch_optional(&state.db)
        .await?
        .ok_or(AppError::NotFound("category"))?;
    if parse_enum::<CategoryKind>("category kind", &kind)? != CategoryKind::Expense {
        return Err(AppError::BadRequest(
            "only expense categories have budgets".into(),
        ));
    }
    upsert_assignment(&state, category, month, req.assigned).await?;
    Ok(axum::Json(budget_month(&state, month, today()).await?))
}

/// `POST /api/budget/:month/apply-suggestions`. Fills only lines with nothing assigned.
pub(crate) async fn apply_suggestions(
    State(state): State<AppState>,
    _: CurrentUser,
    Path(month): Path<Month>,
) -> ApiResult<axum::Json<BudgetMonth>> {
    let today = today();
    let current = budget_month(&state, month, today).await?;
    for view in &current.lines {
        if let Some(suggested) = view.suggested
            && view.line.assigned == Money::ZERO
        {
            upsert_assignment(&state, view.line.category.0, month, suggested).await?;
        }
    }
    Ok(axum::Json(budget_month(&state, month, today).await?))
}

#[derive(FromRow)]
struct SpendRow {
    date: NaiveDate,
    amount: i64,
    category_id: Option<i64>,
    kind: Option<String>,
}

/// What a transaction adds to "spent": expense outflow net of refunds, plus
/// uncategorized outflow. Income and transfers add nothing.
fn spend(row: &SpendRow) -> ApiResult<Money> {
    let kind = row
        .kind
        .as_deref()
        .map(|k| parse_enum::<CategoryKind>("category kind", k))
        .transpose()?;
    Ok(match kind {
        Some(CategoryKind::Expense) => Money(-row.amount),
        None if row.amount < 0 => Money(-row.amount),
        None | Some(CategoryKind::Income | CategoryKind::Transfer) => Money::ZERO,
    })
}

fn cumulative(rows: &[SpendRow], month: Month, through_day: u32) -> ApiResult<Vec<Money>> {
    let mut daily = vec![Money::ZERO; month.days() as usize];
    for row in rows.iter().filter(|r| Month::of(r.date) == month) {
        if let Some(slot) = daily.get_mut(row.date.day0() as usize) {
            *slot += spend(row)?;
        }
    }
    let mut total = Money::ZERO;
    Ok(daily
        .into_iter()
        .take(through_day as usize)
        .map(|d| {
            total += d;
            total
        })
        .collect())
}

pub(crate) async fn dashboard(
    State(state): State<AppState>,
    _: CurrentUser,
    Query(q): Query<MonthQuery>,
) -> ApiResult<axum::Json<Dashboard>> {
    let today = today();
    let month = q.month.unwrap_or_else(|| Month::of(today));
    let owner: Option<i64> = q.owner.map(|UserId(id)| id);
    let budget = budget_month(&state, month, today).await?;

    let rows: Vec<SpendRow> = sqlx::query_as(
        "SELECT t.date, t.amount, t.category_id, c.kind FROM transactions t \
         LEFT JOIN categories c ON c.id = t.category_id JOIN accounts a ON a.id = t.account_id \
         JOIN enrollments e ON e.id = a.enrollment_id \
         WHERE t.date >= ? AND t.date <= ? AND (? IS NULL OR e.owner_id = ?)",
    )
    .bind(month.prev().first_day())
    .bind(month.last_day())
    .bind(owner)
    .bind(owner)
    .fetch_all(&state.db)
    .await?;

    let mut spent = Money::ZERO;
    let mut income = Money::ZERO;
    let mut by_category: HashMap<i64, Money> = HashMap::new();
    for row in rows.iter().filter(|r| Month::of(r.date) == month) {
        let s = spend(row)?;
        spent += s;
        if let Some(c) = row.category_id {
            *by_category.entry(c).or_default() += s;
        }
        if row.kind.as_deref() == Some("income") {
            income += Money(row.amount);
        }
    }

    let current = Month::of(today);
    let elapsed = if month < current {
        month.days()
    } else if month > current {
        0
    } else {
        today.day()
    };
    let this_month = cumulative(&rows, month, elapsed)?;
    let last = month.prev();
    let last_month = cumulative(&rows, last, last.days())?;
    let cumulative_daily = (1..=month.days())
        .map(|day| DailyPoint {
            day,
            this_month: this_month.get(day as usize - 1).copied(),
            last_month: last_month.get(day as usize - 1).copied(),
        })
        .collect();

    let budgeted: Money = budget
        .lines
        .iter()
        .map(|l| l.line.rollover + l.line.assigned)
        .sum();
    let by_category = budget
        .lines
        .iter()
        .map(|l| CategorySpend {
            category: l.line.category,
            spent: by_category
                .get(&l.line.category.0)
                .copied()
                .unwrap_or_default(),
            assigned: l.line.assigned,
            available: l.line.available,
            pace: l.line.pace,
        })
        .collect();

    let needs_review_count: u32 = sqlx::query_scalar(
        "SELECT count(*) FROM transactions t JOIN accounts a ON a.id = t.account_id \
         JOIN enrollments e ON e.id = a.enrollment_id \
         WHERE t.categorization = 'uncategorized' AND (? IS NULL OR e.owner_id = ?)",
    )
    .bind(owner)
    .bind(owner)
    .fetch_one(&state.db)
    .await?;

    let recent_rows: Vec<TxRow> = sqlx::query_as(concat!(
        "SELECT ",
        tx_columns!(),
        " FROM transactions t JOIN accounts a ON a.id = t.account_id \
         JOIN enrollments e ON e.id = a.enrollment_id \
         WHERE t.date >= ? AND t.date <= ? AND (? IS NULL OR e.owner_id = ?) ORDER BY t.date DESC, t.id DESC LIMIT 10"
    ))
    .bind(month.first_day())
    .bind(month.last_day())
    .bind(owner)
    .bind(owner)
    .fetch_all(&state.db)
    .await?;
    let model = state.model();
    let recent = recent_rows
        .into_iter()
        .map(|r| r.into_api(&model))
        .collect::<sqlx::Result<_>>()?;

    Ok(axum::Json(Dashboard {
        month,
        left_to_spend: budgeted - spent,
        income,
        spent,
        cumulative_daily,
        by_category,
        alerts: budget.alerts,
        needs_review_count,
        recent,
    }))
}
