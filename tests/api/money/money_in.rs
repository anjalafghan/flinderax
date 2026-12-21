//! Money in (S7-T13): a credit in the spending account that nothing explains asks "What was it?"
//! with the plan (`money_in`), and `POST /api/money/money_in/answer` takes Save it or Spend it. The
//! owner's real case: money back from a broker, the holder's own name in the narration (filed
//! `income`, or `transfer` when the payee is read as the holder), with no own-account debit to pair it, still asks; saved, it is one move to the reserve.
//! A typed balance above what joy expected asks for the gap; answering types one credit, and the
//! bank's text for it later is not counted again.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use time::{OffsetDateTime, macros::datetime};

use crate::common::{Res, Session, TestApp, COUNTER, app_at, real_person};

/// 19 Dec 2026, 11:00 in India.
const NOW: OffsetDateTime = datetime!(2026-12-19 05:30:00 UTC);

/// The owner's text, the name changed (the shape is the bank's).
const BROKER_TEXT: &str = "Update! INR 31,797.21 deposited in HDFC Bank A/c XX0750 on 18-DEC-26 for NEFT Cr-UTIB0000052-ZERODHA BROKING LIMITED-DSCNB A/C-ASHA KIRAN RAO-AXNPN35239006893.Avl bal INR 34,100.17. Cheque deposits in A/C are subject to clearing";

async fn get_as(t: &TestApp, s: &Session, path: &str) -> Res {
    t.call(Method::GET, path, &[("authorization", &s.bearer())], None).await
}

async fn post_as(t: &TestApp, s: &Session, path: &str, body: Value, key: &str) -> Res {
    t.call(Method::POST, path, &[("authorization", &s.bearer()), ("idempotency-key", key)], Some(body)).await
}

async fn exec(t: &TestApp, s: &Session, p: &str, sql: &str) {
    t.exec(&sql.replace("{u}", &s.user_id).replace("{p}", p)).await;
}

/// "HDFC savings" (spending, ending 0750) ₹2,302.96 known on 1 Dec, "Kotak savings" (reserve)
/// ₹50,000; pay ₹2,00,000 on the 1st; the holder's name as the bank prints it. The ids' prefix.
async fn seed(t: &TestApp, s: &Session) -> String {
    let p = format!("mi{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    exec(t, s, &p, "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, last_4_digits, balance_as_of, balance_source) VALUES
        ('{p}hdfc', '{u}', 'HDFC savings', 'bank', 230296, 230296, 'spending', '0750', '2026-12-01T00:00:00Z', 'typed'),
        ('{p}kotak', '{u}', 'Kotak savings', 'bank', 5000000, 5000000, 'reserve', '2222', '2026-12-01T00:00:00Z', 'typed')").await;
    exec(t, s, &p, "INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at)
        VALUES ('{p}pay', '{u}', 'Salary', 20000000, 1, '{p}hdfc', '2026-01-01T00:00:00Z')").await;
    exec(t, s, &p, "INSERT INTO user_settings (user_id, holder_names) VALUES ('{u}', 'ASHA KIRAN RAO')").await;
    p
}

async fn summary(t: &TestApp, s: &Session) -> Value {
    let r = get_as(t, s, "/api/dashboard/summary").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json
}

async fn paste(t: &TestApp, s: &Session, text: &str) -> Value {
    let r = post_as(t, s, "/api/ingest/parse", json!({ "text": text }), &format!("paste-{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["status"], "created", "{text}: {}", r.text);
    r.json
}

fn personal(plan: &Value) -> i64 {
    plan["spending"]["personal_allowance_paise"].as_i64().unwrap()
}

#[tokio::test]
async fn money_back_from_a_broker_asks_and_saving_it_is_one_move() {
    let t = app_at(None, NOW).await;
    let s = real_person(&t, "moneyin").await;
    let p = seed(&t, &s).await;
    let before = summary(&t, &s).await;
    let r = paste(&t, &s, BROKER_TEXT).await;
    let txn = r["transaction"]["txn_id"].as_str().unwrap().to_string();
    let category: String = sqlx::query_scalar("SELECT category FROM transactions WHERE txn_id = ?").bind(&txn).fetch_one(&t.db).await.unwrap();
    assert!(matches!(category.as_str(), "income" | "transfer"), "{category}");
    // Filed `transfer` by the holder's own name (as a payee read in full would be): that alone pairs
    // it with nothing, so it still asks.
    t.exec(&format!("UPDATE transactions SET category = 'transfer' WHERE txn_id = '{txn}'")).await;

    let plan = summary(&t, &s).await;
    let asks = plan["money_in"].as_array().unwrap();
    assert_eq!(asks.len(), 1, "{plan:#}");
    assert_eq!(asks[0]["id"], txn.as_str());
    assert_eq!(asks[0]["amount_paise"], 3_179_721);
    assert_eq!(asks[0]["text"], "₹31,797.21 came into HDFC savings on 18 Dec. What was it?");

    // Not one of the questions, or not an answer: refused.
    assert_eq!(post_as(&t, &s, "/api/money/money_in/answer", json!({"id": "nope", "answer": "save"}), "k0").await.status, StatusCode::NOT_FOUND);
    assert_eq!(post_as(&t, &s, "/api/money/money_in/answer", json!({"id": txn, "answer": "keep"}), "k1").await.status, StatusCode::UNPROCESSABLE_ENTITY);

    let r = post_as(&t, &s, "/api/money/money_in/answer", json!({"id": txn, "answer": "save"}), "k2").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let plan = r.json;
    assert!(plan["money_in"].as_array().unwrap().is_empty(), "answered: {plan:#}");
    let action = plan["actions"].as_array().unwrap().iter().find(|a| a["text"].as_str().unwrap().starts_with("Move ₹31,797.21 HDFC savings → Kotak savings")).unwrap_or_else(|| panic!("{:#}", plan["actions"]));
    assert_eq!(action["ledger"]["kind"], "allocation");
    assert_eq!(action["ledger"]["amount_paise"], 3_179_721);
    let held = plan["in_hand"]["held"].as_array().unwrap();
    assert!(held.iter().any(|h| h["kind"] == "money_in" && h["paise"] == 3_179_721), "{held:#?}");
    assert_eq!(personal(&plan), personal(&before), "saved money is never yours to spend");
    // The same request again is the same answer (Idempotency-Key).
    assert_eq!(post_as(&t, &s, "/api/money/money_in/answer", json!({"id": txn, "answer": "save"}), "k2").await.status, StatusCode::OK);

    // "I moved" it: the tap is an allocation move; nothing is left to move for it.
    let l = &action["ledger"];
    let body = json!({"kind": "allocation", "key": l["key"], "amount_paise": 3_179_721, "mode": "moved", "from_account_id": format!("{p}hdfc"), "to_account_id": format!("{p}kotak")});
    let r = post_as(&t, &s, "/api/moves/record", body, "k3").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let plan = summary(&t, &s).await;
    assert!(!plan["actions"].as_array().unwrap().iter().any(|a| a["text"].as_str().unwrap().contains("money that came in")), "{:#}", plan["actions"]);
    assert!(!plan["in_hand"]["held"].as_array().unwrap().iter().any(|h| h["kind"] == "money_in"));
}

#[tokio::test]
async fn a_typed_gap_asks_once_and_the_bank_text_later_is_not_counted_again() {
    let t = app_at(None, NOW).await;
    let s = real_person(&t, "moneyin").await;
    let p = seed(&t, &s).await;
    let before = summary(&t, &s).await;
    // Typed ₹31,797.21 more than joy expected.
    let r = post_as(&t, &s, "/api/account/update_balance", json!({"account_id": format!("{p}hdfc"), "balance_paise": 230_296 + 3_179_721}), "t1").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let plan = summary(&t, &s).await;
    let asks = plan["money_in"].as_array().unwrap();
    assert_eq!(asks.len(), 1, "{plan:#}");
    let id = format!("gap:{p}hdfc");
    assert_eq!(asks[0]["id"], id.as_str());
    assert_eq!(asks[0]["text"], "₹31,797.21 came into HDFC savings on 19 Dec. What was it?");

    let r = post_as(&t, &s, "/api/money/money_in/answer", json!({"id": id, "answer": "spend"}), "t2").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert!(r.json["money_in"].as_array().unwrap().is_empty());
    assert_eq!(personal(&r.json), personal(&before) + 3_179_721, "yours to spend this pay period");
    let rows: Vec<(String, String, i64, String)> = sqlx::query_as("SELECT source, category, amount_paise, occurred_on FROM transactions WHERE account_id = ?").bind(format!("{p}hdfc")).fetch_all(&t.db).await.unwrap();
    assert_eq!(rows, [("manual".to_string(), "money_in_spend".to_string(), 3_179_721, "2026-12-19".to_string())]);
    let balance: i64 = sqlx::query_scalar("SELECT balance_paise FROM accounts WHERE account_id = ?").bind(format!("{p}hdfc")).fetch_one(&t.db).await.unwrap();
    assert_eq!(balance, 230_296 + 3_179_721, "the typed row moves no balance: the typed figure already holds it");
    assert_eq!(post_as(&t, &s, "/api/money/money_in/answer", json!({"id": id, "answer": "spend"}), "t3").await.status, StatusCode::NOT_FOUND, "asked once");

    // The bank's text for the same money comes a day later, with no "Avl Bal": not asked, not
    // counted again, and it moves no balance (the typed figure holds it, review M4).
    let later = app_at(Some(t.db.clone()), datetime!(2026-12-20 05:30:00 UTC)).await;
    paste(&later, &s, &BROKER_TEXT.replace("18-DEC-26", "20-DEC-26").replace(".Avl bal INR 34,100.17", "")).await;
    let balance: i64 = sqlx::query_scalar("SELECT balance_paise FROM accounts WHERE account_id = ?").bind(format!("{p}hdfc")).fetch_one(&t.db).await.unwrap();
    assert_eq!(balance, 230_296 + 3_179_721, "the text moves no balance a second time");
    let plan = summary(&later, &s).await;
    assert!(plan["money_in"].as_array().unwrap().is_empty(), "{:#}", plan["money_in"]);
    assert_eq!(personal(&plan), personal(&before) + 3_179_721, "counted once");
}

/// Bug 1 (19 Dec, S7-T26), the live shape: two moves to Kotak on 2 Dec, the second beyond the goals'
/// shares (plain savings, no goal rows); a Kotak withdrawal on 10 Dec answered, drawing Emergency;
/// on 19 Dec ₹31,797.21 more than expected is typed into HDFC and saved. The 10 Dec answer keeps
/// what was free before it and its draws, the 2 Dec moves keep their rows, and once the money in
/// is moved it goes to the goals by priority.
#[tokio::test]
async fn saved_money_in_never_reshares_an_earlier_move_or_redraws_an_earlier_withdrawal() {
    use super::wants::{goal, invested_at_ten, ok as ok_w, seed as seed_w, summary as sum_w, NOW as TEN};
    let early = app_at(None, datetime!(2026-12-02 04:30:00 UTC)).await;
    let s = real_person(&early, "moneyin").await;
    let p = seed_w(&early, &s).await;
    // Emergency with room for more than this month's share, as the owner's is.
    early.exec(&format!("UPDATE goals SET target_paise = 50000000 WHERE goal_id = '{p}em'")).await;
    // Known on 1 Dec, so the moves after it move the balances; Kotak holds just what its goals do.
    early.exec(&format!("UPDATE accounts SET balance_as_of = '2026-12-01T00:00:00Z' WHERE account_id LIKE '{p}%'")).await;
    early.exec(&format!("UPDATE accounts SET balance_paise = 2400000, base_paise = 2400000 WHERE account_id = '{p}kotak'")).await;
    early.exec(&format!("UPDATE accounts SET balance_paise = 15000000, base_paise = 15000000 WHERE account_id = '{p}hdfc'")).await;
    let plan = sum_w(&early, &s).await;
    let key = plan["period"]["start"].as_str().unwrap().to_string();
    let alloc = plan["budget"]["allocation_paise"].as_i64().unwrap();
    let tap = |amount: i64| json!({"kind": "allocation", "key": key, "amount_paise": amount, "mode": "moved", "from_account_id": format!("{p}hdfc"), "to_account_id": format!("{p}kotak")});
    ok_w(&early, &s, "/api/moves/record", tap(alloc)).await;
    ok_w(&early, &s, "/api/moves/record", tap(2_700_000)).await;
    sum_w(&early, &s).await;
    let rows = |t: &TestApp| {
        let t = t.db.clone();
        let p = p.clone();
        async move {
            sqlx::query_as::<_, (String, String, i64, String)>("SELECT goal_id, move_ref, amount_paise, on_day FROM goal_contributions WHERE goal_id LIKE ? AND period_key IS NOT NULL ORDER BY goal_id, move_ref")
                .bind(format!("{p}%"))
                .fetch_all(&t)
                .await
                .unwrap()
        }
    };
    let moved_rows = rows(&early).await;
    let refs: std::collections::BTreeSet<&str> = moved_rows.iter().map(|r| r.1.as_str()).collect();
    assert_eq!(refs.len(), 1, "the second move went beyond the goals' shares: {moved_rows:?}");

    let ten = app_at(Some(early.db.clone()), TEN).await;
    invested_at_ten(&ten, &s, &p).await;

    let now = app_at(Some(early.db.clone()), NOW).await;
    let question = |plan: &Value| {
        let q = plan["questions"].as_array().unwrap().iter().find(|q| q["amount_paise"] == 3_000_000).unwrap_or_else(|| panic!("{:#}", plan["questions"])).clone();
        (q["free_before_paise"].clone(), q["draws"].clone())
    };
    let before = summary(&now, &s).await;
    let em = format!("{p}em");
    let drawn = goal(&before, &em)["drawn_paise"].as_i64().unwrap();
    assert!(drawn > 0, "{}", goal(&before, &em));
    let short = |plan: &Value| plan["pots"]["savings"]["short_paise"].as_i64().unwrap();
    assert_eq!(short(&before), drawn, "{:#}", before["pots"]["savings"]);

    let hdfc: i64 = sqlx::query_scalar("SELECT balance_paise FROM accounts WHERE account_id = ?").bind(format!("{p}hdfc")).fetch_one(&now.db).await.unwrap();
    let r = post_as(&now, &s, "/api/account/update_balance", json!({"account_id": format!("{p}hdfc"), "balance_paise": hdfc + 3_179_721}), "b1").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let r = post_as(&now, &s, "/api/money/money_in/answer", json!({"id": format!("gap:{p}hdfc"), "answer": "save"}), "b2").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let after = summary(&now, &s).await;
    assert_eq!(question(&after), question(&before), "the 10 Dec answer is as it was before the money came");
    assert_eq!(rows(&now).await, moved_rows, "the 2 Dec moves keep their rows");
    assert_eq!(goal(&after, &em)["drawn_paise"].as_i64(), Some(drawn));

    assert_eq!(short(&after), drawn, "the money in never makes the dip look bigger");

    // Moved: it goes to the goals by priority (Emergency first, which the dip was in), all of it; the
    // dip keeps its refill months (S7-T27).
    let saved = |plan: &Value| goal(plan, &em)["saved_paise"].as_i64().unwrap();
    let r = post_as(&now, &s, "/api/moves/record", tap(3_179_721), "b3").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let moved = summary(&now, &s).await;
    assert_eq!(question(&moved), question(&before), "and after the move");
    assert_eq!(saved(&moved), saved(&before) + 3_179_721, "{}", goal(&moved, &em));
    assert_eq!(short(&moved), drawn, "{:#}", moved["pots"]["savings"]);
    assert!(!moved["actions"].as_array().unwrap().iter().any(|a| a["text"].as_str().unwrap().contains("money that came in")), "{:#}", moved["actions"]);
}
