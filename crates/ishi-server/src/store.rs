//! Row types, their parsing into domain types, and the categorization refresh.
//!
//! Rows are external data. Each parse function here is the one place a row
//! becomes a domain value. The schema's CHECK constraints make these parses
//! infallible in practice, so a failure surfaces as a decode error.

use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;
use ishi_core::{
    AccountId, AmountRange, Categorization, CategoryId, Classifier, Confidence, Money, Pattern,
    Rule, RuleId, RuleMatch, StarterCategory, Starters, TransactionId, TransferCandidate,
    TransferKind, TxDetails, TxStatus, UserId, categorize, pair_transfers,
};
use sqlx::{FromRow, SqliteConnection};

use crate::api::Transaction;
use crate::state::AppState;

fn corrupt(what: String) -> sqlx::Error {
    sqlx::Error::Decode(what.into())
}

/// Columns every transaction query selects, as a string literal for `concat!`. Use with `FROM transactions t`.
macro_rules! tx_columns {
    () => {
        "t.id, t.account_id, t.date, t.amount, t.status, t.merchant, t.description, \
         t.provider_category, t.categorization, t.category_id, t.categorized_by, t.rule_id, t.confidence, t.transfer_id, \
         (SELECT p.account_id FROM transactions p WHERE p.id = t.transfer_id) AS transfer_account_id"
    };
}
pub(crate) use tx_columns;

#[derive(Debug, FromRow)]
pub(crate) struct TxRow {
    pub id: i64,
    pub account_id: i64,
    pub date: NaiveDate,
    pub amount: i64,
    pub status: String,
    pub merchant: String,
    pub description: String,
    pub provider_category: Option<String>,
    pub categorization: String,
    pub category_id: Option<i64>,
    pub categorized_by: Option<i64>,
    pub rule_id: Option<i64>,
    pub confidence: Option<f64>,
    pub transfer_id: Option<i64>,
    pub transfer_account_id: Option<i64>,
}

pub(crate) fn status_str(status: TxStatus) -> &'static str {
    match status {
        TxStatus::Pending => "pending",
        TxStatus::Posted => "posted",
    }
}

impl TxRow {
    pub fn details(&self) -> sqlx::Result<TxDetails> {
        let status = match self.status.as_str() {
            "pending" => TxStatus::Pending,
            "posted" => TxStatus::Posted,
            other => return Err(corrupt(format!("transaction {} status {other:?}", self.id))),
        };
        Ok(TxDetails {
            account: AccountId(self.account_id),
            date: self.date,
            amount: Money(self.amount),
            status,
            merchant: self.merchant.clone(),
            description: self.description.clone(),
            provider_category: self.provider_category.clone(),
        })
    }

    pub fn categorization(&self) -> sqlx::Result<Categorization> {
        let bad = || {
            corrupt(format!(
                "transaction {} categorization {:?}",
                self.id, self.categorization
            ))
        };
        let category = self.category_id.map(CategoryId);
        Ok(match (self.categorization.as_str(), category) {
            ("uncategorized", None) => Categorization::Uncategorized,
            ("manual", Some(category)) => Categorization::Manual {
                category,
                by: UserId(self.categorized_by.ok_or_else(bad)?),
            },
            ("rule", Some(category)) => Categorization::Rule {
                category,
                rule: RuleId(self.rule_id.ok_or_else(bad)?),
            },
            ("provider", Some(category)) => Categorization::Provider { category },
            ("transfer", Some(category)) => Categorization::Transfer {
                category,
                counterpart: TransactionId(self.transfer_id.ok_or_else(bad)?),
            },
            ("model", Some(category)) => {
                #[expect(clippy::cast_possible_truncation, reason = "stored from an f32")]
                let p = self.confidence.ok_or_else(bad)? as f32;
                Categorization::Model {
                    category,
                    confidence: Confidence::new(p).ok_or_else(bad)?,
                }
            }
            _ => return Err(bad()),
        })
    }

    /// The API view. `model` supplies a suggestion for uncategorized rows.
    pub fn into_api(self, model: &Classifier) -> sqlx::Result<Transaction> {
        let details = self.details()?;
        let categorization = self.categorization()?;
        let suggested_category = match categorization {
            Categorization::Uncategorized => model.predict(&details).map(|p| p.category),
            Categorization::Manual { .. }
            | Categorization::Rule { .. }
            | Categorization::Model { .. }
            | Categorization::Provider { .. }
            | Categorization::Transfer { .. } => None,
        };
        Ok(Transaction {
            id: TransactionId(self.id),
            account: details.account,
            date: details.date,
            amount: details.amount,
            status: details.status,
            merchant: details.merchant,
            description: details.description,
            provider_category: details.provider_category,
            category: categorization.category(),
            categorization,
            suggested_category,
            transfer_account: self.transfer_account_id.map(AccountId),
        })
    }
}

/// The column values that store a categorization.
pub(crate) struct CategorizationColumns {
    pub kind: &'static str,
    pub category: Option<i64>,
    pub by: Option<i64>,
    pub rule: Option<i64>,
    pub confidence: Option<f64>,
    pub transfer: Option<i64>,
}

impl From<Categorization> for CategorizationColumns {
    fn from(c: Categorization) -> CategorizationColumns {
        let none = CategorizationColumns {
            kind: "uncategorized",
            category: None,
            by: None,
            rule: None,
            confidence: None,
            transfer: None,
        };
        match c {
            Categorization::Uncategorized => none,
            Categorization::Manual { category, by } => CategorizationColumns {
                kind: "manual",
                category: Some(category.0),
                by: Some(by.0),
                ..none
            },
            Categorization::Rule { category, rule } => CategorizationColumns {
                kind: "rule",
                category: Some(category.0),
                rule: Some(rule.0),
                ..none
            },
            Categorization::Model {
                category,
                confidence,
            } => CategorizationColumns {
                kind: "model",
                category: Some(category.0),
                confidence: Some(f64::from(confidence.value())),
                ..none
            },
            Categorization::Provider { category } => CategorizationColumns {
                kind: "provider",
                category: Some(category.0),
                ..none
            },
            Categorization::Transfer {
                category,
                counterpart,
            } => CategorizationColumns {
                kind: "transfer",
                category: Some(category.0),
                transfer: Some(counterpart.0),
                ..none
            },
        }
    }
}

/// Sets a transaction's categorization. With `expected`, only a row that still has
/// that kind changes, so a row someone categorized meanwhile is left alone.
/// Returns whether a row changed.
pub(crate) async fn set_categorization(
    conn: &mut SqliteConnection,
    id: TransactionId,
    c: Categorization,
    expected: Option<Categorization>,
) -> sqlx::Result<bool> {
    let cols = CategorizationColumns::from(c);
    let expected = expected.map(|e| CategorizationColumns::from(e).kind);
    let done = sqlx::query(
        "UPDATE transactions SET categorization = ?, category_id = ?, categorized_by = ?, rule_id = ?, confidence = ?, \
         transfer_id = ? WHERE id = ? AND (? IS NULL OR categorization = ?)",
    )
    .bind(cols.kind)
    .bind(cols.category)
    .bind(cols.by)
    .bind(cols.rule)
    .bind(cols.confidence)
    .bind(cols.transfer)
    .bind(id.0)
    .bind(expected)
    .bind(expected)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// Parses a snake_case enum stored as text.
pub(crate) fn parse_enum<T: serde::de::DeserializeOwned>(
    column: &str,
    value: &str,
) -> sqlx::Result<T> {
    serde_json::from_value(serde_json::Value::String(value.to_owned()))
        .map_err(|_| corrupt(format!("{column} {value:?}")))
}

#[derive(Debug, FromRow)]
pub(crate) struct RuleRow {
    pub id: i64,
    pub priority: i64,
    pub match_type: String,
    pub match_value: String,
    pub amount_min: Option<i64>,
    pub amount_max: Option<i64>,
    pub account_id: Option<i64>,
    pub category_id: i64,
}

impl TryFrom<RuleRow> for Rule {
    type Error = sqlx::Error;
    fn try_from(r: RuleRow) -> sqlx::Result<Rule> {
        let bad = |what: &str| corrupt(format!("rule {} {what}", r.id));
        let pattern = Pattern::try_from(r.match_value.clone()).map_err(|_| bad("pattern"))?;
        let matcher = match r.match_type.as_str() {
            "merchant_equals" => RuleMatch::MerchantEquals(pattern),
            "merchant_contains" => RuleMatch::MerchantContains(pattern),
            "description_contains" => RuleMatch::DescriptionContains(pattern),
            _ => return Err(bad("match_type")),
        };
        Ok(Rule {
            id: RuleId(r.id),
            priority: i32::try_from(r.priority).map_err(|_| bad("priority"))?,
            matcher,
            amount: AmountRange::new(r.amount_min.map(Money), r.amount_max.map(Money))
                .map_err(|_| bad("amounts"))?,
            account: r.account_id.map(AccountId),
            category: CategoryId(r.category_id),
        })
    }
}

/// The `(match_type, match_value)` columns for a matcher.
pub(crate) fn matcher_columns(m: &RuleMatch) -> (&'static str, &str) {
    match m {
        RuleMatch::MerchantEquals(p) => ("merchant_equals", p.as_str()),
        RuleMatch::MerchantContains(p) => ("merchant_contains", p.as_str()),
        RuleMatch::DescriptionContains(p) => ("description_contains", p.as_str()),
    }
}

/// Columns every rule query selects, as a string literal for `concat!`.
macro_rules! rule_columns {
    () => {
        "id, priority, match_type, match_value, amount_min, amount_max, account_id, category_id"
    };
}
pub(crate) use rule_columns;

pub(crate) async fn load_rules(conn: &mut SqliteConnection) -> sqlx::Result<Vec<Rule>> {
    let rows: Vec<RuleRow> = sqlx::query_as(concat!(
        "SELECT ",
        rule_columns!(),
        " FROM rules ORDER BY priority, id"
    ))
    .fetch_all(conn)
    .await?;
    rows.into_iter().map(Rule::try_from).collect()
}

/// The household's starter categories that are not archived.
async fn load_starters(conn: &mut SqliteConnection) -> sqlx::Result<Starters> {
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT starter, id FROM categories WHERE starter IS NOT NULL AND archived = 0",
    )
    .fetch_all(conn)
    .await?;
    rows.into_iter()
        .map(|(starter, id)| {
            Ok((
                parse_enum::<StarterCategory>("category starter", &starter)?,
                CategoryId(id),
            ))
        })
        .collect()
}

/// Pairs transfers between household accounts among every transaction not set
/// by hand. Returns each paired transaction's `Transfer` categorization.
async fn detect_transfers(
    conn: &mut SqliteConnection,
    rows: &[TxRow],
    starters: &Starters,
) -> sqlx::Result<HashMap<i64, Categorization>> {
    let cards: HashSet<i64> = sqlx::query_scalar("SELECT id FROM accounts WHERE type = 'credit'")
        .fetch_all(conn)
        .await?
        .into_iter()
        .collect();
    let candidates: Vec<TransferCandidate> = rows
        .iter()
        .map(|r| TransferCandidate {
            id: TransactionId(r.id),
            account: AccountId(r.account_id),
            date: r.date,
            amount: Money(r.amount),
        })
        .collect();
    let account_of: HashMap<TransactionId, i64> =
        candidates.iter().map(|c| (c.id, c.account.0)).collect();
    let mut out = HashMap::new();
    for pair in pair_transfers(&candidates) {
        let on_card = [pair.outflow, pair.inflow]
            .iter()
            .any(|id| account_of.get(id).is_some_and(|a| cards.contains(a)));
        let kind = if on_card {
            TransferKind::CardPayment
        } else {
            TransferKind::BetweenAccounts
        };
        let Some(category) = starters.for_transfer(kind) else {
            continue;
        };
        for (id, counterpart) in [(pair.outflow, pair.inflow), (pair.inflow, pair.outflow)] {
            out.insert(
                id.0,
                Categorization::Transfer {
                    category,
                    counterpart,
                },
            );
        }
    }
    Ok(out)
}

/// Rebuilds the classifier and brings every transaction not set by hand up to date.
///
/// The classifier trains on `Manual` and `Rule` labels. Transfer detection then
/// runs over every row not set by hand, and each paired row becomes `Transfer`.
/// Every other `Uncategorized`, `Provider`, or no longer paired `Transfer` row
/// is categorized again, so a rule or a newly confident classifier replaces the
/// bank's label. A `Model` row moves to a rule that now matches it, because a
/// rule outranks the model, but is never re-predicted. The pass reads only the
/// current rows, so running it twice changes nothing the second time. It runs at
/// startup, after sync, and after any change to rules, categories, or manual
/// categories.
pub(crate) async fn recategorize(state: &AppState) -> sqlx::Result<()> {
    let _serial = state.recategorize.lock().await;
    let mut conn = state.db.acquire().await?;
    let rules = load_rules(&mut conn).await?;
    let starters = load_starters(&mut conn).await?;

    let labeled: Vec<TxRow> = sqlx::query_as(concat!(
        "SELECT ",
        tx_columns!(),
        " FROM transactions t WHERE t.categorization IN ('manual', 'rule')"
    ))
    .fetch_all(&mut *conn)
    .await?;
    let examples: Vec<(TxDetails, CategoryId)> = labeled
        .iter()
        .map(|row| {
            Ok((
                row.details()?,
                row.categorization()?
                    .category()
                    .ok_or_else(|| corrupt("label".into()))?,
            ))
        })
        .collect::<sqlx::Result<_>>()?;
    let model = Classifier::train(examples.iter().map(|(d, c)| (d, *c)));

    let queue: Vec<TxRow> = sqlx::query_as(concat!(
        "SELECT ",
        tx_columns!(),
        " FROM transactions t WHERE t.categorization <> 'manual'"
    ))
    .fetch_all(&mut *conn)
    .await?;
    let transfers = detect_transfers(&mut conn, &queue, &starters).await?;
    let no_model = Classifier::default();
    let no_starters = Starters::default();
    let mut tx = sqlx::Connection::begin(&mut *conn).await?;
    for row in &queue {
        let current = row.categorization()?;
        let decided = if let Some(transfer) = transfers.get(&row.id) {
            *transfer
        } else {
            match current {
                Categorization::Uncategorized
                | Categorization::Provider { .. }
                | Categorization::Transfer { .. } => categorize(
                    &row.details()?,
                    Categorization::Uncategorized,
                    &rules,
                    &model,
                    &starters,
                ),
                Categorization::Model { .. } => {
                    match categorize(&row.details()?, current, &rules, &no_model, &no_starters) {
                        rule @ Categorization::Rule { .. } => rule,
                        Categorization::Uncategorized
                        | Categorization::Manual { .. }
                        | Categorization::Model { .. }
                        | Categorization::Provider { .. }
                        | Categorization::Transfer { .. } => continue,
                    }
                }
                Categorization::Manual { .. } | Categorization::Rule { .. } => continue,
            }
        };
        if decided != current {
            set_categorization(&mut tx, TransactionId(row.id), decided, Some(current)).await?;
        }
    }
    tx.commit().await?;
    state.set_model(model);
    Ok(())
}
