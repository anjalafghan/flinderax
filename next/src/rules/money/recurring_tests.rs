use super::*;
use time::macros::date;

fn s(m: &str, on: Date, rupees: i64) -> Seen {
    Seen { merchant: m.into(), label: m.to_uppercase(), on, amount: rupees * 100, category: "bills".into(), card_id: None }
}

fn on_card(mut x: Seen, card: &str) -> Seen {
    x.card_id = Some(card.into());
    x
}

fn filed(mut x: Seen, category: &str) -> Seen {
    x.category = category.into();
    x
}

#[test]
fn monthly_needs_three_payments_a_month_apart() {
    let two = [s("netflix", date!(2026 - 09 - 05), 649), s("netflix", date!(2026 - 10 - 05), 649)];
    assert!(detect(&two, &[]).is_empty());
    let three = [two[0].clone(), two[1].clone(), s("netflix", date!(2026 - 11 - 04), 649)];
    let r = detect(&three, &[]);
    assert_eq!(r.len(), 1);
    assert_eq!((r[0].every, r[0].day, r[0].times, r[0].was_paise), (Every::Monthly, 4, 3, None));
    assert_eq!(r[0].note, "₹649 every month, seen 3 times");
}

#[test]
fn notices_a_price_rise() {
    let d = [s("netflix", date!(2026 - 08 - 05), 649), s("netflix", date!(2026 - 09 - 05), 649), s("netflix", date!(2026 - 10 - 05), 699)];
    let r = detect(&d, &[]);
    assert_eq!((r[0].amount_paise, r[0].was_paise), (69_900, Some(64_900)));
    assert_eq!(r[0].note, "₹699 every month, seen 3 times · went up from ₹649");
}

#[test]
fn a_big_rise_still_counts_as_the_same_bill() {
    let d = [s("netflix", date!(2026 - 08 - 05), 649), s("netflix", date!(2026 - 09 - 05), 649), s("netflix", date!(2026 - 10 - 05), 799)];
    assert_eq!(detect(&d, &[])[0].was_paise, Some(64_900));
}

#[test]
fn yearly_from_two_payments_a_year_apart() {
    let d = [s("airtel", date!(2025 - 11 - 02), 3_599), s("airtel", date!(2026 - 11 - 01), 3_599)];
    let r = detect(&d, &[]);
    assert_eq!((r[0].every, r[0].month), (Every::Yearly, Some(11)));
    assert_eq!(r[0].note, "₹3,599 every year in November, seen 2 times");
}

#[test]
fn irregular_or_known_payments_are_ignored() {
    let swiggy = [
        s("swiggy", date!(2026 - 09 - 01), 450),
        s("swiggy", date!(2026 - 09 - 09), 220),
        s("swiggy", date!(2026 - 10 - 20), 900),
        s("swiggy", date!(2026 - 11 - 02), 300),
    ];
    assert!(detect(&swiggy, &[]).is_empty());
    let gym = [s("cult fit", date!(2026 - 09 - 01), 1_500), s("cult fit", date!(2026 - 10 - 01), 1_500), s("cult fit", date!(2026 - 11 - 01), 1_500)];
    assert!(detect(&gym, &["cult".into()]).is_empty());
}

#[test]
fn a_top_up_in_the_same_month_does_not_break_the_chain() {
    let d = [
        s("jio", date!(2026 - 08 - 10), 299),
        s("jio", date!(2026 - 09 - 10), 299),
        s("jio", date!(2026 - 09 - 20), 49),
        s("jio", date!(2026 - 10 - 10), 299),
    ];
    let r = detect(&d, &[]);
    assert_eq!((r.len(), r[0].times), (1, 3));
}

#[test]
fn the_biggest_comes_first() {
    let mut d = Vec::new();
    for (m, rupees) in [("spotify", 119), ("netflix", 649)] {
        for on in [date!(2026 - 08 - 05), date!(2026 - 09 - 05), date!(2026 - 10 - 05)] {
            d.push(s(m, on, rupees));
        }
    }
    let r = detect(&d, &[]);
    assert_eq!(r.iter().map(|x| x.merchant.as_str()).collect::<Vec<_>>(), ["netflix", "spotify"]);
}

#[test]
fn the_fixed_payment_it_becomes() {
    let monthly = detect(&[s("netflix", date!(2026 - 08 - 31), 649), s("netflix", date!(2026 - 09 - 30), 649), s("netflix", date!(2026 - 10 - 31), 649)], &[]);
    let p = monthly[0].as_payment().expect("a bank debit can be added");
    assert_eq!((p.label.as_str(), p.amount_paise, p.day_of_month, p.frequency, p.due_month), ("NETFLIX", 64_900, 31, "monthly", None));
    assert_eq!((p.category.as_str(), p.bucket, p.card_id.as_deref()), ("bills", "needs", None));
    let yearly = detect(&[s("airtel", date!(2025 - 11 - 02), 3_599), s("airtel", date!(2026 - 11 - 01), 3_599)], &[]);
    let p = yearly[0].as_payment().expect("a bank debit can be added");
    assert_eq!((p.frequency, p.due_month, p.day_of_month), ("yearly", Some(11), 1));
}

#[test]
fn a_monthly_card_charge_becomes_a_payment_the_card_pays_in_the_debits_category() {
    let d: Vec<Seen> = [date!(2026 - 08 - 05), date!(2026 - 09 - 05), date!(2026 - 10 - 05)].into_iter().map(|on| on_card(filed(s("netflix", on, 649), "entertainment"), "visa")).collect();
    let r = detect(&d, &[]);
    assert_eq!((r[0].card_id.as_deref(), r[0].category.as_str(), r[0].by_hand.as_deref()), (Some("visa"), "entertainment", None));
    let p = r[0].as_payment().unwrap();
    assert_eq!((p.card_id.as_deref(), p.category.as_str(), p.bucket), (Some("visa"), "entertainment", "wants"));
}

#[test]
fn a_card_charge_once_a_year_or_on_mixed_cards_is_added_by_hand() {
    let yearly = [on_card(s("adobe", date!(2025 - 11 - 02), 5_000), "visa"), on_card(s("adobe", date!(2026 - 11 - 01), 5_000), "visa")];
    let r = detect(&yearly, &[]);
    assert_eq!(r[0].by_hand.as_deref(), Some("Charged to a card once a year: add it by hand under Fixed payments"));
    assert!(r[0].as_payment().is_none());
    let mixed = [on_card(s("gym", date!(2026 - 08 - 01), 1_500), "visa"), s("gym", date!(2026 - 09 - 01), 1_500), on_card(s("gym", date!(2026 - 10 - 01), 1_500), "amex")];
    let r = detect(&mixed, &[]);
    assert_eq!(r[0].by_hand.as_deref(), Some("Paid from more than one card or account: add it by hand under Fixed payments"));
    assert!(r[0].as_payment().is_none());
}

#[test]
fn an_unfiled_debit_falls_back_to_bills() {
    let d: Vec<Seen> = [date!(2026 - 08 - 05), date!(2026 - 09 - 05), date!(2026 - 10 - 05)].into_iter().map(|on| filed(s("hotstar", on, 299), "uncategorized")).collect();
    assert_eq!(detect(&d, &[])[0].category, "bills");
}

#[test]
fn a_bill_filed_bills_stays_a_need_and_only_the_fallback_is_a_want() {
    // Airtel, BESCOM, broadband: filed `bills` by the bank rules, so a need (S7-T4).
    let filed_bills: Vec<Seen> = [date!(2026 - 08 - 05), date!(2026 - 09 - 05), date!(2026 - 10 - 05)].into_iter().map(|on| s("airtel", on, 599)).collect();
    let p = detect(&filed_bills, &[])[0].as_payment().unwrap();
    assert_eq!((p.category.as_str(), p.bucket), ("bills", "needs"));
    // Nothing said what it is: filed under `bills` but offered as a want, as before.
    let unfiled: Vec<Seen> = [date!(2026 - 08 - 05), date!(2026 - 09 - 05), date!(2026 - 10 - 05)].into_iter().map(|on| filed(s("hotstar", on, 299), "uncategorized")).collect();
    let p = detect(&unfiled, &[])[0].as_payment().unwrap();
    assert_eq!((p.category.as_str(), p.bucket), ("bills", "wants"));
}

#[test]
fn savings_loans_and_transfers_are_never_subscriptions() {
    let months = [date!(2026 - 08 - 05), date!(2026 - 09 - 05), date!(2026 - 10 - 05)];
    for (m, cat) in [("zerodha", "investments"), ("hdfc loan", "emi"), ("phone", "emi_purchase"), ("self", "transfer")] {
        let d: Vec<Seen> = months.into_iter().map(|on| filed(s(m, on, 5_000), cat)).collect();
        assert!(detect(&d, &[]).is_empty(), "{cat}");
    }
    for m in ["groww sip", "kotak rd", "bajaj emi"] {
        let d: Vec<Seen> = months.into_iter().map(|on| s(m, on, 5_000)).collect();
        assert!(detect(&d, &[]).is_empty(), "{m}");
    }
}

#[test]
fn a_fixed_payment_hides_a_merchant_only_by_whole_words() {
    let months = [date!(2026 - 08 - 05), date!(2026 - 09 - 05), date!(2026 - 10 - 05)];
    let cardekho: Vec<Seen> = months.into_iter().map(|on| s("cardekho", on, 999)).collect();
    assert_eq!(detect(&cardekho, &["rd".into()]).len(), 1, "\"rd\" is not a word of cardekho");
    let gas: Vec<Seen> = months.into_iter().map(|on| s("indane gas", on, 999)).collect();
    assert!(detect(&gas, &["gas".into()]).is_empty());
}
