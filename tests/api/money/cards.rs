//! Cards, EMIs, pending charges, the bills calendar and the reminders link through the API (the old
//! paths and bodies, `/api/card/*`, `/api/bills`, `/api/reminders/*`): a card is its owner's alone;
//! a statement closed since the last snapshot makes the old unbilled the bill due; an EMI ages with
//! the calendar; moving card money shifts the earmark from "to move" to the reserve; an imported feed
//! link still answers.

use axum::http::{Method, StatusCode};
use serde_json::{json, Value};
use time::macros::datetime;

use crate::common::{app_with, Res, Session, TestApp, COUNTER, real_person};

async fn app() -> TestApp {
    // 5 Oct 2026, 10:00 in India.
    app_with(|s| s.at(datetime!(2026-10-05 04:30:00 UTC)), |_| axum::Router::new()).await
}

async fn person(t: &TestApp) -> Session {
    real_person(t, "card").await
}

async fn get_as(t: &TestApp, s: &Session, path: &str) -> Res {
    t.call(Method::GET, path, &[("authorization", &s.bearer())], None).await
}

async fn post_as(t: &TestApp, s: &Session, path: &str, body: Value) -> Res {
    t.call(Method::POST, path, &[("authorization", &s.bearer())], Some(body)).await
}

async fn ok(t: &TestApp, s: &Session, path: &str, body: Value) -> Value {
    let r = post_as(t, s, path, body).await;
    assert_eq!(r.status, StatusCode::OK, "{path}: {}", r.text);
    r.json
}

async fn account(t: &TestApp, s: &Session, name: &str, role: &str, balance: i64) -> String {
    let id = format!("a{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    t.exec(&format!(
        "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, balance_as_of, balance_source)
         VALUES ('{id}', '{}', '{name}', 'bank', {balance}, {balance}, '{role}', '2026-10-01T04:00:00Z', 'typed')",
        s.user_id
    ))
    .await;
    id
}

/// A card; `cycle` is (statement day, due day).
async fn card(t: &TestApp, s: &Session, cycle: Option<(i64, i64)>, pay_from: Option<&str>) -> String {
    let mut body = json!({"card_name": "Everyday", "card_bank": "Bank", "card_primary_color": [1, 2, 3], "card_secondary_color": [4, 5, 6], "last_4_digits": "7420"});
    if let Some((sd, dd)) = cycle {
        body["statement_day"] = json!(sd);
        body["due_day"] = json!(dd);
    }
    if let Some(a) = pay_from {
        body["pay_from_account_id"] = json!(a);
    }
    // A test may hold two cards of one name: both are real.
    let r = t.call(Method::POST, "/api/card/create", &[("authorization", &s.bearer()), ("x-add-anyway", "1")], Some(body)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json["card_id"].as_str().unwrap().to_string()
}

async fn snapshot(t: &TestApp, s: &Session, card_id: &str, body: Value) -> Value {
    let mut b = body;
    b["card_id"] = json!(card_id);
    ok(t, s, "/api/card/snapshot", b).await
}

async fn breakdown(t: &TestApp, s: &Session, card_id: &str) -> Value {
    ok(t, s, "/api/card/breakdown", json!({"card_id": card_id})).await
}

async fn summary(t: &TestApp, s: &Session) -> Value {
    let r = get_as(t, s, "/api/dashboard/summary").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json
}

/// An earmark of an account in the summary, by kind.
fn mark(summary: &Value, account_id: &str, kind: &str) -> i64 {
    let a = summary["accounts"].as_array().unwrap().iter().find(|a| a["account_id"] == account_id).unwrap();
    a["earmarks"].as_array().unwrap().iter().filter(|m| m["kind"] == kind).map(|m| m["paise"].as_i64().unwrap()).sum()
}

fn balance(summary: &Value, account_id: &str) -> i64 {
    summary["accounts"].as_array().unwrap().iter().find(|a| a["account_id"] == account_id).unwrap()["balance_paise"].as_i64().unwrap()
}

// ---------- ported from the old app ----------

#[tokio::test]
async fn a_card_is_its_owners_alone() {
    let t = app().await;
    let (me, other) = (person(&t).await, person(&t).await);
    let id = card(&t, &me, None, None).await;
    snapshot(&t, &me, &id, json!({"total_due_paise": 50_000, "outstanding_paise": 50_000})).await;
    let emi = ok(&t, &me, "/api/card/emi/create", json!({"card_id": id, "label": "Phone", "monthly_paise": 1_000, "remaining_principal_paise": 6_000, "months_left": 6})).await["id"]
        .as_str()
        .unwrap()
        .to_string();
    let charge = ok(&t, &me, "/api/card/pending/create", json!({"card_id": id, "label": "Hotel hold", "amount_paise": 5_000})).await["id"].as_str().unwrap().to_string();

    for (path, body) in [
        ("/api/card/get_card", json!({"card_id": id})),
        ("/api/card/history", json!({"card_id": id})),
        ("/api/card/reset", json!({"card_id": id})),
        ("/api/card/delete", json!({"card_id": id})),
        ("/api/card/delete_transaction", json!({"card_id": id, "transaction_id": "x"})),
        ("/api/card/snapshot", json!({"card_id": id, "total_due_paise": 1, "outstanding_paise": 1})),
        ("/api/card/breakdown", json!({"card_id": id})),
        ("/api/card/update", json!({"card_id": id, "card_name": "Mine now", "card_bank": "B", "card_primary_color": [0, 0, 0], "card_secondary_color": [0, 0, 0]})),
        ("/api/card/emi/create", json!({"card_id": id, "label": "X", "monthly_paise": 1, "remaining_principal_paise": 1, "months_left": 1})),
        ("/api/card/emi/update", json!({"emi_id": emi, "label": "X", "monthly_paise": 1, "remaining_principal_paise": 1, "months_left": 1})),
        ("/api/card/emi/delete", json!({"emi_id": emi})),
        ("/api/card/pending/create", json!({"card_id": id, "label": "X", "amount_paise": 1})),
        ("/api/card/pending/clear", json!({"charge_id": charge})),
    ] {
        assert_eq!(post_as(&t, &other, path, body).await.status, StatusCode::NOT_FOUND, "{path}");
    }
    let mine = get_as(&t, &me, "/api/card/get_all_cards").await.json;
    let theirs = get_as(&t, &other, "/api/card/get_all_cards").await.json;
    assert!(mine.to_string().contains(&id));
    assert_eq!(theirs["cards"].as_array().unwrap().len(), 0);
    assert_eq!(mine["cards"][0]["last_total_due_paise"], 50_000, "nothing the other person sent changed it");
    let b = breakdown(&t, &me, &id).await;
    assert_eq!((b["emis"].as_array().unwrap().len(), b["pending_charges"].as_array().unwrap().len()), (1, 1), "{b}");
    assert_eq!(b["card_name"], "Everyday");

    // A pay-from account that isn't theirs is refused (400, as the old app did).
    let theirs_acct = account(&t, &other, "Theirs", "reserve", 0).await;
    let r = post_as(&t, &me, "/api/card/create", json!({"card_name": "X", "card_bank": "B", "card_primary_color": [0, 0, 0], "card_secondary_color": [0, 0, 0], "pay_from_account_id": theirs_acct})).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.text);
}

#[tokio::test]
async fn card_list_colours_and_get_card() {
    let t = app().await;
    let me = person(&t).await;
    let r = ok(&t, &me, "/api/card/create", json!({"card_name": "Millennia", "card_bank": "HDFC", "card_primary_color": [0, 0, 0], "card_secondary_color": [255, 255, 255], "statement_day": 20, "due_day": 8})).await;
    let id = r["card_id"].as_str().unwrap().to_string();
    assert_eq!(r["status"], true);
    let list = get_as(&t, &me, "/api/card/get_all_cards").await.json;
    let cards = list["cards"].as_array().unwrap();
    assert_eq!(cards.len(), 1);
    assert_eq!((cards[0]["card_name"].as_str(), cards[0]["card_primary_color"].as_i64(), cards[0]["card_secondary_color"].as_i64()), (Some("Millennia"), Some(0), Some(0xFF_FFFF)));
    let c = ok(&t, &me, "/api/card/get_card", json!({"card_id": id})).await;
    assert_eq!((c["statement_day"].as_i64(), c["due_day"].as_i64(), c["last_total_due_paise"].as_i64()), (Some(20), Some(8), Some(0)), "{c}");
    assert_eq!(c["card_secondary_color"], json!([255, 255, 255]));

    // Update keeps the cycle when it is left out, as the old COALESCE did.
    ok(&t, &me, "/api/card/update", json!({"card_id": id, "card_name": "Regalia", "card_bank": "HDFC", "card_primary_color": [1, 1, 1], "card_secondary_color": [2, 2, 2]})).await;
    let c = ok(&t, &me, "/api/card/get_card", json!({"card_id": id})).await;
    assert_eq!((c["card_name"].as_str(), c["statement_day"].as_i64()), (Some("Regalia"), Some(20)));

    for bad in [json!({"statement_day": 0}), json!({"due_day": 32}), json!({"card_name": "  "}), json!({"credit_limit_paise": -1})] {
        let mut body = json!({"card_name": "X", "card_bank": "B", "card_primary_color": [0, 0, 0], "card_secondary_color": [0, 0, 0]});
        for (k, v) in bad.as_object().unwrap() {
            body[k] = v.clone();
        }
        assert_eq!(post_as(&t, &me, "/api/card/create", body).await.status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
    }
}

#[tokio::test]
async fn card_totals_are_exact_to_the_paisa() {
    let t = app().await;
    let me = person(&t).await;
    let id = card(&t, &me, None, None).await;
    // ₹1,23,45,678.91 is more than an f32 can hold to the paisa.
    snapshot(&t, &me, &id, json!({"total_due_paise": 0, "outstanding_paise": 1_234_567_891_i64, "unbilled_spent_paise": 0, "unbilled_credit_paise": 0})).await;
    let b = snapshot(&t, &me, &id, json!({"total_due_paise": 0, "outstanding_paise": 1_234_567_890_i64, "unbilled_spent_paise": 0, "unbilled_credit_paise": 0})).await;
    assert!(b["transaction_id"].is_string() && b["snapshot_id"].is_string(), "{b}");

    let cards = get_as(&t, &me, "/api/card/get_all_cards").await.json;
    assert_eq!(cards["cards"][0]["last_total_due_paise"], 1_234_567_890_i64);
    assert_eq!(cards["cards"][0]["last_delta_paise"], -1);
    let h = ok(&t, &me, "/api/card/history", json!({"card_id": id})).await;
    assert_eq!(h["histories"][1]["total_due_input_paise"], 1_234_567_891_i64, "{h}");
    for outstanding in [-1, 100_000_000_000_001_i64] {
        let r = post_as(&t, &me, "/api/card/snapshot", json!({"card_id": id, "total_due_paise": 0, "outstanding_paise": outstanding, "unbilled_spent_paise": 0, "unbilled_credit_paise": 0})).await;
        assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{outstanding}: {}", r.text);
    }
    let created: String = sqlx::query_scalar("SELECT created_at FROM card_snapshots WHERE card_id = ? ORDER BY rowid LIMIT 1").bind(&id).fetch_one(&t.db).await.unwrap();
    assert_eq!(created, "2026-10-05T04:30:00Z", "created_at comes from the app's clock");
}

#[tokio::test]
async fn deleting_a_card_entry_steps_back_and_reset_clears_all() {
    let t = app().await;
    let me = person(&t).await;
    pay_on_the_first(&t, &me).await;
    let id = card(&t, &me, None, None).await;
    snapshot(&t, &me, &id, json!({"total_due_paise": 10_000, "outstanding_paise": 10_000})).await;
    let tid = snapshot(&t, &me, &id, json!({"total_due_paise": 25_000, "outstanding_paise": 25_000})).await["transaction_id"].as_str().unwrap().to_string();
    assert_eq!(post_as(&t, &me, "/api/card/delete_transaction", json!({"card_id": id, "transaction_id": tid})).await.status, StatusCode::OK);
    assert_eq!(post_as(&t, &me, "/api/card/delete_transaction", json!({"card_id": id, "transaction_id": tid})).await.status, StatusCode::NOT_FOUND);
    let list = get_as(&t, &me, "/api/card/get_all_cards").await.json;
    assert_eq!((list["cards"][0]["last_total_due_paise"].as_i64(), list["cards"][0]["last_delta_paise"].as_i64()), (Some(10_000), Some(10_000)), "{list}");
    assert_eq!(breakdown(&t, &me, &id).await["due_now_paise"], 10_000);

    // Resetting forgets its balance snapshots, so the balance really is zero.
    ok(&t, &me, "/api/card/reset", json!({"card_id": id})).await;
    assert_eq!(ok(&t, &me, "/api/card/history", json!({"card_id": id})).await["histories"].as_array().unwrap().len(), 0);
    let b = breakdown(&t, &me, &id).await;
    assert_eq!((b["due_now_paise"].as_i64(), b["next_bill_est_paise"].as_i64()), (Some(0), Some(0)), "{b}");

    assert_eq!(post_as(&t, &me, "/api/card/delete", json!({"card_id": id})).await.status, StatusCode::OK);
    assert_eq!(post_as(&t, &me, "/api/card/delete", json!({"card_id": id})).await.status, StatusCode::NOT_FOUND);
    assert_eq!(get_as(&t, &me, "/api/card/get_all_cards").await.json["cards"].as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn an_old_pending_charge_is_flagged_not_silently_dropped() {
    let t = app().await;
    let me = person(&t).await;
    let id = card(&t, &me, Some((5, 25)), None).await;
    ok(&t, &me, "/api/card/pending/create", json!({"card_id": id, "label": "Fresh", "amount_paise": 10_000})).await;
    ok(&t, &me, "/api/card/pending/create", json!({"card_id": id, "label": "Old", "amount_paise": 25_000})).await;
    t.exec("UPDATE pending_charges SET created_at = '2026-08-20T04:30:00Z' WHERE label = 'Old'").await;
    for bad in [json!({"card_id": id, "label": " ", "amount_paise": 1}), json!({"card_id": id, "label": "X", "amount_paise": 0})] {
        assert_eq!(post_as(&t, &me, "/api/card/pending/create", bad).await.status, StatusCode::UNPROCESSABLE_ENTITY);
    }

    let v = breakdown(&t, &me, &id).await;
    let rows = v["pending_charges"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "the old one is still listed: {v}");
    let old = rows.iter().find(|r| r["label"] == "Old").unwrap();
    let fresh = rows.iter().find(|r| r["label"] == "Fresh").unwrap();
    assert_eq!((old["stale"].as_bool(), fresh["stale"].as_bool()), (Some(true), Some(false)));
    assert_eq!(v["stale_pending_paise"], 25_000, "and the card says how much is being left out");
    assert_eq!(v["next_bill_est_paise"], 10_000, "the estimate still counts only the recent one");

    let fresh_id = fresh["charge_id"].as_str().unwrap();
    ok(&t, &me, "/api/card/pending/clear", json!({"charge_id": fresh_id})).await;
    assert_eq!(post_as(&t, &me, "/api/card/pending/clear", json!({"charge_id": fresh_id})).await.status, StatusCode::NOT_FOUND, "cleared once");
    let v = breakdown(&t, &me, &id).await;
    assert_eq!((v["next_bill_est_paise"].as_i64(), v["pending_charges"].as_array().unwrap().len()), (Some(0), 1));
    let cleared: String = sqlx::query_scalar("SELECT cleared_at FROM pending_charges WHERE charge_id = ?").bind(fresh_id).fetch_one(&t.db).await.unwrap();
    assert_eq!(cleared, "2026-10-05T04:30:00Z");
}

#[tokio::test]
async fn an_emi_is_checked_updated_and_deleted() {
    let t = app().await;
    let me = person(&t).await;
    let id = card(&t, &me, None, None).await;
    let base = json!({"card_id": id, "label": "Phone", "monthly_paise": 577_500, "remaining_principal_paise": 3_299_900, "months_left": 6});
    for (k, v) in [("label", json!(" ")), ("monthly_paise", json!(-1)), ("months_left", json!(10_000)), ("remaining_principal_paise", json!(100_000_000_000_001_i64))] {
        let mut b = base.clone();
        b[k] = v;
        assert_eq!(post_as(&t, &me, "/api/card/emi/create", b).await.status, StatusCode::UNPROCESSABLE_ENTITY, "{k}");
    }
    let emi = ok(&t, &me, "/api/card/emi/create", base.clone()).await["id"].as_str().unwrap().to_string();
    let as_of: String = sqlx::query_scalar("SELECT as_of_month FROM card_emis WHERE emi_id = ?").bind(&emi).fetch_one(&t.db).await.unwrap();
    assert_eq!(as_of, "2026-10", "the numbers typed are true as of this month");
    t.exec(&format!("UPDATE card_emis SET as_of_month = '2026-08' WHERE emi_id = '{emi}'")).await;
    ok(&t, &me, "/api/card/emi/update", json!({"emi_id": emi, "label": "Phone", "monthly_paise": 577_500, "remaining_principal_paise": 2_310_000, "months_left": 4})).await;
    let row: (i64, String) = sqlx::query_as("SELECT months_left, as_of_month FROM card_emis WHERE emi_id = ?").bind(&emi).fetch_one(&t.db).await.unwrap();
    assert_eq!(row, (4, "2026-10".into()), "an update is true as of this month again");
    ok(&t, &me, "/api/card/emi/delete", json!({"emi_id": emi})).await;
    assert_eq!(post_as(&t, &me, "/api/card/emi/delete", json!({"emi_id": emi})).await.status, StatusCode::NOT_FOUND);
}

/// The EMI form sends the rupees as typed; the server turns them into paise (never the web).
#[tokio::test]
async fn an_emi_typed_in_rupees_is_read_by_the_server() {
    let t = app().await;
    let me = person(&t).await;
    let id = card(&t, &me, None, None).await;
    let typed = json!({"card_id": id, "label": "Phone", "monthly": "₹5,775.5", "remaining_principal": "32,999", "months_left": 6});
    let emi = ok(&t, &me, "/api/card/emi/create", typed).await["id"].as_str().unwrap().to_string();
    let row: (i64, i64) = sqlx::query_as("SELECT monthly_paise, remaining_principal_paise FROM card_emis WHERE emi_id = ?").bind(&emi).fetch_one(&t.db).await.unwrap();
    assert_eq!(row, (577_550, 3_299_900));
    ok(&t, &me, "/api/card/emi/update", json!({"emi_id": emi, "label": "Phone", "monthly": "5775", "remaining_principal": "0", "months_left": 0})).await;
    let row: (i64, i64) = sqlx::query_as("SELECT monthly_paise, remaining_principal_paise FROM card_emis WHERE emi_id = ?").bind(&emi).fetch_one(&t.db).await.unwrap();
    assert_eq!(row, (577_500, 0));
    for (body, field) in [
        (json!({"card_id": id, "label": "X", "monthly": "12.345", "remaining_principal": "1", "months_left": 1}), "monthly"),
        (json!({"card_id": id, "label": "X", "monthly": "1", "remaining_principal": "abc", "months_left": 1}), "remaining_principal"),
        (json!({"card_id": id, "label": "X", "monthly": "", "remaining_principal": "1", "months_left": 1}), "monthly"),
        (json!({"card_id": id, "label": "X", "monthly": "1", "monthly_paise": 100, "remaining_principal": "1", "months_left": 1}), "monthly"),
    ] {
        let r = post_as(&t, &me, "/api/card/emi/create", body).await;
        assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{field}: {}", r.text);
        assert_eq!(r.json["field"], field, "{}", r.text);
    }
}

#[tokio::test]
async fn a_card_created_twice_with_one_key_is_once() {
    let t = app().await;
    let me = person(&t).await;
    let body = json!({"card_name": "Visa", "card_bank": "HDFC", "card_primary_color": [0, 0, 0], "card_secondary_color": [0, 0, 0]});
    let bearer = me.bearer();
    let headers = [("authorization", bearer.as_str()), ("idempotency-key", "card-1")];
    let a = t.call(Method::POST, "/api/card/create", &headers, Some(body.clone())).await;
    let b = t.call(Method::POST, "/api/card/create", &headers, Some(body)).await;
    assert_eq!((a.status, b.status), (StatusCode::OK, StatusCode::OK));
    assert_eq!(a.json["card_id"], b.json["card_id"]);
    assert_eq!(get_as(&t, &me, "/api/card/get_all_cards").await.json["cards"].as_array().unwrap().len(), 1);
}

// ---------- the brief's tests ----------

#[tokio::test]
async fn statement_closed_since_snapshot_moves_unbilled_to_due() {
    let t = app().await;
    let me = person(&t).await;
    // Billed on the 1st, due on the 20th: on 5 Oct the last statement closed on 1 Oct.
    let id = card(&t, &me, Some((1, 20)), None).await;
    snapshot(&t, &me, &id, json!({"total_due_paise": 0, "outstanding_paise": 500_000, "unbilled_spent_paise": 500_000, "unbilled_credit_paise": 0})).await;
    let b = breakdown(&t, &me, &id).await;
    assert_eq!((b["due_now_paise"].as_i64(), b["next_bill_est_paise"].as_i64()), (Some(0), Some(500_000)), "read after the statement: still the next bill: {b}");
    assert_eq!((b["due_date"].as_str(), b["next_due_date"].as_str(), b["next_statement_date"].as_str()), (Some("2026-10-20"), Some("2026-11-20"), Some("2026-11-01")));

    // Read on 28 Sep, before the statement of 1 Oct: what was unbilled is now the bill due.
    t.exec(&format!("UPDATE card_snapshots SET created_at = '2026-09-28T06:00:00Z' WHERE card_id = '{id}'")).await;
    ok(&t, &me, "/api/card/pending/create", json!({"card_id": id, "label": "Not posted yet", "amount_paise": 7_000})).await;
    let b = breakdown(&t, &me, &id).await;
    assert_eq!((b["due_now_paise"].as_i64(), b["next_bill_est_paise"].as_i64()), (Some(500_000), Some(7_000)), "{b}");
    // The breakdown is the plan's card.
    let s = summary(&t, &me).await;
    let c = s["cards"].as_array().unwrap().iter().find(|c| c["card_id"] == id.as_str()).unwrap();
    assert_eq!((c["due_now_paise"].as_i64(), c["next_bill_est_paise"].as_i64()), (Some(500_000), Some(7_000)));
}

#[tokio::test]
async fn emi_ages_to_this_month() {
    let t = app().await;
    let me = person(&t).await;
    let id = card(&t, &me, None, None).await;
    let emi = ok(&t, &me, "/api/card/emi/create", json!({"card_id": id, "label": "Phone", "monthly_paise": 577_500, "remaining_principal_paise": 3_465_000, "months_left": 6})).await["id"]
        .as_str()
        .unwrap()
        .to_string();
    // True as of August with 6 months left; it is October now.
    t.exec(&format!("UPDATE card_emis SET as_of_month = '2026-08' WHERE emi_id = '{emi}'")).await;
    // The bank shows the loan principal still owed plus ₹1,000 spent; no unbilled numbers.
    snapshot(&t, &me, &id, json!({"total_due_paise": 0, "outstanding_paise": 2_310_000 + 100_000})).await;
    let b = breakdown(&t, &me, &id).await;
    let e = &b["emis"][0];
    assert_eq!((e["months_left"].as_i64(), e["remaining_principal_paise"].as_i64(), e["monthly_paise"].as_i64()), (Some(4), Some(2_310_000), Some(577_500)), "{b}");
    assert_eq!(b["next_bill_est_paise"], 100_000 + 577_500, "the spend plus this month's instalment: {b}");
    assert_eq!(b["loan_not_due_paise"], 2_310_000 - 577_500);

    // Past its last month it stops counting, but stays listed so it can be removed.
    t.exec(&format!("UPDATE card_emis SET as_of_month = '2026-03' WHERE emi_id = '{emi}'")).await;
    let b = breakdown(&t, &me, &id).await;
    assert_eq!((b["emis"][0]["months_left"].as_i64(), b["emis"][0]["monthly_paise"].as_i64()), (Some(0), Some(577_500)), "{b}");
}

#[tokio::test]
async fn card_money_earmark_follows_covered() {
    let t = app().await;
    let me = person(&t).await;
    let hdfc = account(&t, &me, "HDFC", "spending", 10_000_000).await;
    let kotak = account(&t, &me, "Kotak", "reserve", 5_000_000).await;
    // Billed on the 1st, due on the 20th, paid from Kotak: ₹10,000 due on 20 Oct.
    let id = card(&t, &me, Some((1, 20)), Some(&kotak)).await;
    snapshot(&t, &me, &id, json!({"total_due_paise": 1_000_000, "outstanding_paise": 1_000_000, "unbilled_spent_paise": 0, "unbilled_credit_paise": 0})).await;
    let before = summary(&t, &me).await;
    let (card_money, to_move) = (mark(&before, &kotak, "card_money"), mark(&before, &hdfc, "card_money_to_move"));
    assert_eq!((card_money, to_move), (0, 1_000_000), "{}", before["accounts"]);

    let r = post_as(&t, &me, "/api/moves/record", json!({"kind": "card_bill", "key": format!("{id}:2026-10-20"), "amount_paise": 600_000, "mode": "moved", "from_account_id": hdfc, "to_account_id": kotak})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let after = summary(&t, &me).await;
    assert_eq!(mark(&after, &kotak, "card_money"), card_money + 600_000);
    assert_eq!(mark(&after, &hdfc, "card_money_to_move"), to_move - 600_000);
    assert_eq!(mark(&after, &kotak, "card_money") + mark(&after, &hdfc, "card_money_to_move"), card_money + to_move, "the card money in all is unchanged");
    assert_eq!(balance(&after, &hdfc) + balance(&after, &kotak), balance(&before, &hdfc) + balance(&before, &kotak), "no paisa made or lost");
    let c = after["cards"].as_array().unwrap().iter().find(|c| c["card_id"] == id.as_str()).unwrap();
    assert_eq!((c["due_covered_paise"].as_i64(), c["to_move_paise"].as_i64()), (Some(600_000), Some(400_000)));
}

#[tokio::test]
async fn perfume_every_four_months_through_the_bills_route() {
    let t = app().await;
    let me = person(&t).await;
    let id = ok(&t, &me, "/api/plan/commitment/create",
        json!({"label": "Perfume", "amount_paise": 400_000, "day_of_month": 10, "category": "shopping", "frequency": "monthly", "every_months": 4, "first_month": "2026-10"})).await["id"]
        .as_str()
        .unwrap()
        .to_string();
    let r = get_as(&t, &me, "/api/bills?from=2026-10-01&to=2027-07-01").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let dates: Vec<&str> = r.json.as_array().unwrap().iter().filter(|b| b["commitment_id"] == id.as_str()).map(|b| b["date"].as_str().unwrap()).collect();
    assert_eq!(dates, ["2026-10-10", "2027-02-10", "2027-06-10"]);
    assert!(r.json.as_array().unwrap().iter().all(|b| b["kind"] == "periodic"));

    // The old caller's `?days=`: from today.
    let r = get_as(&t, &me, "/api/bills?days=30").await;
    assert_eq!(r.json.as_array().unwrap().iter().map(|b| b["date"].as_str().unwrap()).collect::<Vec<_>>(), ["2026-10-10"], "{}", r.text);
    let r = get_as(&t, &me, "/api/bills").await;
    assert_eq!(r.json.as_array().unwrap().len(), 1, "30 days by default");
    for bad in ["/api/bills?from=2026-10-01&to=2026-10-01", "/api/bills?from=2026-10-01&to=2028-10-02", "/api/bills?from=Oct&to=2026-11-01", "/api/bills?days=0"] {
        assert_eq!(get_as(&t, &me, bad).await.status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
    }
}

// ---------- the reminders link ----------

fn file_of(url: &str) -> String {
    url.rsplit('/').next().unwrap().to_string()
}

#[tokio::test]
async fn old_feed_link_still_answers() {
    let t = app().await;
    let me = person(&t).await;
    let token = "0123456789abcdef".repeat(4);
    // As the importer leaves it.
    t.exec(&format!("INSERT INTO reminder_feeds (user_id, token, created_at) VALUES ('{}', '{token}', '2026-03-01T10:00:00Z')", me.user_id)).await;
    let r = t.get(&format!("/api/public/reminders/{token}.ics")).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.headers["content-type"], "text/calendar; charset=utf-8");
    assert_eq!(r.headers["cache-control"], "private, no-store");
    assert!(r.text.starts_with("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n") && r.text.ends_with("END:VCALENDAR\r\n"), "{}", r.text);
    // A new account has no people or cards yet: only the weekly check.
    assert_eq!(r.text.matches("BEGIN:VEVENT").count(), 1, "{}", r.text);
    assert!(r.text.contains("SUMMARY:Weekly check\r\n"), "{}", r.text);

    let unknown = "f".repeat(64);
    assert_eq!(t.get(&format!("/api/public/reminders/{unknown}.ics")).await.status, StatusCode::NOT_FOUND);
    for bad in [token.clone(), format!("{}.ics", token.to_uppercase()), "not-a-token.ics".into()] {
        assert_eq!(t.get(&format!("/api/public/reminders/{bad}")).await.status, StatusCode::NOT_FOUND, "{bad}");
    }
    // The link the app shows is the imported one.
    let url = get_as(&t, &me, "/api/reminders/link").await.json["url"].as_str().unwrap().to_string();
    assert_eq!(url, format!("https://joy.fly.dev/api/public/reminders/{token}.ics"));
}

#[tokio::test]
async fn the_link_is_made_once_and_reset_stops_the_old_one() {
    let t = app().await;
    let (me, other) = (person(&t).await, person(&t).await);
    let first = get_as(&t, &me, "/api/reminders/link").await.json["url"].as_str().unwrap().to_string();
    let again = get_as(&t, &me, "/api/reminders/link").await.json["url"].as_str().unwrap().to_string();
    assert_eq!(first, again);
    let theirs = get_as(&t, &other, "/api/reminders/link").await.json["url"].as_str().unwrap().to_string();
    assert_ne!(first, theirs);
    let created: String = sqlx::query_scalar("SELECT created_at FROM reminder_feeds WHERE user_id = ?").bind(&me.user_id).fetch_one(&t.db).await.unwrap();
    assert_eq!(created, "2026-10-05T04:30:00Z");
    assert_eq!(t.get(&format!("/api/public/reminders/{}", file_of(&first))).await.status, StatusCode::OK);

    let new = ok(&t, &me, "/api/reminders/link/reset", json!({})).await["url"].as_str().unwrap().to_string();
    assert_ne!(new, first);
    assert_eq!(t.get(&format!("/api/public/reminders/{}", file_of(&first))).await.status, StatusCode::NOT_FOUND);
    assert_eq!(t.get(&format!("/api/public/reminders/{}", file_of(&new))).await.status, StatusCode::OK);
    assert_eq!(get_as(&t, &me, "/api/reminders/link").await.json["url"].as_str().unwrap(), new);

    // Reset with no link yet makes one.
    let third = person(&t).await;
    let url = ok(&t, &third, "/api/reminders/link/reset", json!({})).await["url"].as_str().unwrap().to_string();
    assert_eq!(t.get(&format!("/api/public/reminders/{}", file_of(&url))).await.status, StatusCode::OK);
    assert_eq!(t.get("/api/reminders/link").await.status, StatusCode::UNAUTHORIZED, "the link itself needs a sign-in");
}

// ---------- S2-R34: the balance spending is counted from stays ----------

fn card_spent(summary: &Value, card_id: &str) -> Option<i64> {
    summary["cards"].as_array().unwrap().iter().find(|c| c["card_id"] == card_id).unwrap()["spent_this_period_paise"].as_i64()
}

/// HDFC with pay on the 1st, so this pay period started on 1 Oct.
async fn pay_on_the_first(t: &TestApp, me: &Session) {
    let hdfc = account(t, me, "HDFC", "spending", 10_000_000).await;
    t.exec(&format!(
        "INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at)
         VALUES ('pay-{hdfc}', '{}', 'Salary', 10000000, 1, '{hdfc}', '2026-01-01T00:00:00Z')",
        me.user_id
    ))
    .await;
}

/// HDFC with pay on the 1st (this period starts 1 Oct) and a card added on 1 Aug; a snapshot of
/// `owed` paise on each `(day, owed)`, the first one starting. The card and the snapshot ids.
async fn card_with_history(t: &TestApp, me: &Session, snaps: &[(&str, i64)]) -> (String, Vec<String>) {
    pay_on_the_first(t, me).await;
    let id = card(t, me, None, None).await;
    t.exec(&format!("UPDATE cards SET created_at = '2026-08-01T06:00:00Z' WHERE card_id = '{id}'")).await;
    let mut ids = Vec::new();
    for (day, owed) in snaps {
        let s = snapshot(t, me, &id, json!({"total_due_paise": owed, "outstanding_paise": owed})).await["transaction_id"].as_str().unwrap().to_string();
        t.exec(&format!("UPDATE card_snapshots SET created_at = '{day}T06:00:00Z' WHERE snapshot_id = '{s}'")).await;
        ids.push(s);
    }
    (id, ids)
}

/// Safe to Spend and the card's spending this period.
async fn figures(t: &TestApp, me: &Session, card_id: &str) -> (i64, Option<i64>) {
    let s = summary(t, me).await;
    (s["safe_to_spend"]["paise"].as_i64().unwrap(), card_spent(&s, card_id))
}

#[tokio::test]
async fn the_balance_spending_is_counted_from_cannot_be_deleted() {
    let t = app().await;
    // The probe: added 1 Sep, ₹50,000 owed when tracking began on 2 Sep, ₹60,000 on 5 Oct.
    let me = person(&t).await;
    let (id, ids) = card_with_history(&t, &me, &[("2026-09-02", 5_000_000), ("2026-10-05", 6_000_000)]).await;
    let before = figures(&t, &me, &id).await;
    assert_eq!(before.1, Some(1_000_000), "₹10,000 spent since the base");
    let r = post_as(&t, &me, "/api/card/delete_transaction", json!({"card_id": id, "transaction_id": ids[0]})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.text);
    assert!(r.json["message"].as_str().unwrap().contains("counted from"), "{}", r.text);
    assert_eq!(figures(&t, &me, &id).await, before, "nothing changed");

    // Starting on 2 Aug, the base on 20 Sep (the latest on or before 1 Oct), the latest on 5 Oct.
    let me = person(&t).await;
    let (id, ids) = card_with_history(&t, &me, &[("2026-08-02", 3_000_000), ("2026-09-20", 4_000_000), ("2026-10-05", 4_500_000)]).await;
    let before = figures(&t, &me, &id).await;
    assert_eq!(before.1, Some(500_000));
    for (n, what) in [(0, "the starting one"), (1, "the base")] {
        let r = post_as(&t, &me, "/api/card/delete_transaction", json!({"card_id": id, "transaction_id": ids[n]})).await;
        assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{what}: {}", r.text);
    }
    assert_eq!(figures(&t, &me, &id).await, before, "nothing changed");
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM card_snapshots WHERE card_id = '{id}' AND is_starting = 1")).await, 1, "the start never moves");
    // The latest one is an entry like any other: it can go (the card steps back to the base).
    ok(&t, &me, "/api/card/delete_transaction", json!({"card_id": id, "transaction_id": ids[2]})).await;
    assert_eq!(figures(&t, &me, &id).await.1, Some(0));
}

#[tokio::test]
async fn a_cards_only_snapshot_cannot_be_deleted() {
    let t = app().await;
    let me = person(&t).await;
    pay_on_the_first(&t, &me).await;
    let id = card(&t, &me, None, None).await;
    let only = snapshot(&t, &me, &id, json!({"total_due_paise": 10_000, "outstanding_paise": 10_000})).await["transaction_id"].as_str().unwrap().to_string();
    let r = post_as(&t, &me, "/api/card/delete_transaction", json!({"card_id": id, "transaction_id": only})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.text);
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM card_snapshots WHERE card_id = '{id}'")).await, 1);
    // A non-starting one can still go (the latest-entry case is `deleting_a_card_entry_steps_back_and_reset_clears_all`).
    let later = snapshot(&t, &me, &id, json!({"total_due_paise": 20_000, "outstanding_paise": 20_000})).await["transaction_id"].as_str().unwrap().to_string();
    ok(&t, &me, "/api/card/delete_transaction", json!({"card_id": id, "transaction_id": later})).await;
    let starting: i64 = t.scalar(&format!("SELECT is_starting FROM card_snapshots WHERE snapshot_id = '{only}'")).await;
    assert_eq!(starting, 1, "the starting one is untouched");
}

/// Snapshots are dated by their local (India) day, as pay periods are: one taken at 01:30 on
/// 2 Dec in India (20:00 UTC on 1 Dec) is the base of the period starting 2 Dec, and one taken at
/// 01:30 on 3 Dec is not (by UTC day it would be).
#[tokio::test]
async fn the_base_read_by_local_day_cannot_be_deleted() {
    // 5 Dec 2026, 10:00 in India; pay on the 2nd, so this pay period started on 2 Dec.
    let t = app_with(|s| s.at(datetime!(2026-12-05 04:30:00 UTC)), |_| axum::Router::new()).await;
    let me = person(&t).await;
    let hdfc = account(&t, &me, "HDFC", "spending", 10_000_000).await;
    t.exec(&format!(
        "INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at)
         VALUES ('pay-{hdfc}', '{}', 'Salary', 10000000, 2, '{hdfc}', '2026-01-01T00:00:00Z')",
        me.user_id
    ))
    .await;
    let id = card(&t, &me, None, None).await;
    t.exec(&format!("UPDATE cards SET created_at = '2026-11-01T06:00:00Z' WHERE card_id = '{id}'")).await;
    let mut ids = Vec::new();
    for (at, owed) in [("2026-11-10T06:00:00Z", 100_000), ("2026-12-01T20:00:00Z", 300_000), ("2026-12-02T20:00:00Z", 400_000), ("2026-12-04T06:00:00Z", 450_000)] {
        let s = snapshot(&t, &me, &id, json!({"total_due_paise": owed, "outstanding_paise": owed})).await["transaction_id"].as_str().unwrap().to_string();
        t.exec(&format!("UPDATE card_snapshots SET created_at = '{at}' WHERE snapshot_id = '{s}'")).await;
        ids.push(s);
    }
    let before = figures(&t, &me, &id).await;
    assert_eq!(before.1, Some(150_000), "spent since the 2 Dec 01:30 base");
    let r = post_as(&t, &me, "/api/card/delete_transaction", json!({"card_id": id, "transaction_id": ids[1]})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.text);
    assert_eq!(figures(&t, &me, &id).await, before, "nothing changed");
    // The 3 Dec 01:30 one is an entry like any other.
    ok(&t, &me, "/api/card/delete_transaction", json!({"card_id": id, "transaction_id": ids[2]})).await;
    assert_eq!(figures(&t, &me, &id).await.1, Some(150_000));
}

/// The write path dates a snapshot by the local day too: one posted at 01:00 on 2 Dec in India
/// (19:30 UTC on 1 Dec) reads as taken on 2 Dec, without any test touching its `created_at`.
#[tokio::test]
async fn a_snapshot_posted_before_0530_ist_reads_by_the_local_day() {
    let at = datetime!(2026-12-01 19:30:00 UTC);
    let t = app_with(|s| s.at(at), |_| axum::Router::new()).await;
    let me = person(&t).await;
    let id = card(&t, &me, None, None).await;
    snapshot(&t, &me, &id, json!({"total_due_paise": 100_000, "outstanding_paise": 100_000})).await;
    let stored: String = sqlx::query_scalar("SELECT created_at FROM card_snapshots WHERE card_id = ?").bind(&id).fetch_one(&t.db).await.unwrap();
    assert_eq!(stored, "2026-12-01T19:30:00Z", "stored as the UTC instant");
    let b = breakdown(&t, &me, &id).await;
    assert_eq!(b["last_updated"], "2026-12-02", "{b}");
    let s = summary(&t, &me).await;
    let c = s["cards"].as_array().unwrap().iter().find(|c| c["card_id"] == id).unwrap();
    assert_eq!(c["last_updated"], "2026-12-02");
}

// ---------- the payments model (S6-R1) ----------

/// The card EMIs the plan counts first on the savings side.
fn card_emis(summary: &Value) -> i64 {
    summary["budget"]["card_emis_paise"].as_i64().unwrap_or_else(|| panic!("no card_emis_paise: {}", summary["budget"]))
}

/// The payment the plan reads for one EMI: (label, amount, start, end, card, bucket).
type EmiPayment = (String, i64, Option<String>, Option<String>, Option<String>, String);

async fn emi_payment(t: &TestApp, s: &Session, emi_id: &str) -> Option<EmiPayment> {
    let list = get_as(t, s, "/api/plan/commitment/list").await.json;
    list.as_array().unwrap().iter().find(|c| c["commitment_id"] == emi_id).map(|c| {
        (
            c["label"].as_str().unwrap().to_string(),
            c["amount_paise"].as_i64().unwrap(),
            c["start_month"].as_str().map(str::to_string),
            c["end_month"].as_str().map(str::to_string),
            c["card_id"].as_str().map(str::to_string),
            c["bucket"].as_str().unwrap().to_string(),
        )
    })
}

#[tokio::test]
async fn an_emi_typed_on_the_card_reaches_the_plan_and_follows_its_changes() {
    let t = app().await;
    let me = person(&t).await;
    let kotak = account(&t, &me, "Kotak", "reserve", 0).await;
    let id = card(&t, &me, Some((23, 13)), Some(&kotak)).await;
    assert_eq!(card_emis(&summary(&t, &me).await), 0);

    let emi = ok(&t, &me, "/api/card/emi/create", json!({"card_id": id, "label": "AC", "monthly_paise": 381_500, "remaining_principal_paise": 1_144_500, "months_left": 3})).await["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        emi_payment(&t, &me, &emi).await,
        Some(("AC".into(), 381_500, Some("2026-10".into()), Some("2026-12".into()), Some(id.clone()), "savings".into())),
        "a card-paid savings payment under the EMI's id, its last month from months_left"
    );
    assert_eq!(card_emis(&summary(&t, &me).await), 381_500, "counted first on the savings side");

    // Changed on the card: the payment follows (its first month stays).
    ok(&t, &me, "/api/card/emi/update", json!({"emi_id": emi, "label": "AC unit", "monthly_paise": 400_000, "remaining_principal_paise": 800_000, "months_left": 2})).await;
    assert_eq!(emi_payment(&t, &me, &emi).await, Some(("AC unit".into(), 400_000, Some("2026-10".into()), Some("2026-11".into()), Some(id.clone()), "savings".into())));
    assert_eq!(card_emis(&summary(&t, &me).await), 400_000);

    // Deleted on the card in its first month: it never counted, so it goes.
    ok(&t, &me, "/api/card/emi/delete", json!({"emi_id": emi})).await;
    assert_eq!(emi_payment(&t, &me, &emi).await, None);
    assert_eq!(card_emis(&summary(&t, &me).await), 0);
}

#[tokio::test]
async fn an_emi_deleted_after_months_of_payments_ends_last_month() {
    let t = app().await;
    let me = person(&t).await;
    let id = card(&t, &me, Some((23, 13)), None).await;
    let emi = ok(&t, &me, "/api/card/emi/create", json!({"card_id": id, "label": "Phone", "monthly_paise": 100_000, "remaining_principal_paise": 600_000, "months_left": 6})).await["id"]
        .as_str()
        .unwrap()
        .to_string();
    // It started in August (paid since).
    t.exec(&format!("UPDATE commitments SET start_month = '2026-08' WHERE commitment_id = '{emi}'")).await;
    ok(&t, &me, "/api/card/emi/delete", json!({"emi_id": emi})).await;
    let p = emi_payment(&t, &me, &emi).await.expect("kept for the months it was paid");
    assert_eq!((p.2.as_deref(), p.3.as_deref()), (Some("2026-08"), Some("2026-09")), "it ends last month");
    assert_eq!(card_emis(&summary(&t, &me).await), 0);
}

#[tokio::test]
async fn deleting_a_card_ends_its_emis_in_the_plan() {
    let t = app().await;
    let me = person(&t).await;
    let id = card(&t, &me, Some((23, 13)), None).await;
    // Its last instalment is this month's: nothing runs past it, so the card may go (S6-T13).
    let emi = ok(&t, &me, "/api/card/emi/create", json!({"card_id": id, "label": "Phone", "monthly_paise": 100_000, "remaining_principal_paise": 100_000, "months_left": 1})).await["id"]
        .as_str()
        .unwrap()
        .to_string();
    ok(&t, &me, "/api/card/delete", json!({"card_id": id})).await;
    assert_eq!(emi_payment(&t, &me, &emi).await, None, "an EMI of a deleted card is not paid from an account instead");
    assert_eq!(card_emis(&summary(&t, &me).await), 0);
}

/// m2: an EMI ended or deleted on the payments list stays ended when the card's EMI is edited.
#[tokio::test]
async fn an_emi_ended_on_the_payments_list_is_not_revived_by_the_card() {
    let t = app().await;
    let me = person(&t).await;
    let id = card(&t, &me, Some((23, 13)), None).await;
    let new_emi = |label: &str| json!({"card_id": id, "label": label, "monthly_paise": 100_000, "remaining_principal_paise": 600_000, "months_left": 6});
    let emi = ok(&t, &me, "/api/card/emi/create", new_emi("Phone")).await["id"].as_str().unwrap().to_string();
    let mut body = get_as(&t, &me, "/api/plan/commitment/list").await.json.as_array().unwrap().iter().find(|c| c["commitment_id"] == emi.as_str()).unwrap().clone();
    body["end_month"] = json!("2026-11");
    ok(&t, &me, "/api/plan/commitment/update", body).await;
    // The card form shows the months the payments list left it, and its EMI is edited (a new
    // label): the payment keeps its end.
    let shown = breakdown(&t, &me, &id).await["emis"].as_array().unwrap().iter().find(|e| e["emi_id"] == emi.as_str()).unwrap()["months_left"].as_i64().unwrap();
    assert_eq!(shown, 2, "October and November");
    ok(&t, &me, "/api/card/emi/update", json!({"emi_id": emi, "label": "Phone EMI", "monthly_paise": 100_000, "remaining_principal_paise": 600_000, "months_left": shown})).await;
    let p = emi_payment(&t, &me, &emi).await.unwrap();
    assert_eq!((p.0.as_str(), p.3.as_deref()), ("Phone EMI", Some("2026-11")), "ended on the payments list, it stays ended");

    // Deleted on the payments list: the card's EMI goes too, so no edit brings it back.
    let other = ok(&t, &me, "/api/card/emi/create", new_emi("Laptop")).await["id"].as_str().unwrap().to_string();
    ok(&t, &me, "/api/plan/commitment/delete", json!({"id": other})).await;
    assert_eq!(post_as(&t, &me, "/api/card/emi/update", json!({"emi_id": other, "label": "Laptop", "monthly_paise": 1, "remaining_principal_paise": 1, "months_left": 1})).await.status, StatusCode::NOT_FOUND);
    assert_eq!(emi_payment(&t, &me, &other).await, None);
}

/// m3: a card's new pay-from account is followed by the payments it pays.
#[tokio::test]
async fn a_cards_new_pay_from_account_is_followed_by_its_payments() {
    let t = app().await;
    let me = person(&t).await;
    let (kotak, sbi) = (account(&t, &me, "Kotak", "reserve", 0).await, account(&t, &me, "SBI", "other", 0).await);
    let id = card(&t, &me, Some((23, 13)), Some(&kotak)).await;
    let emi = ok(&t, &me, "/api/card/emi/create", json!({"card_id": id, "label": "Phone", "monthly_paise": 100_000, "remaining_principal_paise": 600_000, "months_left": 6})).await["id"].as_str().unwrap().to_string();
    ok(&t, &me, "/api/card/update", json!({"card_id": id, "card_name": "Everyday", "card_bank": "Bank", "card_primary_color": [1, 2, 3], "card_secondary_color": [4, 5, 6], "statement_day": 23, "due_day": 13, "pay_from_account_id": sbi})).await;
    let list = get_as(&t, &me, "/api/plan/commitment/list").await.json;
    let row = list.as_array().unwrap().iter().find(|c| c["commitment_id"] == emi.as_str()).unwrap();
    assert_eq!(row["account_id"].as_str(), Some(sbi.as_str()));
}

/// Money logic lives in Rust: the list says what is due across every card (`total_due_paise`),
/// each card's latest outstanding added up, so the page never adds them.
#[tokio::test]
async fn the_card_list_adds_up_what_is_due() {
    let t = app().await;
    let me = person(&t).await;
    assert_eq!(get_as(&t, &me, "/api/card/get_all_cards").await.json["total_due_paise"], 0);
    let (a, b) = (card(&t, &me, None, None).await, card(&t, &me, None, None).await);
    snapshot(&t, &me, &a, json!({"total_due_paise": 50_000, "outstanding_paise": 50_000})).await;
    snapshot(&t, &me, &b, json!({"total_due_paise": 12_345, "outstanding_paise": 12_345})).await;
    let list = get_as(&t, &me, "/api/card/get_all_cards").await.json;
    let each: i64 = list["cards"].as_array().unwrap().iter().map(|c| c["last_total_due_paise"].as_i64().unwrap()).sum();
    assert_eq!((list["total_due_paise"].as_i64(), each), (Some(62_345), 62_345), "{list}");
}

/// The card page's settings form (restore A30) sends the limit as typed in rupees: the server reads
/// it (`validate::paise_from_text`), as it does a snapshot's figures. Not with the paise field too.
#[tokio::test]
async fn a_cards_limit_is_typed_in_rupees() {
    let t = app().await;
    let me = person(&t).await;
    let base = json!({"card_name": "Millennia", "card_bank": "HDFC", "card_primary_color": [0, 0, 0], "card_secondary_color": [255, 255, 255]});
    let mut body = base.clone();
    body["credit_limit"] = json!("₹1,50,000.50");
    let id = ok(&t, &me, "/api/card/create", body).await["card_id"].as_str().unwrap().to_string();
    let c = ok(&t, &me, "/api/card/get_card", json!({"card_id": id})).await;
    assert_eq!(c["credit_limit_paise"], 15_000_050);
    let mut up = base.clone();
    up["card_id"] = json!(id);
    up["credit_limit"] = json!("2,00,000");
    ok(&t, &me, "/api/card/update", up.clone()).await;
    assert_eq!(ok(&t, &me, "/api/card/get_card", json!({"card_id": id})).await["credit_limit_paise"], 20_000_000);
    // A blank limit is not given: the limit stays (as the settings left out always did).
    up["credit_limit"] = json!("  ");
    ok(&t, &me, "/api/card/update", up.clone()).await;
    assert_eq!(ok(&t, &me, "/api/card/get_card", json!({"card_id": id})).await["credit_limit_paise"], 20_000_000);
    for (limit, paise) in [(json!("abc"), Value::Null), (json!("-5"), Value::Null), (json!("100"), json!(10_000))] {
        let mut bad = up.clone();
        bad["credit_limit"] = limit.clone();
        bad["credit_limit_paise"] = paise;
        assert_eq!(post_as(&t, &me, "/api/card/update", bad).await.status, StatusCode::UNPROCESSABLE_ENTITY, "{limit}");
    }
}

/// A charge not billed yet is typed in rupees on the card page (restore A31): the server reads them.
#[tokio::test]
async fn a_pending_charge_is_typed_in_rupees() {
    let t = app().await;
    let me = person(&t).await;
    let id = card(&t, &me, Some((5, 25)), None).await;
    ok(&t, &me, "/api/card/pending/create", json!({"card_id": id, "label": "Hotel hold", "amount": "₹2,500.50"})).await;
    let v = breakdown(&t, &me, &id).await;
    assert_eq!(v["pending_charges"][0]["amount_paise"], 250_050, "{v}");
    for bad in [json!({"card_id": id, "label": "X", "amount": "abc"}), json!({"card_id": id, "label": "X", "amount": "0"}), json!({"card_id": id, "label": "X", "amount": "5", "amount_paise": 500}), json!({"card_id": id, "label": "X"})] {
        assert_eq!(post_as(&t, &me, "/api/card/pending/create", bad.clone()).await.status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
    }
}

/// Batch A fix round 1 (I3): a card is not deleted while it pays an active payment, has a bill
/// unpaid, or holds card money for a purchase not billed yet; the answer says what to do first.
/// Its own EMIs end with it as before (`deleting_a_card_ends_its_emis_in_the_plan`).
#[tokio::test]
async fn a_card_in_use_is_not_deleted() {
    let t = app().await;
    let me = person(&t).await;
    let kotak = account(&t, &me, "Kotak", "reserve", 0).await;
    let refused = |r: &Res| {
        assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.text);
        r.json["message"].as_str().unwrap().to_string()
    };
    // A payment it pays.
    let id = card(&t, &me, Some((23, 13)), Some(&kotak)).await;
    let netflix = ok(&t, &me, "/api/plan/commitment/create", json!({"label": "Netflix", "amount_paise": 64_900, "day_of_month": 10, "category": "bills", "frequency": "monthly", "card_id": id})).await["id"]
        .as_str()
        .unwrap()
        .to_string();
    let r = post_as(&t, &me, "/api/card/delete", json!({"card_id": id})).await;
    assert_eq!(refused(&r), "Netflix is paid by this card. End those payments or move them to another card or account first.");
    // Ended, it no longer holds the card.
    t.exec(&format!("UPDATE commitments SET active = 0 WHERE commitment_id = '{netflix}'")).await;
    // A bill not paid yet.
    snapshot(&t, &me, &id, json!({"total_due_paise": 50_000, "outstanding_paise": 50_000})).await;
    let r = post_as(&t, &me, "/api/card/delete", json!({"card_id": id})).await;
    assert_eq!(refused(&r), "This card has a bill of ₹500 not paid yet. Pay it first.");
    snapshot(&t, &me, &id, json!({"total_due_paise": 0, "outstanding_paise": 0})).await;
    // An envelope bought on it, not billed yet.
    t.exec(&format!(
        "INSERT INTO take_backs (take_back_id, user_id, reason, amount_paise, to_spending, on_day, created_at, card_id) VALUES ('tb{id}', '{}', 'treat', 30000, 0, '2026-10-04', '2026-10-04T04:30:00Z', '{id}')",
        me.user_id
    ))
    .await;
    let r = post_as(&t, &me, "/api/card/delete", json!({"card_id": id})).await;
    assert_eq!(refused(&r), "This card holds ₹300 for a purchase its next bill will carry. Delete it once that bill is paid.");
    t.exec(&format!("DELETE FROM take_backs WHERE take_back_id = 'tb{id}'")).await;
    assert_eq!(post_as(&t, &me, "/api/card/delete", json!({"card_id": id})).await.status, StatusCode::OK);
}

/// S6-T13: a card is not deleted while one of its EMIs runs past this month; the answer names it.
/// Ended (here, on the payments list: this month its last), the card may go.
#[tokio::test]
async fn a_card_with_an_emi_still_running_is_not_deleted() {
    let t = app().await;
    let me = person(&t).await;
    let id = card(&t, &me, Some((23, 13)), None).await;
    let new_emi = |label: &str, months: i64| json!({"card_id": id, "label": label, "monthly": "1000", "remaining_principal": "6000", "months_left": months});
    let phone = ok(&t, &me, "/api/card/emi/create", new_emi("Phone", 6)).await["id"].as_str().unwrap().to_string();
    let r = post_as(&t, &me, "/api/card/delete", json!({"card_id": id})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.text);
    assert_eq!(r.json["message"], "Phone has instalments left on this card. End it first (on the card or on the payments list).");
    ok(&t, &me, "/api/card/emi/create", new_emi("AC", 3)).await;
    let r = post_as(&t, &me, "/api/card/delete", json!({"card_id": id})).await;
    assert_eq!(r.json["message"], "AC, Phone have instalments left on this card. End them first (on the card or on the payments list).");
    // Both ended: the AC's months left set to this one on the card, the phone's on the payments list.
    let ac: String = sqlx::query_scalar("SELECT emi_id FROM card_emis WHERE card_id = ? AND label = 'AC'").bind(&id).fetch_one(&t.db).await.unwrap();
    ok(&t, &me, "/api/card/emi/update", json!({"emi_id": ac, "label": "AC", "monthly": "1000", "remaining_principal": "1000", "months_left": 1})).await;
    let mut body = get_as(&t, &me, "/api/plan/commitment/list").await.json.as_array().unwrap().iter().find(|c| c["commitment_id"] == phone.as_str()).unwrap().clone();
    body["end_month"] = json!("2026-10");
    ok(&t, &me, "/api/plan/commitment/update", body).await;
    ok(&t, &me, "/api/card/delete", json!({"card_id": id})).await;
}

/// Batch A fix round 1: card settings saved with "Paid from: Not set" (the field left out) keep
/// the card's pay-from account, and the payments it pays keep theirs.
#[tokio::test]
async fn card_settings_without_paid_from_leave_its_payments_alone() {
    let t = app().await;
    let me = person(&t).await;
    let kotak = account(&t, &me, "Kotak", "reserve", 0).await;
    let id = card(&t, &me, Some((23, 13)), Some(&kotak)).await;
    let emi = ok(&t, &me, "/api/card/emi/create", json!({"card_id": id, "label": "Phone", "monthly_paise": 100_000, "remaining_principal_paise": 600_000, "months_left": 6})).await["id"].as_str().unwrap().to_string();
    ok(&t, &me, "/api/card/update", json!({"card_id": id, "card_name": "Renamed", "card_bank": "Bank", "card_primary_color": [1, 2, 3], "card_secondary_color": [4, 5, 6]})).await;
    let list = get_as(&t, &me, "/api/plan/commitment/list").await.json;
    let row = list.as_array().unwrap().iter().find(|c| c["commitment_id"] == emi.as_str()).unwrap();
    assert_eq!(row["account_id"].as_str(), Some(kotak.as_str()));
}

#[tokio::test]
async fn daily_card_cover_is_partial_rechecked_and_reversible() {
    let t = app().await;
    let s = person(&t).await;
    let h = account(&t, &s, "HDFC", "spending", 50_000).await;
    t.exec(&format!(
        "INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at)
         VALUES ('pay-{h}', '{}', 'Salary', 50000, 1, '{h}', '2026-01-01T00:00:00Z')", s.user_id
    )).await;
    let k = account(&t, &s, "Kotak", "reserve", 250_000).await;
    t.exec(&format!(
        "INSERT INTO user_settings (user_id, spending_paise, savings_floor_paise, allocation_day) VALUES ('{}', 50000, 100000, 2)", s.user_id
    )).await;
    let id = card(&t, &s, Some((10, 25)), Some(&k)).await;
    t.exec(&format!("UPDATE cards SET created_at = '2026-10-01T05:00:00Z' WHERE card_id = '{id}'")).await;
    snapshot(&t, &s, &id, json!({"total_due_paise":0,"outstanding_paise":0,"unbilled_spent_paise":0})).await;
    t.exec(&format!("UPDATE card_snapshots SET created_at = '2026-10-01T05:00:00Z' WHERE card_id = '{id}'")).await;
    let normal = summary(&t, &s).await;
    assert!(normal["daily"].is_null());
    assert_eq!(normal["safe_to_spend"]["paise"], 50_000);
    let message = "Spent Rs.2000.00 On HDFC Bank Card 7420 At CAFE On 2026-10-05:09:30:00 Not You? Call 18002586161";
    let saved = ok(&t, &s, "/api/ingest/parse", json!({"text": message})).await;
    assert_eq!(saved["status"], "created", "{saved}");
    let before = summary(&t, &s).await;
    assert_eq!(before["daily"]["personal_over_paise"], 150_000, "{}", before["spending"]);
    assert_eq!(before["daily"]["ready_paise"], 50_000);
    assert_eq!(before["cards"][0]["evidence"]["recent_paise"], 200_000);
    assert_eq!(before["cards"][0]["evidence"]["outstanding_paise"], 0);
    assert_eq!(before["safe_to_spend"]["paise"], 0);
    assert_eq!(before["per_week"]["paise"], 0);
    let offer = &before["daily"]["offer"];
    assert_eq!(offer["max_paise"], 150_000, "{}", before["daily"]);
    let path = "/api/money/cover";
    let excess = post_as(&t, &s, path, json!({"offer":offer,"amount":"1500.01"})).await;
    assert_eq!(excess.status, StatusCode::BAD_REQUEST);
    let first = ok(&t, &s, path, json!({"offer":offer,"amount":"500"})).await;
    let partial = summary(&t, &s).await;
    assert_eq!(partial["daily"]["card_gap_paise"], 100_000);
    assert_eq!(post_as(&t, &s, path, json!({"offer":offer})).await.status, StatusCode::CONFLICT);
    let second = ok(&t, &s, path, json!({"offer":partial["daily"]["offer"]})).await;
    let after = summary(&t, &s).await;
    assert_eq!(after["in_hand"]["short_paise"], 0);
    assert_eq!(after["in_hand"]["in_hand_paise"], 50_000);
    assert_eq!(after["safe_to_spend"]["paise"], 0);
    assert_eq!(after["cards"][0]["to_move_paise"], 50_000);
    assert_eq!(after["cards"][0]["next_bill_est_paise"], 200_000);
    assert_eq!(after["spending"], before["spending"]);
    assert_eq!(after["spare"]["spare_paise"], 0);
    assert_eq!(balance(&after, &k), 250_000);
    assert_eq!(after["daily"]["card_gap_paise"], 0);
    for m in [second, first] {
        ok(&t, &s, "/api/moves/undo", json!({"move_id":m["move_id"]})).await;
    }
    assert_eq!(summary(&t, &s).await["daily"], before["daily"]);

    // The 10:00 reading already includes the 09:30 purchase. It replaces the forecast.
    snapshot(&t, &s, &id, json!({"total_due_paise":0,"outstanding_paise":200000,"unbilled_spent_paise":200000})).await;
    let synced = summary(&t, &s).await;
    assert!(synced["cards"][0]["evidence"]["recent_paise"].is_null());
    assert_eq!(synced["daily"], before["daily"]);
    assert_eq!(synced["spending"], before["spending"]);
}
