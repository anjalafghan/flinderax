//! The treat jar's SQL (Stage 4): [`load`] reads `PlanInput.treat`; [`execute`] carries out a
//! treat action's writes exactly as `rules::money::treats_apply::apply` models them; settling
//! freezes each period's line at its first move ([`treat_month`]), keeps the jar's fill rows in
//! step with the month's moves ([`fill_rows`], [`write_fills`]: `write_move_rows`' rules on the
//! jar's own ledger), and writes each due sweep once ([`sweep`], M17).

use sqlx::SqliteConnection;
use time::{Date, OffsetDateTime};

use super::{cards::local_day_of, dated, wants::Exec};
use crate::{
    http::error::{unprocessable, AppError},
    rules::{
        dates::parse_ymd_prefix,
        money::{
            input::{Accounts, PlanInput},
            treat_jar::{budget_for, ClaimIn, JarEntryIn, JarMonthIn, SweepDue, TreatIn, TreatKind, TreatListIn},
            treats::TreatWrite,
            Plan,
        },
    },
    time::to_rfc3339,
};

/// One fill row as stored: (move ref, amount, local day).
pub type FillRow = (String, i64, String);

/// Everything the engine reads about the jar, but last period's figures (`load_input` fills them).
pub async fn load(conn: &mut SqliteConnection, user_id: &str, offset_minutes: i64) -> sqlx::Result<TreatIn> {
    let settings: Option<(Option<String>, i64, Option<String>)> =
        sqlx::query_as("SELECT treat_since, treat_budget_paise, treat_answered_period FROM user_settings WHERE user_id = ?").bind(user_id).fetch_optional(&mut *conn).await?;
    let (since, setting_paise, answered) = settings.unwrap_or((None, crate::rules::money::treat_jar::TREAT_BASE_PAISE, None));
    let months: Vec<(String, i64, String)> = sqlx::query_as("SELECT period_key, budget_paise, created_at FROM treat_months WHERE user_id = ? ORDER BY period_key").bind(user_id).fetch_all(&mut *conn).await?;
    let months = months
        .into_iter()
        .filter_map(|(key, budget, at)| Some(JarMonthIn { period_key: parse_ymd_prefix(&key)?, budget, on: local_day_of(&at, offset_minutes)?, at }))
        .collect();
    type JarRow = (String, String, String, i64, String, String, Option<String>);
    let rows: Vec<JarRow> = sqlx::query_as("SELECT kind, period_key, move_ref, amount_paise, on_day, created_at, goal_id FROM treat_jar WHERE user_id = ? ORDER BY entry_id")
        .bind(user_id)
        .fetch_all(&mut *conn)
        .await?;
    // A fill is dated at its move's instant (F-C1), as the goal rows of that move are.
    let moves = dated::every_counted_move(conn, user_id, offset_minutes).await?;
    let (mut fills, mut sweeps) = (Vec::new(), Vec::new());
    for (kind, key, move_ref, amount, on_day, created_at, goal_id) in rows {
        let (Some(period_key), Some(on)) = (parse_ymd_prefix(&key), parse_ymd_prefix(&on_day)) else { continue };
        let entry = |on: Date, at: String| JarEntryIn { period_key, move_ref: move_ref.clone(), amount, on, at, goal_id: goal_id.clone() };
        if kind == "fill" {
            let m = moves.iter().find(|(k, m)| *k == key && m.move_ref == move_ref).and_then(|(_, m)| Some((local_day_of(&m.at, offset_minutes)?, m.at.clone())));
            fills.push(match m {
                Some((day, at)) => entry(day, at),
                None => entry(on, created_at),
            });
        } else {
            sweeps.push(entry(on, created_at));
        }
    }
    type TreatRow = (String, String, String, Option<i64>, Option<i64>, Option<i64>, bool, String);
    let treats: Vec<TreatRow> = sqlx::query_as(
        "SELECT treat_id, name, kind, cost_paise, unlock_weeks, unlock_jar_paise, archived, created_at FROM treats WHERE user_id = ? ORDER BY created_at, rowid",
    )
    .bind(user_id)
    .fetch_all(&mut *conn)
    .await?;
    let treats = treats
        .into_iter()
        .filter_map(|(id, name, kind, cost, unlock_weeks, unlock_jar, archived, at)| {
            Some(TreatListIn { id, name, kind: TreatKind::parse(&kind)?, cost, unlock_weeks, unlock_jar, created_on: local_day_of(&at, offset_minutes)?, archived })
        })
        .collect();
    let claims: Vec<(String, String, String, Option<String>)> =
        sqlx::query_as("SELECT claim_id, treat_id, on_day, take_back_id FROM treat_claims WHERE user_id = ? ORDER BY on_day, created_at, rowid").bind(user_id).fetch_all(&mut *conn).await?;
    let claims = claims.into_iter().filter_map(|(id, treat_id, on, take_back_id)| Some(ClaimIn { id, treat_id, on: parse_ymd_prefix(&on)?, take_back_id })).collect();
    Ok(TreatIn {
        since: since.as_deref().and_then(parse_ymd_prefix),
        setting_paise,
        answered_period: answered.as_deref().and_then(parse_ymd_prefix),
        months,
        fills,
        sweeps,
        treats,
        claims,
        ..Default::default()
    })
}

/// Carries out `writes` in order (inside the caller's write transaction). `decide` found every id
/// among the user's own, so nothing here is another person's.
pub async fn execute(conn: &mut SqliteConnection, x: &Exec<'_>, input: &PlanInput, writes: &[TreatWrite]) -> Result<(), AppError> {
    for w in writes {
        match w {
            TreatWrite::AddTakeBack(t) => {
                sqlx::query(
                    "INSERT INTO take_backs (take_back_id, user_id, goal_id, reason, amount_paise, contribution_id, to_spending, on_day, created_at)
                     VALUES (?, ?, NULL, 'treat', ?, NULL, ?, ?, ?)",
                )
                .bind(&t.id)
                .bind(x.user_id)
                .bind(t.amount)
                .bind(t.to_spending)
                .bind(t.on.to_string())
                .bind(to_rfc3339(x.now))
                .execute(&mut *conn)
                .await?;
            }
            TreatWrite::AddClaim(c) => {
                sqlx::query("INSERT INTO treat_claims (claim_id, user_id, treat_id, on_day, take_back_id, created_at) VALUES (?, ?, ?, ?, ?, ?)")
                    .bind(&c.id)
                    .bind(x.user_id)
                    .bind(&c.treat_id)
                    .bind(c.on.to_string())
                    .bind(&c.take_back_id)
                    .bind(to_rfc3339(x.now))
                    .execute(&mut *conn)
                    .await?;
            }
            // F-I6: a money treat's unmoved take back goes, and its claim with it (the FK cascades).
            TreatWrite::RemoveClaim { claim_id } => {
                let tb: Option<Option<String>> =
                    sqlx::query_scalar("SELECT take_back_id FROM treat_claims WHERE claim_id = ? AND user_id = ?").bind(claim_id).bind(x.user_id).fetch_optional(&mut *conn).await?;
                let Some(tb) = tb else { return Err(crate::http::error::not_found("Treat not found")) };
                if let Some(tb) = tb {
                    let gone = sqlx::query("DELETE FROM take_backs WHERE take_back_id = ? AND user_id = ? AND move_id IS NULL").bind(&tb).bind(x.user_id).execute(&mut *conn).await?.rows_affected();
                    if gone == 0 {
                        return Err(AppError(axum::http::StatusCode::CONFLICT, "That treat has been moved already".into()));
                    }
                }
                sqlx::query("DELETE FROM treat_claims WHERE claim_id = ? AND user_id = ?").bind(claim_id).bind(x.user_id).execute(&mut *conn).await?;
            }
            // M7: from the first reserve to the first spending account, on the take-back tap ledger.
            TreatWrite::RecordTap { take_back_id, amount } => {
                let accts = Accounts::of(&input.accounts);
                let (Some(from), Some(to)) = (accts.reserve.first(), accts.spend.first()) else {
                    return Err(unprocessable("A treat moves from the reserve to the spending account: add both first"));
                };
                let move_id = nanoid::nanoid!();
                let created_at = to_rfc3339(x.now);
                let m = super::moves::NewMove {
                    move_id: &move_id,
                    user_id: x.user_id,
                    kind: "take_back",
                    key: take_back_id,
                    amount_paise: *amount,
                    mode: "moved",
                    from_account_id: Some(&from.id),
                    to_account_id: Some(&to.id),
                    idempotency_key: None,
                    created_at: &created_at,
                };
                super::tap_links::record_tap(conn, &m, Some(take_back_id), x.today, x.offset_minutes, x.now).await?;
            }
        }
    }
    Ok(())
}

/// This period's fill rows as stored, sorted.
pub async fn fill_rows(conn: &mut SqliteConnection, user_id: &str, period_key: &str) -> sqlx::Result<Vec<FillRow>> {
    let mut rows: Vec<FillRow> = sqlx::query_as("SELECT move_ref, amount_paise, on_day FROM treat_jar WHERE user_id = ? AND period_key = ? AND kind = 'fill'")
        .bind(user_id)
        .bind(period_key)
        .fetch_all(conn)
        .await?;
    rows.sort();
    Ok(rows)
}

/// Sets this period's fill rows to `want` (move ref, amount, the move's local day), as
/// `goals::write_move_rows` does goal rows: rows not wanted go, each wanted row is written on its
/// natural key and changed only when its amount differs.
pub async fn write_fills(conn: &mut SqliteConnection, user_id: &str, period_key: &str, want: &[(String, i64, Date)], now: OffsetDateTime) -> sqlx::Result<()> {
    for (move_ref, ..) in fill_rows(conn, user_id, period_key).await? {
        if !want.iter().any(|w| w.0 == move_ref) {
            sqlx::query("DELETE FROM treat_jar WHERE user_id = ? AND period_key = ? AND kind = 'fill' AND move_ref = ?").bind(user_id).bind(period_key).bind(&move_ref).execute(&mut *conn).await?;
        }
    }
    for (move_ref, amount, on) in want {
        sqlx::query(
            "INSERT INTO treat_jar (user_id, kind, period_key, amount_paise, move_ref, on_day, created_at) VALUES (?, 'fill', ?, ?, ?, ?, ?)
             ON CONFLICT (user_id, period_key, kind, move_ref) DO UPDATE SET amount_paise = excluded.amount_paise, on_day = excluded.on_day
             WHERE treat_jar.amount_paise <> excluded.amount_paise",
        )
        .bind(user_id)
        .bind(period_key)
        .bind(amount)
        .bind(move_ref)
        .bind(on.to_string())
        .bind(to_rfc3339(now))
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// The line of this period, frozen once its money first moved (`treat_months`, M15: a period with
/// no row follows the setting). `None` in Look mode when it would write.
pub async fn treat_month(conn: &mut SqliteConnection, user_id: &str, input: &PlanInput, p: &Plan, now: OffsetDateTime, look: bool) -> Result<Option<bool>, AppError> {
    let start = p.period.start;
    let t = &input.treat;
    if t.since.is_none_or(|s| start < s) || input.allocation.moves.is_empty() || t.months.iter().any(|m| m.period_key == start) {
        return Ok(Some(false));
    }
    if look {
        return Ok(None);
    }
    let n = sqlx::query("INSERT INTO treat_months (user_id, period_key, budget_paise, created_at) VALUES (?, ?, ?, ?) ON CONFLICT DO NOTHING")
        .bind(user_id)
        .bind(start.to_string())
        .bind(budget_for(input, start))
        .bind(to_rfc3339(now))
        .execute(&mut *conn)
        .await?
        .rows_affected();
    Ok(Some(n > 0))
}

/// Writes each due sweep once (M17): a `sweep:<n>` ledger row per part (and one for what stays free
/// savings), inserted first; a part's positive contribution `"From the treat jar"` (no period key,
/// today) is written and linked only when its row was. `None` in Look mode when one is due.
pub async fn sweep(conn: &mut SqliteConnection, user_id: &str, today: Date, p: &Plan, now: OffsetDateTime, look: bool) -> Result<Option<bool>, AppError> {
    let due: Vec<&SweepDue> = p.treat_jar.sweeps_due.iter().filter(|d| d.amount_paise > 0).collect();
    if due.is_empty() {
        return Ok(Some(false));
    }
    if look {
        return Ok(None);
    }
    let created_at = to_rfc3339(now);
    let mut wrote = false;
    for d in due {
        let key = d.period_key.to_string();
        let mut n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM treat_jar WHERE user_id = ? AND period_key = ? AND kind = 'sweep'").bind(user_id).bind(&key).fetch_one(&mut *conn).await?;
        let free = d.amount_paise.saturating_sub(d.parts.iter().map(|x| x.amount_paise).fold(0i64, i64::saturating_add));
        let parts = d.parts.iter().map(|x| (Some(x.goal_id.as_str()), x.amount_paise)).chain((free > 0).then_some((None, free)));
        for (goal_id, amount) in parts {
            n += 1;
            let entry: Option<i64> = sqlx::query_scalar(
                "INSERT INTO treat_jar (user_id, kind, period_key, amount_paise, move_ref, goal_id, on_day, created_at) VALUES (?, 'sweep', ?, ?, ?, ?, ?, ?)
                 ON CONFLICT DO NOTHING RETURNING entry_id",
            )
            .bind(user_id)
            .bind(&key)
            .bind(amount)
            .bind(format!("sweep:{n}"))
            .bind(goal_id)
            .bind(today.to_string())
            .bind(&created_at)
            .fetch_optional(&mut *conn)
            .await?;
            let Some(entry) = entry else { continue };
            wrote = true;
            if let Some(goal_id) = goal_id {
                let id: i64 = sqlx::query_scalar("INSERT INTO goal_contributions (goal_id, amount_paise, on_day, note, created_at) VALUES (?, ?, ?, 'From the treat jar', ?) RETURNING id")
                    .bind(goal_id)
                    .bind(amount)
                    .bind(today.to_string())
                    .bind(&created_at)
                    .fetch_one(&mut *conn)
                    .await?;
                sqlx::query("UPDATE treat_jar SET contribution_id = ? WHERE entry_id = ?").bind(id).bind(entry).execute(&mut *conn).await?;
            }
        }
    }
    Ok(Some(wrote))
}

/// Last pay period's moved savings and SIP (F-I14): the proposal's base. Only read once the jar has
/// started.
pub async fn last_period(conn: &mut SqliteConnection, user_id: &str, input: &mut PlanInput, offset_minutes: i64) -> sqlx::Result<()> {
    use crate::rules::money::{budget, period::Period};
    if input.treat.since.is_none() {
        return Ok(());
    }
    let period = Period::of(input.today, &input.incomes);
    let prev = Period::of(period.start - time::Duration::days(1), &input.incomes);
    let moved: i64 = dated::allocation_moves(conn, user_id, &prev.start.to_string(), offset_minutes).await?.iter().map(|m| m.amount.max(0)).fold(0i64, i64::saturating_add);
    let b = budget::budget(input, budget::period_money_month(&period, input).saturating_sub(1));
    input.treat.last_period_moved_paise = moved.saturating_sub(b.reserve_needs_paise).saturating_sub(b.wants_set_aside_paise).max(0);
    input.treat.last_period_sip_paise = b.sip_paise.max(0);
    Ok(())
}
