//! A tap the bank shows in parts (S2-R50): the rest of it, seen after the ±3 days the first part
//! has, still links to the tap within the 45-day question window; and "I moved less"
//! (`POST /api/moves/less {move_id}`) shrinks a tap to what the bank showed.
//! The seed is the gold fixture (as `probes.rs`) without its withdrawal.

use axum::http::{Method, StatusCode};
use joy_next::{http::build_router_with, state::AppState};
use serde_json::{Value, json};
use time::{OffsetDateTime, macros::datetime};

use crate::common::{app_with, Res, Session, TestApp, COUNTER};

/// 10 Dec 2026, 10:00 in India.
const NOW: OffsetDateTime = datetime!(2026-12-10 04:30:00 UTC);
/// Two hours later.
const LATER: OffsetDateTime = datetime!(2026-12-10 06:30:00 UTC);
const TAP: i64 = 2_000_000;

async fn app_at(db: Option<sqlx::SqlitePool>, at: OffsetDateTime) -> TestApp {
    match db {
        None => app_with(|s| s.at(at), |_| axum::Router::new()).await,
        Some(db) => TestApp { app: build_router_with(AppState::for_tests(db.clone()).at(at), axum::Router::new()), db },
    }
}

async fn person(t: &TestApp) -> Session {
    let real = TestApp { app: build_router_with(AppState::for_tests(t.db.clone()), axum::Router::new()), db: t.db.clone() };
    real.sign_up(&format!("taps{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed))).await
}

async fn get_as(t: &TestApp, s: &Session, path: &str) -> Res {
    t.call(Method::GET, path, &[("authorization", &s.bearer())], None).await
}

async fn post_as(t: &TestApp, s: &Session, path: &str, body: Value) -> Res {
    t.call(Method::POST, path, &[("authorization", &s.bearer())], Some(body)).await
}

async fn ok(t: &TestApp, s: &Session, path: &str, body: Value) -> Value {
    let r = post_as(t, s, path, body.clone()).await;
    assert!(r.status.is_success(), "{path} {body}: {} {}", r.status, r.text);
    r.json
}

async fn exec(t: &TestApp, s: &Session, p: &str, sql: &str) {
    t.exec(&sql.replace("{u}", &s.user_id).replace("{p}", p)).await;
}

/// The gold fixture (HDFC spending, Kotak reserve ₹52,334, three goals, a set-aside), no withdrawal.
async fn seed(t: &TestApp, s: &Session) -> String {
    let p = format!("t{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    exec(t, s, &p, "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, locked, balance_as_of, balance_source, last_4_digits) VALUES
        ('{p}hdfc', '{u}', 'HDFC', 'bank', 3500000, 3500000, 'spending', 0, '2026-12-10T00:00:00Z', 'typed', '1111'),
        ('{p}kotak', '{u}', 'Kotak', 'bank', 5233400, 5233400, 'reserve', 0, '2026-12-10T00:00:00Z', 'typed', '2222')").await;
    exec(t, s, &p, "INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at)
        VALUES ('{p}pay', '{u}', 'Salary', 9500000, 30, '{p}hdfc', '2026-01-01T00:00:00Z')").await;
    exec(t, s, &p, "INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, account_id, category, bucket, frequency, due_month, start_month, created_at) VALUES
        ('{p}rent', '{u}', 'Rent', 2200000, 3, '{p}hdfc', 'rent', 'needs', 'monthly', NULL, NULL, '2026-01-01T00:00:00Z'),
        ('{p}sip', '{u}', 'SIP', 3000000, 7, '{p}hdfc', 'sip', 'savings', 'monthly', NULL, NULL, '2026-01-01T00:00:00Z'),
        ('{p}ins', '{u}', 'Insurance', 1149600, 12, '{p}kotak', 'insurance', 'needs', 'yearly', 1, '2027-01', '2026-01-01T00:00:00Z')").await;
    exec(t, s, &p, "INSERT INTO user_settings (user_id, spending_paise, allocation_day) VALUES ('{u}', 1900000, 2)").await;
    exec(t, s, &p, "INSERT INTO goals (goal_id, user_id, name, kind, target_paise, priority, created_at, bucket, target_date, repeat_months) VALUES
        ('{p}em', '{u}', 'Emergency', 'emergency', 3000000, 1, '2026-01-01T00:00:00Z', 'needs', NULL, NULL),
        ('{p}bk', '{u}', 'Backup', 'emergency', 10000000, 2, '2026-01-01T00:00:00Z', 'needs', '2027-12-01', NULL),
        ('{p}perf', '{u}', 'Want B', 'custom', 400000, 4, '2026-01-01T00:00:00Z', 'wants', '2027-02-01', 4)").await;
    exec(t, s, &p, "INSERT INTO goal_contributions (goal_id, amount_paise, on_day, created_at) VALUES
        ('{p}em', 2000000, '2026-08-01', '2026-08-01T00:00:00Z'), ('{p}bk', 634500, '2026-08-01', '2026-08-01T00:00:00Z'), ('{p}perf', 300000, '2026-08-01', '2026-08-01T00:00:00Z')").await;
    exec(t, s, &p, "INSERT INTO bill_set_asides (set_aside_id, user_id, commitment_id, due_on, amount_paise, created_at)
        VALUES ('{p}sa', '{u}', '{p}ins', '2027-01-12', 95800, '2026-11-01T00:00:00Z')").await;
    p
}

async fn summary(t: &TestApp, s: &Session) -> Value {
    let r = get_as(t, s, "/api/dashboard/summary").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json
}

/// Every earmark of every account, as (account name, kind).
fn kinds(plan: &Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for a in plan["accounts"].as_array().unwrap() {
        for m in a["earmarks"].as_array().unwrap() {
            out.push((a["name"].as_str().unwrap().to_string(), m["kind"].as_str().unwrap().to_string()));
        }
    }
    out
}

fn tapped_cause(plan: &Value) -> bool {
    plan["accounts"].as_array().unwrap().iter().any(|a| a["gap"]["causes"].as_array().is_some_and(|c| c.iter().any(|c| c["tapped"] == true)))
}

/// The period's move tapped as `amount`, then a transfer of `seen` rupees in both banks two hours
/// later. Returns the tap's id.
async fn tap_and_see(t: &TestApp, s: &Session, p: &str, amount: i64, seen: i64, refs: (u64, u64)) -> String {
    let key = summary(t, s).await["period"]["start"].as_str().unwrap().to_string();
    let r = ok(t, s, "/api/moves/record", json!({"kind":"allocation","key":key,"amount_paise":amount,"mode":"moved","from_account_id":format!("{p}hdfc"),"to_account_id":format!("{p}kotak")})).await;
    let later = app_at(Some(t.db.clone()), LATER).await;
    ok(&later, s, "/api/ingest/parse", json!({"text": format!("Rs.{seen} debited from A/c X1111 on 10Dec26 trf to SELF Refno {}.", refs.0)})).await;
    ok(&later, s, "/api/ingest/parse", json!({"text": format!("Dear User, your A/c X2222-credited by Rs.{seen} on 10Dec26 transfer from ANJAL Ref No {} -BANK", refs.1)})).await;
    r["move_id"].as_str().unwrap().to_string()
}

fn unseen(list: &Value, id: &str) -> Option<i64> {
    list.as_array().unwrap().iter().find(|m| m["move_id"] == id).and_then(|m| m["unseen_paise"].as_i64())
}

async fn goal_money(t: &TestApp, s: &Session) -> i64 {
    t.scalar(&format!("SELECT COALESCE(SUM(c.amount_paise), 0) FROM goal_contributions c JOIN goals g ON g.goal_id = c.goal_id WHERE g.user_id = '{}'", s.user_id)).await
}

/// S2-R50 (b), the reviewer's probe: a ₹20,000 tap, ₹12,000 seen on day 0, the ₹8,000 rest seen on
/// day 1 and (separately) on day 5, after the ±3 days. Either way the rest is the tap's: nothing
/// unseen, no "Tapped, not seen yet", savings moved ₹20,000 (no second ₹8,000 allocation), and the
/// goal money the tap brought stands.
#[tokio::test]
async fn a_taps_rest_after_three_days_links_to_the_tap() {
    for (n, (day, at)) in [("11Dec26", datetime!(2026-12-11 06:30:00 UTC)), ("15Dec26", datetime!(2026-12-15 06:30:00 UTC))].into_iter().enumerate() {
        let t = app_at(None, NOW).await;
        let s = person(&t).await;
        let p = seed(&t, &s).await;
        let base = 430_599_990_100 + n as u64 * 10;
        let id = tap_and_see(&t, &s, &p, TAP, 12000, (base, base + 1)).await;
        let later = app_at(Some(t.db.clone()), LATER).await;
        let partly = summary(&later, &s).await;
        assert!(kinds(&partly).iter().any(|k| k.1 == "tapped_not_seen"), "{day}: the rest is earmarked while unseen");
        let goals_then = goal_money(&t, &s).await;
        let rest = app_at(Some(t.db.clone()), at).await;
        ok(&rest, &s, "/api/ingest/parse", json!({"text": format!("Rs.8000 debited from A/c X1111 on {day} trf to SELF Refno {}.", base + 2)})).await;
        ok(&rest, &s, "/api/ingest/parse", json!({"text": format!("Dear User, your A/c X2222-credited by Rs.8000 on {day} transfer from ANJAL Ref No {} -BANK", base + 3)})).await;
        let done = summary(&rest, &s).await;
        assert_eq!(unseen(&get_as(&rest, &s, "/api/moves/list").await.json, &id), Some(0), "{day}");
        assert!(!kinds(&done).iter().any(|k| k.1 == "tapped_not_seen"), "{day}: {:?}", kinds(&done));
        assert!(!tapped_cause(&done), "{day}");
        let money: Vec<(i64, String)> = sqlx::query_as("SELECT amount_paise, source FROM moves WHERE user_id = ? AND amount_paise > 0 ORDER BY rowid").bind(&s.user_id).fetch_all(&t.db).await.unwrap();
        assert_eq!(money, [(TAP, "tap".to_string())], "{day}: savings moved once, by the tap");
        assert_eq!(goal_money(&t, &s).await, goals_then, "{day}: goal sync unchanged");
        let bal = |id: &str| format!("SELECT balance_paise FROM accounts WHERE account_id = '{p}{id}'");
        assert_eq!(t.scalar(&bal("kotak")).await, 5_233_400 + TAP, "{day}");
        assert_eq!(t.scalar(&bal("hdfc")).await, 3_500_000 - TAP, "{day}");
    }
}

/// S2-R50 (b): "I moved less". A ₹20,000 tap of which the bank showed ₹12,000: the tap becomes
/// ₹12,000, the "Tapped, not seen yet" earmark goes, and Safe to Spend is what a ₹12,000 tap seen
/// in full gives.
#[tokio::test]
async fn moved_less_shrinks_the_tap() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let id = tap_and_see(&t, &s, &p, TAP, 12000, (430_599_990_201, 430_599_990_202)).await;
    let later = app_at(Some(t.db.clone()), LATER).await;
    let auth = s.bearer();
    let headers = [("authorization", auth.as_str()), ("idempotency-key", "less-1")];
    let r = later.call(Method::POST, "/api/moves/less", &headers, Some(json!({"move_id": id}))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let amount = t.scalar(&format!("SELECT amount_paise FROM moves WHERE move_id = '{id}'")).await;
    assert_eq!(amount, 1_200_000);
    let after = summary(&later, &s).await;
    assert_eq!(r.json["safe_to_spend"], after["safe_to_spend"], "the route returns the plan the next GET shows");
    assert!(!kinds(&after).iter().any(|k| k.1 == "tapped_not_seen"), "{:?}", kinds(&after));
    assert!(!tapped_cause(&after));
    assert_eq!(unseen(&get_as(&later, &s, "/api/moves/list").await.json, &id), Some(0));
    // Sent again under the same key: done once.
    let again = later.call(Method::POST, "/api/moves/less", &headers, Some(json!({"move_id": id}))).await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.text);

    // The same person had tapped ₹12,000 and the bank showed all of it.
    let t2 = app_at(None, NOW).await;
    let s2 = person(&t2).await;
    let p2 = seed(&t2, &s2).await;
    tap_and_see(&t2, &s2, &p2, 1_200_000, 12000, (430_599_990_203, 430_599_990_204)).await;
    let as_if = summary(&app_at(Some(t2.db.clone()), LATER).await, &s2).await;
    assert_eq!(after["safe_to_spend"]["paise"], as_if["safe_to_spend"]["paise"]);
    let goals = |plan: &Value| plan["budget"]["goals"].as_array().unwrap().iter().map(|g| (g["name"].clone(), g["saved_paise"].clone(), g["this_month_paise"].clone())).collect::<Vec<_>>();
    assert_eq!(goals(&after), goals(&as_if));
}

/// "I moved less" only shrinks a tap the bank has shown part of; anyone else's move is not found.
#[tokio::test]
async fn moved_less_needs_a_partly_seen_tap_of_yours() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let key = summary(&t, &s).await["period"]["start"].as_str().unwrap().to_string();
    let r = ok(&t, &s, "/api/moves/record", json!({"kind":"allocation","key":key,"amount_paise":TAP,"mode":"moved","from_account_id":format!("{p}hdfc"),"to_account_id":format!("{p}kotak")})).await;
    let id = r["move_id"].as_str().unwrap().to_string();
    let r = post_as(&t, &s, "/api/moves/less", json!({"move_id": id})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "nothing seen yet: undo it instead. {}", r.text);
    let other = person(&t).await;
    assert_eq!(post_as(&t, &other, "/api/moves/less", json!({"move_id": id})).await.status, StatusCode::NOT_FOUND);
    assert_eq!(post_as(&t, &s, "/api/moves/less", json!({"move_id": "nope"})).await.status, StatusCode::NOT_FOUND);
    assert_eq!(t.scalar(&format!("SELECT amount_paise FROM moves WHERE move_id = '{id}'")).await, TAP);
}

/// HDFC's earmarks as (kind, paise).
fn hdfc_marks(plan: &Value) -> Vec<(String, i64)> {
    let a = plan["accounts"].as_array().unwrap().iter().find(|a| a["name"] == "HDFC").unwrap();
    a["earmarks"].as_array().unwrap().iter().map(|m| (m["kind"].as_str().unwrap().to_string(), m["paise"].as_i64().unwrap())).collect()
}

/// S3-R1 (fix round 1, I-1): "I moved less" on a ₹20,000 tap seen as ₹12,000, then the ₹8,000 rest
/// shows anyway, the next day and (separately) five days on. The tap, shown in full, takes no more
/// pairs: the ₹8,000 is its own bank allocation. Savings moved ₹20,000, and the plan (Safe to
/// Spend, HDFC's "Savings to move") is what a ₹20,000 move seen in full gives; balances are right.
#[tokio::test]
async fn a_rest_seen_after_moved_less_is_its_own_allocation() {
    for (n, (day, at)) in [("11Dec26", datetime!(2026-12-11 06:30:00 UTC)), ("15Dec26", datetime!(2026-12-15 06:30:00 UTC))].into_iter().enumerate() {
        let t = app_at(None, NOW).await;
        let s = person(&t).await;
        let p = seed(&t, &s).await;
        let base = 430_599_990_300 + n as u64 * 10;
        let id = tap_and_see(&t, &s, &p, TAP, 12000, (base, base + 1)).await;
        ok(&app_at(Some(t.db.clone()), LATER).await, &s, "/api/moves/less", json!({"move_id": id})).await;
        let rest = app_at(Some(t.db.clone()), at).await;
        ok(&rest, &s, "/api/ingest/parse", json!({"text": format!("Rs.8000 debited from A/c X1111 on {day} trf to SELF Refno {}.", base + 2)})).await;
        ok(&rest, &s, "/api/ingest/parse", json!({"text": format!("Dear User, your A/c X2222-credited by Rs.8000 on {day} transfer from ANJAL Ref No {} -BANK", base + 3)})).await;
        let done = summary(&rest, &s).await;
        let money: Vec<(i64, String)> = sqlx::query_as("SELECT amount_paise, source FROM moves WHERE user_id = ? AND amount_paise > 0 ORDER BY rowid").bind(&s.user_id).fetch_all(&t.db).await.unwrap();
        assert_eq!(money.iter().map(|m| m.0).sum::<i64>(), TAP, "{day}: savings moved ₹20,000: {money:?}");
        assert_eq!(money.iter().filter(|m| m.1 == "bank").map(|m| m.0).sum::<i64>(), 800_000, "{day}: the rest is its own allocation: {money:?}");
        let bal = |id: &str| format!("SELECT balance_paise FROM accounts WHERE account_id = '{p}{id}'");
        assert_eq!(t.scalar(&bal("kotak")).await, 5_233_400 + TAP, "{day}");
        assert_eq!(t.scalar(&bal("hdfc")).await, 3_500_000 - TAP, "{day}");
        assert!(!kinds(&done).iter().any(|k| k.1 == "tapped_not_seen"), "{day}");

        // The same person had tapped ₹20,000 and the bank showed all of it.
        let t2 = app_at(None, NOW).await;
        let s2 = person(&t2).await;
        let p2 = seed(&t2, &s2).await;
        tap_and_see(&t2, &s2, &p2, TAP, 20000, (base + 4, base + 5)).await;
        let as_if = summary(&app_at(Some(t2.db.clone()), at).await, &s2).await;
        assert_eq!(hdfc_marks(&done), hdfc_marks(&as_if), "{day}: no savings to move for money already moved");
        assert_eq!(done["safe_to_spend"]["paise"], as_if["safe_to_spend"]["paise"], "{day}");
    }
}

/// S3-R1: after "I moved less" (₹20,000 tap shrunk to the ₹12,000 shown), a later transfer of
/// exactly ₹12,000 is not the tap again: it is its own allocation.
#[tokio::test]
async fn an_exact_pair_after_moved_less_is_its_own_allocation() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let id = tap_and_see(&t, &s, &p, TAP, 12000, (430_599_990_401, 430_599_990_402)).await;
    let later = app_at(Some(t.db.clone()), LATER).await;
    ok(&later, &s, "/api/moves/less", json!({"move_id": id})).await;
    ok(&later, &s, "/api/ingest/parse", json!({"text": "Rs.12000 debited from A/c X1111 on 11Dec26 trf to SELF Refno 430599990403."})).await;
    ok(&later, &s, "/api/ingest/parse", json!({"text": "Dear User, your A/c X2222-credited by Rs.12000 on 11Dec26 transfer from ANJAL Ref No 430599990404 -BANK"})).await;
    let money: Vec<(i64, String)> = sqlx::query_as("SELECT amount_paise, source FROM moves WHERE user_id = ? AND amount_paise > 0 ORDER BY rowid").bind(&s.user_id).fetch_all(&t.db).await.unwrap();
    assert_eq!(money.iter().map(|m| m.0).sum::<i64>(), 2_400_000, "{money:?}");
    let bal = |id: &str| format!("SELECT balance_paise FROM accounts WHERE account_id = '{p}{id}'");
    assert_eq!(t.scalar(&bal("kotak")).await, 5_233_400 + 2_400_000);
    assert_eq!(t.scalar(&bal("hdfc")).await, 3_500_000 - 2_400_000);
}

/// One ₹10,000 tap paid as `parts` (rupees; the first on 10 Dec, the rest on 11 Dec), as pairs in
/// both banks or as Kotak credits only. Whatever the shape, nothing stays "tapped, not seen yet",
/// and each balance moved once. As pairs, savings moved is what reached Kotak (a bigger part
/// covers the tap's rest and its excess is its own allocation, S3-R3); as credits only it is the
/// tap, the excess waiting for its debit (S3-R5).
async fn paid_in(n: u64, name: &str, parts: &[i64], debits: bool) {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let key = summary(&t, &s).await["period"]["start"].as_str().unwrap().to_string();
    let id = ok(&t, &s, "/api/moves/record", json!({"kind":"allocation","key":key,"amount_paise":1_000_000,"mode":"moved","from_account_id":format!("{p}hdfc"),"to_account_id":format!("{p}kotak")})).await["move_id"].as_str().unwrap().to_string();
    for (i, r) in parts.iter().enumerate() {
        let (day, at) = if i == 0 { ("10Dec26", LATER) } else { ("11Dec26", datetime!(2026-12-11 06:30:00 UTC)) };
        let a = app_at(Some(t.db.clone()), at).await;
        let refno = 430_599_980_000 + n * 100 + i as u64 * 2;
        if debits {
            ok(&a, &s, "/api/ingest/parse", json!({"text": format!("Rs.{r} debited from A/c X1111 on {day} trf to SELF Refno {refno}.")})).await;
        }
        ok(&a, &s, "/api/ingest/parse", json!({"text": format!("Dear User, your A/c X2222-credited by Rs.{r} on {day} transfer from ANJAL Ref No {} -BANK", refno + 1)})).await;
    }
    let a = app_at(Some(t.db.clone()), datetime!(2026-12-11 08:30:00 UTC)).await;
    let total: i64 = parts.iter().sum::<i64>() * 100;
    let plan = summary(&a, &s).await;
    assert_eq!(unseen(&get_as(&a, &s, "/api/moves/list").await.json, &id), Some(0), "{name}");
    assert!(!kinds(&plan).iter().any(|k| k.1 == "tapped_not_seen"), "{name}: {:?}", kinds(&plan));
    assert!(!tapped_cause(&plan), "{name}");
    let moved: i64 = t.scalar(&format!("SELECT COALESCE(SUM(amount_paise), 0) FROM moves WHERE user_id = '{}' AND mode = 'moved' AND NOT (source = 'bank' AND to_txn_id IS NULL)", s.user_id)).await;
    // S3-R5: a credit's excess with no debit is not counted until its debit arrives.
    assert_eq!(moved, if debits { total.max(1_000_000) } else { 1_000_000 }, "{name}: savings moved");
    let bal = |id: &str| format!("SELECT balance_paise FROM accounts WHERE account_id = '{p}{id}'");
    assert_eq!(t.scalar(&bal("kotak")).await, 5_233_400 + total.max(1_000_000), "{name}: Kotak");
    assert_eq!(t.scalar(&bal("hdfc")).await, 3_500_000 - if debits { total } else { 1_000_000 }, "{name}: HDFC");
}

/// S3-R3 (fix round 2): a ₹10,000 tap paid as two ₹6,000 transfers within ±3 days: the second
/// covers the ₹4,000 rest and its ₹2,000 excess is its own allocation (savings moved ₹12,000).
/// S3-R5: as credits only, the excess has no debit yet and is not counted (₹10,000).
#[tokio::test]
async fn one_tap_paid_as_two_bigger_transfers() {
    paid_in(0, "6+6 pairs", &[6000, 6000], true).await;
    paid_in(1, "6+6 credits only", &[6000, 6000], false).await;
}

/// S3-R3: one transfer bigger than the whole tap covers it; the ₹2,000 excess is its own allocation
/// (S3-R5: once its debit is seen; a ₹12,000 credit alone counts ₹10,000).
#[tokio::test]
async fn one_transfer_bigger_than_the_tap_counts_its_excess() {
    paid_in(2, "12 pair", &[12000], true).await;
    paid_in(3, "12 credit only", &[12000], false).await;
}

/// The shapes that already held stay as they were (fix round 2, item 3).
#[tokio::test]
async fn earlier_tap_shapes_stay_counted_once() {
    paid_in(4, "4+3+3 pairs", &[4000, 3000, 3000], true).await;
    paid_in(5, "4+3+3 credits only", &[4000, 3000, 3000], false).await;
    paid_in(6, "10 pair", &[10000], true).await;
    paid_in(7, "6 then 4 pairs", &[6000, 4000], true).await;
}

/// S3-R3 and undo: a ₹10,000 tap shown by a ₹12,000 transfer (₹2,000 split off on its own), then
/// undone: the whole ₹12,000 is joy's own split again, counted once, and the balances keep it.
#[tokio::test]
async fn undoing_a_tap_with_an_excess_gives_the_whole_transfer_back() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let id = tap_and_see(&t, &s, &p, 1_000_000, 12000, (430_599_990_501, 430_599_990_502)).await;
    let later = app_at(Some(t.db.clone()), LATER).await;
    ok(&later, &s, "/api/moves/undo", json!({"move_id": id})).await;
    let money: Vec<(i64, String)> = sqlx::query_as("SELECT amount_paise, source FROM moves WHERE user_id = ? AND amount_paise > 0 ORDER BY rowid").bind(&s.user_id).fetch_all(&t.db).await.unwrap();
    assert_eq!(money.iter().map(|m| m.0).sum::<i64>(), 1_200_000, "{money:?}");
    assert!(money.iter().all(|m| m.1 == "bank"), "{money:?}");
    let bal = |id: &str| format!("SELECT balance_paise FROM accounts WHERE account_id = '{p}{id}'");
    assert_eq!(t.scalar(&bal("kotak")).await, 5_233_400 + 1_200_000);
    assert_eq!(t.scalar(&bal("hdfc")).await, 3_500_000 - 1_200_000);
}

/// A step of a tap's transfers: rupees, day (0 = 10 Dec, 1 = 11 Dec, 2 = 12 Dec), and whether the
/// debit and the credit are seen.
type Step = (i64, u8, bool, bool);

/// What one ₹10,000 tap and `steps` leave: the plan, savings moved, HDFC and Kotak.
struct Shape {
    plan: Value,
    moved: i64,
    hdfc: i64,
    kotak: i64,
    unseen: Option<i64>,
}

async fn shape(n: u64, steps: &[Step], hdfc_start: i64) -> Shape {
    shape_then(n, steps, hdfc_start, false).await
}

/// [`shape`], the tap undone at the end when `undo`.
async fn shape_then(n: u64, steps: &[Step], hdfc_start: i64, undo: bool) -> Shape {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    exec(&t, &s, &p, &format!("UPDATE accounts SET balance_paise = {hdfc_start}, base_paise = {hdfc_start} WHERE account_id = '{{p}}hdfc'")).await;
    let key = summary(&t, &s).await["period"]["start"].as_str().unwrap().to_string();
    let id = ok(&t, &s, "/api/moves/record", json!({"kind":"allocation","key":key,"amount_paise":1_000_000,"mode":"moved","from_account_id":format!("{p}hdfc"),"to_account_id":format!("{p}kotak")})).await["move_id"].as_str().unwrap().to_string();
    for (i, (r, d, debit, credit)) in steps.iter().enumerate() {
        let (day, at) = match d {
            0 => ("10Dec26", LATER),
            1 => ("11Dec26", datetime!(2026-12-11 06:30:00 UTC)),
            _ => ("12Dec26", datetime!(2026-12-12 06:30:00 UTC)),
        };
        let a = app_at(Some(t.db.clone()), at).await;
        let refno = 430_599_970_000 + n * 100 + i as u64 * 2;
        if *debit {
            ok(&a, &s, "/api/ingest/parse", json!({"text": format!("Rs.{r} debited from A/c X1111 on {day} trf to SELF Refno {refno}.")})).await;
        }
        if *credit {
            ok(&a, &s, "/api/ingest/parse", json!({"text": format!("Dear User, your A/c X2222-credited by Rs.{r} on {day} transfer from ANJAL Ref No {} -BANK", refno + 1)})).await;
        }
    }
    let a = app_at(Some(t.db.clone()), datetime!(2026-12-12 08:30:00 UTC)).await;
    if undo {
        ok(&a, &s, "/api/moves/undo", json!({"move_id": id})).await;
    }
    let plan = summary(&a, &s).await;
    // No bank row is claimed for more than it is: a cover row claims the tap's share of it.
    let over: i64 = t.scalar(&format!(
        "SELECT COUNT(*) FROM transactions t WHERE t.user_id = '{}' AND t.amount_paise < (SELECT COALESCE(SUM(CASE WHEN m.tap_id IS NULL THEN m.amount_paise ELSE COALESCE(m.covered_paise, t.amount_paise) END), 0)
            FROM moves m WHERE m.mode = 'moved' AND m.source <> 'tap' AND (m.to_txn_id = t.txn_id OR m.from_txn_id = t.txn_id))",
        s.user_id
    ))
    .await;
    assert_eq!(over, 0, "a bank row claimed beyond its amount");
    let moved = t.scalar(&format!("SELECT COALESCE(SUM(amount_paise), 0) FROM moves WHERE user_id = '{}' AND mode = 'moved' AND NOT (source = 'bank' AND to_txn_id IS NULL)", s.user_id)).await;
    let bal = |id: &str| format!("SELECT balance_paise FROM accounts WHERE account_id = '{p}{id}'");
    Shape { unseen: unseen(&get_as(&a, &s, "/api/moves/list").await.json, &id), plan, moved, hdfc: t.scalar(&bal("hdfc")).await, kotak: t.scalar(&bal("kotak")).await }
}

/// S3-R4 (fix round 3, I-1): a ₹10,000 tap, a ₹6,000 credit with no debit, then a ₹7,000 pair.
/// S3-R6 (fix round 4): the pair shows the tap first (its debit is seen), all ₹7,000 of it; the
/// credit alone shows the last ₹3,000 and its other ₹3,000 waits for a debit (S3-R5). So the tap's
/// HDFC move shrinks by its ₹7,000 share of the pair: HDFC ₹35,000 − ₹7,000 − ₹3,000 = ₹25,000,
/// savings moved the ₹10,000 tapped. From ₹20,000, Safe to Spend is ₹10,000. (Round 3 shared the
/// rows in the order they came, ₹6,000 + ₹4,000, which a small payment into Kotak beside a tap could
/// take: on the production copy, nine of them around the 5 Dec taps.)
#[tokio::test]
async fn a_taps_share_of_a_transfer_is_what_it_gives_way_to() {
    let steps: &[Step] = &[(6000, 0, false, true), (7000, 1, true, true)];
    let s = shape(10, steps, 3_500_000).await;
    assert_eq!(s.unseen, Some(0));
    assert_eq!(s.hdfc, 2_500_000, "HDFC");
    assert_eq!(s.kotak, 5_233_400 + 1_300_000, "Kotak");
    assert_eq!(s.moved, 1_000_000, "savings moved: the tap");
    assert!(!kinds(&s.plan).iter().any(|k| k.1 == "tapped_not_seen"), "{:?}", kinds(&s.plan));
    let low = shape(11, steps, 2_000_000).await;
    assert_eq!(low.hdfc, 1_000_000, "HDFC from ₹20,000");
    assert_eq!(low.plan["safe_to_spend"]["paise"], 1_000_000, "Safe to Spend from ₹20,000");
}

/// S3-R4, the pair first: the ₹7,000 pair is part of the tap (all of it its share). S3-R6: the
/// ₹6,000 credit with no debit is shared to the tap like any row, so ₹3,000 of it shows the tap's
/// rest in Kotak (the other ₹3,000 waits for its debit, S3-R5). Nothing is "tapped, not seen yet";
/// HDFC has not shown that ₹3,000, so the tap still moves it there: ₹35,000 − ₹7,000 − ₹3,000.
/// (Round 3 left ₹3,000 unseen here, unlike the credit first; the function is the same either way.)
#[tokio::test]
async fn a_pair_then_a_credit_moves_hdfc_once() {
    let s = shape(12, &[(7000, 0, true, true), (6000, 1, false, true)], 3_500_000).await;
    assert_eq!(s.hdfc, 2_500_000, "HDFC");
    assert_eq!(s.unseen, Some(0));
    assert_eq!(s.kotak, 5_233_400 + 1_300_000, "Kotak");
    assert_eq!(s.moved, 1_000_000, "savings moved: the tap");
}

/// S3-R5: a ₹12,000 credit for a ₹10,000 tap counts ₹10,000 until its debit arrives; then ₹12,000.
#[tokio::test]
async fn a_credits_excess_counts_once_its_debit_arrives() {
    let only = shape(13, &[(12000, 0, false, true)], 3_500_000).await;
    assert_eq!(only.moved, 1_000_000, "credit only");
    assert_eq!(only.hdfc, 3_500_000 - 1_000_000);
    let then = shape(14, &[(12000, 0, false, true), (12000, 2, true, false)], 3_500_000).await;
    assert_eq!(then.moved, 1_200_000, "then its debit");
    assert_eq!(then.hdfc, 3_500_000 - 1_200_000);
    assert_eq!(then.kotak, 5_233_400 + 1_200_000);
    let six = shape(15, &[(6000, 0, false, true), (6000, 1, false, true), (6000, 2, true, false), (6000, 2, true, false)], 3_500_000).await;
    assert_eq!(six.moved, 1_200_000, "6+6 credits, then their debits");
    assert_eq!(six.hdfc, 3_500_000 - 1_200_000);
}

/// S3-R5: a ₹6,000 credit, then an unrelated ₹7,000 credit (no debits): together they reach the
/// tap, which takes ₹6,000 + ₹4,000, and only that counts. S3-R6: when the ₹7,000's debit comes, that
/// pair shows the tap first (₹7,000) and the ₹6,000 credit its last ₹3,000; the credit's other
/// ₹3,000 waits for its own debit, and then counts (savings moved ₹13,000).
#[tokio::test]
async fn an_unrelated_credit_counts_only_the_taps_rest() {
    let s = shape(16, &[(6000, 0, false, true), (7000, 1, false, true)], 3_500_000).await;
    assert_eq!(s.unseen, Some(0));
    assert_eq!(s.moved, 1_000_000);
    assert_eq!(s.hdfc, 3_500_000 - 1_000_000);
    assert_eq!(s.kotak, 5_233_400 + 1_300_000);
    let then = shape(17, &[(6000, 0, false, true), (7000, 1, false, true), (7000, 2, true, false)], 3_500_000).await;
    assert_eq!(then.moved, 1_000_000);
    assert_eq!(then.hdfc, 3_500_000 - 1_000_000);
    let both = shape(19, &[(6000, 0, false, true), (7000, 1, false, true), (7000, 2, true, false), (6000, 2, true, false)], 3_500_000).await;
    assert_eq!(both.moved, 1_300_000);
    assert_eq!(both.hdfc, 3_500_000 - 1_300_000);
    assert_eq!(both.kotak, 5_233_400 + 1_300_000);
}

/// S3-R4 and undo: the I-1 shape undone. The ₹7,000 pair is joy's own split again (₹7,000 moved);
/// the ₹6,000 credit with no debit is nobody's; each balance keeps only what the bank showed.
#[tokio::test]
async fn undoing_a_tap_with_shares_gives_the_rows_back() {
    let s = shape_then(18, &[(6000, 0, false, true), (7000, 1, true, true)], 3_500_000, true).await;
    assert_eq!(s.moved, 700_000);
    assert_eq!(s.hdfc, 3_500_000 - 700_000);
    assert_eq!(s.kotak, 5_233_400 + 1_300_000);
}
