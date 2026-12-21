//! The engine's dated input (a sibling of `input.rs`): what it needs to see an account as it stood
//! at one of its withdrawals (S2-R45), and the taps the bank has shown only part of (S2-R47).
//!
//! An answered withdrawal's draws depend only on the account as it stood just before it: joy's
//! expected balance then (the loader's [`BalanceBefore`], R17), less the earmarks as they stood
//! then. [`PlanInput::as_at`] rebuilds the input as of the withdrawal's day from the dated rows
//! here: goal money from contributions dated on or before it, set-asides made on or before it,
//! card money moved on or before it, take backs made on or before it and moved before its instant
//! (F-C2, C1), goals put away after its instant as live (S3-R34), and the calendar (fixed payments,
//! bill accruals) of its day.
//! Anything dated after it (a lower real figure, a contribution, a tap, a new earmark) changes
//! nothing there: it lands in today's free money, as a gap or an undated "before" question.
//! Things of the withdrawal's own day count as before it, except the balance, which is by instant,
//! and what is dated by instant with it: a take back's move and a goal put away (C1, S3-R34).

use time::Date;

use super::input::{BillSetAside, PlanInput};

/// A reserve withdrawal's balance just before it (S2-R45, R17): the last real figure at or before
/// it plus the moves between; with no figure that early, the first figure after it reckoned back
/// through the bank rows between.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BalanceBefore {
    pub txn_id: String,
    pub paise: i64,
}

/// The instant a reserve withdrawal speaks for (RFC 3339 UTC, `…Z`): the instant of the balance move
/// it made, else its own time that day (`db::money::dated::withdrawal_at`). Answers replay in this
/// order within a day (S2-R50).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WithdrawalAt {
    pub txn_id: String,
    pub at: String,
}

/// A reserve's balance as the question window started (just before its first day's first instant),
/// R17 as [`BalanceBefore`]: what the shortfall then is measured from (S2-R50).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowBalance {
    pub account_id: String,
    pub paise: i64,
}

/// A real figure a reserve was given after the question window began, with its local day (S3-R2):
/// one of the moments the shortfall is measured at, for its lowest since the window began.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FigureSince {
    pub account_id: String,
    pub on: Date,
    /// Its instant (`…Z`): a take back moved later that day is not in it (C1).
    pub at: String,
    pub paise: i64,
}

/// When a goal was put away (S3-R34: `goals.archived_at`), with its local day: a replay as at an
/// earlier instant counts it as live. A goal put away with no time kept (from the old app) has none
/// and stays put away in every replay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchivedAt {
    pub goal_id: String,
    pub on: Date,
    pub at: String,
}

/// The instant a take back's "I moved it" was made (`moves.created_at`, `…Z`): a replay as at a
/// withdrawal earlier that day counts it as not moved yet (C1), as the balance then is by instant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovedAt {
    pub take_back_id: String,
    pub at: String,
}

/// Money put toward a goal, with its day (a period's move is dated by the moves that brought it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatedContribution {
    pub goal_id: String,
    pub on: Date,
    /// The instant of the move that brought it (a period's move), else when it was recorded if that
    /// was on its own day (N1), `…Z`: within its day it counts only by that instant, as the balance
    /// does. `None` (a row dated to another day than it was recorded): by its day.
    pub at: Option<String>,
    pub amount: i64,
    /// A take back's negative contribution (F-C1: this period's are `GoalIn::taken_back`).
    pub taken_back: bool,
    /// A sweep from the treat jar (F-C2(a): this period's are `GoalIn::swept`).
    pub swept: bool,
}

/// Money put toward a bill's due date, with the day it was put there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatedSetAside {
    pub commitment_id: String,
    pub due: Date,
    pub made_on: Date,
    /// When it was made (`…Z`): of `made_on`, it counts by this instant (N1).
    pub at: Option<String>,
    pub amount: i64,
}

/// Card money moved (or marked as already there) for one bill, with its day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatedCardMove {
    pub card_id: String,
    pub due: Option<Date>,
    pub on: Date,
    /// When it was moved (`…Z`): of `on`, it counts by this instant (N1).
    pub at: Option<String>,
    pub amount: i64,
}

/// A savings move into a reserve (`moves`, kind `allocation`, moved), by its local day. Fix round 2
/// (T2-1): it is what moves "Just spending" back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReserveMove {
    /// The reserve it went to (`None`: the move named none).
    pub account_id: Option<String>,
    pub on: Date,
    pub amount: i64,
}

/// The dated rows behind [`PlanInput::as_at`]. Empty (the default) when a test builds an input by
/// hand: then an answered withdrawal is worked out from today's free money, as before S2-R45.
#[derive(Debug, Clone, Default)]
pub struct DatedIn {
    pub balances: Vec<BalanceBefore>,
    pub instants: Vec<WithdrawalAt>,
    pub window_balances: Vec<WindowBalance>,
    pub figures_since: Vec<FigureSince>,
    pub contributions: Vec<DatedContribution>,
    pub set_asides: Vec<DatedSetAside>,
    pub card_moves: Vec<DatedCardMove>,
    pub archived: Vec<ArchivedAt>,
    pub moved_at: Vec<MovedAt>,
    /// When each take back was made (`take_backs.created_at`): of its day, by that instant (N1).
    pub made_at: Vec<MovedAt>,
    /// Every savings move into a reserve, for matching "Just spending" moved back (T2-1).
    pub reserve_moves: Vec<ReserveMove>,
}

/// Where a replay stands within its day `on`: things of earlier days are in; of its own day, those
/// by its instant (the balance is by instant, R17), or all of them when it stands at the day's end.
#[derive(Debug, Clone, Copy)]
enum Cut<'a> {
    /// The end of the day (the window's start: the end of the day before it), or a withdrawal the
    /// loader gave no instant for.
    EndOfDay,
    /// Just before a withdrawal at this instant: a move at that very instant is not in its balance
    /// before.
    Before(&'a str),
    /// Just after a real figure at this instant: the figure is the bank's word with it in.
    AtOrBefore(&'a str),
}

impl Cut<'_> {
    /// Whether something of day `day` (at `at`, when known) happened by the cut on day `on`. Of the
    /// cut's own day, something with no instant counts as by it, as before C1.
    fn has(&self, on: Date, day: Date, at: Option<&str>) -> bool {
        day < on
            || day == on
                && match (self, at) {
                    (Self::EndOfDay, _) | (_, None) => true,
                    (Self::Before(cut), Some(at)) => at < *cut,
                    (Self::AtOrBefore(cut), Some(at)) => at <= *cut,
                }
    }

    /// [`Cut::has`] for something joy recorded itself (a contribution, a set-aside, card money, a
    /// take back made): recorded in the very second of a withdrawal's instant, it was recorded
    /// first, since a withdrawal's instant is no earlier than its text reaching joy (N1).
    fn has_recorded(&self, on: Date, day: Date, at: Option<&str>) -> bool {
        match self {
            Self::Before(cut) => Self::AtOrBefore(cut).has(on, day, at),
            _ => self.has(on, day, at),
        }
    }
}

/// What of an "I moved" tap the bank has not shown, once it has shown some (S2-R20): the tap's own
/// balance moves gave way, so the rest is in neither balance. It stays earmarked in the account it
/// left ("Tapped, not seen yet") until it is seen or cleared, and the account it went to shows the
/// money its goals were credited with as a gap with that cause (S2-R47).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TappedIn {
    pub move_id: String,
    pub from_account_id: String,
    pub to_account_id: String,
    /// The tap's local day.
    pub on: Date,
    pub paise: i64,
}

/// The label of the earmark and of the gap's cause.
pub const TAPPED_LABEL: &str = "Tapped, not seen yet";

impl PlanInput {
    /// The input as the pay period's move was shared among the goals at `moved_at` (the period's
    /// first move, S3-R37): answers to withdrawals after that instant are left out. A withdrawal
    /// after the move never re-shares money moved before it, so its own draws, worked out from that
    /// money, stay what they were (S2-R45). An answered withdrawal without a known instant stays in.
    pub fn as_moved(&self, moved_at: &str) -> PlanInput {
        let after = |txn: &str| self.dated.instants.iter().any(|w| w.txn_id == txn && w.at.as_str() > moved_at);
        let mut at = self.clone();
        at.answers.retain(|a| !after(&a.txn_id));
        at
    }

    /// The input as reserve `account_id` stood just before its withdrawal `txn_id` on `on`
    /// (S2-R45): `on` is today, the account holds its balance then, goals hold what was put in by
    /// then (the draws already worked out are all of earlier withdrawals), and set-asides and card
    /// money are what had been put there by then. `None` when the loader gave no balance for it.
    pub fn as_at(&self, txn_id: &str, account_id: &str, on: Date) -> Option<PlanInput> {
        let before = self.dated.balances.iter().find(|b| b.txn_id == txn_id)?.paise;
        let cut = self.dated.instants.iter().find(|w| w.txn_id == txn_id).map_or(Cut::EndOfDay, |w| Cut::Before(&w.at));
        Some(self.as_of(account_id, before, on, cut))
    }

    /// The input as reserve `account_id` stood when the question window began (S2-R50): as
    /// [`Self::as_at`] at the end of the day before the window, the account at its loaded
    /// [`WindowBalance`]. `None` when the loader gave none.
    pub fn as_window_began(&self, account_id: &str, window_start: Date) -> Option<PlanInput> {
        let then = self.dated.window_balances.iter().find(|b| b.account_id == account_id)?.paise;
        Some(self.as_of(account_id, then, window_start.previous_day()?, Cut::EndOfDay))
    }

    /// The input as reserve `account_id` stood just after each real figure it was given since the
    /// window began (S3-R2), oldest first: as [`Self::as_at`] on the figure's day.
    pub fn as_at_figures_since(&self, account_id: &str) -> Vec<PlanInput> {
        self.dated.figures_since.iter().filter(|f| f.account_id == account_id).map(|f| self.as_of(account_id, f.paise, f.on, Cut::AtOrBefore(&f.at))).collect()
    }

    /// The input on day `on` (up to `cut` within it) with `account_id` holding `balance` and goals,
    /// set-asides and card money as they had been put there by then.
    fn as_of(&self, account_id: &str, before: i64, on: Date, cut: Cut<'_>) -> PlanInput {
        let mut at = self.clone();
        at.today = on;
        at.tapped.clear();
        // F-C2: only the take backs made by then, each moved only if its move was made by then.
        // With no dated goal money (a hand-built input), no take back's money is dated either.
        if self.dated.contributions.is_empty() {
            at.take_backs.clear();
        }
        // N1: made by the cut (by instant on its own day, as its contribution is).
        at.take_backs.retain(|t| cut.has_recorded(on, t.on, self.dated.made_at.iter().find(|m| m.take_back_id == t.id).map(|m| m.at.as_str())));
        // C1: moved only if its move was made by the cut (by instant on the cut's own day).
        for t in &mut at.take_backs {
            let moved_at = self.dated.moved_at.iter().find(|m| m.take_back_id == t.id).map(|m| m.at.as_str());
            t.moved_on = t.moved_on.filter(|d| cut.has(on, *d, moved_at));
        }
        // S3-R34: a goal put away after the cut was live then.
        let (live, still): (Vec<_>, Vec<_>) = std::mem::take(&mut at.archived_goals)
            .into_iter()
            .partition(|g| self.dated.archived.iter().any(|a| a.goal_id == g.id && !cut.has(on, a.on, Some(&a.at))));
        at.archived_goals = still;
        if !live.is_empty() {
            at.goals.extend(live);
            // The loader's order for live goals.
            at.goals.sort_by(|a, b| (a.priority, &a.name, &a.id).cmp(&(b.priority, &b.name, &b.id)));
        }
        if let Some(a) = at.accounts.iter_mut().find(|a| a.id == account_id) {
            a.balance = before;
        }
        let sum = |it: &mut dyn Iterator<Item = i64>| it.fold(0i64, i64::saturating_add);
        let period_start = super::period::Period::of(self.today, &self.incomes).start;
        for g in at.goals.iter_mut().chain(at.archived_goals.iter_mut()) {
            let then = sum(&mut self.dated.contributions.iter().filter(|c| c.goal_id == g.id && cut.has_recorded(on, c.on, c.at.as_deref())).map(|c| c.amount));
            g.saved = then;
            g.saved_before = g.saved_before.min(then);
            // This period's take backs made by then (F-C1, S3-R14), from the dated rows as `saved` is.
            g.taken_back = sum(&mut self.dated.contributions.iter().filter(|c| c.goal_id == g.id && c.taken_back && c.on >= period_start && cut.has_recorded(on, c.on, c.at.as_deref())).map(|c| c.amount)).saturating_neg().max(0);
            // And the sweeps from the treat jar made by then (F-C2(a)).
            g.swept = sum(&mut self.dated.contributions.iter().filter(|c| c.goal_id == g.id && c.swept && c.on >= period_start && cut.has_recorded(on, c.on, c.at.as_deref())).map(|c| c.amount)).max(0);
            // The draws here are those of the answers replayed before this one (S2-R50: earlier
            // days, and earlier instants of its own day); nothing later is in yet.
            g.draws.retain(|d| d.on <= on);
        }
        // F-C1: the treat jar holds what was recorded by the cut (fills by their move, sweeps and
        // frozen months by when they were written), less the draws of earlier withdrawals.
        at.treat.fills.retain(|e| cut.has_recorded(on, e.on, Some(&e.at)));
        at.treat.sweeps.retain(|e| cut.has_recorded(on, e.on, Some(&e.at)));
        at.treat.months.retain(|m| cut.has_recorded(on, m.on, Some(&m.at)));
        at.treat.draws.retain(|d| d.0 <= on);
        let mut set_asides: Vec<BillSetAside> = Vec::new();
        for s in self.dated.set_asides.iter().filter(|s| cut.has_recorded(on, s.made_on, s.at.as_deref())) {
            match set_asides.iter_mut().find(|x| x.commitment_id == s.commitment_id && x.due == s.due) {
                Some(x) => x.amount = x.amount.saturating_add(s.amount),
                None => set_asides.push(BillSetAside { commitment_id: s.commitment_id.clone(), due: s.due, amount: s.amount }),
            }
        }
        at.bill_set_asides = set_asides;
        for c in &mut at.cards {
            let moved = |due: Option<Date>| sum(&mut self.dated.card_moves.iter().filter(|m| m.card_id == c.card_id && m.due == due && cut.has_recorded(on, m.on, m.at.as_deref())).map(|m| m.amount));
            c.due_covered = moved(c.due_date);
            c.next_covered = moved(c.next_due_date);
        }
        at
    }

    /// What taps the bank has only partly shown left out of `account_id`'s balance (S2-R47).
    pub fn tapped_from(&self, account_id: &str) -> i64 {
        self.tapped.iter().filter(|t| t.from_account_id == account_id).map(|t| t.paise.max(0)).fold(0i64, i64::saturating_add)
    }

    /// Fix round 2 (T2-1): what of each "Just spending" answer in `account_id` was moved back,
    /// (txn id, paise). A savings move into the reserve on or after the withdrawal's day counts,
    /// up to the answer's amount; the earliest answers are matched first, and each move's money
    /// once.
    pub fn myself_moved_back(&self, account_id: &str) -> Vec<(String, i64)> {
        let mut asked: Vec<&super::input::QuestionIn> = self.questions.iter().filter(|q| q.account_id == account_id && q.myself > 0).collect();
        asked.sort_by(|a, b| (a.on, &a.txn_id).cmp(&(b.on, &b.txn_id)));
        let mut moves: Vec<(Date, i64)> = self
            .dated
            .reserve_moves
            .iter()
            .filter(|m| m.amount > 0 && m.account_id.as_deref().is_none_or(|a| a == account_id))
            .map(|m| (m.on, m.amount))
            .collect();
        moves.sort();
        asked
            .into_iter()
            .map(|q| {
                let mut got = 0i64;
                for m in moves.iter_mut().filter(|m| m.0 >= q.on) {
                    let take = q.myself.saturating_sub(got).min(m.1).max(0);
                    m.1 -= take;
                    got += take;
                }
                (q.txn_id.clone(), got)
            })
            .collect()
    }

    /// What taps the bank has only partly shown never brought into `account_id` (S2-R47).
    pub fn tapped_to(&self, account_id: &str) -> i64 {
        self.tapped.iter().filter(|t| t.to_account_id == account_id).map(|t| t.paise.max(0)).fold(0i64, i64::saturating_add)
    }
}
