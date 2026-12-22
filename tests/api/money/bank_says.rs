//! An account whose bank reports to joy moves only on the bank's word (ruling
//! 2026-12-23-bank-says): pay is counted once it is there, a payment taken in parts or in bits is
//! taken once, and one not seen leaving stays held.

use axum::http::{Method, StatusCode};
use serde_json::{json, Value};
use time::{macros::datetime, OffsetDateTime};

use crate::common::{app_moving, Hands, Session, TestApp};

const PAY: i64 = 7_486_700;

struct Home {
    t: TestApp,
    hands: Hands,
    s: Session,
    account: String,
}

impl Home {
    /// ₹4,000 in HDFC on 28 Dec, pay on the 30th, a ₹25,000 SIP on the 10th and ₹1,000 of
    /// donations in bits; `fed` says whether the bank's texts reach joy.
    async fn new(name: &str, fed: bool) -> Home {
        let (t, hands) = app_moving(datetime!(2026-12-28 04:30:00 UTC)).await;
        let s = hands.sign_up_real(&t, name).await;
        let account = format!("{name}-h");
        let u = &s.user_id;
        t.exec(&format!(
            "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, balance_as_of, balance_source, last_4_digits) VALUES
             ('{account}', '{u}', 'HDFC', 'bank', 400000, 400000, 'spending', '2026-12-27T04:00:00Z', 'typed', '1234'),
             ('{name}-k', '{u}', 'Kotak', 'bank', 5000000, 5000000, 'reserve', '2026-12-27T04:00:00Z', 'typed', '9876')"
        ))
        .await;
        t.exec(&format!("INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at) VALUES ('{name}-i', '{u}', 'Salary', {PAY}, 30, '{account}', '2026-01-01T00:00:00Z')")).await;
        t.exec(&format!(
            "INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, account_id, category, bucket, spread, created_at) VALUES
             ('{name}-sip', '{u}', 'SIP', 2500000, 10, '{account}', 'bills', 'savings', 0, '2026-01-01T00:00:00Z'),
             ('{name}-don', '{u}', 'Donation', 100000, 1, '{account}', 'donation', 'needs', 1, '2026-01-01T00:00:00Z')"
        ))
        .await;
        let home = Home { t, hands, s, account };
        if fed {
            home.sent(100, "TEA STALL", "28/12/26", 1).await;
        }
        home
    }

    async fn at(&self, now: OffsetDateTime) -> Value {
        self.hands.set(Some(now));
        let r = self.t.call(Method::GET, "/api/dashboard/summary", &[("authorization", &self.s.bearer())], None).await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.text);
        r.json
    }

    async fn text(&self, text: String) {
        let r = self.t.call(Method::POST, "/api/ingest/parse", &[("authorization", &self.s.bearer())], Some(json!({ "text": text }))).await;
        assert_eq!(r.json["status"], "created", "{text}: {}", r.text);
    }

    async fn sent(&self, rupees: i64, to: &str, on: &str, n: i64) {
        self.text(format!("Sent Rs.{rupees}.00 From HDFC Bank A/C *1234 To {to} On {on} Ref {} Not You?", 612_345_678_000 + n)).await;
    }

    async fn balance(&self) -> i64 {
        self.t.scalar(&format!("SELECT balance_paise FROM accounts WHERE account_id = '{}'", self.account)).await
    }

    fn fixed<'a>(p: &'a Value, label: &str) -> &'a Value {
        p["fixed"].as_array().unwrap().iter().find(|f| f["label"] == label).unwrap()
    }
}

#[tokio::test]
async fn pay_is_counted_when_the_bank_shows_it() {
    let h = Home::new("bs1", true).await;
    let p = h.at(datetime!(2026-12-31 04:30:00 UTC)).await;
    assert_eq!(h.balance().await, 390_000, "no pay yet, none counted");
    assert_eq!(p["safe_to_spend"]["paise"], 0);
    let waiting = "Your pay of ₹74,867 hasn't shown up in HDFC yet, so none of it is counted. Once it lands, paste the bank's text or set the balance";
    assert_eq!(p["pay_waiting_text"], waiting);
    assert_eq!(p["actions"][0]["text"], waiting);
    assert!(!p["actions"].to_string().contains("leaves it before"), "money on its way is not asked for from savings: {}", p["actions"]);
    // A bonus month: what came is what counts, once.
    h.hands.set(Some(datetime!(2027-01-02 04:30:00 UTC)));
    h.text("Credit Alert! Rs.91443.00 credited to HDFC Bank A/c XX1234 on 02-01-27 from VPA office@bank (UPI 612345679999)".into()).await;
    let p = h.at(datetime!(2027-01-02 05:30:00 UTC)).await;
    assert_eq!(h.balance().await, 390_000 + 9_144_300);
    assert!(p["pay_waiting_text"].is_null() && p["safe_to_spend"]["paise"].as_i64().unwrap() > 0, "{}", p["safe_to_spend"]);
}

#[tokio::test]
async fn a_sip_in_three_debits_and_donations_in_bits_are_taken_once() {
    let h = Home::new("bs2", true).await;
    h.hands.set(Some(datetime!(2026-12-30 04:30:00 UTC)));
    h.text("Credit Alert! Rs.74867.00 credited to HDFC Bank A/c XX1234 on 30-12-26 from VPA office@bank (UPI 612345679998)".into()).await;
    let p = h.at(datetime!(2027-01-12 04:30:00 UTC)).await;
    let sip = Home::fixed(&p, "SIP");
    assert_eq!((sip["left_paise"].as_i64(), sip["day_passed"].as_bool()), (Some(2_500_000), Some(false)), "not seen leaving: still held");
    for (n, rupees) in [(11, 8_000), (12, 8_000), (13, 9_000)] {
        h.sent(rupees, "BD-MF UTILITIES LUMP", "11/01/27", n).await;
    }
    t_file(&h, "investments", "BD-MF%").await;
    h.sent(75, "KETTO", "11/01/27", 14).await;
    t_file(&h, "donation", "KETTO%").await;
    let p = h.at(datetime!(2027-01-13 04:30:00 UTC)).await;
    assert_eq!(h.balance().await, 390_000 + PAY - 2_500_000 - 7_500, "each rupee once");
    assert_eq!(Home::fixed(&p, "SIP")["left_paise"], 0);
    assert_eq!(Home::fixed(&p, "Donation")["left_paise"], 92_500);
}

async fn t_file(h: &Home, category: &str, like: &str) {
    h.t.exec(&format!("UPDATE transactions SET category = '{category}' WHERE user_id = '{}' AND merchant LIKE '{like}'", h.s.user_id)).await;
}

#[tokio::test]
async fn a_payment_seen_on_its_day_is_not_held_as_well() {
    let h = Home::new("bs3", true).await;
    h.hands.set(Some(datetime!(2026-12-30 04:30:00 UTC)));
    h.text("Credit Alert! Rs.74867.00 credited to HDFC Bank A/c XX1234 on 30-12-26 from VPA office@bank (UPI 612345679997)".into()).await;
    h.hands.set(Some(datetime!(2027-01-10 04:30:00 UTC)));
    h.sent(25_000, "BD-MF UTILITIES LUMP", "10/01/27", 21).await;
    t_file(&h, "investments", "BD-MF%").await;
    let p = h.at(datetime!(2027-01-10 05:30:00 UTC)).await;
    assert_eq!(Home::fixed(&p, "SIP")["left_paise"], 0);
}

#[tokio::test]
async fn an_account_no_bank_reports_for_still_follows_the_calendar() {
    let h = Home::new("bs4", false).await;
    let p = h.at(datetime!(2026-12-31 04:30:00 UTC)).await;
    assert_eq!(h.balance().await, 400_000 + PAY);
    assert!(p["pay_waiting_text"].is_null());
}
