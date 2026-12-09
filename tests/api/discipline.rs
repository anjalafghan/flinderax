//! Discipline (`/api/rewards/discipline`): weekly disciplines, the rewards they unlock and the fund,
//! set aside from savings, that pays for rewards with a cost.

use crate::common::TestApp;
use axum::http::StatusCode;
use serde_json::{json, Value};
use time::Duration;

const BASE: &str = "/api/rewards/discipline";

async fn ok(app: &TestApp, token: &str, path: &str, body: Value) -> Value {
    let res = app.post(&format!("{BASE}{path}"), token, body).await;
    assert_eq!(res.status, StatusCode::OK, "{path}: {}", res.text);
    res.json
}

async fn overview(app: &TestApp, token: &str) -> Value {
    let res = app.get(BASE, token).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.text);
    res.json
}

fn reward<'a>(o: &'a Value, id: &str) -> &'a Value {
    o["rewards"].as_array().unwrap().iter().find(|r| r["reward_id"] == id).unwrap()
}

#[tokio::test]
async fn keeping_a_week_unlocks_a_reward_paid_from_the_fund() {
    let app = TestApp::new().await;
    let me = app.user("disc").await;
    let today = joy::handlers::common::today_local();

    let gym = ok(&app, &me, "/create", json!({"name": "Gym", "per_week": 1})).await["id"].as_str().unwrap().to_string();
    let o = overview(&app, &me).await;
    assert_eq!(o["disciplines"][0]["this_week"]["kept"], false);
    assert_eq!(o["fund"]["monthly_paise"], Value::Null);

    // Ticks: today yes; tomorrow, and a day before it started, no.
    ok(&app, &me, "/check", json!({"discipline_id": gym, "day": today.to_string(), "done": true})).await;
    for day in [today + Duration::days(1), today - Duration::days(1)] {
        let res = app.post(&format!("{BASE}/check"), &me, json!({"discipline_id": gym, "day": day.to_string(), "done": true})).await;
        assert_eq!(res.status, StatusCode::BAD_REQUEST, "{day}: {}", res.text);
    }
    let o = overview(&app, &me).await;
    let d = &o["disciplines"][0];
    assert_eq!((d["this_week"]["kept"].as_bool(), d["run"].as_i64()), (Some(true), Some(1)), "{d}");
    assert_eq!(o["full_run"], 1);

    // A ₹500 reward after one kept week: earned, but the fund is empty.
    let shoes = ok(&app, &me, "/rewards/create", json!({"name": "Shoes", "discipline_id": gym, "weeks_target": 1, "cost_paise": 50_000})).await["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(reward(&overview(&app, &me).await, &shoes)["state"], "earned");
    let res = app.post(&format!("{BASE}/rewards/claim"), &me, json!({"reward_id": shoes})).await;
    assert_eq!(res.status, StatusCode::BAD_REQUEST, "{}", res.text);

    // ₹1,000 a month from savings: this month pays in at once.
    ok(&app, &me, "/fund", json!({"monthly_paise": 100_000})).await;
    assert_eq!(overview(&app, &me).await["fund"]["balance_paise"], 100_000);
    ok(&app, &me, "/rewards/claim", json!({"reward_id": shoes})).await;
    let o = overview(&app, &me).await;
    assert_eq!(o["fund"]["balance_paise"], 50_000);
    assert_eq!(reward(&o, &shoes)["state"], "claimed");
    assert_eq!(app.post(&format!("{BASE}/rewards/claim"), &me, json!({"reward_id": shoes})).await.status, StatusCode::CONFLICT);

    // Taking it back returns the money.
    ok(&app, &me, "/rewards/unclaim", json!({"reward_id": shoes})).await;
    assert_eq!(overview(&app, &me).await["fund"]["balance_paise"], 100_000);

    // A free reward for full weeks; one still locked.
    let lazy = ok(&app, &me, "/rewards/create", json!({"name": "A lazy Sunday", "weeks_target": 1})).await["id"].as_str().unwrap().to_string();
    let far = ok(&app, &me, "/rewards/create", json!({"name": "A weekend away", "weeks_target": 8})).await["id"].as_str().unwrap().to_string();
    ok(&app, &me, "/rewards/claim", json!({"reward_id": lazy})).await;
    let res = app.post(&format!("{BASE}/rewards/claim"), &me, json!({"reward_id": far})).await;
    assert_eq!(res.status, StatusCode::BAD_REQUEST, "{}", res.text);
    assert_eq!(reward(&overview(&app, &me).await, &far)["progress"], 1);

    // Changing the monthly amount rewrites this month only.
    ok(&app, &me, "/fund", json!({"monthly_paise": 200_000})).await;
    assert_eq!(overview(&app, &me).await["fund"]["paid_in_paise"], 200_000);

    // A second discipline not yet kept breaks the full week; a skip mends it, once.
    let read = ok(&app, &me, "/create", json!({"name": "Read", "per_week": 7})).await["id"].as_str().unwrap().to_string();
    assert_eq!(overview(&app, &me).await["full_run"], 0);
    let week = overview(&app, &me).await["disciplines"][1]["this_week"]["start"].as_str().unwrap().to_string();
    ok(&app, &me, "/skip", json!({"discipline_id": read, "week_start": week, "skip": true})).await;
    let o = overview(&app, &me).await;
    assert_eq!((o["disciplines"][1]["this_week"]["kept"].as_bool(), o["full_run"].as_i64()), (Some(true), Some(1)), "{o}");
    let res = app.post(&format!("{BASE}/skip"), &me, json!({"discipline_id": read, "week_start": week, "skip": true})).await;
    assert_eq!(res.status, StatusCode::BAD_REQUEST);
    ok(&app, &me, "/skip", json!({"discipline_id": read, "week_start": week, "skip": false})).await;
    assert_eq!(overview(&app, &me).await["disciplines"][1]["this_week"]["kept"], false);

    // Removing a discipline hides it and its rewards.
    ok(&app, &me, "/remove", json!({"discipline_id": read})).await;
    ok(&app, &me, "/remove", json!({"discipline_id": gym})).await;
    let o = overview(&app, &me).await;
    assert!(o["disciplines"].as_array().unwrap().is_empty());
    assert!(o["rewards"].as_array().unwrap().iter().all(|r| r["reward_id"] != shoes.as_str()));

    // In the export.
    let data = &app.get("/api/export", &me).await.json["data"];
    assert_eq!(data["disciplines"].as_array().unwrap().len(), 2);
    assert_eq!(data["discipline_fund_months"][0]["paid_in_paise"], 200_000);
}

#[tokio::test]
async fn someone_else_cannot_see_or_touch_your_disciplines() {
    let app = TestApp::new().await;
    let me = app.user("disc-a").await;
    let them = app.user("disc-b").await;
    let gym = ok(&app, &me, "/create", json!({"name": "Gym", "per_week": 3})).await["id"].as_str().unwrap().to_string();
    let r = ok(&app, &me, "/rewards/create", json!({"name": "Shoes", "discipline_id": gym, "weeks_target": 4})).await["id"].as_str().unwrap().to_string();

    assert!(overview(&app, &them).await["disciplines"].as_array().unwrap().is_empty());
    let today = joy::handlers::common::today_local().to_string();
    for (path, body) in [
        ("/check", json!({"discipline_id": gym, "day": today, "done": true})),
        ("/remove", json!({"discipline_id": gym})),
        ("/rewards/claim", json!({"reward_id": r})),
        ("/rewards/remove", json!({"reward_id": r})),
        ("/rewards/create", json!({"name": "x", "discipline_id": gym, "weeks_target": 1})),
    ] {
        let res = app.post(&format!("{BASE}{path}"), &them, body).await;
        assert_eq!(res.status, StatusCode::NOT_FOUND, "{path}: {}", res.text);
    }
}

#[tokio::test]
async fn the_fund_is_not_spare_money_in_the_reserve() {
    let app = TestApp::new().await;
    let me = app.user("disc-spare").await;
    let mk = |name: &str, role: &str, bal: i64| json!({"name": name, "kind": "bank", "balance_paise": bal, "role": role});
    for body in [mk("HDFC", "spending", 5_000_000), mk("Kotak", "reserve", 10_000_000)] {
        assert_eq!(app.post("/api/account/create", &me, body).await.status, StatusCode::OK);
    }
    let spare = |v: Value| v["reserve"]["spare_paise"].as_i64().unwrap();
    let before = spare(app.get("/api/plan/surplus", &me).await.json);
    assert!(before > 300_000, "{before}");
    ok(&app, &me, "/fund", json!({"monthly_paise": 300_000})).await;
    let after = spare(app.get("/api/plan/surplus", &me).await.json);
    assert_eq!(before - after, 300_000);
}

fn days_done(o: &Value, i: usize) -> Vec<String> {
    let d = &o["disciplines"][i];
    [&d["last_week"], &d["this_week"]]
        .iter()
        .filter_map(|w| w["days"].as_array())
        .flatten()
        .filter(|x| x["done"] == true)
        .map(|x| x["day"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn an_abstain_discipline_is_read_from_the_bank_feed() {
    let app = TestApp::new().await;
    let me = app.user("disc-abstain").await;
    let today = joy::handlers::common::today_local();
    let day = |n: i64| (today - Duration::days(n)).to_string();

    // Watching for words or a category is required.
    let res = app.post(&format!("{BASE}/create"), &me, json!({"name": "No delivery", "per_week": 7, "kind": "abstain"})).await;
    assert_eq!(res.status, StatusCode::BAD_REQUEST);
    let id = ok(&app, &me, "/create", json!({"name": "No delivery", "per_week": 7, "kind": "abstain", "watch_words": "Swiggy, zomato"})).await["id"]
        .as_str()
        .unwrap()
        .to_string();
    // Started three days ago; Swiggy two days ago.
    app.exec(&format!("UPDATE disciplines SET started_on = '{}' WHERE discipline_id = '{id}'", day(3))).await;
    let debit = |on: String, merchant: &str| json!({"occurred_on": on, "direction": "debit", "amount_paise": 35_000, "merchant": merchant, "category": "food"});
    for body in [debit(day(2), "CREDPAYSWIGGY1"), debit(day(1), "Blue Tokai")] {
        let res = app.post("/api/ingest/transactions/create", &me, body).await;
        assert_eq!(res.status, StatusCode::OK, "{}", res.text);
    }
    let o = overview(&app, &me).await;
    let mut done = days_done(&o, 0);
    done.sort();
    assert_eq!(done, vec![day(3), day(1)], "clean days only, and today isn't over");
    assert_eq!(o["disciplines"][0]["today_clean"], true);
    assert!(o["disciplines"][0]["this_week"]["days"].as_array().unwrap().iter().all(|d| d["can_change"] == false));

    // Nothing to tick by hand; a delivery today shows at once.
    let res = app.post(&format!("{BASE}/check"), &me, json!({"discipline_id": id, "day": today.to_string(), "done": true})).await;
    assert_eq!(res.status, StatusCode::BAD_REQUEST);
    app.post("/api/ingest/transactions/create", &me, debit(today.to_string(), "Zomato Media Private")).await;
    assert_eq!(overview(&app, &me).await["disciplines"][0]["today_clean"], false);
}

#[tokio::test]
async fn notes_stars_and_the_star_menu() {
    let app = TestApp::new().await;
    let me = app.user("disc-stars").await;
    let today = joy::handlers::common::today_local().to_string();
    let gym = ok(&app, &me, "/create", json!({"name": "Gym", "per_week": 1})).await["id"].as_str().unwrap().to_string();
    ok(&app, &me, "/check", json!({"discipline_id": gym, "day": today, "done": true, "note": "Upper body"})).await;
    // Ticking again without a note keeps the note.
    ok(&app, &me, "/check", json!({"discipline_id": gym, "day": today, "done": true})).await;
    let o = overview(&app, &me).await;
    let d = &o["disciplines"][0];
    assert_eq!((d["done_today"].as_bool(), d["today_note"].as_str()), (Some(true), Some("Upper body")));
    assert_eq!((d["stars"].as_i64(), d["skips_left"].as_i64(), d["best_run"].as_i64()), (Some(1), Some(1), Some(1)));
    assert_eq!(o["stars"]["balance"], 1);

    let lazy = ok(&app, &me, "/perks/create", json!({"name": "Lazy morning", "note": "No alarms", "stars": 1})).await["id"].as_str().unwrap().to_string();
    let film = ok(&app, &me, "/perks/create", json!({"name": "Pick the film", "stars": 2})).await["id"].as_str().unwrap().to_string();
    let res = app.post(&format!("{BASE}/perks/spend"), &me, json!({"perk_id": film})).await;
    assert_eq!(res.status, StatusCode::BAD_REQUEST, "{}", res.text);
    ok(&app, &me, "/perks/spend", json!({"perk_id": lazy})).await;
    let o = overview(&app, &me).await;
    assert_eq!((o["stars"]["earned"].as_i64(), o["stars"]["balance"].as_i64()), (Some(1), Some(0)));
    assert_eq!(o["stars"]["recent"][0]["name"], "Lazy morning");
    assert_eq!(app.post(&format!("{BASE}/perks/spend"), &me, json!({"perk_id": lazy})).await.status, StatusCode::BAD_REQUEST);

    // Stopping a discipline banks its stars: the balance can't go below what was spent.
    ok(&app, &me, "/remove", json!({"discipline_id": gym})).await;
    assert_eq!(overview(&app, &me).await["stars"]["earned"], 1);
}

#[tokio::test]
async fn a_partner_reward_is_owed_by_the_partner_and_either_marks_it_done() {
    let app = TestApp::new().await;
    let (a, b) = (app.user("disc-rohit").await, app.user("disc-neha").await);
    let alone = app.user("disc-alone").await;
    let today = joy::handlers::common::today_local().to_string();

    let gym = ok(&app, &alone, "/create", json!({"name": "Gym", "per_week": 1})).await["id"].as_str().unwrap().to_string();
    let res = app.post(&format!("{BASE}/rewards/create"), &alone, json!({"name": "Massage", "kind": "partner", "discipline_id": gym, "weeks_target": 1})).await;
    assert_eq!(res.status, StatusCode::BAD_REQUEST, "no partner yet");

    assert!(app.post("/api/couple/create", &a, json!({})).await.status.is_success());
    let code = app.post("/api/couple/invite", &a, json!({})).await.json["code"].as_str().unwrap().to_string();
    assert!(app.post("/api/couple/join", &b, json!({"code": code})).await.status.is_success());

    let gym = ok(&app, &a, "/create", json!({"name": "Gym", "per_week": 1})).await["id"].as_str().unwrap().to_string();
    let massage = ok(&app, &a, "/rewards/create", json!({"name": "Back massage", "kind": "partner", "discipline_id": gym, "weeks_target": 1, "cost_paise": 99_900}))
        .await["id"]
        .as_str()
        .unwrap()
        .to_string();
    let wild = ok(&app, &a, "/rewards/create", json!({"name": "Pick a slip", "kind": "wildcard", "weeks_target": 1})).await["id"].as_str().unwrap().to_string();
    // Not owed until it is claimed; the partner sees nothing else of yours.
    let ob = overview(&app, &b).await;
    assert!(ob["owed_by_me"].as_array().unwrap().is_empty());
    assert!(ob["disciplines"].as_array().unwrap().is_empty());

    ok(&app, &a, "/check", json!({"discipline_id": gym, "day": today, "done": true})).await;
    ok(&app, &a, "/rewards/claim", json!({"reward_id": massage})).await;
    ok(&app, &a, "/rewards/claim", json!({"reward_id": wild})).await;
    let oa = overview(&app, &a).await;
    assert_eq!(reward(&oa, &massage)["cost_paise"], 0, "a partner reward costs nothing from the fund");
    assert!(oa["partner_name"].as_str().unwrap().starts_with("disc-neha"));
    let ob = overview(&app, &b).await;
    assert_eq!(ob["owed_by_me"].as_array().unwrap().len(), 1);
    assert_eq!(ob["owed_by_me"][0]["name"], "Back massage");

    // Someone else can't mark it; the partner can, once; then it can't be unclaimed.
    let stranger = app.user("disc-stranger").await;
    assert_eq!(app.post(&format!("{BASE}/rewards/done"), &stranger, json!({"reward_id": massage})).await.status, StatusCode::NOT_FOUND);
    ok(&app, &b, "/rewards/done", json!({"reward_id": massage})).await;
    assert_eq!(app.post(&format!("{BASE}/rewards/done"), &a, json!({"reward_id": massage})).await.status, StatusCode::NOT_FOUND);
    assert!(overview(&app, &b).await["owed_by_me"].as_array().unwrap().is_empty());
    assert!(reward(&overview(&app, &a).await, &massage)["done_on"].is_string());
    assert_eq!(app.post(&format!("{BASE}/rewards/unclaim"), &a, json!({"reward_id": massage})).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn reading_the_fund_never_writes_and_past_months_keep_their_amount() {
    use joy::planner::{dates::month_key_of_index, month_index};
    let app = TestApp::new().await;
    let me = app.user("disc-fund").await;
    let this = month_index(joy::handlers::common::today_local());
    ok(&app, &me, "/fund", json!({"monthly_paise": 100_000})).await;
    let months = |data: &Value| data["discipline_fund_months"].as_array().unwrap().len();
    // Set up two months ago: those two count at once, but reading writes nothing down.
    app.exec(&format!("UPDATE discipline_fund SET since = '{}'", month_key_of_index(this - 2))).await;
    for _ in 0..2 {
        assert_eq!(overview(&app, &me).await["fund"]["paid_in_paise"], 300_000);
    }
    assert_eq!(app.get("/api/plan/surplus", &me).await.status, StatusCode::OK);
    assert_eq!(months(&app.get("/api/export", &me).await.json["data"]), 1);

    // A new amount applies from this month on; the two before keep ₹1,000.
    ok(&app, &me, "/fund", json!({"monthly_paise": 250_000})).await;
    assert_eq!(overview(&app, &me).await["fund"]["paid_in_paise"], 450_000);
    let data = &app.get("/api/export", &me).await.json["data"];
    assert_eq!(months(data), 3);
    let mut paid: Vec<(String, i64)> = data["discipline_fund_months"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| (m["month"].as_str().unwrap().to_string(), m["paid_in_paise"].as_i64().unwrap()))
        .collect();
    paid.sort();
    assert_eq!(paid.iter().map(|p| p.1).collect::<Vec<_>>(), vec![100_000, 100_000, 250_000]);
}

#[tokio::test]
async fn a_note_can_be_cleared_and_removed_rewards_free_their_place() {
    let app = TestApp::new().await;
    let me = app.user("disc-note").await;
    let today = joy::handlers::common::today_local().to_string();
    let gym = ok(&app, &me, "/create", json!({"name": "Gym", "per_week": 1})).await["id"].as_str().unwrap().to_string();
    ok(&app, &me, "/check", json!({"discipline_id": gym, "day": today, "done": true, "note": "Upper body"})).await;
    ok(&app, &me, "/check", json!({"discipline_id": gym, "day": today, "done": true, "note": ""})).await;
    assert_eq!(overview(&app, &me).await["disciplines"][0]["today_note"], "");

    // A hundred old rewards, removed or claimed, don't stop a new one.
    let r = ok(&app, &me, "/rewards/create", json!({"name": "Shoes", "weeks_target": 1})).await["id"].as_str().unwrap().to_string();
    app.exec(&format!(
        "INSERT INTO discipline_rewards (reward_id, user_id, discipline_id, kind, name, weeks_target, cost_paise, set_on, archived)
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 100)
         SELECT 'old-' || i, user_id, discipline_id, kind, name, weeks_target, cost_paise, set_on, 1 FROM n, discipline_rewards WHERE reward_id = '{r}'"
    ))
    .await;
    ok(&app, &me, "/rewards/create", json!({"name": "Socks", "weeks_target": 1})).await;
}

#[tokio::test]
async fn starting_mid_week_asks_only_for_the_days_left() {
    let app = TestApp::new().await;
    let me = app.user("disc-midweek").await;
    let today = joy::handlers::common::today_local();
    // Weeks start on Monday unless changed.
    let left = 7 - i64::from(today.weekday().number_days_from_monday());
    ok(&app, &me, "/create", json!({"name": "Read", "per_week": 7})).await;
    ok(&app, &me, "/create", json!({"name": "Gym", "per_week": 3})).await;
    let o = overview(&app, &me).await;
    assert_eq!(o["disciplines"][0]["this_week"]["need"], left);
    assert_eq!(o["disciplines"][1]["this_week"]["need"], left.min(3));
}

#[tokio::test]
async fn stopping_a_missed_discipline_does_not_make_past_weeks_full() {
    let app = TestApp::new().await;
    let me = app.user("disc-stop").await;
    let today = joy::handlers::common::today_local();
    let monday = today - Duration::days(i64::from(today.weekday().number_days_from_monday()));
    let (w1, w2) = (monday - Duration::days(14), monday - Duration::days(7));
    let gym = ok(&app, &me, "/create", json!({"name": "Gym", "per_week": 1})).await["id"].as_str().unwrap().to_string();
    let read = ok(&app, &me, "/create", json!({"name": "Read", "per_week": 1})).await["id"].as_str().unwrap().to_string();
    let wild = ok(&app, &me, "/rewards/create", json!({"name": "Pick a slip", "kind": "wildcard", "weeks_target": 2})).await["id"].as_str().unwrap().to_string();
    // Both started two weeks back; Read was kept both weeks, Gym neither.
    app.exec(&format!("UPDATE disciplines SET started_on = '{w1}' WHERE discipline_id IN ('{gym}', '{read}')")).await;
    app.exec(&format!("UPDATE discipline_rewards SET set_on = '{w1}' WHERE reward_id = '{wild}'")).await;
    app.exec(&format!(
        "INSERT INTO discipline_checks (discipline_id, user_id, day, note)
         SELECT '{read}', user_id, d, '' FROM disciplines, (SELECT '{w1}' AS d UNION SELECT '{w2}') WHERE discipline_id = '{read}'"
    ))
    .await;
    assert_eq!(reward(&overview(&app, &me).await, &wild)["progress"], 0);

    ok(&app, &me, "/remove", json!({"discipline_id": gym})).await;
    let o = overview(&app, &me).await;
    assert_eq!(o["disciplines"][0]["best_run"], 2, "Read kept both weeks");
    assert_eq!((reward(&o, &wild)["progress"].as_i64(), o["full_run"].as_i64()), (Some(0), Some(0)), "{o}");
    assert_eq!(app.post(&format!("{BASE}/rewards/claim"), &me, json!({"reward_id": wild})).await.status, StatusCode::BAD_REQUEST);
}
