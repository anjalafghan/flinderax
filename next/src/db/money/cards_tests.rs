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

