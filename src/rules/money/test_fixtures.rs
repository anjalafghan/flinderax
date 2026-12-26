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
        kind: if locked { Kind::Fd } else { Kind::Bank },
        balance_as_of: None,
        balance_source: None,
        bank_fed: false,
        default_category: None,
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
        card_id: None,
        paused_until: None,
    }
}

pub fn card(id: &str, name: &str, next_bill: i64) -> CardIn {
    CardIn {
        loan_not_due: 0,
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
        evidence: None,
        spent_this_period: Some(0),
        tracked_since: Some(date!(2026 - 10 - 05)),
        statement_date: None,
        emi_held_due: 0,
        emi_from_savings_due: 0,
        payments_held_due: 0,
        held_next: 0,
        bought: Vec::new(),
        planned_paid: 0,
        paid_payments: Vec::new(),
    }
}

/// A need goal in rupees.
pub fn need(id: &str, target: i64, saved: i64, by: Option<Date>, priority: i64) -> GoalIn {
    GoalIn { saved: saved * 100, saved_before: saved * 100, by, ..GoalIn::new(id, id, target * 100, priority, GoalBucket::Needs) }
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
        pay_waiting: None,
        planning: Default::default(),
        today: date!(2026 - 10 - 05),
        accounts: vec![
            acct(HDFC, "HDFC", 4_301_699, false, Role::Spending),
            acct(KOTAK, "Kotak", 6_914_400, false, Role::Reserve),
            acct("fd1", "Emergency Fund", 12_165_900, true, Role::Other),
            acct("fd2", "iPhone saving", 8_738_500, true, Role::Other),
        ],
        incomes: vec![IncomeIn { cutover: None, label: "Salary".into(), amount: 7_549_900, day: 30, account_id: Some(HDFC.into()) }],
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
        answers: vec![],
        before_answers: vec![],
        balance_checks: Vec::new(),
        future_goal_skips: Vec::new(),
        archived_goals: Vec::new(),
        dated: Default::default(),
        tapped: Vec::new(),
        take_backs: Vec::new(),
        emis: Vec::new(),
        week: Default::default(),
        treat: Default::default(),
        groceries: Default::default(),
        rollover: Default::default(),
        money_in: Vec::new(),
        card_payments: Vec::new(),
    }
}

/// The owner's shape: ₹28,460 wants = ₹16,000 Dates + ₹5,064 want goals + ₹1,999 of wants paid as
/// fixed payments + ₹5,397 personal.
pub fn owner_shape() -> PlanInput {
    let mut i = fixture();
    i.partner = PartnerIn { contribution: Default::default(), amount: 600_000 };
    i.settings.spending = Some(2_246_000);
    i.dates = Some(DatesIn { own_paid: 0, carry: 0, budget: 1_600_000, partner_covers: 600_000, spent: 0 });
    // Two want goals of ₹2,532 a month: ₹15,192 by March is six months from October.
    i.goals = vec![want("Want A", 15_192, 0, Some(date!(2027 - 03 - 31))), want("Want B", 15_192, 0, Some(date!(2027 - 03 - 31)))];
    for c in &mut i.commitments {
        if c.label == "Spotify" {
            c.amount = 199_900;
        }
    }
    i
}

/// 10 Dec 2026: the reserve holds ₹20,464 for Emergency (₹20,000, priority 1), Backup (₹6,345,
/// priority 2) and ₹958 put toward Insurance due in January. Two withdrawals nobody has explained
/// yet: ₹2,380 on 8 Dec and ₹31,870 on 9 Dec. The second took ₹6,839 of goal money.
pub fn gold() -> PlanInput {
    let today = date!(2026 - 12 - 10);
    let mut insurance = commitment("Insurance", 11_496, 12, Some(KOTAK), Bucket::Needs);
    insurance.id = "insurance".into();
    insurance.freq = Freq::Yearly;
    insurance.due_month = Some(1);
    // Saving for it starts in January: only the money put toward it is there.
    insurance.start_month = Some(super::calendar::month_index(date!(2027 - 01 - 01)));
    let mut rent = commitment("Rent", 22_000, 3, Some(HDFC), Bucket::Needs);
    rent.id = "rent".into();
    let mut sip = commitment("SIP", 30_000, 7, Some(HDFC), Bucket::Savings);
    sip.id = "sip".into();
    let question = |txn: &str, on: Date, amount: i64, merchant: &str| QuestionIn {
        txn_id: txn.into(),
        account_id: KOTAK.into(),
        merchant: Some(merchant.into()),
        on,
        amount,
        answered: 0, uncovered: 0, myself: 0, myself_gap: 0,
    };
    PlanInput {
        pay_waiting: None,
        planning: Default::default(),
        today,
        accounts: vec![acct(HDFC, "HDFC", 3_500_000, false, Role::Spending), acct(KOTAK, "Kotak", 2_046_400, false, Role::Reserve)],
        incomes: vec![IncomeIn { cutover: None, label: "Salary".into(), amount: 9_500_000, day: 30, account_id: Some(HDFC.into()) }],
        commitments: vec![rent, sip, insurance],
        cards: vec![],
        settings: SettingsIn {
            spending: Some(1_900_000),
            spending_bps: None,
            allocation_day: 2,
            savings_floor: None,
            recovery_months: 3,
            household: Household::default(),
        },
        allocation: AllocationState { moved: 0, skipped: 0, moves: Vec::new() },
        planned_dates: vec![],
        goals: vec![
            GoalIn { id: "emergency".into(), name: "Emergency".into(), ..need("emergency", 100_000, 20_000, None, 1) },
            GoalIn { id: "backup".into(), name: "Backup".into(), saved: 634_500, saved_before: 634_500, ..need("backup", 100_000, 0, None, 2) },
        ],
        bank_rows: vec![],
        answered_bills: vec![],
        partner: PartnerIn::default(),
        dates: None,
        bill_set_asides: vec![BillSetAside { commitment_id: "insurance".into(), due: date!(2027 - 01 - 12), amount: 95_800 }],
        questions: vec![
            question("t-gift", date!(2026 - 12 - 08), 238_000, "Merchant A"),
            question("t-gold", date!(2026 - 12 - 09), 3_187_000, "Merchant B"),
        ],
        answers: vec![],
        before_answers: vec![],
        balance_checks: Vec::new(),
        future_goal_skips: Vec::new(),
        archived_goals: Vec::new(),
        dated: Default::default(),
        tapped: Vec::new(),
        take_backs: Vec::new(),
        emis: Vec::new(),
        week: Default::default(),
        treat: Default::default(),
        groceries: Default::default(),
        rollover: Default::default(),
        money_in: Vec::new(),
        card_payments: Vec::new(),
    }
}
