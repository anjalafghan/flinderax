//! Fixed payments, income and settings through the API (`/api/plan/{commitment,income,settings}/*`,
//! the old bodies): each is its owner's alone; a payment every few months is read back through
//! `Freq::from_columns` and can be put off and back; only a monthly payment can be spread.

use axum::http::{Method, StatusCode};
use joy_next::{db::money::load_input, http::build_router_with, rules::money::bills, state::AppState};
use serde_json::{json, Value};
use time::macros::{date, datetime};

use crate::common::{app_with, Res, Session, TestApp, COUNTER};

async fn app() -> TestApp {
    // 5 Oct 2026, 10:00 in India.
    app_with(|s| s.at(datetime!(2026-10-05 04:30:00 UTC)), |_| axum::Router::new()).await
}

async fn person(t: &TestApp) -> Session {
    let real = TestApp { app: build_router_with(AppState::for_tests(t.db.clone()), axum::Router::new()), db: t.db.clone() };
    real.sign_up(&format!("plan{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed))).await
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

async fn account(t: &TestApp, s: &Session, name: &str, role: &str) -> String {
    let id = format!("a{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    t.exec(&format!(
        "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, balance_as_of, balance_source)
         VALUES ('{id}', '{}', '{name}', 'bank', 5000000, 5000000, '{role}', '2026-10-01T04:00:00Z', 'typed')",
        s.user_id
    ))
    .await;
    id
}

#[tokio::test]
async fn a_commitment_is_its_owners_alone_and_settings_reset_to_defaults() {
    let t = app().await;
    let (me, other) = (person(&t).await, person(&t).await);
    let theirs = account(&t, &other, "Theirs", "spending").await;
    let rent = json!({"label": "Rent", "amount_paise": 2_000_000, "day_of_month": 5, "category": "rent"});

    let mut paid_from_theirs = rent.clone();
    paid_from_theirs["account_id"] = json!(theirs);
    assert_eq!(post_as(&t, &me, "/api/plan/commitment/create", paid_from_theirs).await.status, StatusCode::BAD_REQUEST);

    let id = ok(&t, &me, "/api/plan/commitment/create", rent.clone()).await["id"].as_str().unwrap().to_string();
    let mut edit = rent.clone();
    edit["commitment_id"] = json!(id);
    edit["amount_paise"] = json!(1);
    assert_eq!(post_as(&t, &other, "/api/plan/commitment/update", edit).await.status, StatusCode::NOT_FOUND);
    assert_eq!(post_as(&t, &other, "/api/plan/commitment/delete", json!({"id": id})).await.status, StatusCode::NOT_FOUND);
    assert!(get_as(&t, &other, "/api/plan/commitment/list").await.json.as_array().unwrap().is_empty());
    let list = get_as(&t, &me, "/api/plan/commitment/list").await.json;
    assert_eq!(list[0]["amount_paise"], 2_000_000, "the other person's edit changed nothing");
    // The category's bucket, and a plain monthly cadence.
    assert_eq!((list[0]["bucket"].as_str(), list[0]["every_months"].as_i64(), list[0]["frequency"].as_str()), (Some("needs"), Some(1), Some("monthly")), "{list}");

    assert_eq!(post_as(&t, &me, "/api/plan/commitment/delete", json!({"id": id})).await.status, StatusCode::OK);
    assert_eq!(post_as(&t, &me, "/api/plan/commitment/delete", json!({"id": id})).await.status, StatusCode::NOT_FOUND);

    let defaults = get_as(&t, &me, "/api/plan/settings/get").await.json;
    assert_eq!((defaults["allocation_day"].as_i64(), defaults["recovery_months"].as_i64(), defaults["auto_post"].as_bool()), (Some(10), Some(3), Some(true)), "{defaults}");
    let mut changed = defaults.clone();
    changed["allocation_day"] = json!(15);
    changed["holder_names"] = json!("A KUMAR\nB KUMAR");
    changed["green_per_week_paise"] = json!(300_000);
    ok(&t, &me, "/api/plan/settings/update", changed).await;
    let now = get_as(&t, &me, "/api/plan/settings/get").await.json;
    assert_eq!((now["allocation_day"].as_i64(), now["holder_names"].as_str(), now["green_per_week_paise"].as_i64()), (Some(15), Some("A KUMAR\nB KUMAR"), Some(300_000)), "{now}");
    assert_eq!(get_as(&t, &other, "/api/plan/settings/get").await.json, defaults, "theirs are untouched");
    // Reset puts the budget back and keeps the holder names.
    ok(&t, &me, "/api/plan/settings/reset", json!({})).await;
    let mut expect = defaults.clone();
    expect["holder_names"] = json!("A KUMAR\nB KUMAR");
    assert_eq!(get_as(&t, &me, "/api/plan/settings/get").await.json, expect);
}

#[tokio::test]
async fn settings_are_checked_and_reach_the_engine() {
    let t = app().await;
    let me = person(&t).await;
    let base = get_as(&t, &me, "/api/plan/settings/get").await.json;
    for (key, value) in [
        ("spending_paise", json!(-1)),
        ("spending_bps", json!(10_001)),
        ("allocation_day", json!(32)),
        ("recovery_months", json!(0)),
        ("savings_floor_paise", json!(-5)),
        ("green_per_week_paise", json!(-1)),
        ("pays_next_month_from_day", json!(32)),
    ] {
        let mut bad = base.clone();
        bad[key] = value;
        let r = post_as(&t, &me, "/api/plan/settings/update", bad).await;
        assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{key}: {}", r.text);
    }
    let mut both = base.clone();
    both["spending_paise"] = json!(100);
    both["spending_bps"] = json!(100);
    assert_eq!(post_as(&t, &me, "/api/plan/settings/update", both).await.status, StatusCode::UNPROCESSABLE_ENTITY);

    // A household rule left out of a save keeps its stored value; 0 puts the default back.
    let mut set = base.clone();
    set["spending_paise"] = json!(2_000_000);
    set["pays_next_month_from_day"] = json!(25);
    ok(&t, &me, "/api/plan/settings/update", set).await;
    let mut older_page = base.clone();
    older_page.as_object_mut().unwrap().remove("pays_next_month_from_day");
    older_page["spending_paise"] = json!(2_000_000);
    ok(&t, &me, "/api/plan/settings/update", older_page).await;
    assert_eq!(get_as(&t, &me, "/api/plan/settings/get").await.json["pays_next_month_from_day"], 25);
    let summary = get_as(&t, &me, "/api/dashboard/summary").await.json;
    assert_eq!(summary["budget"]["spending_paise"], 2_000_000, "{}", summary["budget"]);
    let mut zero = base.clone();
    zero["pays_next_month_from_day"] = json!(0);
    ok(&t, &me, "/api/plan/settings/update", zero).await;
    assert_eq!(get_as(&t, &me, "/api/plan/settings/get").await.json["pays_next_month_from_day"], Value::Null);
}

#[tokio::test]
async fn income_is_its_owners_alone_and_reaches_the_engine() {
    let t = app().await;
    let (me, other) = (person(&t).await, person(&t).await);
    let hdfc = account(&t, &me, "HDFC", "spending").await;
    let theirs = account(&t, &other, "Theirs", "spending").await;
    assert_eq!(post_as(&t, &me, "/api/plan/income/create", json!({"label": "Salary", "amount_paise": 9_500_000, "day_of_month": 1, "account_id": theirs})).await.status, StatusCode::BAD_REQUEST);
    for bad in [json!({"label": "", "amount_paise": 1, "day_of_month": 1}), json!({"label": "x", "amount_paise": 0, "day_of_month": 1}), json!({"label": "x", "amount_paise": 1, "day_of_month": 0})] {
        assert_eq!(post_as(&t, &me, "/api/plan/income/create", bad.clone()).await.status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
    }
    let id = ok(&t, &me, "/api/plan/income/create", json!({"label": "Salary", "amount_paise": 9_500_000, "day_of_month": 1, "account_id": hdfc})).await["id"].as_str().unwrap().to_string();
    let list = get_as(&t, &me, "/api/plan/income/list").await.json;
    assert_eq!((list[0]["income_id"].as_str(), list[0]["amount_paise"].as_i64()), (Some(id.as_str()), Some(9_500_000)), "{list}");
    let r = get_as(&t, &me, "/api/dashboard/summary").await;
    assert_eq!(r.json["period"]["start"], "2026-10-01", "{}", r.text);

    let edit = json!({"income_id": id, "label": "Salary", "amount_paise": 1, "day_of_month": 30, "account_id": hdfc});
    assert_eq!(post_as(&t, &other, "/api/plan/income/update", edit).await.status, StatusCode::NOT_FOUND);
    assert_eq!(post_as(&t, &other, "/api/plan/income/delete", json!({"id": id})).await.status, StatusCode::NOT_FOUND);
    assert!(get_as(&t, &other, "/api/plan/income/list").await.json.as_array().unwrap().is_empty());
    ok(&t, &me, "/api/plan/income/update", json!({"income_id": id, "label": "Salary", "amount_paise": 9_000_000, "day_of_month": 30, "account_id": hdfc})).await;
    assert_eq!(get_as(&t, &me, "/api/dashboard/summary").await.json["period"]["start"], "2026-09-30");
    ok(&t, &me, "/api/plan/income/delete", json!({"id": id})).await;
    assert!(get_as(&t, &me, "/api/plan/income/list").await.json.as_array().unwrap().is_empty());
}

/// Every four months from October: due in February 2027, not in November 2026. (`/api/bills` is
/// Task 9's; this reads the engine's bill calendar from the same loader.)
#[tokio::test]
async fn perfume_every_four_months() {
    let t = app().await;
    let me = person(&t).await;
    let id = ok(&t, &me, "/api/plan/commitment/create",
        json!({"label": "Perfume", "amount_paise": 400_000, "day_of_month": 10, "category": "shopping", "frequency": "monthly", "every_months": 4, "first_month": "2026-10"})).await["id"]
        .as_str()
        .unwrap()
        .to_string();
    let list = get_as(&t, &me, "/api/plan/commitment/list").await.json;
    assert_eq!((list[0]["every_months"].as_i64(), list[0]["first_month"].as_str()), (Some(4), Some("2026-10")), "{list}");
    let mut conn = t.db.acquire().await.unwrap();
    let input = load_input(&mut conn, &me.user_id, date!(2026 - 10 - 05), 330).await.unwrap_or_else(|e| panic!("{}", e.1));
    let dates: Vec<String> = bills::calendar(&input, date!(2026 - 10 - 01), date!(2027 - 07 - 01))
        .into_iter()
        .filter(|b| b.commitment_id.as_deref() == Some(id.as_str()))
        .map(|b| b.date.to_string())
        .collect();
    assert_eq!(dates, ["2026-10-10", "2027-02-10", "2027-06-10"]);
}

#[tokio::test]
async fn a_cadence_is_checked() {
    let t = app().await;
    let me = person(&t).await;
    let base = json!({"label": "Service", "amount_paise": 300_000, "day_of_month": 10});
    for (extra, why) in [
        (json!({"every_months": 12}), "12 is yearly"),
        (json!({"every_months": 0}), "at least 1"),
        (json!({"every_months": 4}), "a first month is needed"),
        (json!({"every_months": 4, "first_month": "Oct"}), "a month looks like 2026-10"),
        (json!({"frequency": "yearly", "every_months": 4, "first_month": "2026-10"}), "yearly is every 12"),
        (json!({"every_months": 4, "first_month": "2026-12", "end_month": "2026-11"}), "never falls due"),
        (json!({"frequency": "weekly"}), "monthly or yearly"),
        (json!({"bucket": "fun"}), "needs, savings or wants"),
        (json!({"due_month": 13, "frequency": "yearly"}), "1 to 12"),
        (json!({"day_of_month": 32}), "1 to 31"),
        (json!({"amount_paise": 0}), "positive"),
    ] {
        let mut body = base.clone();
        for (k, v) in extra.as_object().unwrap() {
            body[k] = v.clone();
        }
        let r = post_as(&t, &me, "/api/plan/commitment/create", body).await;
        assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{why}: {}", r.text);
    }
    // every_months 1 is plain monthly: no first month is kept.
    ok(&t, &me, "/api/plan/commitment/create", json!({"label": "Gym", "amount_paise": 100_000, "day_of_month": 1, "every_months": 1, "first_month": "2026-10"})).await;
    let list = get_as(&t, &me, "/api/plan/commitment/list").await.json;
    assert_eq!((list[0]["every_months"].as_i64(), list[0]["first_month"].clone()), (Some(1), Value::Null));
}

#[tokio::test]
async fn spread_only_monthly() {
    let t = app().await;
    let me = person(&t).await;
    let hdfc = account(&t, &me, "HDFC", "spending").await;
    let yearly = json!({"label": "Gym", "amount_paise": 700_000, "day_of_month": 1, "account_id": hdfc, "frequency": "yearly", "due_month": 3, "spread": true});
    let r = post_as(&t, &me, "/api/plan/commitment/create", yearly).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.text);

    let donation = json!({"label": "donation", "amount_paise": 100_000, "day_of_month": 1, "account_id": hdfc, "category": "donation", "spread": true});
    let id = ok(&t, &me, "/api/plan/commitment/create", donation).await["id"].as_str().unwrap().to_string();
    let list = get_as(&t, &me, "/api/plan/commitment/list").await.json;
    assert_eq!(list[0]["spread"], true, "{list}");
    // An update that leaves `spread` out keeps it; made yearly, it stops being spread.
    ok(&t, &me, "/api/plan/commitment/update", json!({"commitment_id": id, "label": "donation", "amount_paise": 120_000, "day_of_month": 1, "account_id": hdfc})).await;
    assert_eq!(get_as(&t, &me, "/api/plan/commitment/list").await.json[0]["spread"], true);
    ok(&t, &me, "/api/plan/commitment/update", json!({"commitment_id": id, "label": "donation", "amount_paise": 120_000, "day_of_month": 1, "account_id": hdfc, "frequency": "yearly", "due_month": 4})).await;
    let list = get_as(&t, &me, "/api/plan/commitment/list").await.json;
    assert_eq!((list[0]["spread"].as_bool(), list[0]["frequency"].as_str()), (Some(false), Some("yearly")), "{list}");
}

/// The old `put_off` / `undo_put_off` months: put off twice, it keeps the month it was first due;
/// undone twice, it is back where it started.
#[tokio::test]
async fn put_off_then_undo() {
    let t = app().await;
    let me = person(&t).await;
    let id = ok(&t, &me, "/api/plan/commitment/create",
        json!({"label": "Perfume", "amount_paise": 400_000, "day_of_month": 16, "every_months": 4, "first_month": "2026-10"})).await["id"]
        .as_str()
        .unwrap()
        .to_string();
    let step = |path: &'static str| {
        let (t, me, id) = (&t, &me, id.clone());
        async move {
            let r = post_as(t, me, path, json!({"id": id})).await;
            (r.status, r.json["first_month"].clone(), r.json["waiting_from"].clone())
        }
    };
    let off = "/api/plan/commitment/put-off";
    let undo = "/api/plan/commitment/put-off/undo";
    assert_eq!(step(off).await, (StatusCode::OK, json!("2026-11"), json!("2026-10")));
    assert_eq!(step(off).await, (StatusCode::OK, json!("2026-12"), json!("2026-10")));
    assert_eq!(step(undo).await, (StatusCode::OK, json!("2026-11"), json!("2026-10")));
    assert_eq!(step(undo).await, (StatusCode::OK, json!("2026-10"), Value::Null));
    assert_eq!(step(undo).await.0, StatusCode::UNPROCESSABLE_ENTITY, "not put off");
    let list = get_as(&t, &me, "/api/plan/commitment/list").await.json;
    assert_eq!(list[0]["first_month"], "2026-10");

    // A plain monthly payment can't be put off; someone else's is not found.
    let rent = ok(&t, &me, "/api/plan/commitment/create", json!({"label": "Rent", "amount_paise": 100_000, "day_of_month": 1})).await["id"].as_str().unwrap().to_string();
    assert_eq!(post_as(&t, &me, off, json!({"id": rent})).await.status, StatusCode::UNPROCESSABLE_ENTITY);
    let other = person(&t).await;
    assert_eq!(post_as(&t, &other, off, json!({"id": id})).await.status, StatusCode::NOT_FOUND);

    // Put off, then edited with the same first month (an edit of the amount, as the form sends it):
    // still put off, so the page keeps saying so.
    step(off).await;
    ok(&t, &me, "/api/plan/commitment/update", json!({"commitment_id": id, "label": "Perfume", "amount_paise": 500_000, "day_of_month": 16, "frequency": "monthly", "every_months": 4, "first_month": "2026-11"})).await;
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM commitments WHERE commitment_id = '{id}' AND waiting_from = '2026-10' AND amount_paise = 500000")).await, 1);
    // Put off, then given a new first month: no longer waiting.
    ok(&t, &me, "/api/plan/commitment/update", json!({"commitment_id": id, "label": "Perfume", "amount_paise": 400_000, "day_of_month": 16, "first_month": "2027-01"})).await;
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM commitments WHERE commitment_id = '{id}' AND waiting_from IS NULL AND every_months = 4")).await, 1);
}

/// A refused fixed payment names the input it is about in `field` (the form shows it beside that
/// input), so the web never reads the message to find out.
#[tokio::test]
async fn a_refused_fixed_payment_names_its_field() {
    let t = app().await;
    let me = person(&t).await;
    let base = json!({"label": "Rent", "amount_paise": 100_000, "day_of_month": 5});
    let with = |k: &str, v: Value| {
        let mut b = base.clone();
        b[k] = v;
        b
    };
    let cases = [
        (with("label", json!("")), "label"),
        (with("amount_paise", json!(0)), "amount"),
        (with("day_of_month", json!(40)), "day"),
        (with("every_months", json!(12)), "every"),
        (with("every_months", json!(3)), "first"),
        (with("due_month", json!(13)), "due"),
        (with("category", json!("")), "category"),
        (json!({"label": "R", "amount_paise": 1000, "day_of_month": 5, "frequency": "yearly", "due_month": 3, "spread": true}), "spread"),
    ];
    for (body, field) in cases {
        let r = post_as(&t, &me, "/api/plan/commitment/create", body.clone()).await;
        assert_eq!((r.status, r.json["field"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some(field)), "{body}: {}", r.text);
    }
    // One with no input of its own has none.
    let r = post_as(&t, &me, "/api/plan/commitment/update", base).await;
    assert_eq!((r.status, r.json["field"].is_null()), (StatusCode::UNPROCESSABLE_ENTITY, true), "{}", r.text);
}

/// S6-R1: a payment paid by a card (its money is the card's pay-from account's), with an end and a
/// pause; the list shows them back. A card that is not yours, or a month that is not one, is refused.
#[tokio::test]
async fn a_card_paid_payment_with_an_end_and_a_pause() {
    let t = app().await;
    let (me, other) = (person(&t).await, person(&t).await);
    let kotak = account(&t, &me, "Kotak", "reserve").await;
    let card = format!("c{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    t.exec(&format!(
        "INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color, statement_day, due_day, pay_from_account_id)
         VALUES ('{card}', '{}', 'Main Card', 'ACME', 1, 2, 23, 13, '{kotak}')",
        me.user_id
    ))
    .await;
    let emi = json!({"label": "AC EMI", "amount_paise": 381_500, "day_of_month": 13, "category": "emi", "bucket": "savings", "card_id": card, "end_month": "2027-01"});
    assert_eq!(post_as(&t, &other, "/api/plan/commitment/create", emi.clone()).await.status, StatusCode::NOT_FOUND, "not their card");
    let id = ok(&t, &me, "/api/plan/commitment/create", emi.clone()).await["id"].as_str().unwrap().to_string();
    let list = get_as(&t, &me, "/api/plan/commitment/list").await.json;
    assert_eq!(
        (list[0]["card_id"].as_str(), list[0]["account_id"].as_str(), list[0]["end_month"].as_str(), list[0]["paused_until"].clone()),
        (Some(card.as_str()), Some(kotak.as_str()), Some("2027-01"), Value::Null),
        "paid from the card's pay-from account: {list}"
    );
    // Paused through December; an update that leaves card_id out keeps the card.
    let mut pause = emi.clone();
    pause.as_object_mut().unwrap().remove("card_id");
    pause["commitment_id"] = json!(id);
    pause["paused_until"] = json!("2026-12");
    ok(&t, &me, "/api/plan/commitment/update", pause.clone()).await;
    let list = get_as(&t, &me, "/api/plan/commitment/list").await.json;
    assert_eq!((list[0]["card_id"].as_str(), list[0]["paused_until"].as_str()), (Some(card.as_str()), Some("2026-12")));
    let mut conn = t.db.acquire().await.unwrap();
    let input = load_input(&mut conn, &me.user_id, date!(2026 - 12 - 05), 330).await.unwrap_or_else(|e| panic!("{}", e.1));
    let c = input.commitments.iter().find(|c| c.id == id).unwrap();
    assert!(c.is_card_emi() && c.is_paused(2026 * 12 + 11));
    drop(conn);
    // An empty value clears: paid from an account again, no pause.
    pause["card_id"] = json!("");
    pause["paused_until"] = json!("");
    pause["account_id"] = json!(kotak);
    ok(&t, &me, "/api/plan/commitment/update", pause.clone()).await;
    let list = get_as(&t, &me, "/api/plan/commitment/list").await.json;
    assert_eq!((list[0]["card_id"].clone(), list[0]["paused_until"].clone()), (Value::Null, Value::Null));
    pause["paused_until"] = json!("December");
    let r = post_as(&t, &me, "/api/plan/commitment/update", pause).await;
    assert_eq!((r.status, r.json["field"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("pause")), "{}", r.text);
}

/// S6-T11: only a monthly payment can be paid by a card for now (a yearly or every-few-months one
/// would drift between the hold and the bill), on create and on update.
#[tokio::test]
async fn only_a_monthly_payment_can_be_paid_by_a_card() {
    let t = app().await;
    let me = person(&t).await;
    let kotak = account(&t, &me, "Kotak", "reserve").await;
    let card = format!("c{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    t.exec(&format!(
        "INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color, statement_day, due_day, pay_from_account_id)
         VALUES ('{card}', '{}', 'Main Card', 'ACME', 1, 2, 23, 13, '{kotak}')",
        me.user_id
    ))
    .await;
    let msg = "Only monthly payments can be paid by a card for now";
    for extra in [json!({"frequency": "yearly", "due_month": 3}), json!({"frequency": "monthly", "every_months": 4, "first_month": "2027-01"})] {
        let mut body = json!({"label": "Perfume", "amount_paise": 500_000, "day_of_month": 5, "category": "shopping", "bucket": "wants", "card_id": card});
        body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        let r = post_as(&t, &me, "/api/plan/commitment/create", body.clone()).await;
        assert_eq!((r.status, r.json["message"].as_str().or(r.json["error"].as_str())), (StatusCode::UNPROCESSABLE_ENTITY, Some(msg)), "{body}: {}", r.text);
    }
    // A monthly one is fine; making it yearly later is refused, as is putting a yearly one on a card.
    let id = ok(&t, &me, "/api/plan/commitment/create", json!({"label": "Claude", "amount_paise": 244_400, "day_of_month": 5, "category": "subscriptions", "bucket": "wants", "card_id": card})).await["id"].as_str().unwrap().to_string();
    let r = post_as(&t, &me, "/api/plan/commitment/update", json!({"commitment_id": id, "label": "Claude", "amount_paise": 244_400, "day_of_month": 5, "frequency": "yearly", "due_month": 3})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.text);
    let yearly = ok(&t, &me, "/api/plan/commitment/create", json!({"label": "Insurance", "amount_paise": 900_000, "day_of_month": 5, "frequency": "yearly", "due_month": 3, "account_id": kotak})).await["id"].as_str().unwrap().to_string();
    let r = post_as(&t, &me, "/api/plan/commitment/update", json!({"commitment_id": yearly, "label": "Insurance", "amount_paise": 900_000, "day_of_month": 5, "card_id": card})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.text);
}
