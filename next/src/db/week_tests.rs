//! The week's loader against a real database.

use time::macros::date;
use time::Duration;

use crate::db::money::load_input;
use crate::rules::money::plan;
use crate::rules::week::{cards::card_spent, week_spent};

/// S4-R10: over a whole pay period (25 Nov to 24 Dec, pay on the 25th) the weeks' card spend adds
/// up to the month's card spend, read from the same snapshots: a card with a cycle, a purchase, a
/// credit (cashback) and a statement, and a card with no cycle added mid-period.
#[tokio::test]
async fn a_full_periods_weeks_add_up_to_the_months_card_spend() {
    let db = crate::test_support::db().await;
    for sql in [
        "INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')",
        "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, balance_as_of, balance_source)
         VALUES ('h', 'u', 'HDFC', 'bank', 5000000, 5000000, 'spending', '2026-11-01T00:00:00Z', 'typed')",
        "INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at)
         VALUES ('pay', 'u', 'Salary', 10000000, 25, 'h', '2026-01-01T00:00:00Z')",
        "INSERT INTO user_settings (user_id, auto_post) VALUES ('u', 0)",
        "INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color, created_at, statement_day, due_day)
         VALUES ('a', 'u', 'Card A', 'HDFC', 0, 0, '2026-06-01T00:00:00Z', 10, 28),
                ('b', 'u', 'Card B', 'HDFC', 0, 0, '2026-11-01T00:00:00Z', NULL, NULL)",
        "INSERT INTO card_snapshots (snapshot_id, card_id, total_due_paise, outstanding_paise, unbilled_spent_paise, unbilled_credit_paise, created_at) VALUES
         ('a1', 'a', 0, 0, 1000000, 0, '2026-11-20T06:00:00Z'),
         ('a2', 'a', 0, 0, 3000000, 0, '2026-12-01T06:00:00Z'),
         ('a3', 'a', 0, 0, 3000000, 500000, '2026-12-05T06:00:00Z'),
         ('a4', 'a', 2500000, 0, 1500000, 0, '2026-12-12T06:00:00Z'),
         ('a5', 'a', 2500000, 0, 2500000, 0, '2026-12-20T06:00:00Z'),
         ('b1', 'b', 0, 0, 200000, 0, '2026-12-02T06:00:00Z'),
         ('b2', 'b', 0, 0, 700000, 0, '2026-12-09T06:00:00Z')",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(sql)).execute(&db).await.unwrap();
    }
    let (start, last) = (date!(2026 - 11 - 25), date!(2026 - 12 - 24));
    let mut conn = db.acquire().await.unwrap();
    let input = load_input(&mut conn, "u", last, 330).await.map_err(|e| e.1).unwrap();
    let month: i64 = input.cards.iter().filter_map(|c| c.spent_this_period).sum();
    assert_eq!(month, 4_000_000 + 700_000);
    assert_eq!(plan(&input).spending.spent_paise, month, "no bank spending: the month's spend is the cards'");
    let days = &input.week.card_days;
    assert_eq!(card_spent(days, start, last), month);
    let mut monday = date!(2026 - 11 - 23);
    let mut weeks = 0;
    while monday <= last {
        weeks += week_spent(&[], days, &[], monday.max(start), (monday + Duration::days(6)).min(last));
        monday += Duration::days(7);
    }
    assert_eq!(weeks, month, "Σ weeks' card spend = the month's card spend");
}
