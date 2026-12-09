//! One test per bug the June 2026 stress test found (`reports/arjun-june-2026/README.md`).

use axum::{extract::State, Extension, Json};
use time::macros::date;

use super::*;

const SALARY: i64 = 10_500_000;

async fn setup() -> sqlx::SqlitePool {
    let db = crate::test_support::db().await;
    for q in [
        "INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')",
        "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, balance_set_on, last_4_digits)
         VALUES ('hdfc', 'u', 'HDFC', 'bank', 4800000, '2026-05-31', '4821, 5310'),
                ('icici', 'u', 'ICICI', 'bank', 3200000, '2026-05-31', '7314'),
                ('cash', 'u', 'Cash', 'cash', 350000, '2026-05-31', NULL)",
        "INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color, last_4_digits, statement_day, due_day)
         VALUES ('millennia', 'u', 'Millennia', 'HDFC', 0, 0, '9031', 5, 20),
                ('axis', 'u', 'Flipkart', 'Axis', 0, 0, '1188', 12, 1)",
        "INSERT INTO card_running_state (card_id) VALUES ('millennia'), ('axis')",
    ] {
        sqlx::query(q).execute(&db).await.unwrap();
    }
    db
}

async fn sms(db: &sqlx::SqlitePool, text: &str, today: Date) -> IngestResult {
    ingest_text(db, "u", text, "sms", today).await.unwrap_or_else(|e| panic!("{}", e.1))
}

async fn balance(db: &sqlx::SqlitePool, account: &str) -> i64 {
    sqlx::query_scalar("SELECT balance_paise FROM accounts WHERE account_id = ?").bind(account).fetch_one(db).await.unwrap()
}

async fn category(db: &sqlx::SqlitePool, txn_id: &str) -> String {
    sqlx::query_scalar("SELECT category FROM transactions WHERE txn_id = ?").bind(txn_id).fetch_one(db).await.unwrap()
}

fn id(r: &IngestResult) -> String {
    r.transaction.as_ref().expect("a transaction").txn_id.clone()
}

fn user() -> Extension<(String, String)> {
    Extension(("u".to_string(), "user".to_string()))
}

#[tokio::test]
async fn a_late_salary_text_is_the_salary_already_posted() {
    let db = setup().await;
    sqlx::query("INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id) VALUES ('sal', 'u', 'Salary', ?, 1, 'hdfc')")
        .bind(SALARY)
        .execute(&db)
        .await
        .unwrap();
    crate::handlers::autopost::apply(&db, "u", date!(2026 - 06 - 01)).await.unwrap_or_else(|e| panic!("{}", e.1));
    assert_eq!(balance(&db, "hdfc").await, 4_800_000 + SALARY);

    // Three days late: the same money, not a second salary.
    sms(&db, "Rs 105000.00 credited to A/c XX4821 on 04-06-26 by NEFT SALARY ACME CORP", date!(2026 - 06 - 04)).await;
    assert_eq!(balance(&db, "hdfc").await, 4_800_000 + SALARY);
    // A second same-sized credit is other money.
    sms(&db, "Rs 105000.00 credited to A/c XX4821 on 05-06-26 by NEFT BONUS ACME CORP", date!(2026 - 06 - 05)).await;
    assert_eq!(balance(&db, "hdfc").await, 4_800_000 + 2 * SALARY);
}

#[tokio::test]
async fn a_debit_card_spend_comes_off_its_account() {
    let db = setup().await;
    let r = sms(&db, "Rs.500.00 spent on HDFC Bank Debit Card XX5310 at SWIGGY on 2026-06-05.", date!(2026 - 06 - 05)).await;
    assert_eq!(r.transaction.unwrap().account_id.as_deref(), Some("hdfc"));
    assert_eq!(balance(&db, "hdfc").await, 4_800_000 - 50_000);
}

#[tokio::test]
async fn a_card_bill_stays_due_after_its_statement_closes() {
    let db = setup().await;
    sqlx::query(
        "INSERT INTO card_snapshots (snapshot_id, card_id, total_due_paise, outstanding_paise, created_at)
         VALUES ('s1', 'millennia', 0, 2000000, '2026-06-29 10:00:00')",
    )
    .execute(&db)
    .await
    .unwrap();
    let before = crate::handlers::card_cycle::load_breakdowns(&db, "u", Some("millennia"), date!(2026 - 07 - 04)).await.unwrap_or_else(|e| panic!("{}", e.1)).remove(0);
    assert_eq!((before.due_now_paise, before.next_bill_est_paise), (0, 2_000_000));
    // Statement day (the 5th): the ₹20,000 is now the bill, due on the 20th.
    let after = crate::handlers::card_cycle::load_breakdowns(&db, "u", Some("millennia"), date!(2026 - 07 - 06)).await.unwrap_or_else(|e| panic!("{}", e.1)).remove(0);
    assert_eq!((after.due_now_paise, after.next_bill_est_paise, after.due_date), (2_000_000, 0, Some(date!(2026 - 07 - 20))));

    // A buy after the statement goes to the next bill and leaves this one due.
    sms(&db, "Rs.500.00 spent on HDFC Bank Credit Card XX9031 at SWIGGY on 2026-07-07", date!(2026 - 07 - 07)).await;
    let (due, owed): (i64, i64) = sqlx::query_as(
        "SELECT total_due_paise, outstanding_paise FROM card_snapshots WHERE card_id = 'millennia' ORDER BY created_at DESC, rowid DESC LIMIT 1",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!((due, owed), (2_000_000, 2_050_000));
}

#[tokio::test]
async fn a_business_paying_in_is_not_a_payback() {
    let db = setup().await;
    let spend = sms(&db, "Rs 2000.00 debited from A/c XX4821 on 10-06-26 to SHELL PETROL BANDRA UPI Ref 412345678901", date!(2026 - 06 - 10)).await;
    let r = sms(
        &db,
        "Rs 2000.00 credited to A/c XX4821 on 10-06-26 from PRIYA DESIGN STUDIO UPI Ref 412345678902",
        date!(2026 - 06 - 10),
    )
    .await;
    assert_ne!(category(&db, &id(&spend)).await, "lent");
    assert_ne!(category(&db, &id(&r)).await, "lent");
}

#[tokio::test]
async fn a_friends_share_of_a_bill_nets_against_it_and_is_not_income() {
    let db = setup().await;
    let spend = sms(&db, "Rs 3000.00 debited from A/c XX4821 on 12-06-26 to BIG BASKET UPI Ref 412345678911", date!(2026 - 06 - 12)).await;
    let share = sms(&db, "Rs 1500.00 credited to A/c XX4821 on 13-06-26 from KARAN MEHTA UPI Ref 412345678912", date!(2026 - 06 - 13)).await;
    assert_eq!(category(&db, &id(&share)).await, "refund", "{:?}", share.hint);
    assert_ne!(category(&db, &id(&spend)).await, "lent", "the spend itself stays");
    assert!(share.hint.as_deref().is_some_and(|h| h.contains("Your share was ₹1,500")), "{:?}", share.hint);
    // A week later, or a sliver of the spend, it's just money in.
    let late = sms(&db, "Rs 1200.00 credited to A/c XX4821 on 20-06-26 from KARAN MEHTA UPI Ref 412345678913", date!(2026 - 06 - 20)).await;
    assert_ne!(category(&db, &id(&late)).await, "refund");
    sms(&db, "Rs 20000.00 debited from A/c XX4821 on 21-06-26 to CROMA RETAIL UPI Ref 412345678914", date!(2026 - 06 - 21)).await;
    let sliver = sms(&db, "Rs 1100.00 credited to A/c XX4821 on 21-06-26 from KARAN MEHTA UPI Ref 412345678915", date!(2026 - 06 - 21)).await;
    assert_ne!(category(&db, &id(&sliver)).await, "refund");
}

#[tokio::test]
async fn rent_sent_to_a_person_takes_its_fixed_payments_category() {
    let db = setup().await;
    sqlx::query(
        "INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, account_id, category)
         VALUES ('rent', 'u', 'Rent', 2500000, 1, 'hdfc', 'rent'), ('share', 'u', 'Flat share', 600000, 30, 'hdfc', 'household')",
    )
    .execute(&db)
    .await
    .unwrap();
    // A day late, to the landlord over UPI.
    let rent = sms(&db, "Rs 25000.00 debited from A/c XX4821 on 02-06-26 to VPA ramesh.k@oksbi UPI Ref 512345678931", date!(2026 - 06 - 02)).await;
    assert_eq!(category(&db, &id(&rent)).await, "rent", "{:?}", rent.hint);
    assert!(rent.hint.as_deref().is_some_and(|h| h.contains("Rent")), "{:?}", rent.hint);
    // Due on the 30th, paid on the 1st of the next month: still the flat share.
    let share = sms(&db, "Rs 6000.00 debited from A/c XX4821 on 01-07-26 to VPA vikram.s@okaxis UPI Ref 512345678932", date!(2026 - 07 - 01)).await;
    assert_eq!(category(&db, &id(&share)).await, "household");
    // The same amount mid-month is something else.
    let other = sms(&db, "Rs 25000.00 debited from A/c XX4821 on 15-06-26 to VPA ramesh.k@oksbi UPI Ref 512345678933", date!(2026 - 06 - 15)).await;
    assert_ne!(category(&db, &id(&other)).await, "rent");
}

#[tokio::test]
async fn money_between_own_accounts_is_a_transfer_on_both_sides() {
    let db = setup().await;
    let out = sms(&db, "Rs 5000.00 debited from A/c XX4821 on 05-06-26 to VPA arjun@okicici UPI Ref 512345678901", date!(2026 - 06 - 05)).await;
    let inn = sms(&db, "Rs 5000.00 credited to A/c XX314 on 05-06-26 from VPA arjun@okhdfc UPI Ref 512345678901", date!(2026 - 06 - 05)).await;
    assert_eq!(category(&db, &id(&out)).await, "transfer");
    assert_eq!(category(&db, &id(&inn)).await, "transfer");
    assert!(inn.hint.unwrap().contains("own accounts"));
}

#[tokio::test]
async fn the_holder_name_marks_an_own_transfer() {
    let db = setup().await;
    sqlx::query("INSERT INTO user_settings (user_id, holder_names) VALUES ('u', 'Arjun Singh')").execute(&db).await.unwrap();
    let r = sms(&db, "Rs 3000.00 credited to A/c XX4821 on 06-06-26 from ARJUN SINGH UPI Ref 612345678901", date!(2026 - 06 - 06)).await;
    assert_eq!(category(&db, &id(&r)).await, "transfer");
}

#[tokio::test]
async fn atm_cash_moves_into_the_wallet_and_is_not_spending() {
    let db = setup().await;
    let r = sms(&db, "Rs.2000 withdrawn at ATM S1AW0123 from A/c XX4821 on 05-06-26", date!(2026 - 06 - 05)).await;
    assert_eq!(category(&db, &id(&r)).await, "transfer");
    assert_eq!(balance(&db, "hdfc").await, 4_800_000 - 200_000);
    assert_eq!(balance(&db, "cash").await, 350_000 + 200_000);
}

#[tokio::test]
async fn bank_card_bills_and_sips_are_not_spending() {
    let db = setup().await;
    let bill = sms(&db, "Rs.12500.00 debited from a/c **4821 on 29-06-26 towards payment of HDFC Bank Credit Card XX9031", date!(2026 - 06 - 29)).await;
    let sip = sms(&db, "Rs 10000.00 debited from A/c XX4821 on 01-06-26 ACH-DR ICCL MUTUAL FUND SIP", date!(2026 - 06 - 01)).await;
    assert_eq!(category(&db, &id(&bill)).await, "transfer");
    assert_eq!(category(&db, &id(&sip)).await, "investments");
}

#[tokio::test]
async fn a_credit_on_a_credit_card_is_never_income() {
    let db = setup().await;
    let r = sms(&db, "INR 899.00 credited to your Axis Bank Card XX1188 from AMAZON on 12-06-26", date!(2026 - 06 - 12)).await;
    assert_eq!(category(&db, &id(&r)).await, "refund");
}

#[tokio::test]
async fn an_old_text_keeps_its_day_and_leaves_balances_alone() {
    let db = setup().await;
    let r = sms(&db, "Rs 750.00 debited from A/c XX4821 on 10-03-26 to ZOMATO UPI Ref 712345678901", date!(2026 - 07 - 24)).await;
    assert_eq!(r.transaction.as_ref().unwrap().occurred_on, "2026-03-10");
    assert_eq!(balance(&db, "hdfc").await, 4_800_000);
    assert!(r.hint.unwrap().contains("2026-03-10"));
}

fn manual(amount_paise: i64, occurred_on: &str, account_id: Option<&str>) -> Json<CreateTxn> {
    Json(CreateTxn {
        occurred_on: occurred_on.into(),
        direction: "debit".into(),
        amount_paise,
        merchant: Some("Lunch".into()),
        category: "food".into(),
        account_id: account_id.map(Into::into),
        card_id: None,
    })
}

#[tokio::test]
async fn hand_entries_are_bounded_and_move_the_account_they_name() {
    let db = setup().await;
    let state = crate::test_support::state(db.clone());
    let today = today_local().to_string();
    assert!(create(State(state.clone()), user(), manual(1_000_000_000_000_000, &today, None)).await.is_err());
    assert!(create(State(state.clone()), user(), manual(100, "2099-01-01", None)).await.is_err());

    let start = balance(&db, "cash").await;
    let Json(made) = create(State(state.clone()), user(), manual(53_000, &today, Some("cash"))).await.unwrap_or_else(|e| panic!("{}", e.1));
    assert_eq!(balance(&db, "cash").await, start - 53_000);

    // "Actually 350, not 530": the amount changes and the wallet moves by the difference.
    let fix = UpdateTxn { txn_id: made.txn_id.clone(), category: None, merchant: None, remember: false, amount_paise: Some(35_000), occurred_on: None };
    let _ = update(State(state.clone()), user(), Json(fix)).await.unwrap_or_else(|e| panic!("{}", e.1));
    let amount: i64 = sqlx::query_scalar("SELECT amount_paise FROM transactions WHERE txn_id = ?").bind(&made.txn_id).fetch_one(&db).await.unwrap();
    assert_eq!((amount, balance(&db, "cash").await), (35_000, start - 35_000));

    let _ = delete(State(state.clone()), user(), Json(TxnId { txn_id: made.txn_id })).await.unwrap_or_else(|e| panic!("{}", e.1));
    assert_eq!(balance(&db, "cash").await, start);
}

#[tokio::test]
async fn a_bank_rows_amount_is_not_changed_by_hand() {
    let db = setup().await;
    let state = crate::test_support::state(db.clone());
    let r = sms(&db, "Rs 750.00 debited from A/c XX4821 on 10-06-26 to ZOMATO UPI Ref 812345678901", date!(2026 - 06 - 10)).await;
    let fix = UpdateTxn { txn_id: id(&r), category: None, merchant: None, remember: false, amount_paise: Some(1), occurred_on: None };
    assert!(update(State(state), user(), Json(fix)).await.is_err());
}

#[tokio::test]
async fn same_amounts_without_a_link_are_not_an_own_transfer() {
    let db = setup().await;
    // A friend pays ₹500 into one account; the same day ₹500 goes to someone else from another.
    let out = sms(&db, "Rs 500.00 debited from A/c XX4821 on 05-06-26 to VPA rahul@okaxis UPI Ref 512345670001", date!(2026 - 06 - 05)).await;
    let inn = sms(&db, "Rs 500.00 credited to A/c XX314 on 05-06-26 from VPA priya@oksbi UPI Ref 512345670002", date!(2026 - 06 - 05)).await;
    assert_ne!(category(&db, &id(&out)).await, "transfer");
    assert_ne!(category(&db, &id(&inn)).await, "transfer");
}

#[tokio::test]
async fn a_card_buy_forwarded_after_the_statement_goes_on_that_bill() {
    let db = setup().await;
    sqlx::query(
        "INSERT INTO card_snapshots (snapshot_id, card_id, total_due_paise, outstanding_paise, unbilled_spent_paise, unbilled_credit_paise, created_at)
         VALUES ('s1', 'millennia', 0, 2000000, 2000000, 0, '2026-06-29 10:00:00')",
    )
    .execute(&db)
    .await
    .unwrap();
    // Bought on the 3rd, before the statement on the 5th; the text arrives on the 7th.
    sms(&db, "Rs.500.00 spent on HDFC Bank Credit Card XX9031 at SWIGGY on 2026-07-03", date!(2026 - 07 - 07)).await;
    let (due, unbilled): (i64, i64) = sqlx::query_as(
        "SELECT total_due_paise, unbilled_spent_paise FROM card_snapshots WHERE card_id = 'millennia' ORDER BY created_at DESC, rowid DESC LIMIT 1",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!((due, unbilled), (2_050_000, 0));
}

#[tokio::test]
async fn a_hand_entry_moved_across_the_balance_day_moves_the_balance() {
    let db = setup().await;
    let state = crate::test_support::state(db.clone());
    let today = today_local();
    // The cash balance was set three days ago.
    sqlx::query("UPDATE accounts SET balance_set_on = ? WHERE account_id = 'cash'").bind((today - Duration::days(3)).to_string()).execute(&db).await.unwrap();
    let start = balance(&db, "cash").await;
    let before = (today - Duration::days(5)).to_string();
    let Json(made) = create(State(state.clone()), user(), manual(10_000, &before, Some("cash"))).await.unwrap_or_else(|e| panic!("{}", e.1));
    // Before the balance was set: the balance already counts it.
    assert_eq!(balance(&db, "cash").await, start);

    let move_to = |day: String| UpdateTxn { txn_id: made.txn_id.clone(), category: None, merchant: None, remember: false, amount_paise: None, occurred_on: Some(day) };
    let _ = update(State(state.clone()), user(), Json(move_to(today.to_string()))).await.unwrap_or_else(|e| panic!("{}", e.1));
    assert_eq!(balance(&db, "cash").await, start - 10_000);
    let _ = update(State(state.clone()), user(), Json(move_to(before))).await.unwrap_or_else(|e| panic!("{}", e.1));
    assert_eq!(balance(&db, "cash").await, start);
}

#[tokio::test]
async fn deleting_an_atm_withdrawal_takes_the_cash_back_out() {
    let db = setup().await;
    let state = crate::test_support::state(db.clone());
    // Read today (a row's age is judged by when it was stored).
    let today = today_local();
    let on = format!("{:02}-{:02}-{:02}", today.day(), today.month() as u8, today.year() % 100);
    let r = sms(&db, &format!("Rs.2000 withdrawn at ATM S1AW0123 from A/c XX4821 on {on}"), today).await;
    assert_eq!(balance(&db, "cash").await, 350_000 + 200_000);
    // Filed as spending: the cash is not in the wallet; filed back as a transfer, it is again.
    let refile = |c: &str| UpdateTxn { txn_id: id(&r), category: Some(c.into()), merchant: None, remember: false, amount_paise: None, occurred_on: None };
    let _ = update(State(state.clone()), user(), Json(refile("shopping"))).await.unwrap_or_else(|e| panic!("{}", e.1));
    assert_eq!(balance(&db, "cash").await, 350_000);
    let _ = update(State(state.clone()), user(), Json(refile("transfer"))).await.unwrap_or_else(|e| panic!("{}", e.1));
    assert_eq!(balance(&db, "cash").await, 350_000 + 200_000);
    let _ = delete(State(state.clone()), user(), Json(TxnId { txn_id: id(&r) })).await.unwrap_or_else(|e| panic!("{}", e.1));
    assert_eq!(balance(&db, "cash").await, 350_000);
}

#[tokio::test]
async fn a_hand_entry_does_not_let_a_late_salary_text_count_twice() {
    let db = setup().await;
    let state = crate::test_support::state(db.clone());
    sqlx::query("INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id) VALUES ('sal', 'u', 'Salary', ?, 1, 'hdfc')")
        .bind(SALARY)
        .execute(&db)
        .await
        .unwrap();
    crate::handlers::autopost::apply(&db, "u", date!(2026 - 06 - 01)).await.unwrap_or_else(|e| panic!("{}", e.1));
    // A statement row for the same salary already sits there; it never stood for the posting.
    sqlx::query(
        "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, category, account_id, source, raw_text, dedupe_key)
         VALUES ('st', 'u', '2026-06-02', 'credit', ?, 'income', 'hdfc', 'paste', 'NEFT SALARY', 'stmt:x')",
    )
    .bind(SALARY)
    .execute(&db)
    .await
    .unwrap();
    let _ = state;
    sms(&db, "Rs 105000.00 credited to A/c XX4821 on 04-06-26 by NEFT SALARY ACME CORP", date!(2026 - 06 - 04)).await;
    assert_eq!(balance(&db, "hdfc").await, 4_800_000 + SALARY);
}

#[tokio::test]
async fn a_name_without_a_category_still_changes() {
    let db = setup().await;
    let state = crate::test_support::state(db.clone());
    let r = sms(&db, "Rs 750.00 debited from A/c XX4821 on 10-06-26 to ZOMATO UPI Ref 812345678909", date!(2026 - 06 - 10)).await;
    let fix = UpdateTxn { txn_id: id(&r), category: None, merchant: Some("Zomato dinner".into()), remember: false, amount_paise: None, occurred_on: None };
    let _ = update(State(state), user(), Json(fix)).await.unwrap_or_else(|e| panic!("{}", e.1));
    let m: String = sqlx::query_scalar("SELECT merchant FROM transactions WHERE txn_id = ?").bind(id(&r)).fetch_one(&db).await.unwrap();
    assert_eq!(m, "Zomato dinner");
}
