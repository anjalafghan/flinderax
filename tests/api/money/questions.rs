//! Money leaving the reserve gets one question: `GET /api/money/questions` lists them with their
//! choices, an answer draws on the goals in the dip order, re-answering replaces the draws, clearing
//! gives the goal money back, and no answer moves a paisa.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use time::macros::datetime;

use crate::common::{app_with, Res, Session, TestApp, COUNTER, real_person};

async fn app() -> TestApp {
    // 10 Dec 2026, 10:00 in India.
    app_with(|s| s.at(datetime!(2026-12-10 04:30:00 UTC)), |_| axum::Router::new()).await
}

async fn person(t: &TestApp) -> Session {
    real_person(t, "ask").await
}

async fn get_as(t: &TestApp, s: &Session, path: &str) -> Res {
    t.call(Method::GET, path, &[("authorization", &s.bearer())], None).await
}

async fn post_as(t: &TestApp, s: &Session, path: &str, body: Value, key: Option<&str>) -> Res {
    let auth = s.bearer();
    let mut headers = vec![("authorization", auth.as_str())];
    if let Some(k) = key {
        headers.push(("idempotency-key", k));
    }
    t.call(Method::POST, path, &headers, Some(body)).await
}

async fn exec(t: &TestApp, s: &Session, p: &str, sql: &str) {
    t.exec(&sql.replace("{u}", &s.user_id).replace("{p}", p)).await;
}

/// The gold fixture (`rules::money::test_fixtures::gold`) in the database: HDFC ₹35,000 and Kotak
/// ₹20,464, both known this morning; Kotak holds Freedom ₹20,000 (priority 1, of ₹30,000, so
/// Backup gets a monthly share too), Backup ₹6,345 (priority 2) and ₹958 toward Insurance due in
/// January. Kotak debits ₹2,380 on 8 Dec and ₹31,870 on 9 Dec; an HDFC debit too. Returns the prefix.
async fn seed_gold(t: &TestApp, s: &Session) -> String {
    let p = format!("g{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    exec(t, s, &p, "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, locked, balance_as_of, balance_source) VALUES
        ('{p}hdfc', '{u}', 'HDFC', 'bank', 3500000, 3500000, 'spending', 0, '2026-12-10T00:00:00Z', 'typed'),
        ('{p}kotak', '{u}', 'Kotak', 'bank', 2046400, 2046400, 'reserve', 0, '2026-12-10T00:00:00Z', 'typed')").await;
    exec(t, s, &p, "INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at)
        VALUES ('{p}pay', '{u}', 'Salary', 9500000, 30, '{p}hdfc', '2026-01-01T00:00:00Z')").await;
    exec(t, s, &p, "INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, account_id, category, bucket, frequency, due_month, start_month, created_at) VALUES
        ('{p}rent', '{u}', 'Rent', 2200000, 3, '{p}hdfc', 'rent', 'needs', 'monthly', NULL, NULL, '2026-01-01T00:00:00Z'),
        ('{p}sip', '{u}', 'SIP', 3000000, 7, '{p}hdfc', 'sip', 'savings', 'monthly', NULL, NULL, '2026-01-01T00:00:00Z'),
        ('{p}ins', '{u}', 'Insurance', 1149600, 12, '{p}kotak', 'insurance', 'needs', 'yearly', 1, '2027-01', '2026-01-01T00:00:00Z')").await;
    exec(t, s, &p, "INSERT INTO user_settings (user_id, spending_paise, allocation_day) VALUES ('{u}', 1900000, 2)").await;
    exec(t, s, &p, "INSERT INTO goals (goal_id, user_id, name, kind, target_paise, priority, created_at, bucket) VALUES
        ('{p}em', '{u}', 'Freedom', 'custom', 3000000, 1, '2026-01-01T00:00:00Z', 'needs'),
        ('{p}bk', '{u}', 'Backup', 'custom', 10000000, 2, '2026-01-01T00:00:00Z', 'needs'),
        ('{p}shoes', '{u}', 'Want A', 'custom', 1000000, 3, '2026-01-01T00:00:00Z', 'wants')").await;
    exec(t, s, &p, "INSERT INTO goal_contributions (goal_id, amount_paise, on_day, created_at) VALUES
        ('{p}em', 2000000, '2026-08-01', '2026-08-01T00:00:00Z'), ('{p}bk', 634500, '2026-08-01', '2026-08-01T00:00:00Z')").await;
    // Set aside before the question window began (27 Oct), so all of what Kotak is short of it is
    // money that went before the window (S2-R50 asks only that as such).
    exec(t, s, &p, "INSERT INTO bill_set_asides (set_aside_id, user_id, commitment_id, due_on, amount_paise, created_at)
        VALUES ('{p}sa', '{u}', '{p}ins', '2027-01-12', 95800, '2026-10-01T00:00:00Z')").await;
    exec(t, s, &p, "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, account_id, source, dedupe_key) VALUES
        ('{p}gift', '{u}', '2026-12-08', 'debit', 238000, 'Merchant A', 'uncategorized', '{p}kotak', 'sms', '{p}k1'),
        ('{p}gold', '{u}', '2026-12-09', 'debit', 3187000, 'Merchant B', 'uncategorized', '{p}kotak', 'sms', '{p}k2'),
        ('{p}food', '{u}', '2026-12-09', 'debit', 50000, 'Merchant C', 'food', '{p}hdfc', 'sms', '{p}k3')").await;
    p
}

/// The pots a question offers, by name (`picker`; the raw `choices` it is built from are not sent).
fn pots(q: &Value) -> Vec<String> {
    q["picker"].as_array().unwrap().iter().map(|p| p["pot"].as_str().unwrap().to_string()).collect()
}

/// The (value, label) of one pot's options.
fn options(q: &Value, pot: &str) -> Vec<(String, String)> {
    let p = q["picker"].as_array().unwrap().iter().find(|p| p["pot"] == pot).unwrap_or_else(|| panic!("no {pot} pot: {q}"));
    p["options"].as_array().unwrap().iter().map(|o| (o["value"].as_str().unwrap().to_string(), o["label"].as_str().unwrap().to_string())).collect()
}

fn invested(txn: &str, amount: i64) -> Value {
    json!({"txn_id": txn, "parts": [{"kind": "invested", "amount_paise": amount}]})
}

fn kotak<'a>(plan: &'a Value, p: &str) -> &'a Value {
    plan["accounts"].as_array().unwrap().iter().find(|a| a["account_id"] == format!("{p}kotak")).unwrap()
}

/// (goal id, saved) of every goal in the plan.
fn saved(plan: &Value) -> Vec<(String, i64)> {
    plan["budget"]["goals"].as_array().unwrap().iter().map(|g| (g["id"].as_str().unwrap().to_string(), g["saved_paise"].as_i64().unwrap())).collect()
}

async fn summary(t: &TestApp, s: &Session) -> Value {
    let r = get_as(t, s, "/api/dashboard/summary").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json
}

#[tokio::test]
async fn answer_and_see_the_goals_move() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_gold(&t, &s).await;
    let before = summary(&t, &s).await;
    assert_eq!(kotak(&before, &p)["gap"]["paise"], 683_900, "{}", kotak(&before, &p));

    let r = get_as(&t, &s, "/api/money/questions").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let list = r.json.as_array().unwrap();
    let ids: Vec<&str> = list.iter().map(|q| q["txn_id"].as_str().unwrap()).collect();
    assert_eq!(ids, [format!("{p}gift"), format!("{p}gold")]);
    assert_eq!(list[0]["text"], "₹2,380 left Kotak on 8 Dec. What was it?");
    assert_eq!(list[1]["merchant"], "Merchant B");
    assert_eq!(list[1]["amount_paise"], 3_187_000);
    // One list to answer from: the picker, ready to show; the raw choices it is made from stay on the server.
    assert!(list[0].get("choices").is_none(), "{}", list[0]);
    let goals = options(&list[0], "goal");
    assert_eq!(goals.iter().filter(|(v, _)| v.starts_with("want:")).collect::<Vec<_>>(), [&(format!("want:{p}shoes"), "Want A".to_string())]);
    assert_eq!(goals.iter().filter(|(v, _)| v.starts_with("need:")).count(), 2);
    assert!(options(&list[0], "bill").contains(&(format!("bill:{p}ins"), "Insurance".to_string())));
    assert!(options(&list[0], "saved").iter().any(|(v, l)| v == "moved" && l.contains("HDFC")), "{:?}", options(&list[0], "saved"));
    assert!(pots(&list[0]).contains(&"split".to_string()));

    let r = post_as(&t, &s, "/api/money/questions/answer", invested(&format!("{p}gold"), 3_187_000), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let k = kotak(&r.json, &p);
    assert!(k["gap"].is_null(), "{k}");
    assert_eq!(k["free"]["paise"], 0);
    assert_eq!(k["balance_paise"], 2_046_400, "no paise moved");
    let backup = r.json["budget"]["goals"].as_array().unwrap().iter().find(|g| g["id"] == format!("{p}bk")).unwrap();
    assert_eq!((backup["saved_paise"].as_i64(), backup["back_on_track_by"].as_str()), (Some(0), Some("2027-01-01")), "{backup}");
    assert_eq!(r.json, summary(&t, &s).await, "the answer is the plan from then on");
    let question = |plan: &Value, txn: String| plan["questions"].as_array().unwrap().iter().find(|q| q["txn_id"] == txn).unwrap().clone();
    let draws: Vec<(String, i64)> = question(&r.json, format!("{p}gold"))["draws"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| (d["goal_id"].as_str().unwrap().to_string(), d["amount_paise"].as_i64().unwrap()))
        .collect();
    assert_eq!(draws, [(format!("{p}bk"), 634_500), (format!("{p}em"), 49_400)]);
    // Still listed, now answered.
    let r = get_as(&t, &s, "/api/money/questions").await;
    let gold = r.json.as_array().unwrap().iter().find(|q| q["txn_id"] == format!("{p}gold")).unwrap().clone();
    assert_eq!(gold["answered_paise"], 3_187_000);
    assert_eq!(gold["parts"], json!([{"kind": "invested", "amount_paise": 3_187_000, "goal_id": null, "commitment_id": null}]));
}

#[tokio::test]
async fn reanswering_replaces_draws_exactly() {
    let t = app().await;
    let (s, fresh) = (person(&t).await, person(&t).await);
    let (p, q) = (seed_gold(&t, &s).await, seed_gold(&t, &fresh).await);
    let moved = |txn: String| json!({"txn_id": txn, "parts": [{"kind": "moved_to_spending", "amount_paise": 3_187_000}]});
    assert_eq!(post_as(&t, &s, "/api/money/questions/answer", invested(&format!("{p}gold"), 3_187_000), None).await.status, StatusCode::OK);
    let again = post_as(&t, &s, "/api/money/questions/answer", moved(format!("{p}gold")), None).await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.text);
    let once = post_as(&t, &fresh, "/api/money/questions/answer", moved(format!("{q}gold")), None).await;
    assert_eq!(once.status, StatusCode::OK);

    let kinds: Vec<String> = sqlx::query_scalar("SELECT kind FROM reserve_answers WHERE user_id = ?").bind(&s.user_id).fetch_all(&t.db).await.unwrap();
    assert_eq!(kinds, ["moved_to_spending"]);
    let strip = |v: Vec<(String, i64)>, pre: &str| v.into_iter().map(|(id, n)| (id.trim_start_matches(pre).to_string(), n)).collect::<Vec<_>>();
    assert_eq!(strip(saved(&again.json), &p), strip(saved(&once.json), &q));
}

#[tokio::test]
async fn clearing_an_answer_restores_goal_money() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_gold(&t, &s).await;
    let before = summary(&t, &s).await;
    let r = post_as(&t, &s, "/api/money/questions/answer", invested(&format!("{p}gold"), 3_187_000), None).await;
    assert_ne!(saved(&r.json), saved(&before));
    let r = post_as(&t, &s, "/api/money/questions/clear", json!({"txn_id": format!("{p}gold")}), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(saved(&r.json), saved(&before));
    assert_eq!(kotak(&r.json, &p)["gap"], kotak(&before, &p)["gap"], "the gap is back");
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM reserve_answers WHERE user_id = '{}'", s.user_id)).await, 0);
    assert_eq!(r.json, before, "everything is as it was");
}

#[tokio::test]
async fn a_split_with_a_want_and_a_bill() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_gold(&t, &s).await;
    let body = json!({"txn_id": format!("{p}gift"), "parts": [
        {"kind": "want_from_savings", "amount_paise": 193_000},
        {"kind": "need", "amount_paise": 45_000, "commitment_id": format!("{p}ins")},
    ]});
    let r = post_as(&t, &s, "/api/money/questions/answer", body, None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    // ₹450 came out of Insurance's ₹958; the rest of the gift out of free money.
    let ins = kotak(&r.json, &p)["earmarks"].as_array().unwrap().iter().find(|m| m["kind"] == "bill_set_aside").unwrap().clone();
    assert_eq!(ins["paise"], 95_800 - 45_000);
    let gift = r.json["questions"].as_array().unwrap().iter().find(|q| q["txn_id"] == format!("{p}gift")).unwrap().clone();
    assert_eq!(gift["draws"], json!([{"goal_id": null, "commitment_id": format!("{p}ins"), "due_on": "2027-01-12", "amount_paise": 45_000, "refill_monthly_paise": 0}]));
    let positions: Vec<(i64, String)> = sqlx::query_as("SELECT position, kind FROM reserve_answers ORDER BY position").fetch_all(&t.db).await.unwrap();
    assert_eq!(positions, [(0, "want_from_savings".to_string()), (1, "need".to_string())]);
}

#[tokio::test]
async fn parts_must_add_up() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_gold(&t, &s).await;
    let r = post_as(&t, &s, "/api/money/questions/answer", invested(&format!("{p}gold"), 3_290_000), None).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.text);
    assert_eq!(r.json["field"], "parts");
    assert_eq!(r.json["code"], "invalid");
    let want = json!({"txn_id": format!("{p}gold"), "parts": [{"kind": "want", "amount_paise": 3_187_000, "goal_id": format!("{p}em")}]});
    let r = post_as(&t, &s, "/api/money/questions/answer", want, None).await;
    assert_eq!((r.status, r.json["field"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("parts")), "{}", r.text);
    let bill = json!({"txn_id": format!("{p}gold"), "parts": [{"kind": "need", "amount_paise": 3_187_000, "commitment_id": "someone-elses"}]});
    let r = post_as(&t, &s, "/api/money/questions/answer", bill, None).await;
    assert_eq!((r.status, r.json["field"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("parts")), "{}", r.text);
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM reserve_answers WHERE user_id = '{}'", s.user_id)).await, 0);
}

#[tokio::test]
async fn not_my_question_is_404() {
    let t = app().await;
    let (s, other) = (person(&t).await, person(&t).await);
    let p = seed_gold(&t, &s).await;
    let q = seed_gold(&t, &other).await;
    let theirs = post_as(&t, &s, "/api/money/questions/answer", invested(&format!("{q}gold"), 3_187_000), None).await;
    assert_eq!(theirs.status, StatusCode::NOT_FOUND, "{}", theirs.text);
    let hdfc = post_as(&t, &s, "/api/money/questions/answer", invested(&format!("{p}food"), 50_000), None).await;
    assert_eq!(hdfc.status, StatusCode::NOT_FOUND, "{}", hdfc.text);
    let clear = post_as(&t, &s, "/api/money/questions/clear", json!({"txn_id": format!("{q}gold")}), None).await;
    assert_eq!(clear.status, StatusCode::NOT_FOUND);
    assert_eq!(t.scalar("SELECT COUNT(*) FROM reserve_answers").await, 0);
    assert_eq!(t.get("/api/money/questions").await.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn same_answer_twice_with_one_key_is_one() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_gold(&t, &s).await;
    let body = invested(&format!("{p}gold"), 3_187_000);
    let a = post_as(&t, &s, "/api/money/questions/answer", body.clone(), Some("answer-1")).await;
    let b = post_as(&t, &s, "/api/money/questions/answer", body, Some("answer-1")).await;
    assert_eq!((a.status, b.status), (StatusCode::OK, StatusCode::OK), "{}", b.text);
    assert_eq!(b.headers.get("idempotent-replay").map(|v| v.to_str().unwrap()), Some("true"));
    assert_eq!(a.json, b.json);
    let ids: Vec<String> = sqlx::query_scalar("SELECT answer_id FROM reserve_answers WHERE user_id = ?").bind(&s.user_id).fetch_all(&t.db).await.unwrap();
    assert_eq!(ids.len(), 1);
    let at: String = sqlx::query_scalar("SELECT created_at FROM reserve_answers").fetch_one(&t.db).await.unwrap();
    assert_eq!(at, "2026-12-10T04:30:00Z", "created_at is the app's clock");
}

#[tokio::test]
async fn a_cred_pass_through_is_never_asked() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_gold(&t, &s).await;
    // The credit's rail as ingest decides it from the payee's CRED tag (`rules::classify`).
    exec(&t, &s, &p, "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, account_id, source, dedupe_key, rail) VALUES
        ('{p}cc', '{u}', '2026-12-03', 'credit', 123400, 'UPI-ACME-1-PAID VIA CRE', 'transfer', '{p}kotak', 'sms', '{p}k4', 'cred'),
        ('{p}cd', '{u}', '2026-12-04', 'debit', 123400, 'Merchant D', 'uncategorized', '{p}kotak', 'sms', '{p}k5', NULL)").await;
    let r = get_as(&t, &s, "/api/money/questions").await;
    let ids: Vec<&str> = r.json.as_array().unwrap().iter().map(|q| q["txn_id"].as_str().unwrap()).collect();
    assert_eq!(ids, [format!("{p}gift"), format!("{p}gold")], "the CRED pair is not a question");
    let input = {
        let mut conn = t.db.acquire().await.unwrap();
        joy::db::money::load_input(&mut conn, &s.user_id, time::macros::date!(2026 - 12 - 10), 330).await.unwrap_or_else(|e| panic!("{}", e.1))
    };
    let pass: Vec<&str> = input.bank_rows.iter().filter(|r| r.pass_through).map(|r| r.txn_id.as_str()).collect();
    assert_eq!(pass, [format!("{p}cc"), format!("{p}cd")]);
}

/// PF9: a Kotak debit answered as a spread bill pays it once, through its answer, never again as a
/// bank row of the bill's category.
#[tokio::test]
async fn an_answered_debit_pays_a_spread_bill_once() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_gold(&t, &s).await;
    exec(&t, &s, &p, "INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, account_id, category, bucket, spread, created_at)
        VALUES ('{p}office', '{u}', 'Office travel', 200000, 1, '{p}hdfc', 'transport', 'needs', 1, '2026-01-01T00:00:00Z')").await;
    exec(&t, &s, &p, "UPDATE transactions SET category = 'transport' WHERE txn_id = '{p}gift'").await;
    let paid = |plan: &Value| plan["spending"]["spread_paid"].as_array().unwrap().iter().find(|x| x["commitment_id"] == format!("{p}office")).unwrap()["paid_paise"].as_i64();
    assert_eq!(paid(&summary(&t, &s).await), Some(200_000), "unanswered, the transport debit pays it");
    let body = json!({"txn_id": format!("{p}gift"), "parts": [
        {"kind": "want_from_savings", "amount_paise": 193_000},
        {"kind": "need", "amount_paise": 45_000, "commitment_id": format!("{p}office")},
    ]});
    let r = post_as(&t, &s, "/api/money/questions/answer", body, None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(paid(&r.json), Some(45_000), "the answer's ₹450, not the whole debit as well");
}

/// Minor 2: once a move explains a withdrawal, its answer no longer lowers goal money.
#[tokio::test]
async fn an_answer_a_move_explains_is_ignored() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_gold(&t, &s).await;
    let before = summary(&t, &s).await;
    let r = post_as(&t, &s, "/api/money/questions/answer", invested(&format!("{p}gold"), 3_187_000), None).await;
    assert_ne!(saved(&r.json), saved(&before), "the answer dipped the goals");
    exec(&t, &s, &p, "INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, from_account_id, to_account_id, from_txn_id, created_at)
        VALUES ('{p}mv', '{u}', 'card_bill', 'none:2026-12-13', 3187000, 'moved', '{p}kotak', '{p}hdfc', '{p}gold', '2026-12-09T10:00:00Z')").await;
    let after = summary(&t, &s).await;
    assert!(after["questions"].as_array().unwrap().iter().all(|q| q["txn_id"] != format!("{p}gold")), "no longer a question");
    assert_eq!(saved(&after), saved(&before));
}

/// S2-R12 through the API: a withdrawal older than the window is asked as money from before, one
/// part only; answering it dips the needs lowest priority first and only the rest stays a gap.
#[tokio::test]
async fn money_from_before_is_asked_once() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_gold(&t, &s).await;
    exec(&t, &s, &p, "UPDATE transactions SET occurred_on = '2026-10-20' WHERE txn_id = '{p}gold'").await;
    let r = get_as(&t, &s, "/api/money/questions").await;
    let list = r.json.as_array().unwrap();
    let ids: Vec<&str> = list.iter().map(|q| q["txn_id"].as_str().unwrap()).collect();
    let before = format!("before:{p}kotak");
    assert_eq!(ids, [format!("{p}gift"), before.clone()]);
    let b = &list[1];
    assert_eq!(b["text"], "₹4,459 of Kotak money went before 27 Oct without an answer");
    assert_eq!((b["amount_paise"].as_i64(), pots(b).contains(&"split".to_string())), (Some(445_900), false));

    let two = json!({"txn_id": before, "parts": [{"kind": "invested", "amount_paise": 500_000}, {"kind": "want_from_savings", "amount_paise": 42_900}]});
    let r = post_as(&t, &s, "/api/money/questions/answer", two, None).await;
    assert_eq!((r.status, r.json["field"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("parts")), "{}", r.text);
    let r = post_as(&t, &s, "/api/money/questions/answer", invested(&before, 445_900), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(kotak(&r.json, &p)["gap"]["paise"], 238_000, "only the 8 Dec one is left");
    let backup = saved(&r.json).into_iter().find(|(id, _)| *id == format!("{p}bk")).unwrap().1;
    assert_eq!(backup, 634_500 - 445_900, "Backup first: the lowest priority");
    let q = r.json["questions"].as_array().unwrap().iter().find(|q| q["txn_id"] == before).unwrap().clone();
    assert_eq!((q["amount_paise"].as_i64(), q["answered_paise"].as_i64()), (Some(445_900), Some(445_900)), "nothing more to ask");
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM reserve_before_answers WHERE user_id = '{}' AND window_start = '2026-10-27'", s.user_id)).await, 1);
    // S2-R18: it saw ₹4,459 gone with no withdrawal to show for it, and covers no more of that.
    assert_eq!(t.scalar(&format!("SELECT undated_paise FROM reserve_before_answers WHERE user_id = '{}'", s.user_id)).await, 445_900);
    // Still listed, with its answer, so it can be seen and cleared (S2-R17); no more to answer.
    let r = get_as(&t, &s, "/api/money/questions").await;
    let b = r.json.as_array().unwrap().iter().find(|q| q["txn_id"] == before).unwrap().clone();
    assert_eq!(b["text"], "₹4,459 of Kotak money that went before 27 Oct is answered");
    assert_eq!(b["before_answers"][0]["applied_paise"], 445_900);
    assert_eq!(b["before_answers"][0]["parts"][0]["kind"], "invested");
    let again = post_as(&t, &s, "/api/money/questions/answer", invested(&before, 445_900), None).await;
    assert_eq!(again.status, StatusCode::NOT_FOUND);
    // Cleared, it is asked again.
    let r = post_as(&t, &s, "/api/money/questions/clear", json!({"txn_id": before}), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert!(r.json["questions"].as_array().unwrap().iter().any(|q| q["txn_id"] == before && q["answered_paise"] == 0));
    let other = post_as(&t, &s, "/api/money/questions/clear", json!({"txn_id": format!("before:{p}hdfc")}), None).await;
    assert_eq!(other.status, StatusCode::NOT_FOUND);
}

/// S2-R22 through the API: settling lowers what a before-answer saw of money no withdrawal shows
/// when the gap closes, and never raises it; a later such loss is asked, goal money untouched.
#[tokio::test]
async fn a_closed_gap_lowers_what_a_before_answer_covers() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_gold(&t, &s).await;
    exec(&t, &s, &p, "UPDATE transactions SET occurred_on = '2026-10-20' WHERE txn_id = '{p}gold'").await;
    let before = format!("before:{p}kotak");
    let r = post_as(&t, &s, "/api/money/questions/answer", invested(&before, 445_900), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let stored = || async { t.scalar(&format!("SELECT undated_paise FROM reserve_before_answers WHERE user_id = '{}'", s.user_id)).await };
    assert_eq!(stored().await, 445_900);
    let shift = |by: i64| format!("UPDATE accounts SET base_paise = base_paise + {by}, balance_paise = balance_paise + {by} WHERE account_id = '{{p}}kotak'");
    // The money comes back: the next look at the plan lowers what the answer saw.
    exec(&t, &s, &p, &shift(445_900)).await;
    summary(&t, &s).await;
    assert_eq!(stored().await, 0);
    let backup_then = saved(&summary(&t, &s).await).into_iter().find(|(id, _)| *id == format!("{p}bk")).unwrap().1;
    // Later ₹3,000 goes with no debit row: asked, Backup untouched, and the stored amount stays 0.
    exec(&t, &s, &p, &shift(-300_000)).await;
    let plan = summary(&t, &s).await;
    let q = plan["questions"].as_array().unwrap().iter().find(|q| q["txn_id"] == before).unwrap().clone();
    assert_eq!(q["amount_paise"].as_i64().unwrap() - q["answered_paise"].as_i64().unwrap(), 300_000, "{q}");
    assert_eq!(saved(&plan).into_iter().find(|(id, _)| *id == format!("{p}bk")).unwrap().1, backup_then);
    assert_eq!(stored().await, 0, "never raised");
}

/// S2-R25 (the re-review's probe): the gap closes and a new loss comes, both by bank texts, with
/// no look at the plan between them. The text that closes the gap lowers what the answer saw in
/// its own transaction, so the later loss never goes to the old answer and Backup keeps its money
/// (since S3-R2 it is said as Kotak holding less, not asked as money from before).
#[tokio::test]
async fn a_gap_closed_by_a_text_lowers_the_answer_before_the_next_text() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_gold(&t, &s).await;
    exec(&t, &s, &p, "UPDATE transactions SET occurred_on = '2026-10-20' WHERE txn_id = '{p}gold'").await;
    exec(&t, &s, &p, "UPDATE accounts SET last_4_digits = '2222' WHERE account_id = '{p}kotak'").await;
    let before = format!("before:{p}kotak");
    let r = post_as(&t, &s, "/api/money/questions/answer", invested(&before, 445_900), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let stored = || async { t.scalar(&format!("SELECT undated_paise FROM reserve_before_answers WHERE user_id = '{}'", s.user_id)).await };
    let later = TestApp { app: joy::http::build_router_with(joy::state::AppState::for_tests(t.db.clone()).at(time::macros::datetime!(2026-12-10 08:30:00 UTC)), axum::Router::new()), db: t.db.clone() };
    let bal: i64 = t.scalar(&format!("SELECT balance_paise FROM accounts WHERE account_id = '{p}kotak'")).await;
    let up = (bal + 445_900) / 100;
    let r = post_as(&later, &s, "/api/ingest/parse", json!({"text": format!("INR 4,459.00 credited to A/c no. XX2222 on 10-12-26 11:00:00 REFUND Cr from DEMO CORP. Avl Bal INR {up}.00 - Axis Bank")}), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(stored().await, 0, "lowered with the text that closed the gap");
    let down = up + 1 - 3000;
    let r = post_as(&later, &s, "/api/ingest/parse", json!({"text": format!("INR 1.00 credited to A/c no. XX2222 on 10-12-26 12:00:00 REFUND Cr from DEMO CORP. Avl Bal INR {down}.00 - Axis Bank")}), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let plan = get_as(&later, &s, "/api/dashboard/summary").await.json;
    // S3-R2: the gap was 0 after the window began, so the later loss is not money from before:
    // the answer never takes it, and the gap says Kotak holds less than it promises.
    let q = plan["questions"].as_array().unwrap().iter().find(|q| q["txn_id"] == before).cloned().expect("listed with its answer");
    assert_eq!(q["amount_paise"].as_i64().unwrap() - q["answered_paise"].as_i64().unwrap(), 0, "{q}");
    let gap = &kotak(&plan, &p)["gap"];
    assert!((238_000 + 299_900..=238_000 + 300_000).contains(&gap["paise"].as_i64().unwrap()), "the 8 Dec withdrawal and the loss: {gap}");
    assert!(gap["text"].as_str().unwrap().ends_with("; Kotak holds ₹2,999 less than its goals are promised"), "{gap}");
    assert_eq!(saved(&plan).into_iter().find(|(id, _)| *id == format!("{p}bk")).unwrap().1, 634_500);
    assert_eq!(stored().await, 0);
}

/// S2-R25: fixing a hand entry's amount moves a balance, so it runs the ratchet in its own
/// transaction too (here the reserve's gap had already closed with no look at the plan since).
#[tokio::test]
async fn fixing_a_hand_entry_lowers_what_a_before_answer_saw() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_gold(&t, &s).await;
    exec(&t, &s, &p, "UPDATE transactions SET occurred_on = '2026-10-20' WHERE txn_id = '{p}gold'").await;
    let before = format!("before:{p}kotak");
    let r = post_as(&t, &s, "/api/money/questions/answer", invested(&before, 445_900), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let stored = || async { t.scalar(&format!("SELECT undated_paise FROM reserve_before_answers WHERE user_id = '{}'", s.user_id)).await };
    exec(&t, &s, &p, "UPDATE accounts SET base_paise = base_paise + 542900, balance_paise = balance_paise + 542900 WHERE account_id = '{p}kotak'").await;
    exec(&t, &s, &p, "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, account_id, source, dedupe_key, created_at)
        VALUES ('{p}hand', '{u}', '2026-12-09', 'debit', 10000, 'Merchant D', 'food', '{p}kotak', 'manual', '{p}m1', '2026-12-10T00:00:00Z')").await;
    assert_eq!(stored().await, 445_900);
    let r = post_as(&t, &s, "/api/ingest/transactions/update", json!({"txn_id": format!("{p}hand"), "amount_paise": 20000}), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(stored().await, 0, "lowered in the update's transaction");
}

/// Minor 5 through the API: a need naming a goal and a bill is refused.
#[tokio::test]
async fn a_need_is_a_goal_or_a_bill() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_gold(&t, &s).await;
    let both = json!({"txn_id": format!("{p}gold"), "parts": [{"kind": "need", "amount_paise": 3_187_000, "goal_id": format!("{p}em"), "commitment_id": format!("{p}ins")}]});
    let r = post_as(&t, &s, "/api/money/questions/answer", both, None).await;
    assert_eq!((r.status, r.json["field"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("parts")), "{}", r.text);
}

/// S2-R17 through the loader: withdrawals that aged out after a before-answer's window are read
/// back and asked, never taken by that answer.
#[tokio::test]
async fn money_gone_after_a_before_answers_window_is_asked() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_gold(&t, &s).await;
    exec(&t, &s, &p, "UPDATE transactions SET occurred_on = '2026-10-20' WHERE txn_id = '{p}gold'").await;
    let before = format!("before:{p}kotak");
    let r = post_as(&t, &s, "/api/money/questions/answer", invested(&before, 445_900), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    // Had it been given with the window starting 15 Oct, 20 Oct's withdrawals went after it.
    exec(&t, &s, &p, "UPDATE reserve_before_answers SET window_start = '2026-10-15' WHERE user_id = '{u}'").await;
    exec(&t, &s, &p, "UPDATE transactions SET occurred_on = '2026-10-20' WHERE txn_id = '{p}gift'").await;
    let r = get_as(&t, &s, "/api/money/questions").await;
    let b = r.json.as_array().unwrap().iter().find(|q| q["txn_id"] == before).unwrap().clone();
    assert_eq!((b["amount_paise"].as_i64(), b["answered_paise"].as_i64()), (Some(683_900), Some(0)), "{b}");
    assert_eq!(b["before_answers"][0]["applied_paise"], 0);
    assert!(r.json.as_array().unwrap().iter().all(|q| q["txn_id"] != format!("{p}gift")), "aged out: asked only as money from before");
}

/// S2-R31: a goal put away stays a valid draw target for answers already given: archiving it never
/// re-opens an answered withdrawal, and `/api/goals/archived` shows what it holds less that draw.
#[tokio::test]
async fn archiving_a_drawn_goal_keeps_the_answer() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_gold(&t, &s).await;
    let gift = format!("{p}gift");
    let body = json!({"txn_id": gift, "parts": [{"kind": "need", "goal_id": format!("{p}em"), "amount_paise": 238_000}]});
    let r = post_as(&t, &s, "/api/money/questions/answer", body, None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let answered = |plan: &Value| plan["questions"].as_array().unwrap().iter().find(|q| q["txn_id"] == gift.as_str()).map(|q| q["answered_paise"].as_i64().unwrap());
    assert_eq!(answered(&r.json), Some(238_000));
    let em = |plan: &Value| saved(plan).into_iter().find(|g| g.0 == format!("{p}em")).map(|g| g.1);
    assert_eq!(em(&r.json), Some(2_000_000 - 238_000));

    let r = post_as(&t, &s, "/api/goals/archive", json!({"goal_id": format!("{p}em")}), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let plan = summary(&t, &s).await;
    assert_eq!(answered(&plan), Some(238_000), "the answer still holds: {}", plan["questions"]);
    let open = get_as(&t, &s, "/api/money/questions").await.json;
    assert!(!open.as_array().unwrap().iter().any(|q| q["txn_id"] == gift.as_str() && q["answered_paise"] == 0), "{open}");
    let archived = get_as(&t, &s, "/api/goals/archived").await.json;
    assert_eq!(archived[0]["saved_paise"], 2_000_000 - 238_000, "{archived}");

    let r = post_as(&t, &s, "/api/goals/unarchive", json!({"goal_id": format!("{p}em")}), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(em(&summary(&t, &s).await), Some(2_000_000 - 238_000));
}

/// O-4: "Dates" answers a withdrawal as spent from savings and files the row under Dates (unless
/// it is locked), so "Was this one date?" can tie it to the date; the goals move as "Just spending"
/// moves them; with any other kind, or for money from before, it is refused.
#[tokio::test]
async fn dates_answers_from_savings_and_files_the_row_o4() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_gold(&t, &s).await;
    let gift = format!("{p}gift");
    let wrong = json!({"txn_id": gift, "dates": true, "parts": [{"kind": "invested", "amount_paise": 238_000}]});
    let r = post_as(&t, &s, "/api/money/questions/answer", wrong, None).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.text);
    assert_eq!(r.json["field"], "dates");

    let body = json!({"txn_id": gift, "dates": true, "parts": [{"kind": "want_from_savings", "amount_paise": 238_000}]});
    let r = post_as(&t, &s, "/api/money/questions/answer", body, Some("dates-1")).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let as_dates = saved(&r.json);
    assert_eq!(t.scalar(&format!("SELECT category = 'dates' FROM transactions WHERE txn_id = '{gift}'")).await, 1);
    assert_eq!(t.scalar(&format!("SELECT category_locked FROM transactions WHERE txn_id = '{gift}'")).await, 0, "filed, not locked");
    let r = get_as(&t, &s, "/api/money/questions").await;
    let q = r.json.as_array().unwrap().iter().find(|q| q["txn_id"] == gift).unwrap().clone();
    assert_eq!(q["category"], "dates");

    // The same as "Just spending" for the money.
    let r = post_as(&t, &s, "/api/money/questions/clear", json!({"txn_id": gift}), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let body = json!({"txn_id": gift, "parts": [{"kind": "want_from_savings", "amount_paise": 238_000}]});
    let r = post_as(&t, &s, "/api/money/questions/answer", body, None).await;
    assert_eq!(saved(&r.json), as_dates);

    // A locked category stays.
    let gold = format!("{p}gold");
    t.exec(&format!("UPDATE transactions SET category = 'shopping', category_locked = 1 WHERE txn_id = '{gold}'")).await;
    let body = json!({"txn_id": gold, "dates": true, "parts": [{"kind": "want_from_savings", "amount_paise": 3_187_000}]});
    let r = post_as(&t, &s, "/api/money/questions/answer", body, None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(t.scalar(&format!("SELECT category = 'shopping' FROM transactions WHERE txn_id = '{gold}'")).await, 1);
}

/// O-1, O-2: the plan says the spending account's money as free and held, and lists each fixed
/// payment with what is paid and left; they add up to the Safe to spend sum.
#[tokio::test]
async fn the_plan_says_money_in_hand_and_each_fixed_payment_o1_o2() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_gold(&t, &s).await;
    // Office travel, ₹2,000 a month paid in bits by office travel debits: ₹412 so far.
    exec(&t, &s, &p, "INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, account_id, category, bucket, frequency, spread, created_at)
        VALUES ('{p}office', '{u}', 'office travel', 200000, 1, '{p}hdfc', 'office_travel', 'needs', 'monthly', 1, '2026-01-01T00:00:00Z')").await;
    exec(&t, &s, &p, "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, account_id, source, dedupe_key) VALUES
        ('{p}uts', '{u}', '2026-12-08', 'debit', 41200, 'Indian Railways UTS', 'office_travel', '{p}hdfc', 'sms', '{p}k9'),
        ('{p}cab', '{u}', '2026-12-08', 'debit', 30000, 'Uber', 'transport', '{p}hdfc', 'sms', '{p}k10')").await;
    let plan = summary(&t, &s).await;
    let office = plan["fixed"].as_array().unwrap().iter().find(|f| f["commitment_id"] == format!("{p}office")).unwrap().clone();
    assert_eq!((office["amount_paise"].as_i64(), office["paid_paise"].as_i64(), office["left_paise"].as_i64()), (Some(200_000), Some(41_200), Some(158_800)), "{office}");
    assert_eq!(office["spread"], true);
    let h = &plan["in_hand"];
    assert_eq!(h["free_paise"], plan["safe_to_spend"]["paise"]);
    let held: i64 = h["held"].as_array().unwrap().iter().map(|x| x["paise"].as_i64().unwrap()).sum();
    assert_eq!(h["in_hand_paise"].as_i64().unwrap() + h["short_paise"].as_i64().unwrap(), held + h["free_paise"].as_i64().unwrap(), "{h}");
    assert!(h["held"].as_array().unwrap().iter().any(|x| x["kind"] == "fixed" && x["label"] == "office travel" && x["paise"] == 158_800), "{h}");
}

async fn category(t: &TestApp, txn: &str) -> String {
    sqlx::query_scalar("SELECT category FROM transactions WHERE txn_id = ?").bind(txn).fetch_one(&t.db).await.unwrap()
}

/// Minor 1 (PF-I4): a "Dates" answer files the row under Dates; clearing it, or answering it as
/// anything else, puts back the category it replaced, unless the row was locked by hand since or
/// is no longer filed under Dates.
#[tokio::test]
async fn dates_filing_undone_on_clear_or_other_answer() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_gold(&t, &s).await;
    let gift = format!("{p}gift");
    t.exec(&format!("UPDATE transactions SET category = 'shopping' WHERE txn_id = '{gift}'")).await;
    let dates = json!({"txn_id": gift, "dates": true, "parts": [{"kind": "want_from_savings", "amount_paise": 238_000}]});
    let spending = json!({"txn_id": gift, "parts": [{"kind": "want_from_savings", "amount_paise": 238_000}]});

    // Filed, then cleared: back to shopping.
    let r = post_as(&t, &s, "/api/money/questions/answer", dates.clone(), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(category(&t, &gift).await, "dates");
    // Answering Dates again keeps what it first replaced.
    let r = post_as(&t, &s, "/api/money/questions/answer", dates.clone(), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let r = post_as(&t, &s, "/api/money/questions/clear", json!({"txn_id": gift}), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(category(&t, &gift).await, "shopping");

    // Filed, then answered "from savings" without Dates: back to shopping.
    post_as(&t, &s, "/api/money/questions/answer", dates.clone(), None).await;
    assert_eq!(category(&t, &gift).await, "dates");
    let r = post_as(&t, &s, "/api/money/questions/answer", spending.clone(), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(category(&t, &gift).await, "shopping");
    // Nothing is left to put back: clearing now leaves the row alone.
    t.exec(&format!("UPDATE transactions SET category = 'food' WHERE txn_id = '{gift}'")).await;
    post_as(&t, &s, "/api/money/questions/clear", json!({"txn_id": gift}), None).await;
    assert_eq!(category(&t, &gift).await, "food");

    // Filed, then locked by hand under Dates: clearing leaves it.
    post_as(&t, &s, "/api/money/questions/answer", dates.clone(), None).await;
    t.exec(&format!("UPDATE transactions SET category_locked = 1 WHERE txn_id = '{gift}'")).await;
    post_as(&t, &s, "/api/money/questions/clear", json!({"txn_id": gift}), None).await;
    assert_eq!(category(&t, &gift).await, "dates");

    // Filed, then re-filed by hand (unlocked) as something else: that stays too.
    t.exec(&format!("UPDATE transactions SET category = 'food', category_locked = 0 WHERE txn_id = '{gift}'")).await;
    post_as(&t, &s, "/api/money/questions/answer", dates, None).await;
    t.exec(&format!("UPDATE transactions SET category = 'travel' WHERE txn_id = '{gift}'")).await;
    post_as(&t, &s, "/api/money/questions/answer", spending, None).await;
    assert_eq!(category(&t, &gift).await, "travel");
}

/// S5-R2: a Kotak date is a savings dip, never Dates spending: filing the row under Dates moves
/// neither the Dates pot nor the plan's Dates figures.
#[tokio::test]
async fn dates_filing_leaves_dates_pot_unchanged() {
    let t = app().await;
    let (s, partner) = (person(&t).await, person(&t).await);
    let p = seed_gold(&t, &s).await;
    let c = format!("c{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    t.exec(&format!("INSERT INTO couples (couple_id, user_0, user_1) VALUES ('{c}', '{}', '{}')", s.user_id, partner.user_id)).await;
    t.exec(&format!("INSERT INTO joy_settings (couple_id, key, value) VALUES ('{c}', 'monthly_budget', '1600000'), ('{c}', 'COVERS_1', '600000')")).await;
    t.exec(&format!("INSERT INTO joy_other_spending (couple_id, amount, note, spent_on) VALUES ('{c}', 300000, 'Dinner', '2026-12-02')")).await;
    let before = summary(&t, &s).await;
    assert!(!before["pots"]["dates"].is_null(), "{}", before["pots"]);
    assert!(!before["dates_pot"].is_null());
    let body = json!({"txn_id": format!("{p}gift"), "dates": true, "parts": [{"kind": "want_from_savings", "amount_paise": 238_000}]});
    let r = post_as(&t, &s, "/api/money/questions/answer", body, None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(category(&t, &format!("{p}gift")).await, "dates");
    assert_eq!(r.json["pots"]["dates"], before["pots"]["dates"]);
    assert_eq!(r.json["dates_pot"], before["dates_pot"]);
    assert_eq!(r.json["spending"]["dates"], before["spending"]["dates"]);
}

/// Minor 3: every question carries its row's category (read in one query), and money from
/// before has none.
#[tokio::test]
async fn questions_list_reads_categories_in_one_query() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_gold(&t, &s).await;
    t.exec(&format!("UPDATE transactions SET category = 'shopping' WHERE txn_id = '{p}gift'")).await;
    let r = get_as(&t, &s, "/api/money/questions").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let cats: Vec<(String, String)> = r.json.as_array().unwrap().iter().map(|q| (q["txn_id"].as_str().unwrap().to_string(), q["category"].as_str().unwrap().to_string())).collect();
    assert!(cats.contains(&(format!("{p}gift"), "shopping".into())), "{cats:?}");
    assert!(cats.contains(&(format!("{p}gold"), "uncategorized".into())), "{cats:?}");
    for (id, c) in &cats {
        if id.starts_with("before:") {
            assert_eq!(c, "");
        }
    }
}

/// S5-R1: "Just spending" from Kotak through the API: offered for a withdrawal, never for money
/// from before; it lowers Myself and joins the savings move; clearing it puts every figure back.
#[tokio::test]
async fn myself_answer_round_trip() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_gold(&t, &s).await;
    let gift = format!("{p}gift");
    let r = get_as(&t, &s, "/api/money/questions").await;
    for q in r.json.as_array().unwrap() {
        let mine = pots(q).contains(&"myself".to_string());
        assert_eq!(mine, !q["txn_id"].as_str().unwrap().starts_with("before:"), "{q}");
    }
    let before = summary(&t, &s).await;
    let body = json!({"txn_id": gift, "parts": [{"kind": "myself", "amount_paise": 238_000}]});
    let r = post_as(&t, &s, "/api/money/questions/answer", body, Some("myself-1")).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert!(r.json["pots"]["myself"]["left_paise"].as_i64() < before["pots"]["myself"]["left_paise"].as_i64(), "{} -> {}", before["pots"]["myself"], r.json["pots"]["myself"]);
    assert_eq!(r.json["cash"]["myself_back"], 238_000);
    assert_eq!(r.json["cash"]["alloc_remaining"].as_i64().unwrap() - before["cash"]["alloc_remaining"].as_i64().unwrap(), 238_000);
    assert_eq!(saved(&r.json), saved(&before), "no goal is dipped");
    let kinds: Vec<String> = sqlx::query_scalar("SELECT kind FROM reserve_answers WHERE txn_id = ?").bind(&gift).fetch_all(&t.db).await.unwrap();
    assert_eq!(kinds, ["myself"]);
    let r = get_as(&t, &s, "/api/money/questions").await;
    let q = r.json.as_array().unwrap().iter().find(|q| q["txn_id"] == gift).unwrap().clone();
    assert_eq!(q["parts"][0]["kind"], "myself");

    let r = post_as(&t, &s, "/api/money/questions/clear", json!({"txn_id": gift}), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    for k in ["safe_to_spend", "spending", "cash", "accounts", "pots"] {
        assert_eq!(r.json[k], before[k], "{k}");
    }

    // Money from before: refused.
    t.exec(&format!("UPDATE transactions SET occurred_on = '2026-10-01' WHERE txn_id = '{p}gold'")).await;
    let r = get_as(&t, &s, "/api/money/questions").await;
    let q = r.json.as_array().unwrap().iter().find(|q| q["txn_id"].as_str().unwrap().starts_with("before:")).expect("money from before is asked").clone();
    assert!(!pots(&q).contains(&"myself".to_string()), "not offered for money from before: {}", q["picker"]);
    let open = q["amount_paise"].as_i64().unwrap() - q["answered_paise"].as_i64().unwrap();
    let body = json!({"txn_id": q["txn_id"], "parts": [{"kind": "myself", "amount_paise": open}]});
    let r = post_as(&t, &s, "/api/money/questions/answer", body, None).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.text);
    assert_eq!(r.json["field"], "parts");
}

/// PF-I9: each transaction row says where the money left from, so the page gives a Kotak row its
/// question (S5-R1) and an HDFC or card row the bank picker (S5-R7).
#[tokio::test]
async fn transaction_rows_say_their_account_side() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_gold(&t, &s).await;
    let r = get_as(&t, &s, "/api/ingest/transactions?month=2026-12").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let side = |id: String| r.json.as_array().unwrap().iter().find(|x| x["txn_id"] == id).unwrap()["account_side"].clone();
    assert_eq!(side(format!("{p}gift")), "reserve");
    assert_eq!(side(format!("{p}food")), "spending");
}

/// Minor 1 with "Just spending" (review T2-4): a Dates filing is undone by a `myself` answer too.
#[tokio::test]
async fn dates_filing_undone_by_just_spending() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_gold(&t, &s).await;
    let gift = format!("{p}gift");
    t.exec(&format!("UPDATE transactions SET category = 'shopping' WHERE txn_id = '{gift}'")).await;
    let dates = json!({"txn_id": gift, "dates": true, "parts": [{"kind": "want_from_savings", "amount_paise": 238_000}]});
    post_as(&t, &s, "/api/money/questions/answer", dates, None).await;
    assert_eq!(category(&t, &gift).await, "dates");
    let mine = json!({"txn_id": gift, "parts": [{"kind": "myself", "amount_paise": 238_000}]});
    let r = post_as(&t, &s, "/api/money/questions/answer", mine, None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(category(&t, &gift).await, "shopping");
}

/// T4-c1: "Not one in particular" (a need naming no goal and no bill) is accepted and draws like an
/// unnamed need: the same draws as any answer that is not for a named goal, the gap closed.
#[tokio::test]
async fn a_need_with_no_goal_and_no_bill_draws_like_an_unnamed_need() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_gold(&t, &s).await;
    let unnamed = json!({"txn_id": format!("{p}gold"), "parts": [{"kind": "need", "amount_paise": 3_187_000}]});
    let r = post_as(&t, &s, "/api/money/questions/answer", unnamed, None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert!(kotak(&r.json, &p)["gap"].is_null(), "{}", kotak(&r.json, &p));
    let gold = r.json["questions"].as_array().unwrap().iter().find(|q| q["txn_id"] == format!("{p}gold")).unwrap().clone();
    let draws: Vec<(String, i64)> =
        gold["draws"].as_array().unwrap().iter().map(|d| (d["goal_id"].as_str().unwrap().to_string(), d["amount_paise"].as_i64().unwrap())).collect();
    assert_eq!(draws, [(format!("{p}bk"), 634_500), (format!("{p}em"), 49_400)], "need goals by the dip order");
    assert_eq!(r.json, summary(&t, &s).await);
    // It comes back as asked.
    let r = get_as(&t, &s, "/api/money/questions").await;
    let q = r.json.as_array().unwrap().iter().find(|q| q["txn_id"] == format!("{p}gold")).unwrap().clone();
    assert_eq!(q["parts"], json!([{"kind": "need", "amount_paise": 3_187_000, "goal_id": null, "commitment_id": null}]));
}

/// A card EMI is one fixed payment (S6-R1): the choices offer it once, from the payments list, under
/// the EMI's id, whether it was typed on the card or copied there.
#[tokio::test]
async fn a_card_emi_is_offered_once() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_gold(&t, &s).await;
    exec(&t, &s, &p, "INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color, statement_day, due_day, pay_from_account_id)
        VALUES ('{p}main', '{u}', 'Main Card', 'Bank', 1, 2, 23, 13, '{p}kotak')").await;
    let r = post_as(&t, &s, "/api/card/emi/create", json!({"card_id": format!("{p}main"), "label": "AC EMI", "monthly_paise": 381_500, "remaining_principal_paise": 1_144_500, "months_left": 3}), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let emi = r.json["id"].as_str().unwrap().to_string();
    let list = get_as(&t, &s, "/api/money/questions").await.json;
    let bills = options(&list[0], "bill");
    let named: Vec<&(String, String)> = bills.iter().filter(|(_, l)| l == "AC EMI").collect();
    assert_eq!(named.len(), 1, "{bills:?}");
    assert_eq!(named[0].0, format!("bill:{emi}"));
    let mut ids: Vec<&str> = bills.iter().map(|(v, _)| v.as_str()).collect();
    let n = ids.len();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), n, "no bill twice: {bills:?}");
}

/// Money logic lives in Rust: each question says what is still due of it (`due_paise`), the
/// amount less what is answered, so the page never works it out.
#[tokio::test]
async fn each_question_says_what_is_still_due() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_gold(&t, &s).await;
    exec(&t, &s, &p, "UPDATE transactions SET occurred_on = '2026-10-20' WHERE txn_id = '{p}gold'").await;
    let due = |list: &Value, id: &str| list.as_array().unwrap().iter().find(|q| q["txn_id"] == id).map(|q| q["due_paise"].clone()).unwrap();
    let gift = format!("{p}gift");
    let before = format!("before:{p}kotak");
    let r = get_as(&t, &s, "/api/money/questions").await;
    assert_eq!((due(&r.json, &gift), due(&r.json, &before)), (json!(238_000), json!(445_900)), "{}", r.text);
    let r = post_as(&t, &s, "/api/money/questions/answer", invested(&gift, 238_000), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let r = post_as(&t, &s, "/api/money/questions/answer", invested(&before, 445_900), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let r = get_as(&t, &s, "/api/money/questions").await;
    assert_eq!((due(&r.json, &gift), due(&r.json, &before)), (json!(0), json!(0)), "{}", r.text);
}

/// The "what was it?" rules live in Rust (`rules::money::picker`): each question comes with its
/// ready pots (words, how each is finished, what each names and the exact write), the pot to start
/// on, a reopened answer's split rows and the answer in words.
#[tokio::test]
async fn each_question_comes_with_its_ready_picker() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_gold(&t, &s).await;
    let gift = format!("{p}gift");
    let r = get_as(&t, &s, "/api/money/questions").await;
    let q = r.json.as_array().unwrap().iter().find(|q| q["txn_id"] == gift).unwrap().clone();
    let pots: Vec<&str> = q["picker"].as_array().unwrap().iter().map(|x| x["pot"].as_str().unwrap()).collect();
    assert_eq!(pots, ["savings", "myself", "date", "goal", "bill", "saved", "split"], "{q}");
    assert_eq!(q["guess"], "savings");
    let pot = |name: &str| q["picker"].as_array().unwrap().iter().find(|x| x["pot"] == name).unwrap().clone();
    assert_eq!(pot("date")["write"], json!({"route": "answer", "body": {"txn_id": gift, "parts": [{"kind": "want_from_savings", "amount_paise": 238_000, "goal_id": null, "commitment_id": null}], "dates": true}}));
    assert_eq!(pot("savings")["label"], "From savings");
    let bill = pot("bill");
    let bills: Vec<&str> = bill["options"].as_array().unwrap().iter().map(|o| o["label"].as_str().unwrap()).collect();
    assert_eq!(bills, ["Insurance", "Rent", "SIP", "Not one in particular"]);
    assert_eq!(pot("bill")["options"][0]["write"]["body"]["parts"][0]["commitment_id"], format!("{p}ins"));

    // Whatever a pot says it writes is taken as it is.
    let write = pot("savings")["write"]["body"].clone();
    let r = post_as(&t, &s, "/api/money/questions/answer", write, None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let r = get_as(&t, &s, "/api/money/questions").await;
    let q = r.json.as_array().unwrap().iter().find(|q| q["txn_id"] == gift).unwrap().clone();
    assert_eq!(q["said"], json!([{"words": "From savings", "amount_paise": 238_000}]));
    assert_eq!(q["start"], json!([{"pot": "savings", "pick": "", "amount_paise": 238_000}]));
}

/// A bank row (HDFC or card) comes with its ready picker too, and every debit row with the pot to
/// start on; a Kotak row starts on its question's pots.
#[tokio::test]
async fn a_bank_row_comes_with_its_ready_picker() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_gold(&t, &s).await;
    exec(&t, &s, &p, "UPDATE transactions SET note = 'DATE FOOD' WHERE txn_id = '{p}food'").await;
    let r = get_as(&t, &s, "/api/ingest/transactions?month=2026-12").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let row = |id: String| r.json.as_array().unwrap().iter().find(|x| x["txn_id"] == id).unwrap().clone();
    let food = row(format!("{p}food"));
    assert_eq!(food["guess"], "date", "{food}");
    let pots: Vec<&str> = food["picker"].as_array().unwrap().iter().map(|x| x["pot"].as_str().unwrap()).collect();
    assert_eq!(pots, ["myself", "date", "goal", "bill", "saved"], "{food}");
    let pot = |name: &str| food["picker"].as_array().unwrap().iter().find(|x| x["pot"] == name).unwrap().clone();
    assert_eq!((pot("myself")["finish"].as_str(), pot("myself")["write"].clone()), (Some("chips"), json!({"route": "update", "body": {"txn_id": format!("{p}food"), "category": "food"}})));
    assert_eq!(
        pot("goal")["options"],
        json!([{"value": format!("want:{p}shoes"), "label": "Want A", "write": {"route": "envelope", "body": {"goal_id": format!("{p}shoes"), "price_paise": 50_000, "paid_from": {"from": "spending"}}}}])
    );
    let bill = pot("bill");
    let bills: Vec<(&str, &str)> = bill["options"].as_array().unwrap().iter().map(|o| (o["value"].as_str().unwrap(), o["label"].as_str().unwrap())).collect();
    assert_eq!(bills, [("bill:rent", "Rent"), ("bill:sip", "SIP"), ("bill:insurance", "Insurance")]);
    let gift = row(format!("{p}gift"));
    assert_eq!((gift["guess"].as_str(), gift["picker"].is_null()), (Some("savings"), true), "{gift}");
}

/// A split's amounts come as typed in rupees; the server reads them (never the web).
#[tokio::test]
async fn a_split_is_typed_in_rupees() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_gold(&t, &s).await;
    let txn = format!("{p}gold");
    let typed = |a: &str, b: &str| json!({"txn_id": txn, "parts": [{"kind": "invested", "amount": a}, {"kind": "moved_to_spending", "amount": b}]});
    for (body, why) in [(typed("30,000", "1,870.5"), "one paisa over"), (typed("30,000", "abc"), "not an amount"), (typed("30,000", ""), "blank")] {
        let r = post_as(&t, &s, "/api/money/questions/answer", body, None).await;
        assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{why}: {}", r.text);
        assert_eq!(r.json["field"], "parts", "{why}");
        // It says which part (review m3).
        assert!(why == "one paisa over" || r.json["message"].as_str().unwrap().starts_with("Part 2: "), "{why}: {}", r.text);
    }
    let both = json!({"txn_id": txn, "parts": [{"kind": "invested", "amount": "31870", "amount_paise": 3_187_000}]});
    assert_eq!(post_as(&t, &s, "/api/money/questions/answer", both, None).await.status, StatusCode::UNPROCESSABLE_ENTITY);
    let r = post_as(&t, &s, "/api/money/questions/answer", typed("₹30,000", "1,870"), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let list = get_as(&t, &s, "/api/money/questions").await.json;
    let q = list.as_array().unwrap().iter().find(|q| q["txn_id"] == txn).unwrap();
    let amounts: Vec<i64> = q["parts"].as_array().unwrap().iter().map(|x| x["amount_paise"].as_i64().unwrap()).collect();
    assert_eq!(amounts, [3_000_000, 187_000]);
}

/// Review m2: the split's running total is worked out on the server, from the amounts as typed:
/// what is placed, what is left to place (negative: too much), and the first part it can't read.
#[tokio::test]
async fn a_split_is_tallied_on_the_server() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_gold(&t, &s).await;
    let txn = format!("{p}gold");
    let tally = |amounts: Value| {
        let (t, s, txn) = (&t, &s, txn.clone());
        async move {
            let r = post_as(t, s, "/api/money/questions/split/tally", json!({"txn_id": txn, "amounts": amounts}), None).await;
            assert_eq!(r.status, StatusCode::OK, "{}", r.text);
            r.json
        }
    };
    let v = tally(json!(["30,000", "1,000.5"])).await;
    assert_eq!((v["due_paise"].as_i64(), v["placed_paise"].as_i64(), v["left_paise"].as_i64()), (Some(3_187_000), Some(3_100_050), Some(86_950)), "{v}");
    assert!(v["problem"].is_null(), "{v}");
    let v = tally(json!(["30,000", "1,870"])).await;
    assert_eq!(v["left_paise"], 0);
    let v = tally(json!(["₹31,870", "1"])).await;
    assert_eq!(v["left_paise"], -100, "too much");
    // A blank part counts nothing yet; one it can't read is named, and counts nothing.
    let v = tally(json!(["30,000", ""])).await;
    assert_eq!((v["placed_paise"].as_i64(), v["problem"].as_str()), (Some(3_000_000), None), "{v}");
    let v = tally(json!(["30,000", "abc"])).await;
    assert_eq!(v["placed_paise"], 3_000_000);
    assert_eq!(v["problem"], "Part 2: That amount didn't look right.");
    let r = post_as(&t, &s, "/api/money/questions/split/tally", json!({"txn_id": "nope", "amounts": []}), None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn emergency_requires_an_explicit_choice_even_when_other_goals_run_out() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_gold(&t, &s).await;
    exec(
        &t,
        &s,
        &p,
        "UPDATE goals SET name='Emergency',kind='emergency' WHERE goal_id='{p}em'",
    )
    .await;
    let path = "/api/money/questions/answer";
    let r = post_as(&t, &s, path, invested(&format!("{p}gold"), 3_187_000), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(kotak(&r.json, &p)["gap"]["paise"], 49_400);
    let emergency = |v: &Value| saved(v).into_iter().find(|(id, _)| *id == format!("{p}em")).unwrap().1;
    assert_eq!(emergency(&summary(&t, &s).await), 2_000_000);
    let body = json!({"txn_id":format!("{p}gold"),"parts":[{"kind":"need","amount_paise":49_400,"goal_id":format!("{p}em")},
        {"kind":"invested","amount_paise":3_137_600}]});
    let r = post_as(&t, &s, path, body, None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(emergency(&summary(&t, &s).await), 1_950_600);
    assert!(kotak(&r.json, &p)["gap"].is_null());
}
