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
            ('e1', 'visa', 'Phone', 381500, 1100000, 3, '2026-11', '2026-11-03T10:00:00Z'),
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
            EmiIn { card_id: "amex".into(), monthly: 500_000, remaining: 2_900_000, months_left: 6, as_of_month: 2026 * 12 + 9, billed: 0 },
            EmiIn { card_id: "visa".into(), monthly: 381_500, remaining: 1_100_000, months_left: 3, as_of_month: 2026 * 12 + 10, billed: 0 },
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
    let (m, r, left) = emi_effective(381_500, 1_100_000, 3, 2026 * 12 + 10, month_index(today));
    assert_eq!(rows.iter().map(|x| (x.emi_id.as_str(), x.monthly_paise, x.remaining_principal_paise, x.months_left)).collect::<Vec<_>>(), [("e1", m, r, left)]);
    assert!(emi_rows(&mut c, "u", "theirs", today).await.unwrap().is_empty());
}

#[tokio::test]
async fn an_instalment_is_billed_once_the_loan_part_drops() {
    // S3-R21: the card's loan part (outstanding − total due − unbilled spent + unbilled credit)
    // dropping since the pay period began is the instalment billed; until then it is 0.
    let db = crate::test_support::db().await;
    for q in [
        "INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')",
        "INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color) VALUES ('visa', 'u', 'Visa', 'ACME', 1, 2), ('amex', 'u', 'Amex', 'ACME', 1, 2)",
        "INSERT INTO card_emis (emi_id, card_id, label, monthly_paise, remaining_principal_paise, months_left, as_of_month, created_at) VALUES
            ('e1', 'visa', 'Phone', 381500, 1144500, 3, '2026-11', '2026-11-03T10:00:00Z'),
            ('e2', 'amex', 'Laptop', 500000, 2900000, 6, '2026-11', '2026-11-03T10:00:00Z')",
        // Before the period (30 Nov) and after: Visa's loan part 11,44,500 → 7,63,000 (billed);
        // Amex's unchanged (not billed yet), its spending up.
        "INSERT INTO card_snapshots (snapshot_id, card_id, total_due_paise, outstanding_paise, unbilled_spent_paise, unbilled_credit_paise, created_at) VALUES
            ('s1', 'visa', 0, 1244500, 100000, 0, '2026-11-25T10:00:00Z'),
            ('s2', 'visa', 0, 1244500, 481500, 0, '2026-12-08T10:00:00Z'),
            ('s3', 'amex', 0, 3000000, 100000, 0, '2026-11-25T10:00:00Z'),
            ('s4', 'amex', 0, 3200000, 300000, 0, '2026-12-08T10:00:00Z')",
    ] {
        sqlx::query(q).execute(&db).await.unwrap();
    }
    let mut c = db.acquire().await.unwrap();
    let today = date!(2026 - 12 - 10);
    let mut emis = load_emis(&mut c, "u", today).await.unwrap();
    emi_billed(&mut c, "u", date!(2026 - 11 - 30), today, &mut emis).await.unwrap();
    let billed: Vec<(&str, i64)> = emis.iter().map(|e| (e.card_id.as_str(), e.billed)).collect();
    assert_eq!(billed, [("visa", 381_500), ("amex", 0)]);
}
