//! Reads Indian bank / card alert messages (SMS or email text) into a transaction, and picks a
//! category for a merchant. Pure: no DB, no clock.
//!
//! Formats differ by bank and change often, so this is deliberately heuristic: it looks for an
//! amount, a direction word, the last digits of the account/card, a merchant, a date and an
//! "available balance". Anything that looks like an OTP, a reminder or an offer is rejected.

use std::sync::OnceLock;

use regex::Regex;
use time::{Date, Month};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Debit,
    Credit,
}

impl Direction {
    pub fn as_str(self) -> &'static str {
        match self {
            Direction::Debit => "debit",
            Direction::Credit => "credit",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    pub direction: Direction,
    pub amount_paise: i64,
    /// Last 3-4 digits of the account or card, as printed.
    pub last4: Option<String>,
    pub merchant: Option<String>,
    pub date: Option<Date>,
    /// Time of day the bank printed, "HH:MM" (24-hour).
    pub time: Option<String>,
    /// "Avl Bal" after the transaction (bank accounts).
    pub balance_paise: Option<i64>,
    /// "Avl Limit" after the transaction (cards).
    pub available_limit_paise: Option<i64>,
    pub reference: Option<String>,
    /// A payment *towards* a credit card (a bill payment, not income or spending).
    pub card_payment: bool,
}

pub const CATEGORIES: &[&str] = &[
    "food", "groceries", "shopping", "transport", "fuel", "bills", "entertainment", "health", "travel", "rent",
    "emi", "cash", "dates", "people", "transfer", "income", "investments", "fees", "refund", "other", "uncategorized",
    "donation", "gifts", "subscriptions", "personal_care", "household", "education", "date_travel", "emi_purchase", "lent",
    "office_travel",
];

/// Categories that are not spending. A buy turned into an EMI counts through its monthly
/// instalments (`emi_purchase`), and a spend made for someone who paid it back nets to nothing
/// (`lent`, and their payback is filed `lent` too).
pub fn is_spending(category: &str) -> bool {
    !matches!(category, "transfer" | "income" | "investments" | "refund" | "emi_purchase" | "lent")
}

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("valid regex"))
}

macro_rules! regex {
    ($p:expr) => {{
        static CELL: OnceLock<Regex> = OnceLock::new();
        re(&CELL, $p)
    }};
}

const AMOUNT: &str = r"(?:rs\.?|inr|₹)\s*([0-9][0-9,]*(?:\.[0-9]{1,2})?)";

/// "1,00,000.50" -> 10000050 paise.
fn parse_amount(s: &str) -> Option<i64> {
    let clean: String = s.chars().filter(|c| *c != ',').collect();
    let (whole, frac) = clean.split_once('.').unwrap_or((&clean, ""));
    let whole: i64 = whole.parse().ok()?;
    let frac: i64 = match frac.len() {
        0 => 0,
        1 => frac.parse::<i64>().ok()? * 10,
        _ => frac.get(..2)?.parse().ok()?,
    };
    whole.checked_mul(100)?.checked_add(frac)
}

fn month_from(s: &str) -> Option<Month> {
    let m = match s.get(..3)?.to_ascii_lowercase().as_str() {
        "jan" => 1, "feb" => 2, "mar" => 3, "apr" => 4, "may" => 5, "jun" => 6,
        "jul" => 7, "aug" => 8, "sep" => 9, "oct" => 10, "nov" => 11, "dec" => 12,
        _ => return None,
    };
    Month::try_from(m).ok()
}

fn year_from(s: &str) -> Option<i32> {
    let y: i32 = s.parse().ok()?;
    Some(if s.len() == 2 { 2000 + y } else { y })
}

fn find_date(text: &str) -> Option<Date> {
    let iso = regex!(r"\b(20\d{2})-(\d{2})-(\d{2})");
    if let Some(c) = iso.captures(text) {
        let m = Month::try_from(c[2].parse::<u8>().ok()?).ok()?;
        return Date::from_calendar_date(c[1].parse().ok()?, m, c[3].parse().ok()?).ok();
    }
    let named = regex!(r"(?i)\b(\d{1,2})[\s\-/]?(jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*[\s\-/,]?\s?(\d{4}|\d{2})\b");
    if let Some(c) = named.captures(text) {
        return Date::from_calendar_date(year_from(&c[3])?, month_from(&c[2])?, c[1].parse().ok()?).ok();
    }
    let numeric = regex!(r"\b(\d{1,2})[\-/.](\d{1,2})[\-/.](\d{4}|\d{2})\b");
    if let Some(c) = numeric.captures(text) {
        let m = Month::try_from(c[2].parse::<u8>().ok()?).ok()?;
        return Date::from_calendar_date(year_from(&c[3])?, m, c[1].parse().ok()?).ok();
    }
    // Month first, with the full year: "Dec 15 2026" (a railway wallet's texts).
    let month_first = regex!(r"(?i)\b(jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*\s(\d{1,2}),?\s(\d{4})\b");
    if let Some(c) = month_first.captures(text) {
        return Date::from_calendar_date(year_from(&c[3])?, month_from(&c[1])?, c[2].parse().ok()?).ok();
    }
    None
}

/// A bank's note that a card buy was turned into an EMI: what was converted, the monthly
/// instalment and how many months.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmiBooking {
    pub principal_paise: i64,
    pub monthly_paise: i64,
    pub months: i64,
    pub last4: Option<String>,
    pub merchant: Option<String>,
}

/// Reads "your request to convert Rs 32,999 spent at CROMA ... into EMI of Rs 5,775 for 6 months
/// has been processed" and the like. `None` for anything else, a monthly EMI debit included.
pub fn parse_emi_booking(raw: &str) -> Option<EmiBooking> {
    let text = regex!(r"\s+").replace_all(raw, " ").trim().to_string();
    let booked = regex!(r"(?i)\b(convert(?:ed|ing)?|booking|booked|processed|successful(?:ly)?|approved)\b");
    if !regex!(r"(?i)\bemi\b").is_match(&text) || !booked.is_match(&text) {
        return None;
    }
    let months: i64 = regex!(r"(?i)\b(\d{1,2})\s*(?:months?|mths?)\b").captures(&text)?[1].parse().ok().filter(|m| (2..=60).contains(m))?;
    let monthly = regex!(r"(?i)\bemi\s*(?:of|amount|amt)?\s*(?:is|:|-)?\s*(?:rs\.?|inr|₹)\s*([0-9][0-9,]*(?:\.[0-9]{1,2})?)")
        .captures(&text)
        .and_then(|c| parse_amount(&c[1]))?;
    let principal = regex!(&format!("(?i){AMOUNT}"))
        .captures_iter(&text)
        .filter_map(|c| parse_amount(&c[1]))
        .find(|a| *a > monthly)?;
    let last4 = regex!(r"(?i)(?:\bx+|\*+|\bending\s+(?:in\s+)?|\bcard\s+(?:no\.?\s*)?)(\d{4})\b").captures(&text).map(|c| c[1].to_string());
    let merchant = regex!(r"(?i)\bat\s+(.+?)(?:\s+on\b|\s+is\b|\s+into\b|\s+has\b|\s+for\b|\s*\(|\.\s|,|$)")
        .captures(&text)
        .and_then(|c| clean_merchant(&c[1]));
    Some(EmiBooking { principal_paise: principal, monthly_paise: monthly, months, last4, merchant })
}

/// The time of day in a bank text as "HH:MM": right after an ISO date ("2026-12-07:19:52:12"),
/// else a lone "19:52", "7:52 PM" or "19:52:12" that isn't part of a date.
fn find_time(text: &str) -> Option<String> {
    let hm = |h: u32, m: u32| (h < 24 && m < 60).then(|| format!("{h:02}:{m:02}"));
    if let Some(c) = regex!(r"\b20\d{2}-\d{2}-\d{2}[:T ](\d{2}):(\d{2})").captures(text) {
        return hm(c[1].parse().ok()?, c[2].parse().ok()?);
    }
    let c = regex!(r"(?i)(?:^|[^\d:/\-])(\d{1,2}):(\d{2})(?::\d{2})?\s*(am|pm)?\b").captures(text)?;
    let (mut h, m): (u32, u32) = (c[1].parse().ok()?, c[2].parse().ok()?);
    match c.get(3).map(|x| x.as_str().to_ascii_lowercase()) {
        Some(ref x) if x == "pm" && h < 12 => h += 12,
        Some(ref x) if x == "am" && h == 12 => h = 0,
        _ => {}
    }
    hm(h, m)
}

/// Strips UPI handles and noise: "swiggy.in@axisbank" -> "swiggy.in", "PAYTM-12345678@paytm" -> "PAYTM".
fn clean_merchant(raw: &str) -> Option<String> {
    let mut m = raw.trim().trim_matches(|c: char| c == '.' || c == ',' || c == '-' || c == ':' || c == ';').trim();
    if let Some((handle, _)) = m.split_once('@') {
        m = handle;
    }
    let m = regex!(r"[-_.]?\d{5,}$").replace(m, "");
    // A reference number in front of the payee ("IMPS-430512345682-ASHA TEST").
    let m = regex!(r"^\d{5,}[-_/ ]+").replace(&m, "");
    let m = regex!(r"\s+").replace_all(m.trim(), " ");
    let m = m.trim();
    let generic = ["your", "you", "a/c", "ac", "account", "vpa", "upi", "neft", "imps"];
    if m.len() < 2 || m.chars().all(|c| c.is_ascii_digit()) || generic.contains(&m.to_ascii_lowercase().as_str()) {
        None
    } else {
        Some(m.to_string())
    }
}

/// The merchant patterns for one direction, compiled once.
fn merchant_patterns(direction: Direction) -> &'static [Regex] {
    static DEBIT: OnceLock<Vec<Regex>> = OnceLock::new();
    static CREDIT: OnceLock<Vec<Regex>> = OnceLock::new();
    let cell = if direction == Direction::Debit { &DEBIT } else { &CREDIT };
    cell.get_or_init(|| {
        let stop = r"(?:\s+on\b|\s+ref(?:no)?\b|\s+rrn\b|\s*\(|\s*\.\s|\s*\.$|\s+upi\b|\s+avl\b|\s+not you|\s*;|,|$)";
        let debit_patterns = [
            format!(r"(?i)\bat\s+(.{{2,40}}?){stop}"),
            format!(r"(?i)\btrf to\s+(.{{2,40}}?){stop}"),
            format!(r"(?i)\bto\s+(?:vpa\s+)?(.{{2,40}}?){stop}"),
            r"(?i)\bon\s+([A-Z][A-Za-z0-9&'.* \-]{1,30}?)\.\s*avl".to_string(),
            r"(?i);\s*([A-Za-z0-9&'.* \-]{2,40}?)\s+credited".to_string(),
            format!(r"(?i)\bfor\s+(?:upi|neft|imps)?[\s\-/]*(.{{2,40}}?){stop}"),
        ];
        let credit_patterns = [
            format!(r"(?i)\bfrom\s+(?:vpa\s+)?(.{{2,40}}?){stop}"),
            format!(r"(?i)\bby\s+(?:vpa\s+)?(.{{2,40}}?){stop}"),
            format!(r"(?i)\bfor\s+(?:neft|imps|rtgs|upi)\s*(?:cr)?[\s\-/]*(.{{2,40}}?){stop}"),
        ];
        let patterns: &[String] = if direction == Direction::Debit { &debit_patterns } else { &credit_patterns };
        patterns.iter().map(|p| Regex::new(p).expect("valid regex")).collect()
    })
}

fn find_merchant(text: &str, direction: Direction) -> Option<String> {
    for r in merchant_patterns(direction) {
        for c in r.captures_iter(text) {
            let cand = &c[1];
            // "to HDFC Bank Card" / "from HDFC Bank A/c" describe the user's own instrument.
            if regex!(r"(?i)^(your\b|.*\b(a/?c|acct|account|card)\b)").is_match(cand) {
                continue;
            }
            if let Some(m) = clean_merchant(cand) {
                return Some(m);
            }
        }
    }
    None
}

/// Does the text say this credit is money coming back (a refund, reversal or cashback)?
pub fn is_refund_text(text: &str) -> bool {
    regex!(r"(?i)\b(refund(ed)?|reversed|reversal|cashback)\b").is_match(text)
}

/// What a card charge with no merchant is: an EMI instalment or a fee.
pub fn charge_category(text: &str) -> Option<&'static str> {
    if regex!(r"(?i)\bfee\b|\bcharges?\b|\bgst\b|late payment|finance charge").is_match(text) {
        Some("fees")
    } else if regex!(r"(?i)\bemi\b").is_match(text) {
        Some("emi")
    } else {
        None
    }
}

/// Pay from an employer: a salary credit or a NEFT from a company, never a friend's payback.
pub fn is_pay_text(text: &str) -> bool {
    regex!(r"(?i)salary|\bneft\b").is_match(text)
}

/// What a bank debit is from its wording alone, when its payee names nothing a rule knows: a
/// credit card bill paid from the account, a SIP or mutual fund buy, or cash from an ATM.
pub fn debit_kind(text: &str) -> Option<&'static str> {
    if regex!(r"(?i)(towards|for)\s+(the\s+)?(payment\s+of\s+)?.{0,40}credit\s*card|credit\s*card\s+(bill|payment|dues)|\bcards?\s+(and|&)\s+payment\s+services|\bcc\s+(bill|payment)\b")
        .is_match(text)
    {
        Some("transfer")
    } else if regex!(r"(?i)\bsip\b|mutual\s*fund|\biccl\b|\bbse\s*star|\bnse\s*clearing|\bcams\b|kfintech|indian\s+clearing\s+corp").is_match(text) {
        Some("investments")
    } else if is_atm_text(text) {
        Some("cash")
    } else {
        None
    }
}

/// What ties two bank texts to one movement of money: the same 12-digit bank reference, or the
/// same UPI handle name on both sides ("arjun@okicici" and "arjun@okhdfc").
pub fn same_money(a: &str, b: &str) -> bool {
    if let (Some(x), Some(y)) = (crate::rules::narration::rrn_of(a), crate::rules::narration::rrn_of(b))
        && x == y
    {
        return true;
    }
    let handles = |t: &str| -> Vec<String> {
        regex!(r"(?i)\b([a-z0-9][a-z0-9._-]{2,})@[a-z]{2,}\b").captures_iter(t).map(|c| c[1].to_ascii_lowercase()).collect()
    };
    let hb = handles(b);
    handles(a).iter().any(|h| hb.contains(h))
}

/// The masked account or card digits a text prints ("A/c XX7314", "**4821").
pub fn masked_digits(text: &str) -> Vec<String> {
    regex!(r"(?i)(?:x+|\*+)(\d{3,4})\b").captures_iter(text).map(|c| c[1].to_string()).collect()
}

/// Cash taken out at an ATM.
pub fn is_atm_text(text: &str) -> bool {
    // "ATM" alone is not enough: some banks' footers say "block your card via ATM / NetBanking".
    regex!(r"(?i)cash\s+withdrawal|\bwithdrawn\b.{0,40}\batm\b|\batm\b.{0,20}\b(wdl|withdrawal|withdrawn|cash)\b|\bat\s+(an?\s+)?atm\b|\bnwd\b")
        .is_match(text)
}

/// A payee that is a business, not a person who could owe you: "PRIYA DESIGN STUDIO", "ACME PVT LTD".
pub fn is_business_name(name: &str) -> bool {
    // Only words a person's name never carries: not "bank" or "payment" (a UPI payer string can
    // carry its bank's name), not "india", "global", "trust" or "co" (except as "& Co").
    regex!(r"(?i)\b(pvt|private\s+limited|ltd|limited|llp|inc|corp(oration)?|company|studios?|solutions|services|technologies|enterprises?|traders|trading|agency|consult(ing|ants)|designs?|labs|ventures|industries|software|infotech|associates|foundation|retail|insurance)\b|&\s*co\b")
        .is_match(name)
}

/// The bank a text names, for counting the texts the parser can't read by bank (the phone sends
/// only the text, not its sender). "Other" when it names none of these.
pub fn bank_named(text: &str) -> &'static str {
    const BANKS: &[(&str, &str)] = &[
        (r"(?i)\bhdfc\b", "HDFC"),
        (r"(?i)\bicici\b", "ICICI"),
        (r"(?i)\bsbi\b|state bank", "SBI"),
        (r"(?i)\baxis\b", "Axis"),
        (r"(?i)\bkotak\b", "Kotak"),
        (r"(?i)\bidfc\b", "IDFC First"),
        (r"(?i)\byes bank\b", "Yes Bank"),
        (r"(?i)\bindusind\b", "IndusInd"),
        (r"(?i)\b(bob|bank of baroda)\b", "Bank of Baroda"),
        (r"(?i)\b(pnb|punjab national)\b", "PNB"),
        (r"(?i)\bamex\b|american express", "Amex"),
    ];
    static RES: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    let res = RES.get_or_init(|| BANKS.iter().map(|(p, n)| (Regex::new(p).expect("bank pattern"), *n)).collect());
    res.iter().find(|(re, _)| re.is_match(text)).map_or("Other", |(_, n)| *n)
}

/// Money sent or received over UPI (person to person, usually).
pub fn is_upi_text(text: &str) -> bool {
    regex!(r"(?i)\bupi\b").is_match(text)
}

/// An OTP, a declined or failed payment, a due-date reminder or an advert: a bank text that is
/// known not to be a transaction, so there is nothing to keep or ask about.
pub fn is_not_a_transaction(text: &str) -> bool {
    let reject = regex!(
        r"(?i)\botp\b|one[\s-]?time[\s-]?password|verification code|\bwill be (debited|charged|deducted)|has requested|\brequest(ed)? (of|for)\b|\bdue (date|on|by)\b|minimum (amount )?due|\bpre-?approved\b|\bapply now\b"
    );
    // "offer" alone is advert copy that banks tack onto real alerts, so it only rejects a text
    // that does not also say a transaction was completed.
    let offer = regex!(r"(?i)\boffer\b");
    let completed = regex!(r"(?i)\b(debited|credited|spent|paid|withdrawn|received|deposited)\b");
    // A failed or declined payment is no transaction, unless the money moved anyway: "Rs 1,450 has
    // been debited ... but the transaction failed" (the debit is real, and its reversal is due), or
    // the reversal itself, "credited to A/c ... as reversal of failed txn". "If any amount is
    // debited" and "was not debited" say nothing moved.
    let failed = regex!(r"(?i)\bfailed\b|\bdeclined\b|\bunsuccessful\b");
    let moved = regex!(r"(?i)\b(has been|was)\s+(debited|credited)\b|\b(debited|credited)\s+(from|to|in|with)\b|\bamount debited\b");
    let not_moved = regex!(r"(?i)\bnot\s+(been\s+)?(debited|credited|deducted)\b|\bno amount\b");
    let money_moved = moved.is_match(text) && !not_moved.is_match(text);
    reject.is_match(text) || (offer.is_match(text) && !completed.is_match(text)) || (failed.is_match(text) && !money_moved)
}

/// Reads one alert. `None` when the text is not a completed transaction.
pub fn parse(raw: &str) -> Option<Alert> {
    let text = regex!(r"\s+").replace_all(raw, " ").trim().to_string();
    if text.is_empty() {
        return None;
    }
    if is_not_a_transaction(&text) {
        return None;
    }

    // Available balance / limit first, so their amounts aren't mistaken for the transaction.
    let avl = regex!(
        r"(?i)(?:avl\.?|available|avbl\.?|aval\.?)\s*(bal(?:ance)?|lmt|limit|cr\.? lmt|credit limit)\s*(?:is|:|-)?\s*(?:rs\.?|inr|₹)?\s*([0-9][0-9,]*(?:\.[0-9]{1,2})?)"
    );
    let mut balance = None;
    let mut limit = None;
    let mut skip_spans = Vec::new();
    for c in avl.captures_iter(&text) {
        let whole = c.get(0).expect("match");
        skip_spans.push(whole.range());
        let v = parse_amount(&c[2]);
        if c[1].to_ascii_lowercase().starts_with("bal") {
            balance = balance.or(v);
        } else {
            limit = limit.or(v);
        }
    }

    let amount_re = regex!(&format!("(?i){AMOUNT}"));
    let amount = amount_re
        .captures_iter(&text)
        .find(|c| {
            let r = c.get(0).expect("match").range();
            !skip_spans.iter().any(|s| s.contains(&r.start))
        })
        .and_then(|c| parse_amount(&c[1]))
        .or_else(|| {
            regex!(r"(?i)(?:debited|credited)\s+(?:by|for|with)\s+([0-9][0-9,]*(?:\.[0-9]{1,2})?)")
                .captures(&text)
                .and_then(|c| parse_amount(&c[1]))
        })?;
    if amount <= 0 {
        return None;
    }

    let debit = regex!(r"(?i)\b(debited|spent|sent|paid|withdrawn|withdrawal|purchase|txn of|transaction of|used)\b");
    let credit = regex!(r"(?i)\b(credited|received|deposited|refund(ed)?|reversed|reversal|cashback)\b");
    let first = |r: &Regex| r.find(&text).map(|m| m.start());
    let direction = match (first(debit), first(credit)) {
        (Some(d), Some(c)) => if d <= c { Direction::Debit } else { Direction::Credit },
        (Some(_), None) => Direction::Debit,
        (None, Some(_)) => Direction::Credit,
        (None, None) => return None,
    };

    let card_payment = direction == Direction::Credit
        && regex!(r"(?i)(payment|paid).{0,60}(towards|to|on|for) (your )?.{0,30}credit card|credit card.{0,40}payment.{0,20}received")
            .is_match(&text);

    let last4 = regex!(r"(?i)(?:\bx+|\*+|\bending\s+(?:in\s+)?|\bcard\s+(?:no\.?\s*)?|\ba/?c\s+(?:no\.?\s*)?)(\d{3,4})\b")
        .captures(&text)
        .map(|c| c[1].to_string());

    let reference = regex!(r"(?i)\b(?:upi\s*ref(?:\s*no)?|ref(?:\s*no)?|refno|rrn|upi)[\s:.#\-]*(\d{6,})")
        .captures(&text)
        .map(|c| c[1].to_string());

    Some(Alert {
        direction,
        amount_paise: amount,
        last4,
        merchant: if card_payment { None } else { find_merchant(&text, direction) },
        date: find_date(&text),
        time: find_time(&text),
        balance_paise: balance,
        available_limit_paise: limit,
        reference,
        card_payment,
    })
}

/// Lower-case letters and digits separated by single spaces: the form rules are matched on.
pub fn normalize(merchant: &str) -> String {
    merchant.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// The commute (O-5): a category of its own, so a spread "office travel" fixed payment is paid down
/// only by what is filed under it. Everyday spending otherwise, as `transport` is. Nothing files a
/// row here by itself: the payees below are only *suggested* (the Transactions page offers it, and
/// a tap remembers it for that payee's new rows); an older row is never moved into it by a re-check.
pub const OFFICE_TRAVEL: &str = "office_travel";

/// Payee words that suggest the commute: the metro, the suburban railway's UTS app, local trains and
/// city buses. Whole words only (Minor 6): "Metropolis" is not the metro.
pub const OFFICE_TRAVEL_WORDS: &[&str] = &["metro", "uts", "railway", "railways", "local train", "bus", "nmmt", "bmtc", "best bus", "tsrtc"];

/// Whether a payee reads as the commute (O-5): the Transactions page suggests "Office travel" for it.
/// Whole words only (Minor 6): "Mumbai Metro One" is the metro, "Metropolis labs" is not.
pub fn suggests_office_travel(merchant: &str) -> bool {
    let norm = normalize(&merchant.chars().take(MAX_MATCHED_CHARS).collect::<String>());
    let padded = format!(" {norm} ");
    OFFICE_TRAVEL_WORDS.iter().any(|p| padded.contains(&format!(" {p} ")))
}

const DEFAULT_RULES: &[(&str, &[&str])] = &[
    ("transfer", &["credit card", "cc payment", "cred club", "cred"]),
    ("food", &["swiggy", "zomato", "domino", "mcdonald", "kfc", "starbucks", "pizza", "burger", "cafe", "restaurant", "eatsure", "box8", "chaayos", "haldiram"]),
    ("groceries", &["blinkit", "zepto", "bigbasket", "instamart", "dmart", "jiomart", "grofers", "more retail", "nature s basket", "ratnadeep", "milkbasket", "kirana", "supermarket"]),
    ("shopping", &["amazon", "flipkart", "myntra", "ajio", "nykaa", "meesho", "croma", "reliance digital", "decathlon", "ikea", "tata cliq", "lenskart"]),
    ("transport", &["uber", "ola", "rapido", "namma yatri", "blusmart", "metro", "fastag", "redbus"]),
    ("fuel", &["petrol", "fuel", "hpcl", "bpcl", "iocl", "indian oil", "shell", "hp pay"]),
    ("bills", &["airtel", "jio", "vodafone", "bescom", "electricity", "tata power", "broadband", "act fibernet", "bbps", "recharge", "gas", "water", "insurance", "lic"]),
    ("entertainment", &["netflix", "spotify", "hotstar", "prime video", "bookmyshow", "pvr", "inox", "youtube", "apple com", "sonyliv", "zee5"]),
    ("health", &["pharmacy", "medical", "chemist", "apollo", "medplus", "1mg", "pharmeasy", "netmeds", "hospital", "clinic", "practo", "cult", "diagnostic"]),
    ("travel", &["makemytrip", "goibibo", "irctc", "indigo", "air india", "vistara", "akasa", "cleartrip", "yatra", "oyo", "airbnb", "ixigo"]),
    ("cash", &["atm", "cash withdrawal"]),
    ("emi", &["emi", "loan"]),
];

/// Small-merchant words (Indian shops, restaurants, clinics). Checked only after `DEFAULT_RULES`
/// finds nothing, so they never move a name that already has a category. A word also matches a
/// name the bank cut short: see `truncated_match`.
/// "fuel" and "petrol" are not repeated under transport: they already mean fuel in `DEFAULT_RULES`.
const SMALL_MERCHANT_RULES: &[(&str, &[&str])] = &[
    ("food", &["restaurant", "restauran", "hotel", "cafe", "bakery", "sweets", "dhaba", "biryani", "chai", "tea", "juice", "kitchen", "foods"]),
    ("groceries", &["kirana", "general store", "provision", "supermarket", "mart", "dairy", "vegetable", "fruits"]),
    ("health", &["medical", "medicals", "chemist", "pharma", "clinic", "hospital", "diagnostic", "dental"]),
    ("transport", &["auto", "garage", "motors", "service centre", "parking", "toll"]),
    ("shopping", &["fashion", "garments", "footwear", "electronics", "mobile", "textiles", "collection"]),
    ("bills", &["recharge", "broadband", "electricity"]),
];

/// Shortest bank-truncated fragment that counts as a match. Shorter ones would match common names.
const MIN_TRUNCATED: usize = 5;

/// True when the end of `norm` is a leading fragment of `pat`, starting at a word boundary:
/// "sparsh leela restaur" ends with "restaur", the start of "restauran". Only fragments of
/// `MIN_TRUNCATED` characters or more count, so "ravi kumar" does not match anything.
///
/// A tail longer than `pat` can't be a prefix of it, so only the last `pat.len()` bytes are looked
/// at: linear in the pattern, whatever the length of the payee.
fn truncated_match(norm: &str, pat: &str) -> bool {
    if norm.is_empty() {
        return false;
    }
    let from = norm.len().saturating_sub(pat.len());
    std::iter::once(0)
        .chain(norm.char_indices().filter(|&(i, c)| i + 1 >= from && c == ' ').map(|(i, _)| i + 1))
        .filter(|&start| start >= from && start < norm.len())
        .any(|start| {
            let tail = &norm[start..];
            tail.len() >= MIN_TRUNCATED && pat.starts_with(tail)
        })
}

/// Payee text beyond this many characters is never matched against rules: real narrations are far
/// shorter, and it keeps categorising cheap however long a pasted or uploaded line is.
const MAX_MATCHED_CHARS: usize = 200;

/// The category for a transaction, in this order: the user's own rule (an exact merchant key
/// first, then their longest matching pattern), the built-in merchant seed, then the keyword lists.
/// An explicit category on a row is never passed through here, so it always wins over all three.
pub fn categorize(merchant: Option<&str>, direction: Direction, card_payment: bool, user_rules: &[(String, String)]) -> String {
    if card_payment {
        return "transfer".into();
    }
    if let Some(m) = merchant {
        let m: String = m.chars().take(MAX_MATCHED_CHARS).collect();
        let norm = normalize(&m);
        let padded = format!(" {norm} ");
        let contains = |pat: &str| padded.contains(&format!(" {pat} ")) || (pat.len() >= 5 && norm.contains(pat));
        let key = crate::rules::merchant::merchant_key(&m);
        if let Some((_, cat)) = user_rules.iter().find(|(p, _)| !key.is_empty() && *p == key) {
            return cat.clone();
        }
        if let Some((_, cat)) = user_rules.iter().filter(|(p, _)| contains(p)).max_by_key(|(p, _)| p.len()) {
            return cat.clone();
        }
        if direction == Direction::Debit {
            if let Some(cat) = crate::rules::merchant::seed::category_for_key(&key) {
                return cat.into();
            }
            for (cat, pats) in DEFAULT_RULES {
                if pats.iter().any(|p| contains(p)) {
                    return (*cat).into();
                }
            }
            for (cat, pats) in SMALL_MERCHANT_RULES {
                if pats.iter().any(|p| contains(p) || truncated_match(&norm, p)) {
                    return (*cat).into();
                }
            }
        }
    }
    match direction {
        Direction::Credit => "income".into(),
        Direction::Debit => "uncategorized".into(),
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_text_is_counted_under_the_bank_it_names() {
        assert_eq!(bank_named("Rs 500 debited from HDFC Bank A/c XX1234"), "HDFC");
        assert_eq!(bank_named("Your State Bank of India a/c credited"), "SBI");
        assert_eq!(bank_named("Spent on your Amex card"), "Amex");
        assert_eq!(bank_named("Rs 200 sent via PhonePe"), "Other");
        assert_eq!(bank_named("PHDFC1 not a bank"), "Other", "a whole word, not part of one");
    }

    use super::*;
    use time::macros::date;

    #[test]
    fn debit_wording_says_card_bill_sip_or_atm() {
        let kind = debit_kind;
        assert_eq!(kind("Rs.12500.00 debited from a/c **4821 on 29-06-26 towards payment of HDFC Bank Credit Card XX9031"), Some("transfer"));
        assert_eq!(kind("INR 5,000.00 debited from A/c XX4821 to SBI CARDS AND PAYMENT SERVICES on 29-Jun-26"), Some("transfer"));
        assert_eq!(kind("Rs 10000.00 debited from A/c XX4821 on 01-06-26 ACH-DR ICCL MUTUAL FUND SIP"), Some("investments"));
        assert_eq!(kind("Rs.2000 withdrawn at ATM S1AW0123 from A/c XX4821 on 05-06-26"), Some("cash"));
        assert_eq!(kind("Rs.250 spent on HDFC Bank Card XX9031 at SWIGGY on 2026-06-05"), None);
        assert_eq!(kind("Rs.300 debited from A/c XX4821 to ZOMATO. Not you? Block your card via ATM/NetBanking"), None);
        assert_eq!(kind("Rs.1000 debited from A/c XX4821 on 05-06-26 ATM WDL S1AW0123"), Some("cash"));
    }

    #[test]
    fn business_names_are_not_people() {
        assert!(is_business_name("PRIYA DESIGN STUDIO"));
        assert!(is_business_name("Acme Pvt Ltd"));
        assert!(!is_business_name("RHEA KAPOOR"));
        assert!(!is_business_name("KARAN MEHTA"));
        assert!(is_business_name("SHARMA & CO"));
        assert!(!is_business_name("RAHUL SHARMA HDFC BANK"));
        assert!(!is_business_name("UPI PAYMENT RAHUL"));
        assert!(!is_business_name("JOY INDIA"));
    }

    /// The old, quadratic version: the reference the fast one must agree with.
    fn truncated_match_slow(norm: &str, pat: &str) -> bool {
        let words: Vec<&str> = norm.split(' ').collect();
        (0..words.len()).any(|i| {
            let tail = words[i..].join(" ");
            tail.len() >= MIN_TRUNCATED && pat.starts_with(&tail)
        })
    }

    #[test]
    fn truncated_match_agrees_with_the_slow_version() {
        let pats = ["restaurant", "general store", "service centre", "medicals", "kirana"];
        let norms = [
            "sparsh leela restaur", "restaur", "ravi kumar", "a b general sto", "general store", "x service cent",
            "medic", "medi", "", "kiran", "joe kiranaa", "x  restaurant", " restaurant", "restaurant ",
        ];
        for n in norms {
            for p in pats {
                assert_eq!(truncated_match(n, p), truncated_match_slow(n, p), "{n:?} vs {p:?}");
            }
        }
    }

    #[test]
    fn huge_payees_categorise_quickly() {
        let huge = "z ".repeat(1_000_000);
        let t = std::time::Instant::now();
        let _ = categorize(Some(&huge), Direction::Debit, false, &[]);
        assert!(truncated_match(&format!("{huge}restaur"), "restaurant"));
        assert!(t.elapsed() < std::time::Duration::from_millis(500), "{:?}", t.elapsed());
    }

    #[test]
    fn the_time_of_day_is_read_and_a_date_is_never_mistaken_for_one() {
        let t = |s: &str| find_time(s);
        assert_eq!(t("Spent Rs.20.00 On HDFC Bank Card 7420 At CHAIWALA On 2026-12-07:16:40:02 Not You?"), Some("16:40".into()));
        assert_eq!(t("Rs 2300.00 at LEOPOLD CAFE on 07-12-2026 19:52:12."), Some("19:52".into()));
        assert_eq!(t("Paid Rs 99 at 7:05 PM on 07/12/26"), Some("19:05".into()));
        assert_eq!(t("Paid Rs 99 at 12:30 am"), Some("00:30".into()));
        assert_eq!(t("Sent Rs.40.00 From HDFC Bank A/C *0750 To METRO On 07/12/26 Ref 430512300101"), None);
        assert_eq!(t("at 25:61"), None);
    }

    #[test]
    fn an_emi_booking_is_read_in_the_banks_different_wordings() {
        let a = parse_emi_booking("Dear Customer, your request to convert Rs 32,999.00 spent at CROMA RETAIL on HDFC Bank Credit Card 7420 into EMI of Rs 5,775.00 for 6 months has been processed. Interest 15% p.a. Processing fee Rs 199 + GST").unwrap();
        assert_eq!((a.principal_paise, a.monthly_paise, a.months, a.last4.as_deref(), a.merchant.as_deref()), (3_299_900, 577_500, 6, Some("7420"), Some("CROMA RETAIL")));
        let b = parse_emi_booking("Your EMI booking on HDFC Bank Credit Card XX7420 for Rs.32999 at Croma (Infiniti Retail) is successful. Tenure 6 months, EMI Rs.5775. Booking date 07/12/2026.").unwrap();
        assert_eq!((b.principal_paise, b.monthly_paise, b.months, b.last4.as_deref(), b.merchant.as_deref()), (3_299_900, 577_500, 6, Some("7420"), Some("Croma")));
        assert!(parse_emi_booking("Rs.5775.00 has been debited towards EMI on your HDFC Bank Credit Card 7420 on 07-12-26.").is_none());
        assert!(parse_emi_booking("Spent Rs.450.00 On HDFC Bank Card 1234 At SWIGGY On 2026-11-01:13:45:12").is_none());
    }

    #[test]
    fn a_wallets_own_texts_parse_with_no_digits() {
        // The wallet's own texts read like any account's: the money and "Available Balance", but no
        // digits (ingest finds the wallet by the name it is called, `accounts.text_names`).
        let fare = p("Rs.30.00 debited from your RWallet Account on Dec 15 2026 9:01AM . Available Balance Rs.221.88. Indian Railway");
        assert_eq!((fare.direction, fare.amount_paise, fare.balance_paise, fare.last4.as_deref()), (Direction::Debit, 3_000, Some(22_188), None));
        assert_eq!(fare.date, Some(time::macros::date!(2026 - 12 - 15)));
        let top_up = p("Rs.300.00 credited to your RWallet Account on Dec 08 2026 09:25AM . Available Balance Rs.300.53. Indian Railway");
        assert_eq!((top_up.direction, top_up.amount_paise, top_up.balance_paise, top_up.last4.as_deref()), (Direction::Credit, 30_000, Some(30_053), None));
        // Topping the wallet up from a bank account prints the account's digits.
        let from_bank = p("Rs.300.00 debited from A/c XX0750 on 08-12-26 to VPA indianrailways@sbi Indian Railways UTS");
        assert_eq!((from_bank.amount_paise, from_bank.last4.as_deref()), (30_000, Some("0750")));
    }

    #[test]
    fn a_numeric_date_wins_over_a_month_first_one_later_in_the_text() {
        let a = p("Rs.500.00 debited from A/c XX1234 on 08-12-26 to VPA shop@okaxis. Offer valid till Jan 05 2027");
        assert_eq!(a.date, Some(time::macros::date!(2026 - 12 - 08)));
    }

    fn p(s: &str) -> Alert {
        parse(s).unwrap_or_else(|| panic!("did not parse: {s}"))
    }

    #[test]
    fn hdfc_card_spend() {
        let a = p("Spent Rs.450.00 On HDFC Bank Card 1234 At SWIGGY On 2026-11-01:13:45:12 Not You? Call 18002586161/SMS BLOCK CC 1234 to 7308080808");
        assert_eq!(a.direction, Direction::Debit);
        assert_eq!(a.amount_paise, 45_000);
        assert_eq!(a.last4.as_deref(), Some("1234"));
        assert_eq!(a.merchant.as_deref(), Some("SWIGGY"));
        assert_eq!(a.date, Some(date!(2026 - 11 - 01)));
    }

    #[test]
    fn hdfc_upi_sent_multiline() {
        let a = p("Sent Rs.250.00\nFrom HDFC Bank A/C *1234\nTo RAJU STORE\nOn 01/11/26\nRef 430512345678\nNot You?\nCall 18002586161/SMS BLOCK UPI to 7308080808");
        assert_eq!((a.direction, a.amount_paise), (Direction::Debit, 25_000));
        assert_eq!(a.last4.as_deref(), Some("1234"));
        assert_eq!(a.merchant.as_deref(), Some("RAJU STORE"));
        assert_eq!(a.date, Some(date!(2026 - 11 - 01)));
        assert_eq!(a.reference.as_deref(), Some("430512345678"));
    }

    #[test]
    fn hdfc_vpa_debit() {
        let a = p("Rs.5000.00 debited from a/c **1234 on 01-11-26 to VPA swiggy.in@axisbank (UPI Ref No 430512345678). Not you? Call 18002586161");
        assert_eq!(a.amount_paise, 500_000);
        assert_eq!(a.merchant.as_deref(), Some("swiggy.in"));
        assert_eq!(categorize(a.merchant.as_deref(), a.direction, false, &[]), "food");
    }

    #[test]
    fn hdfc_salary_with_balance() {
        let a = p("Update! INR 1,00,000.00 deposited in HDFC Bank A/c XX1234 on 30-OCT-26 for NEFT Cr-ACME CORP PVT LTD. Avl bal INR 1,25,000.50. Cheque deposits in A/C are subject to clearing");
        assert_eq!((a.direction, a.amount_paise), (Direction::Credit, 10_000_000));
        assert_eq!(a.balance_paise, Some(12_500_050));
        assert_eq!(a.date, Some(date!(2026 - 10 - 30)));
        assert_eq!(a.last4.as_deref(), Some("1234"));
        assert_eq!(categorize(a.merchant.as_deref(), a.direction, false, &[]), "income");
    }

    #[test]
    fn kotak_sent_and_received() {
        let a = p("Sent Rs.120.00 from Kotak Bank AC X1234 to merchant.zepto@ybl on 01-11-26.UPI Ref 430512345678. Not you, https://kotak.com/KBANKT/Fraud");
        assert_eq!((a.direction, a.amount_paise), (Direction::Debit, 12_000));
        assert_eq!(a.merchant.as_deref(), Some("merchant.zepto"));
        assert_eq!(categorize(a.merchant.as_deref(), a.direction, false, &[]), "groceries");
        let b = p("Received Rs.500.00 in your Kotak Bank AC X1234 from friend@okaxis on 01-11-26.UPI Ref:430512345679.");
        assert_eq!((b.direction, b.amount_paise), (Direction::Credit, 50_000));
        assert_eq!(b.merchant.as_deref(), Some("friend"));
    }

    #[test]
    fn icici_card_with_limit() {
        let a = p("INR 1,299.00 spent using ICICI Bank Card XX1234 on 01-Nov-26 on AMAZON. Avl Limit: INR 98,701.00. If not you, call 1800 2662/SMS BLOCK 1234 to 9215676766");
        assert_eq!((a.direction, a.amount_paise), (Direction::Debit, 129_900));
        assert_eq!(a.available_limit_paise, Some(9_870_100));
        assert_eq!(a.balance_paise, None);
        assert_eq!(a.merchant.as_deref(), Some("AMAZON"));
        assert_eq!(a.date, Some(date!(2026 - 11 - 01)));
    }

    #[test]
    fn icici_account_debit() {
        let a = p("ICICI Bank Acct XX234 debited for Rs 500.00 on 01-Nov-26; ZOMATO credited. UPI:430512345678. Call 18002662 for dispute. SMS BLOCK 234 to 9215676766.");
        assert_eq!((a.direction, a.amount_paise), (Direction::Debit, 50_000));
        assert_eq!(a.last4.as_deref(), Some("234"));
        assert_eq!(a.merchant.as_deref(), Some("ZOMATO"));
    }

    #[test]
    fn sbi_formats() {
        let a = p("Dear UPI user A/C X1234 debited by 250.0 on date 01Nov26 trf to SWIGGY Refno 430512345678. If not u? call 1800111109. -SBI");
        assert_eq!((a.direction, a.amount_paise), (Direction::Debit, 25_000));
        assert_eq!(a.merchant.as_deref(), Some("SWIGGY"));
        assert_eq!(a.date, Some(date!(2026 - 11 - 01)));
        let b = p("Dear SBI User, your A/c X1234-credited by Rs.5000 on 01Nov26 transfer from JOHN DOE Ref No 430512345678 -SBI");
        assert_eq!((b.direction, b.amount_paise), (Direction::Credit, 500_000));
        assert_eq!(b.merchant.as_deref(), Some("JOHN DOE"));
    }

    #[test]
    fn axis_card() {
        let a = p("INR 750.00 spent on Axis Bank Card no. XX1234 at UBER INDIA on 01-11-26 10:22:11 IST. Avl Limit: INR 49,250.00. Not you? SMS BLOCK 1234 to 919951860002");
        assert_eq!(a.merchant.as_deref(), Some("UBER INDIA"));
        assert_eq!(categorize(a.merchant.as_deref(), a.direction, false, &[]), "transport");
        assert_eq!(a.last4.as_deref(), Some("1234"));
    }

    #[test]
    fn card_bill_payment_is_a_transfer() {
        let a = p("Payment of Rs 15,000.00 received towards your HDFC Bank Credit Card ending 1234 on 05-11-2026. Thank you.");
        assert_eq!(a.direction, Direction::Credit);
        assert!(a.card_payment);
        assert_eq!(categorize(a.merchant.as_deref(), a.direction, a.card_payment, &[]), "transfer");
        assert_eq!(a.last4.as_deref(), Some("1234"));
    }

    #[test]
    fn rejects_non_transactions() {
        for s in [
            "123456 is your OTP for txn of Rs 500.00 at AMAZON on HDFC Bank Card 1234. Valid for 10 mins.",
            "Get a pre-approved personal loan of Rs 5,00,000 at 10.5%. Apply now!",
            "Your HDFC Bank Credit Card 1234 statement: Total due Rs 12,000, minimum due Rs 600, due by 15-Nov-26",
            "abc@okicici has requested money of Rs 200 from you on Google Pay.",
            "Rs 499 will be debited from your account on 05-11-26 for Netflix mandate.",
            "Txn of Rs 2000 on card 1234 declined due to insufficient limit.",
            "Hello, how are you?",
            // A promotion with no completed transaction in it.
            "Special offer: use your card at partner stores this week and win rewards.",
        ] {
            assert!(parse(s).is_none(), "should reject: {s}");
        }
    }

    #[test]
    fn a_real_debit_is_not_dropped_because_the_bank_added_an_offer() {
        let a = parse("Rs 450.00 debited from A/c XX1234 on 12-11-26 to SWIGGY. Avl bal Rs 5,000.00. Check out our offer on personal loans.")
            .expect("a completed debit with an advert tacked on is still a debit");
        assert_eq!(a.amount_paise, 45_000);
        assert_eq!(a.direction, Direction::Debit);
        // Still refused when the same words come with a loan pitch rather than a transaction.
        assert!(parse("Pre-approved offer: loan of Rs 5,00,000, nothing debited. Apply now!").is_none());
        // A failed or declined payment stays refused even if it says "debited" somewhere.
        assert!(parse("Payment of Rs 450 failed. If any amount is debited it will be reversed in 3 days.").is_none());
    }

    #[test]
    fn amounts() {
        assert_eq!(parse_amount("1,00,000.5"), Some(10_000_050));
        assert_eq!(parse_amount("12"), Some(1200));
        assert_eq!(parse_amount("12.345"), Some(1234));
    }

    #[test]
    fn user_rules_win_and_longest_match_wins() {
        let rules = vec![("raju".to_string(), "groceries".to_string()), ("raju store".to_string(), "food".to_string())];
        assert_eq!(categorize(Some("RAJU STORE"), Direction::Debit, false, &rules), "food");
        assert_eq!(categorize(Some("Amazon Pay"), Direction::Debit, false, &[("amazon pay".into(), "bills".into())]), "bills");
        assert_eq!(categorize(Some("Unknown Shop"), Direction::Debit, false, &[]), "uncategorized");
        assert_eq!(categorize(Some("RAJU KIRANA STORE"), Direction::Debit, false, &[]), "groceries");
        assert_eq!(categorize(Some("sharma.medicals"), Direction::Debit, false, &[]), "health");
        // Short patterns only match whole words: "ola" must not match "Coca Cola".
        assert_eq!(categorize(Some("Coca Cola"), Direction::Debit, false, &[]), "uncategorized");
    }

    #[test]
    fn small_merchants_match_their_full_name_and_bank_truncations() {
        assert_eq!(categorize(Some("SPARSH LEELA RESTAUR"), Direction::Debit, false, &[]), "food");
        assert_eq!(categorize(Some("SAINATH AUTO GARAGE"), Direction::Debit, false, &[]), "transport");
        assert_eq!(categorize(Some("SHREE GENERAL STO"), Direction::Debit, false, &[]), "groceries");
        assert_eq!(categorize(Some("NEW MEDICALS"), Direction::Debit, false, &[]), "health");
        assert_eq!(categorize(Some("CITY HOSPITA"), Direction::Debit, false, &[]), "health");
        assert_eq!(categorize(Some("ABC DIAGNOSTI"), Direction::Debit, false, &[]), "health");
        assert_eq!(categorize(Some("FRESH SUPERMARK"), Direction::Debit, false, &[]), "groceries");
        assert_eq!(categorize(Some("RAJU MOBILES"), Direction::Debit, false, &[]), "shopping");
        assert_eq!(categorize(Some("MOBILE RECHARGE"), Direction::Debit, false, &[]), "bills");
        assert_eq!(categorize(Some("JIO MOBILE RECHARGE"), Direction::Debit, false, &[]), "bills");
    }

    #[test]
    fn google_india_stays_uncategorized() {
        // "india" is a prefix of "indian oil" in the fuel rules, so the truncation match must not reach them.
        assert_eq!(categorize(Some("GOOGLE INDIA"), Direction::Debit, false, &[]), "uncategorized");
        assert_eq!(categorize(Some("NATURE"), Direction::Debit, false, &[]), "uncategorized");
    }

    #[test]
    fn people_and_short_fragments_stay_uncategorized() {
        assert_eq!(categorize(Some("RAVI KUMAR"), Direction::Debit, false, &[]), "uncategorized");
        // Fragments shorter than the minimum, or words that only start like a keyword, do not match.
        assert_eq!(categorize(Some("CHAITANYA"), Direction::Debit, false, &[]), "uncategorized");
        assert_eq!(categorize(Some("MARTIN"), Direction::Debit, false, &[]), "uncategorized");
        assert_eq!(categorize(Some("RAVI KUMAR CHA"), Direction::Debit, false, &[]), "uncategorized");
    }

    #[test]
    fn existing_categories_win_over_small_merchant_words() {
        // "fuel" and "petrol" already mean fuel; transport must not take them.
        assert_eq!(categorize(Some("HPCL PETROL PUMP"), Direction::Debit, false, &[]), "fuel");
        assert_eq!(categorize(Some("IOCL FUEL STATION"), Direction::Debit, false, &[]), "fuel");
    }

    mod properties {
        use super::*;
        use proptest::prelude::*;

        proptest! {
            /// Any text at all, however odd, is either read as a transaction with a positive amount or left alone.
            #[test]
            fn parsing_never_panics_and_never_invents_an_empty_amount(text in ".{0,400}") {
                if let Some(a) = parse(&text) {
                    prop_assert!(a.amount_paise > 0);
                }
            }

            /// Real-looking alerts with random amounts come back with exactly that amount.
            #[test]
            fn a_debit_alert_returns_the_amount_it_names(rupees in 1i64..10_000_000, paise in 0i64..100) {
                let text = format!("Rs {rupees}.{paise:02} debited from A/c XX1234 on 12-11-26 to SOME SHOP. Ref 123456.");
                let a = parse(&text).expect("a plain debit parses");
                prop_assert_eq!(a.amount_paise, rupees * 100 + paise);
                prop_assert_eq!(a.direction, Direction::Debit);
            }
        }
    }
}
