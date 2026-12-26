//! "Was this one date?" (money-first cutover, Task 3, D5–D7), under `/api/dates`:
//!
//! * `GET /groups` → [`GroupsOut`]: the caller's own unlinked, unskipped Dates payments of the last
//!   60 days, in groups of one day or two days in a row, each with the caller's card payments of a
//!   going-out kind on those days (offered unticked) and the eligible kept or planned dates that
//!   the caller may see (never one sealed as a surprise for them).
//! * `POST /groups/confirm` [`ConfirmGroup`] → [`ConfirmOut`]: exactly one of `history_id` (a kept
//!   date, through `open_row`: 403 for one sealed for the caller, 404 for one not theirs or
//!   cancelled) or `title` + `on` (a new hand-marked date, `keep_custom_in`); every payment named is
//!   linked (`link_txn`). A hand-typed card row and its bank text (one payment, `twins`) are
//!   never both left on the date: 422 (M-1); `GET` marks them with `twin_of`. All or nothing, in one `BEGIN IMMEDIATE` (`begin_write_settled` …
//!   `finish_write`): a payment not the caller's own debit is 404, one already paying for another
//!   date 409, one too far from the date's day 422, and any refusal leaves no slip and no link.
//! * `POST /groups/skip` [`SkipGroup`] → [`SkipOut`]: "not one date"; the payments are not offered
//!   again.
//!
//! Only the caller's own payments are ever read or linked; the partner's are theirs. Every POST
//! honours `Idempotency-Key` (the auth layer's).

use axum::{
    extract::State,
    http::StatusCode,
    routing::{get, post},
    Extension, Json, Router,
};
use serde::{Deserialize, Serialize};
use time::{Date, Duration};

use super::{history::open_row, Joy};
use crate::{
    http::money::{begin_write_settled, finish_write},
    jar::{
        common::{not_found, unprocessable, AppError, User},
        db::{
            self,
            date_groups::{self as store, GroupDate, GroupTxn},
            LinkOutcome,
        },
    },
    rules::{
        date_groups::{check_ids, default_title, twins, windows, within_reach, BodyRefusal, TwinKey, DAYS_AFTER, DAYS_BEFORE, LOOKBACK_DAYS},
        dates::{fmt_ymd, parse_ymd},
    },
    state::AppState,
    time::to_rfc3339,
};

/// `GET /groups`.
#[derive(Debug, Serialize, ts_rs::TS)]
pub struct GroupsOut {
    pub groups: Vec<DateGroup>,
}

/// Payments on one day or two days in a row that may have been one date.
#[derive(Debug, Serialize, ts_rs::TS)]
pub struct DateGroup {
    /// `YYYY-MM-DD`.
    pub first_day: String,
    pub last_day: String,
    /// The name a new date gets unless one is typed ("A date on 12–13 Dec").
    pub title: String,
    /// The Dates payments (offered ticked).
    pub rows: Vec<GroupTxn>,
    /// Card payments of a going-out kind on these days (offered unticked).
    pub card_rows: Vec<GroupTxn>,
    /// Kept or planned dates on these days.
    pub dates: Vec<GroupDate>,
    /// Other eligible dates, offered only for explicit selection.
    pub other_dates: Vec<GroupDate>,
    /// The sum of `rows`.
    pub total_paise: i64,
}

/// `POST /groups/confirm`: exactly one of `history_id` or `title` (with `on`).
#[derive(Debug, Deserialize, ts_rs::TS)]
pub struct ConfirmGroup {
    pub txn_ids: Vec<String>,
    #[serde(default)]
    #[ts(optional)]
    pub history_id: Option<i64>,
    #[serde(default)]
    #[ts(optional)]
    pub title: Option<String>,
    /// `YYYY-MM-DD`, today or before.
    #[serde(default)]
    #[ts(optional)]
    pub on: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub place: Option<String>,
}

#[derive(Debug, Serialize, ts_rs::TS)]
pub struct ConfirmOut {
    pub history_id: i64,
    /// The date's real cost after the confirm.
    pub total_paise: i64,
    /// Payments newly linked by this confirm (a repeat on the same date links none).
    pub linked: usize,
    /// The cost someone had typed for the kept date, now replaced by its payments (F-I14).
    pub replaced_cost_paise: Option<i64>,
}

/// `POST /groups/skip`.
#[derive(Debug, Deserialize, ts_rs::TS)]
pub struct SkipGroup {
    pub txn_ids: Vec<String>,
}

#[derive(Debug, Serialize, ts_rs::TS)]
pub struct SkipOut {
    pub skipped: usize,
}

const MAX_TEXT: usize = 80;

/// The refusal when a confirm would link one payment twice (M-1).
const TWINS: &str = "One of these card payments was typed by hand and also came by bank text: it is one payment. Tick only one of the two.";

fn conflict() -> AppError {
    AppError(StatusCode::CONFLICT, "That payment is already linked to another date.".into())
}

fn no_txn() -> AppError {
    not_found("No such transaction")
}

fn no_date() -> AppError {
    not_found("That date isn't here.")
}

fn refused(r: BodyRefusal) -> AppError {
    unprocessable(r.message())
}

/// `GET /groups`
pub async fn list(State(s): State<AppState>, Extension((user_id, _)): User, j: Joy) -> Result<Json<GroupsOut>, AppError> {
    let today = s.today();
    let (since, until) = (fmt_ymd(today - Duration::days(LOOKBACK_DAYS)), fmt_ymd(today));
    let sealed = db::sealed_ids(&s.db, &j.couple, Some(j.who)).await?;
    let mut conn = s.db.acquire().await?;
    let rows = store::dates_rows(&mut conn, &user_id, &since, &until).await?;
    let mut days: Vec<Date> = rows.iter().filter_map(|r| parse_ymd(&r.day)).collect();
    days.sort();
    days.dedup();
    let wins = windows(&days);
    let (Some(first), Some(last)) = (wins.first(), wins.last()) else { return Ok(Json(GroupsOut { groups: Vec::new() })) };
    let cards = store::card_rows(&mut conn, &user_id, &fmt_ymd(first.0), &fmt_ymd(last.1)).await?;
    // A payment can follow an outing by DAYS_AFTER or precede it by DAYS_BEFORE.
    // Read the overlapping windows once, then apply the confirm rule to each group.
    let earliest = fmt_ymd(first.0 - Duration::days(DAYS_AFTER));
    let latest = fmt_ymd(last.1 + Duration::days(DAYS_BEFORE));
    let kept: Vec<_> = store::dates_on(&mut conn, &j.couple, j.who, &earliest, &latest, s.utc_offset_minutes)
        .await?
        .into_iter()
        .filter(|(activity, _)| !sealed.contains(activity))
        .filter_map(|(_, d)| Some((parse_ymd(&d.day)?, d)))
        .collect();
    let mut groups = Vec::with_capacity(wins.len());
    for (first, last) in wins {
        let (a, b) = (fmt_ymd(first), fmt_ymd(last));
        let inside = |t: &&GroupTxn| t.day >= a && t.day <= b;
        let mut rows: Vec<GroupTxn> = rows.iter().filter(inside).cloned().collect();
        let mut card_rows: Vec<GroupTxn> = cards.iter().filter(inside).cloned().collect();
        let twin_rows = mark_twins(&mut rows, &mut card_rows);
        let mut dates = Vec::new();
        let mut other_dates = Vec::new();
        for (day, date) in &kept {
            if (first..=last).contains(day) {
                dates.push(date.clone());
                continue;
            }
            let only_for_day = match (within_reach(*day, first), within_reach(*day, last)) {
                (false, false) => continue,
                (true, true) => None,
                (true, false) => Some(a.clone()),
                (false, true) => Some(b.clone()),
            };
            other_dates.push(GroupDate { only_for_day, ..date.clone() });
        }
        // A payment recorded twice in the Dates rows counts once (M-1).
        let total_paise = rows.iter().enumerate().filter(|(i, _)| !twin_rows.contains(i)).map(|(_, r)| r.amount_paise).sum();
        groups.push(DateGroup { title: default_title(first, last), first_day: a, last_day: b, rows, card_rows, dates, other_dates, total_paise });
    }
    Ok(Json(GroupsOut { groups }))
}

/// Marks each payment recorded twice in a group (a hand-typed card row and its bank text, M-1) with
/// its twin's id. Returns the indexes in `rows` of the second of a pair that is all in `rows`, which
/// the total leaves out.
fn mark_twins(rows: &mut [GroupTxn], card_rows: &mut [GroupTxn]) -> Vec<usize> {
    let all: Vec<&GroupTxn> = rows.iter().chain(card_rows.iter()).collect();
    let keyed: Vec<(usize, TwinKey<'_>)> = all.iter().enumerate().filter_map(|(i, t)| Some((i, t.twin_key()?))).collect();
    let keys: Vec<TwinKey<'_>> = keyed.iter().map(|(_, k)| *k).collect();
    let pairs: Vec<(usize, usize)> = twins(&keys).into_iter().map(|(a, b)| (keyed[a].0, keyed[b].0)).collect();
    let ids: Vec<String> = all.iter().map(|t| t.txn_id.clone()).collect();
    let n = rows.len();
    let mut uncounted = Vec::new();
    for (a, b) in pairs {
        for (me, other) in [(a, b), (b, a)] {
            let row = if me < n { &mut rows[me] } else { &mut card_rows[me - n] };
            row.twin_of = Some(ids[other].clone());
        }
        if a < n && b < n {
            uncounted.push(a.max(b));
        }
    }
    uncounted
}

/// Whether a confirm would leave one payment on its date twice (M-1): `rows` as
/// [`store::twin_candidates`] reads them.
fn has_twins(rows: &[(String, Option<String>, i64, String, bool)]) -> bool {
    let keys: Vec<TwinKey<'_>> = rows
        .iter()
        .filter_map(|(_, card, amount, day, manual)| Some(TwinKey { card_id: card.as_deref(), amount_paise: *amount, day: parse_ymd(day)?, manual: *manual }))
        .collect();
    !twins(&keys).is_empty()
}

/// A new date's name, day and place, checked as `POST /history/custom` checks them.
struct NewDate {
    title: String,
    on: Date,
    place: String,
}

fn new_date(title: &str, on: Option<&str>, place: Option<&str>, today: Date) -> Result<NewDate, AppError> {
    let title = title.trim();
    if title.is_empty() || title.chars().count() > MAX_TEXT {
        return Err(unprocessable("Give the date a name, up to 80 characters."));
    }
    let on = parse_ymd(on.unwrap_or("").trim()).ok_or_else(|| unprocessable("Pick the day of the date."))?;
    if on > today {
        return Err(unprocessable("Pick a day that has already happened. Plan future dates from the jar."));
    }
    if on.year() < 2000 {
        return Err(unprocessable("That date is too far back."));
    }
    let place = place.unwrap_or("").trim();
    if place.chars().count() > MAX_TEXT {
        return Err(unprocessable("Keep the place to 80 characters."));
    }
    Ok(NewDate { title: title.to_string(), on, place: place.to_string() })
}

/// What a confirm links its payments to.
enum Target {
    New(NewDate),
    Kept(i64),
}

/// `POST /groups/confirm`
pub async fn confirm(State(s): State<AppState>, Extension((user_id, _)): User, j: Joy, Json(b): Json<ConfirmGroup>) -> Result<Json<ConfirmOut>, AppError> {
    let target = match (b.history_id, b.title.as_deref()) {
        (Some(id), None) => Target::Kept(id),
        (None, Some(title)) => Target::New(new_date(title, b.on.as_deref(), b.place.as_deref(), s.today())?),
        _ => return Err(refused(BodyRefusal::OneOfDateOrTitle)),
    };
    // A confirm always carries at least one payment (ruling T3-c1).
    check_ids(&b.txn_ids).map_err(refused)?;
    if let Target::Kept(id) = target {
        // Not ours: 404; a surprise sealed for the caller: 403 (Kept shows them a sealed card for it).
        open_row(&s.db, &j.couple, id, Some(j.who), s.utc_offset_minutes).await?;
    }

    let (mut tx, _) = begin_write_settled(&s, &user_id).await?;
    // Decide: the date's day, and every payment's, before anything is written.
    let (day, replaced) = match &target {
        Target::New(n) => (n.on, None),
        Target::Kept(id) => {
            let (day, typed) = store::kept_day(&mut tx, &j.couple, *id, s.utc_offset_minutes).await?.ok_or_else(no_date)?;
            (parse_ymd(&day).ok_or_else(no_date)?, typed)
        }
    };
    let kept = match target {
        Target::Kept(id) => Some(id),
        Target::New(_) => None,
    };
    let mut linked = 0;
    for txn_id in &b.txn_ids {
        let (on, link) = store::own_debit(&mut tx, &user_id, txn_id).await?.ok_or_else(no_txn)?;
        match link {
            None => linked += 1,
            Some(h) if Some(h) == kept => {}
            Some(_) => return Err(conflict()),
        }
        if !parse_ymd(&on).is_some_and(|on| within_reach(day, on)) {
            return Err(unprocessable("That payment is too far from the date's day."));
        }
    }
    // One payment typed by hand and also sent by the bank would count twice in the date's cost.
    if has_twins(&store::twin_candidates(&mut tx, &user_id, &b.txn_ids, kept).await?) {
        return Err(unprocessable(TWINS));
    }
    // Execute: the date, then every link. Any refusal drops `tx`, which rolls all of it back.
    let history_id = match &target {
        Target::New(n) => db::keep_custom_in(&mut tx, &j.couple, Some(j.who), &n.title, &n.place, "local", &fmt_ymd(n.on), None, s.utc_offset_minutes).await?,
        Target::Kept(id) => *id,
    };
    for txn_id in &b.txn_ids {
        match db::link_txn(&mut tx, &j.couple, &user_id, history_id, txn_id).await? {
            LinkOutcome::Linked => {}
            LinkOutcome::Taken => return Err(conflict()),
            LinkOutcome::NoSuchTransaction => return Err(no_txn()),
            LinkOutcome::NoSuchDate => return Err(no_date()),
        }
    }
    let total_paise = store::cost_of(&mut tx, history_id).await?;
    finish_write(&s, &user_id, tx).await?;
    Ok(Json(ConfirmOut { history_id, total_paise, linked, replaced_cost_paise: replaced }))
}

/// `POST /groups/skip`
pub async fn skip(State(s): State<AppState>, Extension((user_id, _)): User, _j: Joy, Json(b): Json<SkipGroup>) -> Result<Json<SkipOut>, AppError> {
    check_ids(&b.txn_ids).map_err(refused)?;
    let mut tx = s.db.begin_with("BEGIN IMMEDIATE").await?;
    for txn_id in &b.txn_ids {
        store::own_debit(&mut tx, &user_id, txn_id).await?.ok_or_else(no_txn)?;
    }
    let at = to_rfc3339(s.now());
    let mut skipped = 0;
    for txn_id in &b.txn_ids {
        skipped += usize::from(store::skip(&mut tx, &user_id, txn_id, &at).await?);
    }
    tx.commit().await?;
    Ok(Json(SkipOut { skipped }))
}

/// Merged into `/api/dates` (`http/jar.rs::dates`).
pub fn router() -> Router<AppState> {
    Router::new().route("/groups", get(list)).route("/groups/confirm", post(confirm)).route("/groups/skip", post(skip))
}
