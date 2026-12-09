//! Shared test inputs for the money rules (tests only). `fixture()` is the old planner's
//! 5 Oct 2026 household (old `planner/tests.rs`), on the new input.

use time::Date;
use time::macros::date;

use super::calendar::Freq;
use super::input::*;

pub const HDFC: &str = "hdfc";
pub const KOTAK: &str = "kotak";

pub fn acct(id: &str, name: &str, paise: i64, locked: bool, role: Role) -> AccountIn {
    AccountIn {
        id: id.into(),
        name: name.into(),
        balance: paise,
        locked,
        role,
        dates_purpose: false,
        kind: if locked { "fd".into() } else { "bank".into() },
        balance_as_of: None,
    }
}

pub fn commitment(label: &str, rupees: i64, day: u8, account: Option<&str>, bucket: Bucket) -> CommitmentIn {
    CommitmentIn {
        id: String::new(),
        waiting_from: None,
        label: label.into(),
        amount: rupees * 100,
        day,
        account_id: account.map(str::to_string),
        active: true,
        bucket,
        freq: Freq::Monthly,
        due_month: None,
        to_account_id: None,
        start_month: None,
        end_month: None,
        category: "other".into(),
        spread: false,
    }
}

pub fn card(id: &str, name: &str, next_bill: i64) -> CardIn {
    CardIn {
        card_id: id.into(),
        name: name.into(),
        due_now: 0,
        due_date: Some(date!(2026 - 10 - 13)),
        next_bill_est: next_bill,
        next_due_date: Some(date!(2026 - 11 - 13)),
        last_updated: Some(date!(2026 - 10 - 05)),
        pay_from: Some(KOTAK.into()),
        due_covered: 0,
        next_covered: 0,
        spent_this_period: Some(0),
        tracked_since: Some(date!(2026 - 10 - 05)),
    }
}

/// A need goal in rupees.
pub fn need(id: &str, target: i64, saved: i64, by: Option<Date>, priority: i64) -> GoalIn {
    GoalIn {
        id: id.into(),
        name: id.into(),
        target: target * 100,
        saved: saved * 100,
        saved_before: saved * 100,
        by,
        priority,
        bucket: GoalBucket::Needs,
        to_buy: true,
        skipped: false,
        keep: false,
        account_id: None,
        draws: Vec::new(),
    }
}

/// A want goal in rupees.
pub fn want(id: &str, target: i64, saved: i64, by: Option<Date>) -> GoalIn {
    GoalIn { bucket: GoalBucket::Wants, ..need(id, target, saved, by, 1) }
}

/// 5 Oct 2026, the old planner's household. HDFC (spending) and Kotak (reserve); two locked FDs;
/// salary ₹75,499 on the 30th. Needs: house 4,000, office 2,000, donation 1,000 (paid from Kotak);
/// SIP 30,000 and Spotify 119 from HDFC. Spending allowance ₹18,875.
pub fn fixture() -> PlanInput {
    PlanInput {
        today: date!(2026 - 10 - 05),
        accounts: vec![
            acct(HDFC, "HDFC", 4_301_699, false, Role::Spending),
            acct(KOTAK, "Kotak", 6_914_400, false, Role::Reserve),
            acct("fd1", "Emergency Fund", 12_165_900, true, Role::Other),
            acct("fd2", "iPhone saving", 8_738_500, true, Role::Other),
        ],
        incomes: vec![IncomeIn { label: "Salary".into(), amount: 7_549_900, day: 30, account_id: Some(HDFC.into()) }],
        commitments: vec![
            commitment("House", 4_000, 1, Some(KOTAK), Bucket::Needs),
            commitment("Office travel", 2_000, 20, Some(KOTAK), Bucket::Needs),
            commitment("Donation", 1_000, 31, Some(KOTAK), Bucket::Needs),
            commitment("Spotify", 119, 1, Some(HDFC), Bucket::Wants),
            commitment("SIP", 30_000, 10, Some(HDFC), Bucket::Savings),
        ],
        cards: vec![card("c1", "Main HDFC", 2_306_700), card("c2", "HDFC UPI", 497_500)],
        settings: SettingsIn {
            spending: Some(1_887_500),
            spending_bps: None,
            allocation_day: 10,
            savings_floor: Some(4_110_200),
            recovery_months: 3,
            household: Household::default(),
        },
        allocation: AllocationState::default(),
        planned_dates: vec![],
        goals: vec![],
        bank_rows: vec![],
        answered_bills: vec![],
        partner: PartnerIn::default(),
        dates: None,
        bill_set_asides: vec![],
        questions: vec![],
    }
}
