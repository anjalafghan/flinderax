//! One goal-contribution row per monthly move (S3-R37, Stage 4 Task 0): a month's move in two parts
//! no longer re-shares the first part when the second lands, so an answered withdrawal between them
//! keeps its draw exactly; each move's rows keep its day; undoing a move takes only its rows; rows
//! from before this (the importer's whole-period rows) still count until the next settle replaces
//! them with per-move rows of the same total.

use joy_next::db::money::load_input;
use serde_json::{json, Value};
use time::{macros::datetime, OffsetDateTime};

use super::wants::{app_at, debit_id, exec, goal, invested_at_ten, kotak, move_month, ok, person, seed, summary, LATER, NOW};
use crate::common::{Session, TestApp};

/// Every row of the seed's goals this period: (goal, move_ref, amount, on_day), in id order.
async fn period_rows(t: &TestApp, p: &str, key: &str) -> Vec<(String, String, i64, String)> {
    sqlx::query_as("SELECT goal_id, move_ref, amount_paise, on_day FROM goal_contributions WHERE goal_id LIKE ? AND period_key = ? ORDER BY id")
        .bind(format!("{p}%"))
        .bind(key)
        .fetch_all(&t.db)
        .await
        .unwrap()
}

fn tap(key: &str, p: &str, amount: i64) -> Value {
    json!({"kind": "allocation", "key": key, "amount_paise": amount, "mode": "moved", "from_account_id": format!("{p}hdfc"), "to_account_id": format!("{p}kotak")})
}

async fn move_id(t: &TestApp, s: &Session, amount: i64) -> String {
    sqlx::query_scalar("SELECT move_id FROM moves WHERE user_id = ? AND kind = 'allocation' AND amount_paise = ? ORDER BY rowid DESC LIMIT 1").bind(&s.user_id).bind(amount).fetch_one(&t.db).await.unwrap()
}

/// The seed, its balances as of the 9th: (app at 08:00, person, prefix, period key, allocation).
async fn early() -> (TestApp, Session, String, String, i64) {
    let t = app_at(None, datetime!(2026-12-10 02:30:00 UTC)).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    exec(&t, &s, &p, "UPDATE accounts SET balance_as_of = '2026-12-09T00:00:00Z' WHERE account_id LIKE '{p}%'").await;
    let plan = summary(&t, &s).await;
    let key = plan["period"]["start"].as_str().unwrap().to_string();
    let alloc = plan["budget"]["allocation_paise"].as_i64().unwrap();
    (t, s, p, key, alloc)
}

/// S3-R37's real shape: part of the month's move at 08:00; at 10:00 a Kotak withdrawal ₹1,666
/// bigger than the free money, answered "invested"; the rest of the move at 12:00 that day (and, in
/// a second run, at 12:00 the next day). The draw is ₹1,666 before the second move, after it, on
/// each of 12 reads, and the next day; Kotak's free money is the same on every read after it; move
/// 1's rows never change.
#[tokio::test]
async fn second_move_keeps_an_earlier_draw() {
    for last in [20, 10] {
        for second_at in [LATER, datetime!(2026-12-11 06:30:00 UTC)] {
            second_move_case(last, second_at).await;
        }
    }
}

async fn second_move_case(last: i64, second_at: OffsetDateTime) {
    let (t, s, p, key, alloc) = early().await;
    let first = alloc - alloc / last;
    ok(&t, &s, "/api/moves/record", tap(&key, &p, first)).await;
    let free = kotak(&summary(&t, &s).await)["free"]["paise"].as_i64().unwrap();
    let w = free / 100 + 1666;
    let at10 = app_at(Some(t.db.clone()), NOW).await;
    ok(&at10, &s, "/api/ingest/parse", json!({"text": format!("Rs.{w} debited from A/c X2222 on 10Dec26 trf to ZERODHA Refno 430599997700.")})).await;
    let txn = debit_id(&t, &s).await;
    ok(&at10, &s, "/api/money/questions/answer", json!({"txn_id": txn, "parts": [{"kind": "invested", "amount_paise": w * 100}]})).await;
    let em = format!("{p}em");
    // What free money could not pay: ₹1,666 less the paise of free money below a rupee.
    let drawn = w * 100 - free;
    assert!((166_501..=166_600).contains(&drawn));
    assert_eq!(goal(&summary(&at10, &s).await, &em)["drawn_paise"].as_i64(), Some(drawn), "1/{last}: before the second move");
    let m1 = format!("tap:{}", move_id(&t, &s, first).await);
    let rows_1 = |rows: Vec<(String, String, i64, String)>| rows.into_iter().filter(|r| r.1 == m1).collect::<Vec<_>>();
    let before = rows_1(period_rows(&t, &p, &key).await);
    assert!(!before.is_empty(), "move 1 has its rows");
    let later = app_at(Some(t.db.clone()), second_at).await;
    ok(&later, &s, "/api/moves/record", tap(&key, &p, alloc - first)).await;
    let mut reads = Vec::new();
    for _ in 0..12 {
        let plan = summary(&later, &s).await;
        reads.push((goal(&plan, &em)["drawn_paise"].as_i64().unwrap(), kotak(&plan)["free"]["paise"].as_i64().unwrap()));
    }
    assert!(reads.iter().all(|r| r.0 == drawn), "1/{last} at {second_at}: the draw is fixed at the withdrawal: {reads:?}");
    assert!(reads.iter().all(|r| *r == reads[0]), "1/{last} at {second_at}: {reads:?}");
    assert_eq!(rows_1(period_rows(&t, &p, &key).await), before, "1/{last} at {second_at}: the second move never re-shares the first");
    let next = app_at(Some(t.db.clone()), datetime!(2026-12-12 04:30:00 UTC)).await;
    let plan = summary(&next, &s).await;
    assert_eq!((goal(&plan, &em)["drawn_paise"].as_i64().unwrap(), kotak(&plan)["free"]["paise"].as_i64().unwrap()), reads[0], "1/{last} at {second_at}: the next day");
}

/// Two moves: one row per goal and move; undoing the second takes only its rows.
#[tokio::test]
async fn one_row_per_move() {
    let (t, s, p, key, alloc) = early().await;
    // ₹5,000 first: half of Emergency's share; the rest of the move fills the rest.
    let first = 500_000;
    ok(&t, &s, "/api/moves/record", tap(&key, &p, first)).await;
    let later = app_at(Some(t.db.clone()), NOW).await;
    ok(&later, &s, "/api/moves/record", tap(&key, &p, alloc - first)).await;
    summary(&later, &s).await;
    let (m1, m2) = (format!("tap:{}", move_id(&t, &s, first).await), format!("tap:{}", move_id(&t, &s, alloc - first).await));
    let rows = period_rows(&t, &p, &key).await;
    assert!(rows.iter().all(|r| r.1 == m1 || r.1 == m2), "every row names its move: {rows:?}");
    assert!(rows.iter().any(|r| r.1 == m1) && rows.iter().any(|r| r.1 == m2), "{rows:?}");
    let mut pairs: Vec<(&str, &str)> = rows.iter().map(|r| (r.0.as_str(), r.1.as_str())).collect();
    pairs.sort();
    let n = pairs.len();
    pairs.dedup();
    assert_eq!(pairs.len(), n, "one row per goal and move");
    let total: i64 = rows.iter().map(|r| r.2).sum();
    let firsts: Vec<_> = rows.iter().filter(|r| r.1 == m1).cloned().collect();
    ok(&later, &s, "/api/moves/undo", json!({"move_id": m2.trim_start_matches("tap:")})).await;
    summary(&later, &s).await;
    let left = period_rows(&t, &p, &key).await;
    assert_eq!(left, firsts, "only the second move's rows went");
    assert!(left.iter().map(|r| r.2).sum::<i64>() < total);
}

/// A move's rows keep its local day after a settle on a later day (the re-dating the Stage 3 final
/// review saw).
#[tokio::test]
async fn a_period_row_keeps_its_day() {
    let (t, s, p, key, alloc) = early().await;
    ok(&t, &s, "/api/moves/record", tap(&key, &p, 500_000)).await;
    let rows = period_rows(&t, &p, &key).await;
    assert!(!rows.is_empty() && rows.iter().all(|r| r.3 == "2026-12-10"), "{rows:?}");
    let next = app_at(Some(t.db.clone()), datetime!(2026-12-11 04:30:00 UTC)).await;
    ok(&next, &s, "/api/moves/record", tap(&key, &p, alloc - 500_000)).await;
    summary(&next, &s).await;
    let m1 = format!("tap:{}", move_id(&t, &s, 500_000).await);
    assert!(period_rows(&t, &p, &key).await.iter().any(|r| r.1 != m1), "move 2 has rows");
    let after = period_rows(&t, &p, &key).await;
    assert_eq!(after.iter().filter(|r| r.1 == m1).cloned().collect::<Vec<_>>(), rows, "move 1's rows and day stand");
    assert!(after.iter().filter(|r| r.1 != m1).all(|r| r.3 == "2026-12-11"), "move 2's rows are of its day: {after:?}");
}

/// S2-R50 by instant: a move at 12:00, after a 10:00 withdrawal was answered, is not in the balance
/// just before it: the draw is what it was with no move.
#[tokio::test]
async fn same_day_move_after_a_withdrawal_counts_after() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let drawn = invested_at_ten(&t, &s, &p).await;
    let later = app_at(Some(t.db.clone()), LATER).await;
    move_month(&later, &s, &p).await;
    for _ in 0..3 {
        assert_eq!(goal(&summary(&later, &s).await, &format!("{p}em"))["drawn_paise"].as_i64(), Some(drawn));
    }
}

/// A whole-period row from the importer (`move_ref = ''`) counts in `saved` and is dated over the
/// period's moves; the next settle replaces it with per-move rows of the same total.
#[tokio::test]
async fn imported_period_rows_still_count() {
    let (t, s, p, key, alloc) = early().await;
    ok(&t, &s, "/api/moves/record", tap(&key, &p, alloc)).await;
    let rows = period_rows(&t, &p, &key).await;
    let total: i64 = rows.iter().map(|r| r.2).sum();
    assert!(total > 0);
    // As the importer brings them: one row per goal for the period, no move named.
    exec(&t, &s, &p, &format!("UPDATE goal_contributions SET move_ref = '' WHERE goal_id LIKE '{{p}}%' AND period_key = '{key}'")).await;
    let saved_em = goal(&summary_look(&t, &s).await, &format!("{p}em"))["saved_paise"].as_i64();
    let mut c = t.db.acquire().await.unwrap();
    let input = load_input(&mut c, &s.user_id, time::macros::date!(2026 - 12 - 10), 330).await.unwrap_or_else(|e| panic!("{}", e.1));
    drop(c);
    let em = input.goals.iter().find(|g| g.id == format!("{p}em")).unwrap();
    assert_eq!(Some(em.saved), saved_em);
    let em_row = rows.iter().find(|r| r.0 == format!("{p}em")).map_or(0, |r| r.2);
    let dated: i64 = input.dated.contributions.iter().filter(|c| c.goal_id == em.id && c.at.as_deref() == Some(input.allocation.moves[0].at.as_str())).map(|c| c.amount).sum();
    assert_eq!(dated, em_row, "the '' row is dated at its move");
    summary(&t, &s).await;
    let after = period_rows(&t, &p, &key).await;
    assert!(after.iter().all(|r| r.1.starts_with("tap:")), "{after:?}");
    assert_eq!(after.iter().map(|r| r.2).sum::<i64>(), total, "the same total");
}

/// The plan as loaded with nothing settled (`Mode::Look` does not write): the input's own figures.
async fn summary_look(t: &TestApp, s: &Session) -> Value {
    let mut c = t.db.acquire().await.unwrap();
    let input = load_input(&mut c, &s.user_id, time::macros::date!(2026 - 12 - 10), 330).await.unwrap_or_else(|e| panic!("{}", e.1));
    serde_json::to_value(joy_next::rules::money::plan(&input)).unwrap()
}

/// Move 1's rows: (goal, amount).
async fn rows_of_move(t: &TestApp, p: &str, key: &str, move_ref: &str) -> Vec<(String, i64)> {
    period_rows(t, p, key).await.into_iter().filter(|r| r.1 == move_ref).map(|r| (r.0, r.2)).collect()
}

/// The month's move at 08:00, then at 10:00 a Kotak withdrawal of ₹40,000 answered "invested", so
/// the move is the record (F-C2(b)). Returns (app, person, prefix, period key, allocation, move id).
async fn moved_then_answered(amount: Option<i64>) -> (TestApp, Session, String, String, i64, String) {
    let (t, s, p, key, alloc) = early().await;
    let amount = amount.unwrap_or(alloc);
    let r = ok(&t, &s, "/api/moves/record", tap(&key, &p, amount)).await;
    let id = r["move_id"].as_str().unwrap().to_string();
    let at10 = app_at(Some(t.db.clone()), NOW).await;
    ok(&at10, &s, "/api/ingest/parse", json!({"text": "Rs.40000 debited from A/c X2222 on 10Dec26 trf to ZERODHA Refno 430599997800."})).await;
    let txn = debit_id(&t, &s).await;
    ok(&at10, &s, "/api/money/questions/answer", json!({"txn_id": txn, "parts": [{"kind": "invested", "amount_paise": 4_000_000}]})).await;
    (t, s, p, key, alloc, id)
}

/// S4-R2, the review's probe: a frozen move shrunk by "I moved less" (the bank showed ₹3,600 of
/// it) never keeps goal rows for money that never moved: its rows are refilled from what it is now,
/// and stay so on every read.
#[tokio::test]
async fn a_frozen_move_shrunk_by_moved_less_is_refilled() {
    let (t, s, p, key, _alloc, id) = moved_then_answered(None).await;
    let m1 = format!("tap:{id}");
    assert!(rows_of_move(&t, &p, &key, &m1).await.iter().map(|r| r.1).sum::<i64>() > 360_000, "the whole move was shared");
    let later = app_at(Some(t.db.clone()), LATER).await;
    ok(&later, &s, "/api/ingest/parse", json!({"text": "Rs.3600 debited from A/c X1111 on 10Dec26 trf to SELF Refno 430599997801."})).await;
    ok(&later, &s, "/api/ingest/parse", json!({"text": "Dear User, your A/c X2222-credited by Rs.3600 on 10Dec26 transfer from ASHA Ref No 430599997802 -BANK"})).await;
    ok(&later, &s, "/api/moves/less", json!({"move_id": id})).await;
    assert_eq!(t.scalar(&format!("SELECT amount_paise FROM moves WHERE move_id = '{id}'")).await, 360_000);
    let mut reads = Vec::new();
    for _ in 0..12 {
        let plan = summary(&later, &s).await;
        reads.push((rows_of_move(&t, &p, &key, &m1).await, goal(&plan, &format!("{p}em"))["drawn_paise"].as_i64().unwrap()));
    }
    let total: i64 = reads[0].0.iter().map(|r| r.1).sum();
    assert!(total <= 360_000, "rows hold only what moved: {:?}", reads[0]);
    assert!(reads.iter().all(|r| *r == reads[0]), "{reads:?}");
}

/// S4-R2: undoing a frozen move takes its rows with it.
#[tokio::test]
async fn a_frozen_move_undone_takes_its_rows() {
    let (t, s, p, key, _alloc, id) = moved_then_answered(None).await;
    let later = app_at(Some(t.db.clone()), LATER).await;
    ok(&later, &s, "/api/moves/undo", json!({"move_id": id})).await;
    summary(&later, &s).await;
    assert!(rows_of_move(&t, &p, &key, &format!("tap:{id}")).await.is_empty());
    assert!(period_rows(&t, &p, &key).await.is_empty(), "nothing moved, no goal money this period");
}

/// S4-R2: a move made from a Kotak credit, frozen by an answer after it, then relinked to a
/// smaller credit (the same credit claimed only in part, or another, smaller one): its rows are
/// refilled from what it is now.
#[tokio::test]
async fn a_frozen_bank_move_relinked_smaller_is_refilled() {
    for other_credit in [false, true] {
        let (t, s, p, key, alloc) = early().await;
        exec(&t, &s, &p, &format!("INSERT INTO transactions (txn_id, user_id, occurred_on, occurred_time, direction, amount_paise, merchant, category, account_id, source, dedupe_key, created_at)
            VALUES ('{{p}}c1', '{{u}}', '2026-12-10', '08:00', 'credit', {alloc}, 'SELF', 'transfer', '{{p}}kotak', 'sms', '{{p}}c1', '2026-12-10T02:30:00Z'),
                   ('{{p}}c2', '{{u}}', '2026-12-10', '08:05', 'credit', 360000, 'SELF', 'transfer', '{{p}}kotak', 'sms', '{{p}}c2', '2026-12-10T02:35:00Z')")).await;
        exec(&t, &s, &p, &format!("INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, to_account_id, created_at, source, to_txn_id)
            VALUES ('{{p}}bm', '{{u}}', 'allocation', '{key}', {alloc}, 'moved', '{{p}}kotak', '2026-12-10T02:31:00Z', 'bank', '{{p}}c1')")).await;
        summary(&t, &s).await;
        let at10 = app_at(Some(t.db.clone()), NOW).await;
        ok(&at10, &s, "/api/ingest/parse", json!({"text": "Rs.40000 debited from A/c X2222 on 10Dec26 trf to ZERODHA Refno 430599997900."})).await;
        let txn = debit_id(&t, &s).await;
        ok(&at10, &s, "/api/money/questions/answer", json!({"txn_id": txn, "parts": [{"kind": "invested", "amount_paise": 4_000_000}]})).await;
        let c1 = format!("txn:{p}c1");
        assert!(rows_of_move(&t, &p, &key, &c1).await.iter().map(|r| r.1).sum::<i64>() > 360_000);
        // The relink recreates the bank move, smaller.
        let to = if other_credit { "c2" } else { "c1" };
        exec(&t, &s, &p, "DELETE FROM moves WHERE move_id = '{p}bm'").await;
        exec(&t, &s, &p, &format!("INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, to_account_id, created_at, source, to_txn_id)
            VALUES ('{{p}}bm2', '{{u}}', 'allocation', '{key}', 360000, 'moved', '{{p}}kotak', '2026-12-10T06:30:00Z', 'bank', '{{p}}{to}')")).await;
        let later = app_at(Some(t.db.clone()), LATER).await;
        summary(&later, &s).await;
        let rows = period_rows(&t, &p, &key).await;
        let total: i64 = rows.iter().map(|r| r.2).sum();
        assert!(total <= 360_000, "other credit {other_credit}: {rows:?}");
        assert!(rows.iter().all(|r| r.1 == format!("txn:{p}{to}")), "{rows:?}");
    }
}
