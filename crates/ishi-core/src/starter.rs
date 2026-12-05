use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::types::CategoryId;

/// The categories the first migration seeds. The bank category table and
/// transfer detection name these instead of category ids or names, so a
/// household can rename a starter category and keep both features.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StarterCategory {
    /// "Rent & Mortgage".
    RentMortgage,
    /// "Groceries".
    Groceries,
    /// "Utilities".
    Utilities,
    /// "Transportation".
    Transportation,
    /// "Health".
    Health,
    /// "Dining".
    Dining,
    /// "Shopping".
    Shopping,
    /// "Entertainment".
    Entertainment,
    /// "Subscriptions".
    Subscriptions,
    /// "Fitness".
    Fitness,
    /// "Paycheck".
    Paycheck,
    /// "Other Income".
    OtherIncome,
    /// "Credit Card Payment", a transfer category.
    CreditCardPayment,
    /// "Transfer", a transfer category.
    Transfer,
}

/// Every Teller `details.category` value, and the starter category it fills in
/// when no rule matches and the classifier abstains. `None` marks a value that
/// covers too many kinds of spending to guess, so the transaction goes to review.
///
/// Source: <https://teller.io/docs/api/account/transactions>.
pub const BANK_CATEGORIES: [(&str, Option<StarterCategory>); 28] = [
    ("accommodation", None),
    ("advertising", None),
    ("bar", Some(StarterCategory::Dining)),
    ("charity", None),
    ("clothing", Some(StarterCategory::Shopping)),
    ("dining", Some(StarterCategory::Dining)),
    ("education", None),
    ("electronics", Some(StarterCategory::Shopping)),
    ("entertainment", Some(StarterCategory::Entertainment)),
    ("fuel", Some(StarterCategory::Transportation)),
    ("general", None),
    ("groceries", Some(StarterCategory::Groceries)),
    ("health", Some(StarterCategory::Health)),
    ("home", Some(StarterCategory::RentMortgage)),
    ("income", Some(StarterCategory::Paycheck)),
    ("insurance", None),
    ("investment", None),
    // Teller labels credit card payments `loan`. Transfer detection handles the
    // ones between household accounts. A payment to an unlinked lender needs a person.
    ("loan", None),
    ("office", None),
    ("phone", Some(StarterCategory::Utilities)),
    ("service", None),
    ("shopping", Some(StarterCategory::Shopping)),
    ("software", Some(StarterCategory::Subscriptions)),
    ("sport", Some(StarterCategory::Fitness)),
    ("tax", None),
    ("transport", Some(StarterCategory::Transportation)),
    ("transportation", Some(StarterCategory::Transportation)),
    ("utilities", Some(StarterCategory::Utilities)),
];

/// The starter category for a Teller `details.category` value, ignoring case.
#[must_use]
pub fn starter_for_bank_category(value: &str) -> Option<StarterCategory> {
    let value = value.trim();
    BANK_CATEGORIES
        .iter()
        .find(|(bank, _)| bank.eq_ignore_ascii_case(value))
        .and_then(|(_, starter)| *starter)
}

/// What a detected transfer pays for, which picks its category.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferKind {
    /// One half is on a credit card.
    CardPayment,
    /// Money moved between two depository accounts.
    BetweenAccounts,
}

/// The household's category id for each starter category it still has.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Starters(HashMap<StarterCategory, CategoryId>);

impl FromIterator<(StarterCategory, CategoryId)> for Starters {
    fn from_iter<I: IntoIterator<Item = (StarterCategory, CategoryId)>>(iter: I) -> Starters {
        Starters(iter.into_iter().collect())
    }
}

impl Starters {
    /// The household's category for `starter`, unless it was deleted or archived.
    #[must_use]
    pub fn get(&self, starter: StarterCategory) -> Option<CategoryId> {
        self.0.get(&starter).copied()
    }

    /// The category for a detected transfer: Credit Card Payment for a card
    /// payment and Transfer otherwise. Either one stands in when the other was
    /// deleted or archived. `None` when the household has neither.
    #[must_use]
    pub fn for_transfer(&self, kind: TransferKind) -> Option<CategoryId> {
        let (first, second) = match kind {
            TransferKind::CardPayment => (
                StarterCategory::CreditCardPayment,
                StarterCategory::Transfer,
            ),
            TransferKind::BetweenAccounts => (
                StarterCategory::Transfer,
                StarterCategory::CreditCardPayment,
            ),
        };
        self.get(first).or_else(|| self.get(second))
    }

    /// The category that a bank's own label fills in, if the table maps it.
    #[must_use]
    pub fn for_bank_category(&self, value: &str) -> Option<CategoryId> {
        starter_for_bank_category(value).and_then(|s| self.get(s))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_lists_each_documented_teller_category_once() {
        let documented = "accommodation advertising bar charity clothing dining education \
             electronics entertainment fuel general groceries health home income insurance \
             investment loan office phone service shopping software sport tax transport \
             transportation utilities";
        let listed: Vec<&str> = BANK_CATEGORIES.iter().map(|(bank, _)| *bank).collect();
        assert_eq!(listed, documented.split_whitespace().collect::<Vec<_>>());
    }

    #[test]
    fn transfers_fall_back_to_the_other_transfer_category() {
        let both: Starters = [
            (StarterCategory::CreditCardPayment, CategoryId(13)),
            (StarterCategory::Transfer, CategoryId(14)),
        ]
        .into_iter()
        .collect();
        assert_eq!(
            both.for_transfer(TransferKind::CardPayment),
            Some(CategoryId(13))
        );
        assert_eq!(
            both.for_transfer(TransferKind::BetweenAccounts),
            Some(CategoryId(14))
        );
        let one: Starters = [(StarterCategory::Transfer, CategoryId(14))]
            .into_iter()
            .collect();
        assert_eq!(
            one.for_transfer(TransferKind::CardPayment),
            Some(CategoryId(14))
        );
        assert_eq!(
            Starters::default().for_transfer(TransferKind::CardPayment),
            None
        );
    }

    #[test]
    fn maps_bank_categories_to_the_household_ids() {
        let starters: Starters = [
            (StarterCategory::Groceries, CategoryId(2)),
            (StarterCategory::Transportation, CategoryId(4)),
        ]
        .into_iter()
        .collect();
        assert_eq!(starters.for_bank_category("groceries"), Some(CategoryId(2)));
        assert_eq!(starters.for_bank_category(" Fuel "), Some(CategoryId(4)));
        assert_eq!(starters.for_bank_category("transport"), Some(CategoryId(4)));
        assert_eq!(
            starters.for_bank_category("dining"),
            None,
            "deleted starter"
        );
        assert_eq!(starters.for_bank_category("general"), None, "too broad");
        assert_eq!(starters.for_bank_category("crypto"), None, "unknown value");
    }
}
