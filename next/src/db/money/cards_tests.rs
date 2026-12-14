//! Tests for `db::money::cards`: the EMIs the plan reads, through the one loader the card bills use.

use super::*;
use crate::rules::money::input::EmiIn;
use time::macros::date;

#[tokio::test]
async fn emis_load_with_their_month_and_age_like_the_bills() {
    let db = crate::test_support::db().await;
    for q in [
        "INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user'), ('v', 'v', 'x', 'user')",
        "INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color) VALUES
            ('visa', 'u', 'Visa', 'ACME', 1, 2), ('amex', 'u', 'Amex', 'ACME', 1, 2), ('theirs', 'v', 'Theirs', 'ACME', 1, 2)",
        // As of November; with no month, the month it was added (October); someone else's.
        "INSERT INTO card_emis (emi_id, card_id, label, monthly_paise, remaining_principal_paise, months_left, as_of_month, created_at) VALUES
            ('e1', 'visa', 'Phone', 400000, 1100000, 3, '2026-11', '2026-11-03T10:00:00Z'),
            ('e2', 'amex', 'Laptop', 500000, 2900000, 6, NULL, '2026-10-12T10:00:00Z'),
            ('e3', 'theirs', 'Other', 100000, 100000, 1, NULL, '2026-10-12T10:00:00Z')",
    ] {
        sqlx::query(q).execute(&db).await.unwrap();
    }
    let mut c = db.acquire().await.unwrap();
    let today = date!(2026 - 12 - 12);
    let emis = load_emis(&mut c, "u", today).await.unwrap();
    assert_eq!(
        emis,
        vec![
            EmiIn { card_id: "amex".into(), monthly: 500_000, remaining: 2_900_000, months_left: 6, as_of_month: 2026 * 12 + 9 },
            EmiIn { card_id: "visa".into(), monthly: 400_000, remaining: 1_100_000, months_left: 3, as_of_month: 2026 * 12 + 10 },
        ],
        "as stored, in the order they were added, each with the month it speaks for"
    );
    // The bills age the same rows: one query, one fallback.
    let sums = emi_sums(&mut c, "u", today).await.unwrap();
    for e in &emis {
        let (m, r, _) = emi_effective(e.monthly, e.remaining, e.months_left, e.as_of_month, month_index(today));
        assert_eq!(sums[&e.card_id], (m, r), "{}", e.card_id);
    }
    // The card form reads the same query (S3-R13): one card's, aged, never someone else's.
    let rows = emi_rows(&mut c, "u", "visa", today).await.unwrap();
    let (m, r, left) = emi_effective(400_000, 1_100_000, 3, 2026 * 12 + 10, month_index(today));
    assert_eq!(rows.iter().map(|x| (x.emi_id.as_str(), x.monthly_paise, x.remaining_principal_paise, x.months_left)).collect::<Vec<_>>(), [("e1", m, r, left)]);
    assert!(emi_rows(&mut c, "u", "theirs", today).await.unwrap().is_empty());
}


/// India: the household's offset.
const IST: i64 = 330;

/// A user `u` with one card (no cycle) added at `card_at`, and a snapshot of `(when, owed)` each;
/// the first one is the starting balance.
async fn card_with(snaps: &[(&str, i64)], card_at: &str) -> sqlx::pool::PoolConnection<sqlx::Sqlite> {
    let db = crate::test_support::db().await;
    sqlx::query("INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')").execute(&db).await.unwrap();
    sqlx::query("INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color, created_at) VALUES ('visa', 'u', 'Visa', 'ACME', 1, 2, ?)")
        .bind(card_at)
        .execute(&db)
        .await
        .unwrap();
    for (n, (at, owed)) in snaps.iter().enumerate() {
        sqlx::query("INSERT INTO card_snapshots (snapshot_id, card_id, total_due_paise, outstanding_paise, is_starting, created_at) VALUES (?, 'visa', ?, ?, ?, ?)")
            .bind(format!("s{n}"))
            .bind(owed)
            .bind(owed)
            .bind(n == 0)
            .bind(at)
            .execute(&db)
            .await
            .unwrap();
    }
    db.acquire().await.unwrap()
}

#[tokio::test]
async fn a_snapshot_after_midnight_india_counts_for_that_day() {
    // 2026-12-01T20:00:00Z is 2 Dec 01:30 in India.
    let mut c = card_with(&[("2026-11-20T06:00:00Z", 100_000), ("2026-12-01T20:00:00Z", 300_000), ("2026-12-04T06:00:00Z", 450_000)], "2026-11-01T20:00:00Z").await;
    let today = date!(2026 - 12 - 05);
    let snaps = card_snaps(&mut c, "u", today, IST).await.unwrap();
    let card = &snaps["visa"];
    assert_eq!(card.snaps.iter().map(|s| s.date).collect::<Vec<_>>(), [date!(2026 - 11 - 20), date!(2026 - 12 - 02), date!(2026 - 12 - 04)]);
    assert_eq!(card.created, Some(date!(2026 - 11 - 02)), "the card was added on 2 Nov, India time");
    // The period starting 2 Dec: it is that period's base, and spending counts from it.
    let spent = spent_this_period(&mut c, "u", date!(2026 - 12 - 02), today, IST).await.unwrap();
    assert_eq!(spent["visa"], (150_000, date!(2026 - 12 - 02)));
    // The period starting 1 Dec: it came after that day began, so the base is the one before.
    let spent = spent_this_period(&mut c, "u", date!(2026 - 12 - 01), today, IST).await.unwrap();
    assert_eq!(spent["visa"], (350_000, date!(2026 - 11 - 20)));
    // The card's last update reads the same local day.
    let b = load_breakdowns(&mut c, "u", None, today, IST).await.unwrap();
    assert_eq!(b[0].last_updated_date, Some(date!(2026 - 12 - 04)));
}

#[tokio::test]
async fn a_snapshot_before_midnight_india_stays_on_its_day() {
    // 2026-12-01T18:00:00Z is 1 Dec 23:30 in India.
    let mut c = card_with(&[("2026-11-20T06:00:00Z", 100_000), ("2026-12-01T18:00:00Z", 300_000), ("2026-12-04T06:00:00Z", 450_000)], "2026-11-01T06:00:00Z").await;
    let today = date!(2026 - 12 - 05);
    assert_eq!(card_snaps(&mut c, "u", today, IST).await.unwrap()["visa"].snaps[1].date, date!(2026 - 12 - 01));
    let spent = spent_this_period(&mut c, "u", date!(2026 - 12 - 01), today, IST).await.unwrap();
    assert_eq!(spent["visa"], (150_000, date!(2026 - 12 - 01)), "the base of the period starting 1 Dec");
    let spent = spent_this_period(&mut c, "u", date!(2026 - 12 - 02), today, IST).await.unwrap();
    assert_eq!(spent["visa"], (150_000, date!(2026 - 12 - 01)), "and still the latest on or before 2 Dec");
}

#[tokio::test]
async fn the_last_update_is_read_by_local_day() {
    let mut c = card_with(&[("2026-11-20T06:00:00Z", 100_000), ("2026-12-01T20:00:00Z", 300_000)], "2026-11-01T06:00:00Z").await;
    let b = load_breakdowns(&mut c, "u", None, date!(2026 - 12 - 05), IST).await.unwrap();
    assert_eq!(b[0].last_updated_date, Some(date!(2026 - 12 - 02)), "01:30 on 2 Dec in India");
    assert_eq!(b[0].last_updated.as_deref(), Some("2026-12-01T20:00:00Z"), "the instant as stored");
}
