use super::*;
use crate::rules::alerts;

const GOLDEN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/rules/classify_golden.json");

/// Statement narrations: the narration parser's own cases, the card and bill wordings the import
/// reads, and the lookalikes that must not be read as them.
const NARRATIONS: &[&str] = &[
    "UPI-RAVI KUMAR-RAVIK123@OKAXIS-SBIN0001234-612345678901-PAID VIA CRED",
    "UPI-PRIYA SHARMA-98XXXXXX12@YESCRED-KKBK0001234-612345678904-PAID VIA CRED",
    "UPI-RAVI KUMAR-*********K123@OKAXIS-SBIN0001234-612345678907-PAID VIA CRED",
    "UPI-   ravi    kumar -RAVIK123@OKAXIS-SBIN0001234-612345678901-PAID VIA CRED",
    "UPI-ACME-1-PAID VIA CRE(VALUE DATE: 02-09-2026)",
    "UPI-ACME-1-PAID VIA CRED (Value Date: 12-01-2026) ",
    "UPI-ACME-1-PAID VIA CREDIT",
    "UPI-A B-AB@YESCRED-KKBK0001234-612345678950-CREDUSER",
    "UPI-A B-AB@PTYES-KKBK0001234-612345678951-SENT USING PAYTM U",
    "UPI-A B-AB@OKICICI-KKBK0001234-612345678952-SENT VIA JUPITER",
    "UPI-A B-AB@OKICICI-KKBK0001234-612345678953-PAID VIA SUPERMONE",
    "UPI-A B-AB@OKICICI-KKBK0001234-612345678954-PAYMENT FROM AIRTE",
    "UPI-AMAZON-AMAZON@AXISBANK-UTIB0000114-612345678910-REFUND",
    "UPI-ASHA STORES-Q123456789@YBL-YESB0YBLUPI-612345678902-UPI",
    "UPI-CREDPAYSWIGGY1-CREDPAY.SWIGGY1@AXISB-UTIB0000114-612345678903-PAYMENT ON CRED",
    "UPI-HELPFUND ONLINE VENTURE-PAYTM-1234567@PAYTM-YESB0PTMUPI-612345678906-OIDORD1234567890",
    "UPI-MUKESHKUMAR SAW-***********99-3@OKICICI-IBKL0000190-670323015251-CAB RIDE TO METRO",
    "UPI-RAVI KUMAR-RAVIK123@OKAXIS-SBIN0001234-612345678901-PAYMENT FROM PHONE",
    "UPI-STREAMCO-STREAMCO@YBL-YESB0YBLUPI-612345678905-SUBSCRIPTION DEBIT",
    "UPI-WASHING CENTRE-******2668@YBL-YESB0YBLUPI-670226754612-CAR CLEANING",
    "UPI/CRED CLUB/648011099143/PAY",
    "UPI/RAVI KUMAR/HDFC/612345678901/PAY",
    "UPI/RAVI VERMA/HDFC/666017111111",
    "ACH D- BD-MF UTILITIES LUMP-TJAC12345678",
    "ACH C-SAMPLE CORP-SC123456789",
    "NEFT CR-KKBK0001234-PRIYA SHARMA-SAMPLE",
    "IMPS-612345678908-PRIYA SHARMA-KKBK-XXXXXXX1234-SELF",
    "IMPS-612345678908-RAVI KUMAR-KKBK-XXXXXXX1234-SELF",
    "SENTIMPS629422884087ASHA SHARMA",
    "RTGS-SBIN0005678-ASHA STORES",
    "SALARYFORTHEMONTHOFOCT2026",
    "INTEREST PAID TILL 30-SEP-2026",
    "INT.PD:3745695470:01-04-2026 TO 30-06-2026",
    "IB FD PREMAT CLOSURE 50012345678901",
    "TD PREMAT PROCEEDS OF 37500000",
    "TRF FROM FD 99",
    "RD CLOSURE 123",
    "DEBIT CARD ANNUAL FEE",
    "DEBIT CARD ISSUANCE FEE",
    "ATM CASH WDL 0001 MAIN ROAD",
    "ATW-412345XXXX1234-MAIN ROAD",
    "NWD-412345XXXX1234",
    "50100123456789-TPT-RENT",
    "POS 412345 AMAZON",
    "CRED CLUB PAYMENT",
    "BILLDESK HDFC CREDIT CARD",
    "BILLDESK CARD PAYMENT",
    "SBI CARDS AND PAYMENT SERVICES",
    "HDFC CARDS",
    "CC PAYMENT 4821",
    "PAYMENT RECEIVED - THANK YOU",
    "BBPS PAYMENT",
    "REVERSAL OF FEE",
    "CASHBACK",
    "AMAZON SUPINSTORE",
    "UPI-SELF CARE CLINIC-SC@YBL-YESB0YBLUPI-612345678911-PAY",
    "NEFT DR-HDFC0001234-SELF-INTEREST",
];

/// The holder the fixtures go by (invented, as every name in them).
fn holders() -> Vec<String> {
    vec!["PRIYA SHARMA".to_string()]
}

/// Every SMS fixture text (the regression net and the per-bank goldens).
fn sms_texts() -> Vec<&'static str> {
    let mut texts: Vec<&'static str> = include_str!("../../tests/fixtures/sms/messages.txt")
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.splitn(4, '|').nth(3).unwrap())
        .collect();
    for body in [
        include_str!("../../tests/fixtures/sms/banks/hdfc.txt"),
        include_str!("../../tests/fixtures/sms/banks/icici.txt"),
        include_str!("../../tests/fixtures/sms/banks/sbi.txt"),
        include_str!("../../tests/fixtures/sms/banks/axis.txt"),
        include_str!("../../tests/fixtures/sms/banks/kotak.txt"),
    ] {
        texts.extend(body.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(|l| l.splitn(6, '|').nth(5).unwrap().trim()));
    }
    texts
}

/// One case of the snapshot.
struct Case {
    what: String,
    structure: Structure,
}

fn rail_name(r: Option<Rail>) -> &'static str {
    r.map_or("-", Rail::as_str)
}

fn line(c: &Case) -> String {
    let s = &c.structure;
    format!("{} => rail {} category {} refund {} own_name {}", c.what, rail_name(s.rail), s.category.unwrap_or("-"), s.refund, s.own_name)
}

/// Every fixture through [`structure`]: SMS texts as their parse reads them (direction and payee;
/// one that does not parse both ways, with no payee), narrations in both directions, on a bank
/// account and on a card.
fn cases() -> Vec<Case> {
    let names = holders();
    let owner = Owner { holder_names: &names };
    let mut out = Vec::new();
    for text in sms_texts() {
        let reads: Vec<(Direction, Option<String>)> = match alerts::parse(text) {
            Some(a) => vec![(a.direction, a.merchant)],
            None => vec![(Direction::Debit, None), (Direction::Credit, None)],
        };
        for (direction, merchant) in reads {
            let input = Input { text, direction, on_card: false, wording: Wording::Alert { merchant: merchant.as_deref() }, owner: &owner };
            out.push(Case { what: format!("sms {} {:?} | {}", direction.as_str(), merchant, text.replace('\n', " ")), structure: structure(&input) });
        }
    }
    for text in NARRATIONS {
        let parts = narration::parse(text);
        for direction in [Direction::Debit, Direction::Credit] {
            for on_card in [false, true] {
                let input = Input { text, direction, on_card, wording: Wording::Statement { parts: &parts }, owner: &owner };
                out.push(Case { what: format!("stmt {} card {on_card} | {text}", direction.as_str()), structure: structure(&input) });
            }
        }
    }
    out
}

/// What the old classifiers said for each fixture: the pieces `category_of` and
/// `statement_structure` used, and the raw-text readers of money code (`Row::atm`,
/// `Row::says_self`, the INTEREST grep, `income::is_card_payment_credit`).
mod old {
    pub fn says_self(text: &str) -> bool {
        text.to_ascii_uppercase().split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w == "SELF")
    }

    pub fn interest(text: &str) -> bool {
        text.to_ascii_uppercase().contains("INTEREST")
    }
}

#[test]
fn the_new_classifier_agrees_with_the_old_ones_on_every_fixture() {
    let names = holders();
    let owner = Owner { holder_names: &names };
    let mut checked = 0;
    for text in sms_texts() {
        let reads: Vec<(Direction, Option<String>)> = match alerts::parse(text) {
            Some(a) => vec![(a.direction, a.merchant)],
            None => vec![(Direction::Debit, None), (Direction::Credit, None)],
        };
        for (direction, merchant) in reads {
            let s = structure(&Input { text, direction, on_card: false, wording: Wording::Alert { merchant: merchant.as_deref() }, owner: &owner });
            let debit = direction == Direction::Debit;
            let old_category = if !debit {
                None
            } else if merchant.is_none() {
                alerts::charge_category(text).or_else(|| alerts::debit_kind(text))
            } else {
                alerts::debit_kind(text)
            };
            assert_eq!(s.category, old_category, "{text}");
            assert_eq!(s.refund, alerts::is_refund_text(text), "{text}");
            let own = merchant.as_deref().is_some_and(|p| names.iter().any(|h| narration::same_person(p, h)));
            assert_eq!(s.own_name, own, "{text}");
            assert_readers_agree(direction, s.rail, text, merchant.as_deref());
            assert_eq!(pays_card_bill(text), crate::rules::ingest::is_card_bill_payment(text) || alerts::debit_kind(text) == Some("transfer"), "{text}");
            checked += 1;
        }
    }
    for text in NARRATIONS {
        let parts = narration::parse(text);
        for direction in [Direction::Debit, Direction::Credit] {
            for on_card in [false, true] {
                let s = structure(&Input { text, direction, on_card, wording: Wording::Statement { parts: &parts }, owner: &owner });
                let credit = direction == Direction::Credit;
                assert_eq!(s.category, crate::rules::ingest::statement_structure(text, credit, on_card, &parts, &owner), "{text} {direction:?} {on_card}");
                assert_readers_agree(direction, s.rail, text, parts.payee.as_deref());
                checked += 1;
            }
        }
        assert_eq!(pays_card_bill(text), crate::rules::ingest::is_card_bill_payment(text) || alerts::debit_kind(text) == Some("transfer"), "{text}");
    }
    assert!(checked > 100, "only {checked} cases");
}

/// Each money-code reader gives the same answer from the rail as it did from the raw text, for the
/// rows it is asked of.
fn assert_readers_agree(direction: Direction, rail: Option<Rail>, text: &str, merchant: Option<&str>) {
    let debit = direction == Direction::Debit;
    let atm = rail == Some(Rail::Atm);
    if debit {
        // `Row::atm`, `atm_wallet_of`: only of debits.
        assert_eq!(atm, alerts::is_atm_text(text), "atm: {text}");
        // `Row::could_be_transfer_out`: not cash, own money, and SELF or filed as a transfer.
        for category in ["transfer", "uncategorized", "food", "refund"] {
            let old = !alerts::is_atm_text(text) && (category != "refund" && !old::interest(text)) && (old::says_self(text) || matches!(category, "transfer" | "uncategorized"));
            let new = !atm && category != "refund" && rail != Some(Rail::Interest) && (rail == Some(Rail::SelfTransfer) || matches!(category, "transfer" | "uncategorized"));
            assert_eq!(new, old, "transfer out ({category}): {text}");
        }
    } else {
        // `could_be_own_money` of credits.
        assert_eq!(rail == Some(Rail::Interest), old::interest(text), "interest: {text}");
        // CRED pass-through credits.
        assert_eq!(rail == Some(Rail::CredPassThrough), crate::rules::money::income::is_card_payment_credit("credit", merchant, Some(text)), "cred: {text}");
    }
}

#[test]
fn every_fixture_reads_as_pinned() {
    let now: String = cases().iter().map(|c| line(c) + "\n").collect();
    if std::env::var("UPDATE_GOLDEN").is_ok() {
        std::fs::write(GOLDEN, &now).unwrap();
        return;
    }
    let pinned = std::fs::read_to_string(GOLDEN).expect("run once with UPDATE_GOLDEN=1 to create the snapshot");
    assert!(now == pinned, "the classifier's answers changed; if on purpose, rerun with UPDATE_GOLDEN=1");
}

#[test]
fn rails_read_back_their_stored_values() {
    for r in Rail::ALL {
        assert_eq!(Rail::parse(Some(r.as_str())), Some(r));
    }
    assert_eq!(Rail::parse(None), None);
    assert_eq!(Rail::parse(Some("upi")), None);
}

#[test]
fn the_rail_order_keeps_each_reader_right() {
    let d = Direction::Debit;
    let c = Direction::Credit;
    assert_eq!(rail_of(d, Some("Rs.2000 withdrawn at ATM S1AW0123 from A/c XX4821"), None), Some(Rail::Atm));
    // A credit is never cash out of an ATM.
    assert_eq!(rail_of(c, Some("Rs.2000 withdrawn at ATM S1AW0123 from A/c XX4821"), None), None);
    assert_eq!(rail_of(c, Some("Interest credited to a/c XX12"), None), Some(Rail::Interest));
    assert_eq!(rail_of(c, Some("Rs 5000 credited to a/c XX12"), None), None);
    assert_eq!(rail_of(c, None, Some("ACME PAID VIA CRE")), Some(Rail::CredPassThrough));
    assert_eq!(rail_of(c, Some("UPI-X-…-PAID VIA CRED  "), None), Some(Rail::CredPassThrough));
    assert_eq!(rail_of(d, Some("UPI-X-…-PAID VIA CRED"), None), None, "a debit is never a CRED credit");
    assert_eq!(rail_of(c, Some("PAID VIA CRED REFUND OF ORDER"), None), None);
    assert_eq!(rail_of(d, Some("IMPS-612345678908-RAVI KUMAR-KKBK-XXXXXXX1234-SELF"), None), Some(Rail::SelfTransfer));
    assert_eq!(rail_of(d, Some("SELFCARE CLINIC"), None), None, "a whole word");
    assert_eq!(rail_of(d, None, None), None);
}

#[test]
fn a_bank_debit_says_card_bill_sip_or_atm() {
    let names = holders();
    let owner = Owner { holder_names: &names };
    let kind = |text: &str, merchant: Option<&str>| structure(&Input { text, direction: Direction::Debit, on_card: false, wording: Wording::Alert { merchant }, owner: &owner }).category;
    let m = Some("SOMEONE");
    assert_eq!(kind("Rs.12500.00 debited from a/c **4821 on 29-06-26 towards payment of HDFC Bank Credit Card XX9031", m), Some("transfer"));
    assert_eq!(kind("INR 5,000.00 debited from A/c XX4821 to SBI CARDS AND PAYMENT SERVICES on 29-Jun-26", m), Some("transfer"));
    assert_eq!(kind("Rs 10000.00 debited from A/c XX4821 on 01-06-26 ACH-DR ICCL MUTUAL FUND SIP", m), Some("investments"));
    assert_eq!(kind("Rs.2000 withdrawn at ATM S1AW0123 from A/c XX4821 on 05-06-26", m), Some("cash"));
    assert_eq!(kind("Rs.250 spent on HDFC Bank Card XX9031 at SWIGGY on 2026-06-05", m), None);
    assert_eq!(kind("Rs.300 debited from A/c XX4821 to ZOMATO. Not you? Block your card via ATM/NetBanking", m), None);
    assert_eq!(kind("Rs.1000 debited from A/c XX4821 on 05-06-26 ATM WDL S1AW0123", m), Some("cash"));
    // With no payee, a card's own charge first.
    assert_eq!(kind("Rs 590 debited towards annual fee incl GST on your card XX9031", None), Some("fees"));
    assert_eq!(kind("EMI of Rs 2,000 debited from card XX9031", None), Some("emi"));
}

/// The migration's fill (`20270101000030_transaction_rail.sql`) spells [`rail_of`] in SQL for the
/// rows stored before it: on every fixture, as a text and as a payee, both directions, they agree.
#[tokio::test]
async fn the_migration_fill_agrees_with_rail_of_on_every_fixture() {
    let dir = std::env::temp_dir().join(format!("joy-next-rail-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let options = sqlx::sqlite::SqliteConnectOptions::new().filename(dir.join("t.db")).create_if_missing(true);
    let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect_with(options).await.unwrap();
    sqlx::migrate!().run_to(20270101000018, &pool).await.unwrap();
    sqlx::query("INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')").execute(&pool).await.unwrap();
    let mut texts: Vec<&str> = sms_texts();
    texts.extend(NARRATIONS);
    texts.extend(["Rs 500 withdrawn  from ATM", "cash   withdrawal", "Block your card via ATM / NetBanking", "Interest credited", "to SELF", "paid at an ATM", "x NWD-1"]);
    let mut n = 0;
    for t in &texts {
        for d in ["debit", "credit"] {
            for (raw, merchant) in [(Some(*t), None), (None, Some(*t))] {
                n += 1;
                sqlx::query("INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, source, dedupe_key, raw_text, merchant) VALUES (?, 'u', '2026-12-01', ?, 1, 'sms', ?, ?, ?)")
                    .bind(format!("t{n}"))
                    .bind(d)
                    .bind(format!("k{n}"))
                    .bind(raw)
                    .bind(merchant)
                    .execute(&pool)
                    .await
                    .unwrap();
            }
        }
    }
    sqlx::migrate!().run(&pool).await.unwrap();
    type Stored = (String, Option<String>, Option<String>, Option<String>);
    let rows: Vec<Stored> =
        sqlx::query_as("SELECT direction, raw_text, merchant, rail FROM transactions").fetch_all(&pool).await.unwrap();
    assert_eq!(rows.len(), n);
    let mut each = std::collections::HashSet::new();
    for (d, raw, merchant, stored) in &rows {
        let want = rail_of(if d == "credit" { Direction::Credit } else { Direction::Debit }, raw.as_deref(), merchant.as_deref());
        assert_eq!(Rail::parse(stored.as_deref()), want, "{d} {raw:?} {merchant:?}");
        each.insert(want);
    }
    assert_eq!(each.len(), Rail::ALL.len() + 1, "every rail, and none, is among the fixtures");
    pool.close().await;
    std::fs::remove_dir_all(dir).unwrap();
}
