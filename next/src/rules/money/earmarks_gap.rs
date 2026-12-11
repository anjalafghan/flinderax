//! How a gap is explained: the withdrawals, taps and debits that caused it, and what it leaves
//! without money.

use super::{Earmark, EarmarkKind, EarmarksIn, GapCause};
use crate::rules::money::{calendar::short_date, how::format_inr, input::{AccountIn, PlanInput}};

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
        out.push(GapCause { txn_id: r.txn_id.clone(), on: r.on, amount_paise: r.amount, took_paise: took, tapped: false });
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
        out.push(GapCause { txn_id: t.move_id.clone(), on: t.on, amount_paise: t.paise, took_paise: took, tapped: true });
    }
    out
}

/// What a gap of `short` leaves without money, in the order withdrawals dip into it: goal money
/// first, then set-asides, card money and fixed payments. "goal money and card money".
pub(super) fn what_is_short(marks: &[Earmark], short: i64) -> String {
    let order: [(&[EarmarkKind], &str); 4] = [
        (&[EarmarkKind::NeedGoal, EarmarkKind::WantGoal], "goal money"),
        (&[EarmarkKind::BillSetAside], "bill set-asides"),
        (&[EarmarkKind::CardMoney, EarmarkKind::CardMoneyToMove], "card money"),
        (&[EarmarkKind::FixedPayments], "fixed payments"),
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

pub(super) fn gap_text(short: i64, causes: &[GapCause], what: &str) -> String {
    if causes.is_empty() {
        return format!("{} short", format_inr(short));
    }
    let mut parts: Vec<String> = causes
        .iter()
        .map(|c| match c.tapped {
            true => format!("{} tapped, not seen yet ({})", format_inr(c.took_paise), short_date(c.on)),
            false => format!("{} on {} took {} of {what}", format_inr(c.amount_paise), short_date(c.on), format_inr(c.took_paise)),
        })
        .collect();
    let explained = causes.iter().map(|c| c.took_paise).fold(0i64, i64::saturating_add);
    if explained < short {
        parts.push(format!("{} more is short from before", format_inr(short.saturating_sub(explained))));
    }
    parts.join("; ")
}
