//! Properties of the walk and the answer: whatever the input, month 0 is the live plan's own
//! figures, every month's room is never negative, the walk steps one pay period at a time, and
//! afford's how line always sums and never names anything but an envelope.

use proptest::prelude::*;
use time::Duration;

use super::*;
use crate::rules::money::ahead::{now, walk, AHEAD_MONTHS, SAVE_UP_SHARE_BPS};
use crate::rules::money::calendar::month_index;
use crate::rules::money::input::{EmiIn, GoalBucket, PlanInput};
use crate::rules::money::plan;
use crate::rules::money::plan_props::input;

prop_compose! {
    /// The plan properties' inputs, with card EMIs and a pay day of any day of the month.
    fn with_emis()(mut i in input(), emis in prop::collection::vec((0i64..2_000_000, 0i64..8, -3i32..3), 0..3), pay_day in 1u8..=31, ahead in 0i64..40) -> PlanInput {
        i.today += Duration::days(ahead);
        for inc in &mut i.incomes {
            inc.day = pay_day;
        }
        i.emis = emis
            .into_iter()
            .enumerate()
            .map(|(n, (monthly, left, from))| EmiIn { card_id: format!("c{n}"), monthly, remaining: monthly * left, months_left: left, as_of_month: month_index(i.today) + from })
            .collect();
        i
    }
}

fn an_ask() -> impl Strategy<Value = AffordAsk> {
    let pay = prop_oneof![Just(Pay::Now), (1i64..=24, 0i64..=6_000, 0i64..100_000).prop_map(|(months, rate_bps, fee_paise)| Pay::Emi { months, rate_bps, fee_paise })];
    let when = prop_oneof![Just(When::Now), (-2i32..14).prop_map(When::Month)];
    // Prices up to ₹20 crore, and often small ones, which steps can make fit (M5 b).
    let price = prop_oneof![1i64..20_000_000_000, 1i64..3_000_000];
    (price, pay, when, prop::option::of(0usize..6)).prop_map(|(price_paise, pay, when, envelope)| AffordAsk {
        price_paise,
        pay,
        when,
        envelope_id: envelope.map(|g| format!("g{g}")),
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn prop_walk_month_zero_is_the_live_plan(i in with_emis()) {
        let p = plan(&i);
        let m = now(&i, &p);
        prop_assert_eq!(m.personal_paise, p.budget.personal.paise);
        prop_assert_eq!(m.start, p.period.start);
        if let Some(label) = &p.period.label {
            prop_assert_eq!(&m.label, label);
        }
        let live: Vec<(String, i64)> = p.budget.goals.iter().filter(|g| g.bucket == GoalBucket::Wants).map(|g| (g.id.clone(), g.this_month_paise)).collect();
        prop_assert_eq!(m.envelopes.iter().map(|e| (e.0.clone(), e.3)).collect::<Vec<_>>(), live);
        let w = walk(&i, &p, AHEAD_MONTHS);
        prop_assert_eq!(w.len(), AHEAD_MONTHS);
        prop_assert_eq!(w[0].start, p.period.until);
        let mut prev = &m;
        let budgets=crate::rules::money::ahead::walk_budgets(&i,&p,AHEAD_MONTHS);
        for (month,b) in std::iter::once(&m).chain(&w).zip(std::iter::once(&p.budget).chain(&budgets)) {
            prop_assert!(month.room_paise >= 0, "{:?}", month);
            let room = i128::from(month.personal_paise.saturating_sub(month.emis_paise).max(0)) * i128::from(SAVE_UP_SHARE_BPS) / 10_000;
            let cash=crate::rules::money::planning::capacity(b,&i.planning,0).saturating_sub(month.emis_paise).max(0);
            prop_assert_eq!(i128::from(month.room_paise), room.min(i128::from(cash)));
            prop_assert!(month.envelopes.iter().all(|e| e.3 >= 0));
        }
        for month in &w {
            prop_assert!(month.start > prev.start && month.month > prev.month, "{:?} after {:?}", month, prev);
            prev = month;
        }
    }

    #[test]
    fn prop_afford_sums_and_names_only_envelopes(mut i in with_emis(), ask in an_ask(), squeeze in prop::option::of((0i64..10_000, 100_000i64..2_000_000))) {
        let mut p = plan(&i);
        // M5 (b): in some cases personal money free is below this period's EMI instalment held
        // back (as the owner's was), so what is owed is said and the S3-R31 sentence is checked.
        // An EMI runs this period (one is added when none does).
        if let Some((bps, monthly)) = squeeze {
            let held_of = |i: &PlanInput, p: &crate::rules::money::Plan| {
                crate::rules::money::ahead::held_now(i, crate::rules::money::calendar::money_month(p.period.start, i.settings.household.pays_next_month_from_day))
            };
            if held_of(&i, &p) <= 0 {
                let month = crate::rules::money::calendar::money_month(p.period.start, i.settings.household.pays_next_month_from_day);
                i.emis.push(EmiIn { card_id: "squeeze".into(), monthly, remaining: monthly * 3, months_left: 3, as_of_month: month });
                p = plan(&i);
            }
            let left = i64::try_from(i128::from(held_of(&i, &p)) * i128::from(bps) / 10_000).unwrap_or(0);
            (p.spending.personal_left_paise, p.safe_to_spend.paise) = (left, left);
        }
        prop_assert_eq!(check(&ask), Ok(()));
        let v = afford(&i, &p, &ask);
        prop_assert!(v.how.sums(), "{:?}", v.how);
        if v.how.result_label == "Short" {
            prop_assert!(v.how.result_paise > 0, "a Short is a positive shortfall: {:?}", v.how);
        }
        for s in &v.steps {
            prop_assert!(i.goals.iter().any(|g| g.id == s.goal_id && g.bucket == GoalBucket::Wants), "{:?}", s);
            prop_assert!(s.paise > 0);
            prop_assert!(ask.envelope_id.as_deref() != Some(s.goal_id.as_str()), "the named envelope is never a step");
        }
        // S3-R31: what is owed beyond personal money free is said once, and a FitsIf's sentence is
        // true: the steps (with the named envelope, when there is one) free at least that.
        let term = |l: &str| v.how.terms.iter().find(|t| t.label == l).map_or(0, |t| t.paise);
        let owed = -(term("Personal money free") + term("Coming back from envelopes") + term("EMI instalment held back"));
        if owed > 0 && !matches!(v.verdict, Verdict::EmiFits | Verdict::EmiRisky | Verdict::EmiTooMuch) {
            // M5 (a): named only when it gives more than ₹0.
            let named = ask.envelope_id.as_deref().and_then(|id| i.goals.iter().find(|g| g.id == id && g.bucket == GoalBucket::Wants)).map(|g| g.name.clone()).filter(|n| term(n) > 0);
            if v.verdict == Verdict::FitsIf {
                let steps: i64 = v.steps.iter().map(|s| s.paise).sum();
                let who = named.as_deref().map_or("these steps".to_string(), |n| format!("{n} and these steps"));
                prop_assert!(v.say.starts_with(&format!("{} of what {who} free goes to", format_inr(owed))), "{:?}", v);
                prop_assert!(steps + named.as_deref().map_or(0, term) >= owed, "{:?}", v);
            } else {
                prop_assert!(v.say.starts_with(&format!("{} of this month's EMI instalment", format_inr(owed))), "{:?}", v);
            }
        }
        let w = walk(&i, &p, AHEAD_MONTHS);
        match v.verdict {
            Verdict::FitsLater => {
                let k = w.iter().position(|m| Some(m.start) == v.month).map(|k| k + 1);
                prop_assert!(k.is_some(), "{:?}", v.month);
                prop_assert!(v.monthly_paise.saturating_mul(k.unwrap_or(0) as i64) >= ask.price_paise.saturating_sub(named_saved(&i, &p, &ask)));
                prop_assert_eq!(v.new_envelope.as_ref().map(|e| (e.monthly_paise, Some(e.by))), Some((v.monthly_paise, v.month)));
            }
            Verdict::EmiFits | Verdict::EmiRisky | Verdict::EmiTooMuch => prop_assert!(v.steps.is_empty() && v.emi.is_some()),
            _ => prop_assert!(v.month.is_none()),
        }
    }
}

fn named_saved(i: &PlanInput, p: &crate::rules::money::Plan, ask: &AffordAsk) -> i64 {
    let Some(id) = ask.envelope_id.as_deref() else { return 0 };
    if !i.goals.iter().any(|g| g.id == id && g.bucket == GoalBucket::Wants) {
        return 0;
    }
    p.budget.goals.iter().find(|g| g.id == id).map_or(0, |g| g.saved_paise.max(0))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    /// Money on its way back is never offered twice (ruling 2026-12-22-left-to-spend): what fits
    /// now without a step is there once every take back has landed, with everything it is needed for
    /// already paid.
    #[test]
    fn prop_what_fits_now_is_there_once_the_money_lands(i in input(), price in 1i64..3_000_000) {
        let p = plan(&i);
        let v = afford(&i, &p, &AffordAsk { price_paise: price, when: When::Now, envelope_id: None, pay: Pay::Now });
        if v.verdict == Verdict::FitsNow {
            let mut landed = i.clone();
            for t in p.wants.take_backs.iter().filter(|t| t.can_move) {
                if let Ok(d) = decide(&landed, &p, &WantAction::MovedBack { take_back_id: t.id.clone() }, &mut String::new) {
                    apply(&mut landed, &d.writes);
                }
            }
            let after = plan(&landed);
            prop_assert!(raw_free(&after) >= price, "{} fits, {} is there", price, raw_free(&after));
        }
    }

    /// The steps of an answer really make it fit: once they are made and their money has landed,
    /// the price is there to spend, so asking again never proposes more (S3-R35).
    #[test]
    fn prop_the_steps_make_it_fit(i in with_emis(), price in 1i64..3_000_000) {
        let p = plan(&i);
        let ask = AffordAsk { price_paise: price, when: When::Now, envelope_id: None, pay: Pay::Now };
        let v = afford(&i, &p, &ask);
        if v.verdict == Verdict::FitsIf {
            let mut done = landed(&i, &p);
            for (n, s) in v.steps.iter().enumerate() {
                let now = plan(&done);
                let writes = match s.kind {
                    StepKind::Pause => decide(&done, &now, &WantAction::Pause { goal_id: s.goal_id.clone() }, &mut String::new).map(|d| d.writes),
                    StepKind::TakeBack => take_back_writes(&done, &now, &s.goal_id, s.paise, &format!("step{n}")),
                };
                prop_assert!(writes.is_ok(), "{:?}: {:?}", s, writes);
                apply(&mut done, &writes.unwrap_or_default());
            }
            let there = raw_free(&plan(&landed(&done, &plan(&done))));
            prop_assert!(there.saturating_sub(held_now(&i, crate::rules::money::budget::money_month_for(&i, p.period.start))) >= price, "{} there for {}: {:?}", there, price, v);
        }
    }
}
