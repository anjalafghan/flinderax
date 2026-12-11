//! The links between "I moved" taps and the bank rows, worked out again from the facts after every
//! write (S3-R6): a bank row arriving (a text, a statement), a tap recorded, undone or shrunk ("I
//! moved less"), a credit's purpose set.
//!
//! [`relink`] reads the taps around the days written and the reserve's credits and the spending
//! account's debits around them, pairs credits with debits (the pairs joy already made stay; then
//! each credit takes the closest debit of its amount within `MATCH_DAYS`), and asks the pure
//! [`crate::rules::money::tap_cover::cover`] which tap takes what of which row. Then it stores exactly
//! that:
//!
//! - a tap whose one row shows all of it is linked to that row (`moves.to_txn_id` / `from_txn_id`);
//!   otherwise each of its shares is a zero-amount cover row (`tap_id`) with the share in
//!   `covered_paise`, and the tap is linked to its first rows;
//! - what of a pair no tap takes is its own allocation (`source = 'bank'` moves, savings first,
//!   then card money); a credit alone keeps what no tap takes unclaimed until its debit (S3-R5);
//! - each tap's own balance moves (`<tap>:from`, `<tap>:to`) stand for what it still stands for
//!   that the bank has not shown on that side (S2-R20); a statement row, which moves no balance
//!   itself, gets the tap's share of it as a move dated on its day (`<tap>:to:<txn>`), so a closing
//!   figure later than it already has it (R17).
//!
//! A take back's "I moved it" (F-C4: `kind = 'take_back'`, reserve → spending) is a tap the other way
//! and is worked the same: its rows are a reserve debit and a spending credit (a credit alone only for
//! exactly a tap's amount), and what of them it does not take is nobody's allocation.
//!
//! Nothing else is touched: a credit the person gave a purpose to (`transfer_confirmed_at`) keeps its
//! moves, and its links count as what its taps have seen already; a row a tap outside the days
//! worked holds keeps that part; a credit whose moves no tap touched, before or after, is rewritten
//! only when it (or its debit) is one of the rows being written.

use std::collections::{HashMap, HashSet};

use sqlx::SqliteConnection;
use time::{Date, Duration, OffsetDateTime};

use crate::{
    db::ledger,
    http::error::AppError,
    rules::{
        dates::parse_ymd_prefix,
        money::{
            questions::QUESTION_DAYS,
            tap_cover::{self, cover},
            transfers::{could_be_own_money, MATCH_DAYS},
        },
    },
    time::to_rfc3339,
};

use super::{
    cards::local_day_of,
    transfers::{insert_bank_moves, mark_transfer, BankLink, Ctx, Row},
};

/// A tap being worked.
struct TapFact {
    id: String,
    amount: i64,
    from: String,
    to: String,
    day: Date,
    /// When it was recorded, then its rowid (S3-R10).
    order: String,
    kind: String,
    key: String,
    to_txn: Option<String>,
    from_txn: Option<String>,
    /// A take back's "I moved it" (F-C4): from the reserve back to the spending account.
    back: bool,
}

/// A move as the working needs it.
#[derive(Clone)]
struct MoveFact {
    move_id: String,
    source: String,
    tap_id: Option<String>,
    to_txn: Option<String>,
    from_txn: Option<String>,
    amount: i64,
    covered: Option<i64>,
    mode: String,
}

type RowTuple = (String, String, String, String, i64, String, String, bool, Option<String>, Option<String>, String, bool, bool, bool, bool, i64);

/// A bank row, with whether the person settled it themselves (a purpose given) and whether a
/// "Moved to HDFC" answer landed on it.
struct Seen {
    row: Row,
    /// When it was stored, then its rowid (S3-R10: ties never break by id).
    order: String,
    confirmed: bool,
    landed: bool,
    /// A reserve debit some answer explains: never a take back's.
    answered: bool,
}

/// Works the links out again for the days `lo..=hi` (see the module docs). `trigger` are the rows
/// being written (their own allocation is worked out even when no tap touches them). Returns the
/// rows a tap holds now.
pub async fn relink(conn: &mut SqliteConnection, ctx: &mut Ctx, user_id: &str, lo: Date, hi: Date, trigger: &[String], now: OffsetDateTime) -> Result<HashSet<String>, AppError> {
    let offset = ctx.offset_minutes();
    let taps = load_taps(conn, ctx, user_id, lo - Duration::days(QUESTION_DAYS), hi + Duration::days(MATCH_DAYS)).await?;
    let first = taps.iter().map(|t| t.day - Duration::days(MATCH_DAYS)).min().map_or(lo, |d| d.min(lo));
    let last = taps.iter().map(|t| t.day + Duration::days(QUESTION_DAYS)).max().map_or(hi, |d| d.max(hi));
    let seen = load_rows(conn, user_id, first - Duration::days(MATCH_DAYS), last + Duration::days(MATCH_DAYS)).await?;
    let by_id: HashMap<&str, &Seen> = seen.iter().map(|s| (s.row.txn_id.as_str(), s)).collect();
    let moves = load_moves(conn, user_id, first - Duration::days(MATCH_DAYS), last + Duration::days(MATCH_DAYS)).await?;
    let in_set: HashSet<&str> = taps.iter().map(|t| t.id.as_str()).collect();
    let amount_of = |txn: &str| by_id.get(txn).map(|s| s.row.amount);

    // A credit the person gave a purpose to stays as it is, and so does the debit paired with it.
    let mut frozen: HashSet<String> = seen.iter().filter(|s| s.confirmed).map(|s| s.row.txn_id.clone()).collect();
    for m in &moves {
        if let (Some(to), Some(from)) = (&m.to_txn, &m.from_txn)
            && frozen.contains(to)
        {
            frozen.insert(from.clone());
        }
    }

    // What taps outside this working hold of each row, and what the taps in it have seen through
    // frozen rows: a cover row's share (all of the row when it has none), else the tap's own link.
    let mut held: HashMap<String, i64> = HashMap::new();
    let mut held_tap: HashMap<String, (i64, i64)> = HashMap::new();
    let covered_rows: HashSet<(&str, &str)> =
        moves.iter().filter_map(|m| m.tap_id.as_deref().map(|t| (t, m))).flat_map(|(t, m)| m.to_txn.iter().chain(m.from_txn.iter()).map(move |x| (t, x.as_str()))).collect();
    for m in &moves {
        let (tap, share_of): (&str, Box<dyn Fn(i64) -> i64>) = match (&m.tap_id, m.source.as_str()) {
            (Some(t), _) => {
                let c = m.covered;
                (t.as_str(), Box::new(move |whole: i64| c.unwrap_or(whole)))
            }
            (None, "tap") if m.mode == "moved" => {
                let a = m.amount;
                (m.move_id.as_str(), Box::new(move |whole: i64| a.min(whole)))
            }
            _ => continue,
        };
        let own_link = m.tap_id.is_none();
        for (txn, side) in [(&m.to_txn, 1), (&m.from_txn, 0)] {
            let Some(txn) = txn else { continue };
            if own_link && covered_rows.contains(&(tap, txn.as_str())) {
                continue;
            }
            let Some(whole) = amount_of(txn) else { continue };
            let share = share_of(whole);
            if in_set.contains(tap) {
                if frozen.contains(txn) {
                    let e = held_tap.entry(tap.to_string()).or_default();
                    if side == 0 { e.0 += share } else { e.1 += share }
                }
            } else {
                *held.entry(txn.clone()).or_default() += share;
            }
        }
    }

    // The rows that can be a tap's, and the pairs.
    let credits: Vec<&Seen> = seen
        .iter()
        .filter(|s| s.row.role == "reserve" && s.row.direction == "credit" && !frozen.contains(&s.row.txn_id) && !s.landed && !s.row.ruled_out() && could_be_own_money(&s.row.category, s.row.text.as_deref()))
        .collect();
    let debits: Vec<&Seen> = seen.iter().filter(|s| s.row.role == "spending" && s.row.direction == "debit" && !frozen.contains(&s.row.txn_id) && !s.row.atm() && !s.row.ruled_out()).collect();
    let mut paired = pair(&credits, &debits, &moves);
    // F-C4: a take back's move runs the other way, from the reserve to the spending account. Its rows
    // are a spending credit and a reserve debit, worked the same way; only while such a tap is around
    // (otherwise nothing here changes). A spending credit alone is a take back's only for exactly a
    // tap's amount (HDFC sees many small credits); a reserve debit alone as a spending debit is.
    let back_amounts: HashSet<i64> = taps.iter().filter(|t| t.back).map(|t| t.amount).collect();
    let (back_credits, back_debits): (Vec<&Seen>, Vec<&Seen>) = if back_amounts.is_empty() {
        (Vec::new(), Vec::new())
    } else {
        (
            seen.iter()
                .filter(|s| s.row.role == "spending" && s.row.direction == "credit" && !frozen.contains(&s.row.txn_id) && !s.landed && !s.row.ruled_out() && could_be_own_money(&s.row.category, s.row.text.as_deref()))
                .collect(),
            seen.iter().filter(|s| s.row.role == "reserve" && s.row.direction == "debit" && !frozen.contains(&s.row.txn_id) && !s.answered && !s.row.atm() && !s.row.ruled_out()).collect(),
        )
    };
    let back_paired = pair(&back_credits, &back_debits, &moves);
    let back_rows: HashSet<String> = back_credits.iter().chain(&back_debits).map(|s| s.row.txn_id.clone()).collect();
    paired.extend(back_paired);
    let partner: HashMap<&str, &str> = paired.iter().map(|(c, d)| (d.as_str(), c.as_str())).collect();
    let mut rows: Vec<tap_cover::Row> = Vec::new();
    for c in &credits {
        let debit = paired.get(&c.row.txn_id).and_then(|d| by_id.get(d.as_str()));
        rows.push(tap_cover::Row {
            id: c.row.txn_id.clone(),
            to: Some(c.row.account_id.clone()),
            from: debit.map(|d| d.row.account_id.clone()),
            day: c.row.on,
            order: c.order.clone(),
            amount: c.row.amount,
            held: held.get(&c.row.txn_id).copied().unwrap_or(0),
        });
    }
    for c in &back_credits {
        let debit = paired.get(&c.row.txn_id).and_then(|d| by_id.get(d.as_str()));
        if debit.is_none() && !back_amounts.contains(&c.row.amount) {
            continue;
        }
        rows.push(tap_cover::Row {
            id: c.row.txn_id.clone(),
            to: Some(c.row.account_id.clone()),
            from: debit.map(|d| d.row.account_id.clone()),
            day: c.row.on,
            order: c.order.clone(),
            amount: c.row.amount,
            held: held.get(&c.row.txn_id).copied().unwrap_or(0),
        });
    }
    for d in debits.iter().chain(&back_debits) {
        // A debit alone is a tap's only when it says it went to oneself.
        if partner.contains_key(d.row.txn_id.as_str()) || !(d.row.could_be_transfer_out() && (d.row.says_self() || d.row.category == "transfer")) {
            continue;
        }
        rows.push(tap_cover::Row {
            id: d.row.txn_id.clone(),
            to: None,
            from: Some(d.row.account_id.clone()),
            day: d.row.on,
            order: d.order.clone(),
            amount: d.row.amount,
            held: held.get(&d.row.txn_id).copied().unwrap_or(0),
        });
    }
    let pure_taps: Vec<tap_cover::Tap> = taps
        .iter()
        .map(|t| {
            let (hf, ht) = held_tap.get(&t.id).copied().unwrap_or_default();
            tap_cover::Tap { id: t.id.clone(), day: t.day, order: t.order.clone(), amount: t.amount, from: t.from.clone(), to: t.to.clone(), held_from: hf, held_to: ht }
        })
        .collect();
    let shares = cover(&pure_taps, &rows);
    let row_of: HashMap<&str, &tap_cover::Row> = rows.iter().map(|r| (r.id.as_str(), r)).collect();
    // The bank rows of a pure row: (credit, debit).
    let txns_of = |r: &tap_cover::Row| -> (Option<String>, Option<String>) {
        if r.to.is_some() { (Some(r.id.clone()), paired.get(&r.id).cloned()) } else { (None, Some(r.id.clone())) }
    };

    // Rows some tap of this working touched before.
    let mut touched: HashSet<String> = HashSet::new();
    for m in &moves {
        let tap = m.tap_id.as_deref().unwrap_or(&m.move_id);
        if in_set.contains(tap) && (m.tap_id.is_some() || m.source == "tap") {
            touched.extend(m.to_txn.iter().chain(m.from_txn.iter()).cloned());
        }
    }
    let mut held_now: HashSet<String> = HashSet::new();
    for s in &shares {
        if let Some(r) = row_of.get(s.row.as_str()) {
            let (c, d) = txns_of(r);
            held_now.extend(c.into_iter().chain(d));
        }
    }

    // 1. Each tap's links.
    for t in &taps {
        let mine: Vec<&tap_cover::Share> = shares.iter().filter(|s| s.tap == t.id).collect();
        let mut mine: Vec<(&tap_cover::Row, i64)> = mine.iter().filter_map(|s| row_of.get(s.row.as_str()).map(|r| (*r, s.paise))).collect();
        mine.sort_by(|a, b| (a.0.day, &a.0.order, &a.0.id).cmp(&(b.0.day, &b.0.order, &b.0.id)));
        let keeps_frozen = held_tap.contains_key(&t.id);
        // The cover rows this working writes (`moved`); anything else naming the tap is left alone.
        let current: Vec<&MoveFact> = moves.iter().filter(|m| m.tap_id.as_deref() == Some(&t.id) && m.mode == "moved").collect();
        let thawed: Vec<&&MoveFact> = current.iter().filter(|m| !m.to_txn.iter().chain(m.from_txn.iter()).any(|x| frozen.contains(x))).collect();
        let direct = !keeps_frozen && mine.len() == 1 && mine[0].1 == t.amount;
        // Desired cover rows: (to, from, share).
        let mut want: Vec<(Option<String>, Option<String>, i64)> = if direct { Vec::new() } else { mine.iter().map(|(r, p)| { let (c, d) = txns_of(r); (c, d, *p) }).collect() };
        let mut have: Vec<(Option<String>, Option<String>, i64)> = thawed
            .iter()
            .map(|m| {
                let whole = m.to_txn.as_deref().or(m.from_txn.as_deref()).and_then(amount_of).unwrap_or(0);
                (m.to_txn.clone(), m.from_txn.clone(), m.covered.unwrap_or(whole))
            })
            .collect();
        want.sort();
        have.sort();
        if want != have {
            for m in &thawed {
                sqlx::query("DELETE FROM moves WHERE move_id = ?").bind(&m.move_id).execute(&mut *conn).await?;
            }
            for (to, from, share) in &want {
                sqlx::query(
                    "INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, from_account_id, to_account_id, created_at, source, to_txn_id, from_txn_id, tap_id, covered_paise)
                     VALUES (?, ?, ?, ?, 0, 'moved', ?, ?, ?, 'bank', ?, ?, ?, ?)",
                )
                .bind(nanoid::nanoid!())
                .bind(user_id)
                .bind(&t.kind)
                .bind(&t.key)
                .bind(&t.from)
                .bind(&t.to)
                .bind(to_rfc3339(now))
                .bind(to)
                .bind(from)
                .bind(&t.id)
                .bind(share)
                .execute(&mut *conn)
                .await?;
            }
        }
        if !keeps_frozen {
            let link_to = mine.iter().find_map(|(r, _)| txns_of(r).0);
            let link_from = mine.iter().find_map(|(r, _)| txns_of(r).1);
            if (link_to.as_ref(), link_from.as_ref()) != (t.to_txn.as_ref(), t.from_txn.as_ref()) {
                sqlx::query("UPDATE moves SET to_txn_id = ?, from_txn_id = ? WHERE move_id = ?").bind(&link_to).bind(&link_from).bind(&t.id).execute(&mut *conn).await?;
            }
        }
        for (r, _) in &mine {
            let (c, d) = txns_of(r);
            for id in c.iter().chain(d.iter()) {
                mark_transfer(conn, user_id, id).await?;
            }
        }
    }

    // 2. What of each pair no tap takes is its own allocation.
    // A take back's rows the tap does not take are nobody's allocation (the reserve debit stays a
    // question).
    for r in rows.iter().filter(|r| r.to.is_some() && !back_rows.contains(&r.id)) {
        let (Some(credit), debit) = txns_of(r) else { continue };
        let writable = touched.contains(&credit)
            || held_now.contains(&credit)
            || trigger.contains(&credit)
            || debit.as_ref().is_some_and(|d| touched.contains(d) || trigger.contains(d));
        if !writable {
            continue;
        }
        let want = if debit.is_some() { tap_cover::own(r, &shares) } else { 0 };
        let bank: Vec<&MoveFact> = moves.iter().filter(|m| m.source == "bank" && m.tap_id.is_none() && m.to_txn.as_deref() == Some(credit.as_str())).collect();
        let have: i64 = bank.iter().map(|m| m.amount).sum();
        let have_from = bank.iter().find_map(|m| m.from_txn.clone());
        if have == want && (want == 0 || have_from == debit) {
            continue;
        }
        super::transfer_cover::drop_bank_moves(conn, Some(&mut *ctx), user_id, &credit).await?;
        if want > 0
            && let (Some(c), Some(d)) = (by_id.get(credit.as_str()), debit.as_deref().and_then(|d| by_id.get(d)))
        {
            let pieces = ctx.pieces(want, c.row.on, None);
            let link = BankLink { from_account: Some(&d.row.account_id), to_account: &c.row.account_id, to_txn: &c.row.txn_id, from_txn: Some(&d.row.txn_id) };
            let at = if ctx.date_by_row { stored_at(&c.row.created_at).max(stored_at(&d.row.created_at)).min(now) } else { now };
            insert_bank_moves(conn, user_id, &pieces, &link, at).await?;
            mark_transfer(conn, user_id, &c.row.txn_id).await?;
            mark_transfer(conn, user_id, &d.row.txn_id).await?;
        }
    }

    // 3. Each tap's own balance moves stand for what the bank has not shown of it.
    for t in &taps {
        let p = pure_taps.iter().find(|p| p.id == t.id).expect("each tap is worked");
        let (from, to) = tap_cover::seen(p, &rows, &shares);
        let stands = tap_cover::stands(t.amount, from, to);
        let has_from = ledger::set_move(conn, &format!("{}:from", t.id), -(stands - from).max(0)).await?;
        let has_to = ledger::set_move(conn, &format!("{}:to", t.id), (stands - to).max(0)).await?;
        // A statement row moves no balance itself: the tap's share of it moves as of its day.
        let mut want: HashMap<String, (String, i64, String, String, Option<String>)> = HashMap::new();
        for s in shares.iter().filter(|s| s.tap == t.id) {
            let Some(r) = row_of.get(s.row.as_str()) else { continue };
            let (c, d) = txns_of(r);
            for (txn, side, has, sign) in [(c, "to", has_to, 1), (d, "from", has_from, -1)] {
                let Some(txn) = txn else { continue };
                let Some(x) = by_id.get(txn.as_str()) else { continue };
                if !has || !x.row.statement {
                    continue;
                }
                want.insert(format!("{}:{side}:{txn}", t.id), (x.row.account_id.clone(), sign * s.paise, x.row.instant(offset), x.row.created_at.clone(), Some(txn.clone())));
            }
        }
        let mut stale: Vec<(String, i64)> = ledger::moves_named(conn, &format!("{}:to:", t.id)).await?;
        stale.extend(ledger::moves_named(conn, &format!("{}:from:", t.id)).await?);
        for (id, amount) in stale {
            match want.remove(&id) {
                Some((_, signed, ..)) if signed == amount => {}
                Some((_, signed, ..)) => {
                    ledger::set_move(conn, &id, signed).await?;
                }
                None => {
                    ledger::remove_move(conn, &id).await?;
                }
            }
        }
        for (id, (account, signed, at, created, txn)) in want {
            let created = OffsetDateTime::parse(&created, &time::format_description::well_known::Rfc3339).unwrap_or(OffsetDateTime::UNIX_EPOCH);
            ledger::add_move_as(conn, &id, &account, signed, &at, txn.as_deref(), created).await?;
        }
    }
    Ok(held_now)
}

/// The import's one working of every tap (S3-R11): for each user, each day a spending → reserve
/// tap was made on, the links worked out again, with a pair's own moves dated when the pair was
/// in. Returns how many taps there were.
pub async fn relink_imported(conn: &mut SqliteConnection, today: Date, offset_minutes: i64, now: OffsetDateTime) -> Result<u64, AppError> {
    let taps: Vec<(String, String)> = sqlx::query_as(
        "SELECT m.user_id, m.created_at FROM moves m JOIN accounts f ON f.account_id = m.from_account_id JOIN accounts r ON r.account_id = m.to_account_id
          WHERE m.source = 'tap' AND m.mode = 'moved' AND m.tap_id IS NULL AND m.amount_paise > 0 AND f.role = 'spending' AND r.role = 'reserve'
          ORDER BY m.user_id, m.created_at, m.rowid",
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut by_user: Vec<(String, Vec<Date>)> = Vec::new();
    for (user, at) in &taps {
        let Some(day) = local_day_of(at, offset_minutes) else { continue };
        match by_user.last_mut() {
            Some((u, days)) if u == user => {
                if !days.contains(&day) {
                    days.push(day);
                }
            }
            _ => by_user.push((user.clone(), vec![day])),
        }
    }
    for (user, days) in by_user {
        for day in days {
            let mut ctx = Ctx::load(&mut *conn, &user, today, offset_minutes).await?;
            ctx.date_by_row = true;
            relink(conn, &mut ctx, &user, day, day, &[], now).await?;
        }
    }
    Ok(taps.len() as u64)
}

/// [`relink`] over the days `days` span (none: nothing to do), with what is open loaded fresh: for a
/// row re-filed or re-categorised (S3-R8), which may now be, or no longer be, a tap's.
pub async fn relink_days(
    conn: &mut SqliteConnection,
    user_id: &str,
    days: impl Iterator<Item = Date>,
    rows: &[String],
    today: Date,
    offset_minutes: i64,
    now: OffsetDateTime,
) -> Result<(), AppError> {
    let days: Vec<Date> = days.collect();
    let (Some(lo), Some(hi)) = (days.iter().min().copied(), days.iter().max().copied()) else { return Ok(()) };
    let mut ctx = Ctx::load(&mut *conn, user_id, today, offset_minutes).await?;
    relink(conn, &mut ctx, user_id, lo, hi, rows, now).await?;
    Ok(())
}

/// When a row was stored (`now`'s epoch if unreadable).
fn stored_at(created_at: &str) -> OffsetDateTime {
    OffsetDateTime::parse(created_at, &time::format_description::well_known::Rfc3339).unwrap_or(OffsetDateTime::UNIX_EPOCH)
}

/// The order of a row or tap within its day: when it was stored, then its rowid (S3-R10).
fn in_order(created_at: &str, rowid: i64) -> String {
    format!("{created_at}#{rowid:012}")
}

/// Records the `moved` "I moved" tap `m` (it has both accounts): the move, its two balance moves
/// named after it (`<move_id>:from` / `:to`, as of when it was made), then the links around today
/// worked out again, so whatever the bank has already shown takes its place. `/api/moves/record`
/// and a take back's "I moved it" (F-C4) both record through here.
pub async fn record_tap(conn: &mut SqliteConnection, m: &super::moves::NewMove<'_>, today: Date, offset_minutes: i64, now: OffsetDateTime) -> Result<(), AppError> {
    let (Some(from), Some(to)) = (m.from_account_id, m.to_account_id) else { return Err(crate::http::error::bad_request("a move needs from_account_id and to_account_id")) };
    super::moves::insert_move(conn, m).await?;
    ledger::add_move_as(conn, &format!("{}:from", m.move_id), from, -m.amount_paise, m.created_at, None, now).await?;
    ledger::add_move_as(conn, &format!("{}:to", m.move_id), to, m.amount_paise, m.created_at, None, now).await?;
    let mut ctx = Ctx::load(conn, m.user_id, today, offset_minutes).await?;
    relink(conn, &mut ctx, m.user_id, today, today, &[], now).await?;
    Ok(())
}

/// The day an "I moved" tap was tapped on (local), if it is one.
pub async fn tap_day(conn: &mut SqliteConnection, move_id: &str, offset_minutes: i64) -> Result<Option<Date>, AppError> {
    let at: Option<String> = sqlx::query_scalar("SELECT created_at FROM moves WHERE move_id = ?").bind(move_id).fetch_optional(&mut *conn).await?;
    Ok(at.and_then(|a| local_day_of(&a, offset_minutes)))
}

/// The user's taps from a spending account into a reserve, and take backs' moves back from a reserve
/// to a spending account (F-C4), tapped `lo..=hi` (local days).
async fn load_taps(conn: &mut SqliteConnection, ctx: &Ctx, user_id: &str, lo: Date, hi: Date) -> Result<Vec<TapFact>, AppError> {
    type TapTuple = (String, i64, String, String, String, String, String, Option<String>, Option<String>, i64);
    let rows: Vec<TapTuple> = sqlx::query_as(
        "SELECT m.move_id, m.amount_paise, m.from_account_id, m.to_account_id, m.created_at, m.kind, m.move_key, m.to_txn_id, m.from_txn_id, m.rowid
           FROM moves m JOIN accounts f ON f.account_id = m.from_account_id JOIN accounts r ON r.account_id = m.to_account_id
          WHERE m.user_id = ?1 AND m.source = 'tap' AND m.mode = 'moved' AND m.tap_id IS NULL AND m.amount_paise > 0
            AND ((f.role = 'spending' AND r.role = 'reserve') OR (m.kind = 'take_back' AND f.role = 'reserve' AND r.role = 'spending'))
            AND date(m.created_at, ?2) >= ?3 AND date(m.created_at, ?2) <= ?4
          ORDER BY m.created_at, m.rowid",
    )
    .bind(user_id)
    .bind(ctx.local())
    .bind(lo.to_string())
    .bind(hi.to_string())
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, amount, from, to, created_at, kind, key, to_txn, from_txn, rowid)| {
            let day = local_day_of(&created_at, ctx.offset_minutes())?;
            let back = kind == "take_back";
            Some(TapFact { id, amount, from, to, day, order: in_order(&created_at, rowid), kind, key, to_txn, from_txn, back })
        })
        .collect())
}

/// The reserves' and the spending accounts' rows dated `lo..=hi` (credits and debits: a take back's
/// move runs the other way).
async fn load_rows(conn: &mut SqliteConnection, user_id: &str, lo: Date, hi: Date) -> Result<Vec<Seen>, AppError> {
    let rows: Vec<RowTuple> = sqlx::query_as(
        "SELECT t.txn_id, t.account_id, a.role, t.direction, t.amount_paise, t.occurred_on, t.category, t.category_locked, t.raw_text,
                t.occurred_time, t.created_at, t.dedupe_key LIKE 'stmt:%', t.transfer_confirmed_at IS NOT NULL,
                EXISTS (SELECT 1 FROM reserve_answers r WHERE r.landed_txn_id = t.txn_id),
                EXISTS (SELECT 1 FROM reserve_answers r WHERE r.txn_id = t.txn_id), t.rowid
           FROM transactions t JOIN accounts a ON a.account_id = t.account_id
          WHERE t.user_id = ? AND a.locked = 0 AND t.occurred_on >= ? AND t.occurred_on < ? AND a.role IN ('reserve', 'spending')
          ORDER BY t.occurred_on, t.created_at, t.rowid",
    )
    .bind(user_id)
    .bind(lo.to_string())
    .bind((hi + Duration::days(1)).to_string())
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(txn_id, account_id, role, direction, amount, on, category, locked, text, time, created_at, statement, confirmed, landed, answered, rowid)| {
            let order = in_order(&created_at, rowid);
            let row = Row { txn_id, account_id, role, direction, amount, on: parse_ymd_prefix(&on)?, category, locked, text, time, created_at, statement };
            Some(Seen { row, order, confirmed, landed, answered })
        })
        .collect())
}

/// The moves linked to a bank row dated `lo..=hi`.
async fn load_moves(conn: &mut SqliteConnection, user_id: &str, lo: Date, hi: Date) -> Result<Vec<MoveFact>, AppError> {
    type MoveTuple = (String, String, Option<String>, Option<String>, Option<String>, i64, Option<i64>, String);
    let rows: Vec<MoveTuple> = sqlx::query_as(
        "WITH rows AS (SELECT txn_id FROM transactions WHERE user_id = ?1 AND occurred_on >= ?2 AND occurred_on < ?3)
         SELECT move_id, source, tap_id, to_txn_id, from_txn_id, amount_paise, covered_paise, mode FROM moves
          WHERE user_id = ?1 AND (to_txn_id IN (SELECT txn_id FROM rows) OR from_txn_id IN (SELECT txn_id FROM rows)) ORDER BY rowid",
    )
    .bind(user_id)
    .bind(lo.to_string())
    .bind((hi + Duration::days(1)).to_string())
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(move_id, source, tap_id, to_txn, from_txn, amount, covered, mode)| MoveFact { move_id, source, tap_id, to_txn, from_txn, amount, covered, mode })
        .collect())
}

/// Credit → the debit it pairs with: the pairs the moves already record (same amount, within
/// `MATCH_DAYS`), then each credit, in order, the closest debit of its amount within `MATCH_DAYS`
/// that no credit has.
fn pair(credits: &[&Seen], debits: &[&Seen], moves: &[MoveFact]) -> HashMap<String, String> {
    let credit: HashMap<&str, &Row> = credits.iter().map(|s| (s.row.txn_id.as_str(), &s.row)).collect();
    let debit: HashMap<&str, &Row> = debits.iter().map(|s| (s.row.txn_id.as_str(), &s.row)).collect();
    let near = |c: &Row, d: &Row| c.amount == d.amount && (c.on - d.on).whole_days().abs() <= MATCH_DAYS;
    let mut out: HashMap<String, String> = HashMap::new();
    let mut taken: HashSet<String> = HashSet::new();
    for m in moves {
        if let (Some(c), Some(d)) = (m.to_txn.as_deref(), m.from_txn.as_deref())
            && let (Some(cr), Some(dr)) = (credit.get(c), debit.get(d))
            && near(cr, dr)
            && !out.contains_key(c)
            && !taken.contains(d)
        {
            out.insert(c.to_string(), d.to_string());
            taken.insert(d.to_string());
        }
    }
    for c in credits {
        if out.contains_key(&c.row.txn_id) {
            continue;
        }
        let best = debits
            .iter()
            .filter(|d| !taken.contains(&d.row.txn_id) && near(&c.row, &d.row))
            .min_by(|a, b| ((a.row.on - c.row.on).whole_days().abs(), &a.order).cmp(&((b.row.on - c.row.on).whole_days().abs(), &b.order)));
        if let Some(d) = best {
            out.insert(c.row.txn_id.clone(), d.row.txn_id.clone());
            taken.insert(d.row.txn_id.clone());
        }
    }
    out
}
