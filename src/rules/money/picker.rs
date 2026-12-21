//! The "what was it?" picker's rules (S5-R7 to S5-R9), moved here from the web (`choices.ts`) so
//! all money logic lives in Rust and the page only shows what it is sent. One list of pots for
//! every place money leaves from; where it left from decides which are offered and what each
//! writes:
//!   * reserve (Kotak) questions answer through `POST /api/money/questions/answer` ([`PickWrite::Answer`]);
//!   * bank rows (HDFC, cards) go to the routes that already exist: the row filed under a category
//!     ([`PickWrite::Update`], `POST /api/ingest/transactions/update`), an envelope bought
//!     ([`PickWrite::Envelope`], `POST /api/wants/bought`) or a goal bought ([`PickWrite::Goal`],
//!     `POST /api/goals/bought`).
//!
//! Pure: the server reads the goals, bills and rows, and sends each question and bank row its
//! ready list ([`question_picker`], [`bank_picker`]) and the pot to start on.

use serde::Serialize;

use super::input::GoalBucket;
use super::questions::{AnswerKind, AnswerPart};
use super::wants::PaidFrom;

/// Something a part of an answer can name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct Choice {
    pub id: String,
    pub name: String,
}

/// What an answer may say.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct Choices {
    pub kinds: Vec<AnswerKind>,
    /// Want envelopes (a `want` names one).
    pub want_goals: Vec<Choice>,
    /// Need goals (a `need` may name one).
    pub need_goals: Vec<Choice>,
    /// Bills and fixed payments (a `need` may name one; a spread one counts the withdrawal).
    pub bills: Vec<Choice>,
    /// Where "Moved to …" money went.
    pub spending_account: Option<String>,
    /// One withdrawal may be answered in parts.
    pub split: bool,
}

/// Where the money left from. A card row is `Bank`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Reserve,
    Bank,
}

/// One pot of the picker: "From savings", "Just spending", "A date", "A goal", "A bill or fixed
/// payment", "Saved or invested", "Split".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum PickerPot {
    Savings,
    Myself,
    Date,
    Goal,
    Bill,
    Saved,
    Split,
}

/// How a pot is finished: with one tap (`none`), from its list, with a category chip (Just
/// spending on a bank row), or in the split.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum PickFinish {
    None,
    List,
    Chips,
    Split,
}

/// `POST /api/money/questions/answer`'s body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct AnswerWrite {
    pub txn_id: String,
    pub parts: Vec<AnswerPart>,
    /// "A date": spent from savings and the row filed under Dates. Sent only when true.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub dates: bool,
}

/// `POST /api/ingest/transactions/update`'s body: the row filed under a category.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct FileWrite {
    pub txn_id: String,
    pub category: String,
}

/// `POST /api/wants/bought`'s body: an envelope bought from the spending account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct EnvelopeWrite {
    pub goal_id: String,
    pub price_paise: i64,
    pub paid_from: PaidFrom,
}

/// `POST /api/goals/bought`'s body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct GoalWrite {
    pub goal_id: String,
}

/// What a choice writes: the route (an id the page maps to its path) and the exact body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(tag = "route", content = "body", rename_all = "snake_case")]
pub enum PickWrite {
    Answer(AnswerWrite),
    Update(FileWrite),
    Envelope(EnvelopeWrite),
    Goal(GoalWrite),
}

/// One thing a pot names, and what picking it writes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct PickOption {
    /// `want:<id>`, `need:<id>`, `need:` (Not one in particular), `bill:<id>`, `invested`, `moved`,
    /// `investments`, `transfer`: what a split row's pick is kept as.
    pub value: String,
    pub label: String,
    pub write: PickWrite,
}

/// One pot as the page shows it, ready: its words, how it is finished, what it names and what it
/// writes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct PotChoice {
    pub pot: PickerPot,
    pub label: String,
    pub finish: PickFinish,
    pub options: Vec<PickOption>,
    /// What the pot writes with nothing picked: one tap on a `none` pot; Just spending on a bank
    /// row (the chip's category replaces `category`); Saved or invested left on no way in the
    /// split. None when something must be picked first, and for Split.
    pub write: Option<PickWrite>,
    /// May be one part of a split (a date is one whole answer, and Split is the split).
    pub in_split: bool,
}

/// A stored part as a split row: the pot, its pick and the amount (a reopened answer pre-filled).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct SplitPart {
    pub pot: PickerPot,
    pub pick: String,
    pub amount_paise: i64,
}

/// One part of an answer in words: "From savings", "Insurance", "Bought Want A"; the page adds
/// the amount.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct SaidPart {
    pub words: String,
    pub amount_paise: i64,
}

/// What a pot may name: its value and label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickOpt {
    pub value: String,
    pub label: String,
}

/// The bank row a write files: its id, category now and amount.
#[derive(Debug, Clone, Copy)]
pub struct BankRowRef<'a> {
    pub txn_id: &'a str,
    pub category: &'a str,
    pub amount_paise: i64,
}

/// "From savings", "Just spending", "A date", "A goal", "A bill or fixed payment", "Saved or invested", "Split".
pub fn pot_words(pot: PickerPot) -> &'static str {
    match pot {
        PickerPot::Savings => "From savings",
        PickerPot::Myself => "Just spending",
        PickerPot::Date => "A date",
        PickerPot::Goal => "A goal",
        PickerPot::Bill => "A bill or fixed payment",
        PickerPot::Saved => "Saved or invested",
        PickerPot::Split => "Split",
    }
}

fn has(c: &Choices, k: AnswerKind) -> bool {
    c.kinds.contains(&k)
}

/// The pots offered, in S5-R7's order. Kotak: From savings, Just spending, A date, A goal, A bill
/// or fixed payment, Saved or invested, Split. HDFC and card rows: Just spending, A date, A goal, A
/// bill or fixed payment, Saved or invested (a bank row has one category, so no Split; the money
/// didn't leave savings, so no From savings). A pot with nothing to pick from is left out.
pub fn pots(source: Source, c: &Choices) -> Vec<PickerPot> {
    let reserve = source == Source::Reserve;
    let mut out = Vec::new();
    if reserve && has(c, AnswerKind::WantFromSavings) {
        out.push(PickerPot::Savings);
    }
    if !reserve || has(c, AnswerKind::Myself) {
        out.push(PickerPot::Myself);
    }
    if !reserve || has(c, AnswerKind::WantFromSavings) {
        out.push(PickerPot::Date);
    }
    if !c.want_goals.is_empty() || !c.need_goals.is_empty() {
        out.push(PickerPot::Goal);
    }
    if !c.bills.is_empty() {
        out.push(PickerPot::Bill);
    }
    if !reserve || has(c, AnswerKind::Invested) || has(c, AnswerKind::MovedToSpending) {
        out.push(PickerPot::Saved);
    }
    if reserve && c.split {
        out.push(PickerPot::Split);
    }
    out
}

/// A text whose first word is "date" (any case, after any spaces): "DATE dinner", "date-night",
/// never "Dated Cafe".
fn says_date(text: &str) -> bool {
    let t = text.trim_start();
    let Some(head) = t.get(..4) else { return false };
    let word = |ch: char| ch.is_ascii_alphanumeric() || ch == '_';
    head.eq_ignore_ascii_case("date") && !t[4..].chars().next().is_some_and(word)
}

/// A note or merchant whose first word is "date" is a date; a Kotak row is From savings; anything else Just spending (S5-R9).
pub fn guess(source: Source, text: Option<&str>) -> PickerPot {
    if text.is_some_and(says_date) {
        return PickerPot::Date;
    }
    if source == Source::Reserve { PickerPot::Savings } else { PickerPot::Myself }
}

/// The guess from several texts (the note, then the merchant): a "DATE…" in any of them wins.
pub fn guess_from(source: Source, texts: &[Option<&str>]) -> PickerPot {
    if texts.iter().any(|t| guess(source, *t) == PickerPot::Date) {
        return PickerPot::Date;
    }
    guess(source, None)
}

/// What a pot may name. Goal: `want:<id>` (an envelope) or `need:<id>`. Bill: `bill:<id>` and, for
/// a Kotak withdrawal, "Not one in particular" (`need:`, Minor 2); on a bank row the id is the
/// payment's category (it is filed under it). Saved or invested: Invested, and for Kotak the money
/// moved to the spending account (PF-I8); a bank row may also be money moved between accounts.
/// Others name nothing.
pub fn options(pot: PickerPot, c: &Choices, source: Source) -> Vec<PickOpt> {
    let o = |value: String, label: &str| PickOpt { value, label: label.to_string() };
    match pot {
        PickerPot::Goal => c
            .want_goals
            .iter()
            .map(|g| o(format!("want:{}", g.id), &g.name))
            .chain(c.need_goals.iter().map(|g| o(format!("need:{}", g.id), &g.name)))
            .collect(),
        PickerPot::Bill => {
            let mut list: Vec<PickOpt> = c.bills.iter().map(|b| o(format!("bill:{}", b.id), &b.name)).collect();
            if source == Source::Reserve {
                list.push(o("need:".into(), "Not one in particular"));
            }
            list
        }
        PickerPot::Saved if source == Source::Bank => vec![o("investments".into(), "Invested"), o("transfer".into(), "Moved between my accounts")],
        PickerPot::Saved => {
            let mut list = Vec::new();
            if has(c, AnswerKind::Invested) {
                list.push(o("invested".into(), "Invested"));
            }
            if has(c, AnswerKind::MovedToSpending) {
                list.push(o("moved".into(), &format!("Money moved to {}", c.spending_account.as_deref().unwrap_or("spending"))));
            }
            list
        }
        _ => Vec::new(),
    }
}

/// How a pot is finished: with one tap, from a list, with a category chip (Just spending on a bank
/// row), or in the split.
pub fn finish(pot: PickerPot, source: Source, options: &[PickOpt]) -> PickFinish {
    match pot {
        PickerPot::Myself if source == Source::Bank => PickFinish::Chips,
        PickerPot::Goal | PickerPot::Bill if !options.is_empty() => PickFinish::List,
        PickerPot::Saved if options.len() > 1 => PickFinish::List,
        PickerPot::Split => PickFinish::Split,
        _ => PickFinish::None,
    }
}

/// The id after the first `:` of a pick ("want:shoes" → "shoes"); the whole pick without one.
fn id_of(pick: &str) -> &str {
    pick.split_once(':').map_or(pick, |(_, id)| id)
}

/// A Kotak answer's part. From savings and A date are both spent from savings (a date is filed
/// under Dates by its write). None for Split: a split is answered part by part.
pub fn to_answer(pot: PickerPot, pick: &str, amount_paise: i64) -> Option<AnswerPart> {
    let part = |kind, goal_id: Option<&str>, commitment_id: Option<&str>| AnswerPart { kind, amount_paise, goal_id: goal_id.map(str::to_string), commitment_id: commitment_id.map(str::to_string) };
    Some(match pot {
        PickerPot::Savings | PickerPot::Date => part(AnswerKind::WantFromSavings, None, None),
        PickerPot::Myself => part(AnswerKind::Myself, None, None),
        PickerPot::Goal => part(if pick.starts_with("want:") { AnswerKind::Want } else { AnswerKind::Need }, Some(id_of(pick)), None),
        PickerPot::Bill if pick.starts_with("bill:") => part(AnswerKind::Need, None, Some(id_of(pick))),
        PickerPot::Bill => part(AnswerKind::Need, None, None),
        PickerPot::Saved if pick == "moved" => part(AnswerKind::MovedToSpending, None, None),
        PickerPot::Saved => part(AnswerKind::Invested, None, None),
        PickerPot::Split => return None,
    })
}

/// A bank row's write (S5-R8): a category, an envelope bought, or a goal bought. None for the
/// pots a bank row never has (From savings, Split).
pub fn to_write(pot: PickerPot, pick: &str, t: &BankRowRef) -> Option<PickWrite> {
    let update = |category: &str| PickWrite::Update(FileWrite { txn_id: t.txn_id.to_string(), category: category.to_string() });
    let or = |pick: &str, fallback: &str| if pick.is_empty() { fallback.to_string() } else { pick.to_string() };
    Some(match pot {
        PickerPot::Myself => update(&or(pick, t.category)),
        PickerPot::Date => update("dates"),
        PickerPot::Bill => update(id_of(pick)),
        PickerPot::Saved => update(&or(pick, "investments")),
        PickerPot::Goal if pick.starts_with("want:") => {
            PickWrite::Envelope(EnvelopeWrite { goal_id: id_of(pick).to_string(), price_paise: t.amount_paise, paid_from: PaidFrom::Spending })
        }
        PickerPot::Goal => PickWrite::Goal(GoalWrite { goal_id: id_of(pick).to_string() }),
        PickerPot::Savings | PickerPot::Split => return None,
    })
}

/// A stored part as a pot and its pick (a reopened answer's parts, pre-filled in the split).
pub fn from_part(p: &AnswerPart) -> (PickerPot, String) {
    match p.kind {
        AnswerKind::WantFromSavings => (PickerPot::Savings, String::new()),
        AnswerKind::Myself => (PickerPot::Myself, String::new()),
        AnswerKind::Need => match (&p.commitment_id, &p.goal_id) {
            (Some(c), _) => (PickerPot::Bill, format!("bill:{c}")),
            (None, Some(g)) => (PickerPot::Goal, format!("need:{g}")),
            (None, None) => (PickerPot::Bill, "need:".into()),
        },
        AnswerKind::Want => (PickerPot::Goal, format!("want:{}", p.goal_id.as_deref().unwrap_or(""))),
        AnswerKind::MovedToSpending => (PickerPot::Saved, "moved".into()),
        AnswerKind::Invested => (PickerPot::Saved, "invested".into()),
    }
}

/// A reopened answer's parts as the split's rows.
pub fn split_start(parts: &[AnswerPart]) -> Vec<SplitPart> {
    parts
        .iter()
        .map(|p| {
            let (pot, pick) = from_part(p);
            SplitPart { pot, pick, amount_paise: p.amount_paise }
        })
        .collect()
}

fn name_of<'a>(id: Option<&String>, mut list: impl Iterator<Item = &'a Choice>) -> Option<&'a str> {
    let id = id?;
    list.find(|x| &x.id == id).map(|x| x.name.as_str())
}

/// An answer in plain words, part by part: "From savings", "A date" (a Dates row answered whole
/// from savings), "Insurance", "Bought Want A", "Money moved to HDFC", "Invested", "Just spending".
pub fn said(category: &str, parts: &[AnswerPart], c: &Choices) -> Vec<SaidPart> {
    let dates = category == "dates" && parts.len() == 1 && parts[0].kind == AnswerKind::WantFromSavings;
    parts
        .iter()
        .map(|p| {
            let words = if dates {
                pot_words(PickerPot::Date).to_string()
            } else {
                match p.kind {
                    AnswerKind::Need if p.commitment_id.is_some() => name_of(p.commitment_id.as_ref(), c.bills.iter()).unwrap_or(pot_words(PickerPot::Bill)).to_string(),
                    AnswerKind::Want | AnswerKind::Need if p.goal_id.is_some() => {
                        format!("Bought {}", name_of(p.goal_id.as_ref(), c.want_goals.iter().chain(c.need_goals.iter())).unwrap_or("what you saved for"))
                    }
                    AnswerKind::Want | AnswerKind::Need => pot_words(PickerPot::Bill).to_string(),
                    AnswerKind::MovedToSpending => format!("Money moved to {}", c.spending_account.as_deref().unwrap_or("spending")),
                    AnswerKind::Invested => "Invested".to_string(),
                    AnswerKind::Myself => pot_words(PickerPot::Myself).to_string(),
                    AnswerKind::WantFromSavings => pot_words(PickerPot::Savings).to_string(),
                }
            };
            SaidPart { words, amount_paise: p.amount_paise }
        })
        .collect()
}

/// What the pot lists are built from on a bank row: the want goals (`(id, name, bucket)`, in plan
/// order) and the fixed payments (`(label, category, active)`, in their list's order). A fixed
/// payment's id here is its category: the row is filed under it (S5-R8); two payments of one
/// category are one choice.
pub fn bank_choices(goals: &[(&str, &str, GoalBucket)], commitments: &[(&str, &str, bool)]) -> Choices {
    let mut bills: Vec<Choice> = Vec::new();
    for &(label, category, active) in commitments {
        if !active || bills.iter().any(|b| b.id == category) {
            continue;
        }
        bills.push(Choice { id: category.to_string(), name: label.to_string() });
    }
    // Only want goals (final review I-2): an envelope gets a take back, so the money spent from the
    // spending account comes back to it. A need goal marked bought from a bank row has none, so the
    // purchase would count against Myself while the goal's money sat free in savings. Need goals
    // come back here once they have the same take back.
    let want_goals = goals.iter().filter(|g| g.2 == GoalBucket::Wants).map(|&(id, name, _)| Choice { id: id.to_string(), name: name.to_string() }).collect();
    Choices { kinds: Vec::new(), want_goals, need_goals: Vec::new(), bills, spending_account: None, split: false }
}

/// The pots as the page shows them, each with what it writes (`write_of` turns a pot and pick
/// into its write).
fn ready(source: Source, list: Vec<PickerPot>, c: &Choices, write_of: impl Fn(PickerPot, &str) -> Option<PickWrite>) -> Vec<PotChoice> {
    list.into_iter()
        .map(|pot| {
            let opts = options(pot, c, source);
            let finish = finish(pot, source, &opts);
            let write = match (finish, pot) {
                (PickFinish::Split, _) => None,
                // One way to save is one tap on it.
                (PickFinish::None, _) if opts.len() == 1 => write_of(pot, &opts[0].value),
                // A goal or a bill must name one first.
                (PickFinish::List, PickerPot::Goal | PickerPot::Bill) => None,
                _ => write_of(pot, ""),
            };
            let options = opts.into_iter().filter_map(|o| Some(PickOption { write: write_of(pot, &o.value)?, value: o.value, label: o.label })).collect();
            PotChoice { pot, label: pot_words(pot).to_string(), finish, options, write, in_split: !matches!(pot, PickerPot::Split | PickerPot::Date) }
        })
        .collect()
}

/// A reserve question's ready list: each pot answers `txn_id` for `due_paise` (what is still due
/// of it). Money from before (`before`) is never a date.
pub fn question_picker(txn_id: &str, due_paise: i64, c: &Choices, before: bool) -> Vec<PotChoice> {
    let list = pots(Source::Reserve, c).into_iter().filter(|p| !(before && *p == PickerPot::Date)).collect();
    ready(Source::Reserve, list, c, |pot, pick| {
        let part = to_answer(pot, pick, due_paise)?;
        Some(PickWrite::Answer(AnswerWrite { txn_id: txn_id.to_string(), parts: vec![part], dates: pot == PickerPot::Date }))
    })
}

/// A bank (HDFC or card) row's ready list, from [`bank_choices`].
pub fn bank_picker(t: &BankRowRef, c: &Choices) -> Vec<PotChoice> {
    ready(Source::Bank, pots(Source::Bank, c), c, |pot, pick| to_write(pot, pick, t))
}

/// The pot a question starts on: Split for a reopened answer (it is finished there), else the
/// guess from the payee; the first pot offered when that one isn't.
pub fn question_guess(list: &[PotChoice], has_parts: bool, merchant: Option<&str>) -> PickerPot {
    let want = if has_parts { PickerPot::Split } else { guess(Source::Reserve, merchant) };
    if list.iter().any(|p| p.pot == want) { want } else { list.first().map_or(want, |p| p.pot) }
}

/// The pot a debit row's picker starts on, by where it left from (`TxnRow.account_side`): a DATE
/// note or payee is a date, a Kotak row From savings, an HDFC or card row Just spending. None for
/// a row that gets no picker.
pub fn row_guess(account_side: &str, note: Option<&str>, merchant: Option<&str>) -> Option<PickerPot> {
    let source = match account_side {
        "reserve" => Source::Reserve,
        "spending" | "card" => Source::Bank,
        _ => return None,
    };
    Some(guess_from(source, &[note, merchant]))
}

#[cfg(test)]
#[path = "picker_tests.rs"]
mod tests;
