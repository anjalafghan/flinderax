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
//! * **Pause** is a skip. After the month's move only funded money comes back out as a `pause` take
//!   back, waiting to move back to the spending account (E2). Either way a dated target moves a
//!   month later, and Resume moves it back (F-I3 b).
//!
//! Pure: no IO, no clock (`input.today`).

use serde::{Deserialize, Serialize};
use time::Date;

use super::calendar::{add_months, clamped, first_of_month, month_word};
use super::goals::GoalPlan;
use super::how::format_inr;
use super::input::{Accounts, GoalBucket, GoalIn, PlanInput, TakeBackIn, TakeBackReason};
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "from", rename_all = "snake_case")]
pub enum PaidFrom {
    /// Paid from the spending account: the envelope's money moves back to it.
    Spending,
    /// Paid straight from the reserve: the withdrawal `txn_id` is that purchase (one of its
    /// questions).
    Reserve { txn_id: String },
    /// Bought on a card (S6-R1): the envelope's money stays in the reserve as that card's money
    /// until the bill that carries the purchase is paid.
    Card { card_id: String },
}

/// One thing the Wants section can do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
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
    /// What the envelope is for (afford's FitsLater on a named envelope, S3-R24: the price).
    SetTarget { goal_id: String, target: i64 },
    /// Insert-only (F-I3 a): this period's goal money stays.
    AddSkip { goal_id: String, period_key: Date },
    RemoveSkip { goal_id: String, period_key: Date },
    /// Money taken out of an envelope (negative only), outside any period's move.
    AddContribution { goal_id: String, amount: i64, on: Date, note: &'static str },
    /// Written with the id of the contribution just added, when the write before it added one.
    AddTakeBack { take_back: TakeBackIn },
    /// Also removes its contribution.
    RemoveTakeBack { take_back_id: String },
    /// The take back just added (an envelope bought on a card) is held as `card_id`'s card money.
    HoldOnCard { take_back_id: String, card_id: String },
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
    /// 422 `amount_paise`: moving it to the spending account would take money the reserve owes
    /// cards and bills first (it is awaiting funding, ruling 2026-12-21-funded-money).
    NotBacked,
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
    /// 404: not one of your cards.
    NoSuchCard,
}

impl WantRefusal {
    pub fn status(&self) -> u16 {
        match self {
            Self::NotAnEnvelope | Self::NoSuchTakeBack | Self::NotAQuestion | Self::NoSuchCard => 404,
            Self::ReorderSetDiffers | Self::AmountOutOfRange | Self::NotBacked | Self::MonthlyOutOfRange | Self::PriceMismatch | Self::Answer(_) => 422,
            Self::Stale | Self::AlreadyMoved | Self::NotPaused | Self::TiedToAction | Self::NoAccounts | Self::AnswerInQuestions => 409,
        }
    }

    /// The body field a 422 is about.
    pub fn field(&self) -> Option<&'static str> {
        match self {
            Self::ReorderSetDiffers => Some("goal_ids"),
            Self::AmountOutOfRange | Self::NotBacked => Some("amount_paise"),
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
            Self::NotBacked => "Only its funded money can move to spending: the rest is awaiting funding, and savings owe it to cards and bills first. Leave it in savings instead, or take back less",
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
            Self::NoSuchCard => "Card not found",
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
    // A larger amount may only be released in place, never transferred.
    pub funded_paise: i64,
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
            // Pause only returns the backed portion. Resume reverses precisely that take-back.
            let backed = moved.min(plan.funding.funded_of(goal_id, p.saved_paise));
            let say = if backed > 0 {
                writes.push(WantWrite::AddContribution { goal_id: goal_id.clone(), amount: -backed, on: input.today, note: PAUSED });
                writes.push(WantWrite::AddTakeBack { take_back: new_take_back(input, new_id, goal_id, TakeBackReason::Pause, backed, true) });
                format!("{} is paused this month. Move {} from {reserve_name} to {spend_name}", g.name, format_inr(backed))
            } else if moved > 0 {
                format!("{} is paused this month. No funded money can move back.", g.name)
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
            // Leaving it in savings only lowers what it is allocated; moving it spends cash, so no
            // more than is funded (ruling 2026-12-21-funded-money).
            let funded = plan.funding.funded_of(goal_id, p.saved_paise);
            if *to_spending && *amount_paise > funded {
                return Err(WantRefusal::NotBacked);
            }
            let amount = format_inr(*amount_paise);
            let say = if *to_spending {
                format!("Move {amount} from {reserve_name} to {spend_name}, then say you moved it")
            } else if *amount_paise > funded {
                format!("Released {amount} from {}. No money moved.", g.name)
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

/// "Bought": the envelope pays what it can back, the rest comes from the spending account or (paid
/// from the reserve) is a want from savings; then it starts over or is put away.
fn bought(input: &PlanInput, plan: &Plan, goal_id: &str, price: i64, paid_from: &PaidFrom, new_id: &mut dyn FnMut() -> String) -> Result<Decision, WantRefusal> {
    let (g, p) = envelope(input, plan, goal_id)?;
    if price <= 0 {
        return Err(WantRefusal::PriceMismatch);
    }
    // A reserve withdrawal is already in the bank balance. Reconcile it using the
    // original allocation, without treating the post-debit balance as pre-debit cash.
    let allocated = price.min(p.saved_paise).max(0);
    let backed = plan.funding.funded_of(goal_id, p.saved_paise);
    let from_envelope = if matches!(paid_from, PaidFrom::Reserve { .. }) { allocated } else { price.min(backed) };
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
        PaidFrom::Card { card_id } => {
            let card = input.cards.iter().find(|c| &c.card_id == card_id).ok_or(WantRefusal::NoSuchCard)?;
            if from_envelope > 0 {
                let t = new_take_back(input, new_id, goal_id, TakeBackReason::Bought, from_envelope, false);
                let take_back_id = t.id.clone();
                writes.push(WantWrite::AddContribution { goal_id: goal_id.to_string(), amount: -from_envelope, on: input.today, note: BOUGHT });
                writes.push(WantWrite::AddTakeBack { take_back: t });
                writes.push(WantWrite::HoldOnCard { take_back_id, card_id: card_id.clone() });
                let (rn, _) = names(input);
                format!("Bought {} on {}. Its {} stays in {rn} for the card's bill", g.name, card.name, format_inr(from_envelope))
            } else {
                format!("Bought {} on {}", g.name, card.name)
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
    // Retire the purchase's unfunded allocation too, so a repeating goal starts its
    // next cycle correctly. This part never creates a transfer or a card hold.
    let released = allocated - from_envelope;
    if released > 0 {
        writes.push(WantWrite::AddContribution { goal_id: goal_id.to_string(), amount: -released, on: input.today, note: BOUGHT });
        writes.push(WantWrite::AddTakeBack { take_back: new_take_back(input, new_id, goal_id, TakeBackReason::Bought, released, false) });
    }
    let say = if !matches!(paid_from, PaidFrom::Reserve { .. }) && price > from_envelope {
        format!("{say}. The envelope did not cover {} of the purchase.", format_inr(price - from_envelope))
    } else {
        say
    };
    let next = restart(input, g);
    // M3 / S3-R35: a one-off envelope bought for less than it holds is put away; its rest stays in
    // the reserve as savings, and the owner is told.
    let rest = backed.saturating_sub(from_envelope);
    let say = if matches!(next, WantWrite::Archive { .. }) && rest > 0 {
        format!("{say}. The {} left in {} stays in {} as savings", format_inr(rest), g.name, names(input).0)
    } else {
        say
    };
    writes.push(next);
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
/// reserve had free dips need goals, S2-R8). Worked out by replaying the plan with them, the envelope
/// still live (S3-R16): put away in the check, its money would count as free before the withdrawal
/// and the rest would leave need money short as a gap instead of a draw.
fn dips_a_need(input: &PlanInput, plan: &Plan, writes: &[WantWrite]) -> bool {
    let mut next = input.clone();
    let answered: Vec<WantWrite> =
        writes.iter().filter(|w| !matches!(w, WantWrite::Archive { .. } | WantWrite::SetTargetDate { .. } | WantWrite::MoveTargetDate { .. })).cloned().collect();
    apply(&mut next, &answered);
    let after = super::plan_unforecast(&next);
    plan.budget.goals.iter().filter(|g| g.bucket == GoalBucket::Needs).any(|g| {
        after.budget.goals.iter().find(|a| a.id == g.id).is_none_or(|a| a.saved_paise != g.saved_paise || a.drawn_paise != g.drawn_paise)
    })
}


/// What taking `amount` out of envelope `goal_id` changes (the confirm sheet).
pub fn preview(input: &PlanInput, plan: &Plan, goal_id: &str, amount: i64) -> Result<TakeBackPreview, WantRefusal> {
    let (g, p) = envelope(input, plan, goal_id)?;
    if amount < 1 || amount > p.saved_paise {
        return Err(WantRefusal::AmountOutOfRange);
    }
    let funded_paise = plan.funding.funded_of(goal_id, p.saved_paise);
    // Rehearse the same transfer on a copy. A monthly rate alone cannot tell us
    // when the envelope refills if pay is missing or other goals take priority.
    let ready_before = p.ready_by;
    let ready_after = if funded_paise >= p.saved_paise {
        let action = WantAction::TakeBack {
            goal_id: goal_id.to_string(),
            amount_paise: amount,
            to_spending: true,
            expect_saved_paise: p.saved_paise,
        };
        let decision = decide(input, plan, &action, &mut || "preview".into())?;
        let mut after = input.clone();
        apply(&mut after, &decision.writes);
        super::plan(&after).budget.goals.iter().find(|g| g.id == goal_id).and_then(|g| g.ready_by)
    } else {
        None
    };
    let ask = format!("Take {} from {}?", format_inr(amount), g.name);
    let month = |d: Date| month_word(d, input.today);
    // S3-R30: one that follows its date stays on its date and asks more a month from next month.
    let pace = match (g.monthly, g.by) {
        (None, Some(wish)) => {
            let from = super::budget::money_month_for(input, super::period::Period::of(input.today, &input.incomes).start) + 1;
            let months = super::goals::months_until(first_of_month(from), wish);
            let ask_with = |saved: i64| super::goals::per_month(g.target.saturating_sub(saved).max(0), months);
            let (now, then) = (ask_with(p.saved_paise), ask_with(p.saved_paise - amount));
            (then != now).then(|| format!(", at {} a month from {}, not {}", format_inr(then), month(first_of_month(from)), format_inr(now)))
        }
        _ => None,
    }
    .unwrap_or_default();
    let text = match (ready_before, ready_after) {
        (Some(b), Some(a)) if b == a => format!("{ask} {} is still ready in {}{pace}.", g.name, month(a)),
        (Some(b), Some(a)) => format!("{ask} {} is ready in {}, not {}.", g.name, month(a), month(b)),
        (_, Some(a)) => format!("{ask} {} is ready in {}.", g.name, month(a)),
        (Some(_), None) => format!("{ask} {} has no projected refill date on the current plan.", g.name),
        (None, None) => ask,
    };
    let (text, ready_before, ready_after) = if funded_paise < p.saved_paise {
        let text = if amount > funded_paise {
            format!("Only {} is funded. You can release {} in savings without a transfer.", format_inr(funded_paise), format_inr(amount))
        } else {
            format!("Take {} from {}? Up to {} will remain funded after the transfer.", format_inr(amount), g.name, format_inr(funded_paise - amount))
        };
        (text, None, None)
    } else {
        (text, ready_before, ready_after)
    };
    let (from_account, to_account) = names(input);
    Ok(TakeBackPreview {
        funded_paise,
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

#[path = "wants_apply.rs"]
mod model;
pub use model::apply;

#[cfg(test)]
#[path = "wants_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "wants_props.rs"]
mod props;
