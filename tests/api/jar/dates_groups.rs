//! "Was this one date?" (money-first cutover, Task 3): the caller's unlinked Dates payments on one
//! day or two days in a row are offered as one date; one confirm makes a custom date (or uses a
//! kept one that day) and links every payment, all or nothing; "not one date" stops the question.
//! Sealed surprises are never offered, the partner's payments are never reached.

use axum::{Router, http::StatusCode};
use serde_json::{Value, json};
use time::macros::datetime;

use super::{couple, get_as, post_as};
use crate::common::{self, COUNTER, Res, TestApp};

/// The test clock: 10 Dec 2026, noon in IST.
async fn app() -> TestApp {
    common::app_with(|s| s.at(datetime!(2026-12-10 06:30:00 UTC)), |_| Router::new()).await
}

const D: &str = "2026-12-05";
const D1: &str = "2026-12-06";
const D2: &str = "2026-12-07";

struct Pair {
    a: String,
    b: String,
    a_id: String,
    b_id: String,
    couple: String,
}

async fn pair(t: &TestApp) -> Pair {
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let (a, b, couple) = couple(t, &format!("grpa{n}"), &format!("grpb{n}")).await;
    let id = |slot: &str| format!("SELECT {slot} FROM couples WHERE couple_id = '{couple}'");
    let a_id: String = sqlx::query_scalar(sqlx::AssertSqlSafe(id("user_0"))).fetch_one(&t.db).await.unwrap();
    let b_id: String = sqlx::query_scalar(sqlx::AssertSqlSafe(id("user_1"))).fetch_one(&t.db).await.unwrap();
    for u in [&a_id, &b_id] {
        t.exec(&format!(
            "INSERT INTO accounts (account_id, user_id, name, kind, role) VALUES ('acc-{u}', '{u}', 'Example Bank', 'bank', 'spending')"
        ))
        .await;
        t.exec(&format!(
            "INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color)
             VALUES ('card-{u}', '{u}', 'Example Card', 'Example Bank', 0, 0)"
        ))
        .await;
    }
    Pair { a, b, a_id, b_id, couple }
}

/// A debit of `user`'s: on the bank account, or the card when `card`.
async fn txn(t: &TestApp, user: &str, id: &str, day: &str, paise: i64, category: &str, card: bool) {
    let (acc, crd) = if card { ("NULL".to_string(), format!("'card-{user}'")) } else { (format!("'acc-{user}'"), "NULL".to_string()) };
    t.exec(&format!(
        "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, account_id, card_id, source, dedupe_key, note)
         VALUES ('{id}', '{user}', '{day}', 'debit', {paise}, 'CAFE EXAMPLE', '{category}', {acc}, {crd}, 'sms', 'k-{id}', 'DATE FOOD')"
    ))
    .await;
}

async fn groups(t: &TestApp, token: &str) -> Vec<Value> {
    let r = get_as(t, "/api/dates/groups", token).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json["groups"].as_array().unwrap().clone()
}

async fn confirm(t: &TestApp, token: &str, body: Value) -> Res {
    post_as(t, "/api/dates/groups/confirm", token, body).await
}

async fn confirm_keyed(t: &TestApp, token: &str, key: &str, body: Value) -> Res {
    t.call(axum::http::Method::POST, "/api/dates/groups/confirm", &[("authorization", &format!("Bearer {token}")), ("idempotency-key", key)], Some(body)).await
}

async fn count(t: &TestApp, sql: &str) -> i64 {
    t.scalar(sql).await
}

/// A kept date on `day` through the API, with a typed cost when one is given; its history id.
async fn keep(t: &TestApp, token: &str, title: &str, day: &str, cost: &str) -> i64 {
    let r = post_as(t, "/api/dates/history/custom", token, json!({"title": title, "on": day, "cost": cost})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    t.scalar(&format!("SELECT h.id FROM joy_history h JOIN joy_activities a ON a.id = h.activity_id WHERE a.title = '{title}'")).await
}

/// Two Dates UPI debits (₹4,000 on D, ₹1,500 on D+1) and a card meal on D.
async fn two_days(t: &TestApp, p: &Pair) {
    txn(t, &p.a_id, "ga1", D, 400_000, "dates", false).await;
    txn(t, &p.a_id, "ga2", D1, 150_000, "dates", false).await;
    txn(t, &p.a_id, "gc1", D, 100_000, "food", true).await;
}

#[tokio::test]
async fn a_two_day_cluster_is_one_group_with_its_card_rows() {
    let t = app().await;
    let p = pair(&t).await;
    two_days(&t, &p).await;
    // Neither a card row filed Dates (it is a Dates row), nor the partner's, nor a bill.
    txn(&t, &p.a_id, "gx-bill", D, 900_000, "bills", true).await;
    txn(&t, &p.b_id, "gx-partner", D, 70_000, "dates", false).await;
    let g = groups(&t, &p.a).await;
    assert_eq!(g.len(), 1, "{g:?}");
    assert_eq!(g[0]["first_day"], D);
    assert_eq!(g[0]["last_day"], D1);
    assert_eq!(g[0]["title"], "A date on 5–6 Dec");
    assert_eq!(g[0]["rows"].as_array().unwrap().len(), 2);
    assert_eq!(g[0]["card_rows"].as_array().unwrap().len(), 1);
    assert_eq!(g[0]["card_rows"][0]["txn_id"], "gc1");
    assert_eq!(g[0]["card_rows"][0]["source_name"], "Example Card");
    assert_eq!(g[0]["rows"][0]["note"], "DATE FOOD");
    assert_eq!(g[0]["total_paise"], 550_000);
    // The partner sees only their own.
    let gb = groups(&t, &p.b).await;
    assert_eq!(gb.len(), 1);
    assert_eq!(gb[0]["rows"][0]["txn_id"], "gx-partner");
}

#[tokio::test]
async fn three_days_make_two_groups() {
    let t = app().await;
    let p = pair(&t).await;
    for (id, day) in [("g1", D), ("g2", D1), ("g3", D2)] {
        txn(&t, &p.a_id, id, day, 100_000, "dates", false).await;
    }
    // Older than the 60 days looked back: not offered.
    txn(&t, &p.a_id, "g-old", "2026-10-01", 100_000, "dates", false).await;
    let g = groups(&t, &p.a).await;
    let days: Vec<(String, String)> =
        g.iter().map(|x| (x["first_day"].as_str().unwrap().into(), x["last_day"].as_str().unwrap().into())).collect();
    assert_eq!(days, vec![(D.into(), D1.into()), (D2.into(), D2.into())]);
}

#[tokio::test]
async fn a_title_makes_one_custom_date_with_the_total() {
    let t = app().await;
    let p = pair(&t).await;
    two_days(&t, &p).await;
    let r = confirm(&t, &p.a, json!({"txn_ids": ["ga1", "ga2", "gc1"], "title": "Dinner and a film", "on": D})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["total_paise"], 650_000);
    assert_eq!(r.json["linked"], 3);
    assert!(r.json["replaced_cost_paise"].is_null());
    let hid = r.json["history_id"].as_i64().unwrap();
    assert_eq!(
        count(&t, &format!("SELECT COUNT(*) FROM joy_history h JOIN joy_activities a ON a.id = h.activity_id WHERE h.id = {hid} AND a.custom = 1 AND a.archived = 1 AND a.title = 'Dinner and a film'")).await,
        1
    );
    assert_eq!(count(&t, &format!("SELECT COUNT(*) FROM joy_history_txns WHERE history_id = {hid}")).await, 3);
    assert_eq!(count(&t, "SELECT COUNT(*) FROM transactions WHERE txn_id IN ('ga1','ga2','gc1') AND category = 'dates' AND category_locked = 1").await, 3);
    assert!(groups(&t, &p.a).await.is_empty());
    let spent = joy::jar::db::spent_in_month(&t.db, &p.couple, "2026-12", 330).await.unwrap();
    assert_eq!(spent, 650_000);
}

#[tokio::test]
async fn an_existing_kept_date_that_day_is_used() {
    let t = app().await;
    let p = pair(&t).await;
    two_days(&t, &p).await;
    let hid = keep(&t, &p.b, "Picnic in the park", D, "2000").await;
    let g = groups(&t, &p.a).await;
    assert_eq!(g[0]["dates"].as_array().unwrap().len(), 1, "{g:?}");
    assert_eq!(g[0]["dates"][0]["history_id"], hid);
    assert_eq!(g[0]["dates"][0]["title"], "Picnic in the park");
    assert_eq!(g[0]["dates"][0]["day"], D);
    // The cost typed for it, which a confirm replaces (F-I14).
    assert_eq!(g[0]["dates"][0]["typed_cost_paise"], 200_000);
    let slips = count(&t, "SELECT COUNT(*) FROM joy_activities").await;
    let r = confirm(&t, &p.a, json!({"txn_ids": ["ga1", "ga2"], "history_id": hid})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["history_id"], hid);
    assert_eq!(r.json["total_paise"], 550_000);
    assert_eq!(r.json["replaced_cost_paise"], 200_000);
    assert_eq!(count(&t, "SELECT COUNT(*) FROM joy_activities").await, slips, "no new slip");
    assert_eq!(count(&t, &format!("SELECT actual_cost FROM joy_history WHERE id = {hid}")).await, 550_000);
}

#[tokio::test]
async fn an_advance_can_join_the_payments_already_on_a_later_date() {
    let t = app().await;
    let p = pair(&t).await;
    let hid = keep(&t, &p.b, "Dinner and a stay", D, "").await;
    txn(&t, &p.a_id, "meal", D, 150_000, "dates", false).await;
    assert_eq!(confirm(&t, &p.a, json!({"txn_ids": ["meal"], "history_id": hid})).await.status, StatusCode::OK);
    txn(&t, &p.a_id, "booking", "2026-11-21", 401_223, "dates", true).await;
    let g = groups(&t, &p.a).await;
    assert_eq!(g[0]["dates"], json!([]));
    assert_eq!(g[0]["other_dates"], json!([{"history_id": hid, "day": D, "title": "Dinner and a stay", "typed_cost_paise": null}]));
    let r = confirm(&t, &p.a, json!({"txn_ids": ["booking"], "history_id": hid})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["total_paise"], 551_223);
    assert_eq!(r.json["linked"], 1);
    assert_eq!(count(&t, "SELECT COUNT(*) FROM joy_history").await, 1);
    assert_eq!(count(&t, "SELECT COUNT(*) FROM transactions WHERE txn_id = 'booking' AND occurred_on = '2026-11-21'").await, 1);
    assert!(groups(&t, &p.a).await.is_empty());
}

#[tokio::test]
async fn other_dates_respect_the_link_window_for_each_payment_day() {
    let t = app().await;
    let p = pair(&t).await;
    txn(&t, &p.a_id, "day1", "2026-11-05", 10_000, "dates", true).await;
    txn(&t, &p.a_id, "day2", "2026-11-06", 20_000, "dates", true).await;
    keep(&t, &p.a, "Too early", "2026-11-01", "").await;
    keep(&t, &p.a, "First only", "2026-11-02", "").await;
    keep(&t, &p.a, "Same day", "2026-11-05", "").await;
    keep(&t, &p.a, "Both", D, "300").await;
    keep(&t, &p.a, "Last only", D1, "").await;
    keep(&t, &p.a, "Too late", D2, "").await;
    let g = groups(&t, &p.a).await;
    assert_eq!(g[0]["dates"][0]["title"], "Same day");
    let others = g[0]["other_dates"].as_array().unwrap();
    assert_eq!(others.len(), 3);
    assert_eq!(others[0]["only_for_day"], "2026-11-05");
    assert_eq!(others[1]["typed_cost_paise"], 30_000);
    assert!(others[1].get("only_for_day").is_none());
    assert_eq!(others[2]["only_for_day"], "2026-11-06");
}

#[tokio::test]
async fn a_repeat_on_a_kept_date_changes_nothing() {
    let t = app().await;
    let p = pair(&t).await;
    two_days(&t, &p).await;
    let hid = keep(&t, &p.a, "Walk by the lake", D, "").await;
    let body = json!({"txn_ids": ["ga1", "ga2"], "history_id": hid});
    assert_eq!(confirm(&t, &p.a, body.clone()).await.status, StatusCode::OK);
    let again = confirm(&t, &p.a, body).await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.text);
    assert_eq!(again.json["total_paise"], 550_000);
    assert!(again.json["replaced_cost_paise"].is_null());
    assert_eq!(again.json["linked"], 0, "nothing newly linked");
    assert_eq!(count(&t, &format!("SELECT COUNT(*) FROM joy_history_txns WHERE history_id = {hid}")).await, 2);
}

#[tokio::test]
async fn a_sealed_surprise_is_never_offered_and_confirm_is_refused() {
    let t = app().await;
    let p = pair(&t).await;
    two_days(&t, &p).await;
    // B keeps a surprise sealed for A on D (B is slot 1; noon IST on D).
    t.exec(&format!(
        "INSERT INTO joy_activities (couple_id, title, setting, duration, archived, custom) VALUES ('{}', 'Secret supper', 'local', 'short', 1, 1)",
        p.couple
    ))
    .await;
    let slip = count(&t, "SELECT id FROM joy_activities WHERE title = 'Secret supper'").await;
    t.exec(&format!(
        "INSERT INTO joy_history (couple_id, activity_id, picked_at, outcome, drawn_by, surprise, revealed)
         VALUES ('{}', {slip}, CAST(strftime('%s', '{D} 06:30:00') AS INTEGER), 'did_it', 1, 1, 0)",
        p.couple
    ))
    .await;
    let hid = count(&t, &format!("SELECT id FROM joy_history WHERE activity_id = {slip}")).await;
    txn(&t, &p.a_id, "early", "2026-11-21", 10_000, "dates", true).await;
    let g = groups(&t, &p.a).await;
    assert_eq!(g[0]["other_dates"], json!([]));
    assert_eq!(g[1]["dates"], json!([]));
    assert!(!serde_json::to_string(&g).unwrap().contains("Secret supper"));
    // B planned it: B sees it on their own payments' day.
    txn(&t, &p.b_id, "gb1", D, 50_000, "dates", false).await;
    assert_eq!(groups(&t, &p.b).await[0]["dates"][0]["history_id"], hid);
    let r = confirm(&t, &p.a, json!({"txn_ids": ["ga1", "ga2"], "history_id": hid})).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN, "{}", r.text);
    assert!(!r.text.contains("Secret supper"));
    assert_eq!(count(&t, "SELECT COUNT(*) FROM joy_history_txns").await, 0);
    assert_eq!(count(&t, "SELECT COUNT(*) FROM transactions WHERE category_locked = 1").await, 0);
}

#[tokio::test]
async fn a_partners_payment_is_404_and_nothing_changes() {
    let t = app().await;
    let p = pair(&t).await;
    two_days(&t, &p).await;
    txn(&t, &p.b_id, "gb1", D, 70_000, "dates", false).await;
    let slips = count(&t, "SELECT COUNT(*) FROM joy_activities").await;
    let r = confirm(&t, &p.a, json!({"txn_ids": ["ga1", "gb1"], "title": "Ours", "on": D})).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND, "{}", r.text);
    assert_eq!(count(&t, "SELECT COUNT(*) FROM joy_activities").await, slips);
    assert_eq!(count(&t, "SELECT COUNT(*) FROM joy_history_txns").await, 0);
    // Skipping it is the same 404.
    let s = post_as(&t, "/api/dates/groups/skip", &p.a, json!({"txn_ids": ["gb1"]})).await;
    assert_eq!(s.status, StatusCode::NOT_FOUND, "{}", s.text);
    assert_eq!(count(&t, "SELECT COUNT(*) FROM date_group_skips").await, 0);
}

#[tokio::test]
async fn confirm_is_all_or_nothing() {
    let t = app().await;
    let p = pair(&t).await;
    two_days(&t, &p).await;
    // ga2 already pays for another date.
    let other = keep(&t, &p.a, "Earlier walk", D1, "").await;
    assert_eq!(confirm(&t, &p.a, json!({"txn_ids": ["ga2"], "history_id": other})).await.status, StatusCode::OK);
    let slips = count(&t, "SELECT COUNT(*) FROM joy_activities").await;
    let r = confirm(&t, &p.a, json!({"txn_ids": ["ga1", "gc1", "ga2"], "title": "Ours", "on": D})).await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{}", r.text);
    assert_eq!(count(&t, "SELECT COUNT(*) FROM joy_activities").await, slips, "no slip");
    assert_eq!(count(&t, "SELECT COUNT(*) FROM joy_history_txns").await, 1, "only the earlier link");
    assert_eq!(count(&t, "SELECT COUNT(*) FROM transactions WHERE txn_id = 'gc1' AND category = 'food' AND category_locked = 0").await, 1);
    assert_eq!(count(&t, "SELECT COUNT(*) FROM transactions WHERE txn_id = 'ga1' AND category_locked = 0").await, 1);
}

#[tokio::test]
async fn the_same_key_confirms_once() {
    let t = app().await;
    let p = pair(&t).await;
    two_days(&t, &p).await;
    let body = json!({"txn_ids": ["ga1", "ga2"], "title": "Ours", "on": D});
    let first = confirm_keyed(&t, &p.a, "k-one", body.clone()).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let again = confirm_keyed(&t, &p.a, "k-one", body.clone()).await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.text);
    assert_eq!(again.json, first.json);
    assert_eq!(count(&t, &format!("SELECT COUNT(*) FROM joy_history WHERE couple_id = '{}'", p.couple)).await, 1);
    let third = confirm_keyed(&t, &p.a, "k-two", body).await;
    assert_eq!(third.status, StatusCode::CONFLICT, "{}", third.text);
    assert_eq!(count(&t, &format!("SELECT COUNT(*) FROM joy_history WHERE couple_id = '{}'", p.couple)).await, 1);
}

#[tokio::test]
async fn a_payment_too_far_from_the_date_is_refused() {
    let t = app().await;
    let p = pair(&t).await;
    two_days(&t, &p).await;
    txn(&t, &p.a_id, "g-early", "2026-11-01", 100_000, "dates", false).await;
    let r = confirm(&t, &p.a, json!({"txn_ids": ["ga1", "g-early"], "title": "Ours", "on": D})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.text);
    assert_eq!(r.json["message"], "That payment is too far from the date's day.");
    assert_eq!(count(&t, "SELECT COUNT(*) FROM joy_history_txns").await, 0);
}

#[tokio::test]
async fn a_bad_body_is_refused() {
    let t = app().await;
    let p = pair(&t).await;
    two_days(&t, &p).await;
    let hid = keep(&t, &p.a, "Walk", D, "").await;
    for body in [
        json!({"txn_ids": ["ga1"]}),
        json!({"txn_ids": ["ga1"], "history_id": hid, "title": "Both", "on": D}),
        json!({"txn_ids": [], "history_id": hid}),
        json!({"txn_ids": ["ga1", "ga1"], "title": "Twice", "on": D}),
        json!({"txn_ids": ["ga1"], "title": " ", "on": D}),
        json!({"txn_ids": ["ga1"], "title": "x".repeat(81), "on": D}),
        json!({"txn_ids": ["ga1"], "title": "Later", "on": "2026-12-11"}),
        json!({"txn_ids": ["ga1"], "title": "Never", "on": "1999-12-31"}),
        json!({"txn_ids": ["ga1"], "title": "No day"}),
        json!({"txn_ids": ["ga1"], "title": "Far", "on": D, "place": "y".repeat(81)}),
    ] {
        let r = confirm(&t, &p.a, body.clone()).await;
        assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{body}: {}", r.text);
    }
    // A confirm always carries a payment (ruling T3-c1): a title alone makes no slip.
    let slips = count(&t, "SELECT COUNT(*) FROM joy_activities").await;
    let r = confirm(&t, &p.a, json!({"txn_ids": [], "title": "Nothing paid", "on": D})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.text);
    assert_eq!(count(&t, "SELECT COUNT(*) FROM joy_activities").await, slips, "no slip");
    // A date that isn't ours, or was cancelled, is not found.
    assert_eq!(confirm(&t, &p.a, json!({"txn_ids": ["ga1"], "history_id": 999_999})).await.status, StatusCode::NOT_FOUND);
    t.exec(&format!("UPDATE joy_history SET outcome = 'cancelled' WHERE id = {hid}")).await;
    assert_eq!(confirm(&t, &p.a, json!({"txn_ids": ["ga1"], "history_id": hid})).await.status, StatusCode::NOT_FOUND);
    assert_eq!(count(&t, "SELECT COUNT(*) FROM joy_history_txns").await, 0);
}

#[tokio::test]
async fn not_one_date_stops_asking() {
    let t = app().await;
    let p = pair(&t).await;
    two_days(&t, &p).await;
    let r = post_as(&t, "/api/dates/groups/skip", &p.a, json!({"txn_ids": ["ga1", "ga2"]})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["skipped"], 2);
    assert!(groups(&t, &p.a).await.is_empty());
    let e = get_as(&t, "/api/export", &p.a).await;
    assert_eq!(e.status, StatusCode::OK, "{}", e.text);
    let skips = e.json["data"]["date_group_skips"].as_array().unwrap();
    assert_eq!(skips.len(), 2);
    // A skipped card row is not offered again either.
    txn(&t, &p.a_id, "ga3", D2, 100_000, "dates", false).await;
    txn(&t, &p.a_id, "gc3", D2, 30_000, "food", true).await;
    assert_eq!(post_as(&t, "/api/dates/groups/skip", &p.a, json!({"txn_ids": ["gc3"]})).await.status, StatusCode::OK);
    let g = groups(&t, &p.a).await;
    assert_eq!(g.len(), 1);
    assert!(g[0]["card_rows"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn a_cancelled_date_is_not_offered() {
    let t = app().await;
    let p = pair(&t).await;
    two_days(&t, &p).await;
    let hid = keep(&t, &p.a, "Rained off", D, "").await;
    t.exec(&format!("UPDATE joy_history SET outcome = 'cancelled' WHERE id = {hid}")).await;
    let g = groups(&t, &p.a).await;
    assert!(g[0]["dates"].as_array().unwrap().is_empty(), "{g:?}");
}

/// A payment counts in the calendar month it was paid, whatever pay period that falls in, so a group
/// on 30 Nov lands in November's Dates spending.
#[tokio::test]
async fn a_group_on_the_last_of_the_month_counts_in_that_month() {
    let t = app().await;
    let p = pair(&t).await;
    txn(&t, &p.a_id, "gn1", "2026-11-30", 300_000, "dates", false).await;
    let r = confirm(&t, &p.a, json!({"txn_ids": ["gn1"], "title": "End of the month", "on": "2026-11-30"})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(joy::jar::db::spent_in_month(&t.db, &p.couple, "2026-11", 330).await.unwrap(), 300_000);
    assert_eq!(joy::jar::db::spent_in_month(&t.db, &p.couple, "2026-12", 330).await.unwrap(), 0);
}

#[tokio::test]
async fn without_dates_groups_answer_no_server_error() {
    let t = app().await;
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let s = t.sign_up(&format!("grpsolo{n}")).await;
    let r = get_as(&t, "/api/dates/groups", &s.token).await;
    assert!(r.status.is_client_error(), "{}", r.text);
}

/// A card spend typed by hand (`source = 'manual'`, locked, filed `category`), as the Transactions
/// add form makes it.
async fn hand_card_row(t: &TestApp, user: &str, id: &str, day: &str, paise: i64, category: &str) {
    t.exec(&format!(
        "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, card_id, source, dedupe_key, category_locked)
         VALUES ('{id}', '{user}', '{day}', 'debit', {paise}, 'CAFE EXAMPLE', '{category}', 'card-{user}', 'manual', 'manual:{id}', 1)"
    ))
    .await;
}

#[tokio::test]
async fn a_hand_card_row_and_its_bank_text_are_never_both_linked() {
    let t = app().await;
    let p = pair(&t).await;
    // Typed by hand on D as Dates; the bank's text for the same spend arrives filed food.
    hand_card_row(&t, &p.a_id, "gh1", D, 120_000, "dates").await;
    txn(&t, &p.a_id, "gt1", D, 120_000, "food", true).await;
    let g = groups(&t, &p.a).await;
    assert_eq!(g.len(), 1, "{g:?}");
    assert_eq!(g[0]["rows"][0]["txn_id"], "gh1");
    assert_eq!(g[0]["rows"][0]["twin_of"], "gt1");
    assert_eq!(g[0]["card_rows"][0]["txn_id"], "gt1");
    assert_eq!(g[0]["card_rows"][0]["twin_of"], "gh1");
    assert_eq!(g[0]["total_paise"], 120_000);

    // Both ticked: refused, nothing made.
    let slips = count(&t, "SELECT COUNT(*) FROM joy_activities").await;
    let r = confirm(&t, &p.a, json!({"txn_ids": ["gh1", "gt1"], "title": "Lunch", "on": D})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.text);
    assert!(r.text.contains("Tick only one"), "{}", r.text);
    assert_eq!(count(&t, "SELECT COUNT(*) FROM joy_activities").await, slips, "no slip");
    assert_eq!(count(&t, "SELECT COUNT(*) FROM joy_history_txns WHERE txn_id IN ('gh1','gt1')").await, 0);

    // One of them: fine. Its twin is then refused on the same date, so the cost is never doubled.
    let r = confirm(&t, &p.a, json!({"txn_ids": ["gh1"], "title": "Lunch", "on": D})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let hid = r.json["history_id"].as_i64().unwrap();
    let r = confirm(&t, &p.a, json!({"txn_ids": ["gt1"], "history_id": hid})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.text);
    assert_eq!(count(&t, &format!("SELECT actual_cost FROM joy_history WHERE id = {hid}")).await, 120_000);
}

#[tokio::test]
async fn twins_among_the_dates_rows_count_once_and_two_bank_texts_are_two_payments() {
    let t = app().await;
    let p = pair(&t).await;
    // The bank text was filed Dates too (a learned payee): both are Dates rows.
    hand_card_row(&t, &p.a_id, "gh2", D, 80_000, "dates").await;
    txn(&t, &p.a_id, "gt2", D, 80_000, "dates", true).await;
    // Two bank texts of one amount on one card are two payments, not twins.
    txn(&t, &p.a_id, "gt3", D1, 30_000, "dates", true).await;
    txn(&t, &p.a_id, "gt4", D1, 30_000, "dates", true).await;
    let g = groups(&t, &p.a).await;
    assert_eq!(g.len(), 1, "{g:?}");
    let rows = g[0]["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 4);
    let twin = |id: &str| rows.iter().find(|r| r["txn_id"] == id).unwrap().get("twin_of").cloned();
    assert_eq!(twin("gh2"), Some(json!("gt2")));
    assert_eq!(twin("gt2"), Some(json!("gh2")));
    assert_eq!(twin("gt3"), None);
    assert_eq!(twin("gt4"), None);
    assert_eq!(g[0]["total_paise"], 80_000 + 30_000 + 30_000);
    let r = confirm(&t, &p.a, json!({"txn_ids": ["gt2", "gt3", "gt4"], "title": "Day out", "on": D})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["total_paise"], 140_000);
}

/// S5-R2 (PF-I5): dates are paid from HDFC or a card. A Kotak row filed Dates (a Kotak date is a
/// savings dip, O-4) is never offered as one date, and a confirm naming it is refused, so it is
/// never counted in both Dates and Savings.
#[tokio::test]
async fn a_reserve_row_filed_dates_is_never_a_date() {
    let t = app().await;
    let p = pair(&t).await;
    two_days(&t, &p).await;
    let u = &p.a_id;
    t.exec(&format!("INSERT INTO accounts (account_id, user_id, name, kind, role) VALUES ('kotak-{u}', '{u}', 'Kotak', 'bank', 'reserve')")).await;
    t.exec(&format!(
        "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, account_id, source, dedupe_key)
         VALUES ('gk1', '{u}', '{D}', 'debit', 238000, 'Merchant A', 'dates', 'kotak-{u}', 'sms', 'k-gk1')"
    ))
    .await;
    let g = groups(&t, &p.a).await;
    assert_eq!(g.len(), 1, "{g:?}");
    let ids: Vec<&str> = g[0]["rows"].as_array().unwrap().iter().map(|r| r["txn_id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["ga1", "ga2"], "the Kotak row is left out");
    let r = confirm(&t, &p.a, json!({"txn_ids": ["ga1", "gk1"], "title": "Dinner", "on": D})).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND, "{}", r.text);
    assert_eq!(count(&t, "SELECT COUNT(*) FROM joy_history_txns WHERE txn_id IN ('ga1', 'gk1')").await, 0, "all or nothing");
}

/// What the Dates pot says is spent (`spending.dates.spent_paise` of the money summary).
async fn dates_spent(t: &TestApp, token: &str) -> i64 {
    let r = get_as(t, "/api/dashboard/summary", token).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json["spending"]["dates"]["spent_paise"].as_i64().unwrap_or_else(|| panic!("no Dates pot: {}", r.json["spending"]))
}

/// Final fix, the owner's December in made-up figures: a kept date whose payments are linked, then
/// payments filed Dates on two days in a row that "Was this one date?" still asks about. They are
/// date spending now (before, they were counted in Myself and not in Dates), and answering the
/// question leaves the figure where it was. A reserve debit filed Dates (a savings dip), the
/// partner's payments and a cost typed on a payment's day are never counted twice.
#[tokio::test]
async fn the_dates_pot_counts_dates_payments_still_waiting_for_a_date() {
    let t = app().await;
    let p = pair(&t).await;
    t.exec(&format!("INSERT INTO joy_settings (couple_id, key, value) VALUES ('{}', 'monthly_budget', '1600000')", p.couple)).await;
    t.exec(&format!("INSERT INTO accounts (account_id, user_id, name, kind, role) VALUES ('res-{0}', '{0}', 'Example Savings', 'bank', 'reserve')", p.a_id)).await;
    // 3 Dec: a kept date, its two payments linked.
    txn(&t, &p.a_id, "w-k1", "2026-12-03", 63_000, "dates", false).await;
    txn(&t, &p.a_id, "w-k2", "2026-12-03", 36_400, "date_travel", false).await;
    let kept = keep(&t, &p.a, "Kept with payments", "2026-12-03", "").await;
    assert_eq!(confirm(&t, &p.a, json!({"txn_ids": ["w-k1", "w-k2"], "history_id": kept})).await.status, StatusCode::OK);
    assert_eq!(dates_spent(&t, &p.a).await, 99_400);
    // 5–6 Dec: payments no date has yet, on the bank and a card.
    txn(&t, &p.a_id, "w-1", D, 600, "dates", false).await;
    txn(&t, &p.a_id, "w-2", D, 12_000, "date_travel", false).await;
    txn(&t, &p.a_id, "w-3", D1, 338_410, "dates", true).await;
    // Not counted: a reserve debit filed Dates, the partner's own, a payment from another month.
    t.exec(&format!(
        "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, category, account_id, source, dedupe_key)
         VALUES ('w-res', '{0}', '{D}', 'debit', 50000, 'dates', 'res-{0}', 'sms', 'k-w-res')",
        p.a_id
    ))
    .await;
    txn(&t, &p.b_id, "w-partner", D, 70_000, "dates", false).await;
    txn(&t, &p.a_id, "w-nov", "2026-11-29", 80_000, "dates", false).await;
    assert_eq!(dates_spent(&t, &p.a).await, 99_400 + 600 + 12_000 + 338_410);
    // 9 Dec: a date kept with a cost typed by hand, and its ₹500 payment not yet on it: once.
    keep(&t, &p.a, "Typed by hand", "2026-12-09", "500").await;
    txn(&t, &p.a_id, "w-typed", "2026-12-09", 50_000, "dates", false).await;
    let waiting = dates_spent(&t, &p.a).await;
    assert_eq!(waiting, 99_400 + 600 + 12_000 + 338_410 + 50_000);
    // "Was this one date?" answered: the payments go on the kept date, and the pot stays put.
    let r = confirm(&t, &p.a, json!({"txn_ids": ["w-1", "w-2", "w-3"], "history_id": kept})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(dates_spent(&t, &p.a).await, waiting);
}

/// 22 Dec: a stay paid on 28 Nov, before the pay period, linked to a December date. It is November's
/// money: neither December's Dates pot nor personal money moves, and the date shows its whole cost.
#[tokio::test]
async fn linking_a_payment_from_before_the_pay_period_leaves_personal_money_alone() {
    let t = app().await;
    let p = pair(&t).await;
    t.exec(&format!("INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at) VALUES ('gp-{0}', '{0}', 'Salary', 7486700, 30, 'acc-{0}', '2026-01-01T00:00:00Z')", p.a_id)).await;
    t.exec(&format!("INSERT INTO joy_settings (couple_id, key, value) VALUES ('{}', 'monthly_budget', '1600000')", p.couple)).await;
    t.exec(&format!("DELETE FROM cards WHERE user_id = '{}'", p.a_id)).await;
    let acc = format!("acc-{}", p.a_id);
    txn(&t, &p.a_id, "gp-shop", D, 500_000, "shopping", false).await;
    txn(&t, &p.a_id, "gp-dinner", D, 100_000, "dates", false).await;
    txn(&t, &p.a_id, "gp-stay", "2026-11-28", 401_223, "dates", false).await;
    let spending = async || {
        let r = get_as(&t, "/api/dashboard/summary", &p.a).await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.text);
        (r.json["spending"]["personal_left_paise"].as_i64().unwrap(), r.json["spending"]["dates"]["spent_paise"].as_i64().unwrap())
    };
    let before = spending().await;
    let r = confirm(&t, &p.a, json!({"txn_ids": ["gp-dinner"], "title": "A stay", "on": D})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(spending().await, before, "{acc}: a payment of this period moves nothing");
    let id = r.json["history_id"].as_i64().unwrap();
    let r = confirm(&t, &p.a, json!({"txn_ids": ["gp-stay"], "history_id": id})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let after = spending().await;
    assert!(before.0 > 0);
    assert_eq!(after, before);
    let cost = t.scalar(&format!("SELECT actual_cost FROM joy_history WHERE id = {id}")).await;
    assert_eq!(cost, 501_223);
    let month = async |m: &str| joy::jar::db::spent_in_month(&t.db, &p.couple, m, 330).await.unwrap();
    assert_eq!((month("2026-11").await, month("2026-12").await), (401_223, 100_000));
}
