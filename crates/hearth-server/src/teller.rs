//! The Teller adapter. Teller JSON parses into private DTOs, and the functions in
//! this module map them into domain types. Nothing outside this module knows
//! Teller's field names or how it signs amounts.
//!
//! Teller's docs (<https://teller.io/docs/api/account/transactions>) call `amount`
//! "the signed amount of the transaction as a string" without stating the sign
//! for each account type. Their credit-account example shows an ATM withdrawal
//! as a positive amount, so a credit card purchase is positive and a payment is
//! negative. Depository outflows are negative. [`normalize`] flips credit amounts
//! so that outflow is negative everywhere.

use std::fmt;
use std::future::Future;

use anyhow::Context;
use chrono::NaiveDate;
use hearth_core::{Money, TxStatus};
use reqwest::StatusCode;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::api::{AccountSubtype, AccountType};
use crate::config::TellerIdentity;

/// A Teller access token. `Debug` redacts it.
#[derive(Clone, PartialEq, Eq)]
pub struct AccessToken(pub String);

impl fmt::Debug for AccessToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AccessToken(..)")
    }
}

/// An account as Teller reports it, mapped to domain types.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteAccount {
    pub provider_id: String,
    pub name: String,
    pub kind: AccountType,
    pub subtype: AccountSubtype,
    pub last4: String,
    pub institution: String,
    /// Teller returns 410 for a closed account's transactions, so sync skips it.
    pub open: bool,
}

/// A transaction as Teller reports it, with the amount normalized to outflow negative.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteTransaction {
    pub provider_id: String,
    pub date: NaiveDate,
    pub amount: Money,
    pub status: TxStatus,
    /// The counterparty name, or the description when Teller has none.
    pub merchant: String,
    pub description: String,
    pub provider_category: Option<String>,
}

/// A failed Teller call.
#[derive(Debug, thiserror::Error)]
pub enum TellerError {
    /// 401, 403, or an `enrollment.disconnected*` code. The owner must reconnect.
    #[error("enrollment disconnected ({code}): {message}")]
    Disconnected { code: String, message: String },
    /// Any other error response.
    #[error("teller returned {status} ({code}): {message}")]
    Api {
        status: u16,
        code: String,
        message: String,
    },
    /// The request did not complete.
    #[error("teller request failed")]
    Transport(#[from] reqwest::Error),
    /// The response did not match the documented shape, including unknown enum values.
    #[error("unexpected teller response from {path}: {detail}")]
    Malformed { path: String, detail: String },
}

/// The Teller calls sync needs.
pub trait TellerClient: Send + Sync {
    /// `GET /accounts`.
    fn list_accounts(
        &self,
        token: &AccessToken,
    ) -> impl Future<Output = Result<Vec<RemoteAccount>, TellerError>> + Send;

    /// `GET /accounts/:id/transactions`, every page, from `since` (inclusive) or all history.
    fn list_transactions(
        &self,
        token: &AccessToken,
        account: &RemoteAccount,
        since: Option<NaiveDate>,
    ) -> impl Future<Output = Result<Vec<RemoteTransaction>, TellerError>> + Send;

    /// `GET /accounts/:id/balances`: the ledger balance, or available when ledger is null.
    fn get_balances(
        &self,
        token: &AccessToken,
        account: &RemoteAccount,
    ) -> impl Future<Output = Result<Option<Money>, TellerError>> + Send;
}

#[derive(Deserialize)]
struct ErrorEnvelope {
    error: ErrorDto,
}

#[derive(Deserialize)]
struct ErrorDto {
    code: String,
    message: String,
}

#[derive(Deserialize)]
struct InstitutionDto {
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum AccountStatusDto {
    Open,
    Closed,
}

#[derive(Deserialize)]
struct AccountDto {
    id: String,
    institution: InstitutionDto,
    #[serde(rename = "type")]
    kind: AccountType,
    subtype: AccountSubtype,
    status: AccountStatusDto,
    name: String,
    last_four: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum TxStatusDto {
    Pending,
    Posted,
}

#[derive(Deserialize)]
struct CounterpartyDto {
    name: Option<String>,
}

#[derive(Deserialize)]
struct DetailsDto {
    category: Option<String>,
    counterparty: Option<CounterpartyDto>,
}

#[derive(Deserialize)]
struct TransactionDto {
    id: String,
    amount: String,
    date: NaiveDate,
    description: String,
    status: TxStatusDto,
    details: Option<DetailsDto>,
}

#[derive(Deserialize)]
struct BalancesDto {
    ledger: Option<String>,
    available: Option<String>,
}

/// Parses a Teller decimal string such as `"-86.46"` into cents without floating point.
fn parse_cents(s: &str) -> Option<i64> {
    let (negative, digits) = s.strip_prefix('-').map_or((false, s), |d| (true, d));
    let (whole, frac) = digits.split_once('.').unwrap_or((digits, ""));
    let all_digits = |p: &str| p.chars().all(|c| c.is_ascii_digit());
    if whole.is_empty() || frac.len() > 2 || !all_digits(whole) || !all_digits(frac) {
        return None;
    }
    let frac_cents: i64 = match frac.len() {
        0 => 0,
        1 => frac.parse::<i64>().ok()? * 10,
        _ => frac.parse().ok()?,
    };
    let cents = whole
        .parse::<i64>()
        .ok()?
        .checked_mul(100)?
        .checked_add(frac_cents)?;
    Some(if negative { -cents } else { cents })
}

/// Teller's sign to Hearth's: outflow negative for every account type.
fn normalize(kind: AccountType, teller_cents: i64) -> Money {
    match kind {
        AccountType::Depository => Money(teller_cents),
        AccountType::Credit => Money(-teller_cents),
    }
}

fn map_account(dto: AccountDto) -> RemoteAccount {
    RemoteAccount {
        provider_id: dto.id,
        name: dto.name,
        kind: dto.kind,
        subtype: dto.subtype,
        last4: dto.last_four,
        institution: dto.institution.name,
        open: matches!(dto.status, AccountStatusDto::Open),
    }
}

fn map_transaction(
    kind: AccountType,
    dto: TransactionDto,
    path: &str,
) -> Result<RemoteTransaction, TellerError> {
    let teller_cents = parse_cents(&dto.amount).ok_or_else(|| TellerError::Malformed {
        path: path.to_owned(),
        detail: format!("amount {:?} of {}", dto.amount, dto.id),
    })?;
    let (category, counterparty) = dto.details.map_or((None, None), |d| {
        (d.category, d.counterparty.and_then(|c| c.name))
    });
    let description = dto.description.trim().to_owned();
    let merchant = counterparty
        .map(|n| n.trim().to_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| description.clone());
    Ok(RemoteTransaction {
        provider_id: dto.id,
        date: dto.date,
        amount: normalize(kind, teller_cents),
        status: match dto.status {
            TxStatusDto::Pending => TxStatus::Pending,
            TxStatusDto::Posted => TxStatus::Posted,
        },
        merchant,
        description,
        provider_category: category,
    })
}

fn map_balance(
    kind: AccountType,
    dto: BalancesDto,
    path: &str,
) -> Result<Option<Money>, TellerError> {
    let Some(raw) = dto.ledger.or(dto.available) else {
        return Ok(None);
    };
    let cents = parse_cents(&raw).ok_or_else(|| TellerError::Malformed {
        path: path.to_owned(),
        detail: format!("balance {raw:?}"),
    })?;
    // A credit ledger is the amount owed, so it flips like a purchase does.
    Ok(Some(normalize(kind, cents)))
}

fn classify_error(status: StatusCode, body: &str) -> TellerError {
    let (code, message) = serde_json::from_str::<ErrorEnvelope>(body).map_or_else(
        |_| ("unknown".to_owned(), body.chars().take(200).collect()),
        |e| (e.error.code, e.error.message),
    );
    if matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN)
        || code.starts_with("enrollment.disconnected")
    {
        TellerError::Disconnected { code, message }
    } else {
        TellerError::Api {
            status: status.as_u16(),
            code,
            message,
        }
    }
}

/// Transactions requested per page.
const PAGE_SIZE: usize = 250;
/// Stops a misbehaving server from paging forever: 1,000 pages is 250,000 transactions.
const MAX_PAGES: usize = 1_000;

/// [`TellerClient`] over HTTPS with optional mTLS.
#[derive(Debug, Clone)]
pub struct HttpTeller {
    http: reqwest::Client,
    base_url: String,
}

impl HttpTeller {
    /// Builds a client. Reads the PEM identity, when given, once here.
    ///
    /// # Errors
    ///
    /// Returns an error when the certificate or key cannot be read or parsed.
    pub fn new(base_url: &str, identity: Option<&TellerIdentity>) -> anyhow::Result<HttpTeller> {
        let mut builder = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(60))
            .use_rustls_tls();
        if let Some(id) = identity {
            let mut pem = std::fs::read(&id.cert_path)
                .with_context(|| format!("reading {}", id.cert_path.display()))?;
            pem.push(b'\n');
            pem.extend(
                std::fs::read(&id.key_path)
                    .with_context(|| format!("reading {}", id.key_path.display()))?,
            );
            builder = builder.identity(
                reqwest::Identity::from_pem(&pem).context("parsing the Teller client identity")?,
            );
        }
        Ok(HttpTeller {
            http: builder.build().context("building the HTTP client")?,
            base_url: base_url.to_owned(),
        })
    }

    async fn get<T: DeserializeOwned>(
        &self,
        token: &AccessToken,
        path: &str,
        query: &[(&str, String)],
    ) -> Result<T, TellerError> {
        let response = self
            .http
            .get(format!("{}{path}", self.base_url))
            .basic_auth(&token.0, Some(""))
            .query(query)
            .send()
            .await?;
        let status = response.status();
        let body = response.text().await?;
        if !status.is_success() {
            return Err(classify_error(status, &body));
        }
        serde_json::from_str(&body).map_err(|e| TellerError::Malformed {
            path: path.to_owned(),
            detail: e.to_string(),
        })
    }
}

impl TellerClient for HttpTeller {
    async fn list_accounts(&self, token: &AccessToken) -> Result<Vec<RemoteAccount>, TellerError> {
        let dtos: Vec<AccountDto> = self.get(token, "/accounts", &[]).await?;
        Ok(dtos.into_iter().map(map_account).collect())
    }

    async fn list_transactions(
        &self,
        token: &AccessToken,
        account: &RemoteAccount,
        since: Option<NaiveDate>,
    ) -> Result<Vec<RemoteTransaction>, TellerError> {
        let path = format!("/accounts/{}/transactions", account.provider_id);
        let mut out = Vec::new();
        let mut from_id: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let mut query = vec![("count", PAGE_SIZE.to_string())];
            if let Some(d) = since {
                query.push(("start_date", d.to_string()));
            }
            if let Some(id) = &from_id {
                query.push(("from_id", id.clone()));
            }
            let page: Vec<TransactionDto> = self.get(token, &path, &query).await?;
            let full = page.len() == PAGE_SIZE;
            from_id = page.last().map(|t| t.id.clone());
            for dto in page {
                out.push(map_transaction(account.kind, dto, &path)?);
            }
            if !full {
                return Ok(out);
            }
        }
        Err(TellerError::Malformed {
            path,
            detail: format!("more than {MAX_PAGES} pages"),
        })
    }

    async fn get_balances(
        &self,
        token: &AccessToken,
        account: &RemoteAccount,
    ) -> Result<Option<Money>, TellerError> {
        let path = format!("/accounts/{}/balances", account.provider_id);
        let dto: BalancesDto = self.get(token, &path, &[]).await?;
        map_balance(account.kind, dto, &path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_decimal_amounts_exactly() {
        assert_eq!(parse_cents("86.46"), Some(8_646));
        assert_eq!(parse_cents("-0.07"), Some(-7));
        assert_eq!(parse_cents("12.5"), Some(1_250));
        assert_eq!(parse_cents("3"), Some(300));
        for bad in ["", "-", ".5", "1.234", "1,00", "abc", "1e3"] {
            assert_eq!(parse_cents(bad), None, "{bad}");
        }
    }

    #[test]
    fn credit_purchases_become_outflows() {
        assert_eq!(normalize(AccountType::Credit, 4_247), Money(-4_247));
        assert_eq!(normalize(AccountType::Credit, -80_000), Money(80_000));
        assert_eq!(normalize(AccountType::Depository, -8_646), Money(-8_646));
    }

    #[test]
    fn maps_the_documented_transaction_shape() {
        let json = r#"{
            "id": "txn_oiluj93igokseo0i3a000", "account_id": "acc_oiin624kqjrg2mp2ea000",
            "amount": "42.47", "date": "2023-07-13", "description": "ATM Withdrawal",
            "status": "posted", "type": "atm", "running_balance": null,
            "details": {"processing_status": "complete", "category": "general",
                        "counterparty": {"name": null, "type": null}},
            "links": {"self": "x", "account": "y"}
        }"#;
        let dto: TransactionDto = serde_json::from_str(json).unwrap();
        let tx = map_transaction(AccountType::Credit, dto, "/t").unwrap();
        assert_eq!(tx.amount, Money(-4_247));
        assert_eq!(tx.merchant, "ATM Withdrawal");
        assert_eq!(tx.status, TxStatus::Posted);
        assert_eq!(tx.provider_category.as_deref(), Some("general"));
    }

    #[test]
    fn unknown_enum_values_are_errors() {
        let json = r#"{"id":"a","institution":{"id":"i","name":"I"},"type":"brokerage","subtype":"checking",
                       "status":"open","name":"n","last_four":"1","enrollment_id":"e","currency":"USD","links":{}}"#;
        assert!(serde_json::from_str::<AccountDto>(json).is_err());
    }

    #[test]
    fn disconnected_codes_and_auth_failures_mean_disconnected() {
        let body = r#"{"error":{"code":"enrollment.disconnected.user_action.mfa_required","message":"MFA"}}"#;
        assert!(matches!(
            classify_error(StatusCode::NOT_FOUND, body),
            TellerError::Disconnected { .. }
        ));
        assert!(matches!(
            classify_error(StatusCode::FORBIDDEN, "{}"),
            TellerError::Disconnected { .. }
        ));
        let other = r#"{"error":{"code":"account.closed","message":"gone"}}"#;
        assert!(matches!(
            classify_error(StatusCode::GONE, other),
            TellerError::Api { status: 410, .. }
        ));
    }
}
