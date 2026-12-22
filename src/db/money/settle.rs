//! Settling before a plan is read: salary and fixed payments due since each balance was last known
//! are posted (`rules::money::autopost`), this pay period's goal money is brought in step with the
//! savings moves, one row per move (the old `goals::sync_moves`, S3-R37), weeks that can no longer change are frozen
//! (`db::week::freeze`), and what the reserve's before-answers saw of money
//! gone with no withdrawal is lowered to what is short now (S2-R22). All are idempotent: run twice, or by two
//! requests at once inside their write transactions, they write once.
//!
//! [`settled`] first *looks* (in a read transaction): with nothing to write it returns the plan it
//! loaded, so a GET with nothing to settle never takes the write lock. Otherwise the caller runs it
//! again to *write*, under `BEGIN IMMEDIATE`, pass after pass until one writes nothing (S2-R46), so
//! the next GET finds nothing to settle and shows the same plan.

use std::collections::{HashMap, HashSet};

use sqlx::SqliteConnection;
use time::{Date, Duration, OffsetDateTime};

use crate::{
    db::ledger,
    http::error::AppError,
    rules::{
        dates::parse_ymd_prefix,
        money::{
            autopost::{due_postings, Posting, Seen, INCOME_WINDOW_DAYS, MATCH_WINDOW_DAYS, MAX_LOOKBACK_DAYS},
            input::PlanInput,
            move_share, plan, Plan,
        },
    },
};

use super::{cards::local_day_of, commitments, goals, load_input};

/// Whether [`settled`] may write, or only looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Stop (`None`) at the first thing that would be written.
    Look,
    Write,
}

/// A settled state: its input and plan, and whether settling wrote anything.
pub struct Settled {
    pub wrote: bool,
    pub input: PlanInput,
    pub plan: Plan,
}

/// How many settling passes a write may take before it stops (S2-R46).
pub const PASSES: usize = 4;

/// Settles `user_id` as of `today` (`now` dates the rows written; `offset_minutes` gives local
/// days) and plans. In [`Mode::Look`], `None` when something is due to be written.
///
/// S2-R46: one pass's writes can change the plan the next pass settles from (goal money moved
/// changes the shares), so in [`Mode::Write`] it passes again until a pass writes nothing, at most
/// [`PASSES`] times; then the last pass stands (it is committed by the caller) and a warning is
/// logged, which names only the route template (the request's span).
pub async fn settled(conn: &mut SqliteConnection, user_id: &str, today: Date, now: OffsetDateTime, offset_minutes: i64, mode: Mode) -> Result<Option<Settled>, AppError> {
    let Some(mut wrote) = crate::jar::money::roll_confirmed(conn, user_id, today, offset_minutes, mode == Mode::Look).await? else { return Ok(None) };
    for pass in 1..=PASSES {
        let Some(posted) = auto_post(conn, user_id, today, now, offset_minutes, mode).await? else { return Ok(None) };
        let input = load_input(conn, user_id, today, offset_minutes).await?;
        let p = plan(&input);
        let Some(synced) = sync_goals(conn, user_id, &input, &p, now, offset_minutes, mode).await? else { return Ok(None) };
        // Weeks that can no longer change are frozen, once (Stage 4).
        let Some(froze) = crate::db::week::freeze(conn, user_id, &input, &p, now, mode).await? else { return Ok(None) };
        // The treat jar: this period's line frozen at its first move, and each due sweep, once.
        let Some(month) = super::treats::treat_month(conn, user_id, &input, &p, now, mode == Mode::Look).await? else { return Ok(None) };
        let Some(swept) = super::treats::sweep(conn, user_id, today, &p, now, mode == Mode::Look).await? else { return Ok(None) };
        let froze = froze || month || swept;
        let Some(lowered) = lower_undated(conn, user_id, &input, mode).await? else { return Ok(None) };
        #[cfg(test)]
        let lowered = lowered | never_settles::pass(conn, user_id, now).await?;
        if !(posted || synced || froze || lowered) {
            let mut p = p;
            super::wants::mark_blocked(conn, user_id, today, offset_minutes, &mut p).await?;
            return Ok(Some(Settled { wrote, input, plan: p }));
        }
        wrote = true;
        if pass == PASSES {
            tracing::warn!("settling still wrote after {PASSES} passes; the last one stands");
        }
    }
    let input = load_input(conn, user_id, today, offset_minutes).await?;
    let mut p = plan(&input);
    super::wants::mark_blocked(conn, user_id, today, offset_minutes, &mut p).await?;
    Ok(Some(Settled { wrote, input, plan: p }))
}

/// S2-R22: what the reserve's before-answers saw of money gone with no withdrawal comes down to
/// what is short now, whenever that is less; it never goes up. Whether it lowered any (`None` in
/// [`Mode::Look`] when it would).
async fn lower_undated(conn: &mut SqliteConnection, user_id: &str, input: &PlanInput, mode: Mode) -> Result<Option<bool>, AppError> {
    let lower = crate::rules::money::replay::undated_ratchet(input);
    if lower.is_empty() {
        return Ok(Some(false));
    }
    if mode == Mode::Look {
        return Ok(None);
    }
    for (account_id, undated) in lower {
        sqlx::query("UPDATE reserve_before_answers SET undated_paise = ?1 WHERE user_id = ?2 AND account_id = ?3 AND undated_paise > ?1")
            .bind(undated.max(0))
            .bind(user_id)
            .bind(&account_id)
            .execute(&mut *conn)
            .await?;
    }
    Ok(Some(true))
}

/// S2-R25: [`lower_undated`] for a write that can close a reserve gap (a bank text, a statement,
/// a tap), run in that write's own transaction so a loss written right after is asked even with
/// no look at the plan between. Cheap when the user has no before-answers. Whether it lowered any.
pub async fn lower_undated_for(conn: &mut SqliteConnection, user_id: &str, today: Date, offset_minutes: i64) -> Result<bool, AppError> {
    let any: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM reserve_before_answers WHERE user_id = ? AND undated_paise > 0)").bind(user_id).fetch_one(&mut *conn).await?;
    if !any {
        return Ok(false);
    }
    let input = load_input(conn, user_id, today, offset_minutes).await?;
    Ok(lower_undated(conn, user_id, &input, Mode::Write).await?.unwrap_or(false))
}

/// Settles `user_id` as of `today`, writing what is due. Returns whether anything was written.
pub async fn settle(conn: &mut SqliteConnection, user_id: &str, today: Date, now: OffsetDateTime, offset_minutes: i64) -> Result<bool, AppError> {
    Ok(settled(conn, user_id, today, now, offset_minutes, Mode::Write).await?.is_some_and(|s| s.wrote))
}

/// Account id -> the local day its real figure is from. Accounts with none are never posted to.
async fn baselines(conn: &mut SqliteConnection, user_id: &str, offset_minutes: i64) -> sqlx::Result<HashMap<String, Date>> {
    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT account_id, balance_as_of FROM accounts WHERE user_id = ? AND balance_as_of IS NOT NULL").bind(user_id).fetch_all(conn).await?;
    Ok(rows.into_iter().filter_map(|(id, at)| Some((id, local_day_of(&at, offset_minutes)?))).collect())
}

/// Recent money on the user's accounts, signed: a posting that matches one is not made again.
async fn seen(conn: &mut SqliteConnection, user_id: &str, today: Date) -> sqlx::Result<Vec<Seen>> {
    let since = (today - Duration::days(MAX_LOOKBACK_DAYS + INCOME_WINDOW_DAYS.max(MATCH_WINDOW_DAYS))).to_string();
    let rows: Vec<(String, String, String, i64)> = sqlx::query_as(
        "SELECT t.account_id, t.occurred_on, t.direction, t.amount_paise FROM transactions t JOIN accounts a ON a.account_id = t.account_id
          WHERE t.user_id = ?1 AND a.user_id = ?1 AND t.occurred_on >= ?2 AND t.occurred_on <= ?3",
    )
    .bind(user_id)
    .bind(since)
    .bind(today.to_string())
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(account_id, on, direction, amount)| {
            let sign = if direction == "credit" { 1 } else { -1 };
            Some(Seen { account_id, on: parse_ymd_prefix(&on)?, amount: sign * amount })
        })
        .collect())
}

/// The (source, account, month) of a posting: a posting is already taken when a row with the same
/// three exists, its own or one on another day of that month (a day moved after this month's was
/// taken does not take it again).
fn month_key(p: &Posting) -> (String, String, String) {
    let on = p.on.to_string();
    (p.source_id.clone(), p.account_id.clone(), on[..7].to_string())
}

/// The [`month_key`] of every row already posted for the sources of `due`: one read for the round
/// instead of one per due posting (every money GET looks through them).
async fn taken_months(conn: &mut SqliteConnection, due: &[Posting]) -> sqlx::Result<HashSet<(String, String, String)>> {
    if due.is_empty() {
        return Ok(HashSet::new());
    }
    let sources: std::collections::BTreeSet<&str> = due.iter().map(|p| p.source_id.as_str()).collect();
    let sources = serde_json::to_string(&sources).unwrap_or_else(|_| "[]".into());
    let rows: Vec<(String, String, String)> =
        sqlx::query_as("SELECT source_id, account_id, substr(occurs_on, 1, 7) FROM auto_postings WHERE source_id IN (SELECT value FROM json_each(?))")
            .bind(sources)
            .fetch_all(conn)
            .await?;
    Ok(rows.into_iter().collect())
}

/// Records one posting and moves its account. The row is written on its natural key
/// `(source_id, occurs_on, account_id)`, so a second writer changes nothing. Returns whether it
/// was written.
async fn post(conn: &mut SqliteConnection, user_id: &str, p: &Posting, now: OffsetDateTime, offset_minutes: i64) -> Result<bool, AppError> {
    let inserted = sqlx::query(
        "INSERT INTO auto_postings (user_id, source_kind, source_id, account_id, occurs_on, label, amount_paise, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT DO NOTHING",
    )
    .bind(user_id)
    .bind(p.kind.as_str())
    .bind(&p.source_id)
    .bind(&p.account_id)
    .bind(p.on.to_string())
    .bind(&p.label)
    .bind(p.amount)
    .bind(crate::time::to_rfc3339(now))
    .execute(&mut *conn)
    .await?
    .rows_affected();
    if inserted == 1 {
        // The money moved on its day: the end of that local day, never later than now.
        let at = ledger::entry_instant(p.on, now, offset_minutes);
        ledger::add_move(conn, &p.account_id, p.amount, &at, None, now).await?;
    }
    Ok(inserted == 1)
}

/// Posts everything due as of `today`, unless the person turned auto-posting off.
/// `None` in [`Mode::Look`] when one is due.
async fn auto_post(conn: &mut SqliteConnection, user_id: &str, today: Date, now: OffsetDateTime, offset_minutes: i64, mode: Mode) -> Result<Option<bool>, AppError> {
    if !commitments::load_settings(conn, user_id).await?.auto_post {
        return Ok(Some(false));
    }
    let mut base = baselines(conn, user_id, offset_minutes).await?;
    // An account whose bank reports to joy moves only on the bank's word (2026-12-23-bank-says): pay
    // that is late is not there yet, and a SIP taken in three debits is not also taken as one.
    let fed = super::bank_fed(conn, user_id, today).await?;
    base.retain(|id, _| !fed.contains(id));
    if base.is_empty() {
        return Ok(Some(false));
    }
    let verified: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM verified_income_only WHERE user_id=?1 UNION ALL SELECT 1 FROM calendar_cutover WHERE user_id=?1)").bind(user_id).fetch_one(&mut *conn).await?;
    let incomes: Vec<_> = if verified {
        Vec::new()
    } else {
        commitments::load_incomes(conn, user_id).await?.into_iter().filter(|(_, i)| i.account_id.is_some()).collect()
    };
    let fixed: Vec<_> = commitments::load_commitments(conn, user_id)
        .await?
        .into_iter()
        .filter(|c| c.active && (c.account_id.is_some() || c.to_account_id.is_some()))
        .map(|c| (c.id.clone(), c))
        .collect();
    let seen = seen(conn, user_id, today).await?;
    let due = due_postings(&incomes, &fixed, &base, &seen, today);
    let mut taken = taken_months(conn, &due).await?;
    let mut wrote = false;
    for p in due {
        let key = month_key(&p);
        if taken.contains(&key) {
            continue;
        }
        if mode == Mode::Look {
            return Ok(None);
        }
        wrote |= post(conn, user_id, &p, now, offset_minutes).await?;
        // Its row is there now (written, or already on its natural key): the month is taken.
        taken.insert(key);
    }
    Ok(Some(wrote))
}

/// Keeps this pay period's goal money in step with the money moved to the reserve so far, one row
/// per goal and move (S3-R37, `rules::money::move_share`). Each move fills the bills' shares first,
/// then the goals in plan order, each up to this month's share, on top of the moves before it, under
/// the plan as it stood when it landed (an answer dated after it is left out); savings get the rest.
/// A goal kept in the spending account is set aside there on payday (`keep`), so it takes its share
/// without a move. Earlier periods are never touched.
/// - S2-R28 / F-I3: a goal bought this period keeps its rows as they are, and the moves share only
///   what is left after them.
/// - F-C2(b): once an answered withdrawal is dated at or after a move, that move's rows are the
///   record and are never rewritten (its draws were worked out from them, S2-R45), unless the move
///   itself shrank below them (S4-R2: the owner corrected it; rows never hold money that never moved).
///
/// `None` in [`Mode::Look`] when it would change anything.
async fn sync_goals(conn: &mut SqliteConnection, user_id: &str, input: &PlanInput, p: &Plan, now: OffsetDateTime, offset_minutes: i64, mode: Mode) -> Result<Option<bool>, AppError> {
    let key = p.period.start.to_string();
    let to_archived = goals::moved_to_archived(conn, user_id, &key).await?;
    let have = goals::period_rows(conn, user_id, &key).await?;
    let bought = |id: &str| input.goals.iter().any(|g| g.id == id && g.bought);
    let day = |s: &str| parse_ymd_prefix(s).unwrap_or(input.today);
    let fills = super::treats::fill_rows(conn, user_id, &key).await?;
    let mut frozen: Vec<(String, i64)> = Vec::new();
    let mut want: Vec<(String, String, i64, Date)> = Vec::new();
    let mut want_fills: Vec<(String, i64, Date)> = Vec::new();
    for (goal, move_ref, amount, on) in have.iter().filter(|r| bought(&r.0)) {
        match frozen.iter_mut().find(|f| f.0 == *goal) {
            Some(f) => f.1 = f.1.saturating_add(*amount),
            None => frozen.push((goal.clone(), *amount)),
        }
        want.push((goal.clone(), move_ref.clone(), *amount, day(on)));
    }
    // S4-R2: a frozen move keeps its rows only while they hold no more than it moved now; one that
    // shrank (moved less, a relink to a smaller credit) is refilled from what it is now.
    // The jar's fill of a move counts with that move's goal rows (Stage 4).
    let filled = |m: &str| fills.iter().filter(|r| r.0 == m).map(|r| r.1).fold(0i64, i64::saturating_add);
    let held = |m: &str| have.iter().filter(|r| !bought(&r.0) && r.1 == m).map(|r| r.2).fold(0i64, i64::saturating_add).saturating_add(filled(m));
    let amount = |m: &str| input.allocation.moves.iter().find(|x| x.move_ref == m).map_or(0, |x| x.amount);
    let recorded: Vec<&str> = move_share::frozen_moves(input)
        .into_iter()
        .filter(|m| (have.iter().any(|r| !bought(&r.0) && r.1 == *m) || fills.iter().any(|r| r.0 == *m)) && held(m) <= amount(m))
        .collect();
    for (goal, move_ref, amount, on) in have.iter().filter(|r| !bought(&r.0) && recorded.contains(&r.1.as_str())) {
        want.push((goal.clone(), move_ref.clone(), *amount, day(on)));
    }
    for (move_ref, amount, on) in fills.iter().filter(|r| recorded.contains(&r.0.as_str())) {
        want_fills.push((move_ref.clone(), *amount, day(on)));
    }
    for s in move_share::shares_with(input, &p.budget, to_archived, &frozen) {
        if recorded.contains(&s.move_ref.as_str()) {
            continue;
        }
        let at = input.allocation.moves.iter().find(|m| m.move_ref == s.move_ref).map(|m| m.at.as_str());
        let on = at.and_then(|a| local_day_of(a, offset_minutes)).unwrap_or(input.today);
        match s.target {
            move_share::FillTarget::Goal(goal) => want.push((goal, s.move_ref, s.paise, on)),
            move_share::FillTarget::TreatJar if s.paise > 0 => want_fills.push((s.move_ref, s.paise, on)),
            move_share::FillTarget::TreatJar => {}
        }
    }
    for (goal, amount) in move_share::keep_shares(&p.budget).into_iter().filter(|(g, _)| !bought(g)) {
        want.push((goal, "keep".into(), amount, input.today));
    }
    want.sort();
    want_fills.sort();
    let same = want.len() == have.len() && want.iter().zip(&have).all(|(w, h)| w.0 == h.0 && w.1 == h.1 && w.2 == h.2);
    let same_fills = want_fills.len() == fills.len() && want_fills.iter().zip(&fills).all(|(w, h)| w.0 == h.0 && w.1 == h.1);
    if same && same_fills {
        return Ok(Some(false));
    }
    if mode == Mode::Look {
        return Ok(None);
    }
    if !same {
        goals::write_move_rows(conn, user_id, &key, &want, now).await?;
    }
    if !same_fills {
        super::treats::write_fills(conn, user_id, &key, &want_fills, now).await?;
    }
    Ok(Some(true))
}

/// Whether an auto-posting already moved the balance for the bank text `txn_id` (amount-only,
/// `signed`, dated `on`, on `account_id`): a posting of about that amount near that day, not yet
/// stood for by another bank text (the old `move_balance` rule). Only texts count: a hand entry or a
/// statement row never stood for a posting.
pub async fn posting_stands_for(conn: &mut SqliteConnection, user_id: &str, account_id: &str, txn_id: &str, signed: i64, on: &str) -> sqlx::Result<bool> {
    use crate::rules::money::autopost::tolerance;
    let first = "CASE p.source_kind WHEN 'income' THEN ?6 ELSE ?7 END";
    let window = "CASE p.source_kind WHEN 'income' THEN ?7 ELSE ?8 END";
    let posted: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM auto_postings p
          WHERE p.user_id = ?1 AND p.account_id = ?2 AND (p.amount_paise > 0) = (?3 > 0) AND abs(p.amount_paise - ?3) <= ?4
            AND abs(julianday(p.occurs_on) - julianday(?5)) <= {first}"
    )))
    .bind(user_id)
    .bind(account_id)
    .bind(signed)
    .bind(tolerance(signed))
    .bind(on)
    .bind(INCOME_WINDOW_DAYS)
    .bind(MATCH_WINDOW_DAYS)
    .fetch_one(&mut *conn)
    .await?;
    if posted == 0 {
        return Ok(false);
    }
    let taken: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM transactions t
          WHERE t.user_id = ?1 AND t.account_id = ?2 AND t.txn_id <> ?6 AND t.direction = CASE WHEN ?3 > 0 THEN 'credit' ELSE 'debit' END
            AND abs(t.amount_paise - abs(?3)) <= ?4
            AND t.source <> 'manual' AND t.raw_text IS NOT NULL AND t.dedupe_key NOT LIKE 'stmt:%'
            AND EXISTS (SELECT 1 FROM auto_postings p
                         WHERE p.user_id = t.user_id AND p.account_id = t.account_id AND (p.amount_paise > 0) = (?3 > 0)
                           AND abs(p.amount_paise - ?3) <= ?4
                           AND abs(julianday(p.occurs_on) - julianday(?5)) <= {window}
                           AND abs(julianday(p.occurs_on) - julianday(t.occurred_on)) <= {window})"
    )))
    .bind(user_id)
    .bind(account_id)
    .bind(signed)
    .bind(tolerance(signed))
    .bind(on)
    .bind(txn_id)
    .bind(INCOME_WINDOW_DAYS)
    .bind(MATCH_WINDOW_DAYS)
    .fetch_one(&mut *conn)
    .await?;
    Ok(taken < posted)
}

/// A test hook: while `ON`, every settling pass writes (a ₹0.01 contribution to the user's first
/// goal), so a settle never converges (S2-R46's cap).
#[cfg(test)]
pub(crate) mod never_settles {
    use std::cell::Cell;

    use sqlx::SqliteConnection;
    use time::OffsetDateTime;

    thread_local! {
        pub static ON: Cell<bool> = const { Cell::new(false) };
    }

    pub async fn pass(conn: &mut SqliteConnection, user_id: &str, now: OffsetDateTime) -> sqlx::Result<bool> {
        if !ON.with(Cell::get) {
            return Ok(false);
        }
        sqlx::query(
            "INSERT INTO goal_contributions (goal_id, amount_paise, on_day, created_at, note)
             SELECT goal_id, 1, ?2, ?3, 'never settles' FROM goals WHERE user_id = ?1 ORDER BY rowid LIMIT 1",
        )
        .bind(user_id)
        .bind(now.date().to_string())
        .bind(crate::time::to_rfc3339(now))
        .execute(conn)
        .await?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use time::macros::{date, datetime};

    use super::*;

    /// Auto-posting takes each (source, account, month) once: a month already posted on another
    /// day is not posted again, and every other due month is posted once, however many passes look.
    #[tokio::test]
    async fn a_month_already_posted_on_another_day_is_not_posted_again() {
        let db = crate::test_support::db().await;
        for sql in [
            "INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')",
            "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, balance_as_of, balance_source)
             VALUES ('h', 'u', 'HDFC', 'bank', 1000000, 1000000, 'spending', '2026-09-20T00:00:00Z', 'typed')",
            "INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at)
             VALUES ('inc', 'u', 'Salary', 100000, 5, 'h', '2026-01-01T00:00:00Z')",
            "INSERT INTO auto_postings (user_id, source_kind, source_id, account_id, occurs_on, label, amount_paise, created_at)
             VALUES ('u', 'income', 'inc', 'h', '2026-11-01', 'Salary', 100000, '2026-11-01T00:00:00Z')",
        ] {
            sqlx::query(sqlx::AssertSqlSafe(sql)).execute(&db).await.unwrap();
        }
        let (today, now) = (date!(2026 - 12 - 10), datetime!(2026-12-10 04:30:00 UTC));
        let mut tx = db.begin_with("BEGIN IMMEDIATE").await.unwrap();
        assert_eq!(auto_post(&mut tx, "u", today, now, 330, Mode::Look).await.map_err(|e| e.1).unwrap(), None, "October and December are due");
        assert_eq!(auto_post(&mut tx, "u", today, now, 330, Mode::Write).await.map_err(|e| e.1).unwrap(), Some(true));
        assert_eq!(auto_post(&mut tx, "u", today, now, 330, Mode::Look).await.map_err(|e| e.1).unwrap(), Some(false), "nothing is left");
        tx.commit().await.unwrap();
        let days: Vec<String> = sqlx::query_scalar("SELECT occurs_on FROM auto_postings WHERE source_id = 'inc' ORDER BY occurs_on").fetch_all(&db).await.unwrap();
        assert_eq!(days, ["2026-10-05", "2026-11-01", "2026-12-05"]);
    }

    /// S2-R46 / S2-R50: a settle that never converges (the test hook writes on every pass) stops
    /// after [`PASSES`] passes, its writes are committed, and the plan it returns is the one the
    /// database now gives.
    #[tokio::test]
    async fn settle_cap_commits_the_last_pass() {
        let db = crate::test_support::db().await;
        for sql in [
            "INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')",
            "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, balance_as_of, balance_source)
             VALUES ('k', 'u', 'Kotak', 'bank', 1000000, 1000000, 'reserve', '2026-12-01T00:00:00Z', 'typed')",
            "INSERT INTO goals (goal_id, user_id, name, kind, target_paise, priority, created_at, bucket) VALUES ('em', 'u', 'Emergency', 'emergency', 10000000, 1, '2026-01-01T00:00:00Z', 'needs')",
        ] {
            sqlx::query(sqlx::AssertSqlSafe(sql)).execute(&db).await.unwrap();
        }
        let (today, now) = (date!(2026 - 12 - 10), datetime!(2026-12-10 04:30:00 UTC));
        never_settles::ON.with(|on| on.set(true));
        let mut tx = db.begin_with("BEGIN IMMEDIATE").await.unwrap();
        let s = settled(&mut tx, "u", today, now, 330, Mode::Write).await.map_err(|e| e.1).unwrap().unwrap();
        tx.commit().await.unwrap();
        never_settles::ON.with(|on| on.set(false));
        assert!(s.wrote);
        let passes: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM goal_contributions WHERE goal_id = 'em' AND note = 'never settles'").fetch_one(&db).await.unwrap();
        assert_eq!(passes, PASSES as i64, "stopped after the cap, every pass committed");
        let mut conn = db.acquire().await.unwrap();
        let fresh = plan(&load_input(&mut conn, "u", today, 330).await.map_err(|e| e.1).unwrap());
        assert_eq!(serde_json::to_value(&s.plan).unwrap(), serde_json::to_value(&fresh).unwrap(), "the returned plan is the database's");
        let em = fresh.budget.goals.iter().find(|g| g.id == "em").unwrap();
        assert_eq!(em.saved_paise, PASSES as i64, "the last pass's write is in it");
    }
}
