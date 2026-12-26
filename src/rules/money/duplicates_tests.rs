use super::*;

fn pay(id: &str, name: &str, rupees: i64) -> Record {
    Record::new(RecordKind::Payment, id, name, rupees * 100)
}
fn emi(id: &str, name: &str, rupees: i64) -> Record {
    Record { emi_on: Some("Main Card".into()), ..pay(id, name, rupees) }
}
fn goal(id: &str, name: &str, rupees: i64) -> Record {
    Record::new(RecordKind::Goal, id, name, rupees * 100)
}

#[test]
fn an_emi_on_a_card_typed_in_again_as_a_fixed_payment_is_one_thing() {
    let on_card = emi("e", "AC", 3_815);
    assert!(same_thing(&pay("p", "AC EMI", 3_815), &on_card), "the same name");
    assert!(same_thing(&pay("p", "AC EMI", 3_900), &on_card), "the same name, the amount mistyped");
    assert!(same_thing(&pay("p", "Air conditioner", 3_815), &on_card), "another name, the EMI's amount");
    assert!(!same_thing(&pay("p", "Internet", 750), &on_card));
    assert!(!same_thing(&emi("f", "Phone", 3_815), &on_card), "two EMIs of one amount are two");
    assert!(!same_thing(&on_card, &on_card), "never itself");
    assert_eq!(refusal(&on_card), "This looks like the EMI “AC” on Main Card, ₹3,815 a month, which is already here. Adding both would count it twice.");
}

#[test]
fn payments_are_one_by_name_or_by_amount_and_a_like_name() {
    assert!(same_thing(&pay("a", "Rent", 20_000), &pay("b", " rent ", 22_000)));
    assert!(same_thing(&pay("a", "Claude", 2_000), &pay("b", "claude subscription", 2_000)));
    assert!(!same_thing(&pay("a", "Claude", 2_000), &pay("b", "claude subscription", 24_000)));
    assert!(!same_thing(&pay("a", "Phone bill", 4_000), &pay("b", "Donation", 4_000)), "one amount, two things");
}

#[test]
fn a_payment_that_ended_before_the_other_starts_is_no_duplicate() {
    let old = Record { months: (None, Some(100)), ..pay("a", "Rent", 20_000) };
    let new = Record { months: (Some(101), None), ..pay("b", "Rent", 22_000) };
    assert!(!same_thing(&old, &new) && !same_thing(&new, &old));
    assert!(same_thing(&old, &Record { months: (Some(100), None), ..new }));
}

#[test]
fn a_goal_for_what_a_fixed_payment_already_pays_is_a_duplicate() {
    assert!(same_thing(&goal("g", "Claude subscription", 24_000), &pay("p", "claude subscription", 24_000)));
    assert!(same_thing(&goal("g", "Perfume", 4_000), &goal("h", "perfume", 5_000)));
    assert!(!same_thing(&goal("g", "new bag", 4_000), &goal("h", "Fan", 4_000)));
    assert!(!same_thing(&goal("g", "Emergency fund", 100_000), &goal("h", "savings backup", 100_000)));
}

#[test]
fn accounts_and_cards_are_one_by_name_or_last_digits() {
    let acc = |id: &str, name: &str, d: &str| Record { digits: Some(d.into()), ..Record::new(RecordKind::Account, id, name, 0) };
    assert!(same_thing(&acc("a", "HDFC savings", "0750"), &acc("b", "Salary", "0750")));
    assert!(same_thing(&acc("a", "HDFC savings", "0750, 4321"), &acc("b", "Salary", "4321")));
    assert!(!same_thing(&acc("a", "HDFC savings", "0750"), &acc("b", "HDFC savings for iPhone", "")));
    let card = Record { kind: RecordKind::Card, ..acc("c", "Main Card", "0750") };
    assert!(!same_thing(&card, &acc("a", "HDFC savings", "0750")), "a card and an account are never one");
}

#[test]
fn incomes_are_one_by_name_or_by_amount_and_day() {
    let inc = |id: &str, name: &str, amount: i64, day: i64| Record { day: Some(day), ..Record::new(RecordKind::Income, id, name, amount) };
    assert!(same_thing(&inc("a", "Salary", 100, 30), &inc("b", "salary", 200, 1)));
    assert!(same_thing(&inc("a", "Salary", 100, 30), &inc("b", "Office", 100, 30)));
    assert!(!same_thing(&inc("a", "Salary", 100, 30), &inc("b", "Rent in", 100, 5)));
}

#[test]
fn an_edit_is_stopped_only_for_what_it_makes_alike() {
    let all = [pay("a", "Rent", 20_000), pay("b", "Rent", 5_000), pay("c", "Gym", 7_000)];
    let none = BTreeSet::new();
    let (old, day_changed) = (all[1].clone(), Record { day: Some(4), ..all[1].clone() });
    assert!(clashes(&day_changed, Some(&old), &all, &none).is_empty(), "it already looked like Rent");
    assert_eq!(clashes(&Record { name: "Gym".into(), ..old.clone() }, Some(&old), &all, &none).len(), 1);
    assert_eq!(clashes(&pay("d", "Gym", 1), None, &all, &none).len(), 1);
    let said = BTreeSet::from([pair_key("b", "a")]);
    assert_eq!(pairs(&all, &none).len(), 1);
    assert!(pairs(&all, &said).is_empty(), "both are real");
}

#[test]
fn a_statement_line_with_a_period_names_one_payment() {
    assert!(names_a_date("int pd 3745695470 01 07 2026 to 30 09 2026"));
    assert!(!names_a_date("ach d bd mf utilities lump 0012345678"));
    assert!(typed_and_seen(Some("Myntra"), Some("MYNTRA DESIGNS")) && typed_and_seen(None, Some("Tea")));
    assert!(!typed_and_seen(Some("Tea"), Some("Metro")));
}
