use std::fmt;
use std::iter::Sum;
use std::ops::{Add, AddAssign, Neg, Sub};
use std::str::FromStr;

use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use ts_rs::TS;

use crate::classifier::MODEL_THRESHOLD;

/// Signed cents. Outflow is negative and inflow is positive for every account type.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS,
)]
#[serde(transparent)]
#[ts(type = "number")]
pub struct Money(pub i64);

impl Money {
    /// Zero cents.
    pub const ZERO: Money = Money(0);

    /// The absolute amount in cents.
    #[must_use]
    pub fn abs(self) -> Money {
        Money(self.0.abs())
    }
}

impl Add for Money {
    type Output = Money;
    fn add(self, rhs: Money) -> Money {
        Money(self.0 + rhs.0)
    }
}

impl AddAssign for Money {
    fn add_assign(&mut self, rhs: Money) {
        self.0 += rhs.0;
    }
}

impl Sub for Money {
    type Output = Money;
    fn sub(self, rhs: Money) -> Money {
        Money(self.0 - rhs.0)
    }
}

impl Neg for Money {
    type Output = Money;
    fn neg(self) -> Money {
        Money(-self.0)
    }
}

impl Sum for Money {
    fn sum<I: Iterator<Item = Money>>(iter: I) -> Money {
        Money(iter.map(|m| m.0).sum())
    }
}

macro_rules! id_newtype {
    ($($(#[$meta:meta])* $name:ident),* $(,)?) => {$(
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
        #[serde(transparent)]
        #[ts(type = "number")]
        pub struct $name(pub i64);

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}", self.0)
            }
        }
    )*};
}

id_newtype!(
    /// A household member.
    UserId,
    /// A bank account linked through Teller.
    AccountId,
    /// A synced bank transaction.
    TransactionId,
    /// A user-defined category.
    CategoryId,
    /// A user-defined categorization rule.
    RuleId,
);

/// A calendar month. Serializes as `"YYYY-MM"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, TS)]
#[ts(type = "string")]
pub struct Month {
    year: i32,
    month: u32,
}

/// The input was not a valid `YYYY-MM` month.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid month {0:?}, expected YYYY-MM")]
pub struct InvalidMonth(pub String);

impl Month {
    /// Builds a month, or `None` when `month` is outside `1..=12`.
    #[must_use]
    pub fn new(year: i32, month: u32) -> Option<Month> {
        // NaiveDate bounds the year too, so every Month has a valid first day.
        NaiveDate::from_ymd_opt(year, month, 1).map(|_| Month { year, month })
    }

    /// The month that contains `date`.
    #[must_use]
    pub fn of(date: NaiveDate) -> Month {
        Month {
            year: date.year(),
            month: date.month(),
        }
    }

    /// The calendar year.
    #[must_use]
    pub fn year(self) -> i32 {
        self.year
    }

    /// The month number, `1..=12`.
    #[must_use]
    pub fn number(self) -> u32 {
        self.month
    }

    /// The first day of the month.
    #[must_use]
    pub fn first_day(self) -> NaiveDate {
        NaiveDate::from_ymd_opt(self.year, self.month, 1).expect("Month::new validated the date")
    }

    /// The last day of the month.
    #[must_use]
    pub fn last_day(self) -> NaiveDate {
        self.next()
            .first_day()
            .pred_opt()
            .expect("a month always has a previous day")
    }

    /// The number of days in the month.
    #[must_use]
    pub fn days(self) -> u32 {
        self.last_day().day()
    }

    /// The following month.
    #[must_use]
    pub fn next(self) -> Month {
        if self.month == 12 {
            Month {
                year: self.year + 1,
                month: 1,
            }
        } else {
            Month {
                year: self.year,
                month: self.month + 1,
            }
        }
    }

    /// The preceding month.
    #[must_use]
    pub fn prev(self) -> Month {
        if self.month == 1 {
            Month {
                year: self.year - 1,
                month: 12,
            }
        } else {
            Month {
                year: self.year,
                month: self.month - 1,
            }
        }
    }
}

impl fmt::Display for Month {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}", self.year, self.month)
    }
}

impl FromStr for Month {
    type Err = InvalidMonth;
    fn from_str(s: &str) -> Result<Month, InvalidMonth> {
        let err = || InvalidMonth(s.to_owned());
        let (y, m) = s.split_once('-').ok_or_else(err)?;
        if y.len() != 4 || m.len() != 2 {
            return Err(err());
        }
        let year = y.parse().map_err(|_| err())?;
        let month = m.parse().map_err(|_| err())?;
        Month::new(year, month).ok_or_else(err)
    }
}

impl Serialize for Month {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Month {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Month, D::Error> {
        let s = String::deserialize(d)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

/// How a category counts toward budgets. `Transfer` is excluded from spending and budgets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum CategoryKind {
    /// Spending. Gets a budget line.
    Expense,
    /// Money coming in.
    Income,
    /// Money moving between the household's own accounts.
    Transfer,
}

/// Whether the bank has settled a transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum TxStatus {
    /// Authorized but not settled. The bank can replace it with a posted transaction.
    Pending,
    /// Settled.
    Posted,
}

/// Classifier confidence at or above [`MODEL_THRESHOLD`], so a `Model` categorization
/// cannot carry a low-confidence guess.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Serialize, TS)]
#[serde(transparent)]
pub struct Confidence(f32);

impl Confidence {
    /// Returns `None` when `p` is below [`MODEL_THRESHOLD`] or not a probability.
    #[must_use]
    pub fn new(p: f32) -> Option<Confidence> {
        (MODEL_THRESHOLD..=1.0)
            .contains(&p)
            .then_some(Confidence(p))
    }

    /// The probability, in `MODEL_THRESHOLD..=1.0`.
    #[must_use]
    pub fn value(self) -> f32 {
        self.0
    }
}

impl<'de> Deserialize<'de> for Confidence {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Confidence, D::Error> {
        let p = f32::deserialize(d)?;
        Confidence::new(p).ok_or_else(|| serde::de::Error::custom("confidence below threshold"))
    }
}

/// Who decided a transaction's category, and the category itself.
///
/// The category lives inside the variants so that an uncategorized transaction
/// cannot carry a category and a categorized one cannot lack one.
/// `Manual` is never overwritten by sync, rules, transfer detection, or the classifier.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Categorization {
    /// In the review queue.
    Uncategorized,
    /// Set by a household member.
    Manual { category: CategoryId, by: UserId },
    /// Set by a user rule.
    Rule { category: CategoryId, rule: RuleId },
    /// Predicted by the classifier.
    Model {
        category: CategoryId,
        confidence: Confidence,
    },
    /// Filled in from the bank's own category label when no rule matched and the
    /// classifier abstained. The classifier never trains on it.
    Provider { category: CategoryId },
    /// One half of a transfer between two household accounts. `counterpart` is
    /// the other half, which carries a `Transfer` pointing back.
    Transfer {
        category: CategoryId,
        counterpart: TransactionId,
    },
}

impl Categorization {
    /// The assigned category, if any.
    #[must_use]
    pub fn category(self) -> Option<CategoryId> {
        match self {
            Categorization::Uncategorized => None,
            Categorization::Manual { category, .. }
            | Categorization::Rule { category, .. }
            | Categorization::Model { category, .. }
            | Categorization::Provider { category }
            | Categorization::Transfer { category, .. } => Some(category),
        }
    }
}

/// The provider-supplied facts about a transaction, after sign normalization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TxDetails {
    /// The account the transaction belongs to.
    pub account: AccountId,
    /// The date the bank reports.
    pub date: NaiveDate,
    /// Signed amount, outflow negative.
    pub amount: Money,
    /// Pending or posted.
    pub status: TxStatus,
    /// Normalized display name.
    pub merchant: String,
    /// Raw bank description.
    pub description: String,
    /// The provider's own category label, if any.
    pub provider_category: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn month_round_trips_and_rejects_garbage() {
        let m: Month = "2026-12".parse().unwrap();
        assert_eq!(m.to_string(), "2026-12");
        assert_eq!(m.next().to_string(), "2027-01");
        assert_eq!(m.prev().to_string(), "2026-11");
        assert_eq!("2024-02".parse::<Month>().unwrap().days(), 29);
        for bad in ["2026-13", "2026-1", "26-01", "2026/01", "abcd-ef", ""] {
            assert!(bad.parse::<Month>().is_err(), "{bad}");
        }
    }

    #[test]
    fn confidence_rejects_values_below_threshold() {
        assert!(Confidence::new(0.69).is_none());
        assert!(Confidence::new(0.70).is_some());
        assert!(Confidence::new(1.01).is_none());
        assert!(serde_json::from_str::<Confidence>("0.5").is_err());
    }
}
