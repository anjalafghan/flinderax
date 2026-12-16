//! The "what was it?" picker's rules, ported case by case from the web's `choices.test.ts` (which
//! these replace): the pots offered by where the money left from, what each names, how each is
//! finished, the guess, what each writes, a stored part read back, and an answer in words.

use super::*;
use crate::rules::money::input::GoalBucket;
use crate::rules::money::questions::{AnswerKind, AnswerPart};
use crate::rules::money::wants::PaidFrom;

use PickerPot::*;

fn choice(id: &str, name: &str) -> Choice {
    Choice { id: id.into(), name: name.into() }
}

fn c() -> Choices {
    Choices {
        kinds: AnswerKind::ALL.to_vec(),
        want_goals: vec![choice("shoes", "Shoes")],
        need_goals: vec![choice("em", "Emergency")],
        bills: vec![choice("ins", "Insurance")],
        spending_account: Some("HDFC".into()),
        split: true,
    }
}

fn empty() -> Choices {
    Choices { kinds: vec![], want_goals: vec![], need_goals: vec![], bills: vec![], spending_account: None, split: false }
}

fn t() -> BankRowRef<'static> {
    BankRowRef { txn_id: "t1", category: "food", amount_paise: 245_000 }
}

fn opt(value: &str, label: &str) -> PickOpt {
    PickOpt { value: value.into(), label: label.into() }
}

fn part(kind: AnswerKind, goal_id: Option<&str>, commitment_id: Option<&str>) -> AnswerPart {
    AnswerPart { kind, amount_paise: 100, goal_id: goal_id.map(Into::into), commitment_id: commitment_id.map(Into::into) }
}

fn update(category: &str) -> PickWrite {
    PickWrite::Update(FileWrite { txn_id: "t1".into(), category: category.into() })
}

// ---------- step1 (S5-R7) ----------

#[test]
fn a_kotak_question_from_savings_first_split_last() {
    assert_eq!(pots(Source::Reserve, &c()), [Savings, Myself, Date, Goal, Bill, Saved, Split]);
}

#[test]
fn an_hdfc_or_card_row_has_no_from_savings_and_no_split() {
    let all = Choices { want_goals: vec![choice("shoes", "Shoes")], bills: vec![choice("ins", "Insurance")], ..empty() };
    assert_eq!(pots(Source::Bank, &all), [Myself, Date, Goal, Bill, Saved]);
}

#[test]
fn a_pot_with_nothing_to_pick_from_is_left_out() {
    assert_eq!(pots(Source::Reserve, &Choices { want_goals: vec![], need_goals: vec![], bills: vec![], ..c() }), [Savings, Myself, Date, Saved, Split]);
    // Money from before offers no Just spending (M-5) and no split when the server says so.
    assert_eq!(
        pots(Source::Reserve, &Choices { kinds: vec![AnswerKind::WantFromSavings, AnswerKind::Invested], split: false, ..c() }),
        [Savings, Date, Goal, Bill, Saved]
    );
    assert_eq!(pots(Source::Bank, &Choices { bills: vec![], want_goals: vec![], ..c() }), [Myself, Date, Goal, Saved]);
}

// ---------- guess (S5-R9) ----------

#[test]
fn a_date_note_is_a_date_a_kotak_row_from_savings_anything_else_just_spending() {
    assert_eq!(guess(Source::Bank, Some("DATE dinner Bastian")), Date);
    assert_eq!(guess(Source::Bank, Some("date")), Date);
    assert_eq!(guess(Source::Bank, Some("  date-night")), Date);
    assert_eq!(guess(Source::Reserve, None), Savings);
    assert_eq!(guess(Source::Bank, Some("Swiggy")), Myself);
    assert_eq!(guess(Source::Bank, Some("Dated Cafe")), Myself);
    assert_eq!(guess(Source::Bank, Some("dat")), Myself);
    assert_eq!(guess(Source::Bank, None), Myself);
}

#[test]
fn the_note_or_the_merchant_may_carry_the_word() {
    assert_eq!(guess_from(Source::Bank, &[None, Some("DATE FOOD")]), Date);
    assert_eq!(guess_from(Source::Reserve, &[Some("Date night"), Some("Cafe")]), Date);
    assert_eq!(guess_from(Source::Bank, &[Some("cab"), Some("Uber")]), Myself);
    assert_eq!(guess_from(Source::Reserve, &[None, None]), Savings);
}

// ---------- step2 ----------

#[test]
fn a_bill_offers_not_one_in_particular_on_a_kotak_question_only_minor_2() {
    let o = options(Bill, &c(), Source::Reserve);
    assert!(o.contains(&opt("need:", "Not one in particular")));
    assert_eq!(o[0], opt("bill:ins", "Insurance"));
    assert_eq!(options(Bill, &c(), Source::Bank), [opt("bill:ins", "Insurance")]);
}

#[test]
fn goals_name_an_envelope_or_a_goal_saved_names_how() {
    assert_eq!(options(Goal, &c(), Source::Reserve), [opt("want:shoes", "Shoes"), opt("need:em", "Emergency")]);
    assert_eq!(options(Saved, &c(), Source::Reserve), [opt("invested", "Invested"), opt("moved", "Money moved to HDFC")]);
    assert_eq!(options(Saved, &Choices { kinds: vec![AnswerKind::Invested], ..c() }, Source::Reserve), [opt("invested", "Invested")]);
    assert_eq!(options(Saved, &Choices { spending_account: None, ..c() }, Source::Reserve)[1], opt("moved", "Money moved to spending"));
    let bank: Vec<String> = options(Saved, &empty(), Source::Bank).into_iter().map(|o| o.value).collect();
    assert_eq!(bank, ["investments", "transfer"]);
    assert_eq!(options(Savings, &c(), Source::Reserve), []);
    assert_eq!(options(Myself, &c(), Source::Bank), []);
}

#[test]
fn how_each_is_finished() {
    assert_eq!(finish(Myself, Source::Bank, &[]), PickFinish::Chips);
    assert_eq!(finish(Myself, Source::Reserve, &[]), PickFinish::None);
    assert_eq!(finish(Goal, Source::Reserve, &options(Goal, &c(), Source::Reserve)), PickFinish::List);
    assert_eq!(finish(Saved, Source::Reserve, &options(Saved, &Choices { kinds: vec![AnswerKind::Invested], ..c() }, Source::Reserve)), PickFinish::None);
    assert_eq!(finish(Saved, Source::Bank, &options(Saved, &empty(), Source::Bank)), PickFinish::List);
    assert_eq!(finish(Date, Source::Bank, &[]), PickFinish::None);
    assert_eq!(finish(Split, Source::Reserve, &[]), PickFinish::Split);
}

// ---------- toAnswer (a Kotak question) ----------

#[test]
fn from_savings_and_a_date_are_spent_from_savings_just_spending_is_myself() {
    assert_eq!(to_answer(Savings, "", 100), Some(part(AnswerKind::WantFromSavings, None, None)));
    assert_eq!(to_answer(Date, "", 100), Some(part(AnswerKind::WantFromSavings, None, None)));
    assert_eq!(to_answer(Myself, "", 100), Some(part(AnswerKind::Myself, None, None)));
    assert_eq!(to_answer(Split, "", 100), None, "a split is answered part by part");
}

#[test]
fn a_goal_a_bill_not_one_in_particular_invested_moved() {
    assert_eq!(to_answer(Goal, "want:shoes", 100), Some(part(AnswerKind::Want, Some("shoes"), None)));
    assert_eq!(to_answer(Goal, "need:em", 100), Some(part(AnswerKind::Need, Some("em"), None)));
    assert_eq!(to_answer(Bill, "bill:ins", 100), Some(part(AnswerKind::Need, None, Some("ins"))));
    assert_eq!(to_answer(Bill, "need:", 100), Some(part(AnswerKind::Need, None, None)));
    assert_eq!(to_answer(Saved, "invested", 100), Some(part(AnswerKind::Invested, None, None)));
    assert_eq!(to_answer(Saved, "moved", 100), Some(part(AnswerKind::MovedToSpending, None, None)));
}

#[test]
fn a_stored_part_reads_back_as_the_same_pot_and_pick() {
    for (pot, pick) in [(Savings, ""), (Myself, ""), (Goal, "want:shoes"), (Goal, "need:em"), (Bill, "bill:ins"), (Bill, "need:"), (Saved, "invested"), (Saved, "moved")] {
        assert_eq!(from_part(&to_answer(pot, pick, 100).unwrap()), (pot, pick.to_string()), "{pot:?} {pick}");
    }
}

// ---------- toWrite (a bank row, S5-R8) ----------

#[test]
fn just_spending_a_date_a_bill_and_saved_file_the_row_under_a_category() {
    assert_eq!(to_write(Myself, "groceries", &t()), Some(update("groceries")));
    assert_eq!(to_write(Myself, "", &t()), Some(update("food")));
    assert_eq!(to_write(Date, "", &t()), Some(update("dates")));
    assert_eq!(to_write(Bill, "bill:office_travel", &t()), Some(update("office_travel")));
    assert_eq!(to_write(Saved, "investments", &t()), Some(update("investments")));
    assert_eq!(to_write(Saved, "transfer", &t()), Some(update("transfer")));
    assert_eq!(to_write(Saved, "", &t()), Some(update("investments")));
    assert_eq!(to_write(Savings, "", &t()), None, "a bank row has no such choice");
    assert_eq!(to_write(Split, "", &t()), None);
}

#[test]
fn a_goal_buys_an_envelope_from_the_spending_account_or_marks_a_goal_bought() {
    assert_eq!(
        to_write(Goal, "want:shoes", &t()),
        Some(PickWrite::Envelope(EnvelopeWrite { goal_id: "shoes".into(), price_paise: 245_000, paid_from: PaidFrom::Spending }))
    );
    assert_eq!(to_write(Goal, "need:em", &t()), Some(PickWrite::Goal(GoalWrite { goal_id: "em".into() })));
}

// ---------- words ----------

#[test]
fn the_pots_in_the_owners_words_and_none_says_want_or_need() {
    let all = [Savings, Myself, Date, Goal, Bill, Saved, Split];
    let words: Vec<&str> = all.iter().map(|p| pot_words(*p)).collect();
    assert_eq!(words, ["From savings", "Just spending", "A date", "A goal", "A bill or fixed payment", "Saved or invested", "Split"]);
    let mut labels: Vec<String> = words.iter().map(|w| (*w).to_string()).collect();
    for pot in [Goal, Bill, Saved] {
        labels.extend(options(pot, &c(), Source::Reserve).into_iter().map(|o| o.label));
    }
    labels.extend(options(Saved, &empty(), Source::Bank).into_iter().map(|o| o.label));
    for l in labels {
        let lower = l.to_lowercase();
        assert!(!lower.split(|ch: char| !ch.is_alphanumeric()).any(|w| matches!(w, "want" | "wants" | "need" | "needs")), "{l}");
    }
}

#[test]
fn an_answer_reads_in_the_same_words() {
    let one = |kind: AnswerKind, category: &str, goal_id: Option<&str>, commitment_id: Option<&str>| {
        let p = AnswerPart { kind, amount_paise: 238_000, goal_id: goal_id.map(Into::into), commitment_id: commitment_id.map(Into::into) };
        said(category, &[p], &c())
    };
    let words = |s: Vec<SaidPart>| {
        assert!(s.iter().all(|p| p.amount_paise == 238_000));
        s.into_iter().map(|p| p.words).collect::<Vec<_>>()
    };
    assert_eq!(words(one(AnswerKind::WantFromSavings, "uncategorized", None, None)), ["From savings"]);
    assert_eq!(words(one(AnswerKind::WantFromSavings, "dates", None, None)), ["A date"]);
    assert_eq!(words(one(AnswerKind::Myself, "uncategorized", None, None)), ["Just spending"]);
    assert_eq!(words(one(AnswerKind::Need, "uncategorized", None, Some("ins"))), ["Insurance"]);
    assert_eq!(words(one(AnswerKind::Need, "uncategorized", None, None)), ["A bill or fixed payment"]);
    assert_eq!(words(one(AnswerKind::Want, "uncategorized", Some("shoes"), None)), ["Bought Shoes"]);
    assert_eq!(words(one(AnswerKind::Need, "uncategorized", Some("em"), None)), ["Bought Emergency"]);
    assert_eq!(words(one(AnswerKind::Want, "uncategorized", Some("gone"), None)), ["Bought what you saved for"]);
    assert_eq!(words(one(AnswerKind::MovedToSpending, "uncategorized", None, None)), ["Money moved to HDFC"]);
    assert_eq!(words(one(AnswerKind::Invested, "uncategorized", None, None)), ["Invested"]);
    // A split that is all from savings on a Dates row is not one date: each part says From savings.
    let two = [part(AnswerKind::WantFromSavings, None, None), part(AnswerKind::Invested, None, None)];
    assert_eq!(said("dates", &two, &c()).into_iter().map(|p| p.words).collect::<Vec<_>>(), ["From savings", "Invested"]);
}

// ---------- bankChoices (final review I-2) ----------

fn goals() -> Vec<(&'static str, &'static str, GoalBucket)> {
    vec![("shoes", "Shoes", GoalBucket::Wants), ("em", "Emergency", GoalBucket::Needs)]
}

#[test]
fn a_bank_row_offers_only_want_goals() {
    // A need goal bought from HDFC or a card would count the money twice.
    let b = bank_choices(&goals(), &[("Insurance", "insurance", true)]);
    assert!(b.need_goals.is_empty());
    assert_eq!(options(Goal, &b, Source::Bank), [opt("want:shoes", "Shoes")]);
    assert!(pots(Source::Bank, &b).contains(&Goal));
}

#[test]
fn with_only_need_goals_a_bank_row_offers_no_goal_at_all() {
    let b = bank_choices(&goals()[1..], &[("Insurance", "insurance", true)]);
    assert!(!pots(Source::Bank, &b).contains(&Goal));
}

#[test]
fn a_fixed_payment_is_named_by_its_category_once_and_only_while_active() {
    let b = bank_choices(&[], &[("Metro", "office_travel", true), ("Bus", "office_travel", true), ("Gym", "fitness", false), ("Rent", "rent", true)]);
    assert_eq!(b.bills, [choice("office_travel", "Metro"), choice("rent", "Rent")]);
}

// ---------- the ready lists the server sends ----------

#[test]
fn a_question_gets_its_pots_with_what_each_writes() {
    let list = question_picker("q1", 238_000, &c(), false);
    let ids: Vec<PickerPot> = list.iter().map(|p| p.pot).collect();
    assert_eq!(ids, [Savings, Myself, Date, Goal, Bill, Saved, Split]);
    let answer = |parts: Vec<AnswerPart>, dates: bool| Some(PickWrite::Answer(AnswerWrite { txn_id: "q1".into(), parts, dates }));
    let one = |kind| vec![AnswerPart { kind, amount_paise: 238_000, goal_id: None, commitment_id: None }];
    // One tap: From savings, Just spending, a date (filed as Dates).
    assert_eq!((list[0].label.as_str(), list[0].finish, &list[0].write), ("From savings", PickFinish::None, &answer(one(AnswerKind::WantFromSavings), false)));
    assert_eq!(list[1].write, answer(one(AnswerKind::Myself), false));
    assert_eq!(list[2].write, answer(one(AnswerKind::WantFromSavings), true));
    // A goal and a bill name one first; each choice says what it writes.
    assert_eq!((list[3].finish, &list[3].write), (PickFinish::List, &None));
    let goal: Vec<(&str, &str)> = list[3].options.iter().map(|o| (o.value.as_str(), o.label.as_str())).collect();
    assert_eq!(goal, [("want:shoes", "Shoes"), ("need:em", "Emergency")]);
    assert_eq!(
        list[3].options[0].write,
        PickWrite::Answer(AnswerWrite { txn_id: "q1".into(), parts: vec![AnswerPart { kind: AnswerKind::Want, amount_paise: 238_000, goal_id: Some("shoes".into()), commitment_id: None }], dates: false })
    );
    assert_eq!((list[4].finish, &list[4].write), (PickFinish::List, &None));
    // Saved or invested with two ways asks, and with nothing picked is Invested (as the split was).
    assert_eq!((list[5].finish, &list[5].write), (PickFinish::List, &answer(one(AnswerKind::Invested), false)));
    // Split opens the split and writes nothing itself; a date is one whole answer, never a part.
    assert_eq!((list[6].finish, &list[6].write), (PickFinish::Split, &None));
    let in_split: Vec<PickerPot> = list.iter().filter(|p| p.in_split).map(|p| p.pot).collect();
    assert_eq!(in_split, [Savings, Myself, Goal, Bill, Saved]);
}

#[test]
fn saved_with_one_way_is_one_tap() {
    let list = question_picker("q1", 100, &Choices { kinds: vec![AnswerKind::WantFromSavings, AnswerKind::Invested], ..c() }, false);
    let saved = list.iter().find(|p| p.pot == Saved).unwrap();
    assert_eq!(saved.finish, PickFinish::None);
    assert_eq!(saved.write, Some(PickWrite::Answer(AnswerWrite { txn_id: "q1".into(), parts: vec![part(AnswerKind::Invested, None, None)], dates: false })));
}

#[test]
fn money_from_before_is_never_a_date() {
    let before = Choices { kinds: vec![AnswerKind::Want, AnswerKind::WantFromSavings, AnswerKind::Need, AnswerKind::Invested, AnswerKind::MovedToSpending], split: false, ..c() };
    let ids: Vec<PickerPot> = question_picker("before:k", 100, &before, true).iter().map(|p| p.pot).collect();
    assert_eq!(ids, [Savings, Goal, Bill, Saved]);
}

#[test]
fn a_bank_row_gets_its_pots_with_what_each_writes() {
    let b = bank_choices(&goals(), &[("Insurance", "insurance", true)]);
    let list = bank_picker(&t(), &b);
    let ids: Vec<PickerPot> = list.iter().map(|p| p.pot).collect();
    assert_eq!(ids, [Myself, Date, Goal, Bill, Saved]);
    // Just spending is finished with a category chip: the write files the row, under the chip's category.
    assert_eq!((list[0].finish, &list[0].write), (PickFinish::Chips, &Some(update("food"))));
    assert_eq!((list[1].finish, &list[1].write), (PickFinish::None, &Some(update("dates"))));
    assert_eq!(list[2].options[0].write, PickWrite::Envelope(EnvelopeWrite { goal_id: "shoes".into(), price_paise: 245_000, paid_from: PaidFrom::Spending }));
    assert_eq!((list[3].options[0].value.as_str(), &list[3].options[0].write), ("bill:insurance", &update("insurance")));
    let saved: Vec<(&str, &PickWrite)> = list[4].options.iter().map(|o| (o.value.as_str(), &o.write)).collect();
    assert_eq!(saved, [("investments", &update("investments")), ("transfer", &update("transfer"))]);
}

#[test]
fn the_question_guess_is_offered_or_the_first_pot() {
    let list = question_picker("q1", 100, &c(), false);
    assert_eq!(question_guess(&list, false, Some("DATE dinner")), Date);
    assert_eq!(question_guess(&list, false, Some("Cafe")), Savings);
    // A reopened answer is finished in the split, so that is the pot standing out.
    assert_eq!(question_guess(&list, true, Some("Cafe")), Split);
    let before = question_picker("before:k", 100, &Choices { split: false, ..c() }, true);
    assert_eq!(question_guess(&before, true, None), Savings, "no split for money from before: the first pot");
    assert_eq!(question_guess(&before, false, Some("date")), Savings, "nor a date");
}

#[test]
fn a_row_guess_reads_the_note_then_the_merchant_by_where_it_left_from() {
    assert_eq!(row_guess("spending", Some("DATE FOOD"), Some("Swiggy")), Some(Date));
    assert_eq!(row_guess("card", None, Some("Swiggy")), Some(Myself));
    assert_eq!(row_guess("reserve", None, Some("Cafe")), Some(Savings));
    assert_eq!(row_guess("reserve", Some("date night"), None), Some(Date));
    assert_eq!(row_guess("other", None, None), None);
}

#[test]
fn a_reopened_answer_starts_the_split_pre_filled() {
    let parts = [AnswerPart { amount_paise: 100_000, ..part(AnswerKind::Need, None, Some("ins")) }, AnswerPart { amount_paise: 45_000, ..part(AnswerKind::MovedToSpending, None, None) }];
    let start = split_start(&parts);
    assert_eq!(start, [SplitPart { pot: Bill, pick: "bill:ins".into(), amount_paise: 100_000 }, SplitPart { pot: Saved, pick: "moved".into(), amount_paise: 45_000 }]);
}

// ---------- the web's test data ----------

/// The pickers the web's tests render, made here so they are what the server sends
/// (`web/src/money/picker/fixtures.json`; `UPDATE_GOLDEN=1` rewrites it, and it fails while stale).
#[test]
fn the_web_fixtures_are_what_the_server_sends() {
    const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/web/src/money/picker/fixtures.json");
    let gift = Choices { want_goals: vec![choice("shoes", "Want A")], ..c() };
    let one_way = Choices { kinds: vec![AnswerKind::WantFromSavings, AnswerKind::Invested], ..gift.clone() };
    let before = Choices { kinds: vec![AnswerKind::Want, AnswerKind::WantFromSavings, AnswerKind::Need, AnswerKind::Invested, AnswerKind::MovedToSpending], split: false, ..gift.clone() };
    let picker_c = Choices { need_goals: vec![], ..c() };
    let none = bank_choices(&[], &[]);
    let goals = bank_choices(&[("shoes", "Shoes", GoalBucket::Wants), ("em", "Emergency", GoalBucket::Needs)], &[]);
    let row = |txn_id: &str, category: &str, amount_paise: i64, c: &Choices| bank_picker(&BankRowRef { txn_id, category, amount_paise }, c);
    let mut rows = serde_json::Map::new();
    for (id, category, amount) in [("tea", "food", 12_000), ("dinner", "dates", 45_000), ("cab", "date_travel", 30_000), ("odd", "uncategorized", 5_000), ("c", "shopping", 10_000), ("n", "food", 10_000), ("t", "food", 10_000), ("uts", "transport", 10_000)] {
        rows.insert(id.into(), serde_json::to_value(row(id, category, amount, &none)).unwrap());
    }
    let out = serde_json::json!({
        "gift": question_picker("gift", 238_000, &gift, false),
        "gift_part_answered": question_picker("gift", 138_000, &gift, false),
        "gift_one_way": question_picker("gift", 238_000, &one_way, false),
        "before": question_picker("before:kotak", 238_000, &before, true),
        "picker": question_picker("q", 245_000, &picker_c, false),
        "picker_one_way": question_picker("q", 245_000, &Choices { kinds: vec![AnswerKind::WantFromSavings, AnswerKind::Invested], ..picker_c.clone() }, false),
        "bank_swiggy": row("s", "food", 30_000, &none),
        "bank_odd_goals": row("odd", "uncategorized", 5_000, &goals),
        "bank_rows": rows,
    });
    let now = serde_json::to_string_pretty(&out).unwrap() + "\n";
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(FILE, &now).unwrap();
    }
    let pinned = std::fs::read_to_string(FILE).unwrap_or_default();
    assert!(pinned == now, "web/src/money/picker/fixtures.json is stale; rerun with UPDATE_GOLDEN=1");
}
