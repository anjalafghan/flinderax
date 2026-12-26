//! Goals through the API (`/api/goals/*`, the old bodies): `GET /api/goals` is the engine's goal
//! plan, the same figures the summary shows; a goal can be skipped for a pay period until its money
//! has gone to the reserve; one that comes round again starts over when bought; spare money in the
//! reserve is recorded (never moved), and a stale figure is refused.

use axum::http::{Method, StatusCode};
use serde_json::{json, Value};
use time::macros::datetime;

use crate::common::{app_with, Res, Session, TestApp, COUNTER, real_person};

async fn app() -> TestApp {
    // 5 Oct 2026, 10:00 in India.
    app_with(|s| s.at(datetime!(2026-10-05 04:30:00 UTC)), |_| axum::Router::new()).await
}

async fn person(t: &TestApp) -> Session {
    real_person(t, "goals").await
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

async fn exec(t: &TestApp, s: &Session, p: &str, sql: &str) {
    t.exec(&sql.replace("{u}", &s.user_id).replace("{p}", p)).await;
}

/// HDFC spending ₹50,000 and Kotak reserve ₹3,00,000 (known on 1 Oct), pay of ₹1,00,000 on the 1st
/// into HDFC. Returns the id prefix.
async fn seed(t: &TestApp, s: &Session) -> String {
    let p = format!("g{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    exec(t, s, &p, "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, balance_as_of, balance_source) VALUES
        ('{p}hdfc', '{u}', 'HDFC', 'bank', 5000000, 5000000, 'spending', '2026-10-01T04:00:00Z', 'typed'),
        ('{p}kotak', '{u}', 'Kotak', 'bank', 30000000, 30000000, 'reserve', '2026-10-01T04:00:00Z', 'typed')").await;
    exec(t, s, &p, "INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at)
        VALUES ('{p}pay', '{u}', 'Salary', 10000000, 1, '{p}hdfc', '2026-01-01T00:00:00Z')").await;
    p
}

fn find<'a>(goals: &'a Value, id: &str) -> &'a Value {
    goals["goals"].as_array().unwrap().iter().find(|g| g["id"] == id).unwrap_or_else(|| panic!("no {id} in {goals}"))
}

async fn goals(t: &TestApp, s: &Session) -> Value {
    let r = get_as(t, s, "/api/goals").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json
}

async fn create(t: &TestApp, s: &Session, body: Value) -> String {
    ok(t, s, "/api/goals/create", body).await["goal_id"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn goals_and_summary_agree() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let a = create(&t, &s, json!({"name": "Backup", "kind": "emergency", "target_paise": 20_000_000, "account_id": format!("{p}kotak")})).await;
    let b = create(&t, &s, json!({"name": "Bag", "target_paise": 600_000, "target_date": "2027-03-01", "bucket": "wants", "priority": 2})).await;
    let g = goals(&t, &s).await;
    let summary = get_as(&t, &s, "/api/dashboard/summary").await.json;
    for id in [&a, &b] {
        let in_summary = summary["budget"]["goals"].as_array().unwrap().iter().find(|x| x["id"] == id.as_str()).unwrap();
        assert_eq!(find(&g, id)["this_month_paise"], in_summary["this_month_paise"], "{id}");
        assert_eq!(find(&g, id)["saved_paise"], in_summary["saved_paise"], "{id}");
    }
    assert!(find(&g, &b)["this_month_paise"].as_i64().unwrap() > 0, "{g}");
    // The edit form's fields come back, and the reserve's earmarks are the summary's.
    assert_eq!((find(&g, &a)["kind"].as_str(), find(&g, &b)["target_date"].as_str()), (Some("emergency"), Some("2027-03-01")));
    let reserve = summary["accounts"].as_array().unwrap().iter().find(|x| x["role"] == "reserve").unwrap();
    assert_eq!(&g["reserve"], reserve);
}

#[tokio::test]
async fn a_goal_is_checked_and_its_owners_alone() {
    let t = app().await;
    let (s, other) = (person(&t).await, person(&t).await);
    let p = seed(&t, &s).await;
    for bad in [
        json!({"name": " ", "target_paise": 100}),
        json!({"name": "x", "target_paise": 0}),
        json!({"name": "x", "target_paise": 100, "kind": "house"}),
        json!({"name": "x", "target_paise": 100, "target_date": "soon"}),
        json!({"name": "x", "target_paise": 100, "bucket": "wants", "repeat_months": 4}),
        json!({"name": "x", "target_paise": 100, "bucket": "wants"}),
        json!({"name": "x", "target_paise": 100, "kind": "emergency", "bucket": "wants", "target_date": "2027-01-01"}),
        json!({"name": "x", "target_paise": 100, "hold": "elsewhere"}),
        json!({"name": "x", "target_paise": 100, "repeat_months": 25, "target_date": "2027-01-01"}),
    ] {
        let r = post_as(&t, &s, "/api/goals/create", bad.clone()).await;
        assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}: {}", r.text);
    }
    let theirs = post_as(&t, &other, "/api/goals/create", json!({"name": "x", "target_paise": 100, "account_id": format!("{p}kotak")})).await;
    assert_eq!(theirs.status, StatusCode::BAD_REQUEST, "someone else's account");

    let id = create(&t, &s, json!({"name": "Trip", "target_paise": 1_000_000, "target_date": "2027-04-01"})).await;
    let edit = json!({"goal_id": id, "name": "Trip", "target_paise": 1, "target_date": "2027-04-01"});
    assert_eq!(post_as(&t, &other, "/api/goals/update", edit.clone()).await.status, StatusCode::NOT_FOUND);
    for path in ["/api/goals/archive", "/api/goals/unarchive", "/api/goals/bought"] {
        assert_eq!(post_as(&t, &other, path, json!({"goal_id": id})).await.status, StatusCode::NOT_FOUND, "{path}");
    }
    assert_eq!(post_as(&t, &other, "/api/goals/contribute", json!({"goal_id": id, "amount_paise": 100})).await.status, StatusCode::NOT_FOUND);
    assert_eq!(post_as(&t, &other, "/api/goals/skip", json!({"goal_id": id, "skip": true})).await.status, StatusCode::NOT_FOUND);
    assert!(goals(&t, &other).await["goals"].as_array().unwrap().is_empty());

    ok(&t, &s, "/api/goals/update", json!({"goal_id": id, "name": "Trip away", "target_paise": 1_200_000, "target_date": "2027-04-01"})).await;
    assert_eq!(find(&goals(&t, &s).await, &id)["target_paise"], 1_200_000);

    // Money logged by hand counts as saved; zero is refused.
    assert_eq!(post_as(&t, &s, "/api/goals/contribute", json!({"goal_id": id, "amount_paise": 0})).await.status, StatusCode::UNPROCESSABLE_ENTITY);
    ok(&t, &s, "/api/goals/contribute", json!({"goal_id": id, "amount_paise": 250_000, "note": "birthday"})).await;
    assert_eq!(find(&goals(&t, &s).await, &id)["saved_paise"], 250_000);

    // Put away and back, with its history.
    ok(&t, &s, "/api/goals/archive", json!({"goal_id": id})).await;
    assert!(goals(&t, &s).await["goals"].as_array().unwrap().is_empty());
    let archived = get_as(&t, &s, "/api/goals/archived").await.json;
    assert_eq!((archived[0]["goal_id"].as_str(), archived[0]["saved_paise"].as_i64()), (Some(id.as_str()), Some(250_000)), "{archived}");
    assert!(get_as(&t, &other, "/api/goals/archived").await.json.as_array().unwrap().is_empty());
    ok(&t, &s, "/api/goals/unarchive", json!({"goal_id": id})).await;
    assert_eq!(find(&goals(&t, &s).await, &id)["saved_paise"], 250_000);
}

/// Skipping moves the date a month later and gives the share to spend; putting it back undoes both.
#[tokio::test]
async fn a_goal_is_skipped_and_put_back() {
    let t = app().await;
    let s = person(&t).await;
    seed(&t, &s).await;
    let id = create(&t, &s, json!({"name": "Perfume", "target_paise": 400_000, "target_date": "2027-02-01", "bucket": "wants", "repeat_months": 4})).await;
    let before = find(&goals(&t, &s).await, &id).clone();
    let share = before["this_month_paise"].as_i64().unwrap();
    assert!(share > 0 && before["can_skip"] == true && before["repeat_months"] == 4, "{before}");
    let summary = get_as(&t, &s, "/api/dashboard/summary").await.json;

    ok(&t, &s, "/api/goals/skip", json!({"goal_id": id, "skip": true})).await;
    let skipped = find(&goals(&t, &s).await, &id).clone();
    assert_eq!((skipped["status"].as_str(), skipped["this_month_paise"].as_i64()), (Some("skipped"), Some(0)), "{skipped}");
    assert!(skipped["skipped_paise"].as_i64().unwrap() > 0, "what it would have taken, now to spend: {skipped}");
    assert_eq!(skipped["target_date"], "2027-03-01");
    let after = get_as(&t, &s, "/api/dashboard/summary").await.json;
    assert_eq!(after["budget"]["allocation_paise"].as_i64().unwrap(), summary["budget"]["allocation_paise"].as_i64().unwrap() - share);
    // Skipping again is a no-op (the date moves once).
    ok(&t, &s, "/api/goals/skip", json!({"goal_id": id, "skip": true})).await;
    assert_eq!(find(&goals(&t, &s).await, &id)["target_date"], "2027-03-01");

    ok(&t, &s, "/api/goals/skip", json!({"goal_id": id, "skip": false})).await;
    let back = find(&goals(&t, &s).await, &id).clone();
    assert_eq!((back["target_date"].clone(), back["this_month_paise"].clone()), (before["target_date"].clone(), before["this_month_paise"].clone()));
}

/// A later month is skipped ahead of time (`month`): only that pay period's skip row and the date
/// move, this month is untouched; again is a no-op, putting it back undoes it, a passed month or a
/// bad one is refused, and this month's own `month` is the ordinary skip.
#[tokio::test]
async fn a_later_month_is_skipped_ahead() {
    let t = app().await;
    let s = person(&t).await;
    seed(&t, &s).await;
    let other = person(&t).await;
    let want = create(&t, &s, json!({"name": "Clothes", "target_paise": 220_000, "target_date": "2027-06-10", "bucket": "wants"})).await;
    let need = create(&t, &s, json!({"name": "Backup", "target_paise": 5_000_000, "target_date": "2027-09-01"})).await;
    let skips = |id: &str, key: &str| format!("SELECT COUNT(*) FROM goal_skips WHERE goal_id = '{id}' AND period_key LIKE '{key}'");
    let before = find(&goals(&t, &s).await, &want).clone();

    assert_eq!(post_as(&t, &other, "/api/goals/skip", json!({"goal_id": want, "skip": true, "month": "2027-01"})).await.status, StatusCode::NOT_FOUND);
    for id in [&want, &need] {
        ok(&t, &s, "/api/goals/skip", json!({"goal_id": id, "skip": true, "month": "2027-01"})).await;
        ok(&t, &s, "/api/goals/skip", json!({"goal_id": id, "skip": true, "month": "2027-01"})).await;
        assert_eq!((t.scalar(&skips(id, "%")).await, t.scalar(&skips(id, "2027-01-01")).await), (1, 1), "the January pay period, once");
    }
    let g = goals(&t, &s).await;
    let (w, n) = (find(&g, &want), find(&g, &need));
    assert_eq!((w["target_date"].as_str(), n["target_date"].as_str()), (Some("2027-07-10"), Some("2027-10-01")), "each a month later, once");
    assert_eq!((w["status"].clone(), w["this_month_paise"].as_i64().unwrap() > 0), (before["status"].clone(), true), "this month is untouched: {w}");

    ok(&t, &s, "/api/goals/skip", json!({"goal_id": want, "skip": false, "month": "2027-01"})).await;
    assert_eq!(t.scalar(&skips(&want, "%")).await, 0);
    assert_eq!(find(&goals(&t, &s).await, &want)["target_date"], "2027-06-10");

    for bad in ["2026-09", "June", "2027-13"] {
        let r = post_as(&t, &s, "/api/goals/skip", json!({"goal_id": want, "skip": true, "month": bad})).await;
        assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}: {}", r.text);
    }
    ok(&t, &s, "/api/goals/skip", json!({"goal_id": want, "skip": true, "month": "2026-10"})).await;
    assert_eq!(find(&goals(&t, &s).await, &want)["status"], "skipped", "this month's own month is the ordinary skip");
}

/// Review focus 4: once this period's money for a need goal has gone to the reserve it is saved,
/// so it can no longer be skipped (the old rule). A need kept in the spending account still can be.
/// (S3-9: an envelope goes through the envelope pause instead, `money::wants`.)
#[tokio::test]
async fn skip_after_the_move_is_refused() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let id = create(&t, &s, json!({"name": "Backup", "target_paise": 5_000_000, "target_date": "2027-03-01", "account_id": format!("{p}kotak")})).await;
    let kept = create(&t, &s, json!({"name": "Shoes", "target_paise": 100_000_000, "target_date": "2027-06-01", "hold": "keep", "priority": 2})).await;
    let summary = get_as(&t, &s, "/api/dashboard/summary").await.json;
    let start = summary["period"]["start"].as_str().unwrap().to_string();
    let allocation = summary["budget"]["allocation_paise"].as_i64().unwrap();
    assert!(allocation > 0, "{}", summary["budget"]);
    // This period's savings moved to Kotak.
    ok(&t, &s, "/api/moves/record", json!({"kind": "allocation", "key": start, "amount_paise": allocation, "mode": "moved",
        "from_account_id": format!("{p}hdfc"), "to_account_id": format!("{p}kotak")})).await;
    let g = goals(&t, &s).await;
    let moved: i64 = t.scalar(&format!("SELECT COALESCE(SUM(amount_paise), 0) FROM goal_contributions WHERE goal_id = '{id}' AND period_key = '{start}'")).await;
    assert!(moved > 0, "the move filled the goal's share: {g}");
    assert_eq!(find(&g, &id)["can_skip"], false, "{g}");

    let r = post_as(&t, &s, "/api/goals/skip", json!({"goal_id": id, "skip": true})).await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{}", r.text);
    assert!(r.json["message"].as_str().unwrap().contains("Kotak"), "{}", r.text);
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM goal_skips WHERE goal_id = '{id}'")).await, 0);
    assert_eq!(find(&goals(&t, &s).await, &id)["target_date"], "2027-03-01", "the date did not move");

    // Kept in the spending account: it can be skipped any time.
    assert_eq!(find(&g, &kept)["can_skip"], true, "{g}");
    ok(&t, &s, "/api/goals/skip", json!({"goal_id": kept, "skip": true})).await;
    assert_eq!(find(&goals(&t, &s).await, &kept)["status"], "skipped");
}

#[tokio::test]
async fn bought_restarts_a_repeat_goal() {
    let t = app().await;
    let s = person(&t).await;
    seed(&t, &s).await;
    let id = create(&t, &s, json!({"name": "Perfume", "target_paise": 400_000, "target_date": "2027-02-01", "bucket": "wants", "repeat_months": 4})).await;
    ok(&t, &s, "/api/goals/contribute", json!({"goal_id": id, "amount_paise": 400_000})).await;
    ok(&t, &s, "/api/goals/bought", json!({"goal_id": id})).await;
    let g = find(&goals(&t, &s).await, &id).clone();
    assert_eq!((g["saved_paise"].as_i64(), g["target_date"].as_str()), (Some(0), Some("2027-06-01")), "{g}");
    let (amount, note): (i64, String) = sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT amount_paise, note FROM goal_contributions WHERE goal_id = '{id}' AND amount_paise < 0")))
        .fetch_one(&t.db)
        .await
        .unwrap();
    assert_eq!((amount, note.as_str()), (-400_000, "Bought"));

    // A goal that does not come round again is put away when bought.
    let once = create(&t, &s, json!({"name": "Bag", "target_paise": 100_000, "target_date": "2027-01-01", "bucket": "wants"})).await;
    ok(&t, &s, "/api/goals/bought", json!({"goal_id": once})).await;
    assert!(goals(&t, &s).await["goals"].as_array().unwrap().iter().all(|x| x["id"] != once.as_str()));
    assert_eq!(get_as(&t, &s, "/api/goals/archived").await.json[0]["goal_id"], once.as_str());
}

/// A yearly bill from the reserve due within 90 days, nothing set aside, and money to spare.
async fn spare_setup(t: &TestApp, s: &Session) -> (String, String, Value) {
    let p = seed(t, s).await;
    let bill = ok(t, s, "/api/plan/commitment/create",
        json!({"label": "Internet", "amount_paise": 750_000, "day_of_month": 16, "account_id": format!("{p}kotak"), "frequency": "yearly", "due_month": 12})).await["id"]
        .as_str()
        .unwrap()
        .to_string();
    let r = get_as(t, s, "/api/plan/surplus").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    (p, bill, r.json["reserve"].clone())
}

#[tokio::test]
async fn stale_spare_is_409() {
    let t = app().await;
    let s = person(&t).await;
    let (p, bill, plan) = spare_setup(&t, &s).await;
    let spare = plan["spare_paise"].as_i64().unwrap();
    let step = &plan["steps"][0];
    assert_eq!((step["kind"].as_str(), step["id"].as_str(), step["due_on"].as_str()), (Some("bill"), Some(bill.as_str()), Some("2026-12-16")), "{plan}");
    let summary = get_as(&t, &s, "/api/dashboard/summary").await.json;
    assert_eq!(summary["spare"], plan, "the plan's own spare");
    let need = step["amount_paise"].as_i64().unwrap();
    assert!(need > 0 && spare > need, "{plan}");

    let r = post_as(&t, &s, "/api/plan/spare/apply", json!({"spare_paise": spare - 100})).await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{}", r.text);
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM bill_set_asides WHERE commitment_id = '{bill}'")).await, 0, "nothing applied");

    let after = ok(&t, &s, "/api/plan/spare/apply", json!({"spare_paise": spare})).await;
    let (due, amount): (String, i64) = sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT due_on, amount_paise FROM bill_set_asides WHERE commitment_id = '{bill}'")))
        .fetch_one(&t.db)
        .await
        .unwrap();
    assert_eq!((due.as_str(), amount), ("2026-12-16", need));
    assert!(after["reserve"]["steps"].as_array().unwrap().iter().all(|x| x["kind"] != "bill"), "the bill is covered: {after}");
    // Recording it moved no money.
    assert_eq!(t.scalar(&format!("SELECT balance_paise FROM accounts WHERE account_id = '{p}kotak'")).await, 30_000_000);
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM balance_moves WHERE account_id IN ('{p}kotak', '{p}hdfc')")).await, 0);
}

/// The old test: the next bill in full, then the goal that is behind; nothing left to apply is a 400.
#[tokio::test]
async fn spare_covers_the_next_bill_then_a_goal_that_is_behind() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    ok(&t, &s, "/api/plan/commitment/create",
        json!({"label": "Internet", "amount_paise": 750_000, "day_of_month": 16, "account_id": format!("{p}kotak"), "frequency": "yearly", "due_month": 11})).await;
    // ₹50,00,000 by the new year: far behind with nothing saved.
    let goal = create(&t, &s, json!({"name": "Backup", "target_paise": 500_000_000, "target_date": "2027-01-01", "account_id": format!("{p}kotak")})).await;
    let plan = get_as(&t, &s, "/api/plan/surplus").await.json["reserve"].clone();
    let spare = plan["spare_paise"].as_i64().unwrap();
    let steps: Vec<(&str, i64)> = plan["steps"].as_array().unwrap().iter().map(|x| (x["kind"].as_str().unwrap(), x["amount_paise"].as_i64().unwrap())).collect();
    assert_eq!(steps.iter().map(|x| x.0).collect::<Vec<_>>(), ["bill", "goal"], "{plan}");
    assert_eq!(steps.iter().map(|x| x.1).sum::<i64>() + plan["kept_paise"].as_i64().unwrap(), spare, "every rupee has one job");
    let saved_before = find(&goals(&t, &s).await, &goal)["saved_paise"].as_i64().unwrap();
    let after = ok(&t, &s, "/api/plan/spare/apply", json!({"spare_paise": spare})).await;
    assert!(after["reserve"]["steps"].as_array().unwrap().is_empty(), "{}", after["reserve"]);
    assert_eq!(find(&goals(&t, &s).await, &goal)["saved_paise"].as_i64().unwrap(), saved_before + steps[1].1);
    let r = post_as(&t, &s, "/api/plan/spare/apply", json!({"spare_paise": after["reserve"]["spare_paise"]})).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.text);
}

/// One Idempotency-Key: the spare is applied once, and the repeat answers the same.
#[tokio::test]
async fn spare_applied_twice_with_one_key_is_once() {
    let t = app().await;
    let s = person(&t).await;
    let (_, bill, plan) = spare_setup(&t, &s).await;
    let body = json!({"spare_paise": plan["spare_paise"]});
    let headers = [("authorization", s.bearer()), ("idempotency-key", "spare-1".to_string())];
    let headers: Vec<(&str, &str)> = headers.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let a = t.call(Method::POST, "/api/plan/spare/apply", &headers, Some(body.clone())).await;
    let b = t.call(Method::POST, "/api/plan/spare/apply", &headers, Some(body)).await;
    assert_eq!((a.status, b.status), (StatusCode::OK, StatusCode::OK), "{} {}", a.text, b.text);
    assert_eq!(a.json, b.json);
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM bill_set_asides WHERE commitment_id = '{bill}'")).await, 1);
}

/// S2-R28: "Bought" after this period's move spends what the goal holds, this period's moved share
/// included. In the period of a Bought its row is frozen at what was already moved (the sync never
/// works it out again, up or down), and the restarted cycle takes its first share next period.
#[tokio::test]
async fn bought_after_the_move_spends_this_periods_share() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let id = create(&t, &s, json!({"name": "Perfume", "target_paise": 400_000, "target_date": "2027-02-01", "account_id": format!("{p}kotak"), "repeat_months": 4})).await;
    let other = create(&t, &s, json!({"name": "Backup", "target_paise": 50_000_000, "target_date": "2027-06-01", "account_id": format!("{p}kotak"), "priority": 2})).await;
    let summary = get_as(&t, &s, "/api/dashboard/summary").await.json;
    let start = summary["period"]["start"].as_str().unwrap().to_string();
    let allocation = summary["budget"]["allocation_paise"].as_i64().unwrap();
    ok(&t, &s, "/api/moves/record", json!({"kind": "allocation", "key": start, "amount_paise": allocation, "mode": "moved",
        "from_account_id": format!("{p}hdfc"), "to_account_id": format!("{p}kotak")})).await;
    ok(&t, &s, "/api/goals/contribute", json!({"goal_id": id, "amount_paise": 200_000})).await;
    let row = format!("SELECT COALESCE(SUM(amount_paise), 0) FROM goal_contributions WHERE goal_id = '{id}' AND period_key = '{start}'");
    let before = goals(&t, &s).await;
    let moved = t.scalar(&row).await;
    assert!(moved > 0, "the move gave it this period's share: {before}");
    let held = find(&before, &id)["saved_paise"].as_i64().unwrap();
    assert_eq!(held, moved + 200_000);

    ok(&t, &s, "/api/goals/bought", json!({"goal_id": id})).await;
    let after = goals(&t, &s).await;
    let g = find(&after, &id);
    assert_eq!(g["saved_paise"], 0, "{g}");
    assert_ne!(g["status"], "done", "{g}");
    assert_eq!(g["target_date"], "2027-06-01");
    assert_eq!(t.scalar(&row).await, moved, "this period's row stays what was moved");
    assert_eq!(t.scalar(&format!("SELECT amount_paise FROM goal_contributions WHERE goal_id = '{id}' AND note = 'Bought'")).await, -held);
    assert_eq!(find(&after, &other)["this_month_paise"], find(&before, &other)["this_month_paise"], "other goals' shares are unchanged");
    // A later look settles nothing more.
    assert_eq!(find(&goals(&t, &s).await, &id)["saved_paise"], 0);
}

/// S2-R29: in the period it is skipped, a goal's share is worked out at its date before the skip:
/// that is `skipped_paise`, and no other goal gets more (the skip moved its date a month later).
#[tokio::test]
async fn skipping_a_need_gives_no_other_goal_more() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let a = create(&t, &s, json!({"name": "A", "target_paise": 5_000_000, "target_date": "2027-03-01", "account_id": format!("{p}kotak"), "priority": 1})).await;
    let b = create(&t, &s, json!({"name": "B", "target_paise": 50_000_000, "target_date": "2027-03-01", "account_id": format!("{p}kotak"), "priority": 2})).await;
    let g0 = goals(&t, &s).await;
    let share = find(&g0, &a)["this_month_paise"].as_i64().unwrap();
    assert_eq!(share, 833_334, "₹50,000 over six months");
    assert!(find(&g0, &b)["status"] == "behind", "savings run out at B: {g0}");
    ok(&t, &s, "/api/goals/skip", json!({"goal_id": a, "skip": true})).await;
    let g1 = goals(&t, &s).await;
    assert_eq!(find(&g1, &a)["target_date"], "2027-04-01");
    assert_eq!(find(&g1, &a)["skipped_paise"], share, "{g1}");
    assert_eq!(find(&g1, &b)["this_month_paise"], find(&g0, &b)["this_month_paise"], "B is unchanged");
}

/// S2-R31: a note that reads "Bought" is refused by hand (any case, any spaces), and a "Bought" row
/// on a goal that doesn't come round again never freezes its share.
#[tokio::test]
async fn bought_is_not_a_hand_note() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let id = create(&t, &s, json!({"name": "Backup", "target_paise": 500_000_000, "target_date": "2027-03-01", "account_id": format!("{p}kotak")})).await;
    for note in ["Bought", " bought ", "B OUGHT", "bOuGhT"] {
        let r = post_as(&t, &s, "/api/goals/contribute", json!({"goal_id": id, "amount_paise": -100, "note": note})).await;
        assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{note:?}: {}", r.text);
    }
    let before = find(&goals(&t, &s).await, &id).clone();
    assert_eq!(before["status"], "behind", "{before}");
    // An imported old row that says "Bought" on a goal that does not repeat.
    t.exec(&format!("INSERT INTO goal_contributions (goal_id, amount_paise, on_day, note, created_at) VALUES ('{id}', -100, '2026-10-05', 'Bought', '2026-10-05T04:00:00Z')")).await;
    let after = find(&goals(&t, &s).await, &id).clone();
    assert_eq!(after["status"], "behind", "{after}");
    assert!(!after["fixes"].as_array().unwrap().is_empty(), "{after}");
}

/// F-C1: money taken back out of a dated envelope that follows its date (no monthly amount, as every
/// converted envelope does) is labelled, not moved: this month's ask, the savings to move and Safe to
/// Spend stay where they were, and the envelope holds less. Next period it counts as before.
#[tokio::test]
async fn a_take_back_leaves_the_month_alone() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let bag = create(&t, &s, json!({"name": "Bag", "target_paise": 600_000, "target_date": "2027-03-01", "bucket": "wants"})).await;
    ok(&t, &s, "/api/goals/contribute", json!({"goal_id": bag, "amount_paise": 300_000, "note": "birthday"})).await;
    let figures = |summary: &Value| {
        let g = summary["budget"]["goals"].as_array().unwrap().iter().find(|g| g["id"] == bag.as_str()).unwrap().clone();
        (g["this_month_paise"].as_i64(), summary["budget"]["allocation_paise"].as_i64(), summary["safe_to_spend"]["paise"].as_i64(), g["saved_paise"].as_i64())
    };
    let before = figures(&get_as(&t, &s, "/api/dashboard/summary").await.json);
    exec(&t, &s, &p, &format!("INSERT INTO goal_contributions (goal_id, amount_paise, on_day, note, created_at) VALUES ('{bag}', -200000, '2026-10-05', 'Taken back', '2026-10-05T04:30:00Z')")).await;
    exec(&t, &s, &p, &format!("INSERT INTO take_backs (take_back_id, user_id, goal_id, reason, amount_paise, contribution_id, to_spending, on_day, created_at)
        VALUES ('{{p}}tb', '{{u}}', '{bag}', 'take_back', 200000, (SELECT MAX(id) FROM goal_contributions), 1, '2026-10-05', '2026-10-05T04:30:00Z')")).await;
    let summary = get_as(&t, &s, "/api/dashboard/summary").await.json;
    let after = figures(&summary);
    assert_eq!((after.0, after.1, after.2), (before.0, before.1, before.2), "the month's ask, the move and Safe to Spend");
    assert_eq!(after.3, before.3.map(|x| x - 200_000), "the envelope holds less");
    // The ₹2,000 waits in Kotak to move back to HDFC.
    let kotak = summary["accounts"].as_array().unwrap().iter().find(|a| a["role"] == "reserve").unwrap();
    assert!(kotak["earmarks"].as_array().unwrap().iter().any(|m| m["kind"] == "to_move_back" && m["paise"] == 200_000), "{kotak}");
}

/// F-I15: a need can be part of the safety net (the treat line waits for it); a want can't.
#[tokio::test]
async fn a_need_joins_the_safety_net_and_a_want_cannot() {
    let t = app().await;
    let s = person(&t).await;
    let made = ok(&t, &s, "/api/goals/create", json!({"name": "Emergency", "kind": "emergency", "target_paise": 1_000_000, "safety_net": true})).await;
    let id = made["goal_id"].as_str().unwrap().to_string();
    let listed = get_as(&t, &s, "/api/goals").await;
    let g = listed.json["goals"].as_array().unwrap().iter().find(|g| g["id"] == id.as_str()).cloned().unwrap();
    assert_eq!(g["safety_net"], true, "{g}");
    ok(&t, &s, "/api/goals/update", json!({"goal_id": id, "name": "Emergency", "kind": "emergency", "target_paise": 1_000_000, "safety_net": false})).await;
    assert_eq!(t.scalar(&format!("SELECT safety_net FROM goals WHERE goal_id = '{id}'")).await, 0);
    let r = post_as(&t, &s, "/api/goals/create", json!({"name": "Shoes", "bucket": "wants", "target_paise": 500_000, "target_date": "2027-03-01", "safety_net": true})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.text);
}

/// The summary tiles (restored): months of emergency cover (backed goals against essential expenses, in tenths), what the goals count as saved of their targets, and
/// the order they fill in (needs by priority, then wants), all the summary's own figures.
#[tokio::test]
async fn the_goals_summary_says_cover_saved_and_fill_order() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let want = create(&t, &s, json!({"name": "Bag", "target_paise": 600_000, "target_date": "2027-03-01", "bucket": "wants", "priority": 1})).await;
    let second = create(&t, &s, json!({"name": "Insurance", "target_paise": 5_000_000, "target_date": "2027-06-01", "priority": 2})).await;
    let first = create(&t, &s, json!({"name": "Backup", "kind": "emergency", "target_paise": 20_000_000, "priority": 1, "account_id": format!("{p}kotak")})).await;
    ok(&t, &s, "/api/goals/contribute", json!({"goal_id": first, "amount_paise": 1_000_000})).await;
    let g = goals(&t, &s).await;
    let sum = &g["summary"];
    assert!(sum["months_covered_tenths"].is_null(), "no known monthly essentials");
    ok(&t,&s,"/api/money/planning",json!({"revision":0,"profile":{"essentials":"5000"}})).await;
    let updated = goals(&t, &s).await;
    assert_eq!(updated["summary"]["months_covered_tenths"],20,"₹10,000 emergency, not the ₹300,000 account");
    let saved: i64 = g["goals"].as_array().unwrap().iter().map(|x| x["saved_paise"].as_i64().unwrap()).sum();
    assert!(saved >= 1_000_000);
    assert_eq!((sum["saved_paise"].as_i64(), sum["target_paise"].as_i64(), sum["active"].as_i64()), (Some(saved), Some(25_600_000), Some(3)));
    assert_eq!(sum["fill_order"], json!([first, second, want]));
}

#[tokio::test]
async fn planning_holds_tax_once_without_moving_cash_and_is_per_household() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    exec(
        &t,
        &s,
        &p,
        "UPDATE accounts SET balance_paise=9741935,base_paise=9741935 WHERE account_id='{p}hdfc'",
    )
    .await;
    let path = "/api/money/planning";
    let dashboard = "/api/dashboard/summary";
    let before = get_as(&t, &s, dashboard).await.json;
    let save = json!({"revision":0,"profile":{"tax_estimate":"15000.10","tds":"5000","advance":"1000","essentials":"25000",
        "tax_due":"2026-10-10","tax_year":"2026-27","policies":[{"name":"Medical","kind":"health","cover":"500000"}]}});
    assert_eq!(ok(&t, &s, path, save.clone()).await, 1);
    assert_eq!(post_as(&t, &s, path, save.clone()).await.status, StatusCode::CONFLICT);
    let current = get_as(&t, &s, path).await.json;
    assert_eq!(current["review"]["tax_paise"], 900_010);
    assert_eq!(current["review"]["policies"][0]["personal_paise"], 50_000_000);
    assert_eq!(current["history"][0]["net_paise"], 30_000_000 + 9_741_935 - 900_010);
    assert_eq!(current["profile"]["tax_estimate"], "15000.10");
    let after = get_as(&t, &s, dashboard).await.json;
    assert_eq!(before["in_hand"]["in_hand_paise"], after["in_hand"]["in_hand_paise"]);
    let free = |v: &Value| v["safe_to_spend"]["paise"].as_i64().unwrap();
    // ₹97,419.35 is the ₹80,000 of savings and the ₹17,419.35 personal: the hold comes out of personal
    // money, the last in line for cash (ruling 2026-12-22-left-to-spend).
    assert_eq!((free(&before), free(&after)), (1_741_935, 1_741_935 - 900_010));
    // With cash short of the savings themselves nothing is personal, and the savings move takes it.
    exec(
        &t,
        &s,
        &p,
        "UPDATE accounts SET balance_paise=5000000,base_paise=5000000 WHERE account_id='{p}hdfc'",
    )
    .await;
    let low_cash = get_as(&t, &s, dashboard).await.json;
    assert_eq!(free(&low_cash), 0);
    let other = real_person(&t, "separate").await;
    let own = get_as(&t, &other, path).await.json;
    assert_eq!(own["history"], json!([]));
    assert_eq!(own["revision"], 0);
    assert_eq!(own["profile"]["policies"], json!([]));
    for profile in [
        json!({"age":65,"retire":60}),
        json!({"liquid_deposits":["foreign"]}),
        json!({"tax_due":"2026-02-30"}),
    ] {
        let r = post_as(&t, &s, path, json!({"revision":1,"profile":profile})).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.text);
    }
    let mut paid = save;
    paid["revision"] = json!(1);
    paid["profile"]["advance"] = json!("10000.10");
    assert_eq!(ok(&t, &s, path, paid).await, 2);
    let final_plan = get_as(&t, &s, path).await.json;
    assert_eq!(final_plan["history"].as_array().unwrap().len(), 1);
    assert_eq!(final_plan["review"]["tax_paise"], 0);
    let cleared = get_as(&t, &s, dashboard).await.json;
    assert_eq!(free(&cleared), free(&low_cash));
    let moving = |v: &Value| v["cash"]["alloc_to_move"].as_i64().unwrap();
    assert_eq!(moving(&cleared) - moving(&low_cash), 900_010);
}
