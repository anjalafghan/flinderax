//! The final review's probes (Stage 2), as tests: an answered withdrawal's draws are fixed at the
//! withdrawal (S2-R45), settling reaches a fixed point (S2-R46), a tap's unseen remainder stays
//! earmarked where it left (S2-R47), and an answer returns the plan the next GET shows (S2-R48).
//! The seed is the gold fixture with a want goal kept in Kotak.

use axum::http::{Method, StatusCode};
use joy_next::{http::build_router_with, state::AppState};
use serde_json::{Value, json};
use time::{OffsetDateTime, macros::datetime};

use crate::common::{app_with, Res, Session, TestApp, COUNTER};

/// 10 Dec 2026, 10:00 in India.
const NOW: OffsetDateTime = datetime!(2026-12-10 04:30:00 UTC);
/// Two hours later.
const LATER: OffsetDateTime = datetime!(2026-12-10 06:30:00 UTC);
/// 5 Dec, before the withdrawal.
const EARLY: OffsetDateTime = datetime!(2026-12-05 04:30:00 UTC);

async fn app_at(db: Option<sqlx::SqlitePool>, at: OffsetDateTime) -> TestApp {
    match db {
        None => app_with(|s| s.at(at), |_| axum::Router::new()).await,
        Some(db) => TestApp { app: build_router_with(AppState::for_tests(db.clone()).at(at), axum::Router::new()), db },
    }
}

async fn person(t: &TestApp) -> Session {
    let real = TestApp { app: build_router_with(AppState::for_tests(t.db.clone()), axum::Router::new()), db: t.db.clone() };
    real.sign_up(&format!("probe{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed))).await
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

/// What a settle could write, as counts and sums: equal before and after a GET means it wrote nothing.
async fn writes(t: &TestApp, s: &Session) -> Vec<i64> {
    let mut out = vec![];
    for sql in [
        "SELECT COUNT(*) FROM auto_postings WHERE user_id='{u}'",
        "SELECT COUNT(*) FROM goal_contributions c JOIN goals g ON g.goal_id=c.goal_id WHERE g.user_id='{u}'",
        "SELECT COALESCE(SUM(c.amount_paise),0) FROM goal_contributions c JOIN goals g ON g.goal_id=c.goal_id WHERE g.user_id='{u}'",
        "SELECT COALESCE(SUM(length(c.on_day)*c.id),0) FROM goal_contributions c JOIN goals g ON g.goal_id=c.goal_id WHERE g.user_id='{u}'",
        "SELECT COUNT(*) FROM balance_moves m JOIN accounts a ON a.account_id=m.account_id WHERE a.user_id='{u}'",
        "SELECT COALESCE(SUM(balance_paise),0) FROM accounts WHERE user_id='{u}'",
        "SELECT COUNT(*) FROM moves WHERE user_id='{u}'",
        "SELECT COALESCE(SUM(undated_paise),0) FROM reserve_before_answers WHERE user_id='{u}'",
    ] {
        out.push(t.scalar(&sql.replace("{u}", &s.user_id)).await);
    }
    out
}

/// The gold fixture with a want goal (Want B, ₹3,000 of ₹4,000) kept in Kotak, and one Kotak
/// withdrawal: ₹32,910 on 9 Dec. Returns the prefix.
async fn seed(t: &TestApp, s: &Session) -> String {
    let p = format!("x{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    exec(t, s, &p, "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, locked, balance_as_of, balance_source, last_4_digits) VALUES
        ('{p}hdfc', '{u}', 'HDFC', 'bank', 3500000, 3500000, 'spending', 0, '2026-12-10T00:00:00Z', 'typed', '1111'),
        ('{p}kotak', '{u}', 'Kotak', 'bank', 1942400, 1942400, 'reserve', 0, '2026-12-10T00:00:00Z', 'typed', '2222')").await;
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
    exec(t, s, &p, "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, account_id, source, dedupe_key) VALUES
        ('{p}gold', '{u}', '2026-12-09', 'debit', 3291000, 'Merchant B', 'uncategorized', '{p}kotak', 'sms', '{p}k2')").await;
    p
}

async fn summary(t: &TestApp, s: &Session) -> Value {
    let r = get_as(t, s, "/api/dashboard/summary").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json
}

fn account<'a>(plan: &'a Value, id: &str) -> &'a Value {
    plan["accounts"].as_array().unwrap().iter().find(|a| a["account_id"] == id).unwrap()
}

/// (goal id, saved) of every goal.
fn saved(plan: &Value) -> Vec<(String, i64)> {
    plan["budget"]["goals"].as_array().unwrap().iter().map(|g| (g["id"].as_str().unwrap().to_string(), g["saved_paise"].as_i64().unwrap())).collect()
}

fn saved_of(plan: &Value, id: &str) -> i64 {
    saved(plan).into_iter().find(|(g, _)| g == id).map(|x| x.1).unwrap()
}

fn draws_of(plan: &Value, txn: &str) -> Value {
    plan["questions"].as_array().unwrap().iter().find(|q| q["txn_id"] == txn).unwrap()["draws"].clone()
}

/// Every account's earmarks plus free are its balance, and the gap is what free is short.
fn sums_hold(plan: &Value) {
    for a in plan["accounts"].as_array().unwrap() {
        let marks: i64 = a["earmarks"].as_array().unwrap().iter().map(|m| m["paise"].as_i64().unwrap()).sum();
        let free = a["free"]["paise"].as_i64().unwrap();
        assert_eq!(marks + free, a["balance_paise"].as_i64().unwrap(), "{a}");
        if free < 0 {
            assert_eq!(a["gap"]["paise"].as_i64().unwrap(), -free, "{a}");
        }
    }
}

/// Probe B (S2-R45): the gold withdrawal answered "invested", then Kotak typed ₹5,000 lower. The
/// draws stay as they were; the ₹5,000 is a gap (since S2-R50 not asked as money from before: it
/// appeared today).
#[tokio::test]
async fn a_later_lower_figure_never_changes_an_answered_withdrawal() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    ok(&t, &s, "/api/money/questions/answer", json!({"txn_id": format!("{p}gold"), "parts": [{"kind": "invested", "amount_paise": 3_291_000}]})).await;
    let a = summary(&t, &s).await;
    let kotak = format!("{p}kotak");
    let before = account(&a, &kotak).clone();
    let later = app_at(Some(t.db.clone()), LATER).await;
    let typed = (before["balance_paise"].as_i64().unwrap() - 500_000) / 100;
    ok(&later, &s, "/api/account/update_balance", json!({"account_id": kotak, "balance": typed.to_string()})).await;
    let b = summary(&later, &s).await;
    sums_hold(&b);
    assert_eq!(saved(&b), saved(&a), "goal money moved after a later loss");
    assert_eq!(draws_of(&b, &format!("{p}gold")), draws_of(&a, &format!("{p}gold")));
    let k = account(&b, &kotak);
    assert_eq!(k["free"]["paise"].as_i64().unwrap(), before["free"]["paise"].as_i64().unwrap() - 500_000, "{k}");
    // The loss shows. It appeared today, after the question window began, so it is not asked as
    // money that went before the window (S2-R50): the gap says Kotak holds less than it promises.
    assert!(b["questions"].as_array().unwrap().iter().all(|q| q["txn_id"] != format!("before:{kotak}")), "{}", b["questions"]);
    assert_eq!(k["gap"]["paise"].as_i64(), Some(500_000), "{k}");
    assert_eq!(k["gap"]["text"], "Kotak holds ₹5,000 less than its goals are promised");
}

/// Probe C (S2-R45): after the answer, ₹1,000 recorded toward Want B (kept in Kotak). It comes out
/// of free money (a gap when there is none); no need goal pays for it.
#[tokio::test]
async fn a_later_want_contribution_comes_out_of_free_money_not_a_need() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    ok(&t, &s, "/api/money/questions/answer", json!({"txn_id": format!("{p}gold"), "parts": [{"kind": "invested", "amount_paise": 3_291_000}]})).await;
    let a = summary(&t, &s).await;
    ok(&t, &s, "/api/goals/contribute", json!({"goal_id": format!("{p}perf"), "amount_paise": 100_000})).await;
    let b = summary(&t, &s).await;
    sums_hold(&b);
    for need in ["em", "bk"] {
        assert_eq!(saved_of(&b, &format!("{p}{need}")), saved_of(&a, &format!("{p}{need}")), "a need paid for the want");
    }
    assert_eq!(saved_of(&b, &format!("{p}perf")), saved_of(&a, &format!("{p}perf")) + 100_000);
    let kotak = format!("{p}kotak");
    assert_eq!(account(&b, &kotak)["free"]["paise"].as_i64().unwrap(), account(&a, &kotak)["free"]["paise"].as_i64().unwrap() - 100_000);
    assert_eq!(draws_of(&b, &format!("{p}gold")), draws_of(&a, &format!("{p}gold")));
}

/// Probes 1 and P (S2-R47): the period's move tapped, the bank shows 60% of it in both banks. The
/// rest stays earmarked in HDFC ("Tapped, not seen yet"), so Safe to Spend does not move; Kotak's
/// goals keep their shares and Kotak shows the rest as a gap with that cause; no goal pays for it.
#[tokio::test]
async fn an_unseen_tap_remainder_stays_earmarked_where_it_left() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    exec(&t, &s, &p, "DELETE FROM transactions WHERE txn_id = '{p}gold'").await;
    // Kotak holds exactly what is promised in it: no free money to hide the unseen part.
    let k0 = account(&summary(&t, &s).await, &format!("{p}kotak")).clone();
    let held = k0["balance_paise"].as_i64().unwrap() - k0["free"]["paise"].as_i64().unwrap();
    exec(&t, &s, &p, &format!("UPDATE accounts SET balance_paise = {held}, base_paise = {held} WHERE account_id = '{{p}}kotak'")).await;
    let s0 = summary(&t, &s).await;
    assert_eq!(account(&s0, &format!("{p}kotak"))["free"]["paise"].as_i64(), Some(0));
    let alloc = s0["budget"]["allocation_paise"].as_i64().unwrap();
    let key = s0["period"]["start"].as_str().unwrap().to_string();
    ok(&t, &s, "/api/moves/record", json!({"kind":"allocation","key":key,"amount_paise":alloc,"mode":"moved","from_account_id":format!("{p}hdfc"),"to_account_id":format!("{p}kotak")})).await;
    let s1 = summary(&t, &s).await;
    let part = alloc * 6 / 10 / 100;
    let later = app_at(Some(t.db.clone()), LATER).await;
    ok(&later, &s, "/api/ingest/parse", json!({"text": format!("Rs.{part} debited from A/c X1111 on 10Dec26 trf to SELF Refno 430599990001.")})).await;
    ok(&later, &s, "/api/ingest/parse", json!({"text": format!("Dear User, your A/c X2222-credited by Rs.{part} on 10Dec26 transfer from ANJAL Ref No 430599990002 -BANK")})).await;
    let s2 = summary(&later, &s).await;
    sums_hold(&s2);
    let unseen = alloc - part * 100;
    assert_eq!(s2["safe_to_spend"]["paise"], s1["safe_to_spend"]["paise"], "Safe to Spend rose by the unseen part");
    assert_eq!(s2["safe_to_spend"]["paise"].as_i64(), Some(1_066_666));
    assert_eq!(saved(&s2), saved(&s1), "goal money moved");
    let hdfc = account(&s2, &format!("{p}hdfc"));
    let mark = hdfc["earmarks"].as_array().unwrap().iter().find(|m| m["kind"] == "tapped_not_seen").unwrap_or_else(|| panic!("{hdfc}"));
    assert_eq!((mark["paise"].as_i64(), mark["label"].as_str()), (Some(unseen), Some("Tapped, not seen yet")));
    let kotak = account(&s2, &format!("{p}kotak"));
    assert_eq!(kotak["gap"]["paise"].as_i64(), Some(unseen), "{kotak}");
    let causes = kotak["gap"]["causes"].as_array().unwrap();
    assert!(causes.iter().any(|c| c["tapped"] == true && c["took_paise"].as_i64() == Some(unseen)), "{kotak}");
    assert!(kotak["gap"]["text"].as_str().unwrap().contains("tapped, not seen yet"), "{kotak}");
    // Nothing asks about it.
    assert!(s2["questions"].as_array().unwrap().is_empty(), "{}", s2["questions"]);
}

/// Probe `settle_converges` (S2-R46): an answered withdrawal and taps of many sizes; once a GET has
/// settled, the next GET writes nothing and shows the same plan.
#[tokio::test]
async fn settling_reaches_a_fixed_point_over_tap_sizes() {
    let mut bad = vec![];
    for frac in [5, 13, 27, 40, 55, 71, 88, 100, 120] {
        for parts in [
            json!([{"kind": "invested", "amount_paise": 3_291_000}]),
            json!([{"kind": "want_from_savings", "amount_paise": 1_291_000}, {"kind": "invested", "amount_paise": 2_000_000}]),
        ] {
            let t = app_at(None, NOW).await;
            let s = person(&t).await;
            let p = seed(&t, &s).await;
            let s0 = summary(&t, &s).await;
            ok(&t, &s, "/api/money/questions/answer", json!({"txn_id": format!("{p}gold"), "parts": parts})).await;
            let alloc = s0["budget"]["allocation_paise"].as_i64().unwrap();
            let key = s0["period"]["start"].as_str().unwrap().to_string();
            ok(&t, &s, "/api/moves/record", json!({"kind":"allocation","key":key,"amount_paise":alloc * frac / 100,"mode":"moved","from_account_id":format!("{p}hdfc"),"to_account_id":format!("{p}kotak")})).await;
            let first = summary(&t, &s).await;
            sums_hold(&first);
            for round in 1..4 {
                let c1 = writes(&t, &s).await;
                let g = summary(&t, &s).await;
                if c1 != writes(&t, &s).await || g != first {
                    bad.push((frac, round));
                }
            }
        }
    }
    assert!(bad.is_empty(), "GETs kept writing or changing: {bad:?}");
}

/// S2-R48: an answer and a clear return the plan the next GET shows, and that GET writes nothing,
/// whatever part of the period's move was tapped before.
#[tokio::test]
async fn an_answer_and_a_clear_return_the_plan_the_next_get_shows() {
    for frac in [27, 55, 100] {
        for parts in [
            json!([{"kind": "invested", "amount_paise": 3_291_000}]),
            json!([{"kind": "want_from_savings", "amount_paise": 1_291_000}, {"kind": "invested", "amount_paise": 2_000_000}]),
        ] {
            let t = app_at(None, NOW).await;
            let s = person(&t).await;
            let p = seed(&t, &s).await;
            let s0 = summary(&t, &s).await;
            let alloc = s0["budget"]["allocation_paise"].as_i64().unwrap();
            let key = s0["period"]["start"].as_str().unwrap().to_string();
            ok(&t, &s, "/api/moves/record", json!({"kind":"allocation","key":key,"amount_paise":alloc * frac / 100,"mode":"moved","from_account_id":format!("{p}hdfc"),"to_account_id":format!("{p}kotak")})).await;
            summary(&t, &s).await;
            let answered = ok(&t, &s, "/api/money/questions/answer", json!({"txn_id": format!("{p}gold"), "parts": parts})).await;
            let c = writes(&t, &s).await;
            let next = summary(&t, &s).await;
            assert_eq!(writes(&t, &s).await, c, "{frac}%: the GET after the answer wrote");
            assert_eq!(answered, next, "{frac}%: the answer's plan is not the next GET's");
            let cleared = ok(&t, &s, "/api/money/questions/clear", json!({"txn_id": format!("{p}gold")})).await;
            let c = writes(&t, &s).await;
            let next = summary(&t, &s).await;
            assert_eq!(writes(&t, &s).await, c, "{frac}%: the GET after the clear wrote");
            assert_eq!(cleared, next, "{frac}%: the clear's plan is not the next GET's");
        }
    }
}

/// One random money state for [`settle_is_a_fixed_point`]: how the withdrawal is answered (none,
/// invested, part from free savings, part from Want B), the share of the period's move tapped, the
/// share of that tap the bank shows, and a contribution to Want B. `early`: the tap was on 5 Dec,
/// before the withdrawal (its goal money then counts at the withdrawal).
async fn random_state(answer: usize, tap_pct: i64, seen_pct: i64, contribution: i64, early: bool) -> (TestApp, Session) {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let s0 = summary(&t, &s).await;
    let tapper = if early { app_at(Some(t.db.clone()), EARLY).await } else { t.clone() };
    let gold = format!("{p}gold");
    let parts = match answer {
        1 => Some(json!([{"kind": "invested", "amount_paise": 3_291_000}])),
        2 => Some(json!([{"kind": "want_from_savings", "amount_paise": 1_291_000}, {"kind": "invested", "amount_paise": 2_000_000}])),
        3 => Some(json!([{"kind": "want", "amount_paise": 200_000, "goal_id": format!("{p}perf")}, {"kind": "invested", "amount_paise": 3_091_000}])),
        _ => None,
    };
    if let Some(parts) = parts {
        ok(&t, &s, "/api/money/questions/answer", json!({"txn_id": gold, "parts": parts})).await;
    }
    let alloc = s0["budget"]["allocation_paise"].as_i64().unwrap();
    let key = s0["period"]["start"].as_str().unwrap().to_string();
    let tapped = alloc * tap_pct / 100;
    if tapped > 0 {
        ok(&tapper, &s, "/api/moves/record", json!({"kind":"allocation","key":key,"amount_paise":tapped,"mode":"moved","from_account_id":format!("{p}hdfc"),"to_account_id":format!("{p}kotak")})).await;
    }
    if contribution > 0 {
        ok(&t, &s, "/api/goals/contribute", json!({"goal_id": format!("{p}perf"), "amount_paise": contribution})).await;
    }
    let later = app_at(Some(t.db.clone()), LATER).await;
    let rupees = tapped * seen_pct / 100 / 100;
    if rupees > 0 {
        ok(&later, &s, "/api/ingest/parse", json!({"text": format!("Rs.{rupees} debited from A/c X1111 on 10Dec26 trf to SELF Refno 430599990001.")})).await;
        ok(&later, &s, "/api/ingest/parse", json!({"text": format!("Dear User, your A/c X2222-credited by Rs.{rupees} on 10Dec26 transfer from ANJAL Ref No 430599990002 -BANK")})).await;
    }
    (later, s)
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig { cases: 24, ..Default::default() })]

    /// S2-R46: over random answer, tap and goal states, once a GET has settled, a further GET
    /// writes nothing and shows the same plan.
    #[test]
    fn settle_is_a_fixed_point(answer in 0usize..4, tap_pct in 0i64..150, seen_pct in 0i64..=100, contribution in proptest::sample::select(vec![0i64, 50_000, 150_000]), early in proptest::bool::ANY) {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let bad = rt.block_on(async {
            let (t, s) = random_state(answer, tap_pct, seen_pct, contribution, early).await;
            let first = summary(&t, &s).await;
            sums_hold(&first);
            let c = writes(&t, &s).await;
            let second = summary(&t, &s).await;
            (writes(&t, &s).await != c, second != first)
        });
        proptest::prop_assert_eq!(bad, (false, false), "a settled GET wrote or changed the plan");
    }
}


/// S2-R46 on a production copy (run by hand; never point it at `local-data/joy.db`):
/// `JOY_PROD_COPY=<scratch copy of an imported next.db> cargo test --test api production_copy -- --ignored --nocapture`.
/// Every person who can sign in with the copy's password answers each open question "invested",
/// then 15 GETs of the plan must show one plan and write nothing after the first. Prints counts only.
#[tokio::test]
#[ignore = "needs JOY_PROD_COPY, a scratch copy of the production data"]
async fn production_copy_settles_to_one_plan() {
    let path = std::env::var("JOY_PROD_COPY").expect("JOY_PROD_COPY");
    assert!(!path.contains("local-data/joy.db"), "use a scratch copy");
    let db = sqlx::sqlite::SqlitePoolOptions::new()
        .connect_with(sqlx::sqlite::SqliteConnectOptions::new().filename(&path).foreign_keys(true))
        .await
        .unwrap();
    let t = TestApp { app: build_router_with(AppState::for_tests(db.clone()), axum::Router::new()), db: db.clone() };
    let names: Vec<(String, String)> = sqlx::query_as("SELECT user_id, user_name FROM users u WHERE EXISTS (SELECT 1 FROM accounts a WHERE a.user_id = u.user_id) ORDER BY user_id").fetch_all(&db).await.unwrap();
    let (mut people, mut answered, mut refused) = (0, 0, 0);
    for (i, (user_id, name)) in names.iter().enumerate() {
        let ip = format!("10.77.0.{}", i + 1);
        let res = t.call(Method::POST, "/api/common/login", &[("fly-client-ip", &ip)], Some(json!({"user_name": name, "user_password": "local-pass-123"}))).await;
        if res.status != StatusCode::OK {
            continue;
        }
        people += 1;
        let token = res.json["access_token"].as_str().unwrap().to_string();
        let s = Session { user_id: user_id.clone(), cookie: format!("joy_session={token}"), token };
        let qs = get_as(&t, &s, "/api/money/questions").await.json;
        for q in qs.as_array().cloned().unwrap_or_default() {
            let open = q["amount_paise"].as_i64().unwrap() - q["answered_paise"].as_i64().unwrap().max(0);
            if open <= 0 {
                continue;
            }
            // A plain withdrawal's answer replaces the earlier one: keep its parts, add the rest.
            let before = q["txn_id"].as_str().unwrap().starts_with("before:");
            let mut parts = if before { vec![] } else { q["parts"].as_array().cloned().unwrap_or_default() };
            parts.push(json!({"kind": "invested", "amount_paise": open}));
            let r = post_as(&t, &s, "/api/money/questions/answer", json!({"txn_id": q["txn_id"], "parts": parts})).await;
            if r.status.is_success() { answered += 1 } else { refused += 1 }
        }
        let mut plans = std::collections::BTreeSet::new();
        let mut wrote_after_first = 0;
        for n in 0..15 {
            let w0 = writes(&t, &s).await;
            let p = summary(&t, &s).await;
            if n > 0 && writes(&t, &s).await != w0 {
                wrote_after_first += 1;
            }
            plans.insert(p.to_string());
        }
        eprintln!("person {people}: answered {answered}, refused {refused}, distinct plans {}, GETs that wrote after the first {wrote_after_first}", plans.len());
        assert_eq!((plans.len(), wrote_after_first), (1, 0));
    }
    assert!(people > 0, "nobody could sign in");
}
