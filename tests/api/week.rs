//! The weekly check through the API (Stage 4 Task 3): `GET /api/week` is the engine's `week`;
//! ticks and food answers change this week and last only; a week is frozen into `week_results` once
//! it can no longer change (14 days after it starts) and is never rewritten; the partner sees none
//! of it. Weeks start on Monday (the default); the app clock is Wednesday 2026-12-16, 10:00 in India.
//! Week recording is on (`WEEK_FREEZE_LIVE`); older tests still wrap themselves in `with_week_freeze`.

use axum::http::{Method, StatusCode};
use joy::db::{
        money::{settled, Mode},
        week::{with_week_freeze, WEEK_FREEZE_LIVE},
    };
use serde_json::{json, Value};
use time::{
    macros::{date, datetime},
    OffsetDateTime,
};

use crate::common::{Res, Session, TestApp, COUNTER, app_at, real_person};

/// Wednesday 2026-12-16, 10:00 in India.
const WED: OffsetDateTime = datetime!(2026-12-16 04:30:00 UTC);

async fn person(t: &TestApp) -> Session {
    real_person(t, "week").await
}

async fn get_as(t: &TestApp, s: &Session, path: &str) -> Res {
    t.call(Method::GET, path, &[("authorization", &s.bearer())], None).await
}

async fn post_as(t: &TestApp, s: &Session, path: &str, body: Value) -> Res {
    t.call(Method::POST, path, &[("authorization", &s.bearer())], Some(body)).await
}

async fn ok(t: &TestApp, s: &Session, path: &str, body: Value) -> Value {
    let r = post_as(t, s, path, body.clone()).await;
    assert_eq!(r.status, StatusCode::OK, "{path} {body}: {}", r.text);
    r.json
}

async fn week(t: &TestApp, s: &Session) -> Value {
    let r = get_as(t, s, "/api/week").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json
}

async fn exec(t: &TestApp, s: &Session, p: &str, sql: &str) {
    t.exec(&sql.replace("{u}", &s.user_id).replace("{p}", p)).await;
}

async fn tick(t: &TestApp, s: &Session, day: &str, habit: &str, done: bool) -> Value {
    ok(t, s, "/api/week/tick", json!({"day": day, "habit": habit, "done": done})).await
}

fn day<'a>(view: &'a Value, d: &str) -> &'a Value {
    view["days"].as_array().unwrap().iter().find(|x| x["day"] == d).unwrap_or_else(|| panic!("no {d} in {view}"))
}

/// HDFC spending ₹50,000 (known on 1 Dec) and an allowance of ₹6,000 a month. With `payday` the
/// person is paid ₹1,00,000 on that day into HDFC. Returns the id prefix.
async fn seed(t: &TestApp, s: &Session, payday: Option<u8>) -> String {
    let p = format!("k{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    exec(t, s, &p, "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, balance_as_of, balance_source, last_4_digits) VALUES
        ('{p}hdfc', '{u}', 'HDFC', 'bank', 5000000, 5000000, 'spending', '2026-12-01T04:00:00Z', 'typed', '1111')").await;
    exec(t, s, &p, "INSERT INTO user_settings (user_id, spending_paise, auto_post) VALUES ('{u}', 600000, 0)").await;
    if let Some(d) = payday {
        exec(t, s, &p, &format!("INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at)
            VALUES ('{{p}}pay', '{{u}}', 'Salary', 10000000, {d}, '{{p}}hdfc', '2026-01-01T00:00:00Z')")).await;
    }
    p
}

/// A debit on HDFC on `on`, from a merchant named after its category.
async fn debit(t: &TestApp, s: &Session, p: &str, id: &str, on: &str, paise: i64, category: &str) {
    exec(t, s, p, &format!("INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, account_id, source, dedupe_key, created_at)
        VALUES ('{{p}}{id}', '{{u}}', '{on}', 'debit', {paise}, 'A {category} place', '{category}', '{{p}}hdfc', 'manual', '{{p}}{id}', '{on}T06:00:00Z')")).await;
}

async fn results(t: &TestApp, s: &Session) -> Vec<(String, i64, i64, i64, i64, i64, i64, i64)> {
    sqlx::query_as("SELECT week_start, gym_days, healthy_days, gym_target, healthy_target, spent_paise, share_paise, good FROM week_results WHERE user_id = ? ORDER BY week_start")
        .bind(&s.user_id)
        .fetch_all(&t.db)
        .await
        .unwrap()
}

#[tokio::test]
async fn week_reads_the_engine() {
    let t = app_at(None, WED).await;
    let s = person(&t).await;
    seed(&t, &s, Some(1)).await;
    tick(&t, &s, "2026-12-14", "gym", true).await;
    let w = week(&t, &s).await;
    let r = get_as(&t, &s, "/api/dashboard/summary").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(w, r.json["week"]);
    assert_eq!(w["this"]["start"], "2026-12-14");
    assert_eq!(w["last"]["start"], "2026-12-07");
    assert_eq!((w["gym_target"].as_i64(), w["healthy_target"].as_i64()), (Some(3), Some(5)), "the defaults with no settings row");
}

/// Sunday 2026-12-20, the last day of the week: gym on 3 days and healthy on 5, no spending.
#[tokio::test]
async fn ticks_make_a_good_week() {
    let t = app_at(None, datetime!(2026-12-20 04:30:00 UTC)).await;
    let s = person(&t).await;
    seed(&t, &s, None).await;
    for d in ["2026-12-14", "2026-12-16", "2026-12-18"] {
        tick(&t, &s, d, "gym", true).await;
    }
    let mut w = Value::Null;
    for d in ["2026-12-14", "2026-12-15", "2026-12-16", "2026-12-17", "2026-12-19"] {
        w = tick(&t, &s, d, "healthy", true).await;
    }
    assert_eq!(w, week(&t, &s).await, "a tick answers the new week");
    let this = &w["this"];
    assert_eq!((this["gym_days"].as_i64(), this["healthy_days"].as_i64()), (Some(3), Some(5)));
    assert_eq!((this["met"].as_i64(), this["good"].as_bool(), this["within_means"].as_bool()), (Some(3), Some(true), Some(true)));
    assert_eq!(this["decided"], false);
    assert_eq!(w["run"].as_i64(), Some(1));
    assert_eq!(day(this, "2026-12-15")["gym"], Value::Null, "never answered");
    assert_eq!(day(this, "2026-12-15")["healthy"], true);
}

#[tokio::test]
async fn only_this_week_and_last() {
    let t = app_at(None, WED).await;
    let s = person(&t).await;
    for (d, msg) in [("2026-12-06", "Only this week and last week can be changed."), ("2026-12-17", "That day hasn't happened yet.")] {
        let r = post_as(&t, &s, "/api/week/tick", json!({"day": d, "habit": "gym", "done": true})).await;
        assert_eq!((r.status, r.json["field"].as_str(), r.json["message"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("day"), Some(msg)), "{}", r.text);
        let r = post_as(&t, &s, "/api/week/food", json!({"day": d, "healthy": true})).await;
        assert_eq!((r.status, r.json["field"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("day")), "{}", r.text);
    }
    let r = post_as(&t, &s, "/api/week/tick", json!({"day": "2026-12-07", "habit": "swim", "done": true})).await;
    assert_eq!((r.status, r.json["field"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("habit")), "{}", r.text);
    let r = post_as(&t, &s, "/api/week/tick", json!({"day": "7 Dec", "habit": "gym", "done": true})).await;
    assert_eq!((r.status, r.json["field"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("day")), "{}", r.text);
    // Last week's first day can still be changed, and shows in last week.
    let w = tick(&t, &s, "2026-12-07", "gym", true).await;
    assert_eq!(day(&w["last"], "2026-12-07")["gym"], true);
    assert_eq!(day(&w["last"], "2026-12-07")["can_change"], true);
    assert_eq!(day(&w["this"], "2026-12-17")["can_change"], false);
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM week_ticks WHERE user_id = '{}'", s.user_id)).await, 1);
}

#[tokio::test]
async fn food_answer_stops_the_question() {
    let t = app_at(None, WED).await;
    let s = person(&t).await;
    let p = seed(&t, &s, Some(1)).await;
    debit(&t, &s, &p, "f1", "2026-12-15", 45_000, "food").await;
    let w = week(&t, &s).await;
    let food = w["food"].as_array().unwrap();
    assert_eq!(food.len(), 1, "{w}");
    assert_eq!((food[0]["day"].as_str(), food[0]["text"].as_str()), (Some("2026-12-15"), Some("Was Tuesday healthy?")));
    assert_eq!(day(&w["this"], "2026-12-15")["eating_out"], true);
    let w = ok(&t, &s, "/api/week/food", json!({"day": "2026-12-15", "healthy": false})).await;
    assert_eq!(w["food"].as_array().unwrap().len(), 0, "{w}");
    assert_eq!(day(&w["this"], "2026-12-15")["healthy"], false);
    let src: String = sqlx::query_scalar("SELECT source FROM week_ticks WHERE user_id = ? AND habit = 'healthy'").bind(&s.user_id).fetch_one(&t.db).await.unwrap();
    assert_eq!(src, "food");
}

/// Week recording is on (Stage 4 finished, 18 Dec 2026): without any test switch, a week long
/// decided is frozen by the first look at the plan after its 14th day, and a later look finds
/// nothing left to settle.
#[tokio::test]
async fn decided_weeks_are_recorded() {
    const { assert!(WEEK_FREEZE_LIVE, "week recording is on since Stage 4 finished") };
    let t = app_at(None, WED).await;
    let s = person(&t).await;
    seed(&t, &s, Some(1)).await;
    tick(&t, &s, "2026-12-14", "gym", true).await;
    let later = app_at(Some(t.db.clone()), datetime!(2027-01-11 04:30:00 UTC)).await;
    for path in ["/api/dashboard/summary", "/api/week"] {
        let r = get_as(&later, &s, path).await;
        assert_eq!(r.status, StatusCode::OK, "{path}: {}", r.text);
    }
    let frozen = results(&t, &s).await;
    assert!(frozen.iter().any(|r| r.0 == "2026-12-14" && r.1 == 1), "the week of 14 Dec is recorded: {frozen:?}");
    let mut conn = t.db.acquire().await.unwrap();
    let look = settled(&mut conn, &s.user_id, date!(2027 - 01 - 11), datetime!(2027-01-11 05:00:00 UTC), 330, Mode::Look).await.map_err(|e| e.1).unwrap();
    assert!(look.is_some_and(|l| !l.wrote), "a GET finds nothing left to settle");
}

/// The week of 14 Dec is frozen once the clock reaches 28 Dec (14 days after it starts): one row,
/// written once by two summaries at once, and never rewritten afterwards.
#[tokio::test]
async fn a_decided_week_is_frozen_once() {
    with_week_freeze(async {
        let t = app_at(None, WED).await;
        let s = person(&t).await;
        for d in ["2026-12-14", "2026-12-15", "2026-12-16"] {
            tick(&t, &s, d, "gym", true).await;
            tick(&t, &s, d, "healthy", true).await;
        }
        assert!(results(&t, &s).await.is_empty(), "nothing is frozen while the week can change");
        // Sunday 27 Dec: the 14th's week is the week before last, but 14 + 14 = 28 > 27: not frozen yet.
        let sun = app_at(Some(t.db.clone()), datetime!(2026-12-27 04:30:00 UTC)).await;
        week(&sun, &s).await;
        assert!(results(&t, &s).await.is_empty(), "not before its 14th day");
        let later = app_at(Some(t.db.clone()), datetime!(2026-12-28 04:30:00 UTC)).await;
        let (a, b) = tokio::join!(get_as(&later, &s, "/api/dashboard/summary"), get_as(&later, &s, "/api/week"));
        assert_eq!((a.status, b.status), (StatusCode::OK, StatusCode::OK), "{} {}", a.text, b.text);
        let frozen = results(&t, &s).await;
        assert_eq!(frozen, vec![("2026-12-14".to_string(), 3, 3, 3, 5, 0, 0, 0)], "gym 3 of 3, healthy 3 of 5: not good");
        // S2-R46 / F-M17: settled with the freeze, the next look writes nothing.
        let mut conn = t.db.acquire().await.unwrap();
        let look = settled(&mut conn, &s.user_id, date!(2026 - 12 - 28), datetime!(2026-12-28 05:00:00 UTC), 330, Mode::Look).await.map_err(|e| e.1).unwrap();
        assert!(look.is_some_and(|l| !l.wrote), "nothing left to settle");
        drop(conn);
        // Targets change afterwards: the frozen week keeps its own.
        ok(&later, &s, "/api/week/targets", json!({"gym_days": 2, "healthy_days": 2})).await;
        week(&later, &s).await;
        assert_eq!(results(&t, &s).await, frozen);
        let created: Vec<String> = sqlx::query_scalar("SELECT created_at FROM week_results WHERE user_id = ?").bind(&s.user_id).fetch_all(&t.db).await.unwrap();
        assert_eq!(created, vec!["2026-12-28T04:30:00Z".to_string()]);
    })
    .await;
}

/// A frozen verdict is permanent: targets lowered, a big debit written into the week afterwards,
/// a week later still: the row is the same, and the run reads it.
#[tokio::test]
async fn a_frozen_verdict_never_changes() {
    with_week_freeze(async {
        let t = app_at(None, WED).await;
        let s = person(&t).await;
        let p = seed(&t, &s, None).await;
        ok(&t, &s, "/api/week/targets", json!({"gym_days": 1, "healthy_days": 1})).await;
        tick(&t, &s, "2026-12-14", "gym", true).await;
        tick(&t, &s, "2026-12-14", "healthy", true).await;
        let later = app_at(Some(t.db.clone()), datetime!(2026-12-28 04:30:00 UTC)).await;
        week(&later, &s).await;
        let frozen = results(&t, &s).await;
        assert_eq!(frozen.len(), 1);
        assert_eq!(frozen[0].7, 1, "good when it froze: {frozen:?}");
        ok(&later, &s, "/api/week/targets", json!({"gym_days": 7, "healthy_days": 7})).await;
        debit(&t, &s, &p, "late", "2026-12-15", 9_000_000, "shopping").await;
        for at in [datetime!(2026-12-28 06:30:00 UTC), datetime!(2027-01-04 04:30:00 UTC)] {
            let w = week(&app_at(Some(t.db.clone()), at).await, &s).await;
            assert_eq!(results(&t, &s).await[0], frozen[0], "the row is never rewritten");
            assert!(w["best_run"].as_i64().unwrap() >= 1, "the run reads the frozen verdict: {w}");
        }
    })
    .await;
}

/// F-C5: the week being frozen lies before the pay period (payday on the 25th, frozen on the
/// 30th): its rows are still read, so a ₹5,000 week is frozen as not within means.
#[tokio::test]
async fn a_week_before_payday_is_frozen_from_its_own_rows() {
    with_week_freeze(async {
        let t = app_at(None, WED).await;
        let s = person(&t).await;
        let p = seed(&t, &s, Some(25)).await;
        tick(&t, &s, "2026-12-14", "gym", true).await;
        debit(&t, &s, &p, "big", "2026-12-15", 500_000, "shopping").await;
        let later = app_at(Some(t.db.clone()), datetime!(2026-12-30 04:30:00 UTC)).await;
        let w = week(&later, &s).await;
        assert_eq!(w["this"]["start"], "2026-12-28");
        let frozen = results(&t, &s).await;
        assert_eq!(frozen.len(), 1, "the week of 14 Dec (21 Dec's waits until 4 Jan): {frozen:?}");
        let (start, .., spent, share, good) = frozen[0].clone();
        assert_eq!((start.as_str(), spent, good), ("2026-12-14", 500_000, 0));
        assert!(share < spent, "not within means: share {share}");
    })
    .await;
}

#[tokio::test]
async fn targets_out_of_range_are_422() {
    let t = app_at(None, WED).await;
    let s = person(&t).await;
    for (body, field) in [
        (json!({"gym_days": 0, "healthy_days": 5}), "gym_days"),
        (json!({"gym_days": 8, "healthy_days": 5}), "gym_days"),
        (json!({"gym_days": 3, "healthy_days": 0}), "healthy_days"),
        (json!({"gym_days": 3, "healthy_days": 8}), "healthy_days"),
    ] {
        let r = post_as(&t, &s, "/api/week/targets", body.clone()).await;
        assert_eq!((r.status, r.json["field"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some(field)), "{body}: {}", r.text);
    }
    let w = ok(&t, &s, "/api/week/targets", json!({"gym_days": 4, "healthy_days": 6})).await;
    assert_eq!((w["gym_target"].as_i64(), w["healthy_target"].as_i64()), (Some(4), Some(6)));
    // S4-R14: no income and no spending account: within means is not tracked, so nothing is met.
    assert_eq!((w["this"]["met"].as_i64(), w["this"]["within_means"].as_bool(), w["this"]["money_tracked"].as_bool()), (Some(0), Some(false), Some(false)));
}

/// F-I12: once a week is frozen, the day weeks start on can't change (the frozen weeks are keyed
/// by it); a reset keeps it.
#[tokio::test]
async fn week_start_is_fixed_once_a_week_is_frozen() {
    with_week_freeze(async {
        let t = app_at(None, WED).await;
        let s = person(&t).await;
        let settings = |week_start: i64| json!({"spending_paise": null, "spending_bps": null, "allocation_day": 10, "savings_floor_paise": null, "recovery_months": 3, "week_start": week_start, "auto_post": true});
        ok(&t, &s, "/api/plan/settings/update", settings(0)).await;
        ok(&t, &s, "/api/plan/settings/update", settings(1)).await;
        tick(&t, &s, "2026-12-14", "gym", true).await;
        let later = app_at(Some(t.db.clone()), datetime!(2026-12-28 04:30:00 UTC)).await;
        week(&later, &s).await;
        assert_eq!(results(&t, &s).await.len(), 1);
        let r = post_as(&later, &s, "/api/plan/settings/update", settings(0)).await;
        assert_eq!(
            (r.status, r.json["field"].as_str(), r.json["message"].as_str()),
            (StatusCode::UNPROCESSABLE_ENTITY, Some("week_start"), Some("Your weeks start on Monday; this keeps your good-week history right")),
            "{}",
            r.text
        );
        ok(&later, &s, "/api/plan/settings/update", settings(1)).await;
        ok(&later, &s, "/api/plan/settings/update", json!({"spending_paise": null, "spending_bps": null, "allocation_day": 10, "savings_floor_paise": null, "recovery_months": 3, "week_start": 1, "auto_post": false})).await;
        let r = get_as(&later, &s, "/api/plan/settings/get").await;
        assert_eq!(r.json["week_start"], 1);
    })
    .await;
}

/// The partner signs in to the same app: their week is their own and empty, the owner's ticks and
/// frozen weeks never show in it, theirs never show in the owner's, and no path names the other.
#[tokio::test]
async fn partner_sees_none_of_it() {
    with_week_freeze(async {
        let t = app_at(None, WED).await;
        let owner = person(&t).await;
        let partner = person(&t).await;
        exec(&t, &owner, "", &format!("INSERT INTO couples (couple_id, user_0, user_1) VALUES ('c-{}', '{{u}}', '{}')", owner.user_id, partner.user_id)).await;
        for d in ["2026-12-14", "2026-12-15", "2026-12-16"] {
            tick(&t, &owner, d, "gym", true).await;
        }
        let later = app_at(Some(t.db.clone()), datetime!(2026-12-28 04:30:00 UTC)).await;
        week(&later, &owner).await;
        assert_eq!(results(&t, &owner).await.len(), 1);
        let theirs = week(&later, &partner).await;
        assert!(results(&t, &partner).await.is_empty());
        let answered = |w: &Value| -> usize {
            ["this", "last"].iter().flat_map(|k| w[k]["days"].as_array().unwrap().iter()).filter(|d| !d["gym"].is_null() || !d["healthy"].is_null()).count()
        };
        assert_eq!(answered(&theirs), 0, "{theirs}");
        assert_eq!((theirs["run"].as_i64(), theirs["best_run"].as_i64()), (Some(0), Some(0)));
        // The partner's tick (with the owner's id in the body) lands on the partner only.
        let r = post_as(&later, &partner, "/api/week/tick", json!({"day": "2026-12-28", "habit": "healthy", "done": true, "user_id": owner.user_id})).await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.text);
        assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM week_ticks WHERE user_id = '{}' AND habit = 'healthy'", owner.user_id)).await, 0);
        let mine = week(&later, &owner).await;
        assert_eq!(day(&mine["this"], "2026-12-28")["healthy"], Value::Null, "{mine}");
        // No route names a person: the owner's id in a path is an unknown path, 404, never 403.
        for path in [format!("/api/week/{}", owner.user_id), format!("/api/week?user_id={}", owner.user_id)] {
            let r = get_as(&later, &partner, &path).await;
            assert_ne!(r.status, StatusCode::FORBIDDEN, "{path}");
            if r.status == StatusCode::OK {
                assert_eq!(answered(&r.json), 1, "only the partner's own tick: {}", r.text);
            } else {
                assert_eq!(r.status, StatusCode::NOT_FOUND, "{path}: {}", r.text);
            }
        }
    })
    .await;
}

/// Every week POST honours `Idempotency-Key`: the same key with a different body replays the first
/// answer and writes nothing more.
#[tokio::test]
async fn same_tick_twice_with_one_key_is_one() {
    let t = app_at(None, WED).await;
    let s = person(&t).await;
    let send = |path: &'static str, body: Value, key: &'static str| {
        let (t, bearer) = (t.clone(), s.bearer());
        async move { t.call(Method::POST, path, &[("authorization", &bearer), ("idempotency-key", key)], Some(body)).await }
    };
    for (path, first, second, key) in [
        ("/api/week/tick", json!({"day": "2026-12-14", "habit": "gym", "done": true}), json!({"day": "2026-12-14", "habit": "gym", "done": false}), "wk-tick"),
        ("/api/week/food", json!({"day": "2026-12-15", "healthy": true}), json!({"day": "2026-12-15", "healthy": false}), "wk-food"),
        ("/api/week/targets", json!({"gym_days": 4, "healthy_days": 4}), json!({"gym_days": 6, "healthy_days": 6}), "wk-targets"),
    ] {
        let a = send(path, first, key).await;
        let b = send(path, second, key).await;
        assert_eq!((a.status, b.status), (StatusCode::OK, StatusCode::OK), "{path}: {} {}", a.text, b.text);
        assert_eq!(a.json, b.json, "{path}: replayed");
    }
    let w = week(&t, &s).await;
    assert_eq!(day(&w["this"], "2026-12-14")["gym"], true);
    assert_eq!(day(&w["this"], "2026-12-15")["healthy"], true);
    assert_eq!((w["gym_target"].as_i64(), w["healthy_target"].as_i64()), (Some(4), Some(4)));
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM week_ticks WHERE user_id = '{}'", s.user_id)).await, 2);
}

/// S4-R11 (C1): payday on the 18th; spread "Travel" ₹3,000, paid down by a ₹3,000 travel pass on
/// 19 Nov; a ₹2,000 cab on 8 Dec. The week of 7 Dec lies in the period from 18 Nov, which is read
/// from its own start: the pass already paid the spread off, so the cab is spending, and the week
/// is frozen on 21 Dec as ₹2,000 spent, not within means.
#[tokio::test]
async fn a_spread_paid_before_the_window_stays_paid() {
    with_week_freeze(async {
        let t = app_at(None, WED).await;
        let s = person(&t).await;
        let p = seed(&t, &s, Some(18)).await;
        exec(&t, &s, &p, "INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, account_id, category, created_at, spread)
            VALUES ('{p}travel', '{u}', 'Travel', 300000, 1, '{p}hdfc', 'travel', '2026-01-01T00:00:00Z', 1)").await;
        debit(&t, &s, &p, "pass", "2026-11-19", 300_000, "travel").await;
        debit(&t, &s, &p, "cab", "2026-12-08", 200_000, "travel").await;
        tick(&t, &s, "2026-12-07", "gym", true).await;
        let w = week(&t, &s).await;
        assert_eq!((w["last"]["start"].as_str(), w["last"]["spent_paise"].as_i64()), (Some("2026-12-07"), Some(200_000)), "{}", w["last"]);
        let later = app_at(Some(t.db.clone()), datetime!(2026-12-21 04:30:00 UTC)).await;
        week(&later, &s).await;
        let frozen = results(&t, &s).await;
        assert_eq!(frozen.len(), 1, "{frozen:?}");
        let (start, .., spent, share, good) = frozen[0].clone();
        assert_eq!((start.as_str(), spent, good), ("2026-12-07", 200_000, 0));
        assert!(share < spent, "not within means: share {share}");
    })
    .await;
}

/// S4-R13 (I2): a week is judged against its own share. Payday on the 18th: the week of 7 Dec lies
/// in the 30-day period from 18 Nov; it is frozen on 21 Dec, in the 31-day period from 18 Dec,
/// with the share it showed on its own last day (Sunday 13 Dec), not the new period's; a need
/// skipped in the new period (its share is yours to spend then) leaves it alone too.
#[tokio::test]
async fn a_week_frozen_later_keeps_its_own_share() {
    with_week_freeze(async {
        let t = app_at(None, datetime!(2026-12-13 04:30:00 UTC)).await;
        let s = person(&t).await;
        let p = seed(&t, &s, Some(18)).await;
        tick(&t, &s, "2026-12-07", "gym", true).await;
        let then = week(&t, &s).await;
        assert_eq!(then["this"]["start"], "2026-12-07");
        let own = then["this"]["share_paise"].as_i64().unwrap();
        exec(&t, &s, &p, "INSERT INTO goals (goal_id, user_id, name, target_paise, target_date, priority, created_at) VALUES ('{p}g', '{u}', 'A need', 1200000, '2027-12-01', 1, '2026-12-01T00:00:00Z')").await;
        exec(&t, &s, &p, "INSERT INTO goal_skips (goal_id, period_key, created_at) VALUES ('{p}g', '2026-12-18', '2026-12-21T04:00:00Z')").await;
        let later = app_at(Some(t.db.clone()), datetime!(2026-12-21 04:30:00 UTC)).await;
        let now = week(&later, &s).await;
        assert_ne!(now["this"]["share_paise"].as_i64(), Some(own), "the new period's share differs: {}", now["this"]);
        let frozen = results(&t, &s).await;
        assert_eq!(frozen.len(), 1, "{frozen:?}");
        assert_eq!((frozen[0].0.as_str(), frozen[0].6), ("2026-12-07", own));
    })
    .await;
}

/// Stage 4 parked minor (after S4-R16): a lump goal contribution (no `period_key`) dated after a
/// week's last day is not part of that week's plan, so it cannot move the share the week freezes
/// with. A need skipped in the week's pay period (its share is the week's to spend); ₹10,000 put
/// into it on 15 Dec; the week of 7 Dec freezes on 21 Dec with the share it showed on 13 Dec.
#[tokio::test]
async fn a_later_lump_contribution_leaves_an_ended_weeks_share() {
    with_week_freeze(async {
        let t = app_at(None, datetime!(2026-12-13 04:30:00 UTC)).await;
        let s = person(&t).await;
        let p = seed(&t, &s, Some(18)).await;
        exec(&t, &s, &p, "INSERT INTO goals (goal_id, user_id, name, target_paise, target_date, priority, created_at) VALUES ('{p}g', '{u}', 'A need', 1200000, '2027-01-31', 1, '2026-12-01T00:00:00Z')").await;
        // Skipped in the week's own pay period: its share is the week's to spend, so the goal's
        // savings decide part of the share.
        exec(&t, &s, &p, "INSERT INTO goal_skips (goal_id, period_key, created_at) VALUES ('{p}g', '2026-11-18', '2026-12-01T04:00:00Z')").await;
        tick(&t, &s, "2026-12-07", "gym", true).await;
        let own = week(&t, &s).await["this"]["share_paise"].as_i64().unwrap();
        exec(&t, &s, &p, "INSERT INTO goal_contributions (goal_id, amount_paise, on_day, note, created_at) VALUES ('{p}g', 1000000, '2026-12-15', 'lump', '2026-12-15T04:00:00Z')").await;
        let later = app_at(Some(t.db.clone()), datetime!(2026-12-21 04:30:00 UTC)).await;
        week(&later, &s).await;
        let frozen = results(&t, &s).await;
        assert_eq!(frozen.len(), 1, "{frozen:?}");
        assert_eq!((frozen[0].0.as_str(), frozen[0].6), ("2026-12-07", own));
    })
    .await;
}

/// The weekly check's settings can be read back and the eating-out limit set (rupees typed, kept as
/// paise), cleared with an empty text, and kept when left out. The cap line follows it.
#[tokio::test]
async fn the_eating_out_limit_is_set_cleared_and_kept() {
    let t = app_at(None, WED).await;
    let s = person(&t).await;
    let r = get_as(&t, &s, "/api/week/settings").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json, json!({"gym_days": 3, "healthy_days": 5, "eating_out_cap_paise": null}));
    let w = ok(&t, &s, "/api/week/targets", json!({"gym_days": 4, "healthy_days": 6, "eating_out_cap": "₹4,000"})).await;
    assert_eq!(w["cap"], "Eating out ₹0 of your ₹4,000 this month");
    assert_eq!(get_as(&t, &s, "/api/week/settings").await.json, json!({"gym_days": 4, "healthy_days": 6, "eating_out_cap_paise": 400_000}));
    ok(&t, &s, "/api/week/targets", json!({"gym_days": 3, "healthy_days": 6})).await;
    assert_eq!(get_as(&t, &s, "/api/week/settings").await.json["eating_out_cap_paise"], 400_000);
    for bad in ["abc", "0", "-5"] {
        let r = post_as(&t, &s, "/api/week/targets", json!({"gym_days": 3, "healthy_days": 6, "eating_out_cap": bad})).await;
        assert_eq!((r.status, r.json["field"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("eating_out_cap")), "{bad}: {}", r.text);
    }
    let w = ok(&t, &s, "/api/week/targets", json!({"gym_days": 3, "healthy_days": 6, "eating_out_cap": ""})).await;
    assert_eq!(w["cap"], Value::Null);
    assert_eq!(get_as(&t, &s, "/api/week/settings").await.json["eating_out_cap_paise"], Value::Null);
}

/// `GET /api/week/year/{year}`: every answer of the year, one row a day, and only the caller's own.
#[tokio::test]
async fn a_year_of_ticks_is_one_row_a_day() {
    let t = app_at(None, WED).await;
    let (s, other) = (person(&t).await, person(&t).await);
    tick(&t, &s, "2026-12-15", "gym", true).await;
    tick(&t, &s, "2026-12-15", "healthy", false).await;
    exec(&t, &s, "", "INSERT INTO week_ticks (user_id, day, habit, done, source, created_at) VALUES ('{u}', '2025-03-01', 'gym', 1, 'import', '2025-03-01T00:00:00Z')").await;
    let r = get_as(&t, &s, "/api/week/year/2026").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json, json!({"year": 2026, "first_year": 2025, "today": "2026-12-16", "sharing": null, "days": [{"day": "2026-12-15", "gym": true, "healthy": false, "dates": false, "both_gym": false, "both_healthy": false}]}));
    assert_eq!(get_as(&t, &other, "/api/week/year/2026").await.json["days"], json!([]));
    assert_eq!(get_as(&t, &s, "/api/week/year/2027").await.status, StatusCode::NOT_FOUND);
}

/// "The days we both did it": shown only once both have said yes, only the days both ticked, and never
/// the partner's own; taking the yes back, or leaving the couple, ends it.
#[tokio::test]
async fn both_days_need_both_to_say_yes() {
    let t = app_at(None, WED).await;
    let (a, b) = (person(&t).await, person(&t).await);
    assert_eq!(post_as(&t, &a, "/api/week/share", json!({"on": true})).await.status, StatusCode::NOT_FOUND, "no partner yet");
    t.exec(&format!("INSERT INTO couples (couple_id, user_0, user_1) VALUES ('hs{0}', '{0}', '{1}')", a.user_id, b.user_id)).await;
    tick(&t, &a, "2026-12-14", "gym", true).await;
    tick(&t, &b, "2026-12-14", "gym", true).await;
    tick(&t, &b, "2026-12-15", "gym", true).await;
    tick(&t, &a, "2026-12-15", "healthy", true).await;
    tick(&t, &b, "2026-12-15", "healthy", false).await;
    let year = async |s: &Session| get_as(&t, s, "/api/week/year/2026").await.json;
    let both = |y: &Value| -> Vec<String> {
        y["days"].as_array().unwrap().iter().filter(|d| d["both_gym"] == true || d["both_healthy"] == true).map(|d| d["day"].as_str().unwrap().to_string()).collect()
    };
    assert_eq!(year(&a).await["sharing"], json!({"mine": false, "theirs": false}));
    ok(&t, &a, "/api/week/share", json!({"on": true})).await;
    // One yes shows nothing, to either.
    assert!(both(&year(&a).await).is_empty() && both(&year(&b).await).is_empty());
    assert_eq!(year(&b).await["sharing"], json!({"mine": false, "theirs": true}));
    ok(&t, &b, "/api/week/share", json!({"on": true})).await;
    let mine = year(&a).await;
    assert_eq!(both(&mine), ["2026-12-14"], "{mine}");
    assert_eq!(day(&mine, "2026-12-15")["gym"], Value::Null, "the partner's own tick never shows: {mine}");
    ok(&t, &b, "/api/week/share", json!({"on": false})).await;
    assert!(both(&year(&a).await).is_empty());
    ok(&t, &b, "/api/week/share", json!({"on": true})).await;
    t.exec(&format!("UPDATE couples SET user_1 = NULL WHERE user_1 = '{}'", b.user_id)).await;
    let left = year(&a).await;
    assert!(both(&left).is_empty() && left["sharing"].is_null(), "{left}");
}

#[tokio::test]
async fn practice_is_private_reversible_and_counts_distinct_days_across_a_gap() {
    let t = crate::common::app_at(None, time::macros::datetime!(2027-01-12 04:30:00 UTC)).await;
    let s = crate::common::real_person(&t, "practice").await;
    let other = crate::common::real_person(&t, "practice").await;
    let path = "/api/week/practice";
    let auth = s.bearer();
    let headers = [("authorization", auth.as_str())];
    let post = |b| t.call(Method::POST, path, &headers, Some(b));
    let plan = json!({"action":"plan","month":"2027-01","focus":"walk","cue":"After lunch","reward":"Music"});
    assert_eq!(post(plan.clone()).await.status, StatusCode::OK);
    let check = |day, small| json!({"action":"check","day":day,"focus":"walk","small":small});
    for d in ["2027-01-01","2027-01-02","2027-01-02","2027-01-09"] {
        let r = post(check(d, Some(true))).await;
        assert_eq!(r.json["months"][0]["ready"], 0, "{}",r.text);
    }
    assert_eq!(post(check("2027-01-13", Some(false))).await.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(post(check("2027-01-12", Some(false))).await.json["months"][0]["ready"], 1);
    let mut changed = plan;
    changed["focus"] = json!("sleep");
    assert_eq!(post(changed).await.status, StatusCode::CONFLICT);
    let enjoy = json!({"action":"enjoy","month":"2027-01","expected":0,"undo":false});
    assert_eq!(post(enjoy.clone()).await.json["months"][0]["ready"], 0);
    assert_eq!(post(enjoy).await.status, StatusCode::CONFLICT);
    assert_eq!(post(json!({"action":"enjoy","month":"2027-01","expected":1,"undo":true})).await.json["months"][0]["ready"], 1);
    assert_eq!(post(check("2027-01-12", None)).await.json["months"][0]["ready"], 0);
    assert_eq!(post(json!({"action":"pause","month":"2027-01","paused":true})).await.status,StatusCode::OK);
    assert_eq!(post(check("2027-01-12", Some(true))).await.status,StatusCode::CONFLICT);
    let theirs = t.call(Method::GET, path, &[("authorization", &other.bearer())], None).await;
    assert_eq!(theirs.json["months"], json!([]));
    let page = joy::db::practice::load(&mut t.db.acquire().await.unwrap(), &s.user_id, date!(2027-02-01)).await.unwrap();
    assert!(page.days.is_empty());
    assert_eq!(page.months[0].days, 3);
}

#[tokio::test]
async fn personal_habits_are_private_reversible_and_independent_of_rewards() {
    let t = app_at(None, WED).await;
    let s = person(&t).await;
    let other = person(&t).await;
    let path = "/api/week/habits";
    let before = week(&t, &s).await;
    let create = json!({"action":"create","name":" Learn Rust ","target":3,"from_dates":false});
    let board = ok(&t,&s,path,create.clone()).await;
    assert_eq!(board["week"][0],"2026-12-14");
    assert_eq!(board["habits"][0]["name"],"Learn Rust");
    let id = &board["habits"][0]["habit_id"];
    let check = json!({"action":"check","day":"2026-12-16","habit_id":id,"done":true});
    for _ in 0..2 {
        assert_eq!(ok(&t,&s,path,check.clone()).await["habits"][0]["days"],json!(["2026-12-16"]));
    }
    assert_eq!(week(&t,&s).await,before);
    assert_eq!(get_as(&t,&other,path).await.json["habits"],json!([]));
    assert_eq!(post_as(&t,&other,path,check.clone()).await.status, StatusCode::UNPROCESSABLE_ENTITY);
    for body in [
        create,
        json!({"action":"edit","habit_id":id,"name":"Read","target":8}),
        json!({"action":"check","habit_id":id,"day":"2026-12-13","done":true}),
        json!({"action":"check","habit_id":id,"day":"2026-12-17","done":true}),
    ] {
        assert_eq!(post_as(&t,&s,path,body).await.status,StatusCode::UNPROCESSABLE_ENTITY);
    }
    ok(&t,&s,path,json!({"action":"pause","habit_id":id,"paused":true})).await;
    assert_eq!(post_as(&t,&s,path,check).await.status,StatusCode::UNPROCESSABLE_ENTITY);
    ok(&t,&s,path,json!({"action":"pause","habit_id":id,"paused":false})).await;
    let changed = ok(&t,&s,path,json!({"action":"edit","habit_id":id,"name":"Read","target":2})).await;
    assert_eq!(changed["habits"][0]["target"],2);
    assert_eq!(changed["habits"][0]["days"],json!(["2026-12-16"]));
    let later = app_at(Some(t.db.clone()),datetime!(2026-12-21 04:30:00 UTC)).await;
    assert_eq!(get_as(&later,&s,path).await.json["habits"][0]["days"],json!([]));
    let undone = ok(&t,&s,path,json!({"action":"check","habit_id":id,"day":"2026-12-16","done":false})).await;
    assert_eq!(undone["habits"][0]["days"],json!([]));
}

#[tokio::test]
async fn personal_habits_count_only_visible_confirmed_local_days() {
    let t = app_at(None, WED).await;
    let a = person(&t).await;
    let b = person(&t).await;
    let path = "/api/week/habits";
    let c = format!("dates{}", a.user_id);
    t.exec(&format!("INSERT INTO couples (couple_id,user_0,user_1) VALUES ('{c}','{}','{}')",a.user_id,b.user_id)).await;
    t.exec(&format!("INSERT INTO joy_activities (couple_id,title,setting,duration) VALUES ('{c}','Walk','out','2h')")).await;
    for (time,confirmed,sealed) in [
        ("2026-12-13 20:00", "1", 0), ("2026-12-14 08:00", "1", 0),
        ("2026-12-15 08:00", "1", 1), ("2026-12-16 01:00", "NULL", 0),
        ("2026-12-18 04:00", "1", 0),
    ] {
        t.exec(&format!("INSERT INTO joy_history (couple_id,activity_id,picked_at,outcome,drawn_by,surprise,revealed,confirmed_at)
            VALUES ('{c}',(SELECT max(id) FROM joy_activities WHERE couple_id='{c}'),unixepoch('{time}'),'did_it',0,{sealed},0,{confirmed})")).await;
    }
    let create = json!({"action":"create","name":"Time together","target":1,"from_dates":true});
    let board = ok(&t,&b,path,create.clone()).await;
    assert_eq!(board["habits"][0]["days"],json!(["2026-12-14"]));
    let id = &board["habits"][0]["habit_id"];
    assert_eq!(post_as(&t,&b,path,json!({"action":"check","habit_id":id,"day":"2026-12-16","done":true})).await.status,StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(ok(&t,&a,path,create).await["habits"][0]["days"],json!(["2026-12-14","2026-12-15"]));
    let manual = ok(&t,&b,path,json!({"action":"create","name":"Walk","target":3,"from_dates":false})).await;
    let habit = &manual["habits"][1]["habit_id"];
    let source:i64 = sqlx::query_scalar("SELECT id FROM joy_history WHERE surprise=1 AND couple_id=?").bind(&c).fetch_one(&t.db).await.unwrap();
    let link=json!({"action":"link","habit_id":habit,"day":"2026-12-15","history_id":source,"linked":true});
    assert_eq!(post_as(&t,&b,path,link.clone()).await.status,StatusCode::UNPROCESSABLE_ENTITY);
    t.exec(&format!("UPDATE joy_history SET revealed=1 WHERE couple_id='{c}' AND surprise=1")).await;
    let linked = ok(&t,&b,path,link).await;
    assert_eq!(linked["habits"][1]["days"],json!(["2026-12-15"]));
    assert_eq!(linked["habits"][1]["manual"],json!([]));
    assert!(!get_as(&t,&a,path).await.text.contains(habit.as_str().unwrap()));
    assert_eq!(get_as(&t,&b,path).await.json["habits"][0]["days"],json!(["2026-12-14","2026-12-15"]));
    t.exec(&format!("UPDATE joy_history SET outcome='cancelled' WHERE couple_id='{c}' AND surprise=1")).await;
    assert_eq!(get_as(&t,&b,path).await.json["habits"][1]["days"],json!([]));
    assert_eq!(get_as(&t,&b,path).await.json["habits"][0]["days"],json!(["2026-12-14"]));
}

#[tokio::test]
async fn habit_planning_rechecks_moves_and_keeps_history_across_new_year() {
    let t = app_at(None, datetime!(2026-12-30 04:30:00 UTC)).await;
    let s = person(&t).await;
    let path = "/api/week/habits";
    let board = ok(&t,&s,path,json!({"action":"create","name":"Walk","target":2,"from_dates":false,
        "schedule":{"preferred":8,"at_min":1100,"minutes":45,"minimum":"Around the block"}})).await;
    let id = &board["habits"][0]["habit_id"];
    let hours = |office| json!({"action":"hours","hours":{"weekdays":127,"office":office,"start_min":540,"end_min":1080,"commute":45}});
    let wed = ok(&t,&s,path,hours(8)).await;
    assert_eq!(wed["habits"][0]["conflict"],"work or travel");
    assert_eq!(wed["habits"][0]["alternatives"][0],"2026-12-31");
    let choice = |kind:&str,to:Option<&str>|json!({"action":"choose","habit_id":id,"day":"2026-12-30","kind":kind,"destination":to});
    let blocked = ok(&t,&s,path,hours(127)).await;
    assert_eq!(blocked["habits"][0]["alternatives"],json!([]));
    assert_eq!(post_as(&t,&s,path,choice("move",Some("2026-12-31"))).await.status,StatusCode::UNPROCESSABLE_ENTITY);
    ok(&t,&s,path,hours(8)).await;
    let moved = ok(&t,&s,path,choice("move",Some("2027-01-01"))).await;
    assert_eq!(moved["habits"][0]["due"],false);
    let fri = app_at(Some(t.db.clone()),datetime!(2027-01-01 04:30:00 UTC)).await;
    assert_eq!(get_as(&fri,&s,path).await.json["habits"][0]["due"],true);
    for kind in ["clear","rest","small"] {
        let page = ok(&t,&s,path,choice(kind,None)).await;
        assert_eq!(page["habits"][0]["days"],json!([]));
    }
    ok(&t,&s,path,json!({"action":"energy","day":"2026-12-30","low":true})).await;
    assert_eq!(get_as(&fri,&s,path).await.json["low_energy"],false);
    let later = app_at(Some(t.db.clone()),datetime!(2027-01-04 04:30:00 UTC)).await;
    let edited = ok(&later,&s,path,json!({"action":"edit","habit_id":id,"name":"Jog","target":4})).await;
    assert_eq!(edited["habits"][0]["previous"]["target"],2);
    assert_eq!(edited["habits"][0]["previous"]["name"],"Walk");
    assert_eq!(edited["habits"][0]["choices"][0]["kind"],"small");
}

#[tokio::test]
async fn habit_planner_respects_sealed_and_overnight_plans_and_keeps_manual_days() {
    let t = app_at(None,WED).await;
    let a = person(&t).await;
    let b = person(&t).await;
    let path = "/api/week/habits";
    let c = format!("plan{}",a.user_id);
    t.exec(&format!("INSERT INTO couples (couple_id,user_0,user_1) VALUES ('{c}','{}','{}')",a.user_id,b.user_id)).await;
    t.exec(&format!("INSERT INTO joy_activities (couple_id,title,setting,duration,minutes) VALUES ('{c}','Secret dinner','out','short',120)")).await;
    t.exec(&format!("INSERT INTO joy_history (couple_id,activity_id,planned_at,outcome,drawn_by,surprise,revealed)
      VALUES ('{c}',(SELECT max(id) FROM joy_activities WHERE couple_id='{c}'),unixepoch('2026-12-16 18:00'),'did_it',0,1,0)")).await;
    let goal = json!({"action":"create","name":"Read","target":3,"from_dates":false,
        "schedule":{"preferred":8,"at_min":30,"minutes":30,"minimum":"Read a paragraph"}});
    let board = ok(&t,&b,path,goal).await;
    assert_eq!(board["outings"],json!([]));
    assert_eq!(board["habits"][0]["alternatives"][0],"2026-12-17");
    let id=&board["habits"][0]["habit_id"];
    t.exec(&format!("UPDATE joy_history SET revealed=1 WHERE couple_id='{c}'")).await;
    let visible=get_as(&t,&b,path).await.json;
    assert_eq!(visible["outings"][0]["title"],"Secret dinner");
    assert_eq!(visible["habits"][0]["alternatives"][0],"2026-12-18");
    ok(&t,&b,path,json!({"action":"create","name":"Us","target":1,"from_dates":true})).await;
    let source=&visible["outings"][0]["id"];
    let link=json!({"action":"link","habit_id":id,"history_id":source,"day":"2026-12-16","linked":true});
    assert_eq!(post_as(&t,&b,path,link.clone()).await.status,StatusCode::UNPROCESSABLE_ENTITY);
    t.exec(&format!("UPDATE joy_history SET planned_at=unixepoch('2026-12-16 03:00'),confirmed_at=1 WHERE couple_id='{c}'")).await;
    ok(&t,&b,path,json!({"action":"check","habit_id":id,"day":"2026-12-16","done":true})).await;
    let linked=ok(&t,&b,path,link).await;
    assert_eq!(linked["habits"][0]["days"],json!(["2026-12-16"]));
    t.exec(&format!("UPDATE joy_history SET planned_at=unixepoch('2026-12-15 03:00') WHERE couple_id='{c}'")).await;
    assert_eq!(get_as(&t,&b,path).await.json["habits"][0]["days"],json!(["2026-12-15","2026-12-16"]));
    let unlinked=ok(&t,&b,path,json!({"action":"link","habit_id":id,"history_id":source,"day":"2026-12-15","linked":false})).await;
    assert_eq!(unlinked["habits"][0]["days"],json!(["2026-12-16"]));
}

/// A couple with one two-hour slip. Returns (a, b, the couple's id).
async fn pair_with_a_slip(t: &TestApp) -> (Session, Session, String) {
    let (a, b) = (person(t).await, person(t).await);
    let c = format!("pair{}", a.user_id);
    t.exec(&format!("INSERT INTO couples (couple_id,user_0,user_1) VALUES ('{c}','{}','{}')", a.user_id, b.user_id)).await;
    t.exec(&format!("INSERT INTO joy_activities (couple_id,title,setting,duration,minutes) VALUES ('{c}','Dinner','out','short',120)")).await;
    (a, b, c)
}

/// "Yes, we went" and then a new day for it: the date is ahead of us again, so it takes up its new
/// time and counts for nothing until that day.
#[tokio::test]
async fn a_confirmed_date_moved_ahead_blocks_its_new_time_and_counts_nothing() {
    let t = app_at(None, WED).await;
    let (a, _, c) = pair_with_a_slip(&t).await;
    let path = "/api/week/habits";
    t.exec(&format!("INSERT INTO joy_history (couple_id,activity_id,planned_at,outcome,confirmed_at)
        VALUES ('{c}',(SELECT max(id) FROM joy_activities WHERE couple_id='{c}'),unixepoch('2026-12-17 14:30'),'did_it',1)")).await;
    ok(&t, &a, path, json!({"action":"create","name":"Us","target":1,"from_dates":true})).await;
    let board = ok(&t, &a, path, json!({"action":"create","name":"Read","target":3,"from_dates":false,
        "schedule":{"preferred":8,"at_min":1200,"minutes":30,"minimum":""}})).await;
    assert_eq!(board["habits"][0]["days"], json!([]));
    assert_eq!(board["habits"][1]["alternatives"], json!(["2026-12-18","2026-12-19","2026-12-20"]), "Thursday evening is taken");
}

/// A date kept without a time only knows when it was put in, which is not when it happened.
#[tokio::test]
async fn a_date_without_a_time_never_clashes() {
    let t = app_at(None, WED).await;
    let (a, _, c) = pair_with_a_slip(&t).await;
    t.exec(&format!("INSERT INTO joy_history (couple_id,activity_id,picked_at,outcome,confirmed_at)
        VALUES ('{c}',(SELECT max(id) FROM joy_activities WHERE couple_id='{c}'),unixepoch('2026-12-16 04:00'),'did_it',1)")).await;
    let board = ok(&t, &a, "/api/week/habits", json!({"action":"create","name":"Read","target":3,"from_dates":false,
        "schedule":{"preferred":8,"at_min":600,"minutes":30,"minimum":""}})).await;
    assert_eq!(board["habits"][0]["due"], true);
    assert_eq!(board["habits"][0]["conflict"], Value::Null, "{board}");
}

/// The answer to the first tap got lost and the phone asks again: the move is already made.
#[tokio::test]
async fn the_same_move_twice_is_one_move() {
    let t = app_at(None, WED).await;
    let s = person(&t).await;
    let path = "/api/week/habits";
    let board = ok(&t, &s, path, json!({"action":"create","name":"Read","target":3,"from_dates":false,
        "schedule":{"preferred":8,"at_min":1200,"minutes":30,"minimum":""}})).await;
    let to = |day: &str| json!({"action":"choose","habit_id":board["habits"][0]["habit_id"],"day":"2026-12-16","kind":"move","destination":day});
    let first = ok(&t, &s, path, to("2026-12-18")).await;
    assert_eq!(ok(&t, &s, path, to("2026-12-18")).await, first);
    assert_eq!(post_as(&t, &s, path, to("2026-12-19")).await.status, StatusCode::UNPROCESSABLE_ENTITY, "undo the first move before another");
}
