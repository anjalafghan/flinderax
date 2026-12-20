//! The golden scenario `busy_mid_period` (old `planner/compute_golden.rs`, new
//! `rules/money/golden.rs`), built in both engines' input types. Test-only: both crates keep theirs
//! behind `cfg(test)`.

use time::macros::date;

pub mod old {
    use joy::planner::{AccountIn, AllocationState, Bucket, CardIn, CommitmentIn, Freq, IncomeIn, PartnerIn, PlanInput, PlannedDateIn, Role, SettingsIn, month_index};
    use time::{Date, macros::date};

    fn acct(id: &str, balance: i64, locked: bool, role: Role, updated: Option<Date>) -> AccountIn {
        AccountIn { id: id.into(), name: id.to_uppercase(), balance, locked, role, updated }
    }

    fn commit(id: &str, rupees: i64, day: u8, account: Option<&str>, bucket: Bucket) -> CommitmentIn {
        CommitmentIn {
            id: id.into(),
            waiting_from: None,
            label: id.into(),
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
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn card(id: &str, due: i64, due_date: Option<Date>, next: i64, next_date: Option<Date>, covered: (i64, i64), spent: Option<i64>, updated: Option<Date>) -> CardIn {
        CardIn {
            card_id: id.into(),
            name: id.to_uppercase(),
            due_now: due * 100,
            due_date,
            next_bill_est: next * 100,
            next_due_date: next_date,
            last_updated: updated,
            pay_from: if id == "visa" { Some("kotak".into()) } else { None },
            due_covered: covered.0 * 100,
            next_covered: covered.1 * 100,
            spent_this_period: spent.map(|s| s * 100),
            tracked_since: Some(date!(2026 - 10 - 08)),
        }
    }

    pub fn busy(today: Date) -> PlanInput {
        let mut yearly = commit("Insurance", 24_000, 12, Some("kotak"), Bucket::Needs);
        yearly.freq = Freq::Yearly;
        yearly.due_month = Some(10);
        let mut perfume = commit("Perfume", 4_000, 18, Some("hdfc"), Bucket::Wants);
        perfume.freq = Freq::Every { months: 4, first: month_index(date!(2026 - 10 - 01)) };
        let mut stopped = commit("Old gym", 1_500, 9, None, Bucket::Wants);
        stopped.active = false;
        let mut ranged = commit("Course", 3_000, 22, Some("hdfc"), Bucket::Needs);
        ranged.start_month = Some(month_index(date!(2026 - 11 - 01)));
        ranged.end_month = Some(month_index(date!(2027 - 02 - 01)));
        PlanInput {
            bill_set_asides: Vec::new(),
            spread: Vec::new(),
            today,
            accounts: vec![
                acct("hdfc", 4_301_699, false, Role::Spending, Some(today)),
                acct("kotak", 9_500_000, false, Role::Reserve, Some(date!(2026 - 09 - 20))),
                acct("fd", 50_000_000, true, Role::Other, None),
                acct("rd", 12_000_000, true, Role::Other, None),
            ],
            incomes: vec![
                IncomeIn { label: "Salary".into(), amount: 9_500_000, day: 30, account_id: None },
                IncomeIn { label: "Salary".into(), amount: 4_000_000, day: 5, account_id: None },
            ],
            commitments: vec![
                commit("Rent", 22_000, 3, Some("kotak"), Bucket::Needs),
                commit("Maid", 3_000, 25, None, Bucket::Needs),
                commit("SIP", 30_000, 7, Some("hdfc"), Bucket::Savings),
                commit("Spotify", 119, 14, Some("hdfc"), Bucket::Wants),
                commit("Donation", 1_000, 28, Some("hdfc"), Bucket::Needs),
                yearly,
                perfume,
                stopped,
                ranged,
            ],
            cards: vec![
                card("visa", 18_000, Some(date!(2026 - 10 - 13)), 23_067, Some(date!(2026 - 11 - 13)), (6_000, 0), Some(9_000), Some(date!(2026 - 10 - 01))),
                card("upi", 0, None, 4_975, Some(date!(2026 - 10 - 28)), (0, 4_975), Some(2_500), Some(today)),
            ],
            settings: SettingsIn {
                spending: None,
                spending_bps: None,
                allocation_day: 2,
                savings_floor: Some(8_000_000),
                recovery_months: 3,
                household: Default::default(),
            },
            allocation: AllocationState { moved: 3_000_000, skipped: 0 },
            goals: vec![],
            planned_dates: vec![
                PlannedDateIn { date: date!(2026 - 10 - 18), label: "Dinner".into(), amount: 450_000 },
                PlannedDateIn { date: date!(2026 - 10 - 19), label: "Covered trip".into(), amount: 0 },
                PlannedDateIn { date: date!(2026 - 12 - 25), label: "Far away".into(), amount: 900_000 },
            ],
            bank_spent: 0,
            partner: PartnerIn::default(),
            paid_commitments: Vec::new(),
            dates: None,
        }
    }
}

pub mod new {
    use joy_next::rules::money::calendar::{Freq, month_index};
    use joy_next::rules::money::input::{AccountIn, AllocationState, Bucket, CardIn, CommitmentIn, IncomeIn, PartnerIn, PlanInput, Kind, PlannedDateIn, Role, SettingsIn};
    use time::{Date, macros::date};

    fn acct(id: &str, balance: i64, locked: bool, role: Role, updated: Option<Date>) -> AccountIn {
        AccountIn {
            id: id.into(),
            name: id.to_uppercase(),
            balance,
            locked,
            role,
            dates_purpose: false,
            kind: match id {
                "fd" => Kind::Fd,
                "rd" => Kind::Rd,
                _ => Kind::Bank,
            },
            balance_as_of: updated.map(|d| format!("{d}T04:30:00Z")),
            balance_source: None,
            default_category: None,
        }
    }

    fn commit(id: &str, rupees: i64, day: u8, account: Option<&str>, bucket: Bucket) -> CommitmentIn {
        CommitmentIn {
            id: id.into(),
            waiting_from: None,
            label: id.into(),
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

    #[allow(clippy::too_many_arguments)]
    fn card(id: &str, due: i64, due_date: Option<Date>, next: i64, next_date: Option<Date>, covered: (i64, i64), spent: Option<i64>, updated: Option<Date>) -> CardIn {
        CardIn {
            card_id: id.into(),
            name: id.to_uppercase(),
            due_now: due * 100,
            due_date,
            next_bill_est: next * 100,
            next_due_date: next_date,
            last_updated: updated,
            pay_from: if id == "visa" { Some("kotak".into()) } else { None },
            due_covered: covered.0 * 100,
            next_covered: covered.1 * 100,
            evidence: None,
            spent_this_period: spent.map(|s| s * 100),
            tracked_since: Some(date!(2026 - 10 - 08)),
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

    pub fn busy(today: Date) -> PlanInput {
        let mut yearly = commit("Insurance", 24_000, 12, Some("kotak"), Bucket::Needs);
        yearly.freq = Freq::Yearly;
        yearly.due_month = Some(10);
        let mut perfume = commit("Perfume", 4_000, 18, Some("hdfc"), Bucket::Wants);
        perfume.freq = Freq::Every { months: 4, first: month_index(date!(2026 - 10 - 01)) };
        let mut stopped = commit("Old gym", 1_500, 9, None, Bucket::Wants);
        stopped.active = false;
        let mut ranged = commit("Course", 3_000, 22, Some("hdfc"), Bucket::Needs);
        ranged.start_month = Some(month_index(date!(2026 - 11 - 01)));
        ranged.end_month = Some(month_index(date!(2027 - 02 - 01)));
        PlanInput {
            bill_set_asides: Vec::new(),
            today,
            accounts: vec![
                acct("hdfc", 4_301_699, false, Role::Spending, Some(today)),
                acct("kotak", 9_500_000, false, Role::Reserve, Some(date!(2026 - 09 - 20))),
                acct("fd", 50_000_000, true, Role::Other, None),
                acct("rd", 12_000_000, true, Role::Other, None),
            ],
            incomes: vec![
                IncomeIn { cutover: None, label: "Salary".into(), amount: 9_500_000, day: 30, account_id: None },
                IncomeIn { cutover: None, label: "Salary".into(), amount: 4_000_000, day: 5, account_id: None },
            ],
            commitments: vec![
                commit("Rent", 22_000, 3, Some("kotak"), Bucket::Needs),
                commit("Maid", 3_000, 25, None, Bucket::Needs),
                commit("SIP", 30_000, 7, Some("hdfc"), Bucket::Savings),
                commit("Spotify", 119, 14, Some("hdfc"), Bucket::Wants),
                commit("Donation", 1_000, 28, Some("hdfc"), Bucket::Needs),
                yearly,
                perfume,
                stopped,
                ranged,
            ],
            cards: vec![
                card("visa", 18_000, Some(date!(2026 - 10 - 13)), 23_067, Some(date!(2026 - 11 - 13)), (6_000, 0), Some(9_000), Some(date!(2026 - 10 - 01))),
                card("upi", 0, None, 4_975, Some(date!(2026 - 10 - 28)), (0, 4_975), Some(2_500), Some(today)),
            ],
            settings: SettingsIn {
                spending: None,
                spending_bps: None,
                allocation_day: 2,
                savings_floor: Some(8_000_000),
                recovery_months: 3,
                household: Default::default(),
            },
            allocation: AllocationState { moved: 3_000_000, skipped: 0, moves: Vec::new() },
            goals: vec![],
            planned_dates: vec![
                PlannedDateIn { date: date!(2026 - 10 - 18), label: "Dinner".into(), amount: 450_000 },
                PlannedDateIn { date: date!(2026 - 10 - 19), label: "Covered trip".into(), amount: 0 },
                PlannedDateIn { date: date!(2026 - 12 - 25), label: "Far away".into(), amount: 900_000 },
            ],
            bank_rows: Vec::new(),
            answered_bills: Vec::new(),
            partner: PartnerIn::default(),
            dates: None,
            questions: Vec::new(),
            answers: Vec::new(),
            before_answers: Vec::new(),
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
        }
    }
}

/// The scenario's day.
pub const OCT5: time::Date = date!(2026 - 10 - 05);
