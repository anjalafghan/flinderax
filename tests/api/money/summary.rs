//! `GET /api/dashboard/summary` and `GET /api/accounts` read the one engine; settling on GET writes
//! once; the Dates money counts the trips RD.

use axum::http::{Method, StatusCode};
use joy::{db::money::load_input, rules::money::plan};
use serde_json::Value;
use time::macros::{date, datetime};

use crate::common::{app_with, Res, Session, TestApp, COUNTER, real_person};

/// 5 Oct 2026, 10:00 in India.
const TODAY: time::Date = date!(2026 - 10 - 05);

async fn app() -> TestApp {
    app_with(|s| s.at(datetime!(2026-10-05 04:30:00 UTC)), |_| axum::Router::new()).await
}

/// A new person, signed up on the real clock (the token library checks expiry against the system
/// clock too), then used against the pinned app over the same database.
async fn person(t: &TestApp) -> Session {
    real_person(t, "money").await
}

async fn get_as(t: &TestApp, s: &Session, path: &str) -> Res {
    t.call(Method::GET, path, &[("authorization", &s.bearer())], None).await
}

/// Inserts `sql` with every `{u}` replaced by the user id and `{p}` by a unique prefix.
async fn exec(t: &TestApp, s: &Session, prefix: &str, sql: &str) {
    t.exec(&sql.replace("{u}", &s.user_id).replace("{p}", prefix)).await;
}

/// HDFC spending ₹43,016.99 and Kotak reserve ₹95,000 (both known on 1 Oct), an FD locked, income
/// ₹95,000 on the 30th, Rent ₹22,000 on the 3rd from Kotak (due to auto-post), SIP ₹30,000 on the
/// 10th from HDFC into the FD, a Visa card paid from Kotak with a snapshot, and one need goal
/// kept in Kotak. Returns the account id prefix.
async fn seed_money(t: &TestApp, s: &Session) -> String {
    let p = format!("m{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    exec(t, s, &p, "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, locked, balance_as_of, balance_source) VALUES
        ('{p}hdfc', '{u}', 'HDFC', 'bank', 4301699, 4301699, 'spending', 0, '2026-10-01T04:00:00Z', 'typed'),
        ('{p}kotak', '{u}', 'Kotak', 'bank', 9500000, 9500000, 'reserve', 0, '2026-10-01T04:00:00Z', 'typed'),
        ('{p}fd', '{u}', 'FD', 'fd', 20000000, 20000000, 'other', 1, NULL, NULL)").await;
    exec(t, s, &p, "INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at)
        VALUES ('{p}pay', '{u}', 'Salary', 9500000, 30, '{p}hdfc', '2026-01-01T00:00:00Z')").await;
    exec(t, s, &p, "INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, account_id, to_account_id, category, bucket, created_at) VALUES
        ('{p}rent', '{u}', 'Rent', 2200000, 3, '{p}kotak', NULL, 'rent', 'needs', '2026-01-01T00:00:00Z'),
        ('{p}sip', '{u}', 'SIP', 3000000, 10, '{p}hdfc', '{p}fd', 'sip', 'savings', '2026-01-01T00:00:00Z')").await;
    exec(t, s, &p, "INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color, statement_day, due_day, pay_from_account_id)
        VALUES ('{p}visa', '{u}', 'Visa', 'HDFC', 0, 0, 15, 5, '{p}kotak')").await;
    exec(t, s, &p, "INSERT INTO card_snapshots (snapshot_id, card_id, total_due_paise, outstanding_paise, unbilled_spent_paise, unbilled_credit_paise, created_at, is_starting)
        VALUES ('{p}snap', '{p}visa', 1200000, 1500000, 300000, 0, '2026-09-25T06:00:00Z', 1)").await;
    exec(t, s, &p, "INSERT INTO goals (goal_id, user_id, name, kind, target_paise, priority, account_id, created_at, bucket)
        VALUES ('{p}ef', '{u}', 'Backup', 'emergency', 50000000, 1, '{p}kotak', '2026-01-01T00:00:00Z', 'needs')").await;
    exec(t, s, &p, "INSERT INTO goal_contributions (goal_id, amount_paise, on_day, created_at) VALUES ('{p}ef', 2000000, '2026-08-01', '2026-08-01T00:00:00Z')").await;
    p
}

/// The engine's plan from the loader, read straight from the database.
async fn engine(t: &TestApp, s: &Session) -> Value {
    let mut conn = t.db.acquire().await.unwrap();
    let input = load_input(&mut conn, &s.user_id, TODAY, 330).await.unwrap_or_else(|e| panic!("{}", e.1));
    serde_json::to_value(plan(&input)).unwrap()
}

#[tokio::test]
async fn summary_is_the_engine() {
    let t = app().await;
    let s = person(&t).await;
    seed_money(&t, &s).await;
    let r = get_as(&t, &s, "/api/dashboard/summary").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json, engine(&t, &s).await);
    assert_eq!(r.json["today"], "2026-10-05");
    // The loader read every part: three accounts, the card, the goal, the pay period from the 30th.
    assert_eq!(r.json["accounts"].as_array().unwrap().len(), 3, "{}", r.text);
    assert_eq!(r.json["cards"].as_array().unwrap().len(), 1, "{}", r.text);
    assert_eq!(r.json["budget"]["goals"][0]["saved_paise"], 2_000_000, "{}", r.text);
    assert_eq!(r.json["period"]["start"], "2026-09-30", "{}", r.text);
    assert_eq!(t.get("/api/dashboard/summary").await.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn screens_agree() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_money(&t, &s).await;
    let summary = get_as(&t, &s, "/api/dashboard/summary").await.json;
    let r = get_as(&t, &s, "/api/accounts").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let list = r.json.as_array().unwrap();
    let names: Vec<&str> = list.iter().map(|a| a["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["FD", "HDFC", "Kotak"], "sorted by name");
    for a in summary["accounts"].as_array().unwrap() {
        let shown = list.iter().find(|x| x["account_id"] == a["account_id"]).unwrap();
        for key in ["balance_paise", "balance_as_of", "earmarks", "free", "gap", "role", "name"] {
            assert_eq!(shown[key], a[key], "{key} of {}", a["name"]);
        }
    }
    let kotak = list.iter().find(|a| a["account_id"] == format!("{p}kotak")).unwrap();
    // The Rent auto-posting is the one move on top of Kotak's typed figure.
    assert_eq!((kotak["balance_source"].as_str(), kotak["moves_since"].as_i64(), kotak["balance_paise"].as_i64()), (Some("typed"), Some(1), Some(9_500_000 - 2_200_000)));
    assert!(kotak["earmarks"].as_array().unwrap().iter().any(|e| e["kind"] == "need_goal" && e["paise"] == 2_000_000), "{kotak}");
}

/// Two summaries fired together write the due posting once. The test harness's pool has one
/// connection, so here the two requests in fact take turns: this proves a second settle finds
/// nothing left to write. The proof under real concurrency (a file, several connections, four
/// plans at once) is `db::money::tests::plans_at_once_on_a_file_settle_once`.
#[tokio::test]
async fn two_summaries_settle_once() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_money(&t, &s).await;
    let (a, b) = tokio::join!(get_as(&t, &s, "/api/dashboard/summary"), get_as(&t, &s, "/api/dashboard/summary"));
    assert_eq!((a.status, b.status), (StatusCode::OK, StatusCode::OK), "{} {}", a.text, b.text);
    assert_eq!(a.json, b.json);
    get_as(&t, &s, "/api/accounts").await;
    let postings = t.scalar(&format!("SELECT COUNT(*) FROM auto_postings WHERE source_id = '{p}rent'")).await;
    let moves = t.scalar(&format!("SELECT COUNT(*) FROM balance_moves WHERE account_id = '{p}kotak'")).await;
    assert_eq!((postings, moves), (1, 1));
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM auto_postings WHERE user_id = '{}'", s.user_id)).await, 1, "only the rent is due");
    let (on, at): (String, String) = sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT a.occurs_on, m.at FROM auto_postings a, balance_moves m WHERE a.source_id = '{p}rent' AND m.account_id = '{p}kotak'")))
        .fetch_one(&t.db)
        .await
        .unwrap();
    // The 3rd, at the end of that day in India.
    assert_eq!((on.as_str(), at.as_str()), ("2026-10-03", "2026-10-03T18:29:59Z"));
    assert_eq!(t.scalar(&format!("SELECT balance_paise FROM accounts WHERE account_id = '{p}kotak'")).await, 7_300_000);
}

#[tokio::test]
async fn settle_never_posts_what_a_text_already_moved() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_money(&t, &s).await;
    // The rent left Kotak a day after its due date, as a bank text recorded.
    exec(&t, &s, &p, "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, category, account_id, source, dedupe_key)
        VALUES ('{p}t1', '{u}', '2026-10-04', 'debit', 2200000, 'rent', '{p}kotak', 'sms', '{p}k1')").await;
    assert_eq!(get_as(&t, &s, "/api/dashboard/summary").await.status, StatusCode::OK);
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM auto_postings WHERE user_id = '{}'", s.user_id)).await, 0);
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM balance_moves WHERE account_id = '{p}kotak'")).await, 0);
}

#[tokio::test]
async fn settle_is_off_when_auto_posting_is_off() {
    let t = app().await;
    let s = person(&t).await;
    seed_money(&t, &s).await;
    exec(&t, &s, "", "INSERT INTO user_settings (user_id, auto_post) VALUES ('{u}', 0)").await;
    assert_eq!(get_as(&t, &s, "/api/dashboard/summary").await.status, StatusCode::OK);
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM auto_postings WHERE user_id = '{}'", s.user_id)).await, 0);
}

#[tokio::test]
async fn the_savings_move_fills_goal_money_once_and_an_undone_move_takes_it_back() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_money(&t, &s).await;
    exec(&t, &s, &p, "INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, created_at)
        VALUES ('{p}mv', '{u}', 'allocation', '2026-09-30', 5000000, 'moved', '2026-10-01T05:00:00Z')").await;
    let r = get_as(&t, &s, "/api/dashboard/summary").await;
    let share = r.json["budget"]["goals"][0]["this_month_paise"].as_i64().unwrap();
    assert!(share > 0, "{}", r.text);
    get_as(&t, &s, "/api/dashboard/summary").await;
    let period = format!("SELECT COUNT(*) FROM goal_contributions WHERE goal_id = '{p}ef' AND period_key = '2026-09-30'");
    assert_eq!(t.scalar(&period).await, 1);
    let moved = t.scalar(&format!("SELECT amount_paise FROM goal_contributions WHERE goal_id = '{p}ef' AND period_key = '2026-09-30'")).await;
    assert!(moved > 0 && moved <= share, "{moved} of {share}");
    t.exec(&format!("DELETE FROM moves WHERE move_id = '{p}mv'")).await;
    get_as(&t, &s, "/api/dashboard/summary").await;
    assert_eq!(t.scalar(&period).await, 0, "the undone move takes the goal money back");
}

// ---------- Dates money: the trips RD ----------

/// A couple (`s` first, `partner` second) with a ₹16,000 Dates budget and ₹3,000 spent this month.
async fn couple(t: &TestApp, s: &Session, partner: &Session, covers: (&str, i64)) -> String {
    let c = format!("c{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    t.exec(&format!("INSERT INTO couples (couple_id, user_0, user_1) VALUES ('{c}', '{}', '{}')", s.user_id, partner.user_id)).await;
    t.exec(&format!("INSERT INTO joy_settings (couple_id, key, value) VALUES ('{c}', 'monthly_budget', '1600000'), ('{c}', '{}', '{}')", covers.0, covers.1)).await;
    t.exec(&format!("INSERT INTO joy_other_spending (couple_id, amount, note, spent_on) VALUES ('{c}', 300000, 'Dinner', '2026-10-02')")).await;
    c
}

/// A trips RD kept for Dates with a ₹2,000 monthly payment into it from `s`'s HDFC.
async fn trips_rd(t: &TestApp, s: &Session) {
    let p = format!("rd{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    exec(t, s, &p, "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, locked, purpose)
        VALUES ('{p}rd', '{u}', 'Trips RD', 'rd', 1000000, 1000000, 'other', 1, 'dates'), ('{p}h', '{u}', 'HDFC', 'bank', 0, 0, 'spending', 0, NULL)").await;
    exec(t, s, &p, "INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, account_id, to_account_id, category, bucket, created_at)
        VALUES ('{p}c', '{u}', 'Trips RD', 200000, 7, '{p}h', '{p}rd', 'rd', 'savings', '2026-01-01T00:00:00Z')").await;
}

async fn joy_summary(t: &TestApp, s: &Session) -> Value {
    let r = get_as(t, s, "/api/joy/summary").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json
}

/// (dates_saving, partner_paise, month.your_share_paise) with and without the trips RD.
async fn with_and_without(covers_partner: bool) -> ((i64, i64, i64), (i64, i64, i64)) {
    let mut out = Vec::new();
    for rd in [false, true] {
        let t = app().await;
        let (s, partner) = (person(&t).await, person(&t).await);
        // Either the partner said what they put in, or only you said what you put in.
        let covers = if covers_partner { ("COVERS_1", 800_000) } else { ("COVERS_0", 1_000_000) };
        couple(&t, &s, &partner, covers).await;
        if rd {
            trips_rd(&t, &s).await;
        }
        let j = joy_summary(&t, &s).await;
        out.push((j["dates_saving_paise"].as_i64().unwrap(), j["partner_paise"].as_i64().unwrap(), j["month"]["your_share_paise"].as_i64().unwrap()));
    }
    (out[0], out[1])
}

/// The old rule (`partner_covers`): the trips RD's ₹2,000 comes out of what the person who covers
/// puts in. When the partner set their amount, `partner_paise` shows it all told (no shift) and
/// what they cover of the budget falls by ₹2,000, so your share of the ₹3,000 spent rises by
/// 3,000 × 2,000 / 16,000 = ₹375. When only you set yours, they cover ₹2,000 more of the budget:
/// `partner_paise` rises by exactly ₹2,000 and your share falls by ₹375.
#[tokio::test]
async fn joy_summary_now_counts_the_trips_rd() {
    let (without, with) = with_and_without(true).await;
    assert_eq!(without, (0, 800_000, 150_000));
    assert_eq!(with, (200_000, 800_000, 187_500));
    assert_eq!(with.2 - without.2, 300_000 * 200_000 / 1_600_000);

    let (without, with) = with_and_without(false).await;
    assert_eq!(without, (0, 600_000, 187_500));
    assert_eq!(with, (200_000, 800_000, 150_000));
    assert_eq!(with.1 - without.1, 200_000);
}

#[tokio::test]
async fn the_engine_sees_dates_with_the_trips_rd_taken_out() {
    let t = app().await;
    let (s, partner) = (person(&t).await, person(&t).await);
    couple(&t, &s, &partner, ("COVERS_1", 800_000)).await;
    trips_rd(&t, &s).await;
    let mut conn = t.db.acquire().await.unwrap();
    let input = load_input(&mut conn, &s.user_id, TODAY, 330).await.unwrap_or_else(|e| panic!("{}", e.1));
    let d = input.dates.unwrap();
    assert_eq!((d.budget, d.partner_covers, d.spent), (1_600_000, 600_000, 300_000));
    assert_eq!((input.partner.amount, input.dates_saving_now()), (800_000, 200_000));
    drop(conn);
    let settle = get_as(&t, &s, "/api/joy/settle").await;
    assert_eq!(settle.json["your_share_bps"], 6_250, "{}", settle.text);
}

/// A date planned for 1:30 on the 5th in India (20:00 UTC on the 4th) is still to come on the 5th
/// there: its day is read under the app's offset, not the process time zone.
#[tokio::test]
async fn a_planned_date_is_placed_on_its_local_day() {
    let t = app().await;
    let (s, partner) = (person(&t).await, person(&t).await);
    let c = couple(&t, &s, &partner, ("COVERS_1", 800_000)).await;
    let at = datetime!(2026-10-04 20:00:00 UTC).unix_timestamp();
    t.exec(&format!("INSERT INTO joy_activities (id, couple_id, title, setting, duration) VALUES (9001, '{c}', 'Picnic', 'outdoor', 'short')")).await;
    t.exec(&format!("INSERT INTO joy_history (couple_id, activity_id, outcome, planned_at, est_cost) VALUES ('{c}', 9001, 'did_it', {at}, 500000)")).await;
    let mut conn = t.db.acquire().await.unwrap();
    let ist = load_input(&mut conn, &s.user_id, TODAY, 330).await.unwrap_or_else(|e| panic!("{}", e.1));
    assert_eq!(ist.planned_dates.iter().map(|p| (p.date, p.amount)).collect::<Vec<_>>(), [(TODAY, 500_000)]);
    let utc = load_input(&mut conn, &s.user_id, TODAY, 0).await.unwrap_or_else(|e| panic!("{}", e.1));
    assert!(utc.planned_dates.is_empty(), "on the 4th in UTC, before today");
}

/// Stage 5: the plan carries the four pots and the month in one sentence, and each account says
/// where its balance came from.
#[tokio::test]
async fn the_plan_has_four_pots_and_a_month_line() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_money(&t, &s).await;
    let r = get_as(&t, &s, "/api/dashboard/summary").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let pots = &r.json["pots"];
    assert_eq!(pots["myself"]["left_paise"], r.json["safe_to_spend"]["paise"], "{pots}");
    assert_eq!(pots["myself"]["of_paise"], r.json["spending"]["personal_allowance_paise"], "{pots}");
    assert!(pots["dates"].is_null(), "no Dates budget: {pots}");
    assert_eq!(pots["savings"]["account_id"], format!("{p}kotak"), "{pots}");
    assert!(!r.json["month_line"].as_str().unwrap().is_empty(), "{}", r.json["month_line"]);
    let source = |id: String| r.json["accounts"].as_array().unwrap().iter().find(|a| a["account_id"] == id).unwrap()["balance_source"].clone();
    assert_eq!(source(format!("{p}hdfc")), "typed");
    assert!(source(format!("{p}fd")).is_null());
    // `GET /api/accounts` carries the plan's account (flattened): the field is there once.
    let r = get_as(&t, &s, "/api/accounts").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.text.matches("\"balance_source\"").count(), r.json.as_array().unwrap().len(), "{}", r.text);
}

/// Batch A fix round 1 (I1): Kotak's figure is for the end of 3 Oct (a statement's closing, read on
/// the 4th) and the Rent due on the 3rd is posted on the 5th, at that same end-of-day instant. The
/// posting is not counted on top of the bank's word for that day: only a hand-typed entry counts
/// at a figure's own instant.
#[tokio::test]
async fn an_auto_posting_at_the_figures_instant_does_not_count_on_top() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_money(&t, &s).await;
    exec(&t, &s, &p, "UPDATE accounts SET base_paise = 9000000, balance_paise = 9000000, balance_as_of = '2026-10-03T18:29:59Z', balance_source = 'statement' WHERE account_id = '{p}kotak'").await;
    exec(&t, &s, &p, "INSERT INTO balance_figures (account_id, at, paise, source, created_at) VALUES ('{p}kotak', '2026-10-03T18:29:59Z', 9000000, 'statement', '2026-10-04T04:30:00Z')").await;
    get_as(&t, &s, "/api/dashboard/summary").await;
    let at: String = sqlx::query_scalar("SELECT at FROM balance_moves WHERE account_id = ?").bind(format!("{p}kotak")).fetch_one(&t.db).await.unwrap();
    assert_eq!(at, "2026-10-03T18:29:59Z", "posted at the figure's own instant");
    assert_eq!(t.scalar(&format!("SELECT balance_paise FROM accounts WHERE account_id = '{p}kotak'")).await, 9_000_000);
}

#[tokio::test]
async fn shared_contribution_requires_confirmation_and_releases_the_advance() {
    let t = app().await;
    let (s, partner) = (person(&t).await, person(&t).await);
    seed_money(&t, &s).await;
    exec(&t, &s, "", "UPDATE accounts SET balance_paise=14000000, base_paise=14000000 WHERE user_id='{u}' AND role='spending'").await;
    couple(&t, &s, &partner, ("COVERS_1", 100_000)).await;
    let path = "/api/money/funding";
    let initial = get_as(&t, &s, path).await.json;
    assert_eq!(initial["state"], "waiting", "{initial}");
    assert_eq!(initial["can_front"], true, "{initial}");
    let before = get_as(&t, &s, "/api/dashboard/summary").await.json;
    let submit = |decision: &str, expected: &Value| serde_json::json!({"decision":decision, "expected":expected});
    let bearer = s.bearer();
    let headers = |key| [("authorization", bearer.as_str()), ("idempotency-key", key)];
    let body = submit("fronted", &initial);
    let res = t.call(Method::POST, path, &headers("front-one"), Some(body.clone())).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.text);
    let personal = |p: &Value| p["spending"]["personal_left_paise"].as_i64().unwrap();
    assert_eq!(personal(&res.json), personal(&before) - 100_000);
    assert_eq!(t.call(Method::POST, path, &headers("front-two"), Some(body)).await.status, StatusCode::CONFLICT);
    let after = get_as(&t, &s, path).await.json;
    assert_eq!(after["available_paise"].as_i64().unwrap(), initial["available_paise"].as_i64().unwrap() + 100_000);
    let received = t.call(Method::POST, path, &headers("received-one"), Some(submit("received", &after))).await;
    assert_eq!(personal(&received.json), personal(&before));
    let balances = |p: &Value| p["accounts"].as_array().unwrap().iter().map(|a| (a["account_id"].clone(), a["balance_paise"].clone())).collect::<Vec<_>>();
    assert_eq!(balances(&received.json), balances(&before));
    assert_eq!(get_as(&t, &partner, path).await.json, Value::Null);
}

#[tokio::test]
async fn personal_extra_is_reversible_and_clears_on_refiling() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_money(&t, &s).await;
    exec(&t, &s, &p, "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, category, account_id, source, dedupe_key)
        VALUES ('{p}extra', '{u}', '2026-10-04', 'debit', 50000, 'donation', '{p}hdfc', 'sms', '{p}don')").await;
    let path = "/api/ingest/transactions/update";
    let id = format!("{p}extra");
    for (key, extra) in [("extra-on", true), ("extra-off", false), ("extra-again", true)] {
        let body = serde_json::json!({"txn_id":id,"personal_extra":extra});
        let res = t.call(Method::POST, path, &[("authorization", &s.bearer()), ("idempotency-key", key)], Some(body)).await;
        assert_eq!(res.status, StatusCode::OK, "{}", res.text);
        let mut conn = t.db.acquire().await.unwrap();
        let input = load_input(&mut conn, &s.user_id, TODAY, 330).await.unwrap_or_else(|e| panic!("{}", e.1));
        let row = input.bank_rows.iter().find(|r| r.txn_id == id).unwrap();
        assert_eq!(row.category, "donation");
        assert_eq!(row.personal_extra, extra);
    }
    exec(&t, &s, &p, "UPDATE transactions SET category='food' WHERE txn_id='{p}extra'").await;
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM personal_extras WHERE txn_id='{id}'")).await, 0);
}

#[tokio::test]
async fn salary_confirmation_applies_before_settlement_and_preserves_fixed_payments() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_money(&t, &s).await;
    exec(&t, &s, &p, "UPDATE income_sources SET day_of_month=4 WHERE user_id='{u}'").await;
    let body = serde_json::json!({"allocation_day":10,"recovery_months":3,"auto_post":true,"verified_income_only":true});
    let r = t.call(Method::POST, "/api/plan/settings/update", &[("authorization", &s.bearer()), ("idempotency-key","verify-salary")], Some(body)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(get_as(&t, &s, "/api/plan/settings/get").await.json["verified_income_only"], true);
    assert_eq!(get_as(&t, &s, "/api/dashboard/summary").await.status, StatusCode::OK);
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM auto_postings WHERE user_id='{}' AND source_kind='income'", s.user_id)).await, 0);
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM auto_postings WHERE user_id='{}'", s.user_id)).await, 1);
}

#[tokio::test]
async fn calendar_targets_never_settle_or_post_cash() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_money(&t, &s).await;
    exec(&t, &s, &p, "INSERT INTO goals (goal_id,user_id,name,kind,target_paise,priority,target_date,created_at,bucket)
        VALUES ('{p}coat','{u}','Coat','custom',500000,1,'2027-04-01','2026-10-01T00:00:00Z','wants')").await;
    exec(&t, &s, &p, "INSERT INTO goal_skips (goal_id,period_key,created_at) VALUES ('{p}coat','2026-10-30','2026-10-01T00:00:00Z')").await;
    let r = get_as(&t, &s, "/api/money/calendar").await;
    let coat = |n: usize| r.json[n]["goals"].as_array().unwrap().iter().find(|g| g["name"] == "Coat").unwrap();
    assert_eq!(coat(0)["status"], "skipped");
    assert!(coat(1)["this_month_paise"].as_i64().unwrap() > 0);
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json.as_array().unwrap().len(), 12);
    assert_eq!(r.json[0]["month"], "2026-11");
    assert_eq!(r.json[0]["own_income_paise"], 9_500_000);
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM auto_postings WHERE user_id='{}'", s.user_id)).await, 0);
}

#[tokio::test]
async fn calendar_rollover_is_backed_exact_and_reversible_without_posting_income() {
    let t = app().await;
    let s = person(&t).await;
    let p = format!("roll{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    exec(&t, &s, &p, "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, locked) VALUES
        ('{p}a', '{u}', 'Bank', 'bank', 11500000, 11500000, 'spending', 0),
        ('{p}b', '{u}', 'Savings', 'bank', 5000000, 5000000, 'reserve', 0)").await;
    exec(&t, &s, &p, "INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at)
        VALUES ('{p}pay', '{u}', 'Salary', 9500000, 30, '{p}a', '2026-01-01T00:00:00Z')").await;
    exec(&t, &s, &p, "INSERT INTO calendar_cutover (user_id, bridge_start, first_month, grocery_claims) VALUES ('{u}','2026-07-30','2026-09-01',1)").await;
    exec(&t, &s, &p, "INSERT INTO transactions (txn_id,user_id,occurred_on,direction,amount_paise,category,account_id,source,dedupe_key) VALUES
        ('{p}x','{u}','2026-09-05','debit',1399999,'shopping','{p}a','sms','{p}dx'),
        ('{p}y','{u}','2026-10-02','debit',10000,'food','{p}a','sms','{p}dy')").await;
    let path = "/api/money/rollover";
    let initial = get_as(&t, &s, path).await.json;
    assert_eq!(initial["backed_paise"], 500001, "{initial}");
    let before = get_as(&t, &s, "/api/dashboard/summary").await.json;
    let headers = s.bearer();
    let send = |keep: &str, key: &'static str, expected: &Value| {
        let b = serde_json::json!({"expected":expected,"keep":keep});
        let (t, headers) = (&t, &headers);
        async move { t.call(Method::POST, path, &[("authorization",headers),("idempotency-key",key)],Some(b)).await }
    };
    assert_eq!(send("5000.02", "roll-invalid", &initial).await.status, StatusCode::BAD_REQUEST);
    let r = send("half", "roll-half", &initial).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["spending"]["personal_left_paise"], 2140000);
    assert_eq!(r.json["budget"]["allocation_paise"], before["budget"]["allocation_paise"].as_i64().unwrap()+250001);
    assert_eq!(r.json["budget"]["income_paise"], before["budget"]["income_paise"]);
    assert_eq!(send("keep", "roll-again", &initial).await.status, StatusCode::CONFLICT);
    let done = get_as(&t, &s, path).await.json;
    assert_eq!(done["saved_paise"], 250001);
    let undo = send("undo","roll-undo",&done).await;
    assert_eq!(undo.status, StatusCode::OK, "{}", undo.text);
    assert_eq!(undo.json["budget"], before["budget"]);
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM transactions WHERE user_id='{}'", s.user_id)).await, 2);
}

#[tokio::test]
async fn confirmed_dates_carry_survives_multiple_months_without_a_second_bank_move() {
    let t = app().await;
    let (s, partner) = (person(&t).await, person(&t).await);
    let c = couple(&t, &s, &partner, ("COVERS_1", 400_000)).await;
    exec(&t, &s, "", "INSERT INTO calendar_cutover (user_id, bridge_start, first_month, grocery_claims) VALUES ('{u}','2026-08-30','2026-10-01',1)").await;
    let mut db = t.db.acquire().await.unwrap();
    use joy::jar::money::roll_confirmed;
    let nov = date!(2026 - 11 - 01);
    assert_eq!(roll_confirmed(&mut db, &s.user_id, nov, 330, false).await.unwrap_or_else(|e| panic!("{}", e.1)), Some(false));
    for (month, next, carry) in [("2026-10",nov,1_300_000),("2026-11",date!(2026 - 12 - 01),2_900_000)] {
        sqlx::query("INSERT INTO dates_funding VALUES (?,?,?,400000,'received')")
            .bind(&s.user_id).bind(&c).bind(month).execute(&mut *db).await.unwrap();
        assert_eq!(roll_confirmed(&mut db, &s.user_id, next, 330, true).await.unwrap_or_else(|e| panic!("{}", e.1)), None);
        assert_eq!(roll_confirmed(&mut db, &s.user_id, next, 330, false).await.unwrap_or_else(|e| panic!("{}", e.1)), Some(true));
        assert_eq!(roll_confirmed(&mut db, &s.user_id, next, 330, false).await.unwrap_or_else(|e| panic!("{}", e.1)), Some(false));
        let actual: i64 = sqlx::query_scalar("SELECT carry FROM joy_month_budget WHERE couple_id=? ORDER BY month DESC LIMIT 1").bind(&c).fetch_one(&mut *db).await.unwrap();
        assert_eq!(actual,carry);
    }
}

#[tokio::test]
async fn groceries_are_claims_by_default_and_repayments_restore_only_the_received_month() {
    let t = app().await;
    let s = person(&t).await;
    let p = format!("grocery{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    exec(
        &t,
        &s,
        &p,
        "INSERT INTO accounts (account_id,user_id,name,kind,balance_paise,base_paise,role,locked)
        VALUES ('{p}bank','{u}','Bank','bank',9000000,9000000,'spending',0)",
    )
    .await;
    exec(
        &t,
        &s,
        &p,
        "INSERT INTO income_sources (income_id,user_id,label,amount_paise,day_of_month,account_id,created_at)
        VALUES ('{p}pay','{u}','Salary',8000000,30,'{p}bank','2026-01-01T00:00:00Z')",
    )
    .await;
    exec(&t, &s, &p, "INSERT INTO calendar_cutover (user_id, bridge_start, first_month, grocery_claims) VALUES ('{u}','2026-07-30','2026-09-01',1)").await;
    exec(
        &t,
        &s,
        &p,
        "INSERT INTO transactions (txn_id,user_id,occurred_on,direction,amount_paise,category,account_id,source,dedupe_key) VALUES
        ('{p}one','{u}','2026-09-06','debit',120000,'groceries','{p}bank','sms','{p}dx'),
        ('{p}two','{u}','2026-10-01','debit',40000,'groceries','{p}bank','sms','{p}dy'),
        ('{p}part','{u}','2026-10-02','credit',70000,'income','{p}bank','sms','{p}dz'),
        ('{p}early','{u}','2026-09-03','credit',10000,'income','{p}bank','sms','{p}early'),
        ('{p}large','{u}','2026-10-03','credit',110000,'income','{p}bank','sms','{p}dz2')",
    )
    .await;
    let path = "/api/money/groceries";
    let bearer = s.bearer();
    let send = |id: &str, amount: i64, choice: &str, key: &'static str| {
        let body = serde_json::json!({"txn_id":format!("{p}{id}"),"amount_paise":amount,"choice":choice});
        let (t, h) = (&t, &bearer);
        async move { t.call(Method::POST, path, &[("authorization", h), ("idempotency-key", key)], Some(body)).await }
    };
    let summary = "/api/dashboard/summary";
    assert_eq!(get_as(&t, &s, path).await.json["outstanding_paise"], 160000);
    assert_eq!(
        get_as(&t, &s, path).await.json["candidates"],
        serde_json::json!([format!("{p}part"), format!("{p}large")])
    );
    let before = get_as(&t, &s, summary).await.json;
    assert_eq!(before["spending"]["personal_left_paise"], 1560000);
    assert_eq!(before["spending"]["spent_paise"], 0);
    assert_eq!(send("two", 40000, "personal", "personal-one").await.status, StatusCode::OK);
    assert_eq!(get_as(&t, &s, path).await.json["outstanding_paise"], 120000);
    assert_eq!(send("early", 10000, "repaid", "too-early").await.status, StatusCode::BAD_REQUEST);
    let paid = send("part", 70000, "repaid", "paid-one").await;
    assert_eq!(paid.status, StatusCode::OK, "{}", paid.text);
    assert_eq!(paid.json["spending"]["personal_left_paise"], 1630000);
    assert_eq!(paid.json["budget"]["income_paise"], before["budget"]["income_paise"]);
    assert_eq!(paid.json["in_hand"]["in_hand_paise"], before["in_hand"]["in_hand_paise"]);
    assert_eq!(get_as(&t, &s, path).await.json["outstanding_paise"], 50000);
    assert_eq!(send("part", 70000, "repaid", "paid-twice").await.status, StatusCode::BAD_REQUEST);
    assert_eq!(send("large", 110000, "repaid", "excess").await.status, StatusCode::BAD_REQUEST);
    assert_eq!(send("one", 120000, "personal", "too-late").await.status, StatusCode::BAD_REQUEST);
    assert_eq!(send("part", 70000, "clear", "clear-one").await.status, StatusCode::OK);
    assert_eq!(get_as(&t, &s, path).await.json["outstanding_paise"], 120000);
}

#[tokio::test]
async fn dates_sms_credit_requires_unique_sender_account_amount_and_month() {
    use joy::{
        jar::money::contribution,
        rules::money::input::Contribution::{Fronted, Received, Waiting},
    };
    let t = app().await;
    let (s, partner) = (person(&t).await, person(&t).await);
    let c = couple(&t, &s, &partner, ("COVERS_1", 400_000)).await;
    let p = format!("smsdates{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    exec(
        &t,
        &s,
        &p,
        "INSERT INTO accounts (account_id,user_id,name,kind,balance_paise,base_paise,role,locked)
        VALUES ('{p}a','{u}','Bank','bank',800000,800000,'spending',0)",
    )
    .await;
    exec(
        &t,
        &s,
        &p,
        "INSERT INTO transactions (txn_id,user_id,occurred_on,direction,amount_paise,category,account_id,source,dedupe_key,merchant,rrn) VALUES
        ('{p}seed','{u}','2026-11-30','credit',400000,'gifts','{p}a','paste','{p}seed','Sender','123456789000'),
        ('{p}other','{u}','2026-12-30','credit',400000,'gifts','{p}a','sms','{p}other','Different','123456789001'),
        ('{p}credit','{u}','2026-12-31','credit',400000,'gifts','{p}a','sms','{p}credit','SENDER','123456789002')",
    )
    .await;
    let mut db = t.db.acquire().await.unwrap();
    let u = &s.user_id;
    let jan = date!(2027 - 01 - 01);
    macro_rules! check {
        ($day:expr,$expect:expr) => {
            assert_eq!(
                contribution(&mut db, u, $day, 400000).await.unwrap_or_else(|e| panic!("{}", e.1)),
                $expect
            );
        };
    }
    check!(jan, Waiting);
    sqlx::query("INSERT INTO dates_credit_rules VALUES (?,?,?,?,'Sender',400000,'2026-12')")
        .bind(u)
        .bind(&c)
        .bind(format!("{p}seed"))
        .bind(format!("{p}a"))
        .execute(&mut *db)
        .await
        .unwrap();
    check!(date!(2026 - 12 - 31), Waiting);
    check!(jan, Received);
    check!(date!(2027 - 02 - 01), Waiting);
    sqlx::query("INSERT INTO dates_funding VALUES (?,?,'2027-01',400000,'fronted')")
        .bind(u)
        .bind(&c)
        .execute(&mut *db)
        .await
        .unwrap();
    check!(jan, Received);
    for (day, amount, rrn, expected) in [
        ("2026-12-24", 400000, "123456789002", Fronted),
        ("2026-12-25", 400000, "123456789002", Received),
        ("2027-01-07", 400000, "123456789002", Received),
        ("2027-01-08", 400000, "123456789002", Fronted),
        ("2027-01-07", 400000, "", Fronted),
        ("2027-01-07", 400001, "123456789002", Fronted),
        ("2027-01-07", 400000, "123456789002", Received),
    ] {
        sqlx::query("UPDATE transactions SET occurred_on=?,amount_paise=?,rrn=? WHERE txn_id=?")
            .bind(day)
            .bind(amount)
            .bind(rrn)
            .bind(format!("{p}credit"))
            .execute(&mut *db)
            .await
            .unwrap();
        if day.starts_with("2027") {
            check!(jan, Fronted);
        }
        if day.starts_with("2026") {
            check!(jan, expected);
        } else {
            check!(date!(2027 - 01 - 20), expected);
        }
    }
    sqlx::query("UPDATE transactions SET merchant='Sender' WHERE txn_id=?")
        .bind(format!("{p}other"))
        .execute(&mut *db)
        .await
        .unwrap();
    check!(date!(2027 - 01 - 20), Fronted);
    sqlx::query("UPDATE dates_funding SET decision='waiting' WHERE user_id=?")
        .bind(u)
        .execute(&mut *db)
        .await
        .unwrap();
    check!(jan, Waiting);
}

#[tokio::test]
async fn savings_funded_is_reversible_and_clears_on_refiling() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_money(&t, &s).await;
    exec(&t, &s, &p, "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, category, account_id, source, dedupe_key)
        VALUES ('{p}extra', '{u}', '2026-10-04', 'debit', 50000, 'gifts', '{p}hdfc', 'sms', '{p}don')").await;
    let path = "/api/ingest/transactions/update";
    let id = format!("{p}extra");
    for (key, extra) in [
        ("extra-on", true),
        ("extra-off", false),
        ("extra-again", true),
    ] {
        let body = serde_json::json!({"txn_id":id,"savings_funded":extra});
        let res = t
            .call(
                Method::POST,
                path,
                &[("authorization", &s.bearer()), ("idempotency-key", key)],
                Some(body),
            )
            .await;
        assert_eq!(res.status, StatusCode::OK, "{}", res.text);
        let mut conn = t.db.acquire().await.unwrap();
        let input = load_input(&mut conn, &s.user_id, TODAY, 330)
            .await
            .unwrap_or_else(|e| panic!("{}", e.1));
        let row = input.bank_rows.iter().find(|r| r.txn_id == id).unwrap();
        assert_eq!(row.category, "gifts");
        assert_eq!(row.spends, !extra);
    }
    exec(
        &t,
        &s,
        &p,
        "UPDATE transactions SET category='food' WHERE txn_id='{p}extra'",
    )
    .await;
    assert_eq!(
        t.scalar(&format!(
            "SELECT COUNT(*) FROM savings_spends WHERE txn_id='{id}'"
        ))
        .await,
        0
    );
}
