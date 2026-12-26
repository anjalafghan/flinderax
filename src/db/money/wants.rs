//! Envelopes (want goals) as the engine reads them beyond `goals`: what was taken back out of them
//! (`take_backs`). A take back is moved once its "I moved it" move (`moves.kind = 'take_back'`,
//! `take_backs.move_id`) stands; undoing that move un-moves it (F-C4).
//!
//! [`execute`] carries out the writes an envelope action decided (`rules::money::wants::decide`),
//! exactly as `rules::money::wants::apply` models them.

use sqlx::SqliteConnection;
use time::{Date, OffsetDateTime};

use crate::{
    http::error::AppError,
    rules::{
        dates::parse_ymd_prefix,
        money::{
            calendar::{add_months, clamped},
            input::{TakeBackIn, TakeBackReason},
            wants::WantWrite,
        },
    },
    time::to_rfc3339,
};

use super::{cards::local_day_of, dated};

/// id, goal, reason, amount, day, back to spending, when its move was made and what it moved (a
/// `moved` move only).
type TakeBackRow = (String, Option<String>, String, i64, String, bool, Option<String>, Option<i64>, Option<String>);

/// The take backs the plan needs for `user_id`: every one going back to spending, moved or not, with
/// the local day of its move (under `offset_minutes`). The plan counts one moved before
/// `period_start` nowhere today, but an answered withdrawal is worked out from the reserve as it
/// stood then, when it may still have waited to move (F-C2). One left in savings is never moved, so
/// it is not read. A moved one counts what its move moved (less, after "I moved less"). Oldest
/// first.
pub async fn load_take_backs(conn: &mut SqliteConnection, user_id: &str, offset_minutes: i64) -> Result<Vec<TakeBackIn>, AppError> {
    let rows: Vec<TakeBackRow> = sqlx::query_as(
        "SELECT t.take_back_id, t.goal_id, t.reason, t.amount_paise, t.on_day, t.to_spending, m.created_at, m.amount_paise, m.move_id
           FROM take_backs t LEFT JOIN moves m ON m.move_id = t.move_id AND m.mode = 'moved'
          WHERE t.user_id = ? ORDER BY t.on_day, t.created_at, t.rowid",
    )
    .bind(user_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut out = Vec::new();
    for (id, goal_id, reason, amount, on_day, to_spending, moved_at, moved, move_id) in rows {
        let moved_on = moved_at.as_deref().and_then(|at| local_day_of(at, offset_minutes));
        if !(to_spending || moved_on.is_some()) {
            continue;
        }
        // "I moved less" shrank its move: only that much came back (and since S3-R32 the take back
        // shrank with it; the rest is its envelope's again). While
        // the bank has shown only part of the move, the rest is still in the reserve (S3-R18, as the
        // earmark has it): only what was shown is back.
        let amount = match (moved_on, move_id) {
            (Some(_), Some(m)) => {
                let moved = amount.min(moved.unwrap_or(amount));
                moved - dated::unseen_rest(conn, &m, moved).await?
            }
            _ => amount,
        };
        let (Some(reason), Some(on)) = (TakeBackReason::parse(&reason), parse_ymd_prefix(&on_day)) else { continue };
        out.push(TakeBackIn { id, goal_id, reason, amount, on, to_spending, moved_on });
    }
    Ok(out)
}

/// S3-R32: "I moved less" on a take back's move (`move_id`), which moved only `moved`: the rest never
/// left the reserve and goes back into its envelope. The take back and its negative contribution
/// shrink to what moved, in the same write. Nothing for any other move.
pub async fn shrink_to_moved(conn: &mut SqliteConnection, user_id: &str, move_id: &str, moved: i64) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE goal_contributions SET amount_paise = -?1
          WHERE id = (SELECT contribution_id FROM take_backs WHERE move_id = ?2 AND user_id = ?3) AND amount_paise < -?1",
    )
    .bind(moved)
    .bind(move_id)
    .bind(user_id)
    .execute(&mut *conn)
    .await?;
    sqlx::query("UPDATE take_backs SET amount_paise = ?1 WHERE move_id = ?2 AND user_id = ?3 AND amount_paise > ?1").bind(moved).bind(move_id).bind(user_id).execute(&mut *conn).await?;
    Ok(())
}

/// Pauses `goal_id` for the period `period_key`, insert-only (F-I3 a): this period's goal money
/// stays (a pause after the move keeps what was moved; `goals::set_skipped` would delete it).
pub async fn add_skip(conn: &mut SqliteConnection, goal_id: &str, period_key: Date, now: OffsetDateTime) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO goal_skips (goal_id, period_key, created_at) VALUES (?, ?, ?) ON CONFLICT DO NOTHING")
        .bind(goal_id)
        .bind(period_key.to_string())
        .bind(to_rfc3339(now))
        .execute(conn)
        .await?;
    Ok(())
}

/// Who writes, when.
pub struct Exec<'a> {
    pub user_id: &'a str,
    pub today: Date,
    pub now: OffsetDateTime,
    pub offset_minutes: i64,
}

/// Whether `goal_id` is one of the user's envelopes (put away or not).
async fn envelope_is_theirs(conn: &mut SqliteConnection, user_id: &str, goal_id: &str) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM goals WHERE goal_id = ? AND user_id = ? AND bucket = 'wants')").bind(goal_id).bind(user_id).fetch_one(conn).await
}

/// Carries out `writes` in order (inside the caller's write transaction). Every goal named must be
/// one of the user's envelopes and every take back theirs: anything else is refused (404) before it
/// is touched. A take back is linked to the contribution the write just before it added.
pub async fn execute(conn: &mut SqliteConnection, x: &Exec<'_>, writes: &[WantWrite]) -> Result<(), AppError> {
    let not_found = || crate::http::error::not_found("Envelope not found");
    let mut just_added: Option<(String, i64)> = None;
    for w in writes {
        let added = just_added.take();
        if let Some(goal_id) = goal_of(w)
            && !envelope_is_theirs(conn, x.user_id, goal_id).await?
        {
            return Err(not_found());
        }
        match w {
            WantWrite::SetPriority { goal_id, priority } => {
                sqlx::query("UPDATE goals SET priority = ? WHERE goal_id = ?").bind(priority).bind(goal_id).execute(&mut *conn).await?;
            }
            WantWrite::SetMonthly { goal_id, monthly } => {
                sqlx::query("UPDATE goals SET monthly_paise = ? WHERE goal_id = ?").bind(monthly).bind(goal_id).execute(&mut *conn).await?;
            }
            WantWrite::SetTarget { goal_id, target } => {
                sqlx::query("UPDATE goals SET target_paise = ? WHERE goal_id = ?").bind(target).bind(goal_id).execute(&mut *conn).await?;
            }
            WantWrite::AddSkip { goal_id, period_key } => add_skip(conn, goal_id, *period_key, x.now).await?,
            WantWrite::RemoveSkip { goal_id, period_key } => {
                sqlx::query("DELETE FROM goal_skips WHERE goal_id = ? AND period_key = ?").bind(goal_id).bind(period_key.to_string()).execute(&mut *conn).await?;
            }
            WantWrite::AddContribution { goal_id, amount, on, note } => {
                let id: i64 = sqlx::query_scalar("INSERT INTO goal_contributions (goal_id, amount_paise, on_day, note, created_at) VALUES (?, ?, ?, ?, ?) RETURNING id")
                    .bind(goal_id)
                    .bind(amount)
                    .bind(on.to_string())
                    .bind(note)
                    .bind(to_rfc3339(x.now))
                    .fetch_one(&mut *conn)
                    .await?;
                just_added = Some((goal_id.clone(), id));
            }
            WantWrite::AddTakeBack { take_back: t } => {
                let contribution = added.filter(|(g, _)| t.goal_id.as_ref() == Some(g)).map(|(_, id)| id);
                sqlx::query(
                    "INSERT INTO take_backs (take_back_id, user_id, goal_id, reason, amount_paise, contribution_id, to_spending, on_day, created_at)
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(&t.id)
                .bind(x.user_id)
                .bind(&t.goal_id)
                .bind(reason_str(t.reason))
                .bind(t.amount)
                .bind(contribution)
                .bind(t.to_spending)
                .bind(t.on.to_string())
                .bind(to_rfc3339(x.now))
                .execute(&mut *conn)
                .await?;
            }
            WantWrite::RemoveTakeBack { take_back_id } => {
                let contribution: Option<Option<i64>> = sqlx::query_scalar("DELETE FROM take_backs WHERE take_back_id = ? AND user_id = ? AND move_id IS NULL RETURNING contribution_id")
                    .bind(take_back_id)
                    .bind(x.user_id)
                    .fetch_optional(&mut *conn)
                    .await?;
                let Some(contribution) = contribution else { return Err(crate::http::error::not_found("Take back not found")) };
                if let Some(id) = contribution {
                    sqlx::query("DELETE FROM goal_contributions WHERE id = ?").bind(id).execute(&mut *conn).await?;
                }
            }
            WantWrite::HoldOnCard { take_back_id, card_id } => {
                let theirs: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM cards WHERE card_id = ? AND user_id = ?)").bind(card_id).bind(x.user_id).fetch_one(&mut *conn).await?;
                if !theirs {
                    return Err(crate::http::error::not_found("Card not found"));
                }
                sqlx::query("UPDATE take_backs SET card_id = ? WHERE take_back_id = ? AND user_id = ?").bind(card_id).bind(take_back_id).bind(x.user_id).execute(&mut *conn).await?;
            }
            WantWrite::MoveTargetDate { goal_id, months } => {
                let by: Option<String> = sqlx::query_scalar("SELECT target_date FROM goals WHERE goal_id = ?").bind(goal_id).fetch_one(&mut *conn).await?;
                if let Some(by) = by.as_deref().and_then(parse_ymd_prefix) {
                    let (y, m) = add_months(by.year(), by.month(), i32::try_from(*months).unwrap_or(0));
                    super::goals::set_target_date(conn, goal_id, &clamped(y, m, by.day()).to_string()).await?;
                }
            }
            WantWrite::SetTargetDate { goal_id, by } => super::goals::set_target_date(conn, goal_id, &by.to_string()).await?,
            WantWrite::Archive { goal_id } => {
                super::goals::set_archived(conn, x.user_id, goal_id, true, x.now).await?;
            }
            // Stage 2's own store (F-I2): the parts were validated by `decide` through `replay::validate`.
            WantWrite::Answer { txn_id, parts } => {
                // Minor 1: an envelope answer is not a Dates one, so a Dates filing is undone.
                super::answers::undo_dates_filing(conn, x.user_id, txn_id).await?;
                super::answers::write_answer(conn, x.user_id, txn_id, parts, None, &to_rfc3339(x.now)).await?
            }
            WantWrite::RecordTap { take_back_id, amount, from_account_id, to_account_id } => {
                let open: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM take_backs WHERE take_back_id = ? AND user_id = ? AND to_spending = 1 AND move_id IS NULL)")
                    .bind(take_back_id)
                    .bind(x.user_id)
                    .fetch_one(&mut *conn)
                    .await?;
                if !open {
                    return Err(crate::http::error::not_found("Take back not found"));
                }
                for a in [from_account_id, to_account_id] {
                    if !super::moves::account_is_theirs(conn, x.user_id, Some(a)).await? {
                        return Err(crate::http::error::not_found("Account not found"));
                    }
                }
                let move_id = nanoid::nanoid!();
                let created_at = to_rfc3339(x.now);
                let m = super::moves::NewMove {
                    move_id: &move_id,
                    user_id: x.user_id,
                    kind: "take_back",
                    key: take_back_id,
                    amount_paise: *amount,
                    mode: "moved",
                    from_account_id: Some(from_account_id),
                    to_account_id: Some(to_account_id),
                    idempotency_key: None,
                    created_at: &created_at,
                };
                super::tap_links::record_tap(conn, &m, Some(take_back_id), x.today, x.offset_minutes, x.now).await?;
            }
        }
    }
    Ok(())
}

/// The envelope a write names, if it names one.
fn goal_of(w: &WantWrite) -> Option<&str> {
    match w {
        WantWrite::SetPriority { goal_id, .. }
        | WantWrite::SetMonthly { goal_id, .. }
        | WantWrite::SetTarget { goal_id, .. }
        | WantWrite::AddSkip { goal_id, .. }
        | WantWrite::RemoveSkip { goal_id, .. }
        | WantWrite::AddContribution { goal_id, .. }
        | WantWrite::MoveTargetDate { goal_id, .. }
        | WantWrite::SetTargetDate { goal_id, .. }
        | WantWrite::Archive { goal_id } => Some(goal_id),
        WantWrite::AddTakeBack { take_back } => take_back.goal_id.as_deref(),
        WantWrite::RemoveTakeBack { .. } | WantWrite::HoldOnCard { .. } | WantWrite::Answer { .. } | WantWrite::RecordTap { .. } => None,
    }
}

fn reason_str(r: TakeBackReason) -> &'static str {
    match r {
        TakeBackReason::TakeBack => "take_back",
        TakeBackReason::Pause => "pause",
        TakeBackReason::Bought => "bought",
        TakeBackReason::Treat => "treat",
    }
}

#[cfg(test)]
#[path = "wants_tests.rs"]
mod tests;

/// S3-R29: marks each listed take back whose "I moved it" a Kotak debit answered as something else
/// keeps from being seen ([`super::tap_links::blocked_taps`]), with the server's sentence. Reads only.
pub async fn mark_blocked(conn: &mut SqliteConnection, user_id: &str, today: Date, offset_minutes: i64, plan: &mut crate::rules::money::Plan) -> Result<(), AppError> {
    use crate::rules::money::{calendar::short_date, envelopes::Blocked, how::format_inr};
    let listed: Vec<&str> = plan.wants.take_backs.iter().filter(|t| t.moved_on.is_some()).map(|t| t.id.as_str()).collect();
    if listed.is_empty() {
        return Ok(());
    }
    let moved: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT t.take_back_id, m.move_id, m.created_at FROM take_backs t JOIN moves m ON m.move_id = t.move_id AND m.mode = 'moved' WHERE t.user_id = ?",
    )
    .bind(user_id)
    .fetch_all(&mut *conn)
    .await?;
    let moved: Vec<(String, String, Date)> =
        moved.into_iter().filter(|(id, ..)| listed.contains(&id.as_str())).filter_map(|(id, m, at)| Some((id, m, local_day_of(&at, offset_minutes)?))).collect();
    let (Some(lo), Some(hi)) = (moved.iter().map(|m| m.2).min(), moved.iter().map(|m| m.2).max()) else { return Ok(()) };
    let ctx = super::transfers::Ctx::load(conn, user_id, today, offset_minutes).await?;
    let blocked = super::tap_links::blocked_taps(conn, &ctx, user_id, lo, hi).await?;
    for (id, move_id, _) in &moved {
        let Some(txn) = blocked.get(move_id) else { continue };
        let row: Option<(i64, String, String)> = sqlx::query_as(
            "SELECT t.amount_paise, t.occurred_on, a.name FROM transactions t JOIN accounts a ON a.account_id = t.account_id WHERE t.txn_id = ? AND t.user_id = ?",
        )
        .bind(txn)
        .bind(user_id)
        .fetch_optional(&mut *conn)
        .await?;
        let Some((amount, on, account)) = row else { continue };
        let day = parse_ymd_prefix(&on).map_or(on.clone(), short_date);
        let spend = plan.accounts.iter().find(|a| a.role == crate::rules::money::input::Role::Spending).map_or("your spending account".to_string(), |a| a.name.clone());
        if let Some(t) = plan.wants.take_backs.iter_mut().find(|t| &t.id == id) {
            t.blocked = Some(Blocked {
                txn_id: txn.clone(),
                text: format!(
                    "Your answer to {} leaving {account} on {day} says it wasn't money moved to {spend}; this tap says it was. The bank can't show the move until one of them changes.",
                    format_inr(amount)
                ),
            });
        }
    }
    Ok(())
}
