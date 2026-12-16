//! Tests for `db::money::wants`: which take backs the plan reads.

use super::*;
use crate::rules::money::input::TakeBackReason;
use time::macros::date;

async fn db() -> sqlx::SqlitePool {
    let db = crate::test_support::db().await;
    for q in [
        "INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user'), ('v', 'v', 'x', 'user')",
        "INSERT INTO goals (goal_id, user_id, name, target_paise, bucket, created_at) VALUES
            ('shoes', 'u', 'Shoes', 400000, 'wants', '2026-11-01T10:00:00Z'), ('theirs', 'v', 'Theirs', 400000, 'wants', '2026-11-01T10:00:00Z')",
        // Moves that brought money back: one before the period, one on its first local day (00:30
        // IST is still 30 Nov in UTC), one later in it.
        "INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, created_at, source) VALUES
            ('m-old', 'u', 'take_back', 'old', 100000, 'moved', '2026-11-20T05:00:00Z', 'tap'),
            ('m-first', 'u', 'take_back', 'first', 100000, 'moved', '2026-11-30T19:00:00Z', 'tap'),
            ('m-later', 'u', 'take_back', 'later', 100000, 'moved', '2026-12-05T05:00:00Z', 'tap')",
        "INSERT INTO take_backs (take_back_id, user_id, goal_id, reason, amount_paise, to_spending, on_day, move_id, created_at) VALUES
            ('open', 'u', 'shoes', 'take_back', 200000, 1, '2026-11-15', NULL, '2026-11-15T05:00:00Z'),
            ('moved-before', 'u', 'shoes', 'take_back', 100000, 1, '2026-11-19', 'm-old', '2026-11-19T05:00:00Z'),
            ('left-in-savings', 'u', 'shoes', 'pause', 150000, 0, '2026-12-02', NULL, '2026-12-02T05:00:00Z'),
            ('moved-first-day', 'u', 'shoes', 'take_back', 100000, 1, '2026-11-30', 'm-first', '2026-11-30T05:00:00Z'),
            ('treat', 'u', NULL, 'treat', 50000, 1, '2026-12-04', NULL, '2026-12-04T05:00:00Z'),
            ('moved-later', 'u', 'shoes', 'bought', 100000, 1, '2026-12-03', 'm-later', '2026-12-03T05:00:00Z'),
            ('not-mine', 'v', 'theirs', 'take_back', 100000, 1, '2026-12-03', NULL, '2026-12-03T05:00:00Z')",
    ] {
        sqlx::query(q).execute(&db).await.unwrap();
    }
    db
}

#[tokio::test]
async fn loads_every_take_back_going_back_to_spending() {
    let db = db().await;
    let mut c = db.acquire().await.unwrap();
    let got = load_take_backs(&mut c, "u", 330).await.unwrap_or_else(|e| panic!("{}", e.1));
    let tb = |id: &str, goal: Option<&str>, reason, amount, on, moved_on| TakeBackIn {
        id: id.into(),
        goal_id: goal.map(str::to_string),
        reason,
        amount,
        on,
        to_spending: true,
        moved_on,
    };
    assert_eq!(
        got,
        vec![
            // Not moved yet, back to spending: whenever it was taken back.
            tb("open", Some("shoes"), TakeBackReason::TakeBack, 200_000, date!(2026 - 11 - 15), None),
            // Moved before the period: the plan counts it nowhere today, but a withdrawal answered
            // before its move sees it still waiting (F-C2).
            tb("moved-before", Some("shoes"), TakeBackReason::TakeBack, 100_000, date!(2026 - 11 - 19), Some(date!(2026 - 11 - 20))),
            // Moved on the period's first local day.
            tb("moved-first-day", Some("shoes"), TakeBackReason::TakeBack, 100_000, date!(2026 - 11 - 30), Some(date!(2026 - 12 - 01))),
            tb("moved-later", Some("shoes"), TakeBackReason::Bought, 100_000, date!(2026 - 12 - 03), Some(date!(2026 - 12 - 05))),
            tb("treat", None, TakeBackReason::Treat, 50_000, date!(2026 - 12 - 04), None),
        ],
        "left in savings and someone else's are not read"
    );
    // Undoing the move makes it open again.
    sqlx::query("DELETE FROM moves WHERE move_id = 'm-later'").execute(&mut *c).await.unwrap();
    let got = load_take_backs(&mut c, "u", 330).await.unwrap_or_else(|e| panic!("{}", e.1));
    assert_eq!(got.iter().find(|t| t.id == "moved-later").map(|t| t.moved_on), Some(None));
    // A move that is no longer "moved" brought nothing back.
    sqlx::query("UPDATE moves SET mode = 'skipped' WHERE move_id = 'm-first'").execute(&mut *c).await.unwrap();
    let got = load_take_backs(&mut c, "u", 330).await.unwrap_or_else(|e| panic!("{}", e.1));
    assert_eq!(got.iter().find(|t| t.id == "moved-first-day").map(|t| t.moved_on), Some(None));
}

/// "I moved less" shrank a take back's move: only what it moved came back (the rest stays in
/// savings).
#[tokio::test]
async fn a_take_back_moved_less_counts_what_moved() {
    let db = db().await;
    let mut c = db.acquire().await.unwrap();
    sqlx::query("UPDATE moves SET amount_paise = 60000 WHERE move_id = 'm-later'").execute(&mut *c).await.unwrap();
    let got = load_take_backs(&mut c, "u", 330).await.unwrap_or_else(|e| panic!("{}", e.1));
    assert_eq!(got.iter().find(|t| t.id == "moved-later").map(|t| (t.amount, t.moved_on.is_some())), Some((60_000, true)));
    assert_eq!(got.iter().find(|t| t.id == "open").map(|t| t.amount), Some(200_000), "an open one is whole");
}

// ---------- the executor ----------

use crate::db::money::{load_input, settled, Mode};
use crate::rules::money::{
    input::{GoalIn, PlanInput},
    plan,
    wants::{apply, decide, PaidFrom, WantAction},
};
use time::{macros::datetime, OffsetDateTime};

const NOW: OffsetDateTime = datetime!(2026-12-10 04:30:00 UTC);
const TODAY: time::Date = date!(2026 - 12 - 10);

/// 10 Dec 2026, pay period from 30 Nov (its savings move made): HDFC and Kotak, an Emergency need
/// and three envelopes (Shoes repeats every 4 months, Bag every 6, Cap has no date), and a ₹4,500
/// withdrawal from Kotak yesterday.
async fn household() -> sqlx::SqlitePool {
    let db = crate::test_support::db().await;
    for q in [
        "INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')",
        "INSERT INTO accounts (account_id, user_id, name, kind, role, balance_paise, base_paise, balance_as_of, balance_source) VALUES
            ('hdfc', 'u', 'HDFC', 'bank', 'spending', 3500000, 3500000, '2026-12-01T00:00:00Z', 'typed'),
            ('kotak', 'u', 'Kotak', 'bank', 'reserve', 5233400, 5233400, '2026-12-01T00:00:00Z', 'typed')",
        "INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at)
            VALUES ('pay', 'u', 'Salary', 9500000, 30, 'hdfc', '2026-01-01T00:00:00Z')",
        "INSERT INTO user_settings (user_id, spending_paise, allocation_day) VALUES ('u', 1900000, 2)",
        "INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color, statement_day, due_day, pay_from_account_id) VALUES
            ('main', 'u', 'Main Card', 'ACME', 1, 2, 23, 13, 'kotak')",
        "INSERT INTO goals (goal_id, user_id, name, kind, target_paise, priority, created_at, bucket, target_date, repeat_months) VALUES
            ('em', 'u', 'Emergency', 'emergency', 3000000, 1, '2026-01-01T00:00:00Z', 'needs', NULL, NULL),
            ('shoes', 'u', 'Shoes', 'custom', 600000, 1, '2026-01-01T00:00:00Z', 'wants', '2027-03-01', 4),
            ('bag', 'u', 'Bag', 'custom', 400000, 2, '2026-01-01T00:00:00Z', 'wants', '2027-06-01', 6),
            ('cap', 'u', 'Cap', 'custom', 100000, 3, '2026-01-01T00:00:00Z', 'wants', NULL, NULL)",
        "INSERT INTO goal_contributions (goal_id, amount_paise, on_day, created_at, period_key) VALUES
            ('em', 2000000, '2026-08-01', '2026-08-01T00:00:00Z', NULL), ('shoes', 400000, '2026-08-01', '2026-08-01T00:00:00Z', NULL),
            ('shoes', 100000, '2026-12-02', '2026-12-02T00:00:00Z', '2026-11-30'), ('bag', 200000, '2026-08-01', '2026-08-01T00:00:00Z', NULL)",
        // This period's savings move is made, so the goal sync keeps the envelopes' period rows.
        "INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, created_at, source) VALUES
            ('alloc', 'u', 'allocation', '2026-11-30', 100000000, 'already_covered', '2026-12-02T00:00:00Z', 'tap')",
        "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, category, account_id, source, dedupe_key, created_at) VALUES
            ('w1', 'u', '2026-12-09', 'debit', 450000, 'uncategorized', 'kotak', 'sms', 'k1', '2026-12-09T05:00:00Z')",
    ] {
        sqlx::query(q).execute(&db).await.unwrap_or_else(|e| panic!("{q}: {e}"));
    }
    db
}

/// What the loader reads that an envelope action can change, in a fixed order.
fn view(i: &PlanInput) -> String {
    let goal = |g: &GoalIn| format!("{} saved {} before {} back {} skip {} bought {} by {:?} p{} m{:?}", g.id, g.saved, g.saved_before, g.taken_back, g.skipped, g.bought, g.by, g.priority, g.monthly);
    let mut goals: Vec<String> = i.goals.iter().map(goal).collect();
    goals.sort();
    let mut archived: Vec<String> = i.archived_goals.iter().map(|g| g.id.clone()).collect();
    archived.sort();
    let mut tbs: Vec<String> = i.take_backs.iter().map(|t| format!("{} {:?} {:?} {} {} {:?}", t.id, t.goal_id, t.reason, t.amount, t.to_spending, t.moved_on)).collect();
    tbs.sort();
    let mut answers: Vec<String> = i.answers.iter().map(|a| format!("{a:?}")).collect();
    answers.sort();
    let balances: Vec<String> = i.accounts.iter().map(|a| format!("{} {}", a.id, a.balance)).collect();
    let cards: Vec<String> = i.cards.iter().map(|c| format!("{} bought {:?}", c.card_id, c.bought)).collect();
    format!("goals {goals:#?}\narchived {archived:?}\ntake backs {tbs:#?}\nanswers {answers:#?}\nbalances {balances:?}\ncards {cards:?}")
}

/// An action picked against the settled input and plan.
type MakeAction = dyn Fn(&PlanInput, &crate::rules::money::Plan) -> WantAction;

#[tokio::test]
async fn execute_writes_what_apply_models() {
    let db = household().await;
    let mut c = db.acquire().await.unwrap();
    let x = Exec { user_id: "u", today: TODAY, now: NOW, offset_minutes: 330 };
    // Hat is full, so it takes nothing this period (a pause is before the move), and its date has
    // passed (bought, it starts over from today).
    sqlx::query("INSERT INTO goals (goal_id, user_id, name, kind, target_paise, priority, created_at, bucket, target_date, repeat_months) VALUES ('hat', 'u', 'Hat', 'custom', 50000, 4, '2026-01-01T00:00:00Z', 'wants', '2026-11-01', 3)")
        .execute(&mut *c)
        .await
        .unwrap();
    sqlx::query("INSERT INTO goal_contributions (goal_id, amount_paise, on_day, created_at) VALUES ('hat', 50000, '2026-08-01', '2026-08-01T00:00:00Z')").execute(&mut *c).await.unwrap();
    let mut kinds: std::collections::BTreeSet<String> = Default::default();
    let mut n = 0;
    let actions: Vec<Box<MakeAction>> = vec![
        Box::new(|_, _| WantAction::Reorder { goal_ids: vec!["bag".into(), "shoes".into(), "cap".into(), "hat".into()] }),
        Box::new(|_, _| WantAction::Monthly { goal_id: "cap".into(), monthly_paise: Some(10_000) }),
        // Shoes after the month's move: a pause take back.
        Box::new(|_, _| WantAction::Pause { goal_id: "shoes".into() }),
        Box::new(|_, _| WantAction::Resume { goal_id: "shoes".into() }),
        // Bag before any move: a skip only.
        Box::new(|_, _| WantAction::Pause { goal_id: "bag".into() }),
        Box::new(|_, p| WantAction::TakeBack { goal_id: "bag".into(), amount_paise: 50_000, to_spending: true, expect_saved_paise: saved(p, "bag") }),
        Box::new(|i, _| WantAction::MovedBack { take_back_id: i.take_backs.last().unwrap().id.clone() }),
        Box::new(|_, p| WantAction::TakeBack { goal_id: "bag".into(), amount_paise: 10_000, to_spending: true, expect_saved_paise: saved(p, "bag") }),
        Box::new(|i, _| WantAction::CancelTakeBack { take_back_id: i.take_backs.last().unwrap().id.clone() }),
        Box::new(|_, p| WantAction::TakeBack { goal_id: "bag".into(), amount_paise: 20_000, to_spending: false, expect_saved_paise: saved(p, "bag") }),
        Box::new(|_, _| WantAction::Bought { goal_id: "shoes".into(), price_paise: 700_000, paid_from: PaidFrom::Spending }),
        Box::new(|_, _| WantAction::Bought { goal_id: "bag".into(), price_paise: 450_000, paid_from: PaidFrom::Reserve { txn_id: "w1".into() } }),
        // Hat, full: paused before the move (a skip only), resumed, then bought past its date.
        Box::new(|_, _| WantAction::Pause { goal_id: "hat".into() }),
        Box::new(|_, _| WantAction::Resume { goal_id: "hat".into() }),
        // Bought on a card (S6-R1): its money is held as the card's money.
        Box::new(|_, _| WantAction::Bought { goal_id: "hat".into(), price_paise: 50_000, paid_from: PaidFrom::Card { card_id: "main".into() } }),
        // Cap has no date and does not repeat: bought, it is put away.
        Box::new(|_, p| WantAction::Bought { goal_id: "cap".into(), price_paise: saved(p, "cap").max(1), paid_from: PaidFrom::Spending }),
    ];
    for make in actions {
        let s = settled(&mut c, "u", TODAY, NOW, 330, Mode::Write).await.unwrap_or_else(|e| panic!("{}", e.1)).unwrap();
        let a = make(&s.input, &s.plan);
        let d = decide(&s.input, &s.plan, &a, &mut || {
            n += 1;
            format!("tb{n}")
        })
        .unwrap_or_else(|r| panic!("{a:?}: {r:?}"));
        kinds.extend(d.writes.iter().map(|w| format!("{w:?}").split([' ', '{']).next().unwrap().to_string()));
        if matches!(a, WantAction::Resume { .. }) && !d.writes.iter().any(|w| matches!(w, WantWrite::RemoveTakeBack { .. })) {
            kinds.insert("ResumeBeforeTheMove".into());
        }
        let mut want = s.input.clone();
        apply(&mut want, &d.writes);
        execute(&mut c, &x, &d.writes).await.unwrap_or_else(|e| panic!("{a:?}: {}", e.1));
        let got = load_input(&mut c, "u", TODAY, 330).await.unwrap_or_else(|e| panic!("{}", e.1));
        assert_eq!(view(&got), view(&want), "{a:?}");
        // And the plan agrees.
        assert_eq!(plan(&got).budget.goals.iter().map(|g| (g.id.clone(), g.saved_paise)).collect::<Vec<_>>(), plan(&want).budget.goals.iter().map(|g| (g.id.clone(), g.saved_paise)).collect::<Vec<_>>(), "{a:?}");
    }
    // The bought-from-Kotak withdrawal is answered; Bag starts over, marked bought by its take back
    // (F-I2: it has no "Bought" contribution).
    let s = settled(&mut c, "u", TODAY, NOW, 330, Mode::Write).await.unwrap_or_else(|e| panic!("{}", e.1)).unwrap();
    assert_eq!(s.plan.questions.iter().find(|q| q.txn_id == "w1").map(|q| q.answered_paise), Some(450_000));
    assert!(s.input.goals.iter().any(|g| g.id == "bag" && g.bought));
    let once: Vec<Option<String>> = sqlx::query_scalar("SELECT note FROM goal_contributions WHERE goal_id = 'bag' AND note = 'Bought'").fetch_all(&mut *c).await.unwrap();
    assert!(once.is_empty());
    // Every executor path was checked against the model.
    for k in ["SetPriority", "SetMonthly", "AddSkip", "RemoveSkip", "AddContribution", "AddTakeBack", "RemoveTakeBack", "MoveTargetDate", "SetTargetDate", "Archive", "Answer", "RecordTap", "HoldOnCard", "ResumeBeforeTheMove"] {
        assert!(kinds.contains(k), "{k} never ran: {kinds:?}");
    }
}

fn saved(p: &crate::rules::money::Plan, id: &str) -> i64 {
    p.budget.goals.iter().find(|g| g.id == id).map_or(0, |g| g.saved_paise)
}

/// F-I3 (a): a pause after the move keeps this period's row; the money comes back out as one
/// "Paused" contribution linked from its take back.
#[tokio::test]
async fn a_pause_after_the_move_keeps_its_period_row() {
    let db = household().await;
    let mut c = db.acquire().await.unwrap();
    let s = settled(&mut c, "u", TODAY, NOW, 330, Mode::Write).await.unwrap_or_else(|e| panic!("{}", e.1)).unwrap();
    let moved: i64 = sqlx::query_scalar("SELECT amount_paise FROM goal_contributions WHERE goal_id = 'shoes' AND period_key = '2026-11-30'").fetch_one(&mut *c).await.unwrap();
    assert!(moved > 0);
    let d = decide(&s.input, &s.plan, &WantAction::Pause { goal_id: "shoes".into() }, &mut || "tb".to_string()).unwrap();
    execute(&mut c, &Exec { user_id: "u", today: TODAY, now: NOW, offset_minutes: 330 }, &d.writes).await.unwrap_or_else(|e| panic!("{}", e.1));
    settled(&mut c, "u", TODAY, NOW, 330, Mode::Write).await.unwrap_or_else(|e| panic!("{}", e.1)).unwrap();
    let rows: Vec<(i64, Option<String>, Option<String>)> =
        sqlx::query_as("SELECT amount_paise, period_key, note FROM goal_contributions WHERE goal_id = 'shoes' ORDER BY id").fetch_all(&mut *c).await.unwrap();
    assert_eq!(rows, [(400_000, None, Some(String::new())), (moved, Some("2026-11-30".into()), Some("Moved to the reserve".into())), (-moved, None, Some("Paused".into()))]);
    let linked: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM take_backs t JOIN goal_contributions c ON c.id = t.contribution_id WHERE t.take_back_id = 'tb' AND c.amount_paise = ?")
        .bind(-moved)
        .fetch_one(&mut *c)
        .await
        .unwrap();
    assert_eq!(linked, 1);
    let by: Option<String> = sqlx::query_scalar("SELECT target_date FROM goals WHERE goal_id = 'shoes'").fetch_one(&mut *c).await.unwrap();
    assert_eq!(by.as_deref(), Some("2027-04-01"), "F-I3 b");
}

/// Every goal a write names must be one of the user's envelopes.
#[tokio::test]
async fn execute_never_touches_a_need() {
    let db = household().await;
    let mut c = db.acquire().await.unwrap();
    let x = Exec { user_id: "u", today: TODAY, now: NOW, offset_minutes: 330 };
    let w = [crate::rules::money::wants::WantWrite::AddSkip { goal_id: "em".into(), period_key: date!(2026 - 11 - 30) }];
    assert_eq!(execute(&mut c, &x, &w).await.err().map(|e| e.0.as_u16()), Some(404));
    let skips: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM goal_skips").fetch_one(&mut *c).await.unwrap();
    assert_eq!(skips, 0);
}
