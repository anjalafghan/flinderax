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
    for e in &emis {
        let (m, r, _) = emi_effective(e.monthly, e.remaining, e.months_left, e.as_of_month, month_index(today));
        assert_eq!(emi_sums(&emis, &e.card_id, today), (m, r), "{}", e.card_id);
    }
    // A January preview must use December principal with December outstanding.
    sqlx::query("UPDATE cards SET statement_day=22,due_day=13 WHERE card_id='visa'").execute(&mut *c).await.unwrap();
    sqlx::query("INSERT INTO card_snapshots(snapshot_id,card_id,total_due_paise,outstanding_paise,created_at) VALUES ('dec','visa',0,1200000,'2026-12-20T10:00:00Z')")
        .execute(&mut *c).await.unwrap();
    let bills = load_breakdowns(&mut c, "u", Some("visa"), date!(2027 - 01 - 02), 330).await.unwrap();
    assert!(bills[0].evidence.projected_due);
    assert_eq!(bills[0].due_now_paise, 1_200_000 - 733_333 + 400_000);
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

/// Migration 0032 copies every card EMI into the one list of payments (S6-R1): the AC EMI of
/// ₹3,815 with 3 instalments left as of November 2026 runs to January 2027, on the savings side,
/// paid by its card on the card's due day from the card's pay-from account.
#[tokio::test]
async fn migration_copies_card_emis() {
    let dir = std::env::temp_dir().join(format!("joy-emis-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let options = sqlx::sqlite::SqliteConnectOptions::new().filename(dir.join("t.db")).create_if_missing(true);
    let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect_with(options).await.unwrap();
    sqlx::migrate!().run_to(20270101000031, &pool).await.unwrap();
    for q in [
        "INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')",
        "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise) VALUES ('kotak', 'u', 'Kotak', 'bank', 0)",
        "INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color, due_day, pay_from_account_id) VALUES
            ('main', 'u', 'Main Card', 'ACME', 1, 2, 13, 'kotak'), ('plain', 'u', 'Plain', 'ACME', 1, 2, NULL, NULL)",
        "INSERT INTO card_emis (emi_id, card_id, label, monthly_paise, remaining_principal_paise, months_left, as_of_month, created_at) VALUES
            ('ac', 'main', 'AC EMI', 381500, 747582, 3, '2026-11', '2026-11-23T10:00:00Z'),
            ('old', 'plain', 'Phone', 100000, 1100000, 12, NULL, '2026-10-12T10:00:00Z')",
    ] {
        sqlx::query(q).execute(&pool).await.unwrap();
    }
    sqlx::migrate!().run(&pool).await.unwrap();
    type Row = (String, String, i64, i64, Option<String>, String, String, Option<String>, Option<String>, Option<String>, Option<String>);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT commitment_id, label, amount_paise, day_of_month, account_id, category, bucket, start_month, end_month, card_id, paused_until
           FROM commitments WHERE user_id = 'u' AND frequency = 'monthly' AND active = 1 ORDER BY commitment_id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let ac = |id: &str, label: &str, amount, day, acct: Option<&str>, start: &str, end: &str, card: &str| -> Row {
        (id.into(), label.into(), amount, day, acct.map(Into::into), "emi".into(), "savings".into(), Some(start.into()), Some(end.into()), Some(card.into()), None)
    };
    assert_eq!(
        rows,
        vec![
            ac("ac", "AC EMI", 381_500, 13, Some("kotak"), "2026-11", "2027-01", "main"),
            // No as-of month: the month it was added. No due day: the 1st. No pay-from: none.
            ac("old", "Phone", 100_000, 1, None, "2026-10", "2027-09", "plain"),
        ]
    );
    // The card's own table is kept until a later cleanup.
    let kept: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM card_emis").fetch_one(&pool).await.unwrap();
    assert_eq!(kept, 2);
    pool.close().await;
    std::fs::remove_dir_all(dir).unwrap();
}

/// The plan reads who pays a payment and its pause from the one list.
#[tokio::test]
async fn commitments_load_their_card_and_pause() {
    let db = crate::test_support::db().await;
    for q in [
        "INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')",
        "INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color) VALUES ('main', 'u', 'Main Card', 'ACME', 1, 2)",
        "INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, bucket, created_at, card_id, paused_until) VALUES
            ('ac', 'u', 'AC EMI', 381500, 13, 'savings', '2026-11-23T10:00:00Z', 'main', NULL),
            ('house', 'u', 'House', 400000, 1, 'needs', '2026-11-23T10:00:00Z', NULL, '2027-01')",
    ] {
        sqlx::query(q).execute(&db).await.unwrap();
    }
    let mut c = db.acquire().await.unwrap();
    let got = crate::db::money::commitments::load_commitments(&mut c, "u").await.unwrap();
    assert_eq!((got[0].card_id.as_deref(), got[0].paused_until, got[0].is_card_emi()), (Some("main"), None, true));
    assert_eq!((got[1].card_id.as_deref(), got[1].paused_until), (None, Some(month_index(date!(2027 - 01 - 01)))));
}

/// The importer converts an old database's card EMIs with the migration's own statement.
#[test]
fn the_importer_and_the_migration_convert_emis_the_same_way() {
    let migration = include_str!("../../../migrations/20270101000032_payments_model.sql");
    assert!(migration.contains(crate::db::money::commitments::CARD_EMIS_TO_COMMITMENTS.trim()));
}

/// S6-R1: the plan reads card EMIs from the payments list only. An EMI typed on the card form
/// before the move (still in `card_emis`) is no longer held back from personal money: it comes out
/// of savings first.
#[tokio::test]
async fn the_plan_reads_card_emis_from_the_payments_list_only() {
    let db = crate::test_support::db().await;
    for q in [
        "INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')",
        "INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color) VALUES ('main', 'u', 'Main Card', 'ACME', 1, 2)",
        "INSERT INTO card_emis (emi_id, card_id, label, monthly_paise, remaining_principal_paise, months_left, as_of_month, created_at) VALUES
            ('ac', 'main', 'AC EMI', 381500, 747582, 2, '2026-12', '2026-12-01T10:00:00Z')",
        "INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, bucket, created_at, card_id, start_month, end_month) VALUES
            ('ac', 'u', 'AC EMI', 381500, 13, 'savings', '2026-12-01T10:00:00Z', 'main', '2026-12', '2027-01')",
    ] {
        sqlx::query(q).execute(&db).await.unwrap();
    }
    let mut c = db.acquire().await.unwrap();
    let input = crate::db::money::load_input(&mut c, "u", date!(2026 - 12 - 16), IST).await.map_err(|e| e.1).unwrap();
    assert!(input.emis.is_empty(), "no hold from personal money");
    assert!(input.commitments.iter().any(|x| x.id == "ac" && x.is_card_emi()));
}

/// The loader gives each card its last statement and the card EMIs held for it (S6-R1).
#[tokio::test]
async fn cards_load_their_statement_and_held_emis() {
    let db = crate::test_support::db().await;
    for q in [
        "INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')",
        "INSERT INTO accounts (account_id, user_id, name, kind, role) VALUES ('kotak', 'u', 'Kotak', 'bank', 'reserve')",
        "INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color, statement_day, due_day, pay_from_account_id) VALUES
            ('main', 'u', 'Main Card', 'ACME', 1, 2, 23, 13, 'kotak')",
        "INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, bucket, created_at, card_id, account_id, start_month, end_month) VALUES
            ('ac', 'u', 'AC EMI', 381500, 13, 'savings', '2026-11-23T10:00:00Z', 'main', 'kotak', '2026-11', '2027-01')",
    ] {
        sqlx::query(q).execute(&db).await.unwrap();
    }
    let mut c = db.acquire().await.unwrap();
    let input = crate::db::money::load_input(&mut c, "u", date!(2026 - 12 - 16), IST).await.map_err(|e| e.1).unwrap();
    let card = &input.cards[0];
    assert_eq!(card.statement_date, Some(date!(2026 - 11 - 23)));
    assert_eq!((card.emi_held_due, card.held_next), (0, 381_500), "no bill due: this month's instalment, held for the next bill");
}

/// The loader reads the cards' own spends this pay period, so a want a card pays is paid down by
/// them (S6-R1, fix round 1): Claude on Main Card, one ₹2,444 spend of its category this period
/// and one before it.
#[tokio::test]
async fn card_spends_pay_down_a_want_the_card_pays() {
    let db = crate::test_support::db().await;
    for q in [
        "INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')",
        "INSERT INTO accounts (account_id, user_id, name, kind, role) VALUES ('kotak', 'u', 'Kotak', 'bank', 'reserve')",
        "INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color, statement_day, due_day, pay_from_account_id) VALUES
            ('main', 'u', 'Main Card', 'ACME', 1, 2, 23, 13, 'kotak')",
        "INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, bucket, category, created_at, card_id, account_id) VALUES
            ('claude', 'u', 'Claude', 244400, 5, 'wants', 'subscriptions', '2026-11-01T10:00:00Z', 'main', 'kotak')",
        // Paid on the 1st: the pay period runs from 1 Dec.
        "INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, created_at) VALUES ('pay', 'u', 'Pay', 10000000, 1, '2026-11-01T10:00:00Z')",
        "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, category, card_id, source, dedupe_key) VALUES
            ('t1', 'u', '2026-12-05', 'debit', 244400, 'subscriptions', 'main', 'sms', 'k1'),
            ('t0', 'u', '2026-11-05', 'debit', 244400, 'subscriptions', 'main', 'sms', 'k0')",
        // Snapshots on 30 Nov (the baseline) and 10 Dec, after the spend: they count it.
        "INSERT INTO card_snapshots (snapshot_id, card_id, total_due_paise, outstanding_paise, is_starting, created_at) VALUES
            ('s1', 'main', 0, 0, 0, '2026-11-30T06:00:00Z'), ('s2', 'main', 0, 244400, 0, '2026-12-10T06:00:00Z')",
    ] {
        sqlx::query(q).execute(&db).await.unwrap();
    }
    let mut c = db.acquire().await.unwrap();
    let input = crate::db::money::load_input(&mut c, "u", date!(2026 - 12 - 16), IST).await.map_err(|e| e.1).unwrap();
    let card = &input.cards[0];
    assert_eq!((card.planned_paid, card.paid_payments.clone()), (244_400, vec!["claude".to_string()]));
}

/// A card whose only row this pay period is a refund: its readings still say what was spent.
#[tokio::test]
async fn a_refund_alone_does_not_hide_what_the_readings_show() {
    let db = crate::test_support::db().await;
    for q in [
        "INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')",
        "INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color) VALUES ('main', 'u', 'Main Card', 'ACME', 1, 2)",
        "INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, created_at) VALUES ('pay', 'u', 'Pay', 10000000, 1, '2026-11-01T10:00:00Z')",
        "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, category, card_id, source, dedupe_key) VALUES
            ('back', 'u', '2026-12-05', 'credit', 100000, 'refund', 'main', 'sms', 'k1')",
        "INSERT INTO card_snapshots (snapshot_id, card_id, total_due_paise, outstanding_paise, is_starting, created_at) VALUES
            ('s1', 'main', 0, 0, 0, '2026-11-30T06:00:00Z'), ('s2', 'main', 0, 500000, 0, '2026-12-10T06:00:00Z')",
    ] {
        sqlx::query(q).execute(&db).await.unwrap();
    }
    let mut c = db.acquire().await.unwrap();
    let input = crate::db::money::load_input(&mut c, "u", date!(2026 - 12 - 16), IST).await.map_err(|e| e.1).unwrap();
    assert_eq!(input.cards[0].spent_this_period, Some(500_000));
}

#[tokio::test]
async fn only_new_activity_changes_the_estimate_and_a_late_alert_does_not_repeat_it() {
    let mut c = card_with(&[("2026-10-05T04:30:00Z", 10_000)], "2026-10-01T00:00:00Z").await;
    // Reading at 10:00 IST. An older alert pasted later, a new purchase and a partial refund.
    for (id, clock, direction, category, amount) in [
        ("paid", "10:01", "credit", "transfer", 5_000),
        ("late", "09:30", "debit", "food", 200_000),
        ("buy", "10:02", "debit", "food", 45_000),
        ("back", "10:05", "credit", "refund", 10_000),
        ("loan", "10:06", "debit", "emi_purchase", 100_000),
    ] {
        sqlx::query("INSERT INTO transactions
            (txn_id,user_id,card_id,occurred_on,occurred_time,direction,category,amount_paise,source,dedupe_key,created_at)
            VALUES (?1,'u','visa','2026-10-05',?2,?3,?4,?5,'paste',?1,'2026-10-05T06:30:00Z')")
            .bind(id).bind(clock).bind(direction).bind(category).bind(amount).execute(&mut *c).await.unwrap();
    }
    let day = date!(2026-10-05);
    let before = load_breakdowns_at(&mut c, "u", day, "2026-10-05T05:30:00Z", IST).await.unwrap();
    assert_eq!(before[0].next_bill_est_paise, 0);
    let now = load_breakdowns(&mut c, "u", None, day, IST).await.unwrap();
    assert_eq!((now[0].due_now_paise, now[0].next_bill_est_paise), (5_000, 35_000));
    assert_eq!(now[0].evidence.recent_paise, Some(30_000));
    assert_eq!(now[0].evidence.outstanding_paise, Some(10_000));
}
