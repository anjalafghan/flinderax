//! Tests for `db::money::wants`: which take backs the plan reads.

use super::*;
use crate::rules::money::input::TakeBackReason;
use time::macros::date;

async fn db() -> sqlx::SqlitePool {
    let db = crate::test_support::db().await;
    for q in [
        "INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user'), ('v', 'v', 'x', 'user')",
        "INSERT INTO goals (goal_id, user_id, name, target_paise, bucket, created_at) VALUES
            ('shoes', 'u', 'Shoes', 400000, 'wants', '2026-11-01T10:00:00Z'), ('theirs', 'v', 'Theirs', 400000, 'wants', '2026-11-01T10:00:00Z')",
        // Moves that brought money back: one before the period, one on its first local day (00:30
        // IST is still 30 Nov in UTC), one later in it.
        "INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, created_at, source) VALUES
            ('m-old', 'u', 'take_back', 'old', 100000, 'moved', '2026-11-20T05:00:00Z', 'tap'),
            ('m-first', 'u', 'take_back', 'first', 100000, 'moved', '2026-11-30T19:00:00Z', 'tap'),
            ('m-later', 'u', 'take_back', 'later', 100000, 'moved', '2026-12-05T05:00:00Z', 'tap')",
        "INSERT INTO take_backs (take_back_id, user_id, goal_id, reason, amount_paise, to_spending, on_day, move_id, created_at) VALUES
            ('open', 'u', 'shoes', 'take_back', 200000, 1, '2026-11-15', NULL, '2026-11-15T05:00:00Z'),
            ('moved-before', 'u', 'shoes', 'take_back', 100000, 1, '2026-11-19', 'm-old', '2026-11-19T05:00:00Z'),
            ('left-in-savings', 'u', 'shoes', 'pause', 150000, 0, '2026-12-02', NULL, '2026-12-02T05:00:00Z'),
            ('moved-first-day', 'u', 'shoes', 'take_back', 100000, 1, '2026-11-30', 'm-first', '2026-11-30T05:00:00Z'),
            ('treat', 'u', NULL, 'treat', 50000, 1, '2026-12-04', NULL, '2026-12-04T05:00:00Z'),
            ('moved-later', 'u', 'shoes', 'bought', 100000, 1, '2026-12-03', 'm-later', '2026-12-03T05:00:00Z'),
            ('not-mine', 'v', 'theirs', 'take_back', 100000, 1, '2026-12-03', NULL, '2026-12-03T05:00:00Z')",
    ] {
        sqlx::query(q).execute(&db).await.unwrap();
    }
    db
}

#[tokio::test]
async fn loads_every_take_back_going_back_to_spending() {
    let db = db().await;
    let mut c = db.acquire().await.unwrap();
    let got = load_take_backs(&mut c, "u", 330).await.unwrap();
    let tb = |id: &str, goal: Option<&str>, reason, amount, on, moved_on| TakeBackIn {
        id: id.into(),
        goal_id: goal.map(str::to_string),
        reason,
        amount,
        on,
        to_spending: true,
        moved_on,
    };
    assert_eq!(
        got,
        vec![
            // Not moved yet, back to spending: whenever it was taken back.
            tb("open", Some("shoes"), TakeBackReason::TakeBack, 200_000, date!(2026 - 11 - 15), None),
            // Moved before the period: the plan counts it nowhere today, but a withdrawal answered
            // before its move sees it still waiting (F-C2).
            tb("moved-before", Some("shoes"), TakeBackReason::TakeBack, 100_000, date!(2026 - 11 - 19), Some(date!(2026 - 11 - 20))),
            // Moved on the period's first local day.
            tb("moved-first-day", Some("shoes"), TakeBackReason::TakeBack, 100_000, date!(2026 - 11 - 30), Some(date!(2026 - 12 - 01))),
            tb("moved-later", Some("shoes"), TakeBackReason::Bought, 100_000, date!(2026 - 12 - 03), Some(date!(2026 - 12 - 05))),
            tb("treat", None, TakeBackReason::Treat, 50_000, date!(2026 - 12 - 04), None),
        ],
        "left in savings and someone else's are not read"
    );
    // Undoing the move makes it open again.
    sqlx::query("DELETE FROM moves WHERE move_id = 'm-later'").execute(&mut *c).await.unwrap();
    let got = load_take_backs(&mut c, "u", 330).await.unwrap();
    assert_eq!(got.iter().find(|t| t.id == "moved-later").map(|t| t.moved_on), Some(None));
    // A move that is no longer "moved" brought nothing back.
    sqlx::query("UPDATE moves SET mode = 'skipped' WHERE move_id = 'm-first'").execute(&mut *c).await.unwrap();
    let got = load_take_backs(&mut c, "u", 330).await.unwrap();
    assert_eq!(got.iter().find(|t| t.id == "moved-first-day").map(|t| t.moved_on), Some(None));
}
