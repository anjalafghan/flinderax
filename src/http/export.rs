//! `GET /api/export`: everything that's yours, as one JSON file to keep or move elsewhere (the old
//! app's export, cut to the tables the rebuilt schema has). Dates data is included only for your
//! couple, a surprise still sealed for you stays out, and your partner's own money never comes along.
//! `tests/api/lifecycle.rs` fails when a table is neither read here nor on its deny list.

use axum::{
    Extension, Router,
    extract::State,
    http::header,
    response::{IntoResponse, Response},
    routing::get,
};
use serde_json::{Map, Value, json};
use sqlx::{Column, Row, TypeInfo, ValueRef, sqlite::SqliteRow};

use crate::{
    http::{
        auth::{AuthContext, protected},
        error::{AppError, SchemaName, internal, shown_internal},
        tokens::scopes,
    },
    jar::couple::couple_of,
    state::AppState,
};

/// Columns that are secrets or links that grant access. They never leave in an export, whatever
/// table they sit in (envelope share tokens, hashes of keys, tokens and codes, password hashes).
const SECRET_COLUMNS: &[&str] = &["share_token", "token", "token_hash", "key_hash", "code_hash", "user_password"];

/// Rows of `sql` (bound to `id`) as JSON objects, whatever the columns. Each value is read by the
/// type SQLite stored it as; one that has no JSON form (a BLOB, text that is not UTF-8, a non-finite
/// number) fails the whole export with a 500 naming `table.column`, never a silent `null` in a file
/// someone keeps as their copy.
async fn rows(db: &sqlx::SqlitePool, table: &str, sql: &str, id: &str) -> Result<Vec<Value>, Response> {
    // Only ever called with the constant queries below (and `who`, a slot number 0 or 1).
    let out = sqlx::query(sqlx::AssertSqlSafe(sql)).bind(id).fetch_all(db).await.map_err(|e| AppError::from(e).into_response())?;
    out.iter()
        .map(|r| {
            let mut m = Map::new();
            for (i, c) in r.columns().iter().enumerate() {
                if SECRET_COLUMNS.contains(&c.name()) {
                    continue;
                }
                let v = value(r, i).ok_or_else(|| unreadable(table, c.name()))?;
                m.insert(c.name().to_string(), v);
            }
            Ok(Value::Object(m))
        })
        .collect()
}

/// Column `i` of `r` as JSON, or `None` when it has no JSON form.
fn value(r: &SqliteRow, i: usize) -> Option<Value> {
    let raw = r.try_get_raw(i).ok()?;
    if raw.is_null() {
        return Some(Value::Null);
    }
    // The stored type (a non-null value's type info is its own, not the column's declared one).
    let kind = raw.type_info().name().to_string();
    match kind.as_str() {
        "INTEGER" => r.try_get::<i64, _>(i).ok().map(Value::from),
        "REAL" => r.try_get::<f64, _>(i).ok().and_then(serde_json::Number::from_f64).map(Value::Number),
        "TEXT" => r.try_get::<String, _>(i).ok().map(Value::from),
        _ => None,
    }
}

/// A 500 whose message names the column (not its value), so the owner can say which one to fix.
/// A name that isn't a schema name is not shown: the detail goes to the log only.
fn unreadable(table: &str, column: &str) -> Response {
    match (SchemaName::new(table), SchemaName::new(column)) {
        (Some(t), Some(c)) => shown_internal("The export could not read", t, c),
        _ => internal(format!("The export could not read {table}.{column}")).into_response(),
    }
}

/// One person's own tables, parents before children: the export key and the query that reads it.
pub(crate) const USER_TABLES: &[(&str, &str)] = &[
    ("accounts", "SELECT * FROM accounts WHERE user_id = ?"),
    ("balance_snapshots", "SELECT * FROM balance_snapshots WHERE user_id = ?"),
    ("balance_history", "SELECT h.* FROM balance_history h JOIN accounts a ON a.account_id = h.account_id WHERE a.user_id = ?"),
    // Every real figure each account has had (S2-R45).
    ("balance_figures", "SELECT f.* FROM balance_figures f JOIN accounts a ON a.account_id = f.account_id WHERE a.user_id = ?"),
    // The amount-only moves on top of each account's real figure (`base_paise`, in accounts).
    ("balance_moves", "SELECT m.* FROM balance_moves m JOIN accounts a ON a.account_id = m.account_id WHERE a.user_id = ?"),
    ("cards", "SELECT * FROM cards WHERE user_id = ?"),
    ("statement_imports", "SELECT * FROM statement_imports WHERE user_id = ?"),
    ("statement_profiles", "SELECT * FROM statement_profiles WHERE user_id = ?"),
    // Everything, the original alert text (`raw_text`) included.
    ("transactions", "SELECT * FROM transactions WHERE user_id = ?"),
    // "Not one date": the Dates payments the person said were not one date (money-first cutover, D7).
    ("date_group_skips", "SELECT * FROM date_group_skips WHERE user_id = ?"),
    // What each bank text's "Avl Bal" said beside what joy expected then (Stage 2, Task 7).
    ("grocery_choices", "SELECT g.* FROM grocery_choices g JOIN transactions t USING(txn_id) WHERE t.user_id=?"),
    ("personal_rollovers", "SELECT * FROM personal_rollovers WHERE user_id = ?"),
    ("calendar_cutover", "SELECT * FROM calendar_cutover WHERE user_id = ?"),
    ("verified_income_only", "SELECT * FROM verified_income_only WHERE user_id = ?"),
    ("personal_extras", "SELECT e.* FROM personal_extras e JOIN transactions t USING(txn_id) WHERE t.user_id = ?"),
    ("savings_spends", "SELECT e.* FROM savings_spends e JOIN transactions t USING(txn_id) WHERE t.user_id = ?"),
    ("dates_credit_rules", "SELECT * FROM dates_credit_rules WHERE user_id = ?"),
    ("dates_funding", "SELECT * FROM dates_funding WHERE user_id = ?"),
    ("balance_checks", "SELECT c.* FROM balance_checks c JOIN accounts a ON a.account_id = c.account_id WHERE a.user_id = ?"),
    ("merchant_rules", "SELECT * FROM merchant_rules WHERE user_id = ?"),
    ("dismissed_recurring", "SELECT * FROM dismissed_recurring WHERE user_id = ?"),
    ("not_duplicates", "SELECT * FROM not_duplicates WHERE user_id = ?"),
    ("unrecognized_alerts", "SELECT * FROM unrecognized_alerts WHERE user_id = ?"),
    // An access history is portable. API tokens themselves are deliberately denied: exporting
    // credentials would keep a remote connector authorized.
    ("audit_log", "SELECT * FROM audit_log WHERE user_id = ?"),
    // Money (Stage 2).
    ("income_sources", "SELECT * FROM income_sources WHERE user_id = ?"),
    ("commitments", "SELECT * FROM commitments WHERE user_id = ?"),
    ("goals", "SELECT * FROM goals WHERE user_id = ?"),
    ("goal_contributions", "SELECT c.* FROM goal_contributions c JOIN goals g ON g.goal_id = c.goal_id WHERE g.user_id = ?"),
    ("goal_skips", "SELECT s.* FROM goal_skips s JOIN goals g ON g.goal_id = s.goal_id WHERE g.user_id = ?"),
    ("bill_set_asides", "SELECT * FROM bill_set_asides WHERE user_id = ?"),
    ("moves", "SELECT * FROM moves WHERE user_id = ?"),
    // What was taken back out of each envelope (Stage 3); it points at a goal's money and at the
    // move that brought it back, so it comes after both.
    ("take_backs", "SELECT * FROM take_backs WHERE user_id = ?"),
    ("auto_postings", "SELECT * FROM auto_postings WHERE user_id = ?"),
    ("card_art", "SELECT a.* FROM card_art a JOIN cards c ON c.card_id = a.card_id WHERE c.user_id = ?"),
    ("card_payments", "SELECT * FROM card_payments WHERE user_id = ?"),
    ("card_snapshots", "SELECT s.* FROM card_snapshots s JOIN cards c ON c.card_id = s.card_id WHERE c.user_id = ?"),
    ("card_emis", "SELECT e.* FROM card_emis e JOIN cards c ON c.card_id = e.card_id WHERE c.user_id = ?"),
    ("pending_charges", "SELECT p.* FROM pending_charges p JOIN cards c ON c.card_id = p.card_id WHERE c.user_id = ?"),
    ("financial_profiles", "SELECT * FROM financial_profiles WHERE user_id = ?"),
    ("wealth_history", "SELECT * FROM wealth_history WHERE user_id = ?"),
    ("user_settings", "SELECT * FROM user_settings WHERE user_id = ?"),
    // When the bills feed was made; its link (`token`) is a secret column and never leaves.
    ("reminder_feeds", "SELECT * FROM reminder_feeds WHERE user_id = ?"),
    // What each reserve withdrawal was (the plan works out what it drew on), and what money that
    // went before the questions' window was.
    ("reserve_answers", "SELECT * FROM reserve_answers WHERE user_id = ?"),
    ("reserve_before_answers", "SELECT * FROM reserve_before_answers WHERE user_id = ?"),
    // Stage 4: the weekly check, the treat jar (its claims point at take backs, its ledger at goal
    // money, so both come after those), people and health. Each is a person's own.
    ("personal_habits", "SELECT * FROM personal_habits WHERE user_id = ?"),
    ("personal_habit_days", "SELECT * FROM personal_habit_days WHERE user_id = ?"),
    ("habit_versions", "SELECT * FROM habit_versions WHERE user_id = ?"),
    ("habit_outings", "SELECT o.* FROM habit_outings o JOIN joy_history h ON h.id=o.history_id JOIN couples c ON c.couple_id=h.couple_id WHERE o.user_id=? AND o.user_id IN (c.user_0,c.user_1) AND h.outcome='did_it' AND h.confirmed_at IS NOT NULL AND (h.surprise=0 OR h.revealed=1 OR h.drawn_by=CASE WHEN c.user_0=o.user_id THEN 0 ELSE 1 END)"),
    ("habit_choices", "SELECT * FROM habit_choices WHERE user_id = ?"),
    ("habit_hours", "SELECT * FROM habit_hours WHERE user_id = ?"),
    ("habit_energy", "SELECT * FROM habit_energy WHERE user_id = ?"),
    ("practice_months", "SELECT * FROM practice_months WHERE user_id = ?"),
    ("practice_days", "SELECT * FROM practice_days WHERE user_id = ?"),
    ("week_ticks", "SELECT * FROM week_ticks WHERE user_id = ?"),
    ("week_results", "SELECT * FROM week_results WHERE user_id = ?"),
    ("habit_shares", "SELECT * FROM habit_shares WHERE user_id = ?"),
    ("treats", "SELECT * FROM treats WHERE user_id = ?"),
    ("treat_claims", "SELECT * FROM treat_claims WHERE user_id = ?"),
    ("treat_months", "SELECT * FROM treat_months WHERE user_id = ?"),
    ("treat_jar", "SELECT * FROM treat_jar WHERE user_id = ?"),
    ("people", "SELECT * FROM people WHERE user_id = ?"),
    ("person_dates", "SELECT * FROM person_dates WHERE user_id = ?"),
    ("person_facts", "SELECT * FROM person_facts WHERE user_id = ?"),
    ("followups", "SELECT * FROM followups WHERE user_id = ?"),
    ("catch_ups", "SELECT * FROM catch_ups WHERE user_id = ?"),
    ("health_marks", "SELECT * FROM health_marks WHERE user_id = ?"),
];

/// The couple's Jar tables, as seen by the partner in slot `who`: what is sealed for them is left
/// out, and so is every row that points at it. Each query takes the couple id.
fn dates_tables(who: usize) -> Vec<(&'static str, String)> {
    // Dates still sealed for you, and the slips they carry: the app's own test (`jar::db::sealed_from`),
    // so a cancelled surprise, which the app gives back, is exported as the app shows it.
    let sealed_where = format!("surprise = 1 AND revealed = 0 AND outcome = 'did_it' AND COALESCE(drawn_by, -1) <> {who}");
    let sealed = format!("SELECT id FROM joy_history WHERE {sealed_where}");
    let sealed_slips = format!("SELECT activity_id FROM joy_history WHERE {sealed_where}");
    // Which payments paid for which date: only your own (your partner's bank data is theirs).
    let me = if who == 0 { "c.user_0" } else { "c.user_1" };
    vec![
        ("slips", format!("SELECT * FROM joy_activities WHERE couple_id = ? AND id NOT IN ({sealed_slips})")),
        // A date's plan B may be the sealed slip: the date shows, not which slip it falls back to.
        // Explicit columns (`tests/api/jar/dates_sealed.rs` checks none is missing).
        (
            "dates",
            format!(
                "SELECT id, couple_id, activity_id, picked_at, outcome, rating, note, drawn_by, planned_at, surprise, revealed, has_photo,
                        est_cost, actual_cost, cab_fare_0, cab_est_0, cab_fare_1, cab_est_1,
                        CASE WHEN plan_b IN ({sealed_slips}) THEN NULL ELSE plan_b END AS plan_b,
                        day_kind, confirmed_at, share_expires_at, hero_photo_id
                   FROM joy_history WHERE couple_id = ? AND id NOT IN ({sealed})"
            ),
        ),
        // Each line stays sealed from the other one of us until both are written (as on Kept): your
        // partner's line comes along only once you have written yours.
        (
            "memories",
            format!(
                "SELECT m.* FROM joy_memories m JOIN joy_history h ON h.id = m.history_id
                  WHERE h.couple_id = ? AND m.history_id NOT IN ({sealed})
                    AND (m.who = {who} OR EXISTS (SELECT 1 FROM joy_memories mine WHERE mine.history_id = m.history_id AND mine.who = {who}))"
            ),
        ),
        ("tasks", format!("SELECT t.* FROM joy_tasks t JOIN joy_history h ON h.id = t.history_id WHERE h.couple_id = ? AND t.history_id NOT IN ({sealed})")),
        ("date_photos", format!("SELECT p.* FROM joy_history_photos p JOIN joy_history h ON h.id = p.history_id WHERE h.couple_id = ? AND p.history_id NOT IN ({sealed})")),
        ("date_keepsakes", format!("SELECT k.* FROM joy_keepsakes k JOIN joy_history h ON h.id = k.history_id WHERE h.couple_id = ? AND k.history_id NOT IN ({sealed})")),
        (
            "date_payments",
            format!(
                "SELECT l.* FROM joy_history_txns l JOIN joy_history h ON h.id = l.history_id JOIN couples c ON c.couple_id = h.couple_id
                   JOIN transactions t ON t.txn_id = l.txn_id AND t.user_id = {me}
                  WHERE h.couple_id = ? AND l.history_id NOT IN ({sealed})"
            ),
        ),
        // "Meet in the middle" never reveals one partner's answers: only your own check-ins.
        ("checkins", format!("SELECT * FROM joy_checkins WHERE couple_id = ? AND who = {who}")),
        ("month_budget", "SELECT * FROM joy_month_budget WHERE couple_id = ?".into()),
        ("settings", "SELECT * FROM joy_settings WHERE couple_id = ?".into()),
        // The old export sent pairs, put-backs and draws of every slip; a sealed one's are left out
        // here too, so not even its id reaches the partner it is for.
        (
            "pairs",
            format!("SELECT p.* FROM joy_pairs p JOIN joy_activities a ON a.id = p.a_id WHERE a.couple_id = ? AND p.a_id NOT IN ({sealed_slips}) AND p.b_id NOT IN ({sealed_slips})"),
        ),
        ("other_spending", "SELECT * FROM joy_other_spending WHERE couple_id = ?".into()),
        ("regulars", "SELECT * FROM joy_regulars WHERE couple_id = ?".into()),
        // A night that became the sealed date shows, not which date it was.
        (
            "nights",
            format!(
                "SELECT v.id, v.regular_id, v.day, v.status, v.place, v.amount, v.has_photo,
                        CASE WHEN v.history_id IN ({sealed}) THEN NULL ELSE v.history_id END AS history_id
                   FROM joy_regular_visits v JOIN joy_regulars r ON r.id = v.regular_id WHERE r.couple_id = ?"
            ),
        ),
        ("peeks", format!("SELECT * FROM joy_peeks WHERE couple_id = ? AND activity_id NOT IN ({sealed_slips})")),
        ("draws", format!("SELECT * FROM joy_draws WHERE couple_id = ? AND activity_id NOT IN ({sealed_slips})")),
        ("settlements", "SELECT * FROM joy_settlements WHERE couple_id = ?".into()),
    ]
}

/// Tables kept out of an export read with a scoped API token, each with the route that shows it:
/// a token is denied that route (`scopes::TOKEN_DENIED`), so the export must not hand it the data
/// either. `tests/api/lifecycle.rs` keeps this in step with the deny list.
const TOKEN_HIDDEN: &[(&str, &str)] = &[
    ("habit_versions", "/api/week"),
    ("habit_outings", "/api/week"),
    ("habit_choices", "/api/week"),
    ("habit_hours", "/api/week"),
    ("habit_energy", "/api/week"),
    ("personal_habits", "/api/week"),
    ("personal_habit_days", "/api/week"),
    ("practice_months", "/api/week"),
    ("practice_days", "/api/week"),
    ("week_ticks", "/api/week"),
    ("week_results", "/api/week"),
    ("habit_shares", "/api/week"),
    ("treats", "/api/treats"),
    ("treat_claims", "/api/treats"),
    ("treat_months", "/api/treats"),
    ("treat_jar", "/api/treats"),
    ("people", "/api/people"),
    ("person_dates", "/api/people"),
    ("person_facts", "/api/people"),
    ("followups", "/api/people"),
    ("catch_ups", "/api/people"),
    ("health_marks", "/api/health"),
    ("reminder_feeds", "/api/reminders"),
    ("audit_log", "/api/tokens"),
];

/// Whether a request made with a scoped API token may not have `table`.
fn hidden_from_token(table: &str) -> bool {
    TOKEN_HIDDEN.iter().any(|(t, route)| *t == table && scopes::denied(route))
}

pub async fn export(State(state): State<AppState>, Extension((user_id, _)): Extension<(String, String)>, Extension(auth): Extension<AuthContext>) -> Result<Response, Response> {
    let db = &state.db;
    let by_token = auth.token_id.is_some();
    let mut out = Map::new();
    for (name, sql) in USER_TABLES {
        if by_token && hidden_from_token(name) {
            continue;
        }
        out.insert((*name).into(), Value::Array(rows(db, name, sql, &user_id).await?));
    }
    if let Some((couple, who)) = couple_of(db, &user_id).await.map_err(IntoResponse::into_response)? {
        let mut d = Map::new();
        for (name, sql) in dates_tables(who) {
            d.insert(name.into(), Value::Array(rows(db, &format!("dates.{name}"), &sql, &couple).await?));
        }
        out.insert("dates".into(), Value::Object(d));
    }
    let today = state.today();
    let body = json!({ "exported_on": today.to_string(), "data": out });
    let name = format!("attachment; filename=\"joy-{today}.json\"");
    Ok((
        [(header::CONTENT_TYPE, "application/json".to_string()), (header::CONTENT_DISPOSITION, name), (header::CACHE_CONTROL, "no-store".to_string())],
        body.to_string(),
    )
        .into_response())
}

/// `GET /api/export`, signed in.
pub fn routes(state: &AppState) -> Router {
    protected(state, Router::new().route("/api/export", get(export)).with_state(state.clone()))
}
