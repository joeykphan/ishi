//! A fake Teller API for tests and local development.
//!
//! It serves `GET /accounts`, `GET /accounts/{id}/transactions`, and
//! `GET /accounts/{id}/balances` with HTTP basic auth, plus `/_admin` endpoints
//! that tests use to add, post, and disconnect. See the crate README for the
//! fixture tokens.

mod fixtures;
mod model;

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

pub use fixtures::{
    ALEX_CARD, ALEX_CHECKING, ALEX_ENROLLMENT, ALEX_TOKEN, HISTORY_DAYS, SAM_CARD, SAM_CHECKING,
    SAM_ENROLLMENT, SAM_TOKEN,
};
use model::{Account, AccountKind, Transaction, TxState};

struct Enrollment {
    token: &'static str,
    disconnected: bool,
    accounts: Vec<Account>,
}

struct FakeState {
    enrollments: Vec<Enrollment>,
    transactions: Vec<Transaction>,
    next_id: u64,
    /// How long `GET /accounts` waits before it answers.
    accounts_delay: Duration,
}

impl FakeState {
    fn account(&self, id: &str) -> Option<&Account> {
        self.enrollments
            .iter()
            .flat_map(|e| &e.accounts)
            .find(|a| a.id == id)
    }
}

type Shared = Arc<Mutex<FakeState>>;

fn lock(state: &Shared) -> MutexGuard<'_, FakeState> {
    // A panic while holding the lock cannot leave FakeState half-updated in a way
    // that matters for a test fake, so recover the guard.
    state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Builds the router with fixtures for the 90 days ending `today`.
pub fn router(today: NaiveDate) -> Router {
    let fixtures = fixtures::enrollments();
    let accounts: Vec<Account> = fixtures.iter().flat_map(|e| e.accounts.clone()).collect();
    let transactions = fixtures::transactions(today, &accounts);
    let enrollments = fixtures
        .into_iter()
        .map(|e| Enrollment {
            token: e.token,
            disconnected: false,
            accounts: e.accounts,
        })
        .collect();
    let state: Shared = Arc::new(Mutex::new(FakeState {
        enrollments,
        transactions,
        next_id: 1,
        accounts_delay: Duration::ZERO,
    }));
    Router::new()
        .route("/accounts", get(list_accounts))
        .route("/accounts/{id}/transactions", get(list_transactions))
        .route("/accounts/{id}/balances", get(balances))
        .route("/_admin/transactions", post(admin_add))
        .route("/_admin/transactions/{id}/post", post(admin_post))
        .route(
            "/_admin/enrollments/{token}/disconnect",
            post(admin_disconnect),
        )
        .route("/_admin/delay", post(admin_delay))
        .with_state(state)
}

/// A fake-teller running on a background task. Dropping it stops the server.
#[derive(Debug)]
pub struct Running {
    /// Base URL such as `http://127.0.0.1:53211`, with no trailing slash.
    pub base_url: String,
    task: JoinHandle<()>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Serves fixtures for today on an ephemeral localhost port.
///
/// # Errors
///
/// Returns an error when the port cannot be bound.
pub async fn spawn() -> std::io::Result<Running> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let base_url = format!("http://{}", listener.local_addr()?);
    let app = router(chrono::Local::now().date_naive());
    let task = tokio::spawn(async move {
        if let Err(err) = axum::serve(listener, app).await {
            tracing::error!(%err, "fake-teller stopped");
        }
    });
    Ok(Running { base_url, task })
}

fn error(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(json!({ "error": { "code": code, "message": message } })),
    )
        .into_response()
}

fn base_url(headers: &HeaderMap) -> String {
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("localhost");
    format!("http://{host}")
}

/// Resolves the basic-auth token to an enrollment index, as Teller does: missing
/// credentials are 401, an unknown token is 403, and a disconnected enrollment is
/// 404 with an `enrollment.disconnected` code.
fn authorize(state: &FakeState, headers: &HeaderMap) -> Result<usize, Response> {
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Basic "))
        .and_then(|b| STANDARD.decode(b).ok())
        .and_then(|raw| String::from_utf8(raw).ok())
        .and_then(|creds| creds.split_once(':').map(|(user, _)| user.to_owned()))
        .ok_or_else(|| {
            error(
                StatusCode::UNAUTHORIZED,
                "unauthorized",
                "Missing access token.",
            )
        })?;
    let index = state
        .enrollments
        .iter()
        .position(|e| e.token == token)
        .ok_or_else(|| error(StatusCode::FORBIDDEN, "forbidden", "Invalid access token."))?;
    if state.enrollments[index].disconnected {
        return Err(error(
            StatusCode::NOT_FOUND,
            "enrollment.disconnected.credentials_invalid",
            "The enrollment is disconnected. The user must reconnect.",
        ));
    }
    Ok(index)
}

fn owned_account<'a>(
    state: &'a FakeState,
    enrollment: usize,
    id: &str,
) -> Result<&'a Account, Response> {
    state.enrollments[enrollment]
        .accounts
        .iter()
        .find(|a| a.id == id)
        .ok_or_else(|| error(StatusCode::NOT_FOUND, "not_found", "Account not found."))
}

async fn list_accounts(State(shared): State<Shared>, headers: HeaderMap) -> Response {
    let delay = lock(&shared).accounts_delay;
    tokio::time::sleep(delay).await;
    let state = lock(&shared);
    let enrollment = match authorize(&state, &headers) {
        Ok(e) => e,
        Err(resp) => return resp,
    };
    let base = base_url(&headers);
    let body: Vec<Value> = state.enrollments[enrollment]
        .accounts
        .iter()
        .map(|a| a.to_json(&base))
        .collect();
    Json(body).into_response()
}

#[derive(Deserialize)]
struct TxQuery {
    count: Option<usize>,
    from_id: Option<String>,
    start_date: Option<NaiveDate>,
    end_date: Option<NaiveDate>,
}

async fn list_transactions(
    State(state): State<Shared>,
    Path(id): Path<String>,
    Query(q): Query<TxQuery>,
    headers: HeaderMap,
) -> Response {
    let state = lock(&state);
    let account = match authorize(&state, &headers).and_then(|e| owned_account(&state, e, &id)) {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let mut txs: Vec<&Transaction> = state
        .transactions
        .iter()
        .filter(|t| t.account_id == account.id)
        .filter(|t| q.start_date.is_none_or(|d| t.date >= d))
        .filter(|t| q.end_date.is_none_or(|d| t.date <= d))
        .collect();
    txs.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| b.id.cmp(&a.id)));
    if let Some(from) = &q.from_id {
        let Some(pos) = txs.iter().position(|t| &t.id == from) else {
            return error(StatusCode::NOT_FOUND, "not_found", "from_id not found.");
        };
        txs.drain(..=pos);
    }
    txs.truncate(q.count.unwrap_or(usize::MAX));
    let base = base_url(&headers);
    let body: Vec<Value> = txs.iter().map(|t| t.to_json(account.kind, &base)).collect();
    Json(body).into_response()
}

async fn balances(
    State(state): State<Shared>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let state = lock(&state);
    match authorize(&state, &headers).and_then(|e| owned_account(&state, e, &id)) {
        Ok(account) => Json(account.balances_json(&base_url(&headers))).into_response(),
        Err(resp) => resp,
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum AdminStatus {
    Pending,
    Posted,
}

/// Body of `POST /_admin/transactions`. `amount` uses Teller's sign for the
/// account: negative is an outflow on checking, positive is a purchase on a card.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AdminTx {
    account_id: String,
    amount: String,
    description: String,
    date: Option<NaiveDate>,
    status: Option<AdminStatus>,
    category: Option<String>,
    counterparty: Option<String>,
}

fn parse_cents(s: &str) -> Option<i64> {
    let (neg, digits) = s.strip_prefix('-').map_or((false, s), |d| (true, d));
    let (whole, frac) = digits.split_once('.').unwrap_or((digits, "0"));
    if whole.is_empty()
        || frac.is_empty()
        || frac.len() > 2
        || !whole
            .chars()
            .chain(frac.chars())
            .all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let frac = if frac.len() == 1 {
        format!("{frac}0")
    } else {
        frac.to_owned()
    };
    let cents = whole
        .parse::<i64>()
        .ok()?
        .checked_mul(100)?
        .checked_add(frac.parse::<i64>().ok()?)?;
    Some(if neg { -cents } else { cents })
}

async fn admin_add(
    State(state): State<Shared>,
    headers: HeaderMap,
    Json(body): Json<AdminTx>,
) -> Response {
    let mut state = lock(&state);
    let Some(kind) = state.account(&body.account_id).map(|a| a.kind) else {
        return error(StatusCode::NOT_FOUND, "not_found", "Account not found.");
    };
    let Some(teller_cents) = parse_cents(&body.amount) else {
        return error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "bad_request",
            "amount must look like -12.34",
        );
    };
    let cents = match kind {
        AccountKind::Checking => teller_cents,
        AccountKind::CreditCard => -teller_cents,
    };
    let id = format!("txn_admin_{}", state.next_id);
    state.next_id += 1;
    let tx = Transaction {
        id,
        account_id: body.account_id,
        cents,
        date: body
            .date
            .unwrap_or_else(|| chrono::Local::now().date_naive()),
        description: body.description,
        state: match body.status.unwrap_or(AdminStatus::Posted) {
            AdminStatus::Pending => TxState::Pending,
            AdminStatus::Posted => TxState::Posted,
        },
        kind: "card_payment".to_owned(),
        category: body.category,
        counterparty: body.counterparty,
    };
    let json = tx.to_json(kind, &base_url(&headers));
    state.transactions.push(tx);
    (StatusCode::CREATED, Json(json)).into_response()
}

async fn admin_post(
    State(state): State<Shared>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let mut state = lock(&state);
    let Some(pos) = state.transactions.iter().position(|t| t.id == id) else {
        return error(StatusCode::NOT_FOUND, "not_found", "Transaction not found.");
    };
    if state.transactions[pos].state != TxState::Pending {
        return error(
            StatusCode::CONFLICT,
            "conflict",
            "Transaction is not pending.",
        );
    }
    let mut posted = state.transactions.remove(pos);
    posted.id = format!("txn_admin_{}", state.next_id);
    state.next_id += 1;
    posted.state = TxState::Posted;
    let kind = state
        .account(&posted.account_id)
        .map_or(AccountKind::Checking, |a| a.kind);
    let json = posted.to_json(kind, &base_url(&headers));
    state.transactions.push(posted);
    (StatusCode::CREATED, Json(json)).into_response()
}

async fn admin_disconnect(State(state): State<Shared>, Path(token): Path<String>) -> Response {
    let mut state = lock(&state);
    match state.enrollments.iter_mut().find(|e| e.token == token) {
        Some(e) => {
            e.disconnected = true;
            StatusCode::NO_CONTENT.into_response()
        }
        None => error(StatusCode::NOT_FOUND, "not_found", "Unknown token."),
    }
}

/// Body of `POST /_admin/delay`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AdminDelay {
    ms: u64,
}

async fn admin_delay(State(state): State<Shared>, Json(body): Json<AdminDelay>) -> StatusCode {
    lock(&state).accounts_delay = Duration::from_millis(body.ms);
    StatusCode::NO_CONTENT
}

#[cfg(test)]
mod tests {
    use super::parse_cents;

    #[test]
    fn parses_teller_amounts() {
        assert_eq!(parse_cents("-86.46"), Some(-8_646));
        assert_eq!(parse_cents("12"), Some(1_200));
        assert_eq!(parse_cents("0.5"), Some(50));
        assert_eq!(parse_cents("1.234"), None);
        assert_eq!(parse_cents("abc"), None);
        assert_eq!(parse_cents("-"), None);
    }
}
