//! Stage 3's Wants section and "Can I afford it?" through the API (`/api/wants/*`,
//! `/api/plan/afford`, `/api/wants/afford/apply`). Every POST is `begin_write_settled` → `decide` →
//! `execute` → `finish_write` (F-I10); preview and afford write nothing. A need or another person's
//! envelope answers 404, as an unknown id does. A take back's "I moved it" is a tap on the Stage 2
//! ledger (F-C4): the bank's texts after it move each balance once.

use axum::http::{Method, StatusCode};
use joy::{
    db::money::{settled, Mode},
    http::build_router_with,
    rules::money::{
        afford::{afford, AffordAsk, Pay, When},
        input::PlanInput,
        wants::{apply, decide, WantAction},
        Plan,
    },
    state::AppState,
};
use serde_json::{json, Value};
use time::{macros::datetime, OffsetDateTime};

use crate::common::{Res, Session, TestApp, COUNTER, app_at, real_person};

/// 10 Dec 2026, 10:00 in India.
pub(super) const NOW: OffsetDateTime = datetime!(2026-12-10 04:30:00 UTC);
pub(super) const LATER: OffsetDateTime = datetime!(2026-12-10 06:30:00 UTC);
const KOTAK: i64 = 5_233_400;
const HDFC: i64 = 3_500_000;

pub(super) async fn person(t: &TestApp) -> Session {
    real_person(t, "wants").await
}

async fn get_as(t: &TestApp, s: &Session, path: &str) -> Res {
    t.call(Method::GET, path, &[("authorization", &s.bearer())], None).await
}

pub(super) async fn post_as(t: &TestApp, s: &Session, path: &str, body: Value) -> Res {
    t.call(Method::POST, path, &[("authorization", &s.bearer())], Some(body)).await
}

pub(super) async fn ok(t: &TestApp, s: &Session, path: &str, body: Value) -> Value {
    let r = post_as(t, s, path, body.clone()).await;
    assert_eq!(r.status, StatusCode::OK, "{path} {body}: {}", r.text);
    r.json
}

pub(super) async fn exec(t: &TestApp, s: &Session, p: &str, sql: &str) {
    t.exec(&sql.replace("{u}", &s.user_id).replace("{p}", p)).await;
}

/// HDFC spending ₹35,000, Kotak reserve ₹52,334, pay on the 30th, the need Freedom (₹20,000 of
/// ₹30,000) and two envelopes: Want A (₹1,000 of ₹6,000 by June) and Want B (₹3,000 of ₹4,000 by
/// February). Returns the id prefix.
pub(super) async fn seed(t: &TestApp, s: &Session) -> String {
    let p = format!("w{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    exec(t, s, &p, &format!("INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, locked, balance_as_of, balance_source, last_4_digits) VALUES
        ('{{p}}hdfc', '{{u}}', 'HDFC', 'bank', {HDFC}, {HDFC}, 'spending', 0, '2026-12-10T00:00:00Z', 'typed', '1111'),
        ('{{p}}kotak', '{{u}}', 'Kotak', 'bank', {KOTAK}, {KOTAK}, 'reserve', 0, '2026-12-10T00:00:00Z', 'typed', '2222')")).await;
    exec(t, s, &p, "INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at)
        VALUES ('{p}pay', '{u}', 'Salary', 9500000, 30, '{p}hdfc', '2026-01-01T00:00:00Z')").await;
    exec(t, s, &p, "INSERT INTO user_settings (user_id, spending_paise, allocation_day) VALUES ('{u}', 1900000, 2)").await;
    exec(t, s, &p, "INSERT INTO goals (goal_id, user_id, name, kind, target_paise, priority, created_at, bucket, target_date) VALUES
        ('{p}em', '{u}', 'Freedom', 'custom', 3000000, 1, '2026-01-01T00:00:00Z', 'needs', NULL),
        ('{p}a', '{u}', 'Want A', 'custom', 600000, 1, '2026-01-01T00:00:00Z', 'wants', '2027-06-01'),
        ('{p}b', '{u}', 'Want B', 'custom', 400000, 2, '2026-01-01T00:00:00Z', 'wants', '2027-02-01')").await;
    exec(t, s, &p, "INSERT INTO goal_contributions (goal_id, amount_paise, on_day, created_at) VALUES
        ('{p}em', 2000000, '2026-08-01', '2026-08-01T00:00:00Z'), ('{p}a', 100000, '2026-08-01', '2026-08-01T00:00:00Z'), ('{p}b', 300000, '2026-08-01', '2026-08-01T00:00:00Z')").await;
    p
}

pub(super) async fn summary(t: &TestApp, s: &Session) -> Value {
    let r = get_as(t, s, "/api/dashboard/summary").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json
}

async fn balance(t: &TestApp, p: &str, id: &str) -> i64 {
    t.scalar(&format!("SELECT balance_paise FROM accounts WHERE account_id = '{p}{id}'")).await
}

pub(super) fn goal<'a>(plan: &'a Value, id: &str) -> &'a Value {
    plan["budget"]["goals"].as_array().unwrap().iter().find(|g| g["id"] == id).unwrap_or_else(|| panic!("no {id}"))
}

fn earmark(plan: &Value, account: &str, kind: &str) -> i64 {
    plan["accounts"].as_array().unwrap().iter().filter(|a| a["name"] == account).flat_map(|a| a["earmarks"].as_array().unwrap().iter()).filter(|e| e["kind"] == kind).map(|e| e["paise"].as_i64().unwrap()).sum()
}

/// This period's savings moved to Kotak ("I moved it" on the month's move); the goal sync fills
/// the envelopes' shares. Returns B's moved share.
pub(super) async fn move_month(t: &TestApp, s: &Session, p: &str) -> i64 {
    let plan = summary(t, s).await;
    let key = plan["period"]["start"].as_str().unwrap().to_string();
    let allocation = plan["budget"]["allocation_paise"].as_i64().unwrap();
    assert!(allocation > 0, "{}", plan["budget"]);
    ok(t, s, "/api/moves/record", json!({"kind": "allocation", "key": key, "amount_paise": allocation, "mode": "moved", "from_account_id": format!("{p}hdfc"), "to_account_id": format!("{p}kotak")})).await;
    summary(t, s).await;
    let moved = t.scalar(&format!("SELECT COALESCE(SUM(amount_paise), 0) FROM goal_contributions WHERE goal_id = '{p}b' AND period_key = '{key}'")).await;
    assert!(moved > 0, "the move filled B's share");
    moved
}

/// The settled input and plan, read straight from the database as the routes do.
async fn engine(t: &TestApp, s: &Session, at: OffsetDateTime) -> (PlanInput, Plan) {
    let mut c = t.db.acquire().await.unwrap();
    let today = (at + time::Duration::minutes(330)).date();
    let st = settled(&mut c, &s.user_id, today, at, 330, Mode::Write).await.unwrap_or_else(|e| panic!("{}", e.1)).unwrap();
    (st.input, st.plan)
}

/// The bank's texts for `rupees` leaving Kotak and reaching HDFC on `day`, at `at`.
pub(super) async fn bank_shows(t: &TestApp, s: &Session, rupees: i64, day: &str, at: OffsetDateTime, refs: u64, credit: bool) {
    let then = app_at(Some(t.db.clone()), at).await;
    ok(&then, s, "/api/ingest/parse", json!({"text": format!("Rs.{rupees} debited from A/c X2222 on {day} trf to SELF Refno {refs}.")})).await;
    if credit {
        ok(&then, s, "/api/ingest/parse", json!({"text": format!("Dear User, your A/c X1111-credited by Rs.{rupees} on {day} transfer from ASHA Ref No {} -BANK", refs + 1)})).await;
    }
}

/// Kotak withdrawals that are questions.
async fn asked(t: &TestApp, s: &Session) -> Vec<i64> {
    let r = get_as(t, s, "/api/money/questions").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json.as_array().unwrap().iter().filter(|q| !q["txn_id"].as_str().unwrap().starts_with("before:")).filter(|q| q["answered_paise"].as_i64() < q["amount_paise"].as_i64()).map(|q| q["amount_paise"].as_i64().unwrap()).collect()
}

/// ₹2,000 taken back out of B to spending, through the routes; its id.
async fn take_back(t: &TestApp, s: &Session, p: &str, amount: i64) -> String {
    let saved = goal(&summary(t, s).await, &format!("{p}b"))["saved_paise"].as_i64().unwrap();
    let out = ok(t, s, "/api/wants/take-back", json!({"goal_id": format!("{p}b"), "amount_paise": amount, "to_spending": true, "expect_saved_paise": saved})).await;
    out["take_backs"].as_array().unwrap().iter().rev().find(|x| x["moved_on"].is_null()).unwrap()["id"].as_str().unwrap().to_string()
}

async fn count(t: &TestApp, sql: &str) -> i64 {
    t.scalar(sql).await
}

#[tokio::test]
async fn wants_reads_the_engine() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    seed(&t, &s).await;
    let r = get_as(&t, &s, "/api/wants").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json, summary(&t, &s).await["wants"]);
    assert_eq!(r.json["envelopes"].as_array().unwrap().len(), 2);
    assert_eq!(t.get("/api/wants").await.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_need_is_404_everywhere() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let other = person(&t).await;
    let q = seed(&t, &other).await;
    for id in [format!("{p}em"), format!("{q}b"), "nope".to_string()] {
        let calls = [
            ("/api/wants/order", json!({"goal_ids": [id, format!("{p}a"), format!("{p}b")]})),
            ("/api/wants/monthly", json!({"goal_id": id, "monthly_paise": 1000})),
            ("/api/wants/pause", json!({"goal_id": id})),
            ("/api/wants/resume", json!({"goal_id": id})),
            ("/api/wants/take-back", json!({"goal_id": id, "amount_paise": 100, "to_spending": true, "expect_saved_paise": 2_000_000})),
            ("/api/wants/take-back/preview", json!({"goal_id": id, "amount_paise": 100})),
            ("/api/wants/take-back/cancel", json!({"take_back_id": id})),
            ("/api/wants/take-back/moved", json!({"take_back_id": id})),
            ("/api/wants/bought", json!({"goal_id": id, "price_paise": 100, "paid_from": {"from": "spending"}})),
            ("/api/plan/afford", json!({"amount_paise": 100, "envelope_id": id})),
        ];
        for (path, body) in calls {
            let r = post_as(&t, &s, path, body).await;
            assert_eq!(r.status, StatusCode::NOT_FOUND, "{path} {id}: {}", r.text);
            assert_ne!(r.json["message"], "Not found", "{path}: the route answered, not the fallback");
        }
    }
    assert_eq!(count(&t, &format!("SELECT COUNT(*) FROM goal_skips WHERE goal_id LIKE '{p}%'")).await, 0);
    assert_eq!(count(&t, &format!("SELECT COUNT(*) FROM take_backs WHERE user_id = '{}'", s.user_id)).await, 0);
}

#[tokio::test]
async fn a_purchase_only_returns_the_cash_backing_the_envelope() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let b = format!("{p}b");
    // ₹20,000 for Freedom, ₹1,000 for A, ₹1,000 left for B's ₹3,000 allocation.
    exec(&t, &s, &p, "UPDATE accounts SET balance_paise = 2200000, base_paise = 2200000 WHERE account_id = '{p}kotak'").await;
    exec(&t, &s, &p, "UPDATE goals SET target_paise = 300000, repeat_months = 4 WHERE goal_id = '{p}b'").await;
    let before = summary(&t, &s).await;
    assert_eq!(goal(&before, &b)["ready"], false);
    assert_eq!(goal(&before, &b)["status"], "awaiting_funding");
    let out = ok(&t, &s, "/api/wants/bought", json!({"goal_id": b, "price_paise": 300_000, "paid_from": {"from": "spending"}})).await;
    assert!(out["say"].as_str().unwrap().contains("Move ₹1,000"), "{out}");
    let after = summary(&t, &s).await;
    assert_eq!(goal(&after, &b)["saved_paise"], 0);
    assert_eq!(earmark(&after, "Kotak", "to_move_back"), 100_000);
    assert_eq!(balance(&t, &p, "kotak").await, 2_200_000);
}

#[tokio::test]
async fn take_back_end_to_end() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let b = format!("{p}b");
    let before = summary(&t, &s).await;
    let saved = goal(&before, &b)["saved_paise"].as_i64().unwrap();
    let preview = ok(&t, &s, "/api/wants/take-back/preview", json!({"goal_id": b, "amount_paise": 200_000})).await;
    assert_eq!((preview["saved_now_paise"].as_i64(), preview["saved_after_paise"].as_i64()), (Some(saved), Some(saved - 200_000)), "{preview}");
    assert!(preview["text"].as_str().unwrap().starts_with("Take ₹2,000 from Want B? Want B is"), "{preview}");
    assert_eq!(summary(&t, &s).await, before, "the preview writes nothing");

    let out = ok(&t, &s, "/api/wants/take-back", json!({"goal_id": b, "amount_paise": 200_000, "to_spending": true, "expect_saved_paise": saved})).await;
    assert_eq!(out["say"], "Move ₹2,000 from Kotak to HDFC, then say you moved it");
    let taken = summary(&t, &s).await;
    assert_eq!(out["envelopes"], taken["wants"]["envelopes"], "answers with the new section");
    assert_eq!(earmark(&taken, "Kotak", "to_move_back"), 200_000);
    assert_eq!(goal(&taken, &b)["saved_paise"].as_i64(), Some(saved - 200_000));
    assert_eq!(balance(&t, &p, "kotak").await, KOTAK);
    assert_eq!(taken["safe_to_spend"], before["safe_to_spend"]);
    assert_eq!(taken["budget"]["personal"]["paise"], before["budget"]["personal"]["paise"]);

    let id = out["take_backs"][0]["id"].as_str().unwrap().to_string();
    ok(&t, &s, "/api/wants/take-back/moved", json!({"take_back_id": id})).await;
    let moved = summary(&t, &s).await;
    assert_eq!((balance(&t, &p, "kotak").await, balance(&t, &p, "hdfc").await), (KOTAK - 200_000, HDFC + 200_000));
    assert_eq!(moved["budget"]["personal"]["paise"].as_i64(), Some(before["budget"]["personal"]["paise"].as_i64().unwrap() + 200_000));
    assert_eq!(earmark(&moved, "Kotak", "to_move_back"), 0);
    // Moved once: again is refused.
    assert_eq!(post_as(&t, &s, "/api/wants/take-back/moved", json!({"take_back_id": id})).await.status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn one_paisa_lost_after_preview_refuses_the_transfer_without_writing() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let b = format!("{p}b");
    let shown = ok(&t, &s, "/api/wants/take-back/preview", json!({"goal_id": b, "amount_paise": 100_000})).await;
    assert_eq!(shown["funded_paise"], 300_000);
    // The allocation is unchanged, but after higher priority claims only ₹999.99 is left.
    exec(&t, &s, &p, "UPDATE accounts SET balance_paise = 2199999, base_paise = 2199999 WHERE account_id = '{p}kotak'").await;
    let before = summary(&t, &s).await;
    let r = post_as(&t, &s, "/api/wants/take-back", json!({
        "goal_id": b, "amount_paise": 100_000, "to_spending": true, "expect_saved_paise": shown["saved_now_paise"]
    })).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.text);
    assert_eq!(summary(&t, &s).await, before);
    let exact = ok(&t, &s, "/api/wants/take-back", json!({
        "goal_id": b, "amount_paise": 99_999, "to_spending": true, "expect_saved_paise": shown["saved_now_paise"]
    })).await;
    assert_eq!(exact["take_backs"][0]["can_move"], true);
    assert_eq!(earmark(&summary(&t, &s).await, "Kotak", "to_move_back"), 99_999);
}

#[tokio::test]
async fn stale_take_back_is_409() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let b = format!("{p}b");
    let shown = ok(&t, &s, "/api/wants/take-back/preview", json!({"goal_id": b, "amount_paise": 50_000})).await["saved_now_paise"].as_i64().unwrap();
    // A goal sync changes B in between: the month's move fills its share.
    move_month(&t, &s, &p).await;
    let rows = count(&t, &format!("SELECT COUNT(*) FROM goal_contributions WHERE goal_id = '{b}'")).await;
    let r = post_as(&t, &s, "/api/wants/take-back", json!({"goal_id": b, "amount_paise": 50_000, "to_spending": true, "expect_saved_paise": shown})).await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{}", r.text);
    assert_eq!(count(&t, &format!("SELECT COUNT(*) FROM take_backs WHERE user_id = '{}'", s.user_id)).await, 0);
    assert_eq!(count(&t, &format!("SELECT COUNT(*) FROM goal_contributions WHERE goal_id = '{b}'")).await, rows);
}

#[tokio::test]
async fn take_back_tap_then_texts_move_once() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let id = take_back(&t, &s, &p, 200_000).await;
    ok(&t, &s, "/api/wants/take-back/moved", json!({"take_back_id": id})).await;
    bank_shows(&t, &s, 2000, "10Dec26", LATER, 430_599_990_100, true).await;
    assert_eq!((balance(&t, &p, "kotak").await, balance(&t, &p, "hdfc").await), (KOTAK - 200_000, HDFC + 200_000), "each balance moved once");
    let move_id: String = sqlx::query_scalar("SELECT move_id FROM take_backs WHERE take_back_id = ?").bind(&id).fetch_one(&t.db).await.unwrap();
    let linked = |dir: &'static str| {
        let col = if dir == "debit" { "from_txn_id" } else { "to_txn_id" };
        format!("SELECT COUNT(*) FROM transactions x WHERE x.user_id = '{}' AND x.direction = '{dir}' AND EXISTS (SELECT 1 FROM moves m WHERE m.{col} = x.txn_id AND (m.move_id = '{move_id}' OR m.tap_id = '{move_id}'))", s.user_id)
    };
    assert_eq!((count(&t, &linked("debit")).await, count(&t, &linked("credit")).await), (1, 1), "both texts linked to the move");
    let later = app_at(Some(t.db.clone()), LATER).await;
    assert!(asked(&later, &s).await.is_empty());
}

/// F-C4: no second matcher. The Kotak debit that arrives before "I moved it" is a withdrawal like
/// any other until the tap; the tap then takes it (debit before tap), so it is no question after.
#[tokio::test]
async fn take_back_debit_is_not_a_question() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let id = take_back(&t, &s, &p, 200_000).await;
    let next_day = datetime!(2026-12-11 04:30:00 UTC);
    bank_shows(&t, &s, 2000, "11Dec26", next_day, 430_599_990_200, false).await;
    let then = app_at(Some(t.db.clone()), next_day).await;
    assert_eq!(asked(&then, &s).await, [200_000], "an unmoved take back excuses nothing (F-C4)");
    ok(&then, &s, "/api/wants/take-back/moved", json!({"take_back_id": id})).await;
    assert!(asked(&then, &s).await.is_empty(), "the tap takes the debit");
    let move_id: String = sqlx::query_scalar("SELECT move_id FROM take_backs WHERE take_back_id = ?").bind(&id).fetch_one(&t.db).await.unwrap();
    let linked = count(&t, &format!("SELECT COUNT(*) FROM moves WHERE (move_id = '{move_id}' OR tap_id = '{move_id}') AND from_txn_id IS NOT NULL")).await;
    assert_eq!(linked, 1, "the take back's move is linked to the debit");
    assert_eq!(balance(&t, &p, "kotak").await, KOTAK - 200_000, "Kotak moved once");
}

#[tokio::test]
async fn pause_after_move_end_to_end() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let b = format!("{p}b");
    let moved = move_month(&t, &s, &p).await;
    let before = summary(&t, &s).await;
    let rows = count(&t, &format!("SELECT COUNT(*) FROM goal_contributions WHERE goal_id = '{b}'")).await;
    let out = ok(&t, &s, "/api/wants/pause", json!({"goal_id": b})).await;
    assert!(out["say"].as_str().unwrap().starts_with("Want B is paused this month. Move"), "{out}");
    assert_eq!(count(&t, &format!("SELECT COUNT(*) FROM goal_contributions WHERE goal_id = '{b}'")).await, rows + 1, "one row more; the period row stays");
    let paused: (i64, String) = sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT amount_paise, note FROM goal_contributions WHERE goal_id = '{b}' AND amount_paise < 0"))).fetch_one(&t.db).await.unwrap();
    assert_eq!(paused, (-moved, "Paused".to_string()));
    let tb: (String, i64) = sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT reason, amount_paise FROM take_backs WHERE goal_id = '{b}'"))).fetch_one(&t.db).await.unwrap();
    assert_eq!(tb, ("pause".to_string(), moved));
    let after = summary(&t, &s).await;
    assert_eq!(after["budget"]["personal"]["paise"], before["budget"]["personal"]["paise"], "personal rises only once moved back");
    // Settle is stable: a second GET writes nothing more.
    let state = "SELECT (SELECT COUNT(*) FROM goal_contributions) || ':' || (SELECT COALESCE(SUM(amount_paise), 0) FROM goal_contributions) || ':' || (SELECT COUNT(*) FROM take_backs) || ':' || (SELECT COUNT(*) FROM goal_skips) || ':' || (SELECT COUNT(*) FROM moves) || ':' || (SELECT COUNT(*) FROM balance_moves)";
    let first: String = sqlx::query_scalar(state).fetch_one(&t.db).await.unwrap();
    assert_eq!(summary(&t, &s).await, after);
    let second: String = sqlx::query_scalar(state).fetch_one(&t.db).await.unwrap();
    assert_eq!(first, second);
}

#[tokio::test]
async fn same_action_twice_with_one_key_is_one() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let body = json!({"goal_id": format!("{p}b"), "amount_paise": 10_000, "to_spending": true, "expect_saved_paise": 300_000});
    let auth = s.bearer();
    let headers = [("authorization", auth.as_str()), ("idempotency-key", "wants-once-1")];
    let one = t.call(Method::POST, "/api/wants/take-back", &headers, Some(body.clone())).await;
    let two = t.call(Method::POST, "/api/wants/take-back", &headers, Some(body)).await;
    assert_eq!((one.status, two.status), (StatusCode::OK, StatusCode::OK), "{} {}", one.text, two.text);
    assert_eq!(one.json, two.json, "the stored answer");
    assert_eq!(count(&t, &format!("SELECT COUNT(*) FROM take_backs WHERE user_id = '{}'", s.user_id)).await, 1);
}

/// What the model compares: per goal (saved outside this period's move, taken back this period,
/// skipped, priority, monthly, by), and the take backs' amounts and whether each is moved. This
/// period's move rows are the goal sync's (`finish_write` settles; a new monthly amount re-shares the
/// move, S2-R10), which the model leaves to the settle: they are compared as `saved_before`.
type Shape = (Vec<(String, i64, i64, bool, i64, Option<i64>, Option<time::Date>)>, Vec<(i64, bool)>);
fn shape(input: &PlanInput) -> Shape {
    let mut goals: Vec<_> = input.goals.iter().map(|g| (g.id.clone(), g.saved_before, g.taken_back, g.skipped, g.priority, g.monthly, g.by)).collect();
    goals.sort();
    let mut tbs: Vec<_> = input.take_backs.iter().map(|t| (t.amount, t.moved_on.is_some())).collect();
    tbs.sort();
    (goals, tbs)
}

/// S3-10: for each action, what the database holds after the POST is `wants::apply` of what
/// `decide` wrote, on the input before it.
#[tokio::test]
async fn writes_match_the_model() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    move_month(&t, &s, &p).await;
    let (a, b) = (format!("{p}a"), format!("{p}b"));
    let steps: Vec<(&str, Value)> = vec![
        ("order", json!({"goal_ids": [b, a]})),
        ("monthly", json!({"goal_id": a, "monthly_paise": 100_000})),
        ("pause", json!({"goal_id": b})),
        ("resume", json!({"goal_id": b})),
        ("take-back", json!({"goal_id": a, "amount_paise": 50_000, "to_spending": true, "expect_saved_paise": "SAVED_A"})),
        ("take-back/cancel", json!({"take_back_id": "LAST"})),
        ("take-back", json!({"goal_id": a, "amount_paise": 20_000, "to_spending": true, "expect_saved_paise": "SAVED_A"})),
        ("take-back/moved", json!({"take_back_id": "LAST"})),
        ("bought", json!({"goal_id": b, "price_paise": 350_000, "paid_from": {"from": "spending"}})),
    ];
    let mut last = String::new();
    for (path, mut body) in steps {
        let (input, plan) = engine(&t, &s, NOW).await;
        if body["expect_saved_paise"] == "SAVED_A" {
            body["expect_saved_paise"] = plan.budget.goals.iter().find(|g| g.id == a).unwrap().saved_paise.into();
        }
        if body["take_back_id"] == "LAST" {
            body["take_back_id"] = last.clone().into();
        }
        let tag = match path {
            "order" => "reorder",
            "take-back" => "take_back",
            "take-back/cancel" => "cancel_take_back",
            "take-back/moved" => "moved_back",
            p => p,
        };
        let mut action = body.clone();
        action["action"] = tag.into();
        let action: WantAction = serde_json::from_value(action).unwrap();
        let d = decide(&input, &plan, &action, &mut || "model".to_string()).unwrap_or_else(|r| panic!("{path}: {r:?}"));
        let mut model = input.clone();
        apply(&mut model, &d.writes);
        let out = ok(&t, &s, &format!("/api/wants/{path}"), body).await;
        assert_eq!(out["say"], d.say.as_str(), "{path}");
        if let Some(id) = out["take_backs"].as_array().unwrap().iter().rev().find(|x| x["moved_on"].is_null()).and_then(|x| x["id"].as_str()) {
            last = id.to_string();
        }
        let (after, _) = engine(&t, &s, NOW).await;
        assert_eq!(shape(&after), shape(&model), "{path}");
    }
}

#[tokio::test]
async fn afford_rejects_zero() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    seed(&t, &s).await;
    for (body, field) in [
        (json!({"amount_paise": 0}), "amount_paise"),
        (json!({"amount_paise": -5}), "amount_paise"),
        (json!({"amount_paise": 100, "pay": {"mode": "emi", "months": 25}}), "months"),
        (json!({"amount_paise": 100, "pay": {"mode": "emi", "months": 6, "rate_bps": 6001}}), "rate_bps"),
        (json!({"amount_paise": 100, "when": "2027-13"}), "when"),
        (json!({"amount_paise": 100, "fee": "lots", "pay": {"mode": "emi", "months": 6}}), "fee_paise"),
    ] {
        let r = post_as(&t, &s, "/api/plan/afford", body.clone()).await;
        assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{body}: {}", r.text);
        assert_eq!(r.json["field"], field, "{body}");
    }
}

#[tokio::test]
async fn afford_is_the_engine() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let asks = [
        (json!({"amount_paise": 150_000, "pay": {"mode": "now"}}), AffordAsk { price_paise: 150_000, when: When::Now, envelope_id: None, pay: Pay::Now }),
        // The old MCP's body: no `when`, no envelope.
        (json!({"amount_paise": 5_000_000}), AffordAsk { price_paise: 5_000_000, when: When::Now, envelope_id: None, pay: Pay::Now }),
        (json!({"amount_paise": 900_000, "when": "2027-05", "envelope_id": format!("{p}a")}), AffordAsk { price_paise: 900_000, when: When::Month(2027 * 12 + 4), envelope_id: Some(format!("{p}a")), pay: Pay::Now }),
        (json!({"amount": "30,000", "pay": {"mode": "emi", "months": 6}}), AffordAsk { price_paise: 3_000_000, when: When::Now, envelope_id: None, pay: Pay::Emi { months: 6, rate_bps: 0, fee_paise: 0 } }),
        // The EMI's fee as typed in the sheet: rupees through `paise_from_text`, never the web.
        (json!({"amount": "30,000", "fee": "199.50", "pay": {"mode": "emi", "months": 6, "rate_bps": 1400}}), AffordAsk { price_paise: 3_000_000, when: When::Now, envelope_id: None, pay: Pay::Emi { months: 6, rate_bps: 1400, fee_paise: 19_950 } }),
    ];
    for (body, ask) in asks {
        let r = post_as(&t, &s, "/api/plan/afford", body.clone()).await;
        assert_eq!(r.status, StatusCode::OK, "{body}: {}", r.text);
        let (input, plan) = engine(&t, &s, NOW).await;
        assert_eq!(r.json, serde_json::to_value(afford(&input, &plan, &ask)).unwrap(), "{body}");
    }
}

/// The price that just misses personal money: one rupee more than is free now.
async fn just_over(t: &TestApp, s: &Session) -> i64 {
    let plan = summary(t, s).await;
    plan["spending"]["personal_left_paise"].as_i64().unwrap().min(plan["safe_to_spend"]["paise"].as_i64().unwrap()).max(0) + 100
}

#[tokio::test]
async fn afford_apply_refuses_changed_steps() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    // Cash for the whole month, savings included, so personal money is really free.
    exec(&t, &s, &p, "UPDATE accounts SET balance_paise = 20000000, base_paise = 20000000 WHERE account_id = '{p}hdfc'").await;
    let ask = json!({"amount_paise": just_over(&t, &s).await});
    let answer = ok(&t, &s, "/api/plan/afford", ask.clone()).await;
    assert_eq!(answer["verdict"], "fits_if", "{answer}");
    let mut steps = answer["steps"].clone();
    steps[0]["paise"] = (steps[0]["paise"].as_i64().unwrap() + 1).into();
    let r = post_as(&t, &s, "/api/wants/afford/apply", json!({"ask": ask, "steps": steps})).await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{}", r.text);
    assert_eq!(count(&t, &format!("SELECT COUNT(*) FROM goal_skips WHERE goal_id IN (SELECT goal_id FROM goals WHERE user_id = '{}')", s.user_id)).await, 0);
    assert_eq!(count(&t, &format!("SELECT COUNT(*) FROM take_backs WHERE user_id = '{}'", s.user_id)).await, 0);
}

#[tokio::test]
async fn afford_apply_runs_the_steps() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    // Cash for the whole month, savings included, so personal money is really free.
    exec(&t, &s, &p, "UPDATE accounts SET balance_paise = 20000000, base_paise = 20000000 WHERE account_id = '{p}hdfc'").await;
    let price = just_over(&t, &s).await;
    let ask = json!({"amount_paise": price});
    let answer = ok(&t, &s, "/api/plan/afford", ask.clone()).await;
    assert_eq!(answer["verdict"], "fits_if", "{answer}");
    let out = ok(&t, &s, "/api/wants/afford/apply", json!({"ask": ask, "steps": answer["steps"]})).await;
    assert!(out["envelopes"].is_array(), "{out}");
    for step in answer["steps"].as_array().unwrap() {
        let id = step["goal_id"].as_str().unwrap();
        assert!(id.starts_with(&p) && id != format!("{p}em"), "never a need: {step}");
        if step["kind"] == "pause" {
            assert_eq!(count(&t, &format!("SELECT COUNT(*) FROM goal_skips WHERE goal_id = '{id}'")).await, 1, "{step}");
        }
    }
    // It now fits from personal money.
    assert_eq!(ok(&t, &s, "/api/plan/afford", ask).await["verdict"], "fits_now");
}

/// S3-R24: FitsLater with an envelope named sets that envelope (monthly X, target the price) and
/// makes no new one; with none named, a new envelope (named in the body) asks X a month.
#[tokio::test]
async fn fits_later_sets_the_envelope() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let a = format!("{p}a");
    let ask = json!({"amount_paise": 2_000_000, "envelope_id": a});
    let answer = ok(&t, &s, "/api/plan/afford", ask.clone()).await;
    assert_eq!(answer["verdict"], "fits_later", "{answer}");
    let x = answer["new_envelope"]["monthly_paise"].as_i64().unwrap();
    assert_eq!(answer["new_envelope"]["goal_id"], a.as_str());
    let goals_before = count(&t, &format!("SELECT COUNT(*) FROM goals WHERE user_id = '{}'", s.user_id)).await;
    ok(&t, &s, "/api/wants/afford/apply", json!({"ask": ask, "steps": answer["steps"]})).await;
    assert_eq!(count(&t, &format!("SELECT COUNT(*) FROM goals WHERE user_id = '{}'", s.user_id)).await, goals_before, "no new envelope");
    let (target, monthly): (i64, Option<i64>) = sqlx::query_as("SELECT target_paise, monthly_paise FROM goals WHERE goal_id = ?").bind(&a).fetch_one(&t.db).await.unwrap();
    assert_eq!((target, monthly), (2_000_000, Some(x)));

    let ask = json!({"amount_paise": 2_500_000});
    let answer = ok(&t, &s, "/api/plan/afford", ask.clone()).await;
    assert_eq!(answer["verdict"], "fits_later", "{answer}");
    let x = answer["new_envelope"]["monthly_paise"].as_i64().unwrap();
    let r = post_as(&t, &s, "/api/wants/afford/apply", json!({"ask": ask, "steps": answer["steps"]})).await;
    assert_eq!((r.status, r.json["field"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("name")), "a new envelope needs a name: {}", r.text);
    ok(&t, &s, "/api/wants/afford/apply", json!({"ask": ask, "steps": answer["steps"], "name": "Sofa"})).await;
    let (target, monthly, by): (i64, Option<i64>, Option<String>) =
        sqlx::query_as("SELECT target_paise, monthly_paise, target_date FROM goals WHERE user_id = ? AND name = 'Sofa' AND bucket = 'wants'").bind(&s.user_id).fetch_one(&t.db).await.unwrap();
    assert_eq!((target, monthly, by.as_deref()), (2_500_000, Some(x), answer["new_envelope"]["by"].as_str()));
}

/// F-I8: `goals/create` takes a monthly amount for a want, and the envelope asks exactly that, this
/// period and the next.
#[tokio::test]
async fn a_created_envelope_asks_its_monthly() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    seed(&t, &s).await;
    let id = ok(&t, &s, "/api/goals/create", json!({"name": "Camera", "target_paise": 4_000_000, "target_date": "2027-12-01", "bucket": "wants", "monthly_paise": 150_000})).await["goal_id"].as_str().unwrap().to_string();
    assert_eq!(goal(&summary(&t, &s).await, &id)["this_month_paise"].as_i64(), Some(150_000));
    let next = app_at(Some(t.db.clone()), datetime!(2027-01-05 04:30:00 UTC)).await;
    let s2 = crate::money::wants::relog(&next, &s).await;
    assert_eq!(goal(&summary(&next, &s2).await, &id)["this_month_paise"].as_i64(), Some(150_000), "next period");
    let r = post_as(&t, &s, "/api/goals/create", json!({"name": "Backup", "target_paise": 100_000, "monthly_paise": 1_000})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "a need has no set monthly: {}", r.text);
    let r = post_as(&t, &s, "/api/goals/create", json!({"name": "Lens", "target_paise": 100_000, "target_date": "2027-12-01", "bucket": "wants", "monthly_paise": 100_001})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "no more than the target: {}", r.text);
}

pub(crate) async fn relog(a: &TestApp, s: &Session) -> Session {
    let name: String = sqlx::query_scalar("SELECT user_name FROM users WHERE user_id = ?").bind(&s.user_id).fetch_one(&a.db).await.unwrap();
    let real = TestApp { app: build_router_with(AppState::for_tests(a.db.clone()), axum::Router::new()), db: a.db.clone() };
    let r = real.login(&name, crate::common::PASSWORD).await;
    let token = r.json["access_token"].as_str().unwrap_or_else(|| panic!("login {}", r.text)).to_string();
    Session { user_id: s.user_id.clone(), cookie: format!("joy_session={token}"), token }
}

/// S3-9: `/api/goals/skip` on an envelope after the move is the envelope pause, and
/// `/api/goals/bought` on one is the envelope's "Bought" (from spending).
#[tokio::test]
async fn goals_skip_on_a_want_is_the_same_rule() {
    let t = app_at(None, NOW).await;
    let mut seen = Vec::new();
    for path in ["/api/goals/skip", "/api/wants/pause"] {
        let s = person(&t).await;
        let p = seed(&t, &s).await;
        move_month(&t, &s, &p).await;
        let b = format!("{p}b");
        let body = if path == "/api/goals/skip" { json!({"goal_id": b, "skip": true}) } else { json!({"goal_id": b}) };
        ok(&t, &s, path, body).await;
        let contribs: Vec<(i64, Option<String>)> = sqlx::query_as("SELECT amount_paise, note FROM goal_contributions WHERE goal_id = ? ORDER BY id").bind(&b).fetch_all(&t.db).await.unwrap();
        let tbs: Vec<(String, i64)> = sqlx::query_as("SELECT reason, amount_paise FROM take_backs WHERE goal_id = ?").bind(&b).fetch_all(&t.db).await.unwrap();
        let skips = count(&t, &format!("SELECT COUNT(*) FROM goal_skips WHERE goal_id = '{b}'")).await;
        let date: Option<String> = sqlx::query_scalar("SELECT target_date FROM goals WHERE goal_id = ?").bind(&b).fetch_one(&t.db).await.unwrap();
        let plan = summary(&t, &s).await;
        seen.push((contribs, tbs, skips, date, plan["safe_to_spend"].clone(), plan["budget"]["personal"].clone()));
    }
    assert_eq!(seen[0], seen[1]);
    assert_eq!(seen[0].1.len(), 1, "a pause after the move is one take back");

    let s = person(&t).await;
    let p = seed(&t, &s).await;
    ok(&t, &s, "/api/goals/bought", json!({"goal_id": format!("{p}b")})).await;
    let tb: (String, i64, bool) = sqlx::query_as("SELECT reason, amount_paise, to_spending FROM take_backs WHERE goal_id = ?").bind(format!("{p}b")).fetch_one(&t.db).await.unwrap();
    assert_eq!(tb, ("bought".to_string(), 300_000, true), "bought from spending: its money moves back");
    assert_eq!(count(&t, &format!("SELECT archived FROM goals WHERE goal_id = '{p}b'")).await, 1, "not repeating: put away");
}

/// S3-R19 Minor B with S3-R27: once the excess of a bigger Kotak → HDFC pair is answered, a second
/// take back's tap may claim it only for the part answered "moved to spending" (the same fact told
/// twice: the tap supersedes that part); answered any other way, the answer stays and the tap is not
/// seen.
#[tokio::test]
async fn a_second_take_back_never_voids_an_answer() {
    for kind in ["invested", "moved_to_spending"] {
        let t = app_at(None, NOW).await;
        let s = person(&t).await;
        let p = seed(&t, &s).await;
        let first = take_back(&t, &s, &p, 200_000).await;
        ok(&t, &s, "/api/wants/take-back/moved", json!({"take_back_id": first})).await;
        bank_shows(&t, &s, 5000, "10Dec26", LATER, 430_599_990_300, true).await;
        let later = app_at(Some(t.db.clone()), LATER).await;
        assert_eq!(asked(&later, &s).await, [300_000]);
        let txn = debit_id(&t, &s).await;
        ok(&later, &s, "/api/money/questions/answer", json!({"txn_id": txn, "parts": [{"kind": kind, "amount_paise": 300_000}]})).await;
        let second = take_back(&later, &s, &p, 100_000).await;
        ok(&later, &s, "/api/wants/take-back/moved", json!({"take_back_id": second})).await;
        let q = question(&later, &s, &txn).await;
        let (open, unseen_left) = if kind == "invested" { (300_000, 100_000) } else { (200_000, 0) };
        assert_eq!((q["amount_paise"].as_i64(), q["answered_paise"].as_i64()), (Some(open), Some(open)), "{kind}: {q}");
        assert_eq!(unseen(&later, &s, &second).await, Some(unseen_left), "{kind}");
        assert_eq!((balance(&t, &p, "kotak").await, balance(&t, &p, "hdfc").await).0, KOTAK - 500_000 - (unseen_left), "{kind}: Kotak is the bank's, less a tap not seen");
    }
}

pub(super) async fn debit_id(t: &TestApp, s: &Session) -> String {
    sqlx::query_scalar("SELECT txn_id FROM transactions WHERE user_id = ? AND direction = 'debit'").bind(&s.user_id).fetch_one(&t.db).await.unwrap()
}

/// The question about `txn` (answered or not).
async fn question(t: &TestApp, s: &Session, txn: &str) -> Value {
    let q = get_as(t, s, "/api/money/questions").await.json;
    q.as_array().unwrap().iter().find(|q| q["txn_id"] == txn).cloned().unwrap_or_else(|| panic!("no {txn} in {q}"))
}

/// What of the take back `tb`'s move the bank has not shown yet.
async fn unseen(t: &TestApp, s: &Session, tb: &str) -> Option<i64> {
    let move_id: String = sqlx::query_scalar("SELECT move_id FROM take_backs WHERE take_back_id = ?").bind(tb).fetch_one(&t.db).await.unwrap();
    let list = get_as(t, s, "/api/moves/list").await.json;
    list.as_array().unwrap().iter().find(|m| m["move_id"] == move_id.as_str()).and_then(|m| m["unseen_paise"].as_i64())
}

/// A ₹2,000 take back; the bank's pair of `rupees` arrives first and its Kotak debit is answered
/// with `parts`; then "I moved it". (take back id, debit id, the app later).
async fn answered_then_tapped(t: &TestApp, s: &Session, p: &str, rupees: i64, parts: Value) -> (String, String, TestApp) {
    let tb = take_back(t, s, p, 200_000).await;
    bank_shows(t, s, rupees, "10Dec26", LATER, 430_599_990_700, true).await;
    let later = app_at(Some(t.db.clone()), LATER).await;
    assert_eq!(asked(&later, s).await, [rupees * 100], "the debit is asked about before the tap");
    let txn = debit_id(t, s).await;
    ok(&later, s, "/api/money/questions/answer", json!({"txn_id": txn, "parts": parts})).await;
    ok(&later, s, "/api/wants/take-back/moved", json!({"take_back_id": tb})).await;
    (tb, txn, later)
}

/// S3-R27 (I1): the debit answered "moved to spending", then tapped: each balance moves once, the
/// question is closed, and undoing the tap gives the answer back whole.
#[tokio::test]
async fn a_tap_supersedes_a_moved_answer() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let (tb, txn, later) = answered_then_tapped(&t, &s, &p, 2000, json!([{"kind": "moved_to_spending", "amount_paise": 200_000}])).await;
    assert_eq!((balance(&t, &p, "kotak").await, balance(&t, &p, "hdfc").await), (KOTAK - 200_000, HDFC + 200_000), "each balance moved once");
    assert_eq!(unseen(&later, &s, &tb).await, Some(0));
    assert!(asked(&later, &s).await.is_empty(), "nothing open");
    let plan = summary(&later, &s).await;
    assert_eq!(earmark(&plan, "Kotak", "tapped_not_seen"), 0);
    assert_eq!(plan["wants"]["back_paise"].as_i64(), Some(200_000));
    // Undone: the tap gives way, and the answer is whole again.
    let move_id: String = sqlx::query_scalar("SELECT move_id FROM take_backs WHERE take_back_id = ?").bind(&tb).fetch_one(&t.db).await.unwrap();
    ok(&later, &s, "/api/moves/undo", json!({"move_id": move_id})).await;
    let q = question(&later, &s, &txn).await;
    assert_eq!((q["amount_paise"].as_i64(), q["answered_paise"].as_i64()), (Some(200_000), Some(200_000)), "{q}");
    assert_eq!(q["parts"], json!([{"kind": "moved_to_spending", "amount_paise": 200_000, "goal_id": null, "commitment_id": null}]));
    assert_eq!((balance(&t, &p, "kotak").await, balance(&t, &p, "hdfc").await), (KOTAK - 200_000, HDFC + 200_000), "the bank's rows");
    assert_eq!(earmark(&summary(&later, &s).await, "Kotak", "to_move_back"), 200_000, "the take back waits again");
}

/// S3-R27 / S3-R19: answered any other way, the debit is never the tap's: the answer stays and the
/// tap waits to be seen.
#[tokio::test]
async fn a_tap_never_takes_a_debit_answered_otherwise() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let (tb, txn, later) = answered_then_tapped(&t, &s, &p, 2000, json!([{"kind": "invested", "amount_paise": 200_000}])).await;
    let q = question(&later, &s, &txn).await;
    assert_eq!((q["amount_paise"].as_i64(), q["answered_paise"].as_i64()), (Some(200_000), Some(200_000)), "the answer stays: {q}");
    assert_eq!(q["parts"][0]["kind"], "invested");
    let move_id: String = sqlx::query_scalar("SELECT move_id FROM take_backs WHERE take_back_id = ?").bind(&tb).fetch_one(&t.db).await.unwrap();
    let linked = count(&t, &format!("SELECT COUNT(*) FROM moves WHERE (move_id = '{move_id}' OR tap_id = '{move_id}') AND from_txn_id = '{txn}'")).await;
    assert_eq!(linked, 0, "the tap is not linked to that debit");
    assert_eq!(unseen(&later, &s, &tb).await, Some(200_000));
}

/// S3-R27: a ₹5,000 debit answered half "moved to spending", half "invested"; a ₹2,000 tap takes
/// ₹2,000 of the moved part, and the invested part stays.
#[tokio::test]
async fn a_tap_takes_only_the_moved_part() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let parts = json!([{"kind": "moved_to_spending", "amount_paise": 250_000}, {"kind": "invested", "amount_paise": 250_000}]);
    let (tb, txn, later) = answered_then_tapped(&t, &s, &p, 5000, parts).await;
    assert_eq!(unseen(&later, &s, &tb).await, Some(0));
    let q = question(&later, &s, &txn).await;
    assert_eq!((q["amount_paise"].as_i64(), q["answered_paise"].as_i64()), (Some(300_000), Some(300_000)), "{q}");
    let kinds: Vec<(String, i64)> = q["parts"].as_array().unwrap().iter().map(|x| (x["kind"].as_str().unwrap().to_string(), x["amount_paise"].as_i64().unwrap())).collect();
    assert_eq!(kinds, [("moved_to_spending".to_string(), 50_000), ("invested".to_string(), 250_000)]);
    assert_eq!((balance(&t, &p, "kotak").await, balance(&t, &p, "hdfc").await), (KOTAK - 500_000, HDFC + 500_000), "the bank's, once");
    assert!(asked(&later, &s).await.is_empty());
}

/// S3-R12 M2: `POST /api/ingest/recategorize` re-files a statement row and works the tap links out
/// again in the same write: the figures are right with no further write.
#[tokio::test]
async fn recategorize_relinks_at_once() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let key = summary(&t, &s).await["period"]["start"].as_str().unwrap().to_string();
    let tap = ok(&t, &s, "/api/moves/record", json!({"kind": "allocation", "key": key, "amount_paise": 1_000_000, "mode": "moved", "from_account_id": format!("{p}hdfc"), "to_account_id": format!("{p}kotak")})).await["move_id"].as_str().unwrap().to_string();
    // A statement row filed as shopping that the payee rule says is a transfer.
    exec(&t, &s, &p, "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, account_id, source, raw_text, dedupe_key, created_at, on_statement) VALUES
        ('{p}st', '{u}', '2026-12-10', 'debit', 1000000, 'ASHA STORES', 'shopping', '{p}hdfc', 'manual', 'UPI-ASHA STORES-Q123456789@YBL-YESB0YBLUPI-612345678902-UPI', 'stmt:{p}', '2026-12-10T05:00:00Z', 1)").await;
    exec(&t, &s, &p, "INSERT INTO merchant_rules (user_id, pattern, category, created_at) VALUES ('{u}', 'asha stores', 'transfer', '2026-12-10T05:00:00Z')").await;
    let unseen = |list: &Value| list.as_array().unwrap().iter().find(|m| m["move_id"] == tap.as_str()).and_then(|m| m["unseen_paise"].as_i64());
    let later = app_at(Some(t.db.clone()), LATER).await;
    assert_eq!(unseen(&get_as(&later, &s, "/api/moves/list").await.json), Some(1_000_000), "not seen yet");
    let r = ok(&later, &s, "/api/ingest/recategorize", json!({})).await;
    assert_eq!(r["recategorized"], 1, "{r}");
    let after = (unseen(&get_as(&later, &s, "/api/moves/list").await.json), balance(&t, &p, "hdfc").await, summary(&later, &s).await["safe_to_spend"].clone());
    assert_eq!(after.0, Some(0), "the transfer shows the tap's HDFC side at once");
    // Working the links out again changes nothing.
    ok(&later, &s, "/api/ingest/transactions/update", json!({"txn_id": format!("{p}st"), "category": "transfer"})).await;
    let again = (unseen(&get_as(&later, &s, "/api/moves/list").await.json), balance(&t, &p, "hdfc").await, summary(&later, &s).await["safe_to_spend"].clone());
    assert_eq!(after, again);
}

/// The take back `tb` as GET /api/wants lists it.
async fn listed(t: &TestApp, s: &Session, tb: &str) -> Value {
    let w = get_as(t, s, "/api/wants").await.json;
    w["take_backs"].as_array().unwrap().iter().find(|x| x["id"] == tb).cloned().unwrap_or_else(|| panic!("{tb} not listed: {w}"))
}

/// S3-R29: a debit answered "invested" keeps the take back's tap from being seen; the server says
/// the answer and the tap disagree and names that withdrawal.
#[tokio::test]
async fn an_answer_otherwise_blocks_the_tap_and_says_so() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let (tb, txn, later) = answered_then_tapped(&t, &s, &p, 2000, json!([{"kind": "invested", "amount_paise": 200_000}])).await;
    let row = listed(&later, &s, &tb).await;
    assert_eq!(row["blocked"]["txn_id"], txn.as_str(), "{row}");
    let text = row["blocked"]["text"].as_str().unwrap();
    assert!(text.starts_with("Your answer to ₹2,000 leaving Kotak on "), "{text}");
    assert!(text.contains("wasn't money moved to HDFC"), "{text}");
    // The summary says the same (one plan).
    let w = summary(&later, &s).await["wants"].clone();
    assert_eq!(w, get_as(&later, &s, "/api/wants").await.json);
}

/// S3-R29: a tap whose bank text has simply not come yet is not blocked.
#[tokio::test]
async fn a_tap_not_seen_yet_is_not_blocked() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let tb = take_back(&t, &s, &p, 200_000).await;
    ok(&t, &s, "/api/wants/take-back/moved", json!({"take_back_id": tb})).await;
    assert_eq!(unseen(&t, &s, &tb).await, Some(200_000));
    assert!(listed(&t, &s, &tb).await["blocked"].is_null());
    // A debit of another amount nearby, answered as a bill, blocks nothing either.
    bank_shows(&t, &s, 200, "10Dec26", LATER, 430_599_990_900, false).await;
    let other = debit_id(&t, &s).await;
    ok(&t, &s, "/api/money/questions/answer", json!({"txn_id": other, "parts": [{"kind": "invested", "amount_paise": 20_000}]})).await;
    assert!(listed(&t, &s, &tb).await["blocked"].is_null());
}

/// S3-R19 Minor A (M6): an answer that no longer fits leaves its question open again with the
/// earlier parts; the server says so (`reopened`). An answered one and an unanswered one do not.
#[tokio::test]
async fn a_question_whose_answer_no_longer_fits_is_reopened() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    bank_shows(&t, &s, 2000, "10Dec26", LATER, 430_599_990_700, false).await;
    let later = app_at(Some(t.db.clone()), LATER).await;
    let txn = debit_id(&t, &s).await;
    assert_eq!(question(&later, &s, &txn).await["reopened"], false, "unanswered");
    ok(&later, &s, "/api/money/questions/answer", json!({"txn_id": txn, "parts": [{"kind": "want", "amount_paise": 200_000, "goal_id": format!("{p}b")}]})).await;
    assert_eq!(question(&later, &s, &txn).await["reopened"], false, "answered");
    // The stored answer no longer fits (as after an undo moved the money it counted on): here it
    // asks more of the envelope than the withdrawal was.
    exec(&t, &s, &p, "UPDATE reserve_answers SET amount_paise = 900000 WHERE user_id = '{u}'").await;
    let q = question(&later, &s, &txn).await;
    assert_eq!((q["answered_paise"].as_i64(), q["parts"].as_array().map(Vec::len)), (Some(0), Some(1)), "{q}");
    assert_eq!(q["reopened"], true);
}

/// M5: every month the sheet offers (`months`) is one afford answers: a small price in any of them
/// fits, never "Not within 12 months" because the month is out of range.
#[tokio::test]
async fn each_offered_month_is_answered() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    seed(&t, &s).await;
    let months = get_as(&t, &s, "/api/wants").await.json["months"].as_array().unwrap().clone();
    assert_eq!(months.len(), 12);
    for m in months {
        let r = post_as(&t, &s, "/api/plan/afford", json!({"amount": "100", "when": m["value"]})).await;
        assert_eq!(r.status, StatusCode::OK, "{m}: {}", r.text);
        assert_ne!(r.json["verdict"], "not_within_12", "{m}: {}", r.json);
        assert!(r.json["headline"].as_str().unwrap().contains(m["word"].as_str().unwrap()) || r.json["verdict"] == "fits_now", "{m}: {}", r.json);
    }
}

/// Kotak in the plan.
pub(super) fn kotak(plan: &Value) -> &Value {
    plan["accounts"].as_array().unwrap().iter().find(|a| a["name"] == "Kotak").unwrap()
}

/// A ₹30,000 Kotak debit at 10:00 on 10 Dec answered "invested": free money pays what it can and
/// Freedom the rest. Returns what Freedom was drawn.
pub(super) async fn invested_at_ten(t: &TestApp, s: &Session, p: &str) -> i64 {
    ok(t, s, "/api/ingest/parse", json!({"text": "Rs.30000 debited from A/c X2222 on 10Dec26 trf to ZERODHA Refno 430599991000."})).await;
    let txn = debit_id(t, s).await;
    ok(t, s, "/api/money/questions/answer", json!({"txn_id": txn, "parts": [{"kind": "invested", "amount_paise": 3_000_000}]})).await;
    let plan = summary(t, s).await;
    let drawn = goal(&plan, &format!("{p}em"))["drawn_paise"].as_i64().unwrap();
    assert!(drawn > 0, "Freedom pays what free money could not: {}", goal(&plan, &format!("{p}em")));
    assert_eq!(kotak(&plan)["gap"]["paise"].as_i64().unwrap_or(0), 0, "{}", kotak(&plan));
    drawn
}

/// C1 (probe P10): a take back made and moved at 12:00, after a withdrawal at 10:00 the same day was
/// answered, is not in the balance just before the withdrawal, so it is not moved as at it either:
/// Freedom's draw stands and Kotak shows no gap. The next day (P10b, the control) the same.
#[tokio::test]
async fn a_take_back_moved_later_the_same_day_keeps_an_earlier_draw() {
    for at in [LATER, datetime!(2026-12-11 04:30:00 UTC)] {
        let t = app_at(None, NOW).await;
        let s = person(&t).await;
        let p = seed(&t, &s).await;
        let drawn = invested_at_ten(&t, &s, &p).await;
        let then = app_at(Some(t.db.clone()), at).await;
        let tb = take_back(&then, &s, &p, 200_000).await;
        ok(&then, &s, "/api/wants/take-back/moved", json!({"take_back_id": tb})).await;
        let after = summary(&then, &s).await;
        assert_eq!(goal(&after, &format!("{p}em"))["drawn_paise"].as_i64(), Some(drawn), "{at}: a want action never changes a need's draw");
        assert_eq!(kotak(&after)["gap"]["paise"].as_i64().unwrap_or(0), 0, "{at}: no gap without a cause: {}", kotak(&after));
    }
}

/// C2 (probe P2d, S3-R34): on 12 Dec Want B (no repeat) is bought for what it holds from spending,
/// or put away through the Stage 2 route. Put away after the 10 Dec withdrawal, it was live then:
/// Freedom's draw stands, and Kotak shows no gap. Bringing it back clears when it was put away.
#[tokio::test]
async fn putting_an_envelope_away_later_keeps_an_earlier_draw() {
    for how in ["bought", "archive"] {
        let t = app_at(None, NOW).await;
        let s = person(&t).await;
        let p = seed(&t, &s).await;
        let b = format!("{p}b");
        let drawn = invested_at_ten(&t, &s, &p).await;
        let twelfth = datetime!(2026-12-12 04:30:00 UTC);
        let then = app_at(Some(t.db.clone()), twelfth).await;
        if how == "bought" {
            ok(&then, &s, "/api/wants/bought", json!({"goal_id": b, "price_paise": 300_000, "paid_from": {"from": "spending"}})).await;
        } else {
            ok(&then, &s, "/api/goals/archive", json!({"goal_id": b})).await;
        }
        let at: Option<String> = sqlx::query_scalar("SELECT archived_at FROM goals WHERE goal_id = ?").bind(&b).fetch_one(&t.db).await.unwrap();
        assert_eq!(at.as_deref(), Some("2026-12-12T04:30:00Z"), "{how}");
        let after = summary(&then, &s).await;
        assert_eq!(goal(&after, &format!("{p}em"))["drawn_paise"].as_i64(), Some(drawn), "{how}: a want action never changes a need's draw");
        assert_eq!(kotak(&after)["gap"]["paise"].as_i64().unwrap_or(0), 0, "{how}: no gap without a cause: {}", kotak(&after));
        if how == "archive" {
            // Again is a no-op: when it was put away stays.
            let later = app_at(Some(t.db.clone()), datetime!(2026-12-13 04:30:00 UTC)).await;
            ok(&later, &s, "/api/goals/archive", json!({"goal_id": b})).await;
            let again: Option<String> = sqlx::query_scalar("SELECT archived_at FROM goals WHERE goal_id = ?").bind(&b).fetch_one(&t.db).await.unwrap();
            assert_eq!(again, at);
            ok(&later, &s, "/api/goals/unarchive", json!({"goal_id": b})).await;
            let back: Option<String> = sqlx::query_scalar("SELECT archived_at FROM goals WHERE goal_id = ?").bind(&b).fetch_one(&t.db).await.unwrap();
            assert_eq!(back, None);
        }
    }
}

/// M2 / S3-R35: after "Fits if you take back ₹X" is applied, the take back waits to move; asking
/// again counts it as money already coming to personal, so it never proposes a second take back.
#[tokio::test]
async fn a_take_back_waiting_to_move_counts_when_asked_again() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    // Cash for the whole month, savings included, so personal money is really free.
    exec(&t, &s, &p, "UPDATE accounts SET balance_paise = 20000000, base_paise = 20000000 WHERE account_id = '{p}hdfc'").await;
    // The month's move is made: no envelope can be paused, so the answer is a take back.
    move_month(&t, &s, &p).await;
    let ask = json!({"amount_paise": just_over(&t, &s).await});
    let answer = ok(&t, &s, "/api/plan/afford", ask.clone()).await;
    assert_eq!(answer["verdict"], "fits_if", "{answer}");
    assert!(answer["steps"].as_array().unwrap().iter().all(|x| x["kind"] == "take_back"), "{answer}");
    ok(&t, &s, "/api/wants/afford/apply", json!({"ask": ask, "steps": answer["steps"]})).await;
    let again = ok(&t, &s, "/api/plan/afford", ask).await;
    assert_eq!(again["verdict"], "fits_now", "{again}");
    assert_eq!(again["steps"], json!([]), "no second take back: {again}");
    let terms = again["how"]["terms"].as_array().unwrap();
    assert!(terms.iter().any(|x| x["label"] == "Coming back from envelopes"), "{again}");
    assert!(again["say"].as_str().unwrap().contains("is on its way from Want B: move it first"), "{again}");
}

/// The S2-R50 pattern of C1 for the period's move (the final review's last triage line): the
/// month's savings tapped at 12:00, after a 10:00 withdrawal was answered, are not in the balance
/// just before it, so the goal money they brought is not counted there either: Freedom's draw
/// stands (it was the whole ₹30,000 when the move's goal money was dated by day). The next day
/// (the control) the same.
#[tokio::test]
async fn the_months_move_later_the_same_day_keeps_an_earlier_draw() {
    for at in [LATER, datetime!(2026-12-11 04:30:00 UTC)] {
        let t = app_at(None, NOW).await;
        let s = person(&t).await;
        let p = seed(&t, &s).await;
        let drawn = invested_at_ten(&t, &s, &p).await;
        let then = app_at(Some(t.db.clone()), at).await;
        move_month(&then, &s, &p).await;
        let after = summary(&then, &s).await;
        assert_eq!(goal(&after, &format!("{p}em"))["drawn_paise"].as_i64(), Some(drawn), "{at}");
        assert_eq!(kotak(&after)["gap"]["paise"].as_i64().unwrap_or(0), 0, "{at}: {}", kotak(&after));
    }
}

/// N1: the seed, plus a card paid from Kotak (billed on the 2nd, ₹6,000 due on 20 Dec) and a
/// yearly bill paid from Kotak (Insurance, due in March). Returns the prefix.
async fn seed_with_bills(t: &TestApp, s: &Session) -> String {
    let p = seed(t, s).await;
    exec(t, s, &p, "INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color, statement_day, due_day, pay_from_account_id)
        VALUES ('{p}visa', '{u}', 'Visa', 'HDFC', 0, 0, 2, 20, '{p}kotak')").await;
    exec(t, s, &p, "INSERT INTO card_snapshots (snapshot_id, card_id, total_due_paise, outstanding_paise, unbilled_spent_paise, unbilled_credit_paise, created_at)
        VALUES ('{p}snap', '{p}visa', 600000, 600000, 0, 0, '2026-12-03T06:00:00Z')").await;
    exec(t, s, &p, "INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, account_id, category, bucket, frequency, due_month, start_month, created_at) VALUES
        ('{p}ins', '{u}', 'Insurance', 1500000, 12, '{p}kotak', 'insurance', 'needs', 'yearly', 3, '2026-04', '2026-01-01T00:00:00Z')").await;
    p
}

/// N1 (the re-review's four scenarios): a ₹30,000 Kotak debit at 10:00 answered "invested" draws
/// on Freedom; at 12:00 the same day one more write follows. None of them is in the balance
/// just before the withdrawal, so none changes its draw: a card-bill tap, a contribution to
/// Freedom, a contribution to a want (a want never takes from a need) and a bill set-aside.
#[tokio::test]
async fn same_day_writes_after_an_answered_withdrawal_keep_its_draw() {
    let mut wrong = Vec::new();
    for what in ["card_tap", "need_contribution", "want_contribution", "set_aside"] {
        let t = app_at(None, NOW).await;
        let s = person(&t).await;
        let p = seed_with_bills(&t, &s).await;
        let drawn = invested_at_ten(&t, &s, &p).await;
        // The April start gives eleven deposits before March. Eight completed
        // months reserve ₹10,909.09 instead of ₹10,000 before the withdrawal.
        assert_eq!(drawn, 1_166_600 + (1_500_000 * 8 / 11 - 1_000_000));
        let then = app_at(Some(t.db.clone()), LATER).await;
        let before = summary(&then, &s).await;
        match what {
            "card_tap" => {
                let due = before["cards"].as_array().and_then(|c| c.first()).and_then(|c| c["due_date"].as_str()).unwrap_or("2026-12-20").to_string();
                ok(&then, &s, "/api/moves/record", json!({"kind": "card_bill", "key": format!("{p}visa:{due}"), "amount_paise": 600_000, "mode": "moved", "from_account_id": format!("{p}hdfc"), "to_account_id": format!("{p}kotak")})).await;
            }
            "need_contribution" => {
                ok(&then, &s, "/api/goals/contribute", json!({"goal_id": format!("{p}em"), "amount_paise": 500_000})).await;
            }
            "want_contribution" => {
                ok(&then, &s, "/api/goals/contribute", json!({"goal_id": format!("{p}a"), "amount_paise": 500_000})).await;
            }
            _ => {
                exec(&t, &s, &p, "INSERT INTO bill_set_asides (set_aside_id, user_id, commitment_id, due_on, amount_paise, created_at) VALUES ('{p}sa', '{u}', '{p}ins', '2027-03-12', 200000, '2026-12-10T06:30:00Z')").await;
            }
        }
        let after = summary(&then, &s).await;
        let now_drawn = goal(&after, &format!("{p}em"))["drawn_paise"].as_i64();
        if now_drawn != Some(drawn) {
            wrong.push(format!("{what}: Freedom drawn {drawn} became {now_drawn:?}"));
        }
        if what == "want_contribution" && goal(&after, &format!("{p}em"))["saved_paise"] != goal(&before, &format!("{p}em"))["saved_paise"] {
            wrong.push("a want took from a need".to_string());
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// S2-R45, the re-review's draw instability: the month's move at 08:00, then at 10:00 a Kotak
/// withdrawal ₹1,666 bigger than the free money, answered "invested". The goal sync used to
/// re-share the move toward the drawn Freedom on each request, so the same draw read ₹14,994,
/// then ₹21,658, then ₹21,666. Read again and again, on later days too, it stays ₹1,666.
#[tokio::test]
async fn a_past_withdrawals_draw_is_the_same_on_every_read() {
    let early = datetime!(2026-12-10 02:30:00 UTC);
    let t = app_at(None, early).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    exec(&t, &s, &p, "UPDATE accounts SET balance_as_of = '2026-12-09T00:00:00Z' WHERE account_id LIKE '{p}%'").await;
    move_month(&t, &s, &p).await;
    let free = kotak(&summary(&t, &s).await)["free"]["paise"].as_i64().unwrap();
    let w = free / 100 + 1666;
    let at10 = app_at(Some(t.db.clone()), NOW).await;
    ok(&at10, &s, "/api/ingest/parse", json!({"text": format!("Rs.{w} debited from A/c X2222 on 10Dec26 trf to ZERODHA Refno 430599997700.")})).await;
    let txn = debit_id(&t, &s).await;
    ok(&at10, &s, "/api/money/questions/answer", json!({"txn_id": txn, "parts": [{"kind": "invested", "amount_paise": w * 100}]})).await;
    let mut seen = Vec::new();
    for day in [NOW, datetime!(2026-12-11 04:30:00 UTC), datetime!(2026-12-12 04:30:00 UTC)] {
        let at = app_at(Some(t.db.clone()), day).await;
        for _ in 0..3 {
            seen.push(goal(&summary(&at, &s).await, &format!("{p}em"))["drawn_paise"].as_i64().unwrap());
        }
    }
    assert_eq!(seen, vec![166_600; 9], "the draw is fixed at the withdrawal");
}

/// N1, the e2e's case: a contribution recorded in the same second as a withdrawal's instant was
/// recorded first (a withdrawal's instant is no earlier than its text reaching joy), so it is in the
/// money the withdrawal drew on, as one a minute earlier is.
#[tokio::test]
async fn a_contribution_in_the_withdrawals_own_second_counts_before_it() {
    let mut drawn = Vec::new();
    for at in [datetime!(2026-12-10 04:29:00 UTC), NOW] {
        let t = app_at(None, at).await;
        let s = person(&t).await;
        let p = seed_with_bills(&t, &s).await;
        ok(&t, &s, "/api/goals/contribute", json!({"goal_id": format!("{p}em"), "amount_paise": 500_000})).await;
        drawn.push(invested_at_ten(&app_at(Some(t.db.clone()), NOW).await, &s, &p).await);
    }
    assert_eq!(drawn[1], drawn[0], "{drawn:?}");
}

/// N3 / S3-R37: the month's move in two parts. 95% of it at 08:00, a Kotak withdrawal ₹1,666 over the
/// free money at 10:00 answered "invested", the last 5% (or 10%) at 12:00. Each move has its own rows
/// (Stage 4 Task 0), so after the second move the draw and Kotak's free money are the same on every
/// read, and each read settles within the passes (it writes nothing); `moves_per_move.rs` checks the
/// draw is the one from before the second move.
#[tokio::test]
async fn a_second_move_of_the_month_leaves_the_reads_steady() {
    for last in [20, 10] {
        second_move_reads_steady(last).await;
    }
}

/// The second move is `1/last` of the allocation.
async fn second_move_reads_steady(last: i64) {
    let early = datetime!(2026-12-10 02:30:00 UTC);
    let t = app_at(None, early).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    exec(&t, &s, &p, "UPDATE accounts SET balance_as_of = '2026-12-09T00:00:00Z' WHERE account_id LIKE '{p}%'").await;
    let plan = summary(&t, &s).await;
    let key = plan["period"]["start"].as_str().unwrap().to_string();
    let alloc = plan["budget"]["allocation_paise"].as_i64().unwrap();
    let first = alloc - alloc / last;
    let tap = |amount: i64| json!({"kind": "allocation", "key": key, "amount_paise": amount, "mode": "moved", "from_account_id": format!("{p}hdfc"), "to_account_id": format!("{p}kotak")});
    ok(&t, &s, "/api/moves/record", tap(first)).await;
    let free = kotak(&summary(&t, &s).await)["free"]["paise"].as_i64().unwrap();
    let w = free / 100 + 1666;
    let at10 = app_at(Some(t.db.clone()), NOW).await;
    ok(&at10, &s, "/api/ingest/parse", json!({"text": format!("Rs.{w} debited from A/c X2222 on 10Dec26 trf to ZERODHA Refno 430599997700.")})).await;
    let txn = debit_id(&t, &s).await;
    ok(&at10, &s, "/api/money/questions/answer", json!({"txn_id": txn, "parts": [{"kind": "invested", "amount_paise": w * 100}]})).await;
    let later = app_at(Some(t.db.clone()), LATER).await;
    ok(&later, &s, "/api/moves/record", tap(alloc - first)).await;
    let mut reads = Vec::new();
    for _ in 0..12 {
        let before = goal_rows(&t, &p).await;
        let plan = summary(&later, &s).await;
        assert_eq!(goal_rows(&t, &p).await, before, "a read after settling writes nothing");
        reads.push((goal(&plan, &format!("{p}em"))["drawn_paise"].as_i64().unwrap(), kotak(&plan)["free"]["paise"].as_i64().unwrap()));
    }
    assert!(reads.iter().all(|r| *r == reads[0]), "{reads:?}");
}

/// Every goal contribution row of the seed's goals.
async fn goal_rows(t: &TestApp, p: &str) -> Vec<(String, i64, String)> {
    sqlx::query_as("SELECT goal_id, amount_paise, on_day FROM goal_contributions WHERE goal_id LIKE ? ORDER BY id").bind(format!("{p}%")).fetch_all(&t.db).await.unwrap()
}

/// S6-R1 (I4): an envelope bought on a card keeps its money in Kotak as that card's money; nothing
/// moves to HDFC, and another person's card is 404.
#[tokio::test]
async fn bought_on_a_card_keeps_the_money_in_kotak_as_card_money() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    exec(&t, &s, &p, "INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color, statement_day, due_day, pay_from_account_id)
        VALUES ('{p}main', '{u}', 'Main Card', 'ACME', 1, 2, 23, 13, '{p}kotak')").await;
    let b = format!("{p}b");
    let before = summary(&t, &s).await;
    let saved = goal(&before, &b)["saved_paise"].as_i64().unwrap();
    let card_money = earmark(&before, "Kotak", "card_money");
    let other = person(&t).await;
    let q = seed(&t, &other).await;
    exec(&t, &other, &q, "INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color) VALUES ('{p}theirs', '{u}', 'Theirs', 'ACME', 1, 2)").await;
    let r = post_as(&t, &s, "/api/wants/bought", json!({"goal_id": b, "price_paise": saved, "paid_from": {"from": "card", "card_id": format!("{q}theirs")}})).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND, "{}", r.text);

    let out = ok(&t, &s, "/api/wants/bought", json!({"goal_id": b, "price_paise": saved, "paid_from": {"from": "card", "card_id": format!("{p}main")}})).await;
    assert!(out["say"].as_str().unwrap().contains("Main Card"), "{out}");
    let after = summary(&t, &s).await;
    assert_eq!(earmark(&after, "Kotak", "card_money") - card_money, saved, "held for the card's bill");
    assert_eq!(earmark(&after, "Kotak", "to_move_back"), 0, "nothing goes back to HDFC");
    assert_eq!(balance(&t, &p, "kotak").await, KOTAK);
    let held: i64 = t.scalar(&format!("SELECT COUNT(*) FROM take_backs WHERE card_id = '{p}main' AND amount_paise = {saved}")).await;
    assert_eq!(held, 1);
}

/// Two take backs of one amount, each with its own debit: A's from the day before it was made, B's
/// from its own day. Tapped days apart, each finds one, and Kotak falls by the two debits alone.
#[tokio::test]
async fn two_like_take_backs_each_find_a_debit() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let on = |day: u8| NOW.replace_day(day).unwrap();
    bank_shows(&t, &s, 1000, "11Dec26", on(11), 430_599_992_100, false).await;
    let a = take_back(&app_at(Some(t.db.clone()), on(12)).await, &s, &p, 100_000).await;
    let b = take_back(&app_at(Some(t.db.clone()), on(13)).await, &s, &p, 100_000).await;
    bank_shows(&t, &s, 1000, "13Dec26", on(13), 430_599_992_200, false).await;
    for (id, day) in [(a, 14), (b, 17)] {
        ok(&app_at(Some(t.db.clone()), on(day)).await, &s, "/api/wants/take-back/moved", json!({"take_back_id": id})).await;
    }
    assert_eq!(balance(&t, &p, "kotak").await, KOTAK - 200_000);
}
