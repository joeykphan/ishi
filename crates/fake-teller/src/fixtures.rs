//! Deterministic fixtures. Every transaction is keyed by its absolute date, so the
//! same calendar day always yields the same ids and amounts while the window moves
//! with today.

use chrono::{Datelike, Days, NaiveDate};

use crate::model::{Account, AccountKind, Transaction, TxState};

/// Access token for the first spouse's enrollment.
pub const ALEX_TOKEN: &str = "token_alex";
/// Access token for the second spouse's enrollment.
pub const SAM_TOKEN: &str = "token_sam";
/// Teller enrollment id behind [`ALEX_TOKEN`].
pub const ALEX_ENROLLMENT: &str = "enr_alex";
/// Teller enrollment id behind [`SAM_TOKEN`].
pub const SAM_ENROLLMENT: &str = "enr_sam";
/// Alex's checking account.
pub const ALEX_CHECKING: &str = "acc_alex_checking";
/// Alex's credit card.
pub const ALEX_CARD: &str = "acc_alex_card";
/// Sam's checking account.
pub const SAM_CHECKING: &str = "acc_sam_checking";
/// Sam's credit card.
pub const SAM_CARD: &str = "acc_sam_card";

/// How many days of history the fixtures cover, ending today.
pub const HISTORY_DAYS: u64 = 90;

pub(crate) struct EnrollmentFixture {
    pub token: &'static str,
    pub accounts: Vec<Account>,
}

fn account(
    id: &'static str,
    enrollment: &'static str,
    institution: (&'static str, &'static str),
    kind: AccountKind,
    name: &'static str,
    last_four: &'static str,
    ledger_cents: i64,
) -> Account {
    Account {
        id: id.to_owned(),
        enrollment_id: enrollment.to_owned(),
        institution_id: institution.0.to_owned(),
        institution_name: institution.1.to_owned(),
        kind,
        name: name.to_owned(),
        last_four: last_four.to_owned(),
        ledger_cents,
    }
}

pub(crate) fn enrollments() -> Vec<EnrollmentFixture> {
    let maple = ("maple_cu", "Maple Credit Union");
    let harbor = ("harbor_bank", "Harbor Bank");
    vec![
        EnrollmentFixture {
            token: ALEX_TOKEN,
            accounts: vec![
                account(
                    ALEX_CHECKING,
                    ALEX_ENROLLMENT,
                    maple,
                    AccountKind::Checking,
                    "Everyday Checking",
                    "1234",
                    421_055,
                ),
                account(
                    ALEX_CARD,
                    ALEX_ENROLLMENT,
                    maple,
                    AccountKind::CreditCard,
                    "Cash Rewards Visa",
                    "9876",
                    134_218,
                ),
            ],
        },
        EnrollmentFixture {
            token: SAM_TOKEN,
            accounts: vec![
                account(
                    SAM_CHECKING,
                    SAM_ENROLLMENT,
                    harbor,
                    AccountKind::Checking,
                    "Sam Checking",
                    "5678",
                    388_010,
                ),
                account(
                    SAM_CARD,
                    SAM_ENROLLMENT,
                    harbor,
                    AccountKind::CreditCard,
                    "Travel Card",
                    "4321",
                    89_244,
                ),
            ],
        },
    ]
}

/// When a pattern fires.
#[derive(Clone, Copy)]
enum Cadence {
    /// Every `n` days, offset by `k`, counted from the Unix epoch.
    Every(u32, u32),
    /// On this day of each month.
    Monthly(u32),
}

/// One recurring merchant. `cents` is (min, max) in household sign: outflow negative.
struct Pattern {
    account: &'static str,
    counterparty: Option<&'static str>,
    description: &'static str,
    category: &'static str,
    kind: &'static str,
    cadence: Cadence,
    cents: (i64, i64),
}

const PATTERNS: &[Pattern] = &[
    // Alex checking
    Pattern {
        account: ALEX_CHECKING,
        counterparty: Some("Acme Corp"),
        description: "ACME CORP PAYROLL PPD",
        category: "income",
        kind: "ach",
        cadence: Cadence::Every(14, 3),
        cents: (325_000, 325_000),
    },
    Pattern {
        account: ALEX_CHECKING,
        counterparty: Some("Parkside Apartments"),
        description: "PARKSIDE APTS RENT WEB PMT",
        category: "home",
        kind: "ach",
        cadence: Cadence::Monthly(1),
        cents: (-240_000, -240_000),
    },
    Pattern {
        account: ALEX_CHECKING,
        counterparty: Some("PG&E"),
        description: "PGANDE WEB ONLINE",
        category: "utilities",
        kind: "ach",
        cadence: Cadence::Monthly(15),
        cents: (-14_000, -8_500),
    },
    Pattern {
        account: ALEX_CHECKING,
        counterparty: None,
        description: "PAYMENT TO CASH REWARDS VISA",
        category: "loan",
        kind: "transfer",
        cadence: Cadence::Monthly(20),
        cents: (-80_000, -80_000),
    },
    // Alex card
    Pattern {
        account: ALEX_CARD,
        counterparty: None,
        description: "PAYMENT THANK YOU",
        category: "loan",
        kind: "transfer",
        cadence: Cadence::Monthly(20),
        cents: (80_000, 80_000),
    },
    Pattern {
        account: ALEX_CARD,
        counterparty: Some("Safeway"),
        description: "SAFEWAY #1711 OAKLAND CA",
        category: "groceries",
        kind: "card_payment",
        cadence: Cadence::Every(5, 1),
        cents: (-12_000, -4_500),
    },
    Pattern {
        account: ALEX_CARD,
        counterparty: Some("Starbucks"),
        description: "STARBUCKS STORE 05521",
        category: "dining",
        kind: "card_payment",
        cadence: Cadence::Every(3, 0),
        cents: (-800, -450),
    },
    Pattern {
        account: ALEX_CARD,
        counterparty: Some("Shell"),
        description: "SHELL OIL 57444 OAKLAND",
        category: "fuel",
        kind: "card_payment",
        cadence: Cadence::Every(9, 4),
        cents: (-6_500, -4_000),
    },
    Pattern {
        account: ALEX_CARD,
        counterparty: Some("Netflix"),
        description: "NETFLIX.COM",
        category: "entertainment",
        kind: "card_payment",
        cadence: Cadence::Monthly(8),
        cents: (-1_549, -1_549),
    },
    Pattern {
        account: ALEX_CARD,
        counterparty: Some("Amazon"),
        description: "AMZN MKTP US*2K4L19",
        category: "shopping",
        kind: "card_payment",
        cadence: Cadence::Every(11, 6),
        cents: (-9_000, -1_500),
    },
    // Sam checking
    Pattern {
        account: SAM_CHECKING,
        counterparty: Some("Globex"),
        description: "GLOBEX INC DIR DEP",
        category: "income",
        kind: "ach",
        cadence: Cadence::Every(14, 10),
        cents: (290_000, 290_000),
    },
    Pattern {
        account: SAM_CHECKING,
        counterparty: Some("Comcast"),
        description: "COMCAST CABLE COMM",
        category: "utilities",
        kind: "ach",
        cadence: Cadence::Monthly(12),
        cents: (-7_999, -7_999),
    },
    Pattern {
        account: SAM_CHECKING,
        counterparty: None,
        description: "PAYMENT TO TRAVEL CARD",
        category: "loan",
        kind: "transfer",
        cadence: Cadence::Monthly(22),
        cents: (-60_000, -60_000),
    },
    // Sam card
    Pattern {
        account: SAM_CARD,
        counterparty: None,
        description: "PAYMENT RECEIVED",
        category: "loan",
        kind: "transfer",
        cadence: Cadence::Monthly(22),
        cents: (60_000, 60_000),
    },
    Pattern {
        account: SAM_CARD,
        counterparty: Some("Trader Joe's"),
        description: "TRADER JOE S #552",
        category: "groceries",
        kind: "card_payment",
        cadence: Cadence::Every(6, 2),
        cents: (-9_500, -3_500),
    },
    Pattern {
        account: SAM_CARD,
        counterparty: Some("Chipotle"),
        description: "CHIPOTLE 0423",
        category: "dining",
        kind: "card_payment",
        cadence: Cadence::Every(4, 1),
        cents: (-1_800, -1_100),
    },
    Pattern {
        account: SAM_CARD,
        counterparty: Some("Uber"),
        description: "UBER *TRIP HELP.UBER.COM",
        category: "transportation",
        kind: "card_payment",
        cadence: Cadence::Every(7, 5),
        cents: (-3_500, -1_200),
    },
    Pattern {
        account: SAM_CARD,
        counterparty: Some("Spotify"),
        description: "SPOTIFY USA",
        category: "software",
        kind: "card_payment",
        cadence: Cadence::Monthly(3),
        cents: (-1_199, -1_199),
    },
    Pattern {
        account: SAM_CARD,
        counterparty: Some("Target"),
        description: "TARGET 00019 EMERYVILLE",
        category: "shopping",
        kind: "card_payment",
        cadence: Cadence::Every(13, 7),
        cents: (-11_000, -2_000),
    },
    Pattern {
        account: SAM_CARD,
        counterparty: Some("Fitness SF"),
        description: "FITNESS SF MEMBERSHIP",
        category: "sport",
        kind: "card_payment",
        cadence: Cadence::Monthly(5),
        cents: (-4_900, -4_900),
    },
    // Added after the list above, so earlier fixture ids keep their index.
    Pattern {
        account: ALEX_CHECKING,
        counterparty: None,
        description: "ONLINE TRANSFER TO HARBOR BANK XXXX5678",
        category: "general",
        kind: "transfer",
        cadence: Cadence::Monthly(25),
        cents: (-50_000, -50_000),
    },
    Pattern {
        account: SAM_CHECKING,
        counterparty: None,
        description: "TRANSFER FROM MAPLE CREDIT UNION",
        category: "general",
        kind: "transfer",
        cadence: Cadence::Monthly(26),
        cents: (50_000, 50_000),
    },
    Pattern {
        account: ALEX_CHECKING,
        counterparty: Some("Venmo"),
        description: "VENMO *JORDAN LEE",
        category: "general",
        kind: "ach",
        cadence: Cadence::Every(15, 4),
        cents: (-6_000, -1_500),
    },
    Pattern {
        account: SAM_CHECKING,
        counterparty: None,
        description: "CHECK PAID",
        category: "general",
        kind: "check",
        cadence: Cadence::Monthly(9),
        cents: (-15_000, -15_000),
    },
];

fn splitmix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

fn epoch_day(date: NaiveDate) -> u64 {
    u64::try_from(date.num_days_from_ce()).unwrap_or(0)
}

/// Transactions for the `HISTORY_DAYS` days ending `today`, in household sign.
/// The last two days are pending on credit cards, as card authorizations are.
pub(crate) fn transactions(today: NaiveDate, accounts: &[Account]) -> Vec<Transaction> {
    let mut out = Vec::new();
    for back in 0..HISTORY_DAYS {
        let Some(date) = today.checked_sub_days(Days::new(back)) else {
            continue;
        };
        let day = epoch_day(date);
        for (index, p) in PATTERNS.iter().enumerate() {
            let fires = match p.cadence {
                Cadence::Every(n, k) => day % u64::from(n) == u64::from(k),
                Cadence::Monthly(d) => date.day() == d,
            };
            if !fires {
                continue;
            }
            let (lo, hi) = p.cents;
            let span = u64::try_from(hi - lo).unwrap_or(0);
            let jitter = i64::try_from(splitmix(day * 64 + index as u64) % (span + 1)).unwrap_or(0);
            let is_card = accounts
                .iter()
                .any(|a| a.id == p.account && a.kind == AccountKind::CreditCard);
            let state = if is_card && back < 2 {
                TxState::Pending
            } else {
                TxState::Posted
            };
            out.push(Transaction {
                id: format!(
                    "txn_{}_{}_{index:02}",
                    p.account.trim_start_matches("acc_"),
                    date.format("%Y%m%d")
                ),
                account_id: p.account.to_owned(),
                cents: lo + jitter,
                date,
                description: p.description.to_owned(),
                state,
                kind: p.kind.to_owned(),
                category: Some(p.category.to_owned()),
                counterparty: p.counterparty.map(str::to_owned),
            });
        }
    }
    out
}
