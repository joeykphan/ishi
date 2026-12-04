//! Pure domain logic for Hearth. Nothing in this crate performs IO.
//!
//! Money is signed cents with outflow negative for every account type. The
//! Teller adapter in `hearth-server` normalizes signs before data reaches here.

mod budget;
mod categorize;
mod classifier;
mod starter;
mod transfer;
mod types;

pub use budget::{
    Alert, AlertKind, BudgetLine, MonthEntry, Pace, SUGGESTION_LOOKBACK_MONTHS, budget_line,
    first_complete_month, suggest,
};
pub use categorize::{AmountRange, InvalidRule, Pattern, Rule, RuleMatch, categorize};
pub use classifier::{Classifier, MODEL_THRESHOLD, Prediction};
pub use starter::{
    BANK_CATEGORIES, StarterCategory, Starters, TransferKind, starter_for_bank_category,
};
pub use transfer::{TRANSFER_WINDOW_DAYS, TransferCandidate, TransferPair, pair_transfers};
pub use types::{
    AccountId, Categorization, CategoryId, CategoryKind, Confidence, InvalidMonth, Money, Month,
    RuleId, TransactionId, TxDetails, TxStatus, UserId,
};
