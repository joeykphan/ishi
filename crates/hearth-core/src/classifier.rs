use std::collections::{BTreeMap, HashMap, HashSet};

use crate::types::{CategoryId, TxDetails};

/// The classifier's prediction becomes a `Model` categorization at or above this probability.
pub const MODEL_THRESHOLD: f32 = 0.70;

/// The classifier's best guess and its posterior probability.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Prediction {
    /// The most likely category.
    pub category: CategoryId,
    /// Posterior probability of `category`, in `0.0..=1.0`.
    pub probability: f32,
}

#[derive(Debug, Default, Clone)]
struct ClassStats {
    docs: u32,
    tokens: u32,
    counts: HashMap<String, u32>,
}

/// Multinomial naive Bayes with Laplace smoothing over transaction text.
///
/// Features are lowercase tokens of the merchant and description with digits
/// stripped, plus `pc:<provider_category>`. Train it on `Manual` and `Rule`
/// labels only, never on its own `Model` output.
#[derive(Debug, Default, Clone)]
pub struct Classifier {
    classes: BTreeMap<CategoryId, ClassStats>,
    vocab: HashSet<String>,
    docs: u32,
}

fn features(tx: &TxDetails) -> Vec<String> {
    let text = format!("{} {}", tx.merchant, tx.description).to_lowercase();
    let mut out: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .map(|t| {
            t.chars()
                .filter(|c| !c.is_ascii_digit())
                .collect::<String>()
        })
        .filter(|t| t.chars().count() >= 2)
        .collect();
    if let Some(pc) = &tx.provider_category {
        out.push(format!("pc:{}", pc.to_lowercase()));
    }
    out
}

impl Classifier {
    /// Builds a model from labeled transactions.
    #[must_use]
    pub fn train<'a>(
        examples: impl IntoIterator<Item = (&'a TxDetails, CategoryId)>,
    ) -> Classifier {
        let mut model = Classifier::default();
        for (tx, category) in examples {
            let stats = model.classes.entry(category).or_default();
            stats.docs += 1;
            model.docs += 1;
            for token in features(tx) {
                stats.tokens += 1;
                *stats.counts.entry(token.clone()).or_default() += 1;
                model.vocab.insert(token);
            }
        }
        model
    }

    /// The most likely category, or `None` when the model has nothing to go on:
    /// fewer than two categories trained, or no feature of `tx` seen in training.
    /// With one category every posterior is 1.0, so a single shared token such as
    /// "web" would label a utility bill as rent. Without the feature check an
    /// unknown merchant would get the most common category from the prior alone.
    #[must_use]
    pub fn predict(&self, tx: &TxDetails) -> Option<Prediction> {
        if self.classes.len() < 2 {
            return None;
        }
        let known: Vec<String> = features(tx)
            .into_iter()
            .filter(|t| self.vocab.contains(t))
            .collect();
        if known.is_empty() {
            return None;
        }
        let vocab = f64::from(u32::try_from(self.vocab.len()).unwrap_or(u32::MAX));
        let scores: Vec<(CategoryId, f64)> = self
            .classes
            .iter()
            .map(|(&category, stats)| {
                let prior = (f64::from(stats.docs) / f64::from(self.docs)).ln();
                let denom = f64::from(stats.tokens) + vocab;
                let likelihood: f64 = known
                    .iter()
                    .map(|t| {
                        ((f64::from(stats.counts.get(t).copied().unwrap_or(0)) + 1.0) / denom).ln()
                    })
                    .sum();
                (category, prior + likelihood)
            })
            .collect();
        let (category, best) = scores.iter().copied().max_by(|a, b| a.1.total_cmp(&b.1))?;
        let total: f64 = scores.iter().map(|(_, s)| (s - best).exp()).sum();
        #[expect(clippy::cast_possible_truncation, reason = "a probability fits in f32")]
        let probability = (1.0 / total) as f32;
        Some(Prediction {
            category,
            probability,
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::*;
    use crate::categorize::categorize;
    use crate::starter::Starters;
    use crate::types::{AccountId, Categorization, Money, TxStatus};

    const GROCERIES: CategoryId = CategoryId(1);
    const DINING: CategoryId = CategoryId(2);
    const COFFEE: CategoryId = CategoryId(3);

    fn tx(merchant: &str, description: &str) -> TxDetails {
        TxDetails {
            account: AccountId(1),
            date: NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
            amount: Money(-1200),
            status: TxStatus::Posted,
            merchant: merchant.to_owned(),
            description: description.to_owned(),
            provider_category: None,
        }
    }

    fn base_examples() -> Vec<(TxDetails, CategoryId)> {
        vec![
            (tx("Safeway", "SAFEWAY #1234 OAKLAND"), GROCERIES),
            (tx("Safeway", "SAFEWAY #0981 BERKELEY"), GROCERIES),
            (tx("Trader Joe's", "TRADER JOE S #552"), GROCERIES),
            (tx("Chipotle", "CHIPOTLE 0423"), DINING),
            (tx("Chipotle", "CHIPOTLE ONLINE"), DINING),
            (tx("Sweetgreen", "SWEETGREEN SF"), DINING),
        ]
    }

    fn train(examples: &[(TxDetails, CategoryId)]) -> Classifier {
        Classifier::train(examples.iter().map(|(t, c)| (t, *c)))
    }

    #[test]
    fn learns_a_merchant_after_corrections() {
        let mut examples = base_examples();
        let blue_bottle = tx("Blue Bottle Coffee", "BLUE BOTTLE COFFEE 0193");

        let before = categorize(
            &blue_bottle,
            Categorization::Uncategorized,
            &[],
            &train(&examples),
            &Starters::default(),
        );
        assert_eq!(before, Categorization::Uncategorized);

        for store in ["0193", "0044", "1180"] {
            examples.push((
                tx("Blue Bottle Coffee", &format!("BLUE BOTTLE COFFEE {store}")),
                COFFEE,
            ));
        }
        let after = categorize(
            &blue_bottle,
            Categorization::Uncategorized,
            &[],
            &train(&examples),
            &Starters::default(),
        );
        assert!(
            matches!(
                after,
                Categorization::Model {
                    category: COFFEE,
                    ..
                }
            ),
            "{after:?}"
        );
    }

    #[test]
    fn abstains_below_threshold() {
        let model = train(&base_examples());
        // "safeway" says groceries and "chipotle" says dining in equal measure.
        let ambiguous = tx("Safeway Chipotle", "SAFEWAY CHIPOTLE");
        let p = model.predict(&ambiguous).unwrap();
        assert!(p.probability < MODEL_THRESHOLD, "{p:?}");
        assert_eq!(
            categorize(
                &ambiguous,
                Categorization::Uncategorized,
                &[],
                &model,
                &Starters::default()
            ),
            Categorization::Uncategorized
        );
    }

    #[test]
    fn abstains_on_unseen_merchant_even_with_skewed_prior() {
        let examples: Vec<_> = (0..20)
            .map(|i| (tx("Safeway", &format!("SAFEWAY {i}")), GROCERIES))
            .collect();
        let mut examples = examples;
        examples.push((tx("Chipotle", "CHIPOTLE"), DINING));
        assert_eq!(
            train(&examples).predict(&tx("Zuni Cafe", "ZUNI CAFE")),
            None
        );
    }

    #[test]
    fn abstains_until_two_categories_are_trained() {
        let rent = tx("Parkside Apartments", "PARKSIDE APTS RENT WEB PMT");
        let model = train(&[(rent, CategoryId(9))]);
        let utility = tx("PG&E", "PGANDE WEB ONLINE");
        assert_eq!(model.predict(&utility), None);
        assert_eq!(
            categorize(
                &utility,
                Categorization::Uncategorized,
                &[],
                &model,
                &Starters::default()
            ),
            Categorization::Uncategorized
        );
    }

    #[test]
    fn digits_are_stripped_and_provider_category_is_a_feature() {
        let mut a = tx("", "1234");
        a.provider_category = Some("Groceries".to_owned());
        assert_eq!(features(&a), vec!["pc:groceries".to_owned()]);
    }
}
