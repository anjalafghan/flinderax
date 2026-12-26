//! How a gap is explained: the withdrawals, taps and debits that caused it, and what it leaves
//! without money.

use super::{AccountEarmarks, Earmark, EarmarkKind, EarmarksIn, GapCause, QuestionOut};
use crate::rules::money::{calendar::{month_name, short_date}, how::format_inr, input::{AccountIn, PlanInput}};

/// Without questions: the account's debits this period, newest first, until they cover the gap.
pub(super) fn debit_causes(f: &EarmarksIn, a: &AccountIn, short: i64) -> Vec<GapCause> {
    let mut rows: Vec<_> = f
        .input
        .bank_rows
        .iter()
        .filter(|r| r.account_id == a.id && r.debit && !r.pass_through && r.on >= f.period.start && r.on <= f.input.today && r.amount > 0)
        .collect();
    rows.sort_by(|x, y| (y.on, &y.txn_id).cmp(&(x.on, &x.txn_id)));
    let mut left = short;
    let mut out = Vec::new();
    for r in rows {
        if left <= 0 {
            break;
        }
        let took = r.amount.min(left);
        left = left.saturating_sub(took);
        out.push(GapCause { txn_id: r.txn_id.clone(), on: r.on, amount_paise: r.amount, took_paise: took, tapped: false, myself_paise: 0, not_moved_back: false });
    }
    out
}

/// The taps into `account_id` the bank has only partly shown, newest first, until they cover
/// `short` (S2-R47).
pub(super) fn tapped_causes(input: &PlanInput, account_id: &str, short: i64) -> Vec<GapCause> {
    let mut taps: Vec<_> = input.tapped.iter().filter(|t| t.to_account_id == account_id && t.paise > 0).collect();
    taps.sort_by(|x, y| (y.on, &y.move_id).cmp(&(x.on, &x.move_id)));
    let mut left = short;
    let mut out = Vec::new();
    for t in taps {
        if left <= 0 {
            break;
        }
        let took = t.paise.min(left);
        left -= took;
        out.push(GapCause { txn_id: t.move_id.clone(), on: t.on, amount_paise: t.paise, took_paise: took, tapped: true, myself_paise: 0, not_moved_back: false });
    }
    out
}

/// What a gap of `short` leaves without money: the funding order (`funding.rs`) read from its
/// last tier up, so goal money first, then money taken back to move, set-asides, fixed payments,
/// and card money last (card bills are paid first, ruling 2026-12-21-funded-money). "goal money
/// and bill set-asides". `funding_tests::the_gap_sentence_names_promises_in_the_funding_order`
/// keeps this list in step with the funding order.
pub(super) fn what_is_short(marks: &[Earmark], short: i64) -> String {
    let order: [(&[EarmarkKind], &str); 5] = [
        (&[EarmarkKind::NeedGoal, EarmarkKind::Envelope], "goal money"),
        (&[EarmarkKind::ToMoveBack], "money to move back"),
        (&[EarmarkKind::BillSetAside], "bill set-asides"),
        (&[EarmarkKind::FixedPayments], "fixed payments"),
        (&[EarmarkKind::CardMoney, EarmarkKind::CardMoneyToMove], "card money"),
    ];
    let mut left = short;
    let mut words = Vec::new();
    for (kinds, word) in order {
        let held = marks.iter().filter(|m| kinds.contains(&m.kind)).map(|m| m.paise).fold(0i64, i64::saturating_add);
        if left > 0 && held > 0 {
            words.push(word);
            left = left.saturating_sub(held);
        }
    }
    match words.split_last() {
        None => "money set aside".into(),
        Some((last, [])) => (*last).into(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

/// The gap's sentence: each cause, then (S2-R50) what the account holds less than it promises
/// with nothing to say it went before the window (`recent`: how much), then whatever is still
/// short from before. `account` is the account's name.
pub(super) fn gap_text(short: i64, causes: &[GapCause], what: &str, account: &str, recent: Option<i64>) -> String {
    let recent = recent.filter(|r| *r > 0);
    if causes.is_empty() && recent.is_none() {
        return format!("{} short", format_inr(short));
    }
    let mut parts: Vec<String> = causes
        .iter()
        .map(|c| {
            let on = short_date(c.on);
            // S5-R1: "Just spending" never took goal money; it is your own money until the move.
            let own = c.myself_paise.min(c.took_paise).max(0);
            let own_words = match c.not_moved_back {
                true => format!("{} taken for spending in {}, not moved back yet", format_inr(own), month_name(c.on.month())),
                false => format!("{} is your own money paid from {account}; it goes back with this month's savings move", format_inr(own)),
            };
            match (c.tapped, own) {
                (true, _) => format!("{} tapped, not seen yet ({on})", format_inr(c.took_paise)),
                (false, 0) => format!("{} on {on} took {} of {what}", format_inr(c.amount_paise), format_inr(c.took_paise)),
                (false, own) if own == c.took_paise => format!("{} on {on}: {own_words}", format_inr(c.amount_paise)),
                (false, own) => format!("{} on {on} took {} of {what}; {own_words}", format_inr(c.amount_paise), format_inr(c.took_paise.saturating_sub(own))),
            }
        })
        .collect();
    let mut explained = causes.iter().map(|c| c.took_paise).fold(0i64, i64::saturating_add);
    if let Some(paise) = recent {
        let name = account;
        let paise = paise.min(short.saturating_sub(explained)).max(0);
        let promised = if what == "goal money" { "its goals are promised".to_string() } else { format!("is promised from it ({what})") };
        parts.push(format!("{name} holds {} less than {promised}", format_inr(paise)));
        explained = explained.saturating_add(paise);
    }
    if explained < short {
        parts.push(format!("{} more is short from before", format_inr(short.saturating_sub(explained))));
    }
    parts.join("; ")
}

/// S2-R50: `recent` of `a`'s gap appeared after the question window began with no withdrawal to
/// show for it. Its sentence says the account holds that much less than it promises; the causes
/// kept are the taps and withdrawals that took money (`questions`), not the period's debits that
/// stood in for an unexplained gap.
pub(crate) fn say_recent_shortfall(a: &mut AccountEarmarks, questions: &[QuestionOut], recent: i64) {
    let Some(gap) = a.gap.as_mut() else { return };
    gap.causes.retain(|c| c.tapped || questions.iter().any(|q| q.txn_id == c.txn_id && q.took_goal_money_paise > 0));
    let what = what_is_short(&a.earmarks, gap.paise);
    gap.text = gap_text(gap.paise, &gap.causes, &what, &a.name, Some(recent));
    gap.recent_paise = recent.min(gap.paise);
}
