//! One bank text into the ledger (the old `ingest_text`): read it, find its card or account, give it
//! a category, store it once, and keep the account balance and its freshness honest.
//!
//! A card buy turned into an EMI is never a transaction of its own: the EMI is booked on its card
//! (`card_emis`) and the purchase it converts is re-filed, as before.
//!
//! A text with "Avl Bal" dated after the account's real figure checks the engine: the balance joy
//! expected just before it (plus the text's own money) is kept beside the bank's figure
//! (`balance_checks`), any difference is said, and the bank's figure is used. A "PAID VIA CRED"
//! credit with an equal debit within three days is a card payment passing through: `transfer`.
//!
//! A text on the spending account or the reserve is matched against the "I moved" taps and the
//! other half of a transfer (`db::money::transfers::observe`); one a tap or an auto-posting already
//! moved adds no balance move. Left for later Stage 2 tasks: fixed-payment categories, a card's
//! dues and paybacks.

use nanoid::nanoid;
use serde::Serialize;
use sqlx::{SqliteConnection, SqlitePool};
use time::{Date, Duration, OffsetDateTime};

use crate::{
    db::{
        ingest::{self as store, NewAlertTxn},
        ledger::{self, BalanceSource, TxnRow},
        money::{checks, money_in, settle::posting_stands_for, transfers},
    },
    http::error::{AppError, bad_request},
    rules::{
        alerts::{self, Alert, Direction, categorize, normalize, rules_for},
        classify::{self, Input, Rail, Structure, Wording},
        money::account::{Account, Kind},
        ingest::{debit_hint, format_inr},
        narration,
    },
    time::{end_of_local_day, local_hm, local_instant, to_rfc3339},
};

pub const MAX_TEXT: usize = 2_000;
/// Alert dates further back than this are filed on their own day but move no balance: the
/// balance has long since been set past them.
const MAX_ALERT_AGE_DAYS: i64 = 90;
/// Alert dates further back than this (or in the future) are misread: treated as "today".
const MAX_ALERT_DATE_DAYS: i64 = 400;

#[derive(Serialize, ts_rs::TS)]
pub struct BalanceUpdated {
    pub account_name: String,
    pub balance_paise: i64,
}

#[derive(Serialize, ts_rs::TS)]
pub struct IngestResult {
    /// created | duplicate | unrecognized
    pub status: &'static str,
    pub transaction: Option<TxnRow>,
    pub balance_updated: Option<BalanceUpdated>,
    /// A word for the phone about what the text meant, when there is one.
    pub hint: Option<String>,
}

impl IngestResult {
    fn bare(status: &'static str) -> Self {
        IngestResult { status, transaction: None, balance_updated: None, hint: None }
    }
}

/// When the text was received, and the local clock it is read under.
#[derive(Clone, Copy)]
pub struct Received {
    pub at: OffsetDateTime,
    pub utc_offset_minutes: i64,
}

impl Received {
    pub fn today(&self) -> Date {
        crate::time::local_date(self.at, self.utc_offset_minutes)
    }

    /// The instant a text dated `on` speaks for: the bank's printed time that day; else, for a
    /// text from today, when it arrived; else the end of its day. Never later than its arrival.
    pub fn text_instant(&self, on: Date, time: Option<&str>) -> String {
        let at = match time.and_then(|hm| local_instant(on, hm, self.utc_offset_minutes)) {
            Some(at) => at,
            None if on == self.today() => self.at,
            None => end_of_local_day(on, self.utc_offset_minutes),
        };
        to_rfc3339(at.min(self.at))
    }
}

/// The category a text gets: the user's rules and the keywords, then what its structure says
/// (`rules::classify`). Money into a wallet is a top-up of your own money (`transfer`) unless it is
/// a refund; a debit nothing else names takes its account's default category.
async fn category_of(db: &mut SqliteConnection, user_id: &str, s: &Structure, alert: &Alert, card_id: Option<&str>, account: Option<&(Account, Option<String>)>) -> Result<String, AppError> {
    if let Some((a, _)) = account
        && a.kind == Kind::Wallet
        && alert.direction == Direction::Credit
    {
        return Ok(if s.refund { "refund" } else { "transfer" }.into());
    }
    let mut category = categorize(alert.merchant.as_deref(), alert.direction, alert.card_payment, &rules_for(&store::load_rules(&mut *db, user_id).await?, alert.amount_paise));
    // Money coming back for something you bought is not income; nor is any credit on a credit
    // card that is not a bill payment (a merchant's credit, a reversal).
    if category == "income" && alert.direction == Direction::Credit && (s.refund || card_id.is_some()) {
        category = "refund".into();
    }
    // The wording says what the payee could not: a card's own charge (an EMI instalment, a fee),
    // a card bill paid from the bank, a SIP, an ATM.
    if category == "uncategorized" && alert.direction == Direction::Debit
        && let Some(c) = s.category
    {
        category = c.into();
    }
    // Money to or from the account holder's own name is a move between their accounts.
    if matches!(category.as_str(), "uncategorized" | "income" | "people") && s.own_name {
        category = "transfer".into();
    }
    if category == "uncategorized" && alert.direction == Direction::Debit
        && let Some((_, Some(default))) = account
    {
        category = default.clone();
    }
    Ok(category)
}

/// What to say when the bank's figure is not the one joy expected; nothing when they agree.
fn check_word(account: &str, expected: i64, bank: i64) -> Option<String> {
    let diff = bank.saturating_sub(expected);
    let how = match diff.signum() {
        0 => return None,
        1 => "more",
        _ => "less",
    };
    Some(format!(
        "{account} says {}; joy expected {}: {} {how} than joy knew. Using the bank's figure.",
        format_inr(bank),
        format_inr(expected),
        format_inr(diff.saturating_abs())
    ))
}

/// The old dedupe key, byte for byte: the bank reference when there is one; otherwise the day (and
/// the bank's time, which tells two same-sized buys at the same place apart), direction, amount,
/// last digits and normalised merchant.
pub fn dedupe_key(alert: &Alert, on: Date) -> String {
    let direction = alert.direction.as_str();
    match &alert.reference {
        Some(r) => format!("ref:{r}:{direction}"),
        None => format!(
            "fp:{on}{}:{direction}:{}:{}:{}",
            alert.time.as_deref().map(|t| format!("T{t}")).unwrap_or_default(),
            alert.amount_paise,
            alert.last4.as_deref().unwrap_or(""),
            alert.merchant.as_deref().map(normalize).unwrap_or_default()
        ),
    }
}

/// How far back the purchase an EMI conversion is for may be.
const EMI_WINDOW_DAYS: i64 = 60;

/// A card buy turned into an EMI (the old `follow_up::book_emi`): the EMI is booked on the card
/// (`card_emis`, once per card, principal, monthly amount and months), and the purchase it is for becomes
/// `emi_purchase`, locked. `None` when no card of the user's ends with the text's digits.
async fn emi_conversion(db: &mut SqliteConnection, user_id: &str, b: &alerts::EmiBooking, received: Received) -> Result<Option<(Option<String>, String)>, AppError> {
    let Some(l4) = &b.last4 else { return Ok(None) };
    let Some(card) = store::card_ending(&mut *db, user_id, l4).await? else { return Ok(None) };
    let today = received.today();
    let label = b.merchant.clone().unwrap_or_else(|| "EMI".into());
    store::book_card_emi(&mut *db, &card, &label, b, &crate::rules::dates::month_key_of(today), received.at).await?;
    let since = (today - Duration::days(EMI_WINDOW_DAYS)).to_string();
    let bought = store::refile_emi_purchase(&mut *db, user_id, &card, b.principal_paise, &since).await?;
    let hint = format!(
        "{label} is now an EMI of {} a month for {} months. joy counts the instalments, not the {} at once.",
        format_inr(b.monthly_paise),
        b.months,
        format_inr(b.principal_paise)
    );
    Ok(Some((bought, hint)))
}

/// Reads `text` and stores it for `user_id`. `source` is sms, email or paste. Everything it writes
/// (the row, its reference, the balance, the bank's figure, a date it pays for) is one transaction:
/// a failure part way leaves nothing behind, so a retry is not taken for a duplicate.
pub async fn ingest_text(db: &SqlitePool, user_id: &str, text: &str, source: &str, received: Received) -> Result<IngestResult, AppError> {
    if text.len() > MAX_TEXT {
        return Err(bad_request("text is too long"));
    }
    // IMMEDIATE: take the write lock up front, so a read-then-write never fails to upgrade.
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    let out = ingest_in(&mut tx, user_id, text, source, received).await?;
    // S2-R25: a text that closed a reserve gap lowers what before-answers saw, in this transaction.
    crate::db::money::settle::lower_undated_for(&mut tx, user_id, received.today(), received.utc_offset_minutes).await?;
    tx.commit().await?;
    Ok(out)
}

async fn ingest_in(db: &mut SqliteConnection, user_id: &str, text: &str, source: &str, received: Received) -> Result<IngestResult, AppError> {
    let today = received.today();
    // A card buy turned into an EMI: the buy was already recorded, so the text is never a second
    // spend. The old app fell through to an ordinary debit when the card was unknown, which
    // counted the buy twice; here such a text is kept with the unread ones instead.
    if let Some(booking) = alerts::parse_emi_booking(text) {
        return Ok(match emi_conversion(&mut *db, user_id, &booking, received).await? {
            Some((bought, hint)) => {
                let transaction = match bought {
                    Some(id) => ledger::load_txn(&mut *db, user_id, &id).await?,
                    None => None,
                };
                IngestResult { status: "created", transaction, balance_updated: None, hint: Some(hint) }
            }
            None => {
                if source != "paste" {
                    store::keep_unrecognized(&mut *db, user_id, text, source, received.at).await?;
                }
                IngestResult::bare("unrecognized")
            }
        });
    }
    let Some(alert) = alerts::parse(text) else {
        // Texts from the phone are kept for a month so the transaction is not silently missing.
        // A paste shows its answer on the spot, so it is not kept; nor is an OTP, a declined
        // payment or a reminder, which are known not to be transactions.
        if source != "paste" && !alerts::is_not_a_transaction(text) {
            store::keep_unrecognized(&mut *db, user_id, text, source, received.at).await?;
        }
        return Ok(IngestResult::bare("unrecognized"));
    };
    let mentions_card = alert.card_payment || text.to_ascii_lowercase().contains("card");
    let (card_id, account_id) = store::match_instrument(&mut *db, user_id, &alert, text, mentions_card).await?;
    // No digits and no account it names (a wallet not set up yet): which money it is can't be
    // told, so it waits with the unread texts.
    if alert.last4.is_none() && card_id.is_none() && account_id.is_none() {
        if source != "paste" {
            store::keep_unrecognized(&mut *db, user_id, text, source, received.at).await?;
        }
        return Ok(IngestResult::bare("unrecognized"));
    }
    let account = match &account_id {
        Some(a) => store::account_filing(&mut *db, a).await?,
        None => None,
    };
    let dated = alert.date.filter(|d| *d <= today && *d >= today - Duration::days(MAX_ALERT_DATE_DAYS));
    let on = dated.unwrap_or(today);
    // An old text forwarded late is filed on its day but leaves today's balances alone.
    let stale = dated.is_some_and(|d| d < today - Duration::days(MAX_ALERT_AGE_DAYS));
    let holders = store::holder_names(&mut *db, user_id).await?;
    let structure = classify::structure(&Input {
        text,
        direction: alert.direction,
        on_card: card_id.is_some(),
        wording: Wording::Alert { merchant: alert.merchant.as_deref() },
        owner: &narration::Owner { holder_names: &holders },
    });
    let mut category = category_of(&mut *db, user_id, &structure, &alert, card_id.as_deref(), account.as_ref()).await?;
    // Cash from an ATM moves into the cash wallet, when there is one: the spending is what is
    // later paid from it, so the withdrawal itself is not counted twice.
    let cash_wallet = match (category.as_str(), alert.direction) {
        ("cash", Direction::Debit) if account_id.is_some() && structure.rail == Some(Rail::Atm) => ledger::only_cash_account(&mut *db, user_id).await?,
        _ => None,
    };
    if cash_wallet.is_some() {
        category = "transfer".into();
    }
    let dedupe_key = dedupe_key(&alert, on);
    // The bank's time, else (for a text the phone forwarded as it came) the time it arrived.
    let occurred_time = alert.time.clone().or_else(|| (source != "paste" && on == today).then(|| local_hm(received.at, received.utc_offset_minutes)));

    let txn_id = nanoid!();
    let on_s = on.to_string();
    let received_at = to_rfc3339(received.at);
    let new = NewAlertTxn {
        txn_id: &txn_id,
        user_id,
        occurred_on: &on_s,
        occurred_time: occurred_time.as_deref(),
        alert: &alert,
        category: &category,
        card_id: card_id.as_deref(),
        account_id: account_id.as_deref(),
        source,
        text,
        dedupe_key: &dedupe_key,
        created_at: &received_at,
        rail: structure.rail,
    };
    if !store::insert_alert_txn(&mut *db, &new).await? {
        return Ok(IngestResult::bare("duplicate"));
    }
    if let Some(rrn) = narration::rrn_of(text) {
        store::set_rrn(&mut *db, user_id, &txn_id, &rrn).await?;
    }
    // A card payment passing through CRED: this credit, or the one this debit pays back (S2-R4).
    if account_id.is_some() {
        store::file_cred_pairs(&mut *db, user_id, on, on).await?;
        // A wallet's top-up and the spending account's debit for it, whichever came first.
        store::file_top_ups(&mut *db, user_id, std::slice::from_ref(&txn_id)).await?;
    }

    // When the text speaks for: its own time, else when it came.
    let at = received.text_instant(on, alert.time.as_deref());
    let signed = match alert.direction {
        Direction::Credit => alert.amount_paise,
        Direction::Debit => -alert.amount_paise,
    };
    let updated = |(account_name, balance_paise): (String, i64)| BalanceUpdated { account_name, balance_paise };
    // Money between the spending account and the reserve: linked to an "I moved" tap (whose own
    // move gives way to this row), or recorded as what it was for.
    if let Some(acct) = &account_id
        && transfers::moves_money_between(&mut *db, acct).await?
    {
        let mut ctx = transfers::Ctx::load(&mut *db, user_id, today, received.utc_offset_minutes).await?;
        transfers::observe(&mut *db, &mut ctx, user_id, &txn_id, received.at).await?;
    }
    // Without "Avl Bal" the account moves by the amount, on top of its real figure, unless an
    // auto-posting already moved it.
    let mut balance_updated = None;
    if let (Some(acct), None, false) = (&account_id, alert.balance_paise, stale)
        && !posting_stands_for(&mut *db, user_id, acct, &txn_id, signed, &on_s).await?
        && !(signed > 0 && money_in::typed_stands_for(&mut *db, user_id, acct, &txn_id, signed, &on_s).await?)
    {
        balance_updated = ledger::add_move(&mut *db, acct, signed, &at, Some(&txn_id), received.at).await?.map(updated);
    }
    if let (Some(wallet), false) = (&cash_wallet, stale) {
        ledger::add_move(&mut *db, wallet, alert.amount_paise, &at, Some(&txn_id), received.at).await?;
    }
    // "Avl Bal" is the bank's own figure: the new real figure, unless a newer one is known. Moves
    // dated after it still count on top. When it is newer, it checks the engine: what joy expected
    // just before it, with this text's own money, is kept beside it, and any difference is said.
    let mut check_hint = None;
    if let (Some(acct), Some(bal)) = (&account_id, alert.balance_paise) {
        if let Some(before) = ledger::expected_at(&mut *db, acct, &at).await? {
            // The text's own money, unless an auto-posting already moved it.
            let posted = posting_stands_for(&mut *db, user_id, acct, &txn_id, signed, &on_s).await?
                || (signed > 0 && money_in::typed_stands_for(&mut *db, user_id, acct, &txn_id, signed, &on_s).await?);
            let expected = if posted { before } else { before.saturating_add(signed) };
            checks::record(&mut *db, &checks::NewCheck { account_id: acct, txn_id: Some(&txn_id), at: &at, expected_paise: expected, bank_paise: bal }, received.at).await?;
            check_hint = check_word(&ledger::account_name(&mut *db, acct).await?, expected, bal);
        }
        // Kept even when an out-of-order alert is too old to change the account balance.
        ledger::record_snapshot(&mut *db, user_id, acct, &on_s, bal, "alert").await?;
        if let Some(now) = ledger::set_balance(&mut *db, acct, bal, &at, BalanceSource::BankText, received.at).await? {
            balance_updated = Some(updated(now));
        }
    }

    let hint = if check_hint.is_some() {
        check_hint
    } else if stale {
        Some(format!("This text is from {on_s}: it is filed on that day, and today's balances were left alone."))
    } else if cash_wallet.is_some() {
        Some(format!("{} is now in your cash wallet: what you pay from it is the spending.", format_inr(alert.amount_paise)))
    } else {
        None
    };
    let hint = match (hint, alert.direction) {
        (Some(h), _) => Some(h),
        // Spent during a planned date (only a spend with a time of day can be placed in it): it
        // goes with the date, not personal money.
        (None, Direction::Debit) => match occurred_time {
            Some(_) => crate::jar::db::auto_link_date(&mut *db, user_id, &txn_id, received.utc_offset_minutes).await?.map(|title| format!("Counted with your date: {title}.")),
            None => None,
        }
        .or_else(|| {
            debit_hint(card_id.is_some(), alert.amount_paise, &category, balance_updated.as_ref().map(|b| (b.account_name.as_str(), b.balance_paise)))
        }),
        (None, Direction::Credit) => None,
    };
    Ok(IngestResult { status: "created", transaction: ledger::load_txn(&mut *db, user_id, &txn_id).await?, balance_updated, hint })
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::{date, datetime};

    fn received() -> Received {
        Received { at: datetime!(2026-11-05 10:00:00 UTC), utc_offset_minutes: 330 }
    }

    #[test]
    fn a_text_speaks_for_its_own_time_else_its_arrival_else_the_end_of_its_day() {
        let r = received();
        assert_eq!(r.today(), date!(2026-11-05));
        assert_eq!(r.text_instant(date!(2026-11-04), Some("21:30")), "2026-11-04T16:00:00Z");
        assert_eq!(r.text_instant(date!(2026-11-05), None), "2026-11-05T10:00:00Z");
        assert_eq!(r.text_instant(date!(2026-11-03), None), "2026-11-03T18:29:59Z");
        // A printed time later than the arrival (a skewed clock) is the arrival.
        assert_eq!(r.text_instant(date!(2026-11-05), Some("23:00")), "2026-11-05T10:00:00Z");
    }

    #[test]
    fn the_dedupe_key_is_the_old_one() {
        let a = alerts::parse("Spent Rs.450.00 On HDFC Bank Card 1234 At SWIGGY On 2026-11-01:13:45:12 Not You? Call 18002586161").unwrap();
        assert_eq!(dedupe_key(&a, date!(2026-11-01)), "fp:2026-11-01T13:45:debit:45000:1234:swiggy");
        let a = alerts::parse("Sent Rs.250.00 From HDFC Bank A/C *1234 To RAJU STORE On 01/11/26 Ref 430512345678 Not You?").unwrap();
        assert_eq!(dedupe_key(&a, date!(2026-11-01)), "ref:430512345678:debit");
    }
}
