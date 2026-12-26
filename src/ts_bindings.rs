//! TypeScript types generated from the Rust API structs, so the web can't drift from them. The test
//! writes `web/src/services/generated.ts` with `UPDATE_GOLDEN=1` and fails when the file is stale.
//! Add a struct by deriving `ts_rs::TS` on it and listing it below. Amounts are paise, well under
//! 2^53, so `i64` is `number`; a `time::Date` is a `"YYYY-MM-DD"` string (`#[ts(type = "string")]`).

use ts_rs::{Config, Dependency, TS};

use crate::rules::money::{
    actions::{Action, DateTransfer, FixedTopUp, LedgerAction, LedgerPart},
    afford::{AffordAnswer, AffordAsk, AffordStep, EmiOut, NewEnvelope, Pay, StepKind, Verdict, When},
    bills::{BillKind, Upcoming},
    budget::{Budget, SplitLine},
    card_emis::BillSplit,
    card_spend::CardEvidence,
    cash::{CardOut, FixedOut, HeldKind, HeldPart, InHand},
    earmarks::{AccountEarmarks, BankCheck, Earmark, EarmarkKind, Gap, GapCause, QuestionOut},
    envelopes::{Blocked, EnvelopeOut, EnvelopeStatus, MonthChoice, TakeBackOut, WantsOut},
    funding::{AccountFunding, FundingLine, FundingOut, FundingTier, GoalForecast, GoalFunding, GoalOutlook},
    funding_ahead::{GapImpact, GapRecovery, GapReduce},
    goals::{GoalPlan, GoalStatus},
    how::{Figure, How, Term},
    input::{GoalBucket, Role, TakeBackReason},
    order::{DatesPot, Step},
    period::{NextIncome, NextPeriod, PeriodOut, Planned, PlannedItem, Recovery, Status},
    pots::{AlsoPaid, FixedBox, GoalsBox, NeedsItem, NeedsOut, PotOut, Pots, RefillMonth, SavingsOut, SegmentsOut},
    spare::{SparePlan, SpareStep},
    spending::{DatesSpending, Spending, SpreadPaid},
    standing::{Standing, StandingKind, StandingPart},
    CashOut, Plan,
};

const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/web/src/services/generated.ts");

macro_rules! types {
    ($($t:ty),* $(,)?) => {
        /// Each listed type: its declaration and the types it names.
        fn listed(cfg: &Config) -> Vec<(String, String, Vec<Dependency>)> {
            vec![$((<$t>::name(cfg), <$t>::decl(cfg), <$t>::dependencies(cfg))),*]
        }
    };
}

types!(
    crate::rules::money::daily::DailyCheck,
    crate::rules::money::daily::ReserveOffer,
    crate::rules::money::planning::Profile,
    crate::rules::money::planning::Policy,
    crate::rules::money::planning::Flows,
    crate::rules::money::planning::Wealth,
    crate::rules::money::planning::Runway,
    crate::rules::money::planning::Scenario,
    crate::rules::money::planning::Retirement,
    crate::rules::money::planning::Protection,
    crate::rules::money::planning::ReviewStep,
    crate::rules::money::planning::Review,
    crate::http::money::planning::PlanningOut,
    // The categories (`rules::categories`), with the lists below
    crate::rules::categories::Category,
    crate::rules::categories::Group,
    // Today (`/api/today`)
    crate::rules::today::TodayOut,
    crate::rules::today::Alert,
    crate::rules::today::AlertKind,
    crate::rules::today::WeekBrief,
    // The same thing entered twice (`/api/money/duplicates`)
    crate::rules::money::duplicates::RecordKind,
    crate::http::money::duplicates::DuplicateSide,
    crate::http::money::duplicates::DuplicatePair,
    crate::http::money::duplicates::DuplicateChoice,
    crate::http::money::duplicates::DuplicateAnswer,
    // Month review (`/api/review/month`)
    crate::rules::review::ReviewBefore,
    crate::rules::review::MonthReview,
    crate::rules::review::GoalStep,
    crate::rules::review::CategoryAmount,
    // The Date Jar
    crate::jar::api::BudgetView,
    crate::jar::api::Rollover,
    crate::jar::api::PastMonth,
    // "Was this one date?" (`/api/dates/groups*`)
    crate::jar::api::groups::GroupsOut,
    crate::jar::api::groups::DateGroup,
    crate::jar::db::date_groups::GroupTxn,
    crate::jar::db::date_groups::GroupDate,
    crate::jar::api::groups::ConfirmGroup,
    crate::jar::api::groups::ConfirmOut,
    crate::jar::api::groups::SkipGroup,
    crate::jar::api::groups::SkipOut,
    // Scoped API tokens (`/api/tokens`, `/api/token-info`)
    crate::http::tokens::CreateToken,
    crate::http::tokens::TokenView,
    crate::http::tokens::CreatedToken,
    crate::http::tokens::AuditView,
    crate::http::tokens::TokenInfo,
    // Money: a statement import (money-first cutover)
    crate::http::ingest::StatementResult,
    crate::http::ingest::BalanceKept,
    crate::http::ingest::BalanceUpdated,
    // Money: the month's transactions (`/api/ingest/transactions*`)
    crate::db::ledger::TxnRow,
    crate::http::ingest::UpdateTxn,
    crate::http::ingest::FileTxns,
    crate::http::ingest::UpdateResult,
    crate::http::ingest::CategorizePayee,
    crate::http::ingest::Categorized,
    crate::rules::payees::PayeeList,
    crate::rules::payees::PayeeRow,
    crate::db::merchant_rules::RememberedPayee,
    crate::http::ingest::payees::SetPayeeRule,
    crate::rules::spending_breakdown::Before,
    crate::rules::spending_breakdown::SpendingBreakdown,
    crate::rules::spending_breakdown::CategorySpend,
    crate::rules::spending_breakdown::GroupSpend,
    crate::rules::spending_breakdown::PayeeSpend,
    crate::rules::spending_breakdown::MonthFlow,
    crate::http::ingest::CreateTxn,
    crate::http::ingest::Created,
    crate::http::ingest::TxnId,
    crate::http::ingest::ParsePayload,
    crate::http::ingest::IngestResult,
    crate::http::ingest::Inbox,
    crate::http::ingest::InboxItem,
    crate::http::ingest::BankCount,
    // The bank-texts key (`/api/ingest/key/*`, shown on Me)
    crate::http::ingest::KeyStatus,
    crate::http::ingest::NewKey,
    // Money: the plan and everything in it
    Plan,
    PeriodOut,
    NextIncome,
    Figure,
    How,
    Term,
    Status,
    Budget,
    SplitLine,
    GoalPlan,
    GoalStatus,
    GoalBucket,
    TakeBackReason,
    WantsOut,
    EnvelopeOut,
    MonthChoice,
    Blocked,
    EnvelopeStatus,
    TakeBackOut,
    crate::rules::money::wants::WantAction,
    crate::rules::money::wants::PaidFrom,
    crate::rules::money::wants::TakeBackPreview,
    crate::http::money::wants::WantsDone,
    crate::http::money::wants::AffordBody,
    crate::http::money::wants::AffordApply,
    AffordAsk,
    When,
    Pay,
    AffordAnswer,
    Verdict,
    AffordStep,
    StepKind,
    NewEnvelope,
    EmiOut,
    Spending,
    SpreadPaid,
    DatesSpending,
    CashOut,
    InHand,
    HeldPart,
    HeldKind,
    FixedOut,
    AccountEarmarks,
    Earmark,
    EarmarkKind,
    Gap,
    GapCause,
    BankCheck,
    Role,
    CardEvidence,
    CardOut,
    BillSplit,
    QuestionOut,
    DatesPot,
    Step,
    Upcoming,
    BillKind,
    Action,
    DateTransfer,
    FixedTopUp,
    LedgerAction,
    LedgerPart,
    Recovery,
    NextPeriod,
    Planned,
    PlannedItem,
    SparePlan,
    SpareStep,
    Pots,
    PotOut,
    NeedsOut,
    NeedsItem,
    AlsoPaid,
    SavingsOut,
    RefillMonth,
    SegmentsOut,
    GoalsBox,
    FixedBox,
    FundingOut,
    Standing,
    StandingKind,
    StandingPart,
    AccountFunding,
    FundingLine,
    FundingTier,
    GoalFunding,
    GoalForecast,
    GoalOutlook,
    GapRecovery,
    GapImpact,
    GapReduce,
    // `GET /api/accounts`
    crate::http::accounts::AccountOut,
    // `GET /api/money/questions` and its answers
    crate::http::money::questions::QuestionView,
    // "What was it?" ready to show (`rules::money::picker`)
    crate::rules::money::picker::PickerPot,
    crate::rules::money::picker::PickFinish,
    crate::rules::money::picker::AnswerWrite,
    crate::rules::money::picker::FileWrite,
    crate::rules::money::picker::EnvelopeWrite,
    crate::rules::money::picker::GoalWrite,
    crate::rules::money::picker::PickWrite,
    crate::rules::money::picker::PickOption,
    crate::rules::money::picker::PotChoice,
    crate::rules::money::picker::SplitPart,
    crate::rules::money::picker::SaidPart,
    crate::rules::money::questions::AnswerKind,
    crate::rules::money::questions::AnswerPart,
    crate::http::money::questions::AnswerPartIn,
    crate::rules::money::questions::SplitTally,
    crate::rules::money::questions::DrawOut,
    crate::rules::money::questions::BeforeAnswerOut,
    // Money in (S7-T13): the plan's `money_in` and its answer
    crate::rules::money::money_in::MoneyInOut,
    crate::rules::money::money_in::MoneyInAnswer,
    crate::http::money::money_in::MoneyInBody,
    // "Which card was this for?": the plan's `card_payments` and its answer
    crate::rules::money::card_payment::CardChoice,
    crate::rules::money::card_payment::CardPaymentOut,
    crate::http::money::card_payments::CardPaymentBody,
    crate::http::money::card_payments::CardPaymentRef,
    crate::db::money::cards::TakenOff,
    crate::rules::money::input::Groceries,
    crate::http::money::groceries::GroceryChoice,
    crate::http::money::rollover::RolloverOffer,
    crate::http::money::rollover::RolloverChoice,
    crate::rules::money::targets::CalendarTarget,
    crate::http::money::funding::Funding,
    crate::http::money::funding::Decision,
    // `/api/moves/*`
    crate::db::money::moves::MoveRow,
    crate::db::money::moves::AccountUnseen,
    crate::http::money::moves::UnseenOut,
    crate::db::money::moves::AutoPosting,
    crate::http::money::moves::AutoPostingsOut,
    crate::http::money::moves::MoveId,
    crate::http::money::moves::RecordMove,
    crate::db::money::transfer_tags::Transfer,
    // `/api/goals/*`
    crate::http::money::goals::GoalsOut,
    crate::http::money::goals::GoalsSummary,
    crate::http::money::goals::GoalOut,
    crate::http::money::goals::GoalId,
    crate::http::money::goals::GoalPayload,
    crate::db::money::goals::ArchivedGoal,
    // `/api/plan/{commitment,income,settings}/*`, `/api/plan/surplus`, `/api/plan/spare/apply`
    crate::db::money::commitments::CommitmentOut,
    crate::db::money::commitments::IncomeOut,
    crate::db::money::commitments::PlanSettings,
    crate::http::money::plan::IdOut,
    crate::http::money::plan::PutOffOut,
    crate::http::money::plan::CommitmentPayload,
    crate::http::money::plan::IncomePayload,
    crate::http::money::plan::SettingsBody,
    crate::http::money::spare::SurplusOut,
    // `/api/card/*`, `/api/bills`, `/api/reminders/link`
    crate::http::money::cards::CardId,
    crate::http::money::cards::CardPayload,
    crate::http::money::cards::PendingPayload,
    crate::http::money::cards::CardList,
    crate::http::money::cards::CardArt,
    crate::http::money::cards::CardListItem,
    crate::http::money::cards::CardDetail,
    crate::http::money::cards::SnapshotPayload,
    crate::http::money::cards::SnapshotOut,
    crate::http::money::cards::CardBreakdownOut,
    crate::db::money::cards::EmiRow,
    crate::db::money::cards::PendingRow,
    crate::http::money::cards::HistoryOut,
    crate::http::money::cards::HistoryItem,
    crate::rules::money::bills::Bill,
    // `/api/bills/overview`, `/api/bills/suggestions`
    crate::rules::money::bills::BillsOverview,
    crate::rules::money::soon::SoonState,
    crate::rules::money::soon::Soon,
    crate::rules::money::bills::BillWeek,
    crate::rules::money::bills::BillLine,
    crate::rules::money::bills::FundLine,
    crate::rules::money::bills::SinkingFund,
    crate::http::money::bills::Suggestions,
    crate::rules::money::recurring::Recurring,
    crate::rules::money::recurring::Every,
    crate::http::reminders::LinkOut,
    // The weekly check: `GET /api/week` (also the plan's `week`) and `/api/week/*`
    crate::rules::week::out::WeekOut,
    crate::rules::week::out::WeekView,
    crate::rules::week::out::DayView,
    crate::rules::week::food::FoodNudge,
    crate::db::practice::Practice,
    crate::rules::habit_plan::HabitOuting,
    crate::rules::habit_plan::HabitHours,
    crate::rules::habit_plan::HabitSchedule,
    crate::rules::habit_plan::HabitChoice,
    crate::rules::habit_plan::HabitHistory,
    crate::rules::habit_plan::PersonalHabit,
    crate::rules::habit_plan::HabitBoard,
    crate::db::habits::HabitAction,
    crate::db::practice::PracticeMonth,
    crate::db::practice::PracticeDay,
    crate::db::practice::PracticeAction,
    crate::http::week::TickBody,
    crate::http::week::FoodBody,
    crate::http::week::TargetsBody,
    crate::http::week::WeekSettingsOut,
    crate::http::week::HabitDay,
    crate::http::week::Sharing,
    crate::http::week::ShareBody,
    crate::http::week::HabitYear,
    crate::jar::api::calendar::CalendarDate,
    crate::jar::api::calendar::CalendarOut,
    // The treat jar (Stage 4)
    crate::rules::money::treat_jar::TreatJarOut,
    crate::rules::money::treat_jar::SweepDue,
    crate::rules::money::treat_jar::SweepPart,
    crate::rules::money::treat_jar::TreatProposal,
    crate::rules::money::treat_jar::TreatKind,
    crate::rules::money::treats::TreatsOut,
    crate::rules::money::treats::TreatOut,
    crate::rules::money::treats::OpenTreat,
    crate::rules::money::treats::TreatState,
    crate::http::treats::TreatBody,
    crate::http::treats::TreatIdBody,
    crate::http::treats::EnjoyBody,
    crate::http::treats::ClaimBody,
    crate::http::treats::TreatMovedBody,
    crate::http::treats::TreatBudgetBody,
    crate::http::treats::TreatSettingsBody,
    // Notifications (Stage 4)
    crate::http::push::PushStatus,
    crate::http::push::SubscribeBody,
    crate::http::push::UnsubscribeBody,
    // People: `GET /api/people`, `/api/people/{id}` and `/api/people/*`
    crate::rules::people::PeopleOut,
    crate::rules::people::PersonOut,
    crate::rules::people::PersonRow,
    crate::rules::people::DateRow,
    crate::rules::people::DateKind,
    crate::rules::people::Due,
    crate::rules::people::NudgeKind,
    crate::rules::people::PeopleNudge,
    crate::rules::people::PeopleCounts,
    crate::rules::people::FactRow,
    crate::rules::people::FollowupRow,
    crate::rules::people::CatchUpRow,
    crate::http::people::PersonBody,
    crate::http::people::PersonUpdateBody,
    crate::http::people::PersonIdBody,
    crate::http::people::CaughtUpBody,
    crate::http::people::UndoCatchUpBody,
    crate::http::people::DateBody,
    crate::http::people::DateUpdateBody,
    crate::http::people::DateIdBody,
    crate::http::people::FactBody,
    crate::http::people::FactIdBody,
    crate::http::people::FollowupBody,
    crate::http::people::FollowupIdBody,
    // Health: `GET /api/health` and `/api/health/*`
    crate::rules::health::HealthOut,
    crate::rules::health::Point,
    crate::http::health::AddBody,
    crate::http::health::DeleteBody,
);

fn config() -> Config {
    Config::new().with_large_int("number")
}

fn render() -> String {
    let mut out = String::from("// Generated from the Rust structs by `src/ts_bindings.rs`. Do not edit:\n// change the struct, then run `UPDATE_GOLDEN=1 cargo test ts_bindings`.\n\n");
    for (_, decl, _) in listed(&config()) {
        out += "export ";
        out += &decl;
        out += "\n\n";
    }
    out += &categories();
    out.trim_end().to_string() + "\n"
}

/// The one list of categories and their groups, as constants (S7-T4): the web reads them from here.
fn categories() -> String {
    use crate::rules::categories::{Group, ALL};
    let mut out = String::from("/** Every category, in the pickers' order (`rules::categories::ALL`). */\nexport const CATEGORIES: readonly Category[] = [\n");
    for c in ALL {
        out += &format!("  {},\n", serde_json::to_string(c).expect("a category"));
    }
    out += "];\n\n/** The groups, in order, with their labels (`rules::categories::Group`). */\nexport const CATEGORY_GROUPS: readonly { key: Group; label: string }[] = [\n";
    for g in Group::ALL {
        out += &format!("  {{ key: {}, label: {} }},\n", serde_json::to_string(&g).expect("a group"), serde_json::to_string(g.label()).expect("a label"));
    }
    out + "];\n"
}

#[test]
fn every_type_a_listed_type_names_is_listed_too() {
    let all = listed(&config());
    let names: Vec<&str> = all.iter().map(|(n, _, _)| n.as_str()).collect();
    let missing: Vec<String> =
        all.iter().flat_map(|(n, _, deps)| deps.iter().filter(|d| !names.contains(&d.ts_name.as_str())).map(move |d| format!("{} (in {n})", d.ts_name))).collect();
    assert!(missing.is_empty(), "list these in ts_bindings.rs: {missing:?}");
}

#[test]
fn generated_types_match_the_rust_structs() {
    let now = render();
    if std::env::var("UPDATE_GOLDEN").is_ok() {
        std::fs::write(FILE, &now).unwrap();
        return;
    }
    let pinned = std::fs::read_to_string(FILE).unwrap_or_default();
    assert!(pinned == now, "web/src/services/generated.ts is stale; rerun with UPDATE_GOLDEN=1");
}
