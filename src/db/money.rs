//! The one money loader: everything `rules::money::plan` needs for a person on a day, read from
//! the database (the old `dashboard::load_input` on the new schema), and `plan_for`, which every
//! money GET uses: settle (auto-postings, goal sync), load and plan in one write transaction.
//!
//! Money SQL here never reads the clock: every day it compares with is bound from `today`, so the
//! checker can replay past days.

pub mod answers;
pub mod cards;
pub mod checks;
pub mod commitments;
pub mod dated;
pub mod duplicates;
pub mod goals;
pub mod groceries;
pub mod card_art;
pub mod card_payments;
pub mod money_in;
pub mod moves;
pub mod planned;
pub mod planning;
pub mod recurring;
pub mod settle;
pub mod transfer_cover;
pub mod tap_links;
pub mod transfer_tags;
pub mod treats;
pub mod transfers;
pub mod wants;

use std::collections::HashSet;

use sqlx::SqliteConnection;
use time::{Date, Duration};

use crate::{
    http::error::AppError,
    jar::money as dates,
    rules::{
        dates::parse_ymd_prefix,
        money::{
            autopost::INCOME_WINDOW_DAYS,
            calendar::pay_period,
            account::Account,
            input::{AccountIn, AllocationState, BillSetAside, CardIn, IncomeIn, PartnerIn, PayWaiting, PlanInput, QuestionIn, Role},
            questions::{self, AnswerKind, Known, LedgerRow, CRED_DAYS, TRANSFER_DAYS},
            replay::window_start,
            Plan,
        },
    },
    state::AppState,
};

pub use settle::{settle, settled, Mode, Settled};

type AccountRowIn = (String, String, i64, bool, String, Option<String>, String, Option<String>, Option<String>, Option<String>);

/// How recent a bank text must be for its account to count as one whose bank reports to joy.
const FED_DAYS: i64 = 45;

/// The accounts whose bank reports to joy: a text of theirs came in the last [`FED_DAYS`]. A hand
/// entry or a statement line is not a text (statements come now and then, so between two of them
/// the calendar still helps).
pub(crate) async fn bank_fed(conn: &mut SqliteConnection, user_id: &str, today: Date) -> sqlx::Result<HashSet<String>> {
    Ok(sqlx::query_scalar::<_, String>(
        "SELECT DISTINCT account_id FROM transactions
          WHERE user_id = ? AND account_id IS NOT NULL AND source <> 'manual' AND dedupe_key NOT LIKE 'stmt:%' AND occurred_on >= ?",
    )
    .bind(user_id)
    .bind((today - Duration::days(FED_DAYS)).to_string())
    .fetch_all(conn)
    .await?
    .into_iter()
    .collect())
}

/// Every account of the user, in the order they were made.
async fn load_accounts(conn: &mut SqliteConnection, user_id: &str, today: Date) -> sqlx::Result<Vec<AccountIn>> {
    let fed = bank_fed(conn, user_id, today).await?;
    let rows: Vec<AccountRowIn> = sqlx::query_as(
        "SELECT account_id, name, balance_paise, locked, role, purpose, kind, balance_as_of, balance_source, default_category FROM accounts WHERE user_id = ? ORDER BY rowid",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name, balance, locked, role, purpose, kind, balance_as_of, balance_source, default_category)| {
            let account = Account::from_columns(&kind, &role, locked, purpose.as_deref());
            AccountIn { bank_fed: fed.contains(&id), id, name, balance, locked, role: account.role, dates_purpose: account.is_dates_pot(), kind: account.kind, balance_as_of, balance_source, default_category }
        })
        .collect())
}

/// This period's main pay when its day has come and its account, whose bank reports to joy, shows
/// neither a credit like it (from a week before payday) nor a balance that could hold it.
fn pay_waiting(pay: &IncomeIn, accounts: &[AccountIn], ledger: &[questions::LedgerRow], start: Date) -> Option<PayWaiting> {
    let a = accounts.iter().find(|a| a.bank_fed && Some(&a.id) == pay.account_id.as_ref())?;
    let like = pay.amount.saturating_mul(3) / 5;
    let seen = ledger.iter().any(|r| !r.debit && r.account_id == a.id && r.amount >= like && r.on >= start - Duration::days(INCOME_WINDOW_DAYS));
    (pay.amount > 0 && !seen && a.balance < like).then(|| PayWaiting { amount: pay.amount, account: a.name.clone() })
}

/// Money set aside toward one due date of a bill, summed per due date.
async fn load_set_asides(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<Vec<BillSetAside>> {
    let rows: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT commitment_id, due_on, SUM(amount_paise) FROM bill_set_asides WHERE user_id = ?
          GROUP BY commitment_id, due_on ORDER BY commitment_id, due_on",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(commitment_id, due, amount)| Some(BillSetAside { commitment_id, due: parse_ymd_prefix(&due)?, amount }))
        .collect())
}

/// Everything the engine needs for `user_id` as of `today` (`offset_minutes`: the app's local
/// time, for the local day of stored instants).
pub async fn load_input(conn: &mut SqliteConnection, user_id: &str, today: Date, offset_minutes: i64) -> Result<PlanInput, AppError> {
    load_input_with(conn, user_id, today, offset_minutes, true).await
}

/// [`load_input`], with the week (`with_week`) or without it (`week` left at its default: the
/// week's own loader reads past days' plans this way, S4-R13).
pub(crate) async fn load_input_with(conn: &mut SqliteConnection, user_id: &str, today: Date, offset_minutes: i64, with_week: bool) -> Result<PlanInput, AppError> {
    let accounts = load_accounts(conn, user_id, today).await?;
    let mut incomes: Vec<IncomeIn> = commitments::load_incomes(conn, user_id).await?.into_iter().map(|(_, i)| i).collect();
    // A partner's monthly money lands in the spending account with the main pay, so it never
    // starts a pay period of its own.
    let partner = match dates::partner_money(conn, user_id).await? {
        Some(p) => {
            let day = incomes.iter().max_by_key(|i| i.amount).map_or(1, |i| i.day);
            let spend = accounts.iter().find(|a| a.role == Role::Spending && !a.locked).map(|a| a.id.clone());
            incomes.push(IncomeIn { cutover: None, label: format!("{}'s share", p.name.as_deref().unwrap_or("Partner")), amount: p.amount, day, account_id: spend });
            let contribution = dates::contribution(conn, user_id, today, p.amount).await?;
            PartnerIn { amount: p.amount, contribution }
        }
        None => PartnerIn::default(),
    };
    let commitments = commitments::load_commitments(conn, user_id).await?;
    let period = pay_period(today, &incomes);
    let cov = moves::coverage(conn, user_id).await?;
    let covered = |key: &str| cov.get(key).map_or(0, |c| c.0);
    let spent = cards::spent_this_period(conn, user_id, period.start, today, offset_minutes).await?;
    let cards: Vec<CardIn> = cards::load_breakdowns(conn, user_id, None, today, offset_minutes)
        .await?
        .into_iter()
        .map(|b| CardIn {
            loan_not_due: b.loan_not_due_paise,
            due_covered: covered(&moves::bill_key(&b.card_id, b.due_date)),
            next_covered: covered(&moves::bill_key(&b.card_id, b.next_due_date)),
            evidence: Some(b.evidence),
            spent_this_period: spent.get(&b.card_id).map(|s| s.0),
            tracked_since: spent.get(&b.card_id).map(|s| s.1),
            // Filled from the payments list once the input is read (`card_emis::fill`).
            emi_held_due: 0,
            emi_from_savings_due: 0,
            payments_held_due: 0,
            held_next: 0,
            bought: Vec::new(),
            planned_paid: 0,
            paid_payments: Vec::new(),
            card_id: b.card_id,
            name: b.card_name,
            due_now: b.due_now_paise,
            due_date: b.due_date,
            statement_date: b.statement_date,
            next_bill_est: b.next_bill_est_paise,
            next_due_date: b.next_due_date,
            last_updated: b.last_updated_date,
            pay_from: b.pay_from_account_id,
        })
        .collect();
    let planned_dates = planned::planned_dates(conn, user_id, today, offset_minutes).await?;
    // An ended week's plan (`!with_week`, S4-R13) leaves out lump contributions made after its day.
    let goals = if with_week { goals::load_goals(conn, user_id, period.start).await? } else { goals::load_goals_as_of(conn, user_id, period.start, today).await? };
    // The ledger behind the period's bank rows and the reserve's questions (with room either side
    // for the pairs a question is checked against).
    // Answers about money from before the window explain only money gone before the window they
    // were given in, so withdrawals since the oldest of those windows are read too (S2-R17).
    let before_answers = answers::load_before_answers(conn, user_id).await?;
    let asked_from = before_answers.iter().map(|b| b.window_start).fold(window_start(today), Date::min);
    let ledger_from = period.start.min(asked_from - Duration::days(1 + TRANSFER_DAYS.max(CRED_DAYS)));
    let groceries = groceries::load(conn, user_id, period.start, today, &incomes).await?;
    let mut ledger = answers::load_ledger(conn, user_id, ledger_from, today).await?;
    for row in &mut ledger {
        if groceries.advances.contains(&row.txn_id) || groceries.repayments.contains(&row.txn_id) {
            row.spends = false;
            if !row.debit { row.category = "household_repayment".into(); }
        }
    }
    let pass: HashSet<String> = questions::cred_pairs(&ledger).into_iter().flat_map(|(c, d)| [c, d]).collect();
    let move_linked = answers::move_txns(conn, user_id).await?;
    let bank_rows = ledger.iter().filter(|r| r.on >= period.start).map(|r| r.bank_row(pass.contains(&r.txn_id), move_linked.contains(&r.txn_id))).collect();
    // S7-T13: money that came into the spending account this pay period and nothing explains.
    let pay: Vec<i64> = incomes.iter().map(|i| i.amount).chain([partner.amount]).collect();
    let money_in = money_in::open(conn, user_id, &ledger, &move_linked, &accounts, pay, period.start, today, offset_minutes).await?;
    // A past day's plan (the week's own loader) asks nothing.
    let card_payments = if with_week { card_payments::open(conn, user_id, &ledger, pass.union(&move_linked).cloned().collect(), today, offset_minutes).await? } else { Vec::new() };
    // Dates is a nice-to-have here: a Dates problem must never take Safe to Spend down with it.
    let mut dates = dates::dates_month(conn, user_id, today, offset_minutes).await.unwrap_or_else(|_| {
        tracing::warn!("dates month for the money engine failed");
        None
    });
    if let Some(d) = &mut dates {
        d.own_paid = dates::own_paid(conn, user_id, period.start, today).await?;
    }
    let settings = commitments::load_settings(conn, user_id).await?.plan;
    let (moved, skipped) = cov.get(&period.start.to_string()).copied().unwrap_or((0, 0));
    let bill_set_asides = load_set_asides(conn, user_id).await?;
    let reserves: Vec<&str> = accounts.iter().filter(|a| a.role == Role::Reserve && !a.locked).map(|a| a.id.as_str()).collect();
    // S3-R17: a reserve debit a take back took only part of is still a withdrawal, for the rest: it
    // is asked about (and its answer counts) for what it brought beyond the take back.
    let mut move_txns = move_linked.clone();
    let mut rests: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
    for (txn, share) in answers::take_back_shares(conn, user_id).await? {
        match ledger.iter_mut().find(|r| r.txn_id == txn && r.debit) {
            Some(r) if r.amount > share => {
                r.amount -= share;
                move_txns.remove(&txn);
                rests.insert(txn, r.amount);
            }
            // Taken whole by take-back shares: nothing of it is left to answer (S3-R27).
            Some(_) => {
                rests.insert(txn, 0);
            }
            None => {}
        }
    }
    let known = Known {
        move_txns,
        card_dues: cards.iter().filter_map(|c| Some((c.due_now, c.due_date?))).collect(),
        reserve_commitments: commitments.iter().filter(|c| c.account_id.as_deref().is_some_and(|a| reserves.contains(&a))).cloned().collect(),
        autoposts: answers::autoposted_debits(conn, user_id, ledger_from).await?,
    };
    let asked = questions::classify(&ledger, &known, asked_from, today);
    // An answer whose withdrawal a move has since explained no longer counts (it would lower goal
    // money twice), unless it said "Moved to HDFC": the move is that money, and the answer stands
    // (S2-R15).
    let stored: Vec<answers::Answered> = answers::load_answers(conn, user_id)
        .await?
        .into_iter()
        .filter(|a| !known.move_txns.contains(&a.answer.txn_id) || a.answer.parts.iter().all(|p| p.kind == AnswerKind::MovedToSpending))
        .map(|a| superseded(a, &rests))
        .filter(|a| !a.answer.parts.is_empty())
        .collect();
    let questions = questions_of(&ledger, &asked, &stored, &accounts);
    let answered: Vec<(String, String)> =
        stored.iter().filter_map(|a| questions.iter().find(|q| q.txn_id == a.answer.txn_id).map(|q| (q.txn_id.clone(), q.account_id.clone()))).collect();
    let dated = dated::load(conn, user_id, &answered, crate::rules::money::replay::window_start(today), offset_minutes).await?;
    let tapped = dated::tapped(conn, user_id, offset_minutes).await?;
    let take_backs = wants::load_take_backs(conn, user_id, offset_minutes).await?;
    let week = if with_week { Box::pin(crate::db::week::load(conn, user_id, today, period.start, offset_minutes, &incomes, accounts.iter().any(|a| a.role == Role::Spending))).await? } else { Default::default() };
    let treat = treats::load(conn, user_id, offset_minutes).await?;
    let rollover = if crate::rules::money::calendar::cutover(&incomes).is_some_and(|c| today >= c.first_month) {
        let split: Option<(i64, i64)> = sqlx::query_as("SELECT keep, total - keep FROM personal_rollovers WHERE user_id = ? AND month = ?")
            .bind(user_id).bind(crate::rules::dates::month_key_of(today)).fetch_optional(&mut *conn).await?;
        split.map(|(keep, save)| crate::rules::money::input::PersonalRollover { keep, save }).unwrap_or_default()
    } else { Default::default() };
    let main_pay = incomes.iter().max_by_key(|i| i.amount).cloned();
    let pay_waiting = main_pay.and_then(|p| pay_waiting(&p, &accounts, &ledger, period.start));
    let mut input = PlanInput {
        pay_waiting,
        planning: planning::load(conn, user_id).await?.1,
        groceries,
        rollover,
        today,
        accounts,
        incomes,
        commitments,
        cards,
        settings,
        allocation: AllocationState { moved, skipped, moves: dated::allocation_moves(conn, user_id, &period.start.to_string(), offset_minutes).await? },
        planned_dates,
        goals,
        bank_rows,
        answered_bills: Vec::new(),
        partner,
        dates,
        bill_set_asides,
        questions,
        answers: stored.into_iter().map(|a| a.answer).collect(),
        before_answers,
        balance_checks: checks::latest(conn, user_id).await?,
        future_goal_skips: Vec::new(),
        archived_goals: goals::load_goals_where(conn, user_id, period.start, true, None).await?,
        dated,
        tapped,
        take_backs,
        // S6-R1: card EMIs are savings payments in `commitments` now, paid out of savings first;
        // nothing of them is held back from personal money any more.
        emis: Vec::new(),
        week,
        treat,
        money_in,
        card_payments,
    };
    // Resolve the period key before projections switch to first-of-month paydays.
    let pauses = sqlx::query_as::<_, (String, String)>(
        "SELECT k.goal_id, k.period_key FROM goal_skips k JOIN goals g ON g.goal_id = k.goal_id
         WHERE g.user_id = ? AND g.archived = 0 AND k.period_key > ? ORDER BY k.period_key, k.goal_id",
    )
    .bind(user_id)
    .bind(period.start.to_string())
    .fetch_all(&mut *conn)
    .await?;
    for (id, key) in pauses {
        if let Some(start) = parse_ymd_prefix(&key) {
            let month = crate::rules::money::budget::money_month_for(&input, start);
            input.future_goal_skips.push((id, month));
        }
    }
    treats::last_period(conn, user_id, &mut input, offset_minutes).await?;
    if with_week {
        input.treat.already_left = tap_links::already_left(conn, user_id, &input, offset_minutes).await?;
    }
    for (card_id, on, amount) in cards::bought_on_cards(conn, user_id).await? {
        if let Some(c) = input.cards.iter_mut().find(|c| c.card_id == card_id) {
            c.bought.push((on, amount));
        }
    }
    crate::rules::money::card_emis::fill(&mut input);
    // A want or need a card pays is paid down by its spends, not counted as Myself (S6-R1).
    let card_rows = cards::card_spends(conn, user_id, period.start, today).await?;
    for card in &mut input.cards {
        if let Some(evidence) = &mut card.evidence {
            evidence.count(&card_rows, &card.card_id);
            if let Some(net) = evidence.net() {
                card.spent_this_period = Some(net);
                card.tracked_since = Some(period.start);
            }
        }
    }
    crate::rules::money::card_paid::fill(&mut input, &card_rows, period.start, today);
    Ok(input)
}

/// S3-R27: what a take back's tap took of a debit answered "moved to spending" is that part of the
/// answer told again; the tap supersedes it. With the debit's rest `rests[txn]`, the answer's
/// "moved to spending" parts give way (the last first) until the parts fit the rest. Worked out on
/// every load from the stored answer, so undoing the tap gives the answer back whole.
fn superseded(mut a: answers::Answered, rests: &std::collections::HashMap<String, i64>) -> answers::Answered {
    let Some(&rest) = rests.get(&a.answer.txn_id) else { return a };
    let mut over = a.answer.parts.iter().map(|p| p.amount_paise).sum::<i64>() - rest;
    for p in a.answer.parts.iter_mut().rev().filter(|p| p.kind == AnswerKind::MovedToSpending) {
        let cut = over.min(p.amount_paise).max(0);
        p.amount_paise -= cut;
        over -= cut;
    }
    a.answer.parts.retain(|p| p.amount_paise > 0);
    a.amount = rest;
    a
}

/// The reserve's questions: the withdrawals nothing explains, and every answered one, however old
/// (an answer stands and its draws stay), as long as its account is still there.
fn questions_of(ledger: &[LedgerRow], asked: &[String], stored: &[answers::Answered], accounts: &[AccountIn]) -> Vec<QuestionIn> {
    let mut out: Vec<QuestionIn> = asked
        .iter()
        .filter_map(|id| ledger.iter().find(|r| &r.txn_id == id))
        .map(|r| QuestionIn { txn_id: r.txn_id.clone(), account_id: r.account_id.clone(), merchant: r.text().map(str::to_string), on: r.on, amount: r.amount, answered: 0, uncovered: 0, myself: 0, myself_gap: 0 })
        .collect();
    let known = |id: &str| accounts.iter().any(|a| a.id == id);
    for a in stored {
        if out.iter().any(|q| q.txn_id == a.answer.txn_id) {
            continue;
        }
        if let Some(account_id) = a.account_id.as_deref().filter(|id| known(id)) {
            out.push(QuestionIn { txn_id: a.answer.txn_id.clone(), account_id: account_id.into(), merchant: a.merchant.clone(), on: a.on, amount: a.amount, answered: 0, uncovered: 0, myself: 0, myself_gap: 0 });
        }
    }
    out
}

/// A settled plan with its transaction still open, so a route can read more from the same
/// snapshot before committing.
pub struct Planned {
    pub tx: sqlx::Transaction<'static, sqlx::Sqlite>,
    pub input: PlanInput,
    pub plan: Plan,
}

/// The plan for `user_id` now, settled. It first looks in a read transaction; with nothing to
/// settle that is the answer, and no write lock is taken. Otherwise one `BEGIN IMMEDIATE`
/// transaction settles (auto-postings, goal sync), loads and plans, so two requests at once settle
/// once and each sees a settled state.
pub async fn open_plan(state: &AppState, user_id: &str) -> Result<Planned, AppError> {
    let (today, now, offset) = (state.today(), state.now(), state.utc_offset_minutes);
    // read-only transaction (deferred): it only looks, and is rolled back when there is something to settle.
    let mut tx = state.db.begin().await?;
    if let Some(s) = settled(&mut tx, user_id, today, now, offset, Mode::Look).await? {
        return Ok(Planned { tx, input: s.input, plan: s.plan });
    }
    tx.rollback().await?;
    // IMMEDIATE: take the write lock up front, so a read-then-write never fails to upgrade.
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let s = settled(&mut tx, user_id, today, now, offset, Mode::Write)
        .await?
        .ok_or_else(|| crate::http::error::internal("settling wrote nothing it was asked to"))?;
    Ok(Planned { tx, input: s.input, plan: s.plan })
}

/// [`open_plan`], committed: what every money GET answers from.
pub async fn plan_for(state: &AppState, user_id: &str) -> Result<(PlanInput, Plan), AppError> {
    let p = open_plan(state, user_id).await?;
    p.tx.commit().await?;
    Ok((p.input, p.plan))
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::{answers::Answered, superseded};
    use crate::rules::money::{input::AnswerIn, questions::{AnswerKind, AnswerPart}};

    fn answered(parts: &[(AnswerKind, i64)]) -> Answered {
        let parts = parts.iter().map(|&(kind, amount_paise)| AnswerPart { kind, amount_paise, goal_id: None, commitment_id: None }).collect();
        Answered { answer: AnswerIn { txn_id: "d".into(), parts }, on: time::macros::date!(2026 - 12 - 10), account_id: None, amount: 500_000, merchant: None }
    }

    /// S3-R27: a take back's tap supersedes the "moved to spending" part it took, never another kind,
    /// and the stored answer is untouched (it is worked out on every load).
    #[test]
    fn a_tap_supersedes_only_the_moved_part() {
        use AnswerKind::{Invested, MovedToSpending};
        let rests = std::collections::HashMap::from([("d".to_string(), 300_000)]);
        let a = superseded(answered(&[(MovedToSpending, 250_000), (Invested, 250_000)]), &rests);
        let got: Vec<(AnswerKind, i64)> = a.answer.parts.iter().map(|p| (p.kind, p.amount_paise)).collect();
        assert_eq!((got, a.amount), (vec![(MovedToSpending, 50_000), (Invested, 250_000)], 300_000));
        let whole = std::collections::HashMap::from([("d".to_string(), 0)]);
        assert!(superseded(answered(&[(MovedToSpending, 300_000)]), &whole).answer.parts.is_empty(), "taken whole: nothing left");
        let none = std::collections::HashMap::new();
        assert_eq!(superseded(answered(&[(MovedToSpending, 500_000)]), &none).answer.parts[0].amount_paise, 500_000, "no tap: as stored");
    }

    /// The text that must not appear in money SQL. Split so this file does not find itself.
    const CLOCK: [&str; 3] = [concat!("'", "now", "'"), concat!("local", "time"), concat!("unix", "epoch()")];

    /// The body of `fn name` in `text`: from its signature to the next closing brace at column 0.
    fn body<'a>(text: &'a str, name: &str) -> &'a str {
        let start = text.find(&format!("fn {name}(")).unwrap_or_else(|| panic!("no fn {name}"));
        let end = text[start..].find("\n}\n").map_or(text.len(), |e| start + e);
        &text[start..end]
    }

    /// Money SQL binds its days from `today` (and the app's offset), so the checker can replay past
    /// days. This covers every SQL string that feeds `PlanInput`: all of `db/money*`, and the Dates
    /// money functions the loader calls in `jar/money.rs`.
    #[test]
    fn no_now_in_money_sql() {
        let src = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
        let mut files = vec![std::path::PathBuf::from(format!("{src}/db/money.rs"))];
        for e in std::fs::read_dir(format!("{src}/db/money")).unwrap() {
            files.push(e.unwrap().path());
        }
        assert!(files.len() >= 6, "{files:?}");
        for f in files {
            let text = std::fs::read_to_string(&f).unwrap();
            for needle in CLOCK {
                assert!(!text.contains(needle), "{} uses {needle}", f.display());
            }
        }
        let jar = std::fs::read_to_string(format!("{src}/jar/money.rs")).unwrap();
        for name in ["paise_setting", "covers", "partner_money", "dates_saving", "partner_covers", "dates_month", "planned_dates"] {
            let Some(_) = jar.find(&format!("fn {name}(")) else { continue };
            for needle in CLOCK {
                assert!(!body(&jar, name).contains(needle), "jar::money::{name} uses {needle}");
            }
        }
        // The loader's planned dates must be read somewhere the guard sees.
        let loader = std::fs::read_to_string(format!("{src}/db/money.rs")).unwrap();
        assert!(loader.contains("planned_dates("), "the loader reads planned dates");
    }

    /// A migrated database in a file of its own under the temp dir (any left by an earlier failed
    /// run is removed first), with several connections, as the server has.
    async fn file_db(name: &str) -> (sqlx::SqlitePool, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("joy-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = super::super::connect_and_migrate(&format!("sqlite://{}", dir.join("t.db").display())).await.unwrap();
        (db, dir)
    }

    async fn seed_rent(db: &sqlx::SqlitePool, typed_at: &str) {
        for sql in [
            "INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')".to_string(),
            format!(
                "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, balance_as_of, balance_source)
                 VALUES ('k', 'u', 'Kotak', 'bank', 9500000, 9500000, 'reserve', '{typed_at}', 'typed')"
            ),
            "INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, account_id, created_at)
             VALUES ('rent', 'u', 'Rent', 2200000, 3, 'k', '2026-01-01T00:00:00Z')"
                .to_string(),
        ] {
            sqlx::query(sqlx::AssertSqlSafe(sql)).execute(db).await.unwrap();
        }
    }

    /// With nothing due, a plan is read in a read transaction: another writer holding the lock does
    /// not hold it up.
    #[tokio::test]
    async fn a_plan_with_nothing_to_settle_reads_beside_a_writer() {
        let (db, dir) = file_db("read").await;
        // Known on the 4th, after the rent's day: nothing to post.
        seed_rent(&db, "2026-10-04T04:00:00Z").await;
        let state = crate::state::AppState::for_tests(db.clone()).at(datetime!(2026-10-05 04:30:00 UTC));
        let mut writer = db.begin_with("BEGIN IMMEDIATE").await.unwrap();
        sqlx::query("UPDATE users SET user_name = 'w' WHERE user_id = 'u'").execute(&mut *writer).await.unwrap();
        let started = std::time::Instant::now();
        let (_, plan) = super::plan_for(&state, "u").await.unwrap_or_else(|e| panic!("{}", e.1));
        assert!(started.elapsed() < std::time::Duration::from_secs(2), "waited for the writer");
        assert_eq!(plan.accounts[0].balance_paise, 9_500_000);
        writer.rollback().await.unwrap();
        db.close().await;
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Four plans at once on a real file with several connections: the write transactions take
    /// turns, and the due posting is written once.
    #[tokio::test]
    async fn plans_at_once_on_a_file_settle_once() {
        let (db, dir) = file_db("settle").await;
        seed_rent(&db, "2026-10-01T04:00:00Z").await;
        let state = crate::state::AppState::for_tests(db.clone()).at(datetime!(2026-10-05 04:30:00 UTC));
        let p = || super::plan_for(&state, "u");
        let (a, b, c, d) = tokio::join!(p(), p(), p(), p());
        assert!(a.is_ok() && b.is_ok() && c.is_ok() && d.is_ok());
        let n: (i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT COUNT(*) FROM auto_postings), (SELECT COUNT(*) FROM balance_moves), (SELECT balance_paise FROM accounts WHERE account_id = 'k')",
        )
        .fetch_one(&db)
        .await
        .unwrap();
        assert_eq!(n, (1, 1, 7_300_000));
        // Every answer saw the settled balance.
        for r in [a, b, c, d] {
            assert_eq!(r.ok().unwrap().1.accounts[0].balance_paise, 7_300_000);
        }
        db.close().await;
        std::fs::remove_dir_all(dir).unwrap();
    }
}
