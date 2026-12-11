//! Envelope actions as pure decisions (Stage 3). Each action the Wants section offers is decided
//! here over the plan as it stands ([`decide`]): it either refuses, writing nothing, or names the
//! writes that carry it out ([`WantWrite`]); `db::money::wants::execute` does exactly those writes,
//! and [`apply`] is the model of what the database then holds, so the property tests can run
//! actions end to end without one.
//!
//! * **Actions move no paise.** Rearrange, monthly, pause, resume, take back, cancel and bought
//!   change only labels: skips, priorities, contributions and `take_backs` rows. Only "I moved it"
//!   on a take back moves money ([`WantWrite::RecordTap`], a real Kotak → HDFC move: Σ balances
//!   stay the same).
//! * **Never a need.** Every goal id is looked up among the live goals with `bucket = Wants`; a need,
//!   an unknown id or a goal put away is [`WantRefusal::NotAnEnvelope`] (404, as an unknown id).
//!   "Bought" from the reserve answers the withdrawal through Stage 2's own validation, and refuses
//!   when the rest is more than the reserve's free money, so no need goal is ever dipped (F-I11).
//! * **Pause** is a skip. After the month's move the money moved comes back out as a `pause` take
//!   back, waiting to move back to the spending account (E2). Either way a dated target moves a
//!   month later, and Resume moves it back (F-I3 b).
//!
//! Pure: no IO, no clock (`input.today`).

use serde::{Deserialize, Serialize};
use time::Date;

use super::calendar::{add_months, clamped, month_word};
use super::envelopes::ready_month;
use super::goals::GoalPlan;
use super::how::format_inr;
use super::input::{Accounts, AnswerIn, GoalBucket, GoalIn, PlanInput, TakeBackIn, TakeBackReason};
use super::questions::{AnswerKind, AnswerPart};
use super::replay::{before_account, validate};
use super::Plan;

/// The note of a take back's negative contribution.
pub const TAKEN_BACK: &str = "Taken back";
/// The note of a pause's negative contribution (paused after the month's move).
pub const PAUSED: &str = "Paused";
/// The note of a "Bought" contribution: the loader marks a repeating envelope bought by it (S2-R28).
pub const BOUGHT: &str = "Bought";

/// Where the money for something bought came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "from", rename_all = "snake_case")]
pub enum PaidFrom {
    /// Paid from the spending account: the envelope's money moves back to it.
    Spending,
    /// Paid straight from the reserve: the withdrawal `txn_id` is that purchase (one of its
    /// questions).
    Reserve { txn_id: String },
}

/// One thing the Wants section can do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum WantAction {
    /// Every envelope, in its new order.
    Reorder { goal_ids: Vec<String> },
    /// A set amount a month; `None` follows the date again.
    Monthly { goal_id: String, monthly_paise: Option<i64> },
    Pause { goal_id: String },
    Resume { goal_id: String },
    /// Take money back out of an envelope: to the spending account, or left in savings (final).
    TakeBack { goal_id: String, amount_paise: i64, to_spending: bool, expect_saved_paise: i64 },
    CancelTakeBack { take_back_id: String },
    Bought { goal_id: String, price_paise: i64, paid_from: PaidFrom },
    /// "I moved it": the take back's money is in the spending account now.
    MovedBack { take_back_id: String },
}

/// One write an action makes, as `db::money::wants::execute` carries it out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WantWrite {
    SetPriority { goal_id: String, priority: i64 },
    SetMonthly { goal_id: String, monthly: Option<i64> },
    /// Insert-only (F-I3 a): this period's goal money stays.
    AddSkip { goal_id: String, period_key: Date },
    RemoveSkip { goal_id: String, period_key: Date },
    /// Money taken out of an envelope (negative only), outside any period's move.
    AddContribution { goal_id: String, amount: i64, on: Date, note: &'static str },
    /// Written with the id of the contribution just added, when the write before it added one.
    AddTakeBack { take_back: TakeBackIn },
    /// Also removes its contribution.
    RemoveTakeBack { take_back_id: String },
    /// A dated target moved by `months` (the day kept, clamped to the month).
    MoveTargetDate { goal_id: String, months: i64 },
    /// A repeating envelope with no date ahead starts over from today (as Stage 2's "Bought").
    SetTargetDate { goal_id: String, by: Date },
    Archive { goal_id: String },
    /// Stage 2's answer write (`answers::write_answer`): replaces the withdrawal's answer.
    Answer { txn_id: String, parts: Vec<AnswerPart> },
    /// "I moved it" (F-C4): a `moves` row of kind `take_back` keyed by the take back, from the
    /// reserve to the spending account, `source = 'tap'`, linked from the take back. Both balances
    /// move by `amount`.
    RecordTap { take_back_id: String, amount: i64, from_account_id: String, to_account_id: String },
}

/// What an action does, said once it is done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub writes: Vec<WantWrite>,
    /// What it did, in a sentence or two.
    pub say: String,
}

/// Why an action was refused. Each answers one HTTP code ([`WantRefusal::status`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WantRefusal {
    /// Not one of your envelopes (a need, unknown, put away): 404.
    NotAnEnvelope,
    /// No such take back of yours going back to spending: 404.
    NoSuchTakeBack,
    /// 422 `goal_ids`.
    ReorderSetDiffers,
    /// 422 `amount_paise`.
    AmountOutOfRange,
    /// 422 `monthly_paise`.
    MonthlyOutOfRange,
    /// 422 `price_paise`: not more than ₹0, or (from the reserve) not what the withdrawal left open.
    PriceMismatch,
    /// 422 `parts`: the answer Stage 2 would refuse.
    Answer(&'static str),
    /// 409: what the envelope holds changed since it was shown.
    Stale,
    /// 409: its money is already back in the spending account.
    AlreadyMoved,
    /// 409.
    NotPaused,
    /// 409: a pause is undone by Resume; a purchase stands.
    TiedToAction,
    /// 409: there is no reserve and spending account to move between.
    NoAccounts,
    /// 409 (F-I11): the rest is more than the reserve has free; answering it here would take from a
    /// need goal.
    AnswerInQuestions,
    /// 404.
    NotAQuestion,
}

impl WantRefusal {
    pub fn status(&self) -> u16 {
        match self {
            Self::NotAnEnvelope | Self::NoSuchTakeBack | Self::NotAQuestion => 404,
            Self::ReorderSetDiffers | Self::AmountOutOfRange | Self::MonthlyOutOfRange | Self::PriceMismatch | Self::Answer(_) => 422,
            Self::Stale | Self::AlreadyMoved | Self::NotPaused | Self::TiedToAction | Self::NoAccounts | Self::AnswerInQuestions => 409,
        }
    }

    /// The body field a 422 is about.
    pub fn field(&self) -> Option<&'static str> {
        match self {
            Self::ReorderSetDiffers => Some("goal_ids"),
            Self::AmountOutOfRange => Some("amount_paise"),
            Self::MonthlyOutOfRange => Some("monthly_paise"),
            Self::PriceMismatch => Some("price_paise"),
            Self::Answer(_) => Some("parts"),
            _ => None,
        }
    }

    pub fn message(&self) -> &'static str {
        match self {
            Self::NotAnEnvelope => "Envelope not found",
            Self::NoSuchTakeBack => "Take back not found",
            Self::ReorderSetDiffers => "Name every envelope once",
            Self::AmountOutOfRange => "Take back more than ₹0 and no more than it holds",
            Self::MonthlyOutOfRange => "A month's amount is from ₹0 up to what it is for",
            Self::PriceMismatch => "The price must be more than ₹0, and from savings the withdrawal's amount",
            Self::Answer(m) => m,
            Self::Stale => "What it holds has changed: look again",
            Self::AlreadyMoved => "That money is already back in your spending account",
            Self::NotPaused => "It isn't paused",
            Self::TiedToAction => "Resume the envelope to undo a pause; a purchase stands",
            Self::NoAccounts => "Set a spending account and a savings account first",
            Self::AnswerInQuestions => "Answer it in Questions",
            Self::NotAQuestion => "No such withdrawal to answer",
        }
    }
}

/// What taking `amount` out of an envelope changes, before it is confirmed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct TakeBackPreview {
    pub goal_id: String,
    pub name: String,
    pub amount_paise: i64,
    /// What it holds now (M8).
    pub saved_now_paise: i64,
    pub saved_after_paise: i64,
    #[ts(type = "string | null")]
    pub ready_before: Option<Date>,
    #[ts(type = "string | null")]
    pub ready_after: Option<Date>,
    /// "Take ₹2,000 from Shoes? Shoes is ready in January, not December."
    pub text: String,
    pub from_account: String,
    pub to_account: String,
}

/// The live envelope `id` and the plan's figures for it.
fn envelope<'a>(input: &'a PlanInput, plan: &'a Plan, id: &str) -> Result<(&'a GoalIn, &'a GoalPlan), WantRefusal> {
    let g = input.goals.iter().find(|g| g.id == id && g.bucket == GoalBucket::Wants).ok_or(WantRefusal::NotAnEnvelope)?;
    let p = plan.budget.goals.iter().find(|p| p.id == id).ok_or(WantRefusal::NotAnEnvelope)?;
    Ok((g, p))
}

/// The take back `id` going back to spending out of an envelope.
fn take_back<'a>(input: &'a PlanInput, id: &str) -> Result<&'a TakeBackIn, WantRefusal> {
    input.take_backs.iter().find(|t| t.id == id && t.goal_id.is_some() && t.to_spending).ok_or(WantRefusal::NoSuchTakeBack)
}

/// `d` moved `months` (the day kept, clamped).
fn shift(d: Date, months: i64) -> Date {
    let (y, m) = add_months(d.year(), d.month(), i32::try_from(months).unwrap_or(0));
    clamped(y, m, d.day())
}

/// The reserve and the spending account money moves between: (reserve, spending) ids and names.
fn between(input: &PlanInput) -> Option<((String, String), (String, String))> {
    let accts = Accounts::of(&input.accounts);
    let r = accts.reserve.first()?;
    let s = accts.spend.first()?;
    Some(((r.id.clone(), r.name.clone()), (s.id.clone(), s.name.clone())))
}

fn names(input: &PlanInput) -> (String, String) {
    between(input).map_or_else(|| ("savings".to_string(), "your spending account".to_string()), |((_, r), (_, s))| (r, s))
}

/// A take back out of envelope `goal_id` made today.
fn new_take_back(input: &PlanInput, new_id: &mut dyn FnMut() -> String, goal_id: &str, reason: TakeBackReason, amount: i64, to_spending: bool) -> TakeBackIn {
    TakeBackIn { id: new_id(), goal_id: Some(goal_id.to_string()), reason, amount, on: input.today, to_spending, moved_on: None }
}

/// The writes `action` makes on the plan as it stands, or why it is refused (and then nothing is
/// written). `new_id` names new take backs.
pub fn decide(input: &PlanInput, plan: &Plan, action: &WantAction, new_id: &mut dyn FnMut() -> String) -> Result<Decision, WantRefusal> {
    let period_key = plan.period.start;
    let (reserve_name, spend_name) = names(input);
    match action {
        WantAction::Reorder { goal_ids } => {
            for id in goal_ids {
                envelope(input, plan, id)?;
            }
            let mut given: Vec<&str> = goal_ids.iter().map(String::as_str).collect();
            given.sort_unstable();
            let n = given.len();
            given.dedup();
            let mut live: Vec<&str> = input.goals.iter().filter(|g| g.bucket == GoalBucket::Wants).map(|g| g.id.as_str()).collect();
            live.sort_unstable();
            if given.len() != n || given != live {
                return Err(WantRefusal::ReorderSetDiffers);
            }
            let writes = goal_ids.iter().zip(1i64..).map(|(id, priority)| WantWrite::SetPriority { goal_id: id.clone(), priority }).collect();
            Ok(Decision { writes, say: "Envelopes rearranged".to_string() })
        }
        WantAction::Monthly { goal_id, monthly_paise } => {
            let (g, _) = envelope(input, plan, goal_id)?;
            let say = match monthly_paise {
                Some(m) if *m < 0 || *m > g.target => return Err(WantRefusal::MonthlyOutOfRange),
                Some(m) => format!("{} takes {} a month", g.name, format_inr(*m)),
                None => format!("{} follows its date again", g.name),
            };
            Ok(Decision { writes: vec![WantWrite::SetMonthly { goal_id: goal_id.clone(), monthly: *monthly_paise }], say })
        }
        WantAction::Pause { goal_id } => {
            let (g, p) = envelope(input, plan, goal_id)?;
            if g.skipped {
                return Ok(Decision { writes: Vec::new(), say: format!("{} is already paused", g.name) });
            }
            let mut writes = vec![WantWrite::AddSkip { goal_id: goal_id.clone(), period_key }];
            // After the month's move, what was moved comes back out, to move back (E2); never more
            // than it holds.
            let moved = g.moved_this_period().min(p.saved_paise).max(0);
            let say = if moved > 0 {
                writes.push(WantWrite::AddContribution { goal_id: goal_id.clone(), amount: -moved, on: input.today, note: PAUSED });
                writes.push(WantWrite::AddTakeBack { take_back: new_take_back(input, new_id, goal_id, TakeBackReason::Pause, moved, true) });
                format!("{} is paused this month. Move {} from {reserve_name} to {spend_name}", g.name, format_inr(moved))
            } else {
                format!("{} is paused this month: its share is yours to spend", g.name)
            };
            if g.by.is_some() {
                writes.push(WantWrite::MoveTargetDate { goal_id: goal_id.clone(), months: 1 });
            }
            Ok(Decision { writes, say })
        }
        WantAction::Resume { goal_id } => {
            let (g, _) = envelope(input, plan, goal_id)?;
            if !g.skipped {
                return Err(WantRefusal::NotPaused);
            }
            let mut writes = vec![WantWrite::RemoveSkip { goal_id: goal_id.clone(), period_key }];
            let paused = input.take_backs.iter().filter(|t| t.goal_id.as_deref() == Some(goal_id) && t.reason == TakeBackReason::Pause && t.on >= period_key);
            for t in paused {
                if t.moved_on.is_some() {
                    return Err(WantRefusal::AlreadyMoved);
                }
                writes.push(WantWrite::RemoveTakeBack { take_back_id: t.id.clone() });
            }
            if g.by.is_some() {
                writes.push(WantWrite::MoveTargetDate { goal_id: goal_id.clone(), months: -1 });
            }
            Ok(Decision { writes, say: format!("{} is filling again", g.name) })
        }
        WantAction::TakeBack { goal_id, amount_paise, to_spending, expect_saved_paise } => {
            let (g, p) = envelope(input, plan, goal_id)?;
            if *expect_saved_paise != p.saved_paise {
                return Err(WantRefusal::Stale);
            }
            if *amount_paise < 1 || *amount_paise > p.saved_paise {
                return Err(WantRefusal::AmountOutOfRange);
            }
            let amount = format_inr(*amount_paise);
            let say = if *to_spending {
                format!("Move {amount} from {reserve_name} to {spend_name}, then say you moved it")
            } else {
                // M14: left in savings is final.
                format!("{amount} of {} stays in {reserve_name} as savings. This is final: it can't be moved back later", g.name)
            };
            Ok(Decision {
                writes: vec![
                    WantWrite::AddContribution { goal_id: goal_id.clone(), amount: -amount_paise, on: input.today, note: TAKEN_BACK },
                    WantWrite::AddTakeBack { take_back: new_take_back(input, new_id, goal_id, TakeBackReason::TakeBack, *amount_paise, *to_spending) },
                ],
                say,
            })
        }
        WantAction::CancelTakeBack { take_back_id } => {
            let t = take_back(input, take_back_id)?;
            if t.moved_on.is_some() {
                return Err(WantRefusal::AlreadyMoved);
            }
            if t.reason != TakeBackReason::TakeBack {
                return Err(WantRefusal::TiedToAction);
            }
            let name = super::envelopes::envelope_name(input, t);
            Ok(Decision { writes: vec![WantWrite::RemoveTakeBack { take_back_id: take_back_id.clone() }], say: format!("{} is back in {name}", format_inr(t.amount)) })
        }
        WantAction::MovedBack { take_back_id } => {
            let t = take_back(input, take_back_id)?;
            if t.moved_on.is_some() {
                return Err(WantRefusal::AlreadyMoved);
            }
            let ((reserve, rn), (spend, sn)) = between(input).ok_or(WantRefusal::NoAccounts)?;
            Ok(Decision {
                writes: vec![WantWrite::RecordTap { take_back_id: take_back_id.clone(), amount: t.amount, from_account_id: reserve, to_account_id: spend }],
                say: format!("Moved {} from {rn} to {sn}", format_inr(t.amount)),
            })
        }
        WantAction::Bought { goal_id, price_paise, paid_from } => bought(input, plan, goal_id, *price_paise, paid_from, new_id),
    }
}

/// "Bought": the envelope pays what it holds, the rest comes from the spending account or (paid
/// from the reserve) is a want from savings; then it starts over or is put away.
fn bought(input: &PlanInput, plan: &Plan, goal_id: &str, price: i64, paid_from: &PaidFrom, new_id: &mut dyn FnMut() -> String) -> Result<Decision, WantRefusal> {
    let (g, p) = envelope(input, plan, goal_id)?;
    if price <= 0 {
        return Err(WantRefusal::PriceMismatch);
    }
    let from_envelope = price.min(p.saved_paise).max(0);
    let mut writes = Vec::new();
    let say = match paid_from {
        PaidFrom::Spending => {
            if from_envelope > 0 {
                writes.push(WantWrite::AddContribution { goal_id: goal_id.to_string(), amount: -from_envelope, on: input.today, note: BOUGHT });
                writes.push(WantWrite::AddTakeBack { take_back: new_take_back(input, new_id, goal_id, TakeBackReason::Bought, from_envelope, true) });
                let (rn, sn) = names(input);
                format!("Bought {}. Move {} from {rn} to {sn}", g.name, format_inr(from_envelope))
            } else {
                format!("Bought {}", g.name)
            }
        }
        PaidFrom::Reserve { txn_id } => {
            if before_account(txn_id).is_some() {
                return Err(WantRefusal::NotAQuestion);
            }
            let q = plan.questions.iter().find(|q| &q.txn_id == txn_id).ok_or(WantRefusal::NotAQuestion)?;
            if price != q.amount_paise.saturating_sub(q.answered_paise) {
                return Err(WantRefusal::PriceMismatch);
            }
            // Added to what the withdrawal was already answered as: the parts add up to it.
            let mut parts: Vec<AnswerPart> = input.answers.iter().find(|a| &a.txn_id == txn_id).map(|a| a.parts.clone()).unwrap_or_default();
            if from_envelope > 0 {
                parts.push(AnswerPart { kind: AnswerKind::Want, amount_paise: from_envelope, goal_id: Some(goal_id.to_string()), commitment_id: None });
            }
            if price > from_envelope {
                parts.push(AnswerPart { kind: AnswerKind::WantFromSavings, amount_paise: price - from_envelope, goal_id: None, commitment_id: None });
            }
            validate(input, plan, q, &parts).map_err(|r| WantRefusal::Answer(r.message()))?;
            writes.push(WantWrite::Answer { txn_id: txn_id.clone(), parts });
            // The answer's draw spends the envelope's part: no contribution, but the row marks it
            // bought (S2-R28) and says where its money went (F-I2).
            if from_envelope > 0 {
                writes.push(WantWrite::AddTakeBack { take_back: new_take_back(input, new_id, goal_id, TakeBackReason::Bought, from_envelope, false) });
            }
            format!("Bought {}: {} from savings is answered", g.name, format_inr(price))
        }
    };
    writes.push(restart(input, g));
    let decision = Decision { writes, say };
    if matches!(paid_from, PaidFrom::Reserve { .. }) && dips_a_need(input, plan, &decision.writes) {
        return Err(WantRefusal::AnswerInQuestions);
    }
    Ok(decision)
}

/// A bought envelope starts over `repeat_months` on (from today when its date is behind it or it
/// has none), or is put away.
fn restart(input: &PlanInput, g: &GoalIn) -> WantWrite {
    match (g.repeat_months, g.by) {
        (Some(months), Some(by)) if by >= input.today => WantWrite::MoveTargetDate { goal_id: g.id.clone(), months },
        (Some(months), _) => WantWrite::SetTargetDate { goal_id: g.id.clone(), by: shift(input.today, months) },
        (None, _) => WantWrite::Archive { goal_id: g.id.clone() },
    }
}

/// F-I11: whether `writes` would take money from a need goal (the rest of an answer beyond what the
/// reserve had free dips need goals, S2-R8). Worked out by replaying the plan with them.
fn dips_a_need(input: &PlanInput, plan: &Plan, writes: &[WantWrite]) -> bool {
    let mut next = input.clone();
    apply(&mut next, writes);
    let after = super::plan(&next);
    plan.budget.goals.iter().filter(|g| g.bucket == GoalBucket::Needs).any(|g| {
        after.budget.goals.iter().find(|a| a.id == g.id).is_none_or(|a| a.saved_paise != g.saved_paise || a.drawn_paise != g.drawn_paise)
    })
}

/// What the database holds after `writes`, on `input` (the loader's view of it): the model the
/// property tests run actions through.
pub fn apply(input: &mut PlanInput, writes: &[WantWrite]) {
    let mut just_added: Option<(String, i64)> = None;
    for w in writes {
        let added = std::mem::take(&mut just_added);
        match w {
            WantWrite::SetPriority { goal_id, priority } => {
                if let Some(g) = goal(input, goal_id) {
                    g.priority = *priority;
                }
            }
            WantWrite::SetMonthly { goal_id, monthly } => {
                if let Some(g) = goal(input, goal_id) {
                    g.monthly = *monthly;
                }
            }
            WantWrite::AddSkip { goal_id, .. } => {
                if let Some(g) = goal(input, goal_id) {
                    g.skipped = true;
                }
            }
            WantWrite::RemoveSkip { goal_id, .. } => {
                if let Some(g) = goal(input, goal_id) {
                    g.skipped = false;
                }
            }
            WantWrite::AddContribution { goal_id, amount, .. } => {
                // A contribution outside any period's move counts as before this period, until a
                // take back links it (F-C1).
                if let Some(g) = goal(input, goal_id) {
                    g.saved = g.saved.saturating_add(*amount);
                    g.saved_before = g.saved_before.saturating_add(*amount);
                }
                just_added = Some((goal_id.clone(), *amount));
            }
            WantWrite::AddTakeBack { take_back } => {
                let period_start = super::period::Period::of(input.today, &input.incomes).start;
                if let Some(id) = &take_back.goal_id
                    && let Some(g) = goal(input, id)
                {
                    if let Some((gid, amount)) = &added
                        && gid == id
                        && take_back.on >= period_start
                    {
                        g.saved_before = g.saved_before.saturating_sub(*amount);
                        g.taken_back = g.taken_back.saturating_sub(*amount);
                    }
                    if take_back.reason == TakeBackReason::Bought && g.repeat_months.is_some() && take_back.on >= period_start {
                        g.bought = true;
                    }
                }
                // One left in savings is never read back (M14: it is final).
                if take_back.to_spending {
                    input.take_backs.push(take_back.clone());
                }
            }
            WantWrite::RemoveTakeBack { take_back_id } => {
                let Some(at) = input.take_backs.iter().position(|t| &t.id == take_back_id) else { continue };
                let t = input.take_backs.remove(at);
                let period_start = super::period::Period::of(input.today, &input.incomes).start;
                if t.reason != TakeBackReason::Treat
                    && let Some(g) = t.goal_id.as_deref().and_then(|id| goal(input, id))
                {
                    g.saved = g.saved.saturating_add(t.amount);
                    if t.on >= period_start {
                        g.taken_back = g.taken_back.saturating_sub(t.amount);
                    } else {
                        g.saved_before = g.saved_before.saturating_add(t.amount);
                    }
                }
            }
            WantWrite::MoveTargetDate { goal_id, months } => {
                if let Some(g) = goal(input, goal_id) {
                    g.by = g.by.map(|by| shift(by, *months));
                }
            }
            WantWrite::SetTargetDate { goal_id, by } => {
                if let Some(g) = goal(input, goal_id) {
                    g.by = Some(*by);
                }
            }
            WantWrite::Archive { goal_id } => {
                if let Some(at) = input.goals.iter().position(|g| &g.id == goal_id) {
                    let g = input.goals.remove(at);
                    input.archived_goals.push(g);
                }
            }
            WantWrite::Answer { txn_id, parts } => {
                input.answers.retain(|a| &a.txn_id != txn_id);
                input.answers.push(AnswerIn { txn_id: txn_id.clone(), parts: parts.clone() });
            }
            WantWrite::RecordTap { take_back_id, amount, from_account_id, to_account_id } => {
                let today = input.today;
                if let Some(t) = input.take_backs.iter_mut().find(|t| &t.id == take_back_id) {
                    t.moved_on = Some(today);
                }
                for (id, signed) in [(from_account_id, -amount), (to_account_id, *amount)] {
                    if let Some(a) = input.accounts.iter_mut().find(|a| &a.id == id) {
                        a.balance = a.balance.saturating_add(signed);
                    }
                }
            }
        }
    }
}

fn goal<'a>(input: &'a mut PlanInput, id: &str) -> Option<&'a mut GoalIn> {
    input.goals.iter_mut().chain(input.archived_goals.iter_mut()).find(|g| g.id == id)
}

/// When an envelope is full, holding `held`: at its set monthly amount (`ready_month`), else its
/// date (the pace follows it).
fn ready_when(g: &GoalIn, p: &GoalPlan, held: i64, today: Date) -> Option<Date> {
    match g.monthly {
        Some(m) => ready_month(g.target, held, m, today, g.skipped),
        None => p.ready_by,
    }
}

/// What taking `amount` out of envelope `goal_id` changes (the confirm sheet).
pub fn preview(input: &PlanInput, plan: &Plan, goal_id: &str, amount: i64) -> Result<TakeBackPreview, WantRefusal> {
    let (g, p) = envelope(input, plan, goal_id)?;
    if amount < 1 || amount > p.saved_paise {
        return Err(WantRefusal::AmountOutOfRange);
    }
    // What it holds toward its ready month: before this period, less draws and this period's take
    // backs (F-C1); the new take back comes off it.
    let held = g.saved_before.saturating_sub(p.drawn_paise.min(g.saved_before.max(0))).saturating_sub(g.taken_back);
    let ready_before = ready_when(g, p, held, input.today);
    let ready_after = ready_when(g, p, held.saturating_sub(amount), input.today);
    let ask = format!("Take {} from {}?", format_inr(amount), g.name);
    let month = |d: Date| month_word(d, input.today);
    let text = match (ready_before, ready_after) {
        (Some(b), Some(a)) if b == a => format!("{ask} {} is still ready in {}.", g.name, month(a)),
        (Some(b), Some(a)) => format!("{ask} {} is ready in {}, not {}.", g.name, month(a), month(b)),
        (_, Some(a)) => format!("{ask} {} is ready in {}.", g.name, month(a)),
        (Some(_), None) => format!("{ask} With nothing a month, {} won't fill again.", g.name),
        (None, None) => ask,
    };
    let (from_account, to_account) = names(input);
    Ok(TakeBackPreview {
        goal_id: g.id.clone(),
        name: g.name.clone(),
        amount_paise: amount,
        saved_now_paise: p.saved_paise,
        saved_after_paise: p.saved_paise - amount,
        ready_before,
        ready_after,
        text,
        from_account,
        to_account,
    })
}

#[cfg(test)]
#[path = "wants_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "wants_props.rs"]
mod props;
