//! The Bills page through the API: repeating payments spotted in the debits (`/api/bills/suggestions`:
//! add as a fixed payment, "not a subscription", bring them back) and the page's figures
//! (`/api/bills/overview`: due in 30 days, this week, saving up for, the weeks).

use axum::http::{Method, StatusCode};
use serde_json::{json, Value};
use time::macros::datetime;

use crate::common::{app_with, Res, Session, TestApp, COUNTER, real_person};

async fn app() -> TestApp {
    // 5 Nov 2026, 10:00 in India.
    app_with(|s| s.at(datetime!(2026-11-05 04:30:00 UTC)), |_| axum::Router::new()).await
}

async fn person(t: &TestApp) -> Session {
    real_person(t, "bills").await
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

async fn debit(t: &TestApp, s: &Session, on: &str, merchant: &str, paise: i64, category: &str) {
    card_debit(t, s, on, merchant, paise, category, None).await;
}

async fn card_debit(t: &TestApp, s: &Session, on: &str, merchant: &str, paise: i64, category: &str, card: Option<&str>) {
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let card = card.map_or("NULL".to_string(), |c| format!("'{c}'"));
    t.exec(&format!(
        "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, card_id, source, dedupe_key)
         VALUES ('t{n}', '{}', '{on}', 'debit', {paise}, '{merchant}', '{category}', {card}, 'sms', 'k{n}')",
        s.user_id
    ))
    .await;
}

async fn netflix(t: &TestApp, s: &Session) {
    for on in ["2026-08-04", "2026-09-04", "2026-10-04"] {
        debit(t, s, on, "NETFLIX.COM", 64_900, "entertainment").await;
    }
}

async fn spotted(t: &TestApp, s: &Session) -> Value {
    let r = get_as(t, s, "/api/bills/suggestions").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json
}

fn merchants(v: &Value) -> Vec<String> {
    v["spotted"].as_array().unwrap().iter().map(|x| x["merchant"].as_str().unwrap().to_string()).collect()
}

#[tokio::test]
async fn a_repeating_payment_is_spotted_and_added_as_a_fixed_payment() {
    let t = app().await;
    let me = person(&t).await;
    netflix(&t, &me).await;
    // A transfer repeating every month is never a subscription.
    for on in ["2026-08-01", "2026-09-01", "2026-10-01"] {
        debit(&t, &me, on, "RD Kotak", 200_000, "transfer").await;
    }
    let s = spotted(&t, &me).await;
    assert_eq!(merchants(&s), ["netflix com"]);
    let n = &s["spotted"][0];
    assert_eq!((n["every"].as_str(), n["amount_paise"].as_i64(), n["day"].as_i64(), n["times"].as_i64()), (Some("monthly"), Some(64_900), Some(4), Some(3)));
    assert_eq!(n["note"], "₹649 every month, seen 3 times");
    assert_eq!(s["dismissed"], 0);

    // Someone else's debits are theirs alone.
    let other = person(&t).await;
    assert!(merchants(&spotted(&t, &other).await).is_empty());

    let id = ok(&t, &me, "/api/bills/suggestions/add", json!({"merchant": "netflix com"})).await["id"].as_str().unwrap().to_string();
    let list = get_as(&t, &me, "/api/plan/commitment/list").await.json;
    let c = list.as_array().unwrap().iter().find(|c| c["commitment_id"] == id.as_str()).expect("the new fixed payment");
    assert_eq!((c["label"].as_str(), c["amount_paise"].as_i64(), c["day_of_month"].as_i64()), (Some("NETFLIX.COM"), Some(64_900), Some(4)));
    // Filed as the debits are, so a card's paydown (by category) lines up; a want.
    assert_eq!((c["frequency"].as_str(), c["category"].as_str(), c["bucket"].as_str(), c["card_id"].as_str()), (Some("monthly"), Some("entertainment"), Some("wants"), None));
    assert!(merchants(&spotted(&t, &me).await).is_empty(), "a fixed payment now");

    // Nothing spotted under that name any more: 404.
    assert_eq!(post_as(&t, &me, "/api/bills/suggestions/add", json!({"merchant": "netflix com"})).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn not_a_subscription_until_brought_back() {
    let t = app().await;
    let me = person(&t).await;
    netflix(&t, &me).await;
    ok(&t, &me, "/api/bills/suggestions/dismiss", json!({"merchant": "Netflix.com"})).await;
    let s = spotted(&t, &me).await;
    assert!(merchants(&s).is_empty());
    assert_eq!(s["dismissed"], 1);
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM dismissed_recurring WHERE user_id = '{}' AND merchant = 'netflix com'", me.user_id)).await, 1);
    assert_eq!(post_as(&t, &me, "/api/bills/suggestions/dismiss", json!({"merchant": " .. "})).await.status, StatusCode::BAD_REQUEST);

    let r = ok(&t, &me, "/api/bills/suggestions/restore", json!({})).await;
    assert_eq!(r["restored"], 1);
    assert_eq!(merchants(&spotted(&t, &me).await), ["netflix com"]);
}

#[tokio::test]
async fn the_overview_is_the_servers_figures_for_the_next_thirty_days() {
    let t = app().await;
    let me = person(&t).await;
    ok(&t, &me, "/api/plan/commitment/create", json!({"label": "Rent", "amount_paise": 1_500_000, "day_of_month": 7, "category": "rent"})).await;
    let perfume = ok(&t, &me, "/api/plan/commitment/create",
        json!({"label": "Perfume", "amount_paise": 400_000, "day_of_month": 20, "category": "shopping", "frequency": "monthly", "every_months": 4, "first_month": "2026-11"})).await["id"]
        .as_str()
        .unwrap()
        .to_string();
    let r = get_as(&t, &me, "/api/bills/overview").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let o = r.json;
    assert_eq!(o["due_paise"], 1_900_000);
    assert_eq!(o["due_note"], "2 bills across 2 weeks");
    assert_eq!((o["week_paise"].as_i64(), o["week_note"].as_str()), (Some(1_500_000), Some("Rent on 7 Nov")));
    let weeks: Vec<&str> = o["weeks"].as_array().unwrap().iter().map(|w| w["label"].as_str().unwrap()).collect();
    assert_eq!(weeks, ["This week", "Week of 19 Nov"]);
    let p = &o["weeks"][1]["bills"][0];
    assert_eq!((p["bill"]["commitment_id"].as_str(), p["put_off"].as_str()), (Some(perfume.as_str()), Some("Not in November")));
    assert_eq!(o["funds"].as_array().unwrap().len(), 1, "the perfume is saved up for");

    // Put off from the list: it leaves the 30 days.
    ok(&t, &me, "/api/plan/commitment/put-off", json!({"id": perfume})).await;
    let o = get_as(&t, &me, "/api/bills/overview").await.json;
    assert_eq!(o["due_paise"], 1_500_000);
}

/// I1: Netflix charged to the card every month becomes a payment the card pays, in the swipes'
/// category, so this month's swipe is the payment and not Myself spending as well.
#[tokio::test]
async fn a_card_charged_subscription_becomes_a_card_paid_payment_counted_once() {
    let t = app().await;
    let me = person(&t).await;
    let p = format!("b{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    t.exec(&format!(
        "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, balance_as_of, balance_source)
         VALUES ('{p}hdfc', '{u}', 'HDFC', 'bank', 5000000, 5000000, 'spending', '2026-10-01T00:00:00Z', 'typed');
         INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at)
         VALUES ('{p}pay', '{u}', 'Salary', 20000000, 1, '{p}hdfc', '2026-01-01T00:00:00Z');
         INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color, statement_day, due_day, pay_from_account_id)
         VALUES ('{p}visa', '{u}', 'Visa', 'HDFC', 0, 0, 20, 8, '{p}hdfc');
         INSERT INTO card_snapshots (snapshot_id, card_id, total_due_paise, outstanding_paise, unbilled_spent_paise, unbilled_credit_paise, created_at, is_starting)
         VALUES ('{p}s1', '{p}visa', 0, 0, 0, 0, '2026-11-01T04:00:00Z', 1),
                ('{p}s2', '{p}visa', 0, 64900, 64900, 0, '2026-11-04T12:00:00Z', 0)",
        u = me.user_id
    ))
    .await;
    let card = format!("{p}visa");
    for on in ["2026-08-03", "2026-09-03", "2026-10-03", "2026-11-03"] {
        card_debit(&t, &me, on, "NETFLIX.COM", 64_900, "entertainment", Some(&card)).await;
    }
    let s = spotted(&t, &me).await;
    assert_eq!((s["spotted"][0]["card_id"].as_str(), s["spotted"][0]["by_hand"].clone()), (Some(card.as_str()), Value::Null), "{s}");

    let planned_paid = |t: TestApp, me_id: String| async move {
        let mut conn = t.db.acquire().await.unwrap();
        let input = joy::db::money::load_input(&mut conn, &me_id, time::macros::date!(2026 - 11 - 05), 330).await.unwrap_or_else(|e| panic!("{}", e.1));
        input.cards.iter().find(|c| c.card_id.ends_with("visa")).map(|c| c.planned_paid).unwrap()
    };
    assert_eq!(planned_paid(t.clone(), me.user_id.clone()).await, 0, "before: the swipe is Myself spending");
    let id = ok(&t, &me, "/api/bills/suggestions/add", json!({"merchant": "netflix com"})).await["id"].as_str().unwrap().to_string();
    let list = get_as(&t, &me, "/api/plan/commitment/list").await.json;
    let c = list.as_array().unwrap().iter().find(|c| c["commitment_id"] == id.as_str()).unwrap();
    assert_eq!((c["card_id"].as_str(), c["account_id"].as_str(), c["category"].as_str()), (Some(card.as_str()), Some(format!("{p}hdfc").as_str()), Some("entertainment")));
    assert_eq!(planned_paid(t.clone(), me.user_id.clone()).await, 64_900, "after: the swipe is the payment, counted once");
}

#[tokio::test]
async fn a_yearly_card_charge_must_be_added_by_hand() {
    let t = app().await;
    let me = person(&t).await;
    let p = format!("y{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    t.exec(&format!(
        "INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color) VALUES ('{p}visa', '{u}', 'Visa', 'HDFC', 0, 0)",
        u = me.user_id
    ))
    .await;
    for on in ["2025-11-01", "2026-11-01"] {
        card_debit(&t, &me, on, "ADOBE", 500_000, "subscriptions", Some(&format!("{p}visa"))).await;
    }
    let s = spotted(&t, &me).await;
    assert_eq!(s["spotted"][0]["by_hand"], "Charged to a card once a year: add it by hand under Fixed payments");
    assert_eq!(post_as(&t, &me, "/api/bills/suggestions/add", json!({"merchant": "adobe"})).await.status, StatusCode::UNPROCESSABLE_ENTITY);
}

/// What leaves next, for the top of Spending: soonest first, a paid one gone.
#[tokio::test]
async fn soon_lists_the_next_two_weeks() {
    let t = app().await;
    let s = person(&t).await;
    for (id, label, day) in [("a", "Net", 9), ("b", "Rent", 7), ("c", "Later", 28)] {
        t.exec(&format!("INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, category, bucket, frequency, created_at)
            VALUES ('soon{id}{0}', '{0}', '{label}', 50000, {day}, 'bills', 'needs', 'monthly', '2026-01-01T00:00:00Z')", s.user_id)).await;
    }
    let r = get_as(&t, &s, "/api/bills/soon").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let got: Vec<(&str, &str, &str)> = r.json.as_array().unwrap().iter().map(|b| (b["date"].as_str().unwrap(), b["label"].as_str().unwrap(), b["state"].as_str().unwrap())).collect();
    assert_eq!(got, [("2026-11-07", "Rent", "upcoming"), ("2026-11-09", "Net", "upcoming")], "{}", r.text);
}
