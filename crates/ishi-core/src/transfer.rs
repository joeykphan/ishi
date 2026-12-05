use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;

use crate::types::{AccountId, Money, TransactionId};

/// The most days apart the two halves of a transfer can be dated.
pub const TRANSFER_WINDOW_DAYS: u64 = 4;

/// What transfer detection reads from a transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransferCandidate {
    /// The transaction.
    pub id: TransactionId,
    /// Its account.
    pub account: AccountId,
    /// The date the bank reports.
    pub date: NaiveDate,
    /// Signed amount, outflow negative.
    pub amount: Money,
}

/// The two halves of a transfer between household accounts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TransferPair {
    /// The half that left an account.
    pub outflow: TransactionId,
    /// The half that arrived in another account.
    pub inflow: TransactionId,
}

/// Pairs transactions that move money between two household accounts: an
/// outflow and an inflow of the same size on different accounts, dated at most
/// [`TRANSFER_WINDOW_DAYS`] apart. Each transaction joins at most one pair.
///
/// When several partners qualify, the closest dates pair first, then the
/// earlier outflow, then the lower ids. The result depends only on the set of
/// candidates, so running it again over the same rows gives the same pairs.
#[must_use]
pub fn pair_transfers(candidates: &[TransferCandidate]) -> Vec<TransferPair> {
    let mut by_size: HashMap<u64, (Vec<&TransferCandidate>, Vec<&TransferCandidate>)> =
        HashMap::new();
    for c in candidates {
        let (outflows, inflows) = by_size.entry(c.amount.0.unsigned_abs()).or_default();
        match c.amount.0.signum() {
            -1 => outflows.push(c),
            1 => inflows.push(c),
            _ => {}
        }
    }
    let mut edges: Vec<(u64, NaiveDate, TransferPair)> = by_size
        .values()
        .flat_map(|(outflows, inflows)| {
            outflows.iter().flat_map(move |o| {
                inflows.iter().filter_map(move |i| {
                    let apart = (i.date - o.date).num_days().unsigned_abs();
                    (o.account != i.account && apart <= TRANSFER_WINDOW_DAYS).then_some((
                        apart,
                        o.date,
                        TransferPair {
                            outflow: o.id,
                            inflow: i.id,
                        },
                    ))
                })
            })
        })
        .collect();
    edges.sort_unstable();
    let mut taken: HashSet<TransactionId> = HashSet::new();
    let mut pairs = Vec::new();
    for (_, _, pair) in edges {
        if !taken.contains(&pair.outflow) && !taken.contains(&pair.inflow) {
            taken.extend([pair.outflow, pair.inflow]);
            pairs.push(pair);
        }
    }
    pairs.sort_unstable();
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHECKING: AccountId = AccountId(1);
    const CARD: AccountId = AccountId(2);
    const SAVINGS: AccountId = AccountId(3);

    fn c(id: i64, account: AccountId, date: &str, cents: i64) -> TransferCandidate {
        TransferCandidate {
            id: TransactionId(id),
            account,
            date: date.parse().unwrap(),
            amount: Money(cents),
        }
    }

    fn pair(outflow: i64, inflow: i64) -> TransferPair {
        TransferPair {
            outflow: TransactionId(outflow),
            inflow: TransactionId(inflow),
        }
    }

    #[test]
    fn card_payment_from_checking_pairs_with_the_card_credit() {
        let rows = [
            c(1, CHECKING, "2026-11-20", -80_000),
            c(2, CARD, "2026-11-21", 80_000),
            c(3, CARD, "2026-11-21", -80_000),
        ];
        assert_eq!(pair_transfers(&rows), [pair(1, 2)]);
    }

    #[test]
    fn halves_pair_up_to_four_days_apart() {
        let four = [
            c(1, CHECKING, "2026-11-20", -5_000),
            c(2, SAVINGS, "2026-11-24", 5_000),
        ];
        assert_eq!(pair_transfers(&four), [pair(1, 2)]);
        let five = [
            c(1, CHECKING, "2026-11-20", -5_000),
            c(2, SAVINGS, "2026-11-25", 5_000),
        ];
        assert_eq!(pair_transfers(&five), []);
        let inflow_first = [
            c(1, CHECKING, "2026-11-24", -5_000),
            c(2, SAVINGS, "2026-11-20", 5_000),
        ];
        assert_eq!(pair_transfers(&inflow_first), [pair(1, 2)]);
    }

    #[test]
    fn same_account_unequal_or_same_sign_rows_do_not_pair() {
        let same_account = [
            c(1, CHECKING, "2026-11-20", -5_000),
            c(2, CHECKING, "2026-11-20", 5_000),
        ];
        assert_eq!(pair_transfers(&same_account), []);
        let unequal = [
            c(1, CHECKING, "2026-11-20", -5_000),
            c(2, CARD, "2026-11-20", 5_001),
        ];
        assert_eq!(pair_transfers(&unequal), []);
        let same_sign = [
            c(1, CHECKING, "2026-11-20", -5_000),
            c(2, CARD, "2026-11-20", -5_000),
            c(3, SAVINGS, "2026-11-20", 0),
            c(4, CARD, "2026-11-20", 0),
        ];
        assert_eq!(pair_transfers(&same_sign), []);
    }

    #[test]
    fn each_row_joins_one_pair_and_the_closest_dates_win() {
        let rows = [
            c(1, CHECKING, "2026-11-01", -10_000),
            c(2, CHECKING, "2026-11-03", -10_000),
            c(3, SAVINGS, "2026-11-03", 10_000),
            c(4, SAVINGS, "2026-11-04", 10_000),
        ];
        // 2 and 3 share a date. 1 then takes 4, three days later.
        assert_eq!(pair_transfers(&rows), [pair(1, 4), pair(2, 3)]);
        let mut reversed = rows;
        reversed.reverse();
        assert_eq!(pair_transfers(&reversed), pair_transfers(&rows));
    }
}
