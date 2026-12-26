//! Rupees as typed reach the server, which alone turns them into paise (`validate::paise_from_text`):
//! goals (target, a contribution, minus takes out), pay, fixed payments and the plan settings (an
//! allowance as an amount or a share). A figure that can't be read is a 422 naming its input; the
//! old integer paise still work, but never both at once.

use axum::http::{Method, StatusCode};
use serde_json::{json, Value};
use time::macros::datetime;

use crate::common::{app_with, real_person, Res, Session, TestApp};

async fn app() -> TestApp {
    app_with(|s| s.at(datetime!(2026-10-05 04:30:00 UTC)), |_| axum::Router::new()).await
}

async fn post_as(t: &TestApp, s: &Session, path: &str, body: Value) -> Res {
    t.call(Method::POST, path, &[("authorization", &s.bearer())], Some(body)).await
}

async fn ok(t: &TestApp, s: &Session, path: &str, body: Value) -> Value {
    let r = post_as(t, s, path, body).await;
    assert_eq!(r.status, StatusCode::OK, "{path}: {}", r.text);
    r.json
}

async fn refused(t: &TestApp, s: &Session, path: &str, body: Value, field: &str) {
    let r = post_as(t, s, path, body).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{path}: {}", r.text);
    assert_eq!(r.json["field"], field, "{path}: {}", r.text);
}

async fn one(t: &TestApp, sql: &str, id: &str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql)).bind(id).fetch_one(&t.db).await.unwrap()
}

#[tokio::test]
async fn goals_take_typed_rupees() {
    let t = app().await;
    let me = real_person(&t, "typed").await;
    let id = ok(&t, &me, "/api/goals/create", json!({"name": "Bike", "target": "₹1,20,000.5", "bucket": "needs"})).await["goal_id"].as_str().unwrap().to_string();
    assert_eq!(one(&t, "SELECT target_paise FROM goals WHERE goal_id = ?", &id).await, 12_000_050);
    ok(&t, &me, "/api/goals/update", json!({"goal_id": id, "name": "Bike", "target": "90000", "bucket": "needs"})).await;
    assert_eq!(one(&t, "SELECT target_paise FROM goals WHERE goal_id = ?", &id).await, 9_000_000);
    refused(&t, &me, "/api/goals/create", json!({"name": "X", "target": "12.345", "bucket": "needs"}), "target").await;
    refused(&t, &me, "/api/goals/create", json!({"name": "X", "target": "1", "target_paise": 100, "bucket": "needs"}), "target").await;
    refused(&t, &me, "/api/goals/create", json!({"name": "X", "bucket": "needs"}), "target").await;

    ok(&t, &me, "/api/goals/contribute", json!({"goal_id": id, "amount": "2,500"})).await;
    ok(&t, &me, "/api/goals/contribute", json!({"goal_id": id, "amount": "-500.25"})).await;
    assert_eq!(one(&t, "SELECT SUM(amount_paise) FROM goal_contributions WHERE goal_id = ?", &id).await, 199_975);
    refused(&t, &me, "/api/goals/contribute", json!({"goal_id": id, "amount": "lots"}), "amount").await;
}

#[tokio::test]
async fn pay_and_fixed_payments_take_typed_rupees() {
    let t = app().await;
    let me = real_person(&t, "typed").await;
    let pay = ok(&t, &me, "/api/plan/income/create", json!({"label": "Salary", "amount": "1,00,000", "day_of_month": 1})).await["id"].as_str().unwrap().to_string();
    assert_eq!(one(&t, "SELECT amount_paise FROM income_sources WHERE income_id = ?", &pay).await, 10_000_000);
    ok(&t, &me, "/api/plan/income/update", json!({"income_id": pay, "label": "Salary", "amount": "99999.99", "day_of_month": 1})).await;
    assert_eq!(one(&t, "SELECT amount_paise FROM income_sources WHERE income_id = ?", &pay).await, 9_999_999);
    refused(&t, &me, "/api/plan/income/create", json!({"label": "X", "amount": "1.2.3", "day_of_month": 1}), "amount").await;

    let rent = ok(&t, &me, "/api/plan/commitment/create", json!({"label": "Rent", "amount": "22,000", "day_of_month": 3, "category": "rent"})).await["id"].as_str().unwrap().to_string();
    assert_eq!(one(&t, "SELECT amount_paise FROM commitments WHERE commitment_id = ?", &rent).await, 2_200_000);
    ok(&t, &me, "/api/plan/commitment/update", json!({"commitment_id": rent, "label": "Rent", "amount": "23000.5", "day_of_month": 3, "category": "rent"})).await;
    assert_eq!(one(&t, "SELECT amount_paise FROM commitments WHERE commitment_id = ?", &rent).await, 2_300_050);
    refused(&t, &me, "/api/plan/commitment/create", json!({"label": "X", "amount": "-5", "day_of_month": 3}), "amount").await;
    // The old integer paise still work (the connector sends them).
    ok(&t, &me, "/api/plan/commitment/create", json!({"label": "Gym", "amount_paise": 150_000, "day_of_month": 3})).await;
}

#[tokio::test]
async fn settings_take_typed_rupees_and_shares() {
    let t = app().await;
    let me = real_person(&t, "typed").await;
    let base = json!({"allocation_day": 10, "recovery_months": 3, "week_start": 1, "auto_post": true});
    let with = |extra: Value| {
        let mut b = base.clone();
        b.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        b
    };
    let row = |t: &TestApp, u: &str| {
        let (db, u) = (t.db.clone(), u.to_string());
        async move {
            sqlx::query_as::<_, (Option<i64>, Option<i64>, Option<i64>, Option<i64>)>("SELECT spending_paise, spending_bps, savings_floor_paise, green_per_week_paise FROM user_settings WHERE user_id = ?")
                .bind(u)
                .fetch_one(&db)
                .await
                .unwrap()
        }
    };
    ok(&t, &me, "/api/plan/settings/update", with(json!({"spending": "18,875", "savings_floor": "50000", "green_per_week": "3,000.5"}))).await;
    assert_eq!(row(&t, &me.user_id).await, (Some(1_887_500), None, Some(5_000_000), Some(300_050)));
    ok(&t, &me, "/api/plan/settings/update", with(json!({"spending": "22.5 %", "savings_floor": "", "green_per_week": ""}))).await;
    assert_eq!(row(&t, &me.user_id).await, (None, Some(2_250), None, None), "a share; an empty floor is none and an empty good week the usual");
    ok(&t, &me, "/api/plan/settings/update", with(json!({"spending": ""}))).await;
    assert_eq!(row(&t, &me.user_id).await.0, None);
    assert_eq!(row(&t, &me.user_id).await.1, None, "empty spending is the usual share");
    refused(&t, &me, "/api/plan/settings/update", with(json!({"spending": "101%"})), "spending").await;
    refused(&t, &me, "/api/plan/settings/update", with(json!({"spending": "lots"})), "spending").await;
    refused(&t, &me, "/api/plan/settings/update", with(json!({"savings_floor": "1.234"})), "savings_floor").await;
    refused(&t, &me, "/api/plan/settings/update", with(json!({"green_per_week": "x"})), "green_per_week").await;
    // Typed and in paise both: refused, as everywhere else (nulls, as the web sends, are not "given").
    refused(&t, &me, "/api/plan/settings/update", with(json!({"spending": "100", "spending_paise": 10_000})), "spending").await;
    refused(&t, &me, "/api/plan/settings/update", with(json!({"spending": "10%", "spending_bps": 1_000})), "spending").await;
    refused(&t, &me, "/api/plan/settings/update", with(json!({"savings_floor": "", "savings_floor_paise": 5})), "savings_floor").await;
    refused(&t, &me, "/api/plan/settings/update", with(json!({"green_per_week": "1", "green_per_week_paise": 100})), "green_per_week").await;
    ok(&t, &me, "/api/plan/settings/update", with(json!({"spending": "100", "spending_paise": null, "spending_bps": null, "savings_floor": "1", "savings_floor_paise": null}))).await;
}
