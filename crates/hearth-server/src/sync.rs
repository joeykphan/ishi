//! The sync worker. One sync runs at a time, from the background interval or
//! `POST /api/sync`. Each step reads what the database holds and applies only the
//! difference, so a sync that runs twice, or after a crash, converges to the same rows.

use std::collections::HashSet;
use std::time::Duration;

use chrono::{Days, NaiveDate, Utc};
use hearth_core::{AccountId, Money};
use sqlx::{FromRow, SqlitePool};
use tokio::task::JoinHandle;

use crate::api::{EnrollmentId, SyncError, SyncOutcome, SyncRun, SyncRunId};
use crate::state::{AppState, SyncSlot};
use crate::store::{self, status_str};
use crate::teller::{AccessToken, RemoteAccount, RemoteTransaction, TellerClient, TellerError};

/// Days re-fetched on every sync after the first, to catch late postings and edits.
const WINDOW_DAYS: u64 = 30;

#[derive(Debug, Default, Clone, Copy)]
struct Counts {
    added: u32,
    updated: u32,
    removed: u32,
}

impl std::ops::AddAssign for Counts {
    fn add_assign(&mut self, o: Counts) {
        self.added += o.added;
        self.updated += o.updated;
        self.removed += o.removed;
    }
}

#[derive(Debug, thiserror::Error)]
enum EnrollmentError {
    #[error(transparent)]
    Teller(#[from] TellerError),
    #[error("database error")]
    Db(#[from] sqlx::Error),
}

#[derive(FromRow)]
struct SyncRunRow {
    id: i64,
    started_at: chrono::DateTime<Utc>,
    finished_at: Option<chrono::DateTime<Utc>>,
    outcome: String,
    added: u32,
    updated: u32,
    removed: u32,
    errors: String,
}

fn outcome_str(o: SyncOutcome) -> &'static str {
    match o {
        SyncOutcome::Running => "running",
        SyncOutcome::Ok => "ok",
        SyncOutcome::Partial => "partial",
        SyncOutcome::Failed => "failed",
        SyncOutcome::Interrupted => "interrupted",
    }
}

pub(crate) async fn load_run(db: &SqlitePool, id: SyncRunId) -> anyhow::Result<SyncRun> {
    let row: SyncRunRow = sqlx::query_as("SELECT * FROM sync_runs WHERE id = ?")
        .bind(id.0)
        .fetch_one(db)
        .await?;
    let outcome = serde_json::from_value(serde_json::Value::String(row.outcome))?;
    Ok(SyncRun {
        id: SyncRunId(row.id),
        started_at: row.started_at,
        finished_at: row.finished_at,
        outcome,
        added: row.added,
        updated: row.updated,
        removed: row.removed,
        errors: serde_json::from_str(&row.errors)?,
    })
}

/// Starts a sync unless one is running, waits for the sync it started, and returns
/// its row. A caller that finds a sync running gets that run's current row at once.
pub(crate) async fn trigger(state: &AppState) -> anyhow::Result<SyncRun> {
    let (run, done) = {
        let mut slot = state.sync_slot.lock().await;
        if let Some(current) = slot.as_ref()
            && !current.task.is_finished()
        {
            return load_run(&state.db, current.run).await;
        }
        // Nothing runs now, so any row still marked running was left by a task that panicked.
        sqlx::query("UPDATE sync_runs SET outcome = 'interrupted', finished_at = ? WHERE outcome = 'running'")
            .bind(Utc::now())
            .execute(&state.db)
            .await?;
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO sync_runs (started_at, outcome) VALUES (?, 'running') RETURNING id",
        )
        .bind(Utc::now())
        .fetch_one(&state.db)
        .await?;
        let run = SyncRunId(id);
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let task_state = state.clone();
        // Spawned so that a client hanging up does not cancel a sync halfway.
        let task = tokio::spawn(async move {
            if let Err(err) = execute(&task_state, run).await {
                tracing::error!(error = format!("{err:#}"), run = run.0, "sync run failed");
            }
            // The receiver is gone when the caller hung up. The run is recorded either way.
            tx.send(()).ok();
        });
        *slot = Some(SyncSlot { run, task });
        (run, rx)
    };
    // An error means the task panicked. The row then stays running until the next trigger.
    done.await.ok();
    load_run(&state.db, run).await
}

/// Waits up to `grace` for a running sync to finish. A sync still running after
/// that is marked `interrupted` and aborted. Aborting drops its open database
/// transaction, which rolls back, so the next sync starts from committed rows.
/// Holds the sync slot throughout, so no new sync starts meanwhile.
pub(crate) async fn finish_or_interrupt(state: &AppState, grace: Duration) {
    let mut slot = state.sync_slot.lock().await;
    let Some(current) = slot.as_mut() else {
        return;
    };
    if current.task.is_finished() {
        return;
    }
    tracing::info!(
        run = current.run.0,
        "waiting for the running sync to finish"
    );
    if tokio::time::timeout(grace, &mut current.task).await.is_ok() {
        return;
    }
    tracing::warn!(
        run = current.run.0,
        "sync still running at shutdown; marking it interrupted"
    );
    let marked = sqlx::query(
        "UPDATE sync_runs SET outcome = 'interrupted', finished_at = ? WHERE id = ? AND outcome = 'running'",
    )
    .bind(Utc::now())
    .bind(current.run.0)
    .execute(&state.db)
    .await;
    current.task.abort();
    if let Err(err) = marked {
        tracing::error!(error = %err, run = current.run.0, "cannot mark the sync interrupted");
    }
}

/// Syncs every `every`, starting now. The caller owns the handle and aborts it on shutdown.
pub(crate) fn spawn_background(state: AppState, every: Duration) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(every);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            match trigger(&state).await {
                Ok(run) => {
                    tracing::info!(run = run.id.0, outcome = ?run.outcome, added = run.added, "background sync")
                }
                Err(err) => tracing::warn!(error = format!("{err:#}"), "background sync failed"),
            }
        }
    })
}

#[derive(FromRow)]
struct EnrollmentRow {
    id: i64,
    access_token: String,
}

fn error_chain(err: &dyn std::error::Error) -> String {
    let mut out = err.to_string();
    let mut source = err.source();
    while let Some(s) = source {
        out.push_str(": ");
        out.push_str(&s.to_string());
        source = s.source();
    }
    out
}

async fn execute(state: &AppState, run: SyncRunId) -> anyhow::Result<()> {
    let enrollments: Vec<EnrollmentRow> = sqlx::query_as(
        "SELECT id, access_token FROM enrollments WHERE status = 'active' ORDER BY id",
    )
    .fetch_all(&state.db)
    .await?;
    let today = chrono::Local::now().date_naive();
    let mut counts = Counts::default();
    let mut errors = Vec::new();
    for e in &enrollments {
        let token = AccessToken(e.access_token.clone());
        match sync_enrollment(&state.db, &state.teller, e.id, &token, today).await {
            Ok(c) => {
                counts += c;
                sqlx::query(
                    "UPDATE enrollments SET last_synced_at = ?, last_error = NULL WHERE id = ?",
                )
                .bind(Utc::now())
                .bind(e.id)
                .execute(&state.db)
                .await?;
            }
            Err(err) => {
                let message = error_chain(&err);
                tracing::warn!(enrollment = e.id, %message, "enrollment sync failed");
                let status = match err {
                    EnrollmentError::Teller(TellerError::Disconnected { .. }) => "disconnected",
                    EnrollmentError::Teller(_) | EnrollmentError::Db(_) => "active",
                };
                sqlx::query("UPDATE enrollments SET status = ?, last_error = ? WHERE id = ?")
                    .bind(status)
                    .bind(&message)
                    .bind(e.id)
                    .execute(&state.db)
                    .await?;
                errors.push(SyncError {
                    enrollment: EnrollmentId(e.id),
                    message,
                });
            }
        }
    }
    store::recategorize(state).await?;
    let outcome = if errors.is_empty() {
        SyncOutcome::Ok
    } else if errors.len() < enrollments.len() {
        SyncOutcome::Partial
    } else {
        SyncOutcome::Failed
    };
    sqlx::query(
        "UPDATE sync_runs SET finished_at = ?, outcome = ?, added = ?, updated = ?, removed = ?, errors = ? WHERE id = ?",
    )
    .bind(Utc::now())
    .bind(outcome_str(outcome))
    .bind(counts.added)
    .bind(counts.updated)
    .bind(counts.removed)
    .bind(serde_json::to_string(&errors)?)
    .bind(run.0)
    .execute(&state.db)
    .await?;
    Ok(())
}

fn type_str(a: &RemoteAccount) -> (&'static str, String) {
    let kind = match a.kind {
        crate::api::AccountType::Depository => "depository",
        crate::api::AccountType::Credit => "credit",
    };
    let subtype = serde_json::to_value(a.subtype)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default();
    (kind, subtype)
}

async fn sync_enrollment(
    db: &SqlitePool,
    teller: &impl TellerClient,
    enrollment: i64,
    token: &AccessToken,
    today: NaiveDate,
) -> Result<Counts, EnrollmentError> {
    let mut counts = Counts::default();
    for remote in teller.list_accounts(token).await? {
        let (kind, subtype) = type_str(&remote);
        let account: i64 = sqlx::query_scalar(
            "INSERT INTO accounts (enrollment_id, provider_id, name, type, subtype, last4) VALUES (?, ?, ?, ?, ?, ?) \
             ON CONFLICT (provider_id) DO UPDATE SET enrollment_id = excluded.enrollment_id, name = excluded.name, \
             type = excluded.type, subtype = excluded.subtype, last4 = excluded.last4 RETURNING id",
        )
        .bind(enrollment)
        .bind(&remote.provider_id)
        .bind(&remote.name)
        .bind(kind)
        .bind(subtype)
        .bind(&remote.last4)
        .fetch_one(db)
        .await?;
        if !remote.open {
            continue;
        }
        let has_history: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM transactions WHERE account_id = ?)")
                .bind(account)
                .fetch_one(db)
                .await?;
        let since = has_history
            .then(|| today.checked_sub_days(Days::new(WINDOW_DAYS)))
            .flatten();
        let transactions = teller.list_transactions(token, &remote, since).await?;
        let balance = teller.get_balances(token, &remote).await?;
        counts += apply(db, AccountId(account), since, &transactions, balance).await?;
    }
    Ok(counts)
}

#[derive(FromRow)]
struct PendingRow {
    id: i64,
    provider_id: String,
    merchant: String,
    amount: i64,
    categorization: String,
    category_id: Option<i64>,
    categorized_by: Option<i64>,
}

/// Upserts one account's fetched transactions and drops pending rows in the window
/// that the bank no longer returns, in one database transaction.
async fn apply(
    db: &SqlitePool,
    account: AccountId,
    since: Option<NaiveDate>,
    fetched: &[RemoteTransaction],
    balance: Option<Money>,
) -> sqlx::Result<Counts> {
    let mut tx = db.begin().await?;
    let mut known: HashSet<String> =
        sqlx::query_scalar("SELECT provider_id FROM transactions WHERE account_id = ?")
            .bind(account.0)
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .collect();
    let mut counts = Counts::default();
    let mut inserted: Vec<(i64, &RemoteTransaction)> = Vec::new();
    for t in fetched {
        let done = sqlx::query(
            "INSERT INTO transactions (account_id, provider_id, date, amount, status, merchant, description, \
             provider_category, categorization) VALUES (?, ?, ?, ?, ?, ?, ?, ?, 'uncategorized') \
             ON CONFLICT (account_id, provider_id) DO UPDATE SET date = excluded.date, amount = excluded.amount, \
             status = excluded.status, merchant = excluded.merchant, description = excluded.description, \
             provider_category = excluded.provider_category \
             WHERE date IS NOT excluded.date OR amount IS NOT excluded.amount OR status IS NOT excluded.status \
             OR merchant IS NOT excluded.merchant OR description IS NOT excluded.description \
             OR provider_category IS NOT excluded.provider_category",
        )
        .bind(account.0)
        .bind(&t.provider_id)
        .bind(t.date)
        .bind(t.amount.0)
        .bind(status_str(t.status))
        .bind(&t.merchant)
        .bind(&t.description)
        .bind(&t.provider_category)
        .execute(&mut *tx)
        .await?;
        if known.insert(t.provider_id.clone()) {
            counts.added += 1;
            inserted.push((done.last_insert_rowid(), t));
        } else if done.rows_affected() > 0 {
            counts.updated += 1;
        }
    }

    let returned: HashSet<&str> = fetched.iter().map(|t| t.provider_id.as_str()).collect();
    let pending: Vec<PendingRow> = sqlx::query_as(
        "SELECT id, provider_id, merchant, amount, categorization, category_id, categorized_by FROM transactions \
         WHERE account_id = ? AND status = 'pending' AND (? IS NULL OR date >= ?)",
    )
    .bind(account.0)
    .bind(since)
    .bind(since)
    .fetch_all(&mut *tx)
    .await?;
    for stale in pending
        .iter()
        .filter(|p| !returned.contains(p.provider_id.as_str()))
    {
        // A hand-set category follows the pending charge to the posted one that replaced it.
        if stale.categorization == "manual"
            && let Some(pos) = inserted
                .iter()
                .position(|(_, t)| t.merchant == stale.merchant && t.amount.0 == stale.amount)
        {
            let (id, _) = inserted.swap_remove(pos);
            sqlx::query(
                "UPDATE transactions SET categorization = 'manual', category_id = ?, categorized_by = ? WHERE id = ?",
            )
            .bind(stale.category_id)
            .bind(stale.categorized_by)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query("DELETE FROM transactions WHERE id = ?")
            .bind(stale.id)
            .execute(&mut *tx)
            .await?;
        counts.removed += 1;
    }

    sqlx::query("UPDATE accounts SET balance = ? WHERE id = ?")
        .bind(balance.map(|m| m.0))
        .bind(account.0)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(counts)
}
