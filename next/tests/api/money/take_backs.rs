//! A take back's "I moved it" (F-C4) is a tap the other way, from the reserve to the spending
//! account, and the Stage 2 / Task 0 tap ledger works it as any tap: the bank's pair shows it once,
//! a part seen leaves the rest "tapped, not seen yet", the rest seen after ±3 days still links, "I
//! moved less" shrinks it, and undo un-moves the take back. Its HDFC credit stays a transfer linked
//! to the move, never a refund (S3-R15). Routes come in Task 5: the take back and its move are made
//! here through `db::money::wants::execute`, as the routes will.

use axum::http::{Method, StatusCode};
use joy_next::{
    db::money::{settled, wants::{execute, Exec}, Mode},
    http::build_router_with,
    rules::money::wants::{decide, WantAction},
    state::AppState,
};
use serde_json::{Value, json};
use time::{OffsetDateTime, macros::{date, datetime}};

use crate::common::{app_with, Res, Session, TestApp, COUNTER};

/// 10 Dec 2026, 10:00 in India.
const NOW: OffsetDateTime = datetime!(2026-12-10 04:30:00 UTC);
/// Two hours later.
const LATER: OffsetDateTime = datetime!(2026-12-10 06:30:00 UTC);
const BACK: i64 = 200_000;

async fn app_at(db: Option<sqlx::SqlitePool>, at: OffsetDateTime) -> TestApp {
    match db {
        None => app_with(|s| s.at(at), |_| axum::Router::new()).await,
        Some(db) => TestApp { app: build_router_with(AppState::for_tests(db.clone()).at(at), axum::Router::new()), db },
    }
}

async fn person(t: &TestApp) -> Session {
    let real = TestApp { app: build_router_with(AppState::for_tests(t.db.clone()), axum::Router::new()), db: t.db.clone() };
    real.sign_up(&format!("tb{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed))).await
}

async fn get_as(t: &TestApp, s: &Session, path: &str) -> Res {
    t.call(Method::GET, path, &[("authorization", &s.bearer())], None).await
}

async fn ok(t: &TestApp, s: &Session, path: &str, body: Value) -> Value {
    let r = t.call(Method::POST, path, &[("authorization", &s.bearer())], Some(body.clone())).await;
    assert!(r.status.is_success(), "{path} {body}: {} {}", r.status, r.text);
    r.json
}

async fn exec(t: &TestApp, s: &Session, p: &str, sql: &str) {
    t.exec(&sql.replace("{u}", &s.user_id).replace("{p}", p)).await;
}

/// HDFC spending, Kotak reserve ₹52,334, an Emergency need and the envelope Shoes holding ₹3,000.
async fn seed(t: &TestApp, s: &Session) -> String {
    let p = format!("b{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    exec(t, s, &p, "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, locked, balance_as_of, balance_source, last_4_digits) VALUES
        ('{p}hdfc', '{u}', 'HDFC', 'bank', 3500000, 3500000, 'spending', 0, '2026-12-10T00:00:00Z', 'typed', '1111'),
        ('{p}kotak', '{u}', 'Kotak', 'bank', 5233400, 5233400, 'reserve', 0, '2026-12-10T00:00:00Z', 'typed', '2222')").await;
    exec(t, s, &p, "INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at)
        VALUES ('{p}pay', '{u}', 'Salary', 9500000, 30, '{p}hdfc', '2026-01-01T00:00:00Z')").await;
    exec(t, s, &p, "INSERT INTO user_settings (user_id, spending_paise, allocation_day) VALUES ('{u}', 1900000, 2)").await;
    exec(t, s, &p, "INSERT INTO goals (goal_id, user_id, name, kind, target_paise, priority, created_at, bucket, target_date) VALUES
        ('{p}em', '{u}', 'Emergency', 'emergency', 3000000, 1, '2026-01-01T00:00:00Z', 'needs', NULL),
        ('{p}shoes', '{u}', 'Shoes', 'custom', 600000, 1, '2026-01-01T00:00:00Z', 'wants', '2027-06-01')").await;
    exec(t, s, &p, "INSERT INTO goal_contributions (goal_id, amount_paise, on_day, created_at) VALUES
        ('{p}em', 2000000, '2026-08-01', '2026-08-01T00:00:00Z'), ('{p}shoes', 300000, '2026-08-01', '2026-08-01T00:00:00Z')").await;
    p
}

/// ₹2,000 taken back out of Shoes and "I moved it" tapped, through the executor as the routes will.
/// The take back's id and its move's id.
async fn take_back_and_move(t: &TestApp, s: &Session, p: &str) -> (String, String) {
    let mut c = t.db.acquire().await.unwrap();
    let x = Exec { user_id: &s.user_id, today: date!(2026 - 12 - 10), now: NOW, offset_minutes: 330 };
    let mut act = async |a: WantAction| {
        let st = settled(&mut c, &s.user_id, x.today, NOW, 330, Mode::Write).await.unwrap_or_else(|e| panic!("{}", e.1)).unwrap();
        let d = decide(&st.input, &st.plan, &a, &mut || format!("{p}tb")).unwrap_or_else(|r| panic!("{a:?}: {r:?}"));
        execute(&mut c, &x, &d.writes).await.unwrap_or_else(|e| panic!("{a:?}: {}", e.1));
    };
    act(WantAction::TakeBack { goal_id: format!("{p}shoes"), amount_paise: BACK, to_spending: true, expect_saved_paise: 300_000 }).await;
    act(WantAction::MovedBack { take_back_id: format!("{p}tb") }).await;
    drop(act);
    let move_id: String = sqlx::query_scalar("SELECT move_id FROM take_backs WHERE take_back_id = ?").bind(format!("{p}tb")).fetch_one(&mut *c).await.unwrap();
    (format!("{p}tb"), move_id)
}

/// The bank's texts for `rupees` leaving Kotak and reaching HDFC on `day`, at `at`.
async fn bank_shows(t: &TestApp, s: &Session, rupees: i64, day: &str, at: OffsetDateTime, refs: u64) {
    let then = app_at(Some(t.db.clone()), at).await;
    ok(&then, s, "/api/ingest/parse", json!({"text": format!("Rs.{rupees} debited from A/c X2222 on {day} trf to SELF Refno {refs}.")})).await;
    ok(&then, s, "/api/ingest/parse", json!({"text": format!("Dear User, your A/c X1111-credited by Rs.{rupees} on {day} transfer from ANJAL Ref No {} -BANK", refs + 1)})).await;
}

async fn summary(t: &TestApp, s: &Session) -> Value {
    let r = get_as(t, s, "/api/dashboard/summary").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json
}

async fn balance(t: &TestApp, p: &str, id: &str) -> i64 {
    t.scalar(&format!("SELECT balance_paise FROM accounts WHERE account_id = '{p}{id}'")).await
}

fn unseen(list: &Value, id: &str) -> Option<i64> {
    list.as_array().unwrap().iter().find(|m| m["move_id"] == id).and_then(|m| m["unseen_paise"].as_i64())
}

fn kinds(plan: &Value, account: &str) -> Vec<String> {
    plan["accounts"].as_array().unwrap().iter().filter(|a| a["name"] == account).flat_map(|a| a["earmarks"].as_array().unwrap().iter().map(|m| m["kind"].as_str().unwrap().to_string())).collect()
}

/// Kotak debits that are questions.
async fn asked(t: &TestApp, s: &Session) -> Vec<i64> {
    let r = get_as(t, s, "/api/money/questions").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json.as_array().unwrap().iter().filter(|q| !q["txn_id"].as_str().unwrap().starts_with("before:")).map(|q| q["amount_paise"].as_i64().unwrap()).collect()
}

#[tokio::test]
async fn a_take_back_move_seen_by_the_bank_counts_once() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let (_, move_id) = take_back_and_move(&t, &s, &p).await;
    assert_eq!((balance(&t, &p, "kotak").await, balance(&t, &p, "hdfc").await), (5_233_400 - BACK, 3_500_000 + BACK), "the tap moves both balances");
    let later = app_at(Some(t.db.clone()), LATER).await;
    let before = summary(&later, &s).await;
    bank_shows(&t, &s, 2000, "10Dec26", LATER, 430_599_880_100).await;
    // Once: the bank rows take the tap's place.
    assert_eq!((balance(&t, &p, "kotak").await, balance(&t, &p, "hdfc").await), (5_233_400 - BACK, 3_500_000 + BACK));
    assert_eq!(unseen(&get_as(&later, &s, "/api/moves/list").await.json, &move_id), Some(0));
    let money: Vec<(i64, String, String)> =
        sqlx::query_as("SELECT amount_paise, source, kind FROM moves WHERE user_id = ? AND amount_paise > 0 ORDER BY rowid").bind(&s.user_id).fetch_all(&t.db).await.unwrap();
    assert_eq!(money, [(BACK, "tap".to_string(), "take_back".to_string())], "no allocation made of it");
    assert!(asked(&later, &s).await.is_empty(), "the Kotak debit is the take back's, not a question");
    // S3-R15: the HDFC credit is a transfer linked to the move, never a refund (negative spend).
    let credit: (String, i64) = sqlx::query_as(
        "SELECT t.category, (SELECT COUNT(*) FROM moves m WHERE m.to_txn_id = t.txn_id AND (m.move_id = ? OR m.tap_id = ?)) FROM transactions t WHERE t.user_id = ? AND t.direction = 'credit'",
    )
    .bind(&move_id)
    .bind(&move_id)
    .bind(&s.user_id)
    .fetch_one(&t.db)
    .await
    .unwrap();
    assert_eq!(credit, ("transfer".to_string(), 1));
    let after = summary(&later, &s).await;
    assert_eq!(after["spending"]["spent_paise"], before["spending"]["spent_paise"], "not negative spend");
    assert_eq!(after["safe_to_spend"]["paise"], before["safe_to_spend"]["paise"]);
    assert_eq!(after["wants"]["back_paise"].as_i64(), Some(BACK));
}

#[tokio::test]
async fn a_take_back_seen_in_part_is_unseen_until_moved_less() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let (tb, move_id) = take_back_and_move(&t, &s, &p).await;
    bank_shows(&t, &s, 1500, "10Dec26", LATER, 430_599_880_200).await;
    let later = app_at(Some(t.db.clone()), LATER).await;
    assert_eq!(unseen(&get_as(&later, &s, "/api/moves/list").await.json, &move_id), Some(50_000), "₹500 not seen yet");
    let partly = summary(&later, &s).await;
    assert!(kinds(&partly, "Kotak").contains(&"tapped_not_seen".to_string()), "{:?}", kinds(&partly, "Kotak"));
    assert_eq!((balance(&t, &p, "kotak").await, balance(&t, &p, "hdfc").await), (5_233_400 - 150_000, 3_500_000 + 150_000), "the tap stands for what was seen");
    assert!(asked(&later, &s).await.is_empty());
    // "I moved less": it was ₹1,500, and only that came back.
    ok(&later, &s, "/api/moves/less", json!({"move_id": move_id})).await;
    assert_eq!(unseen(&get_as(&later, &s, "/api/moves/list").await.json, &move_id), Some(0));
    let less = summary(&later, &s).await;
    assert!(!kinds(&less, "Kotak").contains(&"tapped_not_seen".to_string()));
    assert_eq!(less["wants"]["back_paise"].as_i64(), Some(150_000));
    let still: Option<String> = sqlx::query_scalar("SELECT move_id FROM take_backs WHERE take_back_id = ?").bind(&tb).fetch_one(&t.db).await.unwrap();
    assert_eq!(still.as_deref(), Some(move_id.as_str()));
}

/// S2-R50 (b) for a take back: the ₹500 rest seen five days later still links to it.
#[tokio::test]
async fn a_take_backs_rest_after_three_days_links_to_it() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let (_, move_id) = take_back_and_move(&t, &s, &p).await;
    bank_shows(&t, &s, 1500, "10Dec26", LATER, 430_599_880_300).await;
    let rest = datetime!(2026-12-15 06:30:00 UTC);
    bank_shows(&t, &s, 500, "15Dec26", rest, 430_599_880_310).await;
    let then = app_at(Some(t.db.clone()), rest).await;
    assert_eq!(unseen(&get_as(&then, &s, "/api/moves/list").await.json, &move_id), Some(0));
    assert!(!kinds(&summary(&then, &s).await, "Kotak").contains(&"tapped_not_seen".to_string()));
    assert!(asked(&then, &s).await.is_empty(), "neither Kotak debit is a question");
    assert_eq!((balance(&t, &p, "kotak").await, balance(&t, &p, "hdfc").await), (5_233_400 - BACK, 3_500_000 + BACK));
}

#[tokio::test]
async fn undoing_a_take_back_move_unmoves_it() {
    // Before the bank shows anything: both balances go back, and it waits to move again.
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let (tb, move_id) = take_back_and_move(&t, &s, &p).await;
    let later = app_at(Some(t.db.clone()), LATER).await;
    ok(&later, &s, "/api/moves/undo", json!({"move_id": move_id})).await;
    assert_eq!((balance(&t, &p, "kotak").await, balance(&t, &p, "hdfc").await), (5_233_400, 3_500_000));
    let moved: Option<String> = sqlx::query_scalar("SELECT move_id FROM take_backs WHERE take_back_id = ?").bind(&tb).fetch_one(&t.db).await.unwrap();
    assert_eq!(moved, None, "the take back is unmoved");
    let plan = summary(&later, &s).await;
    assert!(kinds(&plan, "Kotak").contains(&"to_move_back".to_string()));
    assert_eq!(plan["wants"]["back_paise"].as_i64(), Some(0));
    assert_eq!(plan["wants"]["take_backs"][0]["text"], "Move ₹2,000 from Kotak to HDFC");

    // After the bank showed it: the rows keep their money, and the Kotak debit is asked again.
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let (tb, move_id) = take_back_and_move(&t, &s, &p).await;
    bank_shows(&t, &s, 2000, "10Dec26", LATER, 430_599_880_400).await;
    let later = app_at(Some(t.db.clone()), LATER).await;
    ok(&later, &s, "/api/moves/undo", json!({"move_id": move_id})).await;
    assert_eq!((balance(&t, &p, "kotak").await, balance(&t, &p, "hdfc").await), (5_233_400 - BACK, 3_500_000 + BACK), "the bank rows moved them");
    let moved: Option<String> = sqlx::query_scalar("SELECT move_id FROM take_backs WHERE take_back_id = ?").bind(&tb).fetch_one(&t.db).await.unwrap();
    assert_eq!(moved, None);
    assert_eq!(asked(&later, &s).await, [BACK]);
}

/// S3-R17: a bigger Kotak → HDFC pair than the take back is taken only up to the tap's rest; the
/// excess left the reserve as a withdrawal to ask about, never silently linked.
#[tokio::test]
async fn a_bigger_pair_than_the_take_back_asks_about_the_excess() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let (_, move_id) = take_back_and_move(&t, &s, &p).await;
    bank_shows(&t, &s, 5000, "10Dec26", LATER, 430_599_880_500).await;
    let later = app_at(Some(t.db.clone()), LATER).await;
    assert_eq!(unseen(&get_as(&later, &s, "/api/moves/list").await.json, &move_id), Some(0), "the tap is seen, ₹2,000 of the pair");
    assert_eq!(asked(&later, &s).await, [300_000], "the ₹3,000 beyond the take back is asked about");
    assert_eq!((balance(&t, &p, "kotak").await, balance(&t, &p, "hdfc").await), (5_233_400 - 500_000, 3_500_000 + 500_000), "both are the bank's");
    assert_eq!(summary(&later, &s).await["wants"]["back_paise"].as_i64(), Some(BACK));
    // Answered for the ₹3,000, the take back keeps its ₹2,000 of it, through a later relink too.
    let txn: String = sqlx::query_scalar("SELECT txn_id FROM transactions WHERE user_id = ? AND direction = 'debit'").bind(&s.user_id).fetch_one(&t.db).await.unwrap();
    ok(&later, &s, "/api/money/questions/answer", json!({"txn_id": txn, "parts": [{"kind": "moved_to_spending", "amount_paise": 300_000}]})).await;
    bank_shows(&t, &s, 100, "10Dec26", LATER, 430_599_880_520).await;
    assert_eq!(unseen(&get_as(&later, &s, "/api/moves/list").await.json, &move_id), Some(0));
    let q = get_as(&later, &s, "/api/money/questions").await.json;
    let q = q.as_array().unwrap().iter().find(|q| q["txn_id"] == txn.as_str()).cloned().unwrap();
    assert_eq!((q["amount_paise"].as_i64(), q["answered_paise"].as_i64()), (Some(300_000), Some(300_000)), "{q}");
    assert_eq!(summary(&later, &s).await["wants"]["back_paise"].as_i64(), Some(BACK));
}

/// S3-R18: while the bank has shown only ₹1,500 of the ₹2,000, back is what it has shown, as the
/// Kotak earmark has it; the rest seen later, or "I moved less", settles it.
#[tokio::test]
async fn a_take_back_seen_in_part_counts_only_what_was_seen() {
    for end in ["rest", "less"] {
        let t = app_at(None, NOW).await;
        let s = person(&t).await;
        let p = seed(&t, &s).await;
        let (_, move_id) = take_back_and_move(&t, &s, &p).await;
        bank_shows(&t, &s, 1500, "10Dec26", LATER, 430_599_880_600).await;
        let later = app_at(Some(t.db.clone()), LATER).await;
        let partly = summary(&later, &s).await;
        assert_eq!(partly["wants"]["back_paise"].as_i64(), Some(150_000), "{end}");
        assert_eq!(partly["safe_to_spend"]["paise"].as_i64(), Some(1_388_094), "{end}");
        assert_eq!(partly["spending"]["personal_left_paise"].as_i64(), Some(1_388_094), "{end}");
        let (at, back, safe) = if end == "rest" {
            let rest = datetime!(2026-12-12 06:30:00 UTC);
            bank_shows(&t, &s, 500, "12Dec26", rest, 430_599_880_610).await;
            (app_at(Some(t.db.clone()), rest).await, BACK, None)
        } else {
            ok(&later, &s, "/api/moves/less", json!({"move_id": move_id})).await;
            (later, 150_000, Some(1_388_094))
        };
        let done = summary(&at, &s).await;
        assert_eq!(done["wants"]["back_paise"].as_i64(), Some(back), "{end}");
        if let Some(safe) = safe {
            assert_eq!(done["safe_to_spend"]["paise"].as_i64(), Some(safe), "{end}");
            assert_eq!(done["spending"]["personal_left_paise"].as_i64(), Some(safe), "{end}");
        } else {
            // The rest arrived: the same as had the bank shown all ₹2,000 at once.
            let c = app_at(None, NOW).await;
            let cs = person(&c).await;
            let cp = seed(&c, &cs).await;
            take_back_and_move(&c, &cs, &cp).await;
            bank_shows(&c, &cs, 2000, "10Dec26", LATER, 430_599_880_620).await;
            let whole = summary(&app_at(Some(c.db.clone()), datetime!(2026-12-12 06:30:00 UTC)).await, &cs).await;
            for k in [&["spending", "personal_left_paise"][..], &["safe_to_spend", "paise"], &["wants", "back_paise"]] {
                let get = |v: &Value| k.iter().fold(v.clone(), |v, k| v[*k].clone());
                assert_eq!(get(&done), get(&whole), "{end} {k:?}");
            }
        }
        assert_eq!(unseen(&get_as(&at, &s, "/api/moves/list").await.json, &move_id), Some(0), "{end}");
    }
}

/// C3 (probe P13, S3-R33): a ₹2,000 take back made on 5 Dec and the bank's Kotak → HDFC pair the same
/// day; "I moved it" tapped five days later, on 10 Dec. The tap takes the pair from the take back's
/// day: each balance moves once, the tap is seen, and the Kotak debit is no question. The same when
/// the debit was first answered "moved to spending" (S3-R27: the tap supersedes it).
#[tokio::test]
async fn a_late_tap_takes_the_texts_from_the_take_back_day() {
    for answered in [false, true] {
        let fifth = datetime!(2026-12-05 04:30:00 UTC);
        let t = app_at(None, fifth).await;
        let s = person(&t).await;
        let p = seed(&t, &s).await;
        exec(&t, &s, &p, "UPDATE accounts SET balance_as_of = '2026-12-01T00:00:00Z' WHERE account_id LIKE '{p}%'").await;
        let out = ok(&t, &s, "/api/wants/take-back", json!({"goal_id": format!("{p}shoes"), "amount_paise": BACK, "to_spending": true, "expect_saved_paise": 300_000})).await;
        let tb = out["take_backs"][0]["id"].as_str().unwrap().to_string();
        bank_shows(&t, &s, 2000, "05Dec26", datetime!(2026-12-05 06:30:00 UTC), 430_599_880_700).await;
        if answered {
            let then = app_at(Some(t.db.clone()), datetime!(2026-12-05 06:30:00 UTC)).await;
            let txn: String = sqlx::query_scalar("SELECT txn_id FROM transactions WHERE user_id = ? AND direction = 'debit'").bind(&s.user_id).fetch_one(&t.db).await.unwrap();
            ok(&then, &s, "/api/money/questions/answer", json!({"txn_id": txn, "parts": [{"kind": "moved_to_spending", "amount_paise": BACK}]})).await;
        }
        let tenth = app_at(Some(t.db.clone()), NOW).await;
        ok(&tenth, &s, "/api/wants/take-back/moved", json!({"take_back_id": tb})).await;
        assert_eq!((balance(&t, &p, "kotak").await, balance(&t, &p, "hdfc").await), (5_233_400 - BACK, 3_500_000 + BACK), "answered {answered}: each balance moved once");
        let move_id: String = sqlx::query_scalar("SELECT move_id FROM take_backs WHERE take_back_id = ?").bind(&tb).fetch_one(&t.db).await.unwrap();
        assert_eq!(unseen(&get_as(&tenth, &s, "/api/moves/list").await.json, &move_id), Some(0), "answered {answered}: the tap is seen");
        let open: Vec<Value> = get_as(&tenth, &s, "/api/money/questions").await.json.as_array().unwrap().iter().filter(|q| q["answered_paise"].as_i64() < q["amount_paise"].as_i64()).cloned().collect();
        assert!(open.is_empty(), "answered {answered}: the Kotak debit is the take back's: {open:?}");
        assert_eq!(summary(&tenth, &s).await["wants"]["back_paise"].as_i64(), Some(BACK), "answered {answered}");
    }
}

/// I1 (probe P3, S3-R32): ₹2,000 taken back out of Shoes (₹3,000) and tapped; the bank shows
/// ₹1,500 and "I moved less". The ₹500 that never moved goes back into Shoes: the take back and its
/// contribution shrink to ₹1,500, Shoes holds ₹1,500, back is ₹1,500, and Kotak's free money is what
/// it was before the take back.
#[tokio::test]
async fn moved_less_on_a_take_back_returns_the_rest_to_its_envelope() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let free = |plan: &Value| plan["accounts"].as_array().unwrap().iter().find(|a| a["name"] == "Kotak").unwrap()["free"]["paise"].as_i64().unwrap();
    let before = free(&summary(&t, &s).await);
    let (tb, move_id) = take_back_and_move(&t, &s, &p).await;
    bank_shows(&t, &s, 1500, "10Dec26", LATER, 430_599_880_800).await;
    let later = app_at(Some(t.db.clone()), LATER).await;
    ok(&later, &s, "/api/moves/less", json!({"move_id": move_id})).await;
    let plan = summary(&later, &s).await;
    let shoes = plan["budget"]["goals"].as_array().unwrap().iter().find(|g| g["id"] == format!("{p}shoes")).unwrap();
    assert_eq!(shoes["saved_paise"].as_i64(), Some(150_000), "{shoes}");
    assert_eq!(plan["wants"]["back_paise"].as_i64(), Some(150_000));
    assert_eq!(free(&plan), before, "the unmoved ₹500 is Shoes' again, not free savings");
    let rows: (i64, i64) = sqlx::query_as("SELECT t.amount_paise, c.amount_paise FROM take_backs t JOIN goal_contributions c ON c.id = t.contribution_id WHERE t.take_back_id = ?")
        .bind(&tb)
        .fetch_one(&t.db)
        .await
        .unwrap();
    assert_eq!(rows, (150_000, -150_000));
    assert_eq!((balance(&t, &p, "kotak").await, balance(&t, &p, "hdfc").await), (5_233_400 - 150_000, 3_500_000 + 150_000));
}
