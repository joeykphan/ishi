use std::collections::BTreeMap;

use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::types::{CategoryId, Money, Month};

/// How many complete months [`suggest`] and pacing look back.
pub const SUGGESTION_LOOKBACK_MONTHS: u32 = 6;

/// Without two months of history, pacing waits this many days before projecting linearly.
const LINEAR_PACING_AFTER_DAY: u32 = 7;

/// A projected overspend below this many cents never flags a category.
const AT_RISK_MIN_OVERSPEND: i64 = 1_000;

/// A projected overspend below this percentage of the budget never flags a category.
const AT_RISK_MIN_PERCENT: i64 = 5;

/// Where an expense category stands against its budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Pace {
    /// Nothing assigned this month and nothing rolled over.
    NoBudget,
    /// Projected spending fits the budget.
    OnTrack,
    /// Projected spending exceeds `rollover + assigned` by this much, and by at
    /// least $10 or 5% of `rollover + assigned`, whichever is larger.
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
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MonthEntry {
    /// User-set amount.
    pub assigned: Money,
    /// Summed transaction amounts by day of month, spending negative. A month
    /// "has data" when this is non-empty.
    pub daily: BTreeMap<u32, Money>,
}

impl MonthEntry {
    /// The month's total activity.
    #[must_use]
    pub fn activity(&self) -> Money {
        self.daily.values().copied().sum()
    }

    fn activity_through(&self, day: u32) -> Money {
        self.daily.range(..=day).map(|(_, m)| *m).sum()
    }

    fn has_data(&self) -> bool {
        !self.daily.is_empty()
    }
}

/// The first month that counts as complete history, given `data_start`, the
/// first day on which every account has data. A month that starts before
/// `data_start` holds only part of the household's spending.
#[must_use]
pub fn first_complete_month(data_start: NaiveDate) -> Month {
    let month = Month::of(data_start);
    if data_start == month.first_day() {
        month
    } else {
        month.next()
    }
}

/// The up to [`SUGGESTION_LOOKBACK_MONTHS`] complete months before `month` that
/// have data. Months before `complete_from` do not count.
fn lookback(
    history: &BTreeMap<Month, MonthEntry>,
    month: Month,
    complete_from: Month,
) -> impl Iterator<Item = &MonthEntry> {
    let start = (0..SUGGESTION_LOOKBACK_MONTHS)
        .fold(month, |m, _| m.prev())
        .max(complete_from);
    history
        .range(start..month.max(start))
        .map(|(_, e)| e)
        .filter(|e| e.has_data())
}

/// The median, with the mean of the middle pair rounded up for an even count.
fn median(mut values: Vec<i64>) -> Option<i64> {
    values.sort_unstable();
    let mid = values.len() / 2;
    match values.len() {
        0 => None,
        n if n % 2 == 1 => values.get(mid).copied(),
        _ => {
            let sum = values[mid - 1] + values[mid];
            Some(-(-sum).div_euclid(2))
        }
    }
}

/// Computes a category's line for `month`.
///
/// `history` holds every month with an assignment or activity. The envelope
/// opens at the first month with a nonzero assignment. From there every month
/// rolls forward in full, so overspending carries forward as a negative rollover.
/// Activity before that month never rolls over. `today` decides how much of
/// `month` has elapsed for pacing, and pacing learns only from months at or
/// after `complete_from` (see [`first_complete_month`]).
#[must_use]
pub fn budget_line(
    category: CategoryId,
    month: Month,
    history: &BTreeMap<Month, MonthEntry>,
    today: NaiveDate,
    complete_from: Month,
) -> BudgetLine {
    let opened = history
        .iter()
        .find(|(_, e)| e.assigned != Money::ZERO)
        .map(|(m, _)| *m);
    let rollover: Money = match opened {
        Some(start) if start < month => history
            .range(start..month)
            .map(|(_, e)| e.assigned + e.activity())
            .sum(),
        Some(_) | None => Money::ZERO,
    };
    let entry = history.get(&month).cloned().unwrap_or_default();
    let (assigned, activity) = (entry.assigned, entry.activity());
    let available = rollover + assigned + activity;
    let pace = if assigned == Money::ZERO && rollover == Money::ZERO {
        Pace::NoBudget
    } else if available < Money::ZERO {
        Pace::Over
    } else {
        pace(
            rollover + assigned,
            activity,
            month,
            today,
            history,
            complete_from,
        )
    };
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

/// Projects the month's spending and compares it with `budget`.
///
/// With two or more months of history, the projection is spending so far plus
/// the median of what past months spent after the same day of month. A rent
/// paid on day 1 therefore projects no further spending. With less history it
/// falls back to a linear projection, and only after day 7. A projected
/// overspend smaller than $10 or 5% of `budget`, whichever is larger, is noise
/// and reports `OnTrack`.
fn pace(
    budget: Money,
    activity: Money,
    month: Month,
    today: NaiveDate,
    history: &BTreeMap<Month, MonthEntry>,
    complete_from: Month,
) -> Pace {
    let current = Month::of(today);
    let elapsed = if month < current {
        month.days()
    } else if month > current {
        return Pace::OnTrack;
    } else {
        today.day()
    };
    let spent = -activity.0;
    let remaining: Vec<i64> = lookback(history, month, complete_from)
        .map(|e| e.activity_through(elapsed).0 - e.activity().0)
        .collect();
    let projected = if remaining.len() >= 2 {
        spent + median(remaining).unwrap_or(0)
    } else if elapsed <= LINEAR_PACING_AFTER_DAY {
        return Pace::OnTrack;
    } else {
        let linear = i128::from(spent) * i128::from(month.days()) / i128::from(elapsed);
        i64::try_from(linear).unwrap_or(i64::MAX)
    };
    let overspend = projected.saturating_sub(budget.0);
    let noticeable = overspend >= AT_RISK_MIN_OVERSPEND
        && i128::from(overspend) * 100 >= i128::from(budget.0) * i128::from(AT_RISK_MIN_PERCENT);
    if noticeable {
        Pace::AtRisk {
            projected_overspend: Money(overspend),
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
/// The suggestion is the median monthly spending over the last
/// [`SUGGESTION_LOOKBACK_MONTHS`] complete months before `month` that have data,
/// rounded up to the next $5. Months before `complete_from` are not complete.
/// Returns `None` when fewer than two of those months have data.
#[must_use]
pub fn suggest(
    history: &BTreeMap<Month, MonthEntry>,
    month: Month,
    complete_from: Month,
) -> Option<Money> {
    let spent: Vec<i64> = lookback(history, month, complete_from)
        .map(|e| (-e.activity().0).max(0))
        .collect();
    if spent.len() < 2 {
        return None;
    }
    let m = median(spent)?;
    Some(Money((m + 499) / 500 * 500))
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

    /// Data that starts long ago, so every month is complete.
    fn every_month() -> Month {
        m("2000-01")
    }

    /// An entry with `assigned` and spending on the given days.
    fn entry(assigned: i64, spending: &[(u32, i64)]) -> MonthEntry {
        let mut daily = BTreeMap::new();
        for &(d, cents) in spending {
            *daily.entry(d).or_insert(Money::ZERO) += Money(cents);
        }
        MonthEntry {
            assigned: Money(assigned),
            daily,
        }
    }

    #[test]
    fn rollover_carries_overspending_forward() {
        let history = BTreeMap::from([
            (m("2026-10"), entry(10_000, &[(3, -8_000)])), // 20.00 left
            (m("2026-11"), entry(10_000, &[(3, -15_000)])), // 30.00 over
            (m("2026-12"), entry(10_000, &[(3, -1_000)])),
        ]);
        let nov = budget_line(
            CAT,
            m("2026-11"),
            &history,
            day("2026-12-15"),
            every_month(),
        );
        assert_eq!(nov.rollover, Money(2_000));
        assert_eq!(nov.available, Money(-3_000));
        assert_eq!(nov.pace, Pace::Over);

        let dec = budget_line(
            CAT,
            m("2026-12"),
            &history,
            day("2026-12-15"),
            every_month(),
        );
        assert_eq!(dec.rollover, Money(-3_000));
        assert_eq!(dec.available, Money(6_000));
    }

    #[test]
    fn months_without_entries_still_carry_forward() {
        let history = BTreeMap::from([(m("2026-08"), entry(5_000, &[]))]);
        let dec = budget_line(
            CAT,
            m("2026-12"),
            &history,
            day("2026-12-01"),
            every_month(),
        );
        assert_eq!(dec.rollover, Money(5_000));
        assert_eq!(dec.available, Money(5_000));
    }

    #[test]
    fn spending_before_the_first_assignment_does_not_roll_over() {
        let history = BTreeMap::from([
            (m("2026-09"), entry(0, &[(1, -240_000)])),
            (m("2026-10"), entry(0, &[(1, -240_000)])),
            (m("2026-11"), entry(240_000, &[(1, -240_000)])),
            (m("2026-12"), entry(240_000, &[(1, -240_000)])),
        ]);
        let dec = budget_line(
            CAT,
            m("2026-12"),
            &history,
            day("2026-12-04"),
            every_month(),
        );
        assert_eq!(dec.rollover, Money::ZERO);
        assert_eq!(dec.available, Money::ZERO);
    }

    #[test]
    fn rent_paid_on_day_one_is_on_track_on_day_four() {
        let rent = |a| entry(a, &[(1, -240_000)]);
        let history = BTreeMap::from([
            (m("2026-09"), rent(240_000)),
            (m("2026-10"), rent(240_000)),
            (m("2026-11"), rent(240_000)),
            (m("2026-12"), rent(240_000)),
        ]);
        let line = budget_line(
            CAT,
            m("2026-12"),
            &history,
            day("2026-12-04"),
            every_month(),
        );
        assert_eq!(line.pace, Pace::OnTrack);
        assert_eq!(line.alert(), None);
    }

    #[test]
    fn groceries_spending_faster_than_history_is_at_risk() {
        // History: $100 on days 5, 12, 19, and 26. After day 10, $300 usually follows.
        let usual = || {
            entry(
                40_000,
                &[(5, -10_000), (12, -10_000), (19, -10_000), (26, -10_000)],
            )
        };
        let history = BTreeMap::from([
            (m("2026-09"), usual()),
            (m("2026-10"), usual()),
            (m("2026-11"), usual()),
            (m("2026-12"), entry(40_000, &[(2, -15_000), (8, -15_000)])),
        ]);
        let line = budget_line(
            CAT,
            m("2026-12"),
            &history,
            day("2026-12-10"),
            every_month(),
        );
        // Rollover is 0, so the budget is $400. $300 so far plus $300 expected projects $600.
        assert_eq!(
            line.pace,
            Pace::AtRisk {
                projected_overspend: Money(20_000)
            }
        );
        assert_eq!(
            line.alert(),
            Some(Alert {
                category: CAT,
                kind: AlertKind::AtRisk {
                    projected_overspend: Money(20_000)
                }
            })
        );
    }

    #[test]
    fn without_history_pacing_is_linear_and_waits_a_week() {
        // $40 spent of $100. By Dec 10 that projects to $124 over 31 days.
        let history = BTreeMap::from([(m("2026-12"), entry(10_000, &[(2, -4_000)]))]);
        let early = budget_line(
            CAT,
            m("2026-12"),
            &history,
            day("2026-12-04"),
            every_month(),
        );
        assert_eq!(early.pace, Pace::OnTrack, "no projection before day 8");
        let line = budget_line(
            CAT,
            m("2026-12"),
            &history,
            day("2026-12-10"),
            every_month(),
        );
        assert_eq!(
            line.pace,
            Pace::AtRisk {
                projected_overspend: Money(2_400)
            }
        );
        let slower = budget_line(
            CAT,
            m("2026-12"),
            &history,
            day("2026-12-20"),
            every_month(),
        );
        assert_eq!(slower.pace, Pace::OnTrack);
    }

    /// Pace on day 15 of a 30-day month with no history, so the projection is
    /// twice the spending so far.
    fn linear_pace(budget: i64, spent_by_day_15: i64) -> Pace {
        let history = BTreeMap::from([(m("2026-11"), entry(budget, &[(2, -spent_by_day_15)]))]);
        budget_line(
            CAT,
            m("2026-11"),
            &history,
            day("2026-11-15"),
            every_month(),
        )
        .pace
    }

    #[test]
    fn at_risk_needs_ten_dollars_over_on_a_small_budget() {
        // 5% of $100 is $5, so $10 is the bar.
        assert_eq!(linear_pace(10_000, 5_499), Pace::OnTrack, "$9.98 over");
        assert_eq!(
            linear_pace(10_000, 5_500),
            Pace::AtRisk {
                projected_overspend: Money(1_000)
            },
            "$10.00 over"
        );
    }

    #[test]
    fn at_risk_needs_five_percent_over_on_a_large_budget() {
        // 5% of $1,000 is $50, so a $49.98 projected overspend is noise.
        assert_eq!(linear_pace(100_000, 52_499), Pace::OnTrack, "$49.98 over");
        assert_eq!(
            linear_pace(100_000, 52_500),
            Pace::AtRisk {
                projected_overspend: Money(5_000)
            },
            "$50.00 over"
        );
    }

    #[test]
    fn pacing_flags_over_when_available_is_negative() {
        let history = BTreeMap::from([(m("2026-12"), entry(10_000, &[(3, -12_500)]))]);
        let line = budget_line(
            CAT,
            m("2026-12"),
            &history,
            day("2026-12-28"),
            every_month(),
        );
        assert_eq!(line.pace, Pace::Over);
        assert_eq!(
            line.alert().map(|a| a.kind),
            Some(AlertKind::Over {
                overspent: Money(2_500)
            })
        );
    }

    #[test]
    fn unbudgeted_categories_have_no_budget_pace_and_no_alert() {
        let empty = budget_line(
            CAT,
            m("2026-12"),
            &BTreeMap::new(),
            day("2026-12-10"),
            every_month(),
        );
        assert_eq!(empty.pace, Pace::NoBudget);
        let spending = BTreeMap::from([(m("2026-12"), entry(0, &[(3, -5_000)]))]);
        let line = budget_line(
            CAT,
            m("2026-12"),
            &spending,
            day("2026-12-10"),
            every_month(),
        );
        assert_eq!((line.pace, line.alert()), (Pace::NoBudget, None));
        let future = BTreeMap::from([(m("2027-01"), entry(10_000, &[(1, -9_000)]))]);
        assert_eq!(
            budget_line(CAT, m("2027-01"), &future, day("2026-12-10"), every_month()).pace,
            Pace::OnTrack
        );
    }

    fn spent(cents: i64) -> MonthEntry {
        entry(0, &[(15, -cents)])
    }

    #[test]
    fn suggestion_is_median_of_last_six_months_rounded_up_to_five_dollars() {
        let history = BTreeMap::from([
            (m("2026-04"), spent(99_900)),     // outside the 6-month window
            (m("2026-05"), entry(5_000, &[])), // assigned but no data
            (m("2026-06"), spent(30_000)),
            (m("2026-07"), spent(41_000)),
            (m("2026-08"), spent(41_200)),
            (m("2026-10"), spent(50_000)),
            (m("2026-11"), spent(60_000)),
            (m("2026-12"), spent(99_900)), // the target month itself is not complete
        ]);
        // Window Jun..Nov with data: 300, 410, 412, 500, 600. Median 412 rounds up to 415.
        assert_eq!(
            suggest(&history, m("2026-12"), every_month()),
            Some(Money(41_500))
        );
    }

    #[test]
    fn suggestion_with_even_count_averages_the_middle_pair() {
        let history =
            BTreeMap::from([(m("2026-10"), spent(10_000)), (m("2026-11"), spent(20_000))]);
        assert_eq!(
            suggest(&history, m("2026-12"), every_month()),
            Some(Money(15_000))
        );
    }

    #[test]
    fn no_suggestion_with_fewer_than_two_months_of_data() {
        assert_eq!(suggest(&BTreeMap::new(), m("2026-12"), every_month()), None);
        let one = BTreeMap::from([(m("2026-11"), spent(20_000)), (m("2026-03"), spent(1_000))]);
        assert_eq!(suggest(&one, m("2026-12"), every_month()), None);
    }

    #[test]
    fn a_month_that_starts_before_the_data_is_not_complete() {
        assert_eq!(first_complete_month(day("2026-09-15")), m("2026-10"));
        assert_eq!(first_complete_month(day("2026-10-01")), m("2026-10"));

        // 90 days of data from Sep 15: September holds only half a month.
        let history = BTreeMap::from([
            (m("2026-09"), spent(10_000)),
            (m("2026-10"), spent(40_000)),
            (m("2026-11"), spent(50_000)),
        ]);
        let complete_from = first_complete_month(day("2026-09-15"));
        // Counting September would give the median of 100, 400, and 500: $400.
        assert_eq!(
            suggest(&history, m("2026-12"), complete_from),
            Some(Money(45_000))
        );
        let only_september =
            BTreeMap::from([(m("2026-09"), spent(10_000)), (m("2026-10"), spent(40_000))]);
        assert_eq!(suggest(&only_september, m("2026-12"), complete_from), None);
    }

    #[test]
    fn pacing_ignores_a_partial_first_month() {
        // September data starts on the 15th, so all of it lands after day 10.
        // October and November spent $100 and $0 after day 10, a median of $50.
        // Counting September's $300 would raise the median to $100 and flag the category.
        let history = BTreeMap::from([
            (m("2026-09"), entry(0, &[(20, -30_000)])),
            (m("2026-10"), entry(0, &[(5, -10_000), (20, -10_000)])),
            (m("2026-11"), entry(0, &[(5, -20_000)])),
            (m("2026-12"), entry(25_000, &[(5, -20_000)])),
        ]);
        let complete_from = first_complete_month(day("2026-09-15"));
        let line = budget_line(
            CAT,
            m("2026-12"),
            &history,
            day("2026-12-10"),
            complete_from,
        );
        assert_eq!(line.pace, Pace::OnTrack);
        let counting_september =
            budget_line(CAT, m("2026-12"), &history, day("2026-12-10"), m("2026-09"));
        assert!(matches!(counting_september.pace, Pace::AtRisk { .. }));
    }

    #[test]
    fn median_rounds_the_middle_pair_up() {
        assert_eq!(median(vec![]), None);
        assert_eq!(median(vec![3, 1, 2]), Some(2));
        assert_eq!(median(vec![1, 2]), Some(2));
        assert_eq!(median(vec![-3, -2]), Some(-2));
    }
}
