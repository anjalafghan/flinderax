//! The same thing entered twice (ruling 2026-12-22-duplicates): a save that looks like something
//! already here is a 422 naming it, "add anyway" saves it and is remembered, what is already here
//! twice is listed, and an extra bank row can be taken out.

use axum::http::{Method, StatusCode};
use serde_json::{json, Value};
use time::macros::datetime;

use crate::common::{app_with, real_person, Res, Session, TestApp};

const PAY: &str = "/api/plan/commitment/create";
const LIST: &str = "/api/money/duplicates";
const ANSWER: &str = "/api/money/duplicates/answer";

async fn app() -> TestApp {
    // 5 Oct 2026, 10:00 in India.
    app_with(|s| s.at(datetime!(2026-10-05 04:30:00 UTC)), |_| axum::Router::new()).await
}

async fn send(t: &TestApp, s: &Session, path: &str, body: Value, anyway: bool) -> Res {
    let bearer = s.bearer();
    let mut headers = vec![("authorization", bearer.as_str())];
    if anyway {
        headers.push(("x-add-anyway", "1"));
    }
    t.call(Method::POST, path, &headers, Some(body)).await
}

async fn ok(t: &TestApp, s: &Session, path: &str, body: Value) -> Value {
    let r = send(t, s, path, body, false).await;
    assert_eq!(r.status, StatusCode::OK, "{path}: {}", r.text);
    r.json
}

/// The refusal's message; it must be a 422 `duplicate` about `field`.
async fn twice(t: &TestApp, s: &Session, path: &str, body: Value, field: &str) -> String {
    let r = send(t, s, path, body, false).await;
    assert_eq!((r.status, r.json["code"].as_str(), r.json["field"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("duplicate"), Some(field)), "{path}: {}", r.text);
    r.json["message"].as_str().unwrap().to_string()
}

async fn list(t: &TestApp, s: &Session) -> Vec<Value> {
    let r = t.call(Method::GET, LIST, &[("authorization", &s.bearer())], None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json.as_array().unwrap().clone()
}

fn pay(label: &str, rupees: &str) -> Value {
    json!({ "label": label, "amount": rupees, "day_of_month": 13, "category": "bills" })
}

async fn card(t: &TestApp, s: &Session) -> String {
    let body = json!({"card_name": "Main Card", "card_bank": "Bank", "card_primary_color": [1, 2, 3], "card_secondary_color": [4, 5, 6], "last_4_digits": "7420"});
    ok(t, s, "/api/card/create", body).await["card_id"].as_str().unwrap().to_string()
}

fn emi(card: &str, label: &str) -> Value {
    json!({ "card_id": card, "label": label, "monthly": "3,815", "remaining_principal": "11,000", "months_left": 3 })
}

async fn count(t: &TestApp, s: &Session, table: &str) -> i64 {
    t.scalar(&format!("SELECT COUNT(*) FROM {table} WHERE user_id = '{}'", s.user_id)).await
}

#[tokio::test]
async fn an_emi_on_a_card_cannot_be_added_again_as_a_fixed_payment() {
    let t = app().await;
    let s = real_person(&t, "dup").await;
    let c = card(&t, &s).await;
    ok(&t, &s, "/api/card/emi/create", emi(&c, "AC")).await;
    assert_eq!(list(&t, &s).await.len(), 0, "the card's EMI and its place in the payments are one record");
    let said = twice(&t, &s, PAY, pay("AC EMI", "3,815"), "label").await;
    assert_eq!(said, "This looks like the EMI “AC” on Main Card, ₹3,815 a month, which is already here. Adding both would count it twice.");
    twice(&t, &s, PAY, pay("Air conditioner", "3815"), "label").await;
    assert_eq!(count(&t, &s, "commitments").await, 1, "nothing was saved");
    // Really two: saved, and never asked about again.
    assert_eq!(send(&t, &s, PAY, pay("AC EMI", "3,815"), true).await.status, StatusCode::OK);
    assert_eq!(count(&t, &s, "commitments").await, 2);
    assert_eq!(list(&t, &s).await.len(), 0);
}

#[tokio::test]
async fn nor_the_other_way_round() {
    let t = app().await;
    let s = real_person(&t, "dup").await;
    let c = card(&t, &s).await;
    ok(&t, &s, PAY, pay("AC EMI", "3,815")).await;
    let said = twice(&t, &s, "/api/card/emi/create", emi(&c, "AC"), "label").await;
    assert!(said.contains("the fixed payment “AC EMI”, ₹3,815"), "{said}");
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM card_emis WHERE card_id = '{c}'")).await, 0);
    assert_eq!(send(&t, &s, "/api/card/emi/create", emi(&c, "AC"), true).await.status, StatusCode::OK);
    assert_eq!(list(&t, &s).await.len(), 0, "both are real");
}

#[tokio::test]
async fn an_edit_is_refused_only_when_it_makes_a_twin() {
    let t = app().await;
    let s = real_person(&t, "dup").await;
    ok(&t, &s, PAY, pay("Rent", "20,000")).await;
    let gym = ok(&t, &s, PAY, pay("Gym", "7,000")).await["id"].clone();
    let with = |label: &str, rupees: &str| {
        let mut b = pay(label, rupees);
        b["commitment_id"] = gym.clone();
        b
    };
    ok(&t, &s, "/api/plan/commitment/update", with("Gym", "7,500")).await;
    twice(&t, &s, "/api/plan/commitment/update", with("rent", "7,500"), "label").await;
    // Switched off, it counts nothing: any name will do.
    let mut off = with("rent", "7,500");
    off["active"] = json!(false);
    ok(&t, &s, "/api/plan/commitment/update", off).await;
    assert_eq!(list(&t, &s).await.len(), 0);
    // Switched back on, it counts again.
    let mut on = with("rent", "7,500");
    on["active"] = json!(true);
    twice(&t, &s, "/api/plan/commitment/update", on, "label").await;
}

#[tokio::test]
async fn goals_accounts_cards_and_income_are_checked_too() {
    let t = app().await;
    let s = real_person(&t, "dup").await;
    let c = card(&t, &s).await;
    ok(&t, &s, PAY, pay("claude subscription", "2,000")).await;
    let goal = |name: &str| json!({ "name": name, "target": "2,000", "target_date": "2027-03-30", "bucket": "wants" });
    twice(&t, &s, "/api/goals/create", goal("Claude"), "name").await;
    let perfume = ok(&t, &s, "/api/goals/create", goal("Perfume")).await["goal_id"].clone();
    twice(&t, &s, "/api/goals/create", goal("perfume"), "name").await;
    let mut same = goal("Perfume");
    same["goal_id"] = perfume;
    ok(&t, &s, "/api/goals/update", same).await;
    let account = |name: &str, d: &str| json!({ "name": name, "kind": "bank", "last_4_digits": d });
    ok(&t, &s, "/api/account/create", account("HDFC savings", "0750")).await;
    twice(&t, &s, "/api/account/create", account("Salary account", "0750"), "name").await;
    let again = json!({"card_id": null, "card_name": "Visa", "card_bank": "Bank", "card_primary_color": [1, 2, 3], "card_secondary_color": [4, 5, 6], "last_4_digits": "7420"});
    twice(&t, &s, "/api/card/create", again, "card_name").await;
    let income = |label: &str| json!({ "label": label, "amount": "1,00,000", "day_of_month": 30 });
    ok(&t, &s, "/api/plan/income/create", income("Salary")).await;
    twice(&t, &s, "/api/plan/income/create", income("Office"), "label").await;
    let waiting = json!({ "card_id": c, "label": "Hotel", "amount": "4,000" });
    ok(&t, &s, "/api/card/pending/create", waiting.clone()).await;
    twice(&t, &s, "/api/card/pending/create", waiting, "label").await;
}

/// A bank row straight into the ledger, as an old import left it.
async fn bank_row(t: &TestApp, s: &Session, id: &str, place: (&str, &str), day: &str, key: &str, rrn: Option<&str>) {
    let (column, on) = place;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, {column}, source, raw_text, dedupe_key, rrn, on_statement)
         VALUES (?, ?, ?, 'debit', 56000, 'NADEEM EXAMPLE', 'food', ?, 'paste', '', ?, ?, 1)"
    )))
    .bind(id)
    .bind(&s.user_id)
    .bind(day)
    .bind(on)
    .bind(format!("stmt:{day}:debit:56000:{key}:1"))
    .bind(rrn)
    .execute(&t.db)
    .await
    .unwrap();
}

#[tokio::test]
async fn a_statement_line_under_two_days_is_listed_and_the_extra_one_goes() {
    let t = app().await;
    let (s, other) = (real_person(&t, "dup").await, real_person(&t, "dup").await);
    let a = ok(&t, &s, "/api/account/create", json!({ "name": "Kotak", "kind": "bank", "balance": "5,000" })).await["account_id"].as_str().unwrap().to_string();
    let on = ("account_id", a.as_str());
    bank_row(&t, &s, "dup-u1", on, "2026-09-01", "upi nadeem 637820165270", Some("637820165270")).await;
    bank_row(&t, &s, "dup-u2", on, "2026-09-02", "upi nadeem 637820165270", Some("637820165270")).await;
    // The same words and amount two days running, with nothing that names one payment: two payments.
    bank_row(&t, &s, "dup-t1", on, "2026-09-10", "ach autopay mf utilities", None).await;
    bank_row(&t, &s, "dup-t2", on, "2026-09-11", "ach autopay mf utilities", None).await;
    let found = list(&t, &s).await;
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!((found[0]["key"].as_str(), found[0]["text"].as_str()), (Some("dup-u1|dup-u2"), Some("₹560 looks recorded twice")));
    let today = t.call(Method::GET, "/api/today", &[("authorization", &s.bearer())], None).await;
    assert!(today.json["alerts"].as_array().unwrap().iter().any(|a| a["kind"] == "duplicates" && a["text"] == "1 thing looks entered twice"), "{}", today.text);

    bank_row(&t, &s, "dup-y1", on, "2025-12-31", "upi new year 637820165271", Some("637820165271")).await;
    bank_row(&t, &s, "dup-y2", on, "2026-01-01", "upi new year 637820165271", Some("637820165271")).await;
    let old = list(&t, &s).await.pop().unwrap();
    assert_eq!((old["sides"][0]["detail"].as_str(), old["sides"][1]["detail"].as_str()), (Some("₹560 on 31 Dec 2025, Kotak, from the bank"), Some("₹560 on 1 Jan, Kotak, from the bank")));

    let remove = json!({ "key": "dup-u1|dup-u2", "choice": "remove" });
    assert_eq!(send(&t, &other, ANSWER, remove.clone(), false).await.status, StatusCode::NOT_FOUND, "never another person's");
    // The one a date holds stays; the other goes, and the balance is the bank's own.
    t.exec("INSERT INTO couples (couple_id) VALUES ('dup-couple')").await;
    t.exec("INSERT INTO joy_activities (id, couple_id, title, setting, duration) VALUES (990001, 'dup-couple', 'Walk', 'outdoor', 'short')").await;
    t.exec("INSERT INTO joy_history (id, couple_id, activity_id, outcome) VALUES (990001, 'dup-couple', 990001, 'did_it')").await;
    t.exec("INSERT INTO joy_history_txns (history_id, txn_id) VALUES (990001, 'dup-u2')").await;
    ok(&t, &s, ANSWER, remove.clone()).await;
    assert_eq!(t.scalar("SELECT COUNT(*) FROM transactions WHERE txn_id = 'dup-u1'").await, 0);
    assert_eq!(t.scalar("SELECT COUNT(*) FROM transactions WHERE txn_id = 'dup-u2'").await, 1);
    assert_eq!(t.scalar(&format!("SELECT balance_paise FROM accounts WHERE account_id = '{a}'")).await, 500_000);
    assert_eq!(send(&t, &s, ANSWER, remove, false).await.status, StatusCode::NOT_FOUND, "gone from the list");
}

#[tokio::test]
async fn both_real_takes_a_pair_off_the_list() {
    let t = app().await;
    let s = real_person(&t, "dup").await;
    ok(&t, &s, PAY, pay("Rent", "20,000")).await;
    // As a bank text's own booking could leave it: written past the check.
    t.exec(&format!("INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, created_at) VALUES ('dup-r2', '{}', 'RENT', 500000, 1, '2026-01-01T00:00:00Z')", s.user_id)).await;
    let found = list(&t, &s).await;
    assert_eq!((found.len(), found[0]["remove"].is_null()), (1, true), "{found:?}");
    let left = ok(&t, &s, ANSWER, json!({ "key": found[0]["key"], "choice": "both_real" })).await;
    assert_eq!(left, json!([]));
}

#[tokio::test]
async fn a_statement_again_under_the_day_beside_adds_nothing() {
    let t = app().await;
    let s = real_person(&t, "dup").await;
    let a = ok(&t, &s, "/api/account/create", json!({ "name": "Kotak", "kind": "bank" })).await["account_id"].clone();
    let import = async |lines: &[(&str, &str, &str)]| {
        let mut csv = String::from("Date,Description,Debit,Credit\n");
        for (day, words, credit) in lines {
            csv.push_str(&format!("{day},{words},,{credit}\n"));
        }
        ok(&t, &s, "/api/ingest/statement", json!({ "csv": csv, "account_id": a })).await
    };
    let interest = "INT.PD:3745695470:01-07-2026 TO 30-09-2026";
    assert_eq!(import(&[("30/09/2026", interest, "290.00")]).await["added"], 1);
    let again = import(&[("01/10/2026", interest, "290.00")]).await;
    assert_eq!((again["added"].clone(), again["duplicates"].clone()), (json!(0), json!(1)), "{again}");
    // Words that name no one payment are added: a refund can come two days running.
    assert_eq!(import(&[("30/09/2026", "CASHBACK", "50.00")]).await["added"], 1);
    assert_eq!(import(&[("01/10/2026", "CASHBACK", "50.00")]).await["added"], 1);
    // One file that lists both days means two.
    let both = import(&[("02/10/2026", "REF 01-01-2026 GIFT", "70.00"), ("01/10/2026", "REF 01-01-2026 GIFT", "70.00")]).await;
    assert_eq!(both["added"], 2, "{both}");
    assert_eq!(import(&[("02/10/2026", "REF 01-01-2026 GIFT", "70.00"), ("01/10/2026", "REF 01-01-2026 GIFT", "70.00")]).await["added"], 0);
}

#[tokio::test]
async fn a_card_payment_the_bank_already_sent_is_not_typed_again() {
    let t = app().await;
    let s = real_person(&t, "dup").await;
    let c = card(&t, &s).await;
    bank_row(&t, &s, "dup-c1", ("card_id", &c), "2026-10-02", "nadeem", None).await;
    let typed = |who: &str| json!({ "occurred_on": "2026-10-03", "direction": "debit", "amount": "560", "merchant": who, "category": "food", "card_id": c });
    let said = twice(&t, &s, "/api/ingest/transactions/create", typed("Nadeem"), "amount").await;
    assert_eq!(said, "₹560 (NADEEM EXAMPLE) on 2 Oct is already here, from the bank. Adding it again would count it twice.");
    ok(&t, &s, "/api/ingest/transactions/create", typed("Metro")).await;
    assert_eq!(list(&t, &s).await.len(), 0);
}
