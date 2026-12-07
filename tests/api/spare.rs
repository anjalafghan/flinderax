//! Spare money in the reserve (`GET /api/plan/surplus` → `reserve`, `POST /api/plan/spare/apply`):
//! the next yearly bill gets all it still needs, then the goals that are behind. Applying records
//! it (a bill set-aside, a goal contribution) and never moves a balance.

use crate::common::TestApp;
use axum::http::StatusCode;
use serde_json::{json, Value};

async fn ok(app: &TestApp, token: &str, path: &str, body: Value) -> Value {
    let res = app.post(path, token, body).await;
    assert_eq!(res.status, StatusCode::OK, "{path}: {}", res.text);
    res.json
}

async fn surplus(app: &TestApp, token: &str) -> Value {
    let res = app.get("/api/plan/surplus", token).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.text);
    res.json
}

#[tokio::test]
async fn spare_money_in_the_reserve_covers_the_next_bill_then_a_goal_that_is_behind() {
    let app = TestApp::new().await;
    let me = app.user("spare").await;
    ok(&app, &me, "/api/account/create", json!({"name": "HDFC", "kind": "bank", "balance_paise": 5_000_000, "role": "spending"})).await;
    let kotak = ok(&app, &me, "/api/account/create", json!({"name": "Kotak", "kind": "bank", "balance_paise": 3_000_000, "role": "reserve"})).await["account_id"]
        .as_str()
        .unwrap()
        .to_string();
    // A yearly bill from Kotak due next month, nothing saved for it yet.
    let today = joy::handlers::common::today_local();
    let next = today.month().next();
    let bill = ok(
        &app,
        &me,
        "/api/plan/commitment/create",
        json!({"label": "Internet", "amount_paise": 750_000, "day_of_month": 16, "account_id": kotak, "frequency": "yearly",
               "due_month": next as u8, "start_month": format!("{}-{:02}", today.year(), today.month() as u8)}),
    )
    .await;
    assert!(bill["status"].as_bool().unwrap_or(true), "{bill}");
    // A goal far behind: ₹1,00,000 in three months with nothing saved.
    let by = today + time::Duration::days(90);
    ok(&app, &me, "/api/goals/create", json!({"name": "Backup", "target_paise": 10_000_000, "target_date": by.to_string(), "account_id": kotak})).await;

    let s = surplus(&app, &me).await;
    let plan = &s["reserve"];
    let spare = plan["spare_paise"].as_i64().unwrap();
    assert!(spare > 750_000, "Kotak holds more than the bill needs: {plan}");
    let steps: Vec<(&str, i64)> = plan["steps"].as_array().unwrap().iter().map(|x| (x["kind"].as_str().unwrap(), x["amount_paise"].as_i64().unwrap())).collect();
    assert_eq!(steps[0], ("bill", 750_000 - bills_saved(&app, &me).await), "{plan}");
    assert_eq!(steps.iter().map(|x| x.1).sum::<i64>() + plan["kept_paise"].as_i64().unwrap(), spare, "every rupee has one job");
    assert_eq!(steps.get(1).map(|x| x.0), Some("goal"), "the rest goes to the goal that is behind: {plan}");

    // A stale figure is refused, the right one applied once.
    let res = app.post("/api/plan/spare/apply", &me, json!({"spare_paise": spare + 1})).await;
    assert_eq!(res.status, StatusCode::CONFLICT);
    let after = ok(&app, &me, "/api/plan/spare/apply", json!({"spare_paise": spare})).await;
    assert!(after["reserve"]["steps"].as_array().unwrap().is_empty(), "nothing left to give a job: {}", after["reserve"]);
    assert_eq!(bills_saved(&app, &me).await, 750_000, "the bill is covered for its due date");
    let goals = app.get("/api/goals", &me).await.json;
    assert_eq!(goals["goals"][0]["saved_paise"].as_i64().unwrap(), steps[1].1, "{goals}");
    // Recording it moved no money.
    let accounts = app.get("/api/account/list", &me).await.json;
    let kotak_balance = accounts.as_array().unwrap().iter().find(|a| a["account_id"] == kotak.as_str()).unwrap()["balance_paise"].as_i64().unwrap();
    assert_eq!(kotak_balance, 3_000_000);
    assert_eq!(app.post("/api/plan/spare/apply", &me, json!({"spare_paise": after["reserve"]["spare_paise"]})).await.status, StatusCode::BAD_REQUEST);
}

async fn bills_saved(app: &TestApp, token: &str) -> i64 {
    let res = app.get("/api/bills", token).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.text);
    res.json["sinking_funds"].as_array().unwrap().iter().find(|f| f["label"] == "Internet").map_or(0, |f| f["saved_paise"].as_i64().unwrap())
}

#[tokio::test]
async fn a_payment_made_through_the_month_is_paid_down_by_its_spends_and_never_late() {
    let app = TestApp::new().await;
    let me = app.user("spread").await;
    let hdfc = ok(&app, &me, "/api/account/create", json!({"name": "HDFC", "kind": "bank", "balance_paise": 5_000_000, "role": "spending"})).await["account_id"]
        .as_str()
        .unwrap()
        .to_string();
    let donation = json!({"label": "donation", "amount_paise": 100_000, "day_of_month": 1, "account_id": hdfc, "category": "donation", "spread": true});
    let id = ok(&app, &me, "/api/plan/commitment/create", donation).await["id"].as_str().unwrap().to_string();
    let list = app.get("/api/plan/commitment/list", &me).await.json;
    assert_eq!(list[0]["spread"], true, "{list}");
    // A yearly bill is paid once: it can't be spread.
    let yearly = json!({"label": "gym", "amount_paise": 700_000, "day_of_month": 1, "account_id": hdfc, "frequency": "yearly", "due_month": 3, "spread": true});
    assert_eq!(app.post("/api/plan/commitment/create", &me, yearly).await.status, StatusCode::BAD_REQUEST);

    // Two small autopays of ₹50 and ₹100, filed under donation.
    let today = joy::handlers::common::today_local().to_string();
    for paise in [5_000, 10_000] {
        ok(&app, &me, "/api/ingest/transactions/create", json!({"occurred_on": today, "direction": "debit", "amount_paise": paise, "merchant": "Ketto", "category": "donation", "account_id": hdfc})).await;
    }
    let summary = app.get("/api/dashboard/summary", &me).await.json;
    let step = summary["order"].as_array().unwrap().iter().find(|s| s["detail"].as_str().unwrap_or("").contains("donation")).cloned().unwrap_or_default();
    assert!(step["detail"].as_str().unwrap_or("").contains("donation ₹150 of ₹1,000 so far"), "{step}");
    assert_ne!(step["status"], "late", "{step}");
    // Turned off again, it is one payment on the 1st.
    let mut off = list[0].clone();
    off["spread"] = json!(false);
    off["commitment_id"] = json!(id);
    ok(&app, &me, "/api/plan/commitment/update", off).await;
    assert_eq!(app.get("/api/plan/commitment/list", &me).await.json[0]["spread"], false);
}

async fn goal(app: &TestApp, token: &str, name: &str) -> Value {
    let goals = app.get("/api/goals", token).await.json;
    goals["goals"].as_array().unwrap().iter().find(|g| g["name"] == name).cloned().unwrap_or_else(|| panic!("no {name} in {goals}"))
}

#[tokio::test]
async fn a_goal_can_be_skipped_for_the_month_kept_in_the_spending_account_and_bought_again() {
    let app = TestApp::new().await;
    let me = app.user("skip").await;
    ok(&app, &me, "/api/account/create", json!({"name": "HDFC", "kind": "bank", "balance_paise": 5_000_000, "role": "spending"})).await;
    ok(&app, &me, "/api/account/create", json!({"name": "Kotak", "kind": "bank", "balance_paise": 3_000_000, "role": "reserve"})).await;
    ok(&app, &me, "/api/plan/income/create", json!({"label": "Salary", "amount_paise": 7_486_700, "day_of_month": 30})).await;
    let today = joy::handlers::common::today_local();
    let by = (today + time::Duration::days(150)).to_string();
    let perfume = ok(&app, &me, "/api/goals/create", json!({"name": "Perfume", "target_paise": 400_000, "target_date": by, "bucket": "wants", "repeat_months": 4})).await["goal_id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(app.post("/api/goals/create", &me, json!({"name": "x", "target_paise": 100, "bucket": "wants", "repeat_months": 4})).await.status, StatusCode::BAD_REQUEST, "a repeat needs a date");

    let before = goal(&app, &me, "Perfume").await;
    let share = before["this_month_paise"].as_i64().unwrap();
    assert!(share > 0 && before["can_skip"] == true && before["repeat_months"] == 4, "{before}");
    let personal = |s: &Value| s["spending"]["personal_allowance_paise"].as_i64().unwrap();
    let summary = app.get("/api/dashboard/summary", &me).await.json;

    // Skipped: nothing goes in, the date moves a month, and the share is yours to spend.
    ok(&app, &me, "/api/goals/skip", json!({"goal_id": perfume, "skip": true})).await;
    let skipped = goal(&app, &me, "Perfume").await;
    assert_eq!((skipped["status"].as_str(), skipped["this_month_paise"].as_i64()), (Some("skipped"), Some(0)), "{skipped}");
    assert_ne!(skipped["target_date"], before["target_date"]);
    let after = app.get("/api/dashboard/summary", &me).await.json;
    assert_eq!(personal(&after), personal(&summary) + share);
    assert_eq!(after["budget"]["allocation_paise"].as_i64().unwrap(), summary["budget"]["allocation_paise"].as_i64().unwrap() - share);
    // Put back: as it was.
    ok(&app, &me, "/api/goals/skip", json!({"goal_id": perfume, "skip": false})).await;
    let back = goal(&app, &me, "Perfume").await;
    assert_eq!((back["target_date"].clone(), back["this_month_paise"].clone()), (before["target_date"].clone(), before["this_month_paise"].clone()));

    // Kept in the spending account: set aside there, not part of the move.
    let mut keep = json!({"goal_id": perfume, "name": "Perfume", "target_paise": 400_000, "target_date": by, "bucket": "wants", "repeat_months": 4, "hold": "keep"});
    ok(&app, &me, "/api/goals/update", keep.clone()).await;
    let kept = app.get("/api/dashboard/summary", &me).await.json;
    assert_eq!(kept["budget"]["kept_paise"].as_i64().unwrap(), share, "{}", kept["budget"]);
    assert_eq!(kept["budget"]["allocation_paise"].as_i64().unwrap(), summary["budget"]["allocation_paise"].as_i64().unwrap() - share);
    assert_eq!(personal(&kept), personal(&summary), "still set aside out of your wants");
    keep["hold"] = json!("move");
    ok(&app, &me, "/api/goals/update", keep).await;

    // Bought: what it saved is spent and the next one is due four months on.
    ok(&app, &me, "/api/goals/contribute", json!({"goal_id": perfume, "amount_paise": 400_000})).await;
    ok(&app, &me, "/api/goals/bought", json!({"goal_id": perfume})).await;
    let again = goal(&app, &me, "Perfume").await;
    assert_eq!(again["saved_paise"].as_i64(), Some(0), "{again}");
    let next = time::Date::parse(again["target_date"].as_str().unwrap(), time::macros::format_description!("[year]-[month]-[day]")).unwrap();
    assert!(next > today + time::Duration::days(150 + 100), "{again}");
}

#[tokio::test]
async fn only_a_deposit_can_be_kept_for_dates() {
    let app = TestApp::new().await;
    let me = app.user("rdpurpose").await;
    let bad = app.post("/api/account/create", &me, json!({"name": "HDFC", "kind": "bank", "balance_paise": 0, "purpose": "dates"})).await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);
    ok(&app, &me, "/api/account/create", json!({"name": "RD for trips", "kind": "rd", "balance_paise": 200_000, "purpose": "dates"})).await;
    let list = app.get("/api/account/list", &me).await.json;
    assert_eq!(list[0]["purpose"], "dates", "{list}");
}
