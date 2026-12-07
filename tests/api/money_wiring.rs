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

#[tokio::test]
async fn emergency_cover_counts_only_reachable_savings_against_a_real_months_costs() {
    let app = TestApp::new().await;
    let me = app.user("cover").await;
    app.post("/api/account/create", &me, json!({"name": "HDFC", "kind": "bank", "balance_paise": 5_000_000, "role": "spending"})).await;
    app.post("/api/account/create", &me, json!({"name": "Kotak", "kind": "bank", "balance_paise": 6_000_000, "role": "reserve"})).await;
    // An FD locked for years for something else is not emergency money.
    let fd = app.post("/api/account/create", &me, json!({"name": "FD", "kind": "fd", "balance_paise": 9_000_000, "locked": true, "maturity_date": "2028-02-23"})).await;
    assert_eq!(fd.status, StatusCode::OK, "{}", fd.text);
    app.post("/api/plan/income/create", &me, json!({"label": "Salary", "amount_paise": 7_500_000, "day_of_month": 30})).await;
    app.post("/api/plan/settings/update", &me, json!({"spending_paise": 2_000_000, "allocation_day": 1, "recovery_months": 3, "week_start": 0, "auto_post": false})).await;
    app.post("/api/plan/commitment/create", &me, json!({"label": "Rent", "amount_paise": 1_000_000, "day_of_month": 5, "category": "rent"})).await;
    // ₹60,000 reachable against ₹10,000 rent + ₹20,000 allowance a month: 2.0 months.
    let g = app.get("/api/goals", &me).await.json;
    assert_eq!(g["months_covered_tenths"], 20, "{g}");
}

#[tokio::test]
async fn two_same_buys_at_different_times_are_both_kept_but_a_forwarded_twice_text_is_not() {
    let app = TestApp::new().await;
    let me = app.user("chai").await;
    card(&app, &me).await;
    let chai = |at: &str| json!({"text": format!("Spent Rs.20.00 On HDFC Bank Card 1234 At CHAIWALA On 2026-11-02:{at} Not You? Call 18002586161")});
    assert_eq!(app.post("/api/ingest/parse", &me, chai("09:10:12")).await.json["status"], "created");
    assert_eq!(app.post("/api/ingest/parse", &me, chai("16:40:02")).await.json["status"], "created", "a second chai later that day");
    assert_eq!(app.post("/api/ingest/parse", &me, chai("16:40:02")).await.json["status"], "duplicate", "the same text again");
}

#[tokio::test]
async fn a_big_card_buy_turned_into_an_emi_counts_monthly_and_its_charges_are_sorted() {
    let app = TestApp::new().await;
    let me = app.user("emi").await;
    let card = app
        .post("/api/card/create", &me, json!({"card_name": "Main", "card_bank": "HDFC", "card_primary_color": [1, 2, 3], "card_secondary_color": [4, 5, 6], "last_4_digits": "7420"}))
        .await
        .json["card_id"]
        .as_str()
        .unwrap()
        .to_string();
    let today = joy::handlers::common::today_local();
    let text = |t: String| json!({"text": t});

    let buy = app.post("/api/ingest/parse", &me, text(format!("Spent Rs.32999.00 On HDFC Bank Card 7420 At CROMA RETAIL On {today}:12:30:12 Not You? Call 18002586161"))).await.json;
    assert_eq!(buy["transaction"]["category"], "shopping");
    assert!(buy["hint"].as_str().unwrap().contains("EMI"), "a big card buy asks about an EMI: {buy}");

    let booked = "Dear Customer, your request to convert Rs 32,999.00 spent at CROMA RETAIL on HDFC Bank Credit Card 7420 into EMI of Rs 5,775.00 for 6 months has been processed.";
    let r = app.post("/api/ingest/parse", &me, text(booked.into())).await.json;
    assert_eq!(r["transaction"]["category"], "emi_purchase", "the buy itself no longer counts at once: {r}");
    assert!(r["hint"].as_str().unwrap().contains("₹5,775"), "{r}");
    app.post("/api/ingest/parse", &me, text(booked.into())).await;
    let emis: Vec<(i64, i64, i64)> = sqlx::query_as("SELECT monthly_paise, remaining_principal_paise, months_left FROM card_emis WHERE card_id = ?")
        .bind(&card)
        .fetch_all(&app.db)
        .await
        .unwrap();
    assert_eq!(emis, vec![(577_500, 3_299_900, 6)], "booked once, however often the text comes");

    let dmy = today.format(time::macros::format_description!("[day]-[month]-[year repr:last_two]")).unwrap();
    let instalment = app.post("/api/ingest/parse", &me, text(format!("Rs.5775.00 has been debited towards EMI on your HDFC Bank Credit Card 7420 on {dmy}."))).await.json;
    assert_eq!(instalment["transaction"]["category"], "emi");
    let fee = app.post("/api/ingest/parse", &me, text(format!("Rs.234.82 debited on HDFC Bank Credit Card 7420 towards EMI processing fee incl GST on {dmy}."))).await.json;
    assert_eq!(fee["transaction"]["category"], "fees");
}

#[tokio::test]
async fn a_friend_paying_you_back_nets_out_and_an_otp_is_not_kept() {
    let app = TestApp::new().await;
    let me = app.user("payback").await;
    let today = joy::handlers::common::today_local();
    let d = today.format(time::macros::format_description!("[day]/[month]/[year repr:last_two]")).unwrap();
    let spent = app.post("/api/ingest/parse", &me, json!({"text": format!("Sent Rs.17502.00 From HDFC Bank A/C *1234 To AMAZON PAY On {d} Ref 430512300301")})).await.json;
    let back = app.post("/api/ingest/parse", &me, json!({"text": format!("Rs.17500.00 credited to HDFC Bank A/c XX1234 on {d} from VPA pranita@okicici (UPI Ref No 430512300302)")})).await.json;
    assert!(back["hint"].as_str().is_some_and(|h| h.contains("paid you back")), "{back}");
    let cats: Vec<String> = sqlx::query_scalar("SELECT category FROM transactions WHERE txn_id IN (?, ?)")
        .bind(spent["transaction"]["txn_id"].as_str().unwrap())
        .bind(back["transaction"]["txn_id"].as_str().unwrap())
        .fetch_all(&app.db)
        .await
        .unwrap();
    assert_eq!(cats, vec!["lent", "lent"]);

    // A small credit that happens to match a small spend is left alone.
    app.post("/api/ingest/parse", &me, json!({"text": format!("Sent Rs.200.00 From HDFC Bank A/C *1234 To CHAI On {d} Ref 430512300303")})).await;
    let small = app.post("/api/ingest/parse", &me, json!({"text": format!("Rs.200.00 credited to HDFC Bank A/c XX1234 on {d} from VPA amit@okicici (UPI Ref No 430512300304)")})).await.json;
    assert!(small["hint"].is_null(), "{small}");

    // An OTP from the phone is not a transaction: nothing to keep or show.
    let key = app.post("/api/ingest/key/rotate", &me, json!({})).await.json["key"].as_str().unwrap().to_string();
    let otp = json!({"text": "123456 is your OTP for txn of Rs 2300.00 at LEOPOLD CAFE on HDFC Bank Card 7420. Valid for 10 mins."});
    let res = app
        .call_with_headers(axum::http::Method::POST, "/api/hook/ingest", &[("x-ingest-key", key.as_str())], Some(otp))
        .await;
    assert_eq!(res.json["status"], "unrecognized");
    assert_eq!(app.get("/api/ingest/unrecognized", &me).await.json["count"], 0);
}
