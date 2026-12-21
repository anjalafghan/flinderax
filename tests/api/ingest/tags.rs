//! Simpler tags (S7-T4): the merged keys (transport, fuel, subscriptions, education) are refused
//! everywhere a category is typed, with 422 naming the category, like any unknown one.

use axum::http::StatusCode;
use serde_json::json;

use super::{account, person, post_as};

#[tokio::test]
async fn the_merged_keys_are_refused_everywhere() {
    let t = super::app().await;
    let s = person(&t).await;
    let acct = account(&t, &s, 100_000, None).await;
    t.exec(&format!(
        "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, account_id, source, dedupe_key)
         VALUES ('tg1', '{}', '2026-12-01', 'debit', 4000, 'UBER', 'travel', '{acct}', 'sms', 'tg1')",
        s.user_id
    ))
    .await;
    for key in ["transport", "fuel", "subscriptions", "education"] {
        for (path, body) in [
            ("/api/ingest/transactions/update", json!({"txn_id": "tg1", "category": key})),
            ("/api/ingest/transactions/create", json!({"direction": "debit", "amount": "40", "category": key, "occurred_on": "2026-12-01"})),
            ("/api/ingest/payees/categorize", json!({"payee": "UBER", "category": key})),
            ("/api/account/update", json!({"account_id": acct, "default_category": key})),
            ("/api/plan/commitment/create", json!({"label": "X", "amount": "40", "day_of_month": 1, "category": key})),
        ] {
            let r = post_as(&t, &s, path, body).await;
            assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{path} {key}: {}", r.text);
        }
    }
    // The kept keys still go through.
    let r = post_as(&t, &s, "/api/ingest/transactions/update", json!({"txn_id": "tg1", "category": "office_travel"})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
}
