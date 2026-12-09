//! What a new bank text means beyond its own row: a card buy turned into an EMI, money a friend
//! paid back for something you bought them, a big card buy that may become an EMI, a balance that
//! went below zero. Each answers with a short hint the phone's Shortcut can show.

use nanoid::nanoid;
use sqlx::SqlitePool;
use time::{Date, Duration};

use crate::{
    alerts::{self, EmiBooking},
    handlers::common::AppError,
    planner::{format_inr, spend::against_allowance},
};

/// A card buy this big may well be turned into an EMI.
const BIG_CARD_BUY_PAISE: i64 = 1_000_000;
/// A payback this small could match any spend by chance.
const MIN_PAYBACK_PAISE: i64 = 100_000;
/// A payback may be this much off the spend (a rounded UPI, a fee): the larger of ₹10 and 0.5%.
const PAYBACK_SLACK_PAISE: i64 = 1_000;
const PAYBACK_SLACK_BPS: i64 = 50;
/// How long after a spend its payback is looked for.
const PAYBACK_WINDOW_DAYS: i64 = 30;
/// A share paid back comes within this many days of the spend, and is at least this part of it.
const PARTIAL_PAYBACK_WINDOW_DAYS: i64 = 3;
const PARTIAL_PAYBACK_MIN_PERCENT: i64 = 20;
/// How far back a converted buy is looked for.
const EMI_WINDOW_DAYS: i64 = 60;

/// The bank turned a card buy into an EMI: the EMI goes on the card (so the plan counts its
/// instalments), and the original buy, when found, stops counting as this month's spending.
/// `None` when no card of yours ends in those digits (banks print 3 or 4). The same text twice books one EMI.
pub async fn book_emi(db: &SqlitePool, user_id: &str, b: &EmiBooking, today: Date) -> Result<Option<(Option<String>, String)>, AppError> {
    let Some(l4) = &b.last4 else { return Ok(None) };
    let card: Option<String> = sqlx::query_scalar("SELECT card_id FROM cards WHERE user_id = ? AND last_4_digits LIKE '%' || ? LIMIT 1")
        .bind(user_id)
        .bind(l4)
        .fetch_optional(db)
        .await?;
    let Some(card) = card else { return Ok(None) };
    let label = b.merchant.clone().unwrap_or_else(|| "EMI".into());
    sqlx::query(
        "INSERT INTO card_emis (emi_id, card_id, label, monthly_paise, remaining_principal_paise, months_left, as_of_month)
         SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7
          WHERE NOT EXISTS (SELECT 1 FROM card_emis WHERE card_id = ?2 AND monthly_paise = ?4 AND remaining_principal_paise = ?5 AND months_left = ?6)",
    )
    .bind(nanoid!())
    .bind(&card)
    .bind(&label)
    .bind(b.monthly_paise)
    .bind(b.principal_paise)
    .bind(b.months)
    .bind(crate::planner::dates::month_key_of(today))
    .execute(db)
    .await?;
    let since = (today - Duration::days(EMI_WINDOW_DAYS)).to_string();
    let bought: Option<String> = sqlx::query_scalar(
        "SELECT txn_id FROM transactions
          WHERE user_id = ? AND card_id = ? AND direction = 'debit' AND amount_paise = ? AND occurred_on >= ?
          ORDER BY (category = 'emi_purchase') DESC, occurred_on DESC LIMIT 1",
    )
    .bind(user_id)
    .bind(&card)
    .bind(b.principal_paise)
    .bind(&since)
    .fetch_optional(db)
    .await?;
    if let Some(id) = &bought {
        sqlx::query("UPDATE transactions SET category = 'emi_purchase', category_locked = 1 WHERE txn_id = ? AND user_id = ?")
            .bind(id)
            .bind(user_id)
            .execute(db)
            .await?;
    }
    let hint = format!(
        "{label} is now an EMI of {} a month for {} months. joy counts the instalments, not the {} at once.",
        format_inr(b.monthly_paise),
        b.months,
        format_inr(b.principal_paise)
    );
    Ok(Some((bought, hint)))
}

/// Money in from a person that matches, to within a few rupees, something you spent in the last
/// month: they paid you back. Both sides become `lent`, so neither counts as spending or income.
/// Pay from an employer (NEFT, "salary") is never taken for a payback, and only a spend out of the
/// allowance can be what they paid back (never the rent or a bill).
pub async fn match_payback(db: &SqlitePool, user_id: &str, txn_id: &str, amount: i64, text: &str) -> Result<Option<String>, AppError> {
    if amount < MIN_PAYBACK_PAISE || alerts::is_pay_text(text) {
        return Ok(None);
    }
    // Read back: the transfer matching may have re-filed it since it was inserted.
    let row: Option<(String, Option<String>, String, bool)> = sqlx::query_as(
        "SELECT occurred_on, merchant, category, category_locked FROM transactions WHERE txn_id = ? AND user_id = ? AND direction = 'credit'",
    )
    .bind(txn_id)
    .bind(user_id)
    .fetch_optional(db)
    .await?;
    let Some((on, from, category, false)) = row else { return Ok(None) };
    // A business paying in is a client or a merchant, never a friend settling up.
    if from.as_deref().is_some_and(alerts::is_business_name) {
        return Ok(None);
    }
    let from_a_person = matches!(category.as_str(), "people" | "uncategorized") || (category == "income" && alerts::is_upi_text(text));
    let Some(day) = crate::planner::dates::parse_ymd(&on).filter(|_| from_a_person) else { return Ok(None) };
    let slack = PAYBACK_SLACK_PAISE.max(amount * PAYBACK_SLACK_BPS / 10_000);
    let since = (day - Duration::days(PAYBACK_WINDOW_DAYS)).to_string();
    let spends: Vec<(String, i64, Option<String>, String, String)> = sqlx::query_as(
        "SELECT txn_id, amount_paise, merchant, occurred_on, category FROM transactions
          WHERE user_id = ? AND direction = 'debit' AND occurred_on BETWEEN ? AND ? AND ABS(amount_paise - ?) <= ?
          ORDER BY ABS(amount_paise - ?), occurred_on DESC",
    )
    .bind(user_id)
    .bind(&since)
    .bind(&on)
    .bind(amount)
    .bind(slack)
    .bind(amount)
    .fetch_all(db)
    .await?;
    let is_payable = |c: &str| against_allowance(c) && !matches!(c, "dates" | "date_travel");
    let Some((spend_id, spent, what, spent_on, _)) = spends.into_iter().find(|s| is_payable(&s.4)) else {
        return partial_payback(db, user_id, txn_id, amount, day, from.as_deref()).await;
    };
    sqlx::query("UPDATE transactions SET category = 'lent', category_locked = 1 WHERE user_id = ? AND txn_id IN (?, ?)")
        .bind(user_id)
        .bind(&spend_id)
        .bind(txn_id)
        .execute(db)
        .await?;
    Ok(Some(format!(
        "{} paid you back {} for {} on {spent_on} ({}): neither counts as spending or income.",
        from.as_deref().unwrap_or("Someone"),
        format_inr(amount),
        what.as_deref().unwrap_or("a spend"),
        format_inr(spent)
    )))
}

/// Money in from a person within a few days of a bigger spend out of the allowance, worth at
/// least a fifth of it: their share of something you paid for (₹1,500 towards a ₹3,000 dinner).
/// It becomes a `refund`, so it nets against that month's spending instead of counting as income;
/// the spend itself stays as it is. Dates are left out: what a partner puts towards a date is the
/// Dates settle-up's business.
async fn partial_payback(db: &SqlitePool, user_id: &str, txn_id: &str, amount: i64, day: Date, from: Option<&str>) -> Result<Option<String>, AppError> {
    let since = (day - Duration::days(PARTIAL_PAYBACK_WINDOW_DAYS)).to_string();
    let slack = PAYBACK_SLACK_PAISE.max(amount * PAYBACK_SLACK_BPS / 10_000);
    let spends: Vec<(i64, Option<String>, String, String)> = sqlx::query_as(
        "SELECT amount_paise, merchant, occurred_on, category FROM transactions
          WHERE user_id = ? AND direction = 'debit' AND occurred_on BETWEEN ? AND ? AND amount_paise > ? AND amount_paise <= ?
          ORDER BY occurred_on DESC, amount_paise",
    )
    .bind(user_id)
    .bind(&since)
    .bind(day.to_string())
    .bind(amount + slack)
    .bind(amount.saturating_mul(100 / PARTIAL_PAYBACK_MIN_PERCENT))
    .fetch_all(db)
    .await?;
    let payable = |c: &str| against_allowance(c) && !matches!(c, "dates" | "date_travel");
    let Some((spent, what, spent_on, _)) = spends.into_iter().find(|s| payable(&s.3)) else { return Ok(None) };
    sqlx::query("UPDATE transactions SET category = 'refund', category_locked = 1 WHERE user_id = ? AND txn_id = ?")
        .bind(user_id)
        .bind(txn_id)
        .execute(db)
        .await?;
    Ok(Some(format!(
        "{} paid you {} towards {} on {spent_on} ({}): counted as money back on it, not income. Your share was {}.",
        from.unwrap_or("Someone"),
        format_inr(amount),
        what.as_deref().unwrap_or("a spend"),
        format_inr(spent),
        format_inr(spent - amount)
    )))
}

/// A bank debit with no category of its own (paid to a person, say) that is one of your fixed
/// payments: the same amount as an active one (within the auto-posting tolerance), within two days
/// of its day, in a month it falls due. It takes that payment's category, so the rent and the flat
/// share sent to people over UPI stop being "uncategorized". A spread payment (paid in bits) is
/// matched elsewhere, and a hand correction is never overwritten.
pub async fn fixed_payment_category(db: &SqlitePool, user_id: &str, txn_id: &str, amount: i64, on: Date) -> Result<Option<String>, AppError> {
    use crate::planner::{autopost::{tolerance, MATCH_WINDOW_DAYS}, cycle::day_in_month_offset, dates::month_key_of, Freq};
    let row: Option<(String, bool)> =
        sqlx::query_as("SELECT category, category_locked FROM transactions WHERE txn_id = ? AND user_id = ? AND direction = 'debit'")
            .bind(txn_id)
            .bind(user_id)
            .fetch_optional(db)
            .await?;
    if !matches!(row, Some((ref c, false)) if matches!(c.as_str(), "uncategorized" | "people")) {
        return Ok(None);
    }
    type Fixed = (String, String, i64, String, i64, Option<String>, Option<i64>, Option<String>, Option<String>);
    let fixed: Vec<Fixed> = sqlx::query_as(
        "SELECT label, category, day_of_month, frequency, every_months, first_month, due_month, start_month, end_month
           FROM commitments
          WHERE user_id = ? AND active = 1 AND spread = 0 AND category NOT IN ('uncategorized', 'other')
            AND abs(amount_paise - ?) <= ?
          ORDER BY abs(amount_paise - ?)",
    )
    .bind(user_id)
    .bind(amount)
    .bind(tolerance(amount))
    .bind(amount)
    .fetch_all(db)
    .await?;
    let hit = fixed.into_iter().find(|(_, _, day, freq, every, first, due_month, start, end)| {
        let freq = Freq::from_columns(freq, *every, first.as_deref());
        let day = u8::try_from(*day).unwrap_or(1);
        (-1..=1).map(|k| day_in_month_offset(on, k, day)).any(|due| {
            let month = month_key_of(due);
            (on - due).whole_days().abs() <= MATCH_WINDOW_DAYS
                && freq.due_in(due, due_month.and_then(|m| u8::try_from(m).ok()))
                && start.as_deref().is_none_or(|s| month.as_str() >= s)
                && end.as_deref().is_none_or(|e| month.as_str() <= e)
        })
    });
    let Some((label, category, ..)) = hit else { return Ok(None) };
    sqlx::query("UPDATE transactions SET category = ? WHERE txn_id = ? AND user_id = ? AND category_locked = 0")
        .bind(&category)
        .bind(txn_id)
        .bind(user_id)
        .execute(db)
        .await?;
    Ok(Some(format!("That's your fixed payment {label}: filed as {category}.")))
}

/// A word for the phone about a new debit: a big card buy may become an EMI; a balance below
/// zero means something coming in was missed.
pub fn debit_hint(on_card: bool, amount: i64, category: &str, balance: Option<(&str, i64)>) -> Option<String> {
    if let Some((name, bal)) = balance.filter(|(_, b)| *b < 0) {
        return Some(format!(
            "{name} now reads {}: money that came in was probably missed. Set the balance from your bank app.",
            format_inr(bal)
        ));
    }
    (on_card && amount >= BIG_CARD_BUY_PAISE && !matches!(category, "emi" | "emi_purchase")).then(|| {
        format!(
            "A big card buy ({}). If you turn it into an EMI, forward the bank's EMI text and joy will count it monthly.",
            format_inr(amount)
        )
    })
}
