//! The money handlers wired end to end: what one person makes, another can neither read, change
//! nor delete (a 404, never someone else's row), and the undo paths (card reset, deleting a card
//! entry, undoing a move, deleting a commitment) leave the numbers where they were before.

use crate::common::TestApp;
use axum::http::StatusCode;
use serde_json::{json, Value};

async fn card(app: &TestApp, token: &str) -> String {
    let res = app
        .post(
            "/api/card/create",
            token,
            json!({"card_name": "Everyday", "card_bank": "Bank", "card_primary_color": [1, 2, 3], "card_secondary_color": [4, 5, 6]}),
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.text);
    res.json["card_id"].as_str().unwrap().to_string()
}

async fn snapshot(app: &TestApp, token: &str, card_id: &str, outstanding: i64) -> Value {
    let res = app
        .post("/api/card/snapshot", token, json!({"card_id": card_id, "total_due_paise": outstanding, "outstanding_paise": outstanding}))
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.text);
    res.json
}

async fn account(app: &TestApp, token: &str, name: &str, balance: i64) -> String {
    let res = app.post("/api/account/create", token, json!({"name": name, "kind": "bank", "balance_paise": balance})).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.text);
    res.json["account_id"].as_str().unwrap().to_string()
}

async fn balance(app: &TestApp, token: &str, account_id: &str) -> i64 {
    let list = app.get("/api/account/list", token).await.json;
    list.as_array().unwrap().iter().find(|a| a["account_id"] == account_id).unwrap()["balance_paise"].as_i64().unwrap()
}

async fn running_total(app: &TestApp, card_id: &str) -> i64 {
    app.scalar(&format!("SELECT last_total_due_paise FROM card_running_state WHERE card_id = '{card_id}'")).await
}

#[tokio::test]
async fn a_card_is_its_owners_alone() {
    let app = TestApp::new().await;
    let (me, other) = (app.user("cardme").await, app.user("cardother").await);
    let id = card(&app, &me).await;
    snapshot(&app, &me, &id, 50_000).await;

    for (path, body) in [
        ("/api/card/history", json!({"card_id": id})),
        ("/api/card/reset", json!({"card_id": id})),
        ("/api/card/delete", json!({"card_id": id})),
        ("/api/card/delete_transaction", json!({"card_id": id, "transaction_id": "x"})),
        ("/api/card/snapshot", json!({"card_id": id, "total_due_paise": 1, "outstanding_paise": 1})),
    ] {
        assert_eq!(app.post(path, &other, body).await.status, StatusCode::NOT_FOUND, "{path}");
    }
    let mine = app.get("/api/card/get_all_cards", &me).await.json;
    let theirs = app.get("/api/card/get_all_cards", &other).await.json;
    assert!(mine.to_string().contains(&id));
    assert!(!theirs.to_string().contains(&id));
    assert_eq!(running_total(&app, &id).await, 50_000, "nothing the other person sent changed it");
}

#[tokio::test]
async fn deleting_a_card_entry_steps_back_to_the_one_before_and_reset_clears_all() {
    let app = TestApp::new().await;
    let me = app.user("cardsteps").await;
    let id = card(&app, &me).await;
    snapshot(&app, &me, &id, 10_000).await;
    let latest = snapshot(&app, &me, &id, 25_000).await;
    assert_eq!(running_total(&app, &id).await, 25_000);

    let tid = latest["transaction_id"].as_str().unwrap();
    let res = app.post("/api/card/delete_transaction", &me, json!({"card_id": id, "transaction_id": tid})).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.text);
    assert_eq!(running_total(&app, &id).await, 10_000, "back to the entry before");
    let res = app.post("/api/card/delete_transaction", &me, json!({"card_id": id, "transaction_id": tid})).await;
    assert_eq!(res.status, StatusCode::NOT_FOUND, "an entry goes once");

    assert_eq!(app.post("/api/card/reset", &me, json!({"card_id": id})).await.status, StatusCode::OK);
    assert_eq!(running_total(&app, &id).await, 0);
    assert_eq!(app.scalar(&format!("SELECT COUNT(*) FROM card_events WHERE card_id = '{id}'")).await, 0);
    assert_eq!(app.scalar(&format!("SELECT COUNT(*) FROM card_snapshots WHERE card_id = '{id}'")).await, 0, "the planner must not see the old balance");

    assert_eq!(app.post("/api/card/delete", &me, json!({"card_id": id})).await.status, StatusCode::OK);
    assert_eq!(app.post("/api/card/delete", &me, json!({"card_id": id})).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_move_shifts_both_balances_and_undo_puts_them_back() {
    let app = TestApp::new().await;
    let (me, other) = (app.user("moveme").await, app.user("moveother").await);
    let (from, to) = (account(&app, &me, "Spending", 100_000).await, account(&app, &me, "Reserve", 0).await);
    let theirs = account(&app, &other, "Theirs", 0).await;

    let mv = |to_id: &str| json!({"kind": "allocation", "key": "2026-12-01", "amount_paise": 30_000, "mode": "moved", "from_account_id": from, "to_account_id": to_id});
    let res = app.post("/api/moves/record", &me, mv(&theirs)).await;
    assert_eq!(res.status, StatusCode::BAD_REQUEST, "can't move money into someone else's account");
    assert_eq!(balance(&app, &other, &theirs).await, 0);

    let res = app.post("/api/moves/record", &me, mv(&to)).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.text);
    let move_id = res.json["move_id"].as_str().unwrap().to_string();
    assert_eq!((balance(&app, &me, &from).await, balance(&app, &me, &to).await), (70_000, 30_000));

    assert_eq!(app.post("/api/moves/undo", &other, json!({"move_id": move_id})).await.status, StatusCode::NOT_FOUND);
    assert_eq!(app.post("/api/moves/undo", &me, json!({"move_id": move_id})).await.status, StatusCode::OK);
    assert_eq!((balance(&app, &me, &from).await, balance(&app, &me, &to).await), (100_000, 0));
    assert_eq!(app.post("/api/moves/undo", &me, json!({"move_id": move_id})).await.status, StatusCode::NOT_FOUND, "undone once");
}

#[tokio::test]
async fn a_commitment_is_its_owners_alone_and_settings_reset_to_defaults() {
    let app = TestApp::new().await;
    let (me, other) = (app.user("planme").await, app.user("planother").await);
    let theirs = account(&app, &other, "Theirs", 0).await;
    let rent = json!({"label": "Rent", "amount_paise": 2_000_000, "day_of_month": 5, "category": "rent"});

    let mut paid_from_theirs = rent.clone();
    paid_from_theirs["account_id"] = json!(theirs);
    assert_eq!(app.post("/api/plan/commitment/create", &me, paid_from_theirs).await.status, StatusCode::BAD_REQUEST);

    let res = app.post("/api/plan/commitment/create", &me, rent.clone()).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.text);
    let id = res.json["id"].as_str().or(res.json["commitment_id"].as_str()).expect("an id").to_string();

    let mut edit = rent.clone();
    edit["commitment_id"] = json!(id);
    edit["amount_paise"] = json!(1);
    assert_eq!(app.post("/api/plan/commitment/update", &other, edit).await.status, StatusCode::NOT_FOUND);
    assert_eq!(app.post("/api/plan/commitment/delete", &other, json!({"id": id})).await.status, StatusCode::NOT_FOUND);
    assert!(app.get("/api/plan/commitment/list", &other).await.json.as_array().unwrap().is_empty());
    let list = app.get("/api/plan/commitment/list", &me).await.json;
    assert_eq!(list[0]["amount_paise"], 2_000_000, "the other person's edit changed nothing");

    assert_eq!(app.post("/api/plan/commitment/delete", &me, json!({"id": id})).await.status, StatusCode::OK);
    assert_eq!(app.post("/api/plan/commitment/delete", &me, json!({"id": id})).await.status, StatusCode::NOT_FOUND);

    let defaults = app.get("/api/plan/settings/get", &me).await.json;
    let mut changed = defaults.clone();
    changed["allocation_day"] = json!(if defaults["allocation_day"] == 1 { 15 } else { 1 });
    let res = app.post("/api/plan/settings/update", &me, changed).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.text);
    assert_ne!(app.get("/api/plan/settings/get", &me).await.json["allocation_day"], defaults["allocation_day"]);
    assert_eq!(app.post("/api/plan/settings/reset", &me, json!({})).await.status, StatusCode::OK);
    assert_eq!(app.get("/api/plan/settings/get", &me).await.json, defaults);
}
