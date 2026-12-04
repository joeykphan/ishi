use std::collections::BTreeMap;

use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::types::{CategoryId, Money, Month};

/// How many complete months [`suggest`] looks back.
pub const SUGGESTION_LOOKBACK_MONTHS: u32 = 6;

/// Where an expense category stands against its budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Pace {
    /// Nothing assigned and nothing rolled over.
    NoBudget,
    /// Spending is within budget at the current rate.
    OnTrack,
    /// The linear projection of this month's spending exceeds the budget.
    AtRisk { projected_overspend: Money },
    /// `available` is negative.
    Over,
}

/// One expense category's envelope for one month.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BudgetLine {
    /// The category.
    pub category: CategoryId,
    /// The month.
    pub month: Month,
    /// User-set amount, 0 if unset.
    pub assigned: Money,
    /// Sum of the month's transaction amounts. Spending is negative.
    pub activity: Money,
    /// The previous month's `available`, carried forward.
    pub rollover: Money,
    /// `rollover + assigned + activity`.
    pub available: Money,
    /// Pacing status.
    pub pace: Pace,
}

/// One month of inputs for a category.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MonthEntry {
    /// User-set amount.
    pub assigned: Money,
    /// Sum of transaction amounts, spending negative.
    pub activity: Money,
}

/// Computes a category's line for `month`.
///
/// `history` holds every month with an assignment or activity. Months before
/// `month` roll forward in full, so overspending carries forward as a negative
/// rollover. `today` decides how much of `month` has elapsed for pacing.
#[must_use]
pub fn budget_line(
    category: CategoryId,
    month: Month,
    history: &BTreeMap<Month, MonthEntry>,
    today: NaiveDate,
) -> BudgetLine {
    let rollover: Money = history
        .range(..month)
        .map(|(_, e)| e.assigned + e.activity)
        .sum();
    let MonthEntry { assigned, activity } = history.get(&month).copied().unwrap_or_default();
    let available = rollover + assigned + activity;
    let pace = pace(rollover + assigned, activity, available, month, today);
    BudgetLine {
        category,
        month,
        assigned,
        activity,
        rollover,
        available,
        pace,
    }
}

fn pace(budget: Money, activity: Money, available: Money, month: Month, today: NaiveDate) -> Pace {
    if available < Money::ZERO {
        return Pace::Over;
    }
    if budget <= Money::ZERO {
        return Pace::NoBudget;
    }
    let days = month.days();
    let current = Month::of(today);
    let elapsed = if month < current {
        days
    } else if month > current {
        0
    } else {
        today.day()
    };
    if elapsed == 0 {
        return Pace::OnTrack;
    }
    let spent = i128::from(-activity.0);
    let projected = spent * i128::from(days) / i128::from(elapsed);
    let overspend = projected - i128::from(budget.0);
    if overspend > 0 {
        let projected_overspend = Money(i64::try_from(overspend).unwrap_or(i64::MAX));
        Pace::AtRisk {
            projected_overspend,
        }
    } else {
        Pace::OnTrack
    }
}

/// Why a category needs attention.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AlertKind {
    /// Projected to overspend by this much.
    AtRisk { projected_overspend: Money },
    /// Already overspent by this much (a positive amount).
    Over { overspent: Money },
}

/// A pacing alert, derived from [`Pace`] on read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Alert {
    /// The category.
    pub category: CategoryId,
    /// What is wrong.
    #[serde(flatten)]
    #[ts(flatten)]
    pub kind: AlertKind,
}

impl BudgetLine {
    /// The alert for this line, if its pace warrants one.
    #[must_use]
    pub fn alert(&self) -> Option<Alert> {
        let kind = match self.pace {
            Pace::NoBudget | Pace::OnTrack => return None,
            Pace::AtRisk {
                projected_overspend,
            } => AlertKind::AtRisk {
                projected_overspend,
            },
            Pace::Over => AlertKind::Over {
                overspent: -self.available,
            },
        };
        Some(Alert {
            category: self.category,
            kind,
        })
    }
}

/// Suggests a budget for `month` from past activity.
///
/// `activity` maps each month that has transactions in the category to its
/// summed amount (spending negative). The suggestion is the median monthly
/// spending over the last [`SUGGESTION_LOOKBACK_MONTHS`] months before `month`
/// that have data, rounded up to the next $5. Returns `None` when fewer than
/// two of those months have data.
#[must_use]
pub fn suggest(activity: &BTreeMap<Month, Money>, month: Month) -> Option<Money> {
    let start = (0..SUGGESTION_LOOKBACK_MONTHS).fold(month, |m, _| m.prev());
    let mut spent: Vec<u64> = activity
        .range(start..month)
        .map(|(_, a)| (-a.0).max(0).unsigned_abs())
        .collect();
    if spent.len() < 2 {
        return None;
    }
    spent.sort_unstable();
    let mid = spent.len() / 2;
    let median = if spent.len() % 2 == 1 {
        spent[mid]
    } else {
        (spent[mid - 1] + spent[mid]).div_ceil(2)
    };
    Some(Money(
        i64::try_from(median.div_ceil(500) * 500).unwrap_or(i64::MAX),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAT: CategoryId = CategoryId(1);

    fn m(s: &str) -> Month {
        s.parse().unwrap()
    }

    fn day(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    fn entry(assigned: i64, activity: i64) -> MonthEntry {
        MonthEntry {
            assigned: Money(assigned),
            activity: Money(activity),
        }
    }

    #[test]
    fn rollover_carries_overspending_forward() {
        let history = BTreeMap::from([
            (m("2026-10"), entry(10_000, -8_000)),  // 20.00 left
            (m("2026-11"), entry(10_000, -15_000)), // 30.00 over
            (m("2026-12"), entry(10_000, -1_000)),
        ]);
        let nov = budget_line(CAT, m("2026-11"), &history, day("2026-12-15"));
        assert_eq!(nov.rollover, Money(2_000));
        assert_eq!(nov.available, Money(-3_000));
        assert_eq!(nov.pace, Pace::Over);

        let dec = budget_line(CAT, m("2026-12"), &history, day("2026-12-15"));
        assert_eq!(dec.rollover, Money(-3_000));
        assert_eq!(dec.available, Money(6_000));
    }

    #[test]
    fn months_without_entries_still_carry_forward() {
        let history = BTreeMap::from([(m("2026-08"), entry(5_000, 0))]);
        let dec = budget_line(CAT, m("2026-12"), &history, day("2026-12-01"));
        assert_eq!(dec.rollover, Money(5_000));
        assert_eq!(dec.available, Money(5_000));
    }

    #[test]
    fn pacing_flags_at_risk_from_linear_projection() {
        // $40 spent by Dec 10 projects to $124 over 31 days against $100.
        let history = BTreeMap::from([(m("2026-12"), entry(10_000, -4_000))]);
        let line = budget_line(CAT, m("2026-12"), &history, day("2026-12-10"));
        assert_eq!(
            line.pace,
            Pace::AtRisk {
                projected_overspend: Money(2_400)
            }
        );
        assert_eq!(
            line.alert(),
            Some(Alert {
                category: CAT,
                kind: AlertKind::AtRisk {
                    projected_overspend: Money(2_400)
                }
            })
        );

        let slower = budget_line(CAT, m("2026-12"), &history, day("2026-12-20"));
        assert_eq!(slower.pace, Pace::OnTrack);
        assert_eq!(slower.alert(), None);
    }

    #[test]
    fn pacing_flags_over_when_available_is_negative() {
        let history = BTreeMap::from([(m("2026-12"), entry(10_000, -12_500))]);
        let line = budget_line(CAT, m("2026-12"), &history, day("2026-12-28"));
        assert_eq!(line.pace, Pace::Over);
        assert_eq!(
            line.alert().map(|a| a.kind),
            Some(AlertKind::Over {
                overspent: Money(2_500)
            })
        );
    }

    #[test]
    fn pacing_without_budget_or_in_future_months() {
        let empty = budget_line(CAT, m("2026-12"), &BTreeMap::new(), day("2026-12-10"));
        assert_eq!(empty.pace, Pace::NoBudget);
        let history = BTreeMap::from([(m("2027-01"), entry(10_000, -9_000))]);
        let future = budget_line(CAT, m("2027-01"), &history, day("2026-12-10"));
        assert_eq!(future.pace, Pace::OnTrack);
    }

    #[test]
    fn suggestion_is_median_of_last_six_months_rounded_up_to_five_dollars() {
        let activity = BTreeMap::from([
            (m("2026-04"), Money(-99_900)), // outside the 6-month window
            (m("2026-06"), Money(-30_000)),
            (m("2026-07"), Money(-41_000)),
            (m("2026-08"), Money(-41_200)),
            (m("2026-10"), Money(-50_000)),
            (m("2026-11"), Money(-60_000)),
            (m("2026-12"), Money(-99_900)), // the target month itself is not complete
        ]);
        // Window Jun..Nov with data: 300, 410, 412, 500, 600. Median 412 rounds up to 415.
        assert_eq!(suggest(&activity, m("2026-12")), Some(Money(41_500)));
    }

    #[test]
    fn suggestion_with_even_count_averages_the_middle_pair() {
        let activity = BTreeMap::from([
            (m("2026-10"), Money(-10_000)),
            (m("2026-11"), Money(-20_000)),
        ]);
        assert_eq!(suggest(&activity, m("2026-12")), Some(Money(15_000)));
    }

    #[test]
    fn no_suggestion_with_fewer_than_two_months_of_data() {
        assert_eq!(suggest(&BTreeMap::new(), m("2026-12")), None);
        let one = BTreeMap::from([
            (m("2026-11"), Money(-20_000)),
            (m("2026-03"), Money(-1_000)),
        ]);
        assert_eq!(suggest(&one, m("2026-12")), None);
    }
}
