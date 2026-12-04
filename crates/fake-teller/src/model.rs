//! Fake-teller state and its Teller JSON rendering.

use chrono::NaiveDate;
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AccountKind {
    Checking,
    CreditCard,
}

#[derive(Debug, Clone)]
pub(crate) struct Account {
    pub id: String,
    pub enrollment_id: String,
    pub institution_id: String,
    pub institution_name: String,
    pub kind: AccountKind,
    pub name: String,
    pub last_four: String,
    /// Ledger balance as Teller reports it: funds for checking, amount owed for credit.
    pub ledger_cents: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TxState {
    Pending,
    Posted,
}

/// A transaction with `cents` in household sign (outflow negative).
#[derive(Debug, Clone)]
pub(crate) struct Transaction {
    pub id: String,
    pub account_id: String,
    pub cents: i64,
    pub date: NaiveDate,
    pub description: String,
    pub state: TxState,
    pub kind: String,
    pub category: Option<String>,
    pub counterparty: Option<String>,
}

pub(crate) fn decimal(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let abs = cents.unsigned_abs();
    format!("{sign}{}.{:02}", abs / 100, abs % 100)
}

impl Account {
    pub(crate) fn to_json(&self, base: &str) -> Value {
        let (kind, subtype) = match self.kind {
            AccountKind::Checking => ("depository", "checking"),
            AccountKind::CreditCard => ("credit", "credit_card"),
        };
        let id = &self.id;
        json!({
            "id": id,
            "enrollment_id": self.enrollment_id,
            "institution": { "id": self.institution_id, "name": self.institution_name },
            "type": kind,
            "subtype": subtype,
            "status": "open",
            "name": self.name,
            "currency": "USD",
            "last_four": self.last_four,
            "links": {
                "self": format!("{base}/accounts/{id}"),
                "details": format!("{base}/accounts/{id}/details"),
                "balances": format!("{base}/accounts/{id}/balances"),
                "transactions": format!("{base}/accounts/{id}/transactions"),
            }
        })
    }

    pub(crate) fn balances_json(&self, base: &str) -> Value {
        let id = &self.id;
        json!({
            "account_id": id,
            "ledger": decimal(self.ledger_cents),
            "available": decimal(self.ledger_cents),
            "links": {
                "self": format!("{base}/accounts/{id}/balances"),
                "account": format!("{base}/accounts/{id}"),
            }
        })
    }
}

impl Transaction {
    /// Renders Teller JSON. Teller signs credit-card amounts the other way round:
    /// a purchase is positive and a payment is negative.
    pub(crate) fn to_json(&self, account_kind: AccountKind, base: &str) -> Value {
        let teller_cents = match account_kind {
            AccountKind::Checking => self.cents,
            AccountKind::CreditCard => -self.cents,
        };
        let (status, processing) = match self.state {
            TxState::Pending => ("pending", "pending"),
            TxState::Posted => ("posted", "complete"),
        };
        json!({
            "id": self.id,
            "account_id": self.account_id,
            "amount": decimal(teller_cents),
            "date": self.date.format("%Y-%m-%d").to_string(),
            "description": self.description,
            "status": status,
            "type": self.kind,
            "running_balance": null,
            "details": {
                "processing_status": processing,
                "category": self.category,
                "counterparty": {
                    "name": self.counterparty,
                    "type": self.counterparty.as_ref().map(|_| "organization"),
                }
            },
            "links": {
                "self": format!("{base}/accounts/{}/transactions/{}", self.account_id, self.id),
                "account": format!("{base}/accounts/{}", self.account_id),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::decimal;

    #[test]
    fn decimal_formats_cents() {
        assert_eq!(decimal(-8_646), "-86.46");
        assert_eq!(decimal(5), "0.05");
        assert_eq!(decimal(-5), "-0.05");
        assert_eq!(decimal(325_000), "3250.00");
    }
}
