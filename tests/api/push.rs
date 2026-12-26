//! Notifications (Stage 4): `GET /api/push`, `/api/push/subscribe`, `/api/push/unsubscribe`, and
//! the scheduled `POST /api/internal/push/run?slot=` (its own `PUSH_RUN_TOKEN`; 404 unset, 401
//! wrong). What is sent is counts only: never a name or an amount.

use std::sync::{Arc, Mutex};

use axum::http::{Method, StatusCode};
use joy::http::push::{Delivery, Message, Sender, Subscription};
use serde_json::json;
use time::{macros::datetime, OffsetDateTime};

use crate::common::{app_with, Session, TestApp, COUNTER};

/// 10 Dec 2026, 07:00 in India.
const NOW: OffsetDateTime = datetime!(2026-12-10 01:30:00 UTC);
const TOKEN: &str = "push-run-secret";

#[derive(Default)]
struct Recording {
    sent: Mutex<Vec<(String, String)>>,
}

impl Sender for Recording {
    fn send<'a>(&'a self, sub: &'a Subscription, message: &'a Message) -> std::pin::Pin<Box<dyn std::future::Future<Output = Delivery> + Send + 'a>> {
        Box::pin(async move {
            if sub.endpoint.contains("gone") {
                return Delivery::Gone;
            }
            self.sent.lock().unwrap().push((sub.endpoint.clone(), message.body.clone()));
            Delivery::Sent
        })
    }
}

async fn app(token: Option<&str>, sender: Arc<Recording>) -> TestApp {
    app_at(NOW, token, sender).await
}

async fn app_at(now: OffsetDateTime, token: Option<&str>, sender: Arc<Recording>) -> TestApp {
    let token = token.map(str::to_string);
    app_with(move |s| s.at(now).with_push(token.as_deref(), Some(sender)), |_| axum::Router::new()).await
}

async fn person(t: &TestApp) -> Session {
    t.sign_up(&format!("push{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed))).await
}

async fn subscribe(t: &TestApp, s: &Session, endpoint: &str) {
    let r = t.call(Method::POST, "/api/push/subscribe", &[("authorization", &s.bearer())], Some(json!({"endpoint": endpoint, "p256dh": "BKey-1_x", "auth": "auth-1"}))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
}

async fn run(t: &TestApp, slot: &str, bearer: Option<&str>) -> crate::common::Res {
    let auth = bearer.map(|b| format!("Bearer {b}"));
    let headers: Vec<(&str, &str)> = auth.iter().map(|a| ("authorization", a.as_str())).collect();
    t.call(Method::POST, &format!("/api/internal/push/run?slot={slot}"), &headers, None).await
}

/// A bill due today named "Secret Gym" for ₹4,321, and a bank text joy couldn't read.
async fn something_due(t: &TestApp, s: &Session) {
    let p = format!("pu{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    let sql = format!(
        "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, locked, balance_as_of, balance_source, last_4_digits) VALUES
            ('{p}hdfc', '{u}', 'HDFC', 'bank', 3500000, 3500000, 'spending', 0, '2026-12-10T00:00:00Z', 'typed', '1111');
         INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at)
            VALUES ('{p}pay', '{u}', 'Salary', 9500000, 30, '{p}hdfc', '2026-01-01T00:00:00Z');
         INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, account_id, created_at)
            VALUES ('{p}gym', '{u}', 'Secret Gym', 432100, 10, '{p}hdfc', '2026-01-01T00:00:00Z');
         INSERT INTO unrecognized_alerts (alert_id, user_id, text, received_at) VALUES ('{p}al', '{u}', 'Rs 1234 something', '2026-12-09T10:00:00Z');",
        u = s.user_id
    );
    t.exec(&sql).await;
}

#[tokio::test]
async fn run_needs_the_token() {
    let sender = Arc::new(Recording::default());
    let unset = app(None, sender.clone()).await;
    assert_eq!(run(&unset, "morning", Some(TOKEN)).await.status, StatusCode::NOT_FOUND);
    let t = app(Some(TOKEN), sender).await;
    assert_eq!(run(&t, "morning", None).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(run(&t, "morning", Some("wrong-secret")).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(run(&t, "noon", Some(TOKEN)).await.status, StatusCode::BAD_REQUEST);
    assert_eq!(run(&t, "morning", Some(TOKEN)).await.status, StatusCode::OK);
}

#[tokio::test]
async fn run_sends_counts_only() {
    let sender = Arc::new(Recording::default());
    let t = app(Some(TOKEN), sender.clone()).await;
    let a = person(&t).await;
    let quiet = person(&t).await;
    something_due(&t, &a).await;
    subscribe(&t, &a, "https://fcm.googleapis.com/fcm/send/a-phone").await;
    subscribe(&t, &quiet, "https://fcm.googleapis.com/fcm/send/quiet").await;
    let r = run(&t, "morning", Some(TOKEN)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["sent"], 1);
    let sent = sender.sent.lock().unwrap().clone();
    assert_eq!(sent.len(), 1, "one message, to the person with something to hear: {sent:?}");
    let (endpoint, body) = &sent[0];
    assert_eq!(endpoint, "https://fcm.googleapis.com/fcm/send/a-phone");
    assert_eq!(body, "Today: 1 bill. Needs you: 1 bank text to sort.");
    assert!(!body.contains("Secret") && !body.contains('₹') && !body.contains("4,321") && !body.contains("1234"));
}

#[tokio::test]
async fn gone_subscription_is_removed() {
    let sender = Arc::new(Recording::default());
    let t = app(Some(TOKEN), sender.clone()).await;
    let a = person(&t).await;
    something_due(&t, &a).await;
    subscribe(&t, &a, "https://fcm.googleapis.com/fcm/send/gone").await;
    subscribe(&t, &a, "https://fcm.googleapis.com/fcm/send/kept").await;
    let r = run(&t, "morning", Some(TOKEN)).await;
    assert_eq!((r.json["sent"].as_i64(), r.json["removed"].as_i64()), (Some(1), Some(1)), "{}", r.text);
    let left: i64 = t.scalar(&format!("SELECT COUNT(*) FROM push_subscriptions WHERE user_id = '{}'", a.user_id)).await;
    assert_eq!(left, 1);
}

#[tokio::test]
async fn partner_gets_their_own_counts() {
    let sender = Arc::new(Recording::default());
    let t = app(Some(TOKEN), sender.clone()).await;
    let a = person(&t).await;
    let b = person(&t).await;
    something_due(&t, &a).await;
    t.exec(&format!("INSERT INTO unrecognized_alerts (alert_id, user_id, text, received_at) VALUES ('b1', '{u}', 'one', '2026-12-09T10:00:00Z'), ('b2', '{u}', 'two', '2026-12-09T10:00:00Z')", u = b.user_id)).await;
    subscribe(&t, &a, "https://fcm.googleapis.com/fcm/send/a").await;
    subscribe(&t, &b, "https://fcm.googleapis.com/fcm/send/b").await;
    run(&t, "morning", Some(TOKEN)).await;
    let mut sent = sender.sent.lock().unwrap().clone();
    sent.sort();
    assert_eq!(sent, vec![("https://fcm.googleapis.com/fcm/send/a".to_string(), "Today: 1 bill. Needs you: 1 bank text to sort.".to_string()), ("https://fcm.googleapis.com/fcm/send/b".to_string(), "Needs you: 2 bank texts to sort.".to_string())]);
}

#[tokio::test]
async fn subscribe_checks_and_status_reads() {
    let sender = Arc::new(Recording::default());
    let t = app(Some(TOKEN), sender).await;
    let a = person(&t).await;
    let auth = a.bearer();
    let h = [("authorization", auth.as_str())];
    let st = t.call(Method::GET, "/api/push", &h, None).await;
    assert_eq!((st.status, st.json["subscribed"].as_bool()), (StatusCode::OK, Some(false)), "{}", st.text);
    for bad in [json!({"endpoint": "http://x", "p256dh": "k", "auth": "a"}), json!({"endpoint": "https://x", "p256dh": "bad key", "auth": "a"})] {
        assert_eq!(t.call(Method::POST, "/api/push/subscribe", &h, Some(bad)).await.status, StatusCode::BAD_REQUEST);
    }
    subscribe(&t, &a, "https://fcm.googleapis.com/fcm/send/z").await;
    assert_eq!(t.call(Method::GET, "/api/push", &h, None).await.json["subscribed"], true);
    let r = t.call(Method::POST, "/api/push/unsubscribe", &h, Some(json!({"endpoint": "https://fcm.googleapis.com/fcm/send/z"}))).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(t.call(Method::GET, "/api/push", &h, None).await.json["subscribed"], false);
}

#[tokio::test]
async fn people_and_health_join_the_digests_as_counts() {
    let sender = Arc::new(Recording::default());
    let t = app(Some(TOKEN), sender.clone()).await;
    let a = person(&t).await;
    let p = format!("pp{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    t.exec(&format!(
        "INSERT INTO people (person_id, user_id, name, every_days, last_contact_on, created_at) VALUES ('{p}a', '{u}', 'Secret Friend', 30, '2026-10-01', '2026-01-01T00:00:00Z');
         INSERT INTO person_dates (date_id, user_id, person_id, kind, month, day, created_at) VALUES ('{p}d', '{u}', '{p}a', 'birthday', 12, 10, '2026-01-01T00:00:00Z');
         INSERT INTO followups (followup_id, user_id, person_id, text, due_on, created_at) VALUES ('{p}f', '{u}', '{p}a', 'Return the hidden book', '2026-12-11', '2026-01-01T00:00:00Z');",
        u = a.user_id
    ))
    .await;
    subscribe(&t, &a, "https://fcm.googleapis.com/fcm/send/people").await;
    for slot in ["morning", "evening", "weekly"] {
        assert_eq!(run(&t, slot, Some(TOKEN)).await.status, StatusCode::OK);
    }
    let bodies: Vec<String> = sender.sent.lock().unwrap().iter().map(|(_, b)| b.clone()).collect();
    assert_eq!(
        bodies,
        vec![
            "Today: 1 birthday.".to_string(),
            "Tomorrow: 1 follow-up.".to_string(),
            "This week: 1 catch-up due, time for your weight and waist.".to_string()
        ]
    );
    assert!(bodies.iter().all(|b| !b.contains("Secret") && !b.contains("book")));
}

/// The digest's day is India's: one second before midnight there it is still the 10th (the 11th's
/// bill is tomorrow's); at midnight, 18:30 UTC, the 11th has begun and the bill is today's.
#[tokio::test]
async fn the_day_turns_at_midnight_in_india_not_utc() {
    let before = Arc::new(Recording::default());
    let t = app_at(datetime!(2026-12-10 18:29:59 UTC), Some(TOKEN), before.clone()).await;
    let a = person(&t).await;
    bill_on_the_11th(&t, &a).await;
    subscribe(&t, &a, "https://fcm.googleapis.com/fcm/send/late").await;
    run(&t, "evening", Some(TOKEN)).await;
    run(&t, "morning", Some(TOKEN)).await;
    let bodies: Vec<String> = before.sent.lock().unwrap().iter().map(|(_, b)| b.clone()).collect();
    assert_eq!(bodies, vec!["Tomorrow: 1 bill.".to_string()], "the morning of the 10th has no bill today");

    let after = Arc::new(Recording::default());
    let t = app_at(datetime!(2026-12-10 18:30:00 UTC), Some(TOKEN), after.clone()).await;
    let a = person(&t).await;
    bill_on_the_11th(&t, &a).await;
    subscribe(&t, &a, "https://fcm.googleapis.com/fcm/send/early").await;
    run(&t, "morning", Some(TOKEN)).await;
    run(&t, "evening", Some(TOKEN)).await;
    let bodies: Vec<String> = after.sent.lock().unwrap().iter().map(|(_, b)| b.clone()).collect();
    assert_eq!(bodies, vec!["Today: 1 bill.".to_string()], "on the 11th the bill is today's, and nothing is due the 12th");
}

async fn bill_on_the_11th(t: &TestApp, s: &Session) {
    let p = format!("pm{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    t.exec(&format!(
        "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, locked, balance_as_of, balance_source, last_4_digits) VALUES
            ('{p}hdfc', '{u}', 'HDFC', 'bank', 3500000, 3500000, 'spending', 0, '2026-12-10T00:00:00Z', 'typed', '2222');
         INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at)
            VALUES ('{p}pay', '{u}', 'Salary', 9500000, 30, '{p}hdfc', '2026-01-01T00:00:00Z');
         INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, account_id, created_at)
            VALUES ('{p}bill', '{u}', 'Water', 50000, 11, '{p}hdfc', '2026-01-01T00:00:00Z');",
        u = s.user_id
    ))
    .await;
}

/// A second call for the same slot on the same day sends nothing (a retried or doubled cron); the
/// next slot, or the same slot on another day, still goes. A digest no device took is given back.
#[tokio::test]
async fn the_run_sends_each_slot_once_a_day() {
    let sender = Arc::new(Recording::default());
    let t = app(Some(TOKEN), sender.clone()).await;
    let a = person(&t).await;
    something_due(&t, &a).await;
    subscribe(&t, &a, "https://fcm.googleapis.com/fcm/send/once").await;
    let first = run(&t, "morning", Some(TOKEN)).await;
    assert_eq!(first.json["sent"], 1, "{}", first.text);
    let again = run(&t, "morning", Some(TOKEN)).await;
    assert_eq!((again.status, again.json["sent"].as_i64()), (StatusCode::OK, Some(0)), "{}", again.text);
    assert_eq!(again.json["already_sent"], 1, "{}", again.text);
    assert_eq!(sender.sent.lock().unwrap().len(), 1, "the morning digest went out once");
    // Yesterday's record does not hold up today's evening; the evening is its own slot.
    t.exec(&format!("INSERT INTO push_sent (user_id, slot, day, sent_at) VALUES ('{}', 'evening', '2026-12-09', '2026-12-09T13:30:00Z')", a.user_id)).await;
    t.exec(&format!("INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, account_id, created_at) SELECT 'pe-' || user_id, user_id, 'Rent', 100000, 11, account_id, '2026-01-01T00:00:00Z' FROM accounts WHERE user_id = '{}'", a.user_id)).await;
    assert_eq!(run(&t, "evening", Some(TOKEN)).await.json["sent"], 1);
    assert_eq!(sender.sent.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn a_digest_no_device_took_can_go_again() {
    let sender = Arc::new(Recording::default());
    let t = app(Some(TOKEN), sender.clone()).await;
    let a = person(&t).await;
    something_due(&t, &a).await;
    subscribe(&t, &a, "https://fcm.googleapis.com/fcm/send/gone").await;
    let r = run(&t, "morning", Some(TOKEN)).await;
    assert_eq!((r.json["sent"].as_i64(), r.json["removed"].as_i64()), (Some(0), Some(1)), "{}", r.text);
    let held: i64 = t.scalar(&format!("SELECT COUNT(*) FROM push_sent WHERE user_id = '{}'", a.user_id)).await;
    assert_eq!(held, 0, "nothing was delivered, so nothing is recorded");
    subscribe(&t, &a, "https://fcm.googleapis.com/fcm/send/new-phone").await;
    assert_eq!(run(&t, "morning", Some(TOKEN)).await.json["sent"], 1);
}

/// A database error while removing a gone device or giving back the day, for one person, is logged
/// and the round goes on: the next person still gets their digest.
#[tokio::test]
async fn one_persons_db_error_does_not_stop_the_round() {
    let sender = Arc::new(Recording::default());
    let t = app(Some(TOKEN), sender.clone()).await;
    let (x, y) = (person(&t).await, person(&t).await);
    let (bad, good) = if x.user_id < y.user_id { (x, y) } else { (y, x) };
    for s in [&bad, &good] {
        something_due(&t, s).await;
    }
    subscribe(&t, &bad, "https://fcm.googleapis.com/fcm/send/gone").await;
    subscribe(&t, &good, "https://fcm.googleapis.com/fcm/send/good").await;
    for table in ["push_subscriptions", "push_sent"] {
        t.exec(&format!("CREATE TRIGGER no_delete_{table} BEFORE DELETE ON {table} WHEN OLD.user_id = '{}' BEGIN SELECT RAISE(ABORT, 'blocked'); END", bad.user_id)).await;
    }
    let r = run(&t, "morning", Some(TOKEN)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!((r.json["users"].as_i64(), r.json["sent"].as_i64()), (Some(2), Some(1)), "{}", r.text);
    assert_eq!(sender.sent.lock().unwrap().iter().map(|(e, _)| e.as_str()).collect::<Vec<_>>(), ["https://fcm.googleapis.com/fcm/send/good"]);
}

/// The server itself sends to these addresses, so only the browsers' own push services are taken:
/// never an address of ours, of the private network, or of anyone else's.
#[tokio::test]
async fn only_a_browsers_push_service_can_be_subscribed() {
    let t = app(Some(TOKEN), Arc::new(Recording::default())).await;
    let a = person(&t).await;
    let bearer = a.bearer();
    for (endpoint, want) in [
        ("https://fcm.googleapis.com/fcm/send/abc", StatusCode::OK),
        ("https://web.push.apple.com/abc", StatusCode::OK),
        ("https://updates.push.services.mozilla.com/wpush/v2/abc", StatusCode::OK),
        ("https://wns2-pn1p.notify.windows.com/w/?token=abc", StatusCode::OK),
        ("http://fcm.googleapis.com/fcm/send/abc", StatusCode::BAD_REQUEST),
        ("https://localhost/abc", StatusCode::BAD_REQUEST),
        ("https://127.0.0.1:3000/api/internal/push/run", StatusCode::BAD_REQUEST),
        ("https://joy.internal/abc", StatusCode::BAD_REQUEST),
        ("https://example.com/abc", StatusCode::BAD_REQUEST),
        ("https://fcm.googleapis.com.example.com/abc", StatusCode::BAD_REQUEST),
        ("https://evilpush.apple.com.example.com/abc", StatusCode::BAD_REQUEST),
        ("https://notpush.apple.com/abc", StatusCode::BAD_REQUEST),
        ("https://fcm.googleapis.com@example.com/abc", StatusCode::BAD_REQUEST),
        ("https://fcm.googleapis.com:8443/abc", StatusCode::BAD_REQUEST),
    ] {
        let r = t.call(Method::POST, "/api/push/subscribe", &[("authorization", &bearer)], Some(json!({"endpoint": endpoint, "p256dh": "BKey-1_x", "auth": "auth-1"}))).await;
        assert_eq!(r.status, want, "{endpoint}: {}", r.text);
    }
}

/// "Sign out everywhere" is for a lost phone: it must stop hearing about the person too.
#[tokio::test]
async fn signing_out_everywhere_forgets_only_that_persons_devices() {
    let t = app(Some(TOKEN), Arc::new(Recording::default())).await;
    let (a, b) = (person(&t).await, person(&t).await);
    subscribe(&t, &a, "https://fcm.googleapis.com/fcm/send/lost").await;
    subscribe(&t, &b, "https://fcm.googleapis.com/fcm/send/theirs").await;
    let r = t.call(Method::POST, "/api/common/sign-out-everywhere", &[("authorization", &a.bearer())], Some(json!({}))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let left: Vec<String> = sqlx::query_scalar("SELECT endpoint FROM push_subscriptions").fetch_all(&t.db).await.unwrap();
    assert_eq!(left, ["https://fcm.googleapis.com/fcm/send/theirs"]);
}
