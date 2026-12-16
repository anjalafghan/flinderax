//! The Accounts page's recent moves (`GET /api/moves/list`: which ones can be undone) and the
//! balance changes the app made by itself (`GET /api/moves/auto`).

use axum::http::{Method, StatusCode};
use joy_next::{http::build_router_with, state::AppState};
use serde_json::{json, Value};
use time::macros::datetime;

use crate::common::{app_with, Res, Session, TestApp, COUNTER};

async fn app() -> TestApp {
    // 10 Dec 2026, 10:00 in India.
    app_with(|s| s.at(datetime!(2026-12-10 04:30:00 UTC)), |_| axum::Router::new()).await
}

async fn person(t: &TestApp) -> Session {
    let real = TestApp { app: build_router_with(AppState::for_tests(t.db.clone()), axum::Router::new()), db: t.db.clone() };
    real.sign_up(&format!("recent{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed))).await
}

async fn get_as(t: &TestApp, s: &Session, path: &str) -> Res {
    t.call(Method::GET, path, &[("authorization", &s.bearer())], None).await
}

async fn post_as(t: &TestApp, s: &Session, path: &str, body: Value) -> Res {
    t.call(Method::POST, path, &[("authorization", &s.bearer())], Some(body)).await
}

async fn accounts(t: &TestApp, s: &Session) -> String {
    let p = format!("r{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    t.exec(&format!(
        "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, balance_as_of, balance_source) VALUES
         ('{p}hdfc', '{u}', 'HDFC', 'bank', 10000000, 10000000, 'spending', '2026-12-01T00:00:00Z', 'typed'),
         ('{p}kotak', '{u}', 'Kotak', 'bank', 0, 0, 'reserve', '2026-12-01T00:00:00Z', 'typed')",
        u = s.user_id
    ))
    .await;
    p
}

#[tokio::test]
async fn the_app_s_own_balance_changes_newest_first_and_only_yours() {
    let t = app().await;
    let me = person(&t).await;
    let p = accounts(&t, &me).await;
    t.exec(&format!(
        "INSERT INTO auto_postings (user_id, source_kind, source_id, account_id, occurs_on, label, amount_paise, created_at) VALUES
         ('{u}', 'income', 'pay', '{p}hdfc', '2026-12-01', 'Salary', 20000000, '2026-12-01T04:00:00Z'),
         ('{u}', 'commitment', 'rent', '{p}hdfc', '2026-12-05', 'Rent', -1500000, '2026-12-05T04:00:00Z')",
        u = me.user_id
    ))
    .await;
    let r = get_as(&t, &me, "/api/moves/auto").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["enabled"], true);
    let items: Vec<(&str, &str, i64, &str)> = r.json["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| (i["occurs_on"].as_str().unwrap(), i["label"].as_str().unwrap(), i["amount_paise"].as_i64().unwrap(), i["account_name"].as_str().unwrap()))
        .collect();
    assert_eq!(items, [("2026-12-05", "Rent", -1_500_000, "HDFC"), ("2026-12-01", "Salary", 20_000_000, "HDFC")]);

    let other = person(&t).await;
    assert!(get_as(&t, &other, "/api/moves/auto").await.json["items"].as_array().unwrap().is_empty());

    t.exec(&format!("INSERT INTO user_settings (user_id, auto_post) VALUES ('{}', 0)", me.user_id)).await;
    assert_eq!(get_as(&t, &me, "/api/moves/auto").await.json["enabled"], false);
}

#[tokio::test]
async fn a_tapped_move_can_be_undone_from_the_list() {
    let t = app().await;
    let me = person(&t).await;
    let p = accounts(&t, &me).await;
    let r = post_as(&t, &me, "/api/moves/record",
        json!({"kind": "allocation", "key": "2026-12-01", "amount_paise": 500_000, "mode": "moved", "from_account_id": format!("{p}hdfc"), "to_account_id": format!("{p}kotak")})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let list = get_as(&t, &me, "/api/moves/list").await.json;
    assert_eq!(list[0]["can_undo"], true);
    // A move joy made from the bank's own rows is not the person's to undo here.
    t.exec(&format!("UPDATE moves SET source = 'bank' WHERE user_id = '{}'", me.user_id)).await;
    let list = get_as(&t, &me, "/api/moves/list").await.json;
    assert_eq!(list[0]["can_undo"], false);
    // M1: nor through the route (a script, the connector).
    let id = list[0]["move_id"].as_str().unwrap();
    let r = post_as(&t, &me, "/api/moves/undo", json!({"move_id": id})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.text);
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM moves WHERE move_id = '{id}'")).await, 1, "still there");
}
