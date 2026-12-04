use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::classifier::Classifier;
use crate::starter::Starters;
use crate::types::{AccountId, Categorization, CategoryId, Confidence, Money, RuleId, TxDetails};

/// A rule the API rejected because it could never be applied sensibly.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum InvalidRule {
    /// The match text was empty or only whitespace.
    #[error("rule pattern must not be empty")]
    EmptyPattern,
    /// `amount_min` was greater than `amount_max`.
    #[error("amount_min must not exceed amount_max")]
    InvertedRange,
    /// An amount bound was negative. Bounds compare against the absolute amount.
    #[error("amount bounds must not be negative")]
    NegativeBound,
}

/// What a rule matches on. Comparisons ignore case and surrounding whitespace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum RuleMatch {
    /// The merchant equals the text.
    MerchantEquals(Pattern),
    /// The merchant contains the text.
    MerchantContains(Pattern),
    /// The raw bank description contains the text.
    DescriptionContains(Pattern),
}

/// Non-empty, trimmed match text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(try_from = "String", into = "String")]
#[ts(type = "string")]
pub struct Pattern(String);

impl TryFrom<String> for Pattern {
    type Error = InvalidRule;
    fn try_from(s: String) -> Result<Pattern, InvalidRule> {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            return Err(InvalidRule::EmptyPattern);
        }
        Ok(Pattern(trimmed.to_owned()))
    }
}

impl From<Pattern> for String {
    fn from(p: Pattern) -> String {
        p.0
    }
}

impl Pattern {
    /// The match text as the user wrote it, trimmed.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl RuleMatch {
    fn matches(&self, tx: &TxDetails) -> bool {
        let lower = |s: &str| s.trim().to_lowercase();
        match self {
            RuleMatch::MerchantEquals(p) => lower(&tx.merchant) == lower(p.as_str()),
            RuleMatch::MerchantContains(p) => lower(&tx.merchant).contains(&lower(p.as_str())),
            RuleMatch::DescriptionContains(p) => {
                lower(&tx.description).contains(&lower(p.as_str()))
            }
        }
    }
}

/// Inclusive bounds on a transaction's absolute amount, so a rule for "$10 to $50"
/// reads the same for purchases and refunds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(try_from = "RawRange")]
pub struct AmountRange {
    amount_min: Option<Money>,
    amount_max: Option<Money>,
}

#[derive(Deserialize)]
struct RawRange {
    #[serde(default)]
    amount_min: Option<Money>,
    #[serde(default)]
    amount_max: Option<Money>,
}

impl TryFrom<RawRange> for AmountRange {
    type Error = InvalidRule;
    fn try_from(r: RawRange) -> Result<AmountRange, InvalidRule> {
        AmountRange::new(r.amount_min, r.amount_max)
    }
}

impl AmountRange {
    /// Builds a range.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidRule`] when a bound is negative or `min > max`.
    pub fn new(min: Option<Money>, max: Option<Money>) -> Result<AmountRange, InvalidRule> {
        if min.is_some_and(|m| m < Money::ZERO) || max.is_some_and(|m| m < Money::ZERO) {
            return Err(InvalidRule::NegativeBound);
        }
        if let (Some(lo), Some(hi)) = (min, max)
            && lo > hi
        {
            return Err(InvalidRule::InvertedRange);
        }
        Ok(AmountRange {
            amount_min: min,
            amount_max: max,
        })
    }

    /// The lower bound, if any.
    #[must_use]
    pub fn min(self) -> Option<Money> {
        self.amount_min
    }

    /// The upper bound, if any.
    #[must_use]
    pub fn max(self) -> Option<Money> {
        self.amount_max
    }

    fn contains(self, amount: Money) -> bool {
        let a = amount.abs();
        self.amount_min.is_none_or(|lo| a >= lo) && self.amount_max.is_none_or(|hi| a <= hi)
    }
}

/// A user rule. The matching rule with the lowest `priority` wins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Rule {
    /// Rule id.
    pub id: RuleId,
    /// Lower runs first.
    pub priority: i32,
    /// What the rule matches.
    pub matcher: RuleMatch,
    /// Optional bounds on the absolute amount.
    #[serde(flatten)]
    #[ts(flatten)]
    pub amount: AmountRange,
    /// Restrict the rule to one account.
    pub account: Option<AccountId>,
    /// The category the rule assigns.
    pub category: CategoryId,
}

impl Rule {
    /// Whether the rule applies to the transaction.
    #[must_use]
    pub fn matches(&self, tx: &TxDetails) -> bool {
        self.account.is_none_or(|a| a == tx.account)
            && self.amount.contains(tx.amount)
            && self.matcher.matches(tx)
    }
}

/// Decides a transaction's category.
///
/// Order: a `Manual` categorization is kept, then the first matching rule by
/// ascending priority (ties broken by id), then the classifier at or above
/// [`crate::MODEL_THRESHOLD`], then the starter category that the bank's own
/// label maps to (see [`crate::BANK_CATEGORIES`]), then `Uncategorized`.
#[must_use]
pub fn categorize(
    tx: &TxDetails,
    current: Categorization,
    rules: &[Rule],
    model: &Classifier,
    starters: &Starters,
) -> Categorization {
    if let Categorization::Manual { .. } = current {
        return current;
    }
    if let Some(rule) = rules
        .iter()
        .filter(|r| r.matches(tx))
        .min_by_key(|r| (r.priority, r.id))
    {
        return Categorization::Rule {
            category: rule.category,
            rule: rule.id,
        };
    }
    if let Some((category, confidence)) = model
        .predict(tx)
        .and_then(|p| Confidence::new(p.probability).map(|confidence| (p.category, confidence)))
    {
        return Categorization::Model {
            category,
            confidence,
        };
    }
    tx.provider_category
        .as_deref()
        .and_then(|bank| starters.for_bank_category(bank))
        .map_or(Categorization::Uncategorized, |category| {
            Categorization::Provider { category }
        })
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::*;
    use crate::types::{TxStatus, UserId};

    const GROCERIES: CategoryId = CategoryId(1);
    const DINING: CategoryId = CategoryId(2);

    fn tx(merchant: &str, cents: i64) -> TxDetails {
        TxDetails {
            account: AccountId(1),
            date: NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
            amount: Money(cents),
            status: TxStatus::Posted,
            merchant: merchant.to_owned(),
            description: format!("POS {merchant}"),
            provider_category: None,
        }
    }

    fn rule(id: i64, priority: i32, matcher: RuleMatch, category: CategoryId) -> Rule {
        Rule {
            id: RuleId(id),
            priority,
            matcher,
            amount: AmountRange::default(),
            account: None,
            category,
        }
    }

    fn pattern(s: &str) -> Pattern {
        Pattern::try_from(s.to_owned()).unwrap()
    }

    fn model_that_says_dining_for_costco() -> Classifier {
        let examples: Vec<_> = (0..5).map(|_| (tx("Costco", -5000), DINING)).collect();
        let others: Vec<_> = (0..5).map(|_| (tx("Safeway", -3000), GROCERIES)).collect();
        Classifier::train(examples.iter().chain(&others).map(|(t, c)| (t, *c)))
    }

    #[test]
    fn matching_rule_beats_confident_model() {
        let model = model_that_says_dining_for_costco();
        let t = tx("Costco", -5000);
        assert!(matches!(
            categorize(
                &t,
                Categorization::Uncategorized,
                &[],
                &model,
                &Starters::default()
            ),
            Categorization::Model {
                category: DINING,
                ..
            }
        ));

        let rules = [rule(
            7,
            0,
            RuleMatch::MerchantEquals(pattern("costco")),
            GROCERIES,
        )];
        assert_eq!(
            categorize(
                &t,
                Categorization::Uncategorized,
                &rules,
                &model,
                &Starters::default()
            ),
            Categorization::Rule {
                category: GROCERIES,
                rule: RuleId(7)
            }
        );
    }

    #[test]
    fn lowest_priority_rule_wins() {
        let rules = [
            rule(1, 5, RuleMatch::MerchantContains(pattern("cost")), DINING),
            rule(
                2,
                1,
                RuleMatch::DescriptionContains(pattern("pos costco")),
                GROCERIES,
            ),
        ];
        assert_eq!(
            categorize(
                &tx("Costco", -100),
                Categorization::Uncategorized,
                &rules,
                &Classifier::default(),
                &Starters::default()
            ),
            Categorization::Rule {
                category: GROCERIES,
                rule: RuleId(2)
            }
        );
    }

    #[test]
    fn bank_category_fills_in_after_rules_and_model() {
        let starters: Starters = [(crate::StarterCategory::Groceries, GROCERIES)]
            .into_iter()
            .collect();
        let mut market = tx("Berkeley Bowl", -4200);
        market.provider_category = Some("groceries".to_owned());
        assert_eq!(
            categorize(
                &market,
                Categorization::Uncategorized,
                &[],
                &Classifier::default(),
                &starters
            ),
            Categorization::Provider {
                category: GROCERIES
            }
        );

        let rules = [rule(
            3,
            0,
            RuleMatch::MerchantEquals(pattern("Berkeley Bowl")),
            DINING,
        )];
        assert!(matches!(
            categorize(
                &market,
                Categorization::Uncategorized,
                &rules,
                &Classifier::default(),
                &starters
            ),
            Categorization::Rule { .. }
        ));

        let mut costco = tx("Costco", -5000);
        costco.provider_category = Some("groceries".to_owned());
        assert!(matches!(
            categorize(
                &costco,
                Categorization::Uncategorized,
                &[],
                &model_that_says_dining_for_costco(),
                &starters
            ),
            Categorization::Model {
                category: DINING,
                ..
            }
        ));

        market.provider_category = Some("general".to_owned());
        assert_eq!(
            categorize(
                &market,
                Categorization::Uncategorized,
                &[],
                &Classifier::default(),
                &starters
            ),
            Categorization::Uncategorized
        );
    }

    #[test]
    fn manual_category_is_never_overwritten() {
        let manual = Categorization::Manual {
            category: DINING,
            by: UserId(1),
        };
        let rules = [rule(
            1,
            0,
            RuleMatch::MerchantEquals(pattern("Costco")),
            GROCERIES,
        )];
        let model = model_that_says_dining_for_costco();
        assert_eq!(
            categorize(
                &tx("Costco", -100),
                manual,
                &rules,
                &model,
                &Starters::default()
            ),
            manual
        );
    }

    #[test]
    fn amount_and_account_filters_restrict_rules() {
        let mut r = rule(
            1,
            0,
            RuleMatch::MerchantEquals(pattern("Costco")),
            GROCERIES,
        );
        r.amount = AmountRange::new(Some(Money(1000)), Some(Money(2000))).unwrap();
        assert!(r.matches(&tx("Costco", -1500)));
        assert!(r.matches(&tx("Costco", 1500)));
        assert!(!r.matches(&tx("Costco", -2500)));
        r.account = Some(AccountId(2));
        assert!(!r.matches(&tx("Costco", -1500)));
    }

    #[test]
    fn invalid_rules_do_not_parse() {
        assert_eq!(
            AmountRange::new(Some(Money(5)), Some(Money(1))),
            Err(InvalidRule::InvertedRange)
        );
        assert_eq!(
            AmountRange::new(Some(Money(-5)), None),
            Err(InvalidRule::NegativeBound)
        );
        let empty = r#"{"type":"merchant_equals","value":"   "}"#;
        assert!(serde_json::from_str::<RuleMatch>(empty).is_err());
    }
}
