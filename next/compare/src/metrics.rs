//! The figures both engines are compared on, and the allow-list that explains a difference.

use std::collections::BTreeMap;

use time::Date;

pub type Metrics = BTreeMap<String, i64>;

/// The old engine's figures.
pub fn old(input: &joy::planner::PlanInput, s: &joy::planner::Summary) -> Metrics {
    use joy::planner::{Bucket, Status, monthly_equivalent, month_index};
    let mut m = Metrics::new();
    let status = match s.status {
        Status::Green => 0,
        Status::Yellow => 1,
        Status::Red => 2,
    };
    let b = &s.budget;
    let mi = month_index(input.today);
    let wants_listed: i64 = input.commitments.iter().filter(|c| c.bucket == Bucket::Wants).map(|c| monthly_equivalent(c, mi)).sum();
    headline(&mut m, (s.safe_to_spend_paise, s.per_week_paise, status, s.days_left));
    budget(&mut m, [b.income_paise, b.needs_paise, b.spending_paise, b.savings_paise, b.sip_paise, b.allocation_paise, b.needs_goals_paise, b.wants_goals_paise]);
    // D8: the new personal figure takes the wants paid as fixed payments off the old allowance.
    put(&mut m, "budget.personal", s.spending.personal_allowance_paise - wants_listed);
    let sp = &s.spending;
    spending(&mut m, [sp.left_paise, sp.personal_left_paise, sp.overspend_paise, sp.spent_paise], sp.dates.map(|d| d.left_paise));
    put(&mut m, "pots.spending.free", s.pots.spending.free_paise);
    put(&mut m, "reserve.free_before_goals", s.pots.reserve.free_savings_paise);
    for g in &b.goals {
        put(&mut m, &format!("goal.{}.this_month", g.id), g.this_month_paise);
        put(&mut m, &format!("goal.{}.saved", g.id), g.saved_paise);
    }
    for c in &input.cards {
        put(&mut m, &format!("card.{}.due_now", c.card_id), c.due_now);
        put(&mut m, &format!("card.{}.next_bill_est", c.card_id), c.next_bill_est);
    }
    for sp in &input.spread {
        put(&mut m, &format!("spread.{}.paid", sp.commitment_id), sp.paid);
    }
    if let Some(d) = &s.dates_pot {
        put(&mut m, "dates_pot.budget", d.budget_paise);
        put(&mut m, "dates_pot.left", d.left_paise);
    }
    for a in &input.accounts {
        put(&mut m, &format!("account.{}.balance", a.id), a.balance);
    }
    m
}

/// The new engine's figures, under the same keys.
pub fn new(input: &joy_next::rules::money::input::PlanInput, p: &joy_next::rules::money::Plan) -> Metrics {
    use joy_next::rules::money::{
        earmarks::{EarmarkKind, card_home},
        input::{Accounts, Role},
        period::Status,
    };
    let mut m = Metrics::new();
    let status = match p.status {
        Status::Green => 0,
        Status::Yellow => 1,
        Status::Red => 2,
    };
    let b = &p.budget;
    headline(&mut m, (p.safe_to_spend.paise, p.per_week.paise, status, p.period.days_left));
    budget(&mut m, [b.income_paise, b.needs_paise, b.spending_paise, b.savings_paise, b.sip_paise, b.allocation_paise, b.needs_goals_paise, b.wants_goals_paise]);
    put(&mut m, "budget.personal", b.personal.paise);
    let sp = &p.spending;
    spending(&mut m, [sp.left_paise, sp.personal_left_paise, sp.overspend_paise, sp.spent_paise], sp.dates.map(|d| d.left_paise));
    put(&mut m, "pots.spending.free", p.cash.free);
    // D1: the old figure counted every card bill against the reserve. The new reserve earmarks only
    // what was moved for the cards; the rest waits in the spending account as "card money to move".
    // Taking that back off, and adding the goals' earmarks (and the treat jar's, Stage 4) back, gives
    // the old figure's meaning.
    let accts = Accounts::of(&input.accounts);
    let reserve: i64 = p
        .accounts
        .iter()
        .filter(|a| a.role == Role::Reserve && accts.reserve.iter().any(|r| r.id == a.account_id))
        .map(|a| {
            let goals: i64 = a.earmarks.iter().filter(|e| matches!(e.kind, EarmarkKind::NeedGoal | EarmarkKind::Envelope | EarmarkKind::TreatJar)).map(|e| e.paise).sum();
            // Each card's money to move, from the card it is (looked up by id), paid from this account.
            let to_move: i64 = p
                .cards
                .iter()
                .filter(|out| {
                    let pay_from = input.cards.iter().find(|c| c.card_id == out.card_id).and_then(|c| c.pay_from.as_deref());
                    card_home(pay_from, input, &accts) == Some(a.account_id.as_str())
                })
                .map(|out| out.to_move_paise)
                .sum();
            a.free.paise + goals - to_move
        })
        .sum();
    put(&mut m, "reserve.free_before_goals", reserve);
    for g in &b.goals {
        put(&mut m, &format!("goal.{}.this_month", g.id), g.this_month_paise);
        put(&mut m, &format!("goal.{}.saved", g.id), g.saved_paise);
    }
    for c in &p.cards {
        put(&mut m, &format!("card.{}.due_now", c.card_id), c.due_now_paise);
        put(&mut m, &format!("card.{}.next_bill_est", c.card_id), c.next_bill_est_paise);
    }
    for s in &sp.spread_paid {
        put(&mut m, &format!("spread.{}.paid", s.commitment_id), s.paid_paise);
    }
    if let Some(d) = &p.dates_pot {
        put(&mut m, "dates_pot.budget", d.budget_paise);
        put(&mut m, "dates_pot.left", d.left_paise);
    }
    for a in &input.accounts {
        put(&mut m, &format!("account.{}.balance", a.id), a.balance);
    }
    m
}

/// The old loader reads the Dates month on the real clock (`joy::local_payload` through SQLite
/// `'localtime'`, `joy::dates_saving` through `today_local()`), so on a past day it sees today's
/// Dates. The checker corrects that by giving the old engine the new loader's Dates month for the
/// day compared (S2-R43): the same budget, partner share and spending, so the figures built on it
/// are compared every day.
/// Whether day `d` needs that correction: only a day before the month the checker runs in. In the
/// run's own month the old loader's real-clock read is that month, so the two Dates loaders are
/// compared as they are.
pub fn corrects_dates(d: Date, today: Date) -> bool {
    (d.year(), d.month()) < (today.year(), today.month())
}

pub fn old_dates(new: &joy_next::rules::money::input::PlanInput) -> Option<joy::planner::DatesIn> {
    new.dates.map(|d| joy::planner::DatesIn { budget: d.budget, partner_covers: d.partner_covers, spent: d.spent })
}

fn put(m: &mut Metrics, key: &str, v: i64) {
    m.insert(key.to_string(), v);
}

fn headline(m: &mut Metrics, (safe, per_week, status, days_left): (i64, i64, i64, i64)) {
    put(m, "safe_to_spend", safe);
    put(m, "per_week", per_week);
    put(m, "status", status);
    put(m, "days_left", days_left);
}

fn budget(m: &mut Metrics, v: [i64; 8]) {
    for (k, v) in ["income", "needs", "spending", "savings", "sip", "allocation", "needs_goals", "wants_goals"].into_iter().zip(v) {
        put(m, &format!("budget.{k}"), v);
    }
}

fn spending(m: &mut Metrics, v: [i64; 4], dates_left: Option<i64>) {
    for (k, v) in ["left", "personal_left", "overspend", "spent"].into_iter().zip(v) {
        put(m, &format!("spending.{k}"), v);
    }
    if let Some(d) = dates_left {
        put(m, "spending.dates.left", d);
    }
}

/// Every key either side has where the two differ.
pub fn diffs(day: Date, user: usize, old: &Metrics, new: &Metrics) -> Vec<Diff> {
    let mut keys: Vec<&String> = old.keys().chain(new.keys()).collect();
    keys.sort();
    keys.dedup();
    keys.into_iter()
        .filter_map(|k| {
            let (o, n) = (old.get(k).copied(), new.get(k).copied());
            (o != n).then(|| Diff { day, user, metric: k.clone(), old: o, new: n })
        })
        .collect()
}

/// One figure that differs on one day for one user (`None`: the figure is missing on that side).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diff {
    pub day: Date,
    pub user: usize,
    pub metric: String,
    pub old: Option<i64>,
    pub new: Option<i64>,
}

impl Diff {
    /// New less old, a missing figure counting as 0.
    pub fn amount(&self) -> i64 {
        self.new.unwrap_or(0) - self.old.unwrap_or(0)
    }

    /// `<day> user#<n> <metric> old=<paise> new=<paise> diff=<paise>`.
    pub fn line(&self) -> String {
        let show = |v: Option<i64>| v.map_or("none".to_string(), |v| v.to_string());
        format!("{} user#{} {} old={} new={} diff={}", self.day, self.user, self.metric, show(self.old), show(self.new), self.amount())
    }
}

/// One allow-list line: `<metric glob>\t<from>..<to or *>\t<code>\t<reason>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub glob: String,
    pub from: Option<Date>,
    pub to: Option<Date>,
    pub code: String,
    pub reason: String,
}

impl Rule {
    pub fn covers(&self, d: &Diff) -> bool {
        self.from.is_none_or(|f| d.day >= f) && self.to.is_none_or(|t| d.day <= t) && glob(&self.glob, &d.metric)
    }
}

/// The spec's removed features (`removed:<feature>`).
const REMOVED: &[&str] = &[
    "forecast", "life", "lifeline", "road", "tax", "education", "work", "wedding", "couple-goals", "insights", "projection", "what-if", "quiet-marks", "vetoes",
    "reward-fund", "checkin", "calibration",
];

/// A code is one of the plan's intended deviations (Stage 2's `D1`..`D8`, Stage 3's `E1`
/// envelopes always earmark in the reserve, `E2` a pause after the monthly move is a take back),
/// a removed feature (`removed:<feature>`), or a ruling made since the plan (`R:S2-R<n>`,
/// Stage 6's `R:S6-R<n>`, or Stage 7's `R:S7-T<n>`).
fn valid_code(code: &str) -> bool {
    if let Some(n) = code.strip_prefix('D') {
        return matches!(n, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8");
    }
    if let Some(n) = code.strip_prefix('E') {
        return matches!(n, "1" | "2");
    }
    // Stage 4: G1 the plan by money month (the days from a payday to the 1st), G2 the treat line.
    if let Some(n) = code.strip_prefix('G') {
        return matches!(n, "1" | "2");
    }
    if let Some(f) = code.strip_prefix("removed:") {
        return REMOVED.contains(&f);
    }
    // A ruling: Stage 2's, Stage 6's (the payments model, S6-R1 card EMIs counted first), or one
    // of Stage 7's made while building (`R:S7-T<n>`: S7-T4 the merged tags).
    if let Some(r) = code.strip_prefix("R:S2-R").or_else(|| code.strip_prefix("R:S6-R")).or_else(|| code.strip_prefix("R:S7-T")) {
        return !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit());
    }
    false
}

fn day_or_any(s: &str) -> anyhow::Result<Option<Date>> {
    if s == "*" {
        return Ok(None);
    }
    let fmt = time::macros::format_description!("[year]-[month]-[day]");
    Ok(Some(Date::parse(s, fmt).map_err(|e| anyhow::anyhow!("bad day {s:?}: {e}"))?))
}

pub fn parse_rules(text: &str) -> anyhow::Result<Vec<Rule>> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim_end();
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let bad = |why: &str| anyhow::anyhow!("allow-list line {}: {why}", n + 1);
        let f: Vec<&str> = line.splitn(4, '\t').collect();
        let [glob, range, code, reason] = f[..] else { return Err(bad("needs four tab-separated fields: glob, from..to, code, reason")) };
        let (from, to) = range.split_once("..").ok_or_else(|| bad("the range is <from>..<to>"))?;
        if !valid_code(code) {
            return Err(bad(&format!("{code:?} is not D1-D8, E1-E2, G1-G2, removed:<feature>, R:S2-R<n> or R:S6-R<n>")));
        }
        if reason.trim().is_empty() || glob.is_empty() {
            return Err(bad("a rule needs a glob and a reason"));
        }
        out.push(Rule { glob: glob.into(), from: day_or_any(from)?, to: day_or_any(to)?, code: code.into(), reason: reason.trim().into() });
    }
    Ok(out)
}

/// `*` matches any run of characters (dots included); everything else matches itself.
fn glob(pattern: &str, s: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == s;
    }
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if !s.starts_with(first) || s.len() < first.len() + last.len() || !s.ends_with(last) {
        return false;
    }
    let mut rest = &s[first.len()..s.len() - last.len()];
    for p in &parts[1..parts.len() - 1] {
        match rest.find(p) {
            Some(i) => rest = &rest[i + p.len()..],
            None => return false,
        }
    }
    true
}

/// Whether the new engine budgets `input`'s day by a money month other than its calendar month
/// (G1, S4-R3): the days from a payday on to the 1st (pay on the 20th or later), or from the 1st up to
/// an earlier payday. Only such a day can carry a G1 difference.
pub fn is_g1_day(input: &joy_next::rules::money::input::PlanInput) -> bool {
    use joy_next::rules::money::{budget::period_money_month, calendar::month_index, period::Period};
    period_money_month(&Period::of(input.today, &input.incomes), input) != month_index(input.today)
}

/// The first rule that covers `d`.
pub fn rule_for<'a>(d: &Diff, rules: &'a [Rule]) -> Option<&'a Rule> {
    rules.iter().find(|r| r.covers(d))
}

/// Every difference with its code, or the lines no rule explains.
pub fn classify(diffs: Vec<Diff>, rules: &[Rule]) -> Result<Vec<(Diff, String)>, String> {
    let unexplained: Vec<String> = diffs.iter().filter(|d| rule_for(d, rules).is_none()).map(|d| format!("{} UNEXPLAINED", d.line())).collect();
    if !unexplained.is_empty() {
        return Err(unexplained.join("\n"));
    }
    Ok(diffs
        .into_iter()
        .map(|d| {
            let code = rule_for(&d, rules).map(|r| r.code.clone()).unwrap_or_default();
            (d, code)
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;
    use time::macros::date;

    fn keys(m: &Metrics) -> Vec<&str> {
        m.keys().map(String::as_str).collect()
    }

    #[test]
    fn same_fixture_same_keys() {
        let (oi, ni) = (fixture::old::busy(fixture::OCT5), fixture::new::busy(fixture::OCT5));
        let (o, n) = (old(&oi, &joy::planner::compute(&oi)), new(&ni, &joy_next::rules::money::plan(&ni)));
        assert_eq!(keys(&o), keys(&n));
        for k in ["safe_to_spend", "per_week", "status", "days_left", "budget.personal", "reserve.free_before_goals", "pots.spending.free", "card.visa.due_now", "account.kotak.balance"] {
            assert!(o.contains_key(k), "{k} missing");
        }
        // The golden scenarios agree figure for figure (the new golden test lists no deviation).
        assert_eq!(o, n);
    }

    #[test]
    fn same_keys_with_a_goal() {
        let (mut oi, mut ni) = (fixture::old::busy(fixture::OCT5), fixture::new::busy(fixture::OCT5));
        oi.goals.push(joy::planner::goals::GoalIn {
            id: "g1".into(),
            name: "Backup".into(),
            target: 10_000_000,
            saved: 2_000_000,
            saved_before: 2_000_000,
            by: Some(date!(2027 - 06 - 01)),
            priority: 1,
            bucket: joy::planner::goals::GoalBucket::Needs,
            to_buy: false,
            skipped: false,
            keep: false,
        });
        ni.goals.push(joy_next::rules::money::input::GoalIn {
            saved: 2_000_000,
            saved_before: 2_000_000,
            by: Some(date!(2027 - 06 - 01)),
            to_buy: false,
            ..joy_next::rules::money::input::GoalIn::new("g1", "Backup", 10_000_000, 1, joy_next::rules::money::input::GoalBucket::Needs)
        });
        let (o, n) = (old(&oi, &joy::planner::compute(&oi)), new(&ni, &joy_next::rules::money::plan(&ni)));
        assert!(o.contains_key("goal.g1.saved") && o.contains_key("goal.g1.this_month"));
        assert_eq!(keys(&o), keys(&n));
    }

    /// Stage 4 Task 11: the treat jar's earmark is reserve savings in the old figure's meaning, so a
    /// ₹1,000 jar leaves `reserve.free_before_goals` as it was.
    #[test]
    fn the_jar_is_reserve_savings_for_the_old_meaning() {
        use joy_next::rules::money::treat_jar::{JarEntryIn, JarMonthIn, TreatIn};
        let plain = fixture::new::busy(fixture::OCT5);
        let key = joy_next::rules::money::plan(&plain).period.start;
        let mut jar = plain.clone();
        jar.treat = TreatIn {
            since: Some(key),
            setting_paise: 100_000,
            months: vec![JarMonthIn { period_key: key, budget: 100_000, on: key, at: format!("{key}T05:00:00Z") }],
            fills: vec![JarEntryIn { period_key: key, move_ref: format!("tap:{key}"), amount: 100_000, on: key, at: format!("{key}T05:00:00Z"), goal_id: None }],
            ..Default::default()
        };
        let p = joy_next::rules::money::plan(&jar);
        assert_eq!(p.treat_jar.balance_paise, 100_000, "the fixture must really hold a ₹1,000 jar");
        let (a, b) = (new(&plain, &joy_next::rules::money::plan(&plain)), new(&jar, &p));
        assert_eq!(a.get("reserve.free_before_goals"), b.get("reserve.free_before_goals"));
    }

    fn diff(day: Date, metric: &str) -> Diff {
        Diff { day, user: 1, metric: metric.into(), old: Some(1), new: Some(2) }
    }

    #[test]
    fn only_days_before_the_runs_month_get_the_new_dates_month() {
        let today = date!(2026 - 12 - 11);
        assert!(corrects_dates(date!(2026 - 11 - 30), today));
        assert!(corrects_dates(date!(2025 - 12 - 15), today));
        // In the run's own month the old loader's real-clock read is the right month: compared as is.
        assert!(!corrects_dates(date!(2026 - 12 - 01), today));
        assert!(!corrects_dates(date!(2026 - 12 - 11), today));
    }

    #[test]
    fn the_old_engine_gets_the_days_dates_month() {
        let mut ni = fixture::new::busy(fixture::OCT5);
        assert_eq!(old_dates(&ni), None);
        ni.dates = Some(joy_next::rules::money::input::DatesIn { carry: 0, budget: 1_600_000, partner_covers: 600_000, spent: 41_900 });
        assert_eq!(old_dates(&ni), Some(joy::planner::DatesIn { budget: 1_600_000, partner_covers: 600_000, spent: 41_900 }));
    }

    #[test]
    fn unexplained_fails() {
        let rules = parse_rules("goal.*.saved\t2026-12-01..*\tD5\tanswered withdrawals draw on goals\n").unwrap();
        let err = classify(vec![diff(date!(2026 - 12 - 09), "goal.g1.saved"), diff(date!(2026 - 12 - 09), "safe_to_spend")], &rules).unwrap_err();
        assert!(err.contains("safe_to_spend"), "{err}");
        assert!(!err.contains("goal.g1.saved"), "{err}");
        let ok = classify(vec![diff(date!(2026 - 12 - 09), "goal.g1.saved")], &rules).unwrap();
        assert_eq!(ok[0].1, "D5");
    }

    #[test]
    fn glob_and_range_match() {
        let rules = parse_rules("# comment\n\ngoal.*.saved\t2026-12-01..*\tD5\tdraws\n").unwrap();
        assert_eq!(rules.len(), 1);
        assert!(classify(vec![diff(date!(2026 - 12 - 09), "goal.g1.saved")], &rules).is_ok());
        assert!(classify(vec![diff(date!(2026 - 11 - 30), "goal.g1.saved")], &rules).is_err());
        assert!(classify(vec![diff(date!(2026 - 12 - 09), "goal.g1.this_month")], &rules).is_err());
        let closed = parse_rules("account.*.balance\t2026-01-01..2026-01-31\tD1\tx\n").unwrap();
        assert!(classify(vec![diff(date!(2026 - 01 - 31), "account.a.balance")], &closed).is_ok());
        assert!(classify(vec![diff(date!(2026 - 02 - 01), "account.a.balance")], &closed).is_err());
    }

    /// S4-R3: a G1 day is one the new engine budgets by another month than the calendar's.
    #[test]
    fn g1_days_are_the_money_month_days() {
        let mut ni = fixture::new::busy(fixture::OCT5);
        ni.incomes.truncate(1);
        ni.incomes[0].day = 30;
        for (day, g1) in [(date!(2026 - 11 - 30), true), (date!(2026 - 11 - 29), false), (date!(2026 - 12 - 01), false)] {
            ni.today = day;
            assert_eq!(is_g1_day(&ni), g1, "{day}");
        }
        ni.incomes[0].day = 5;
        for (day, g1) in [(date!(2027 - 01 - 03), true), (date!(2027 - 01 - 05), false), (date!(2026 - 12 - 31), false)] {
            ni.today = day;
            assert_eq!(is_g1_day(&ni), g1, "{day}");
        }
        ni.incomes.clear();
        ni.today = date!(2026 - 12 - 30);
        assert!(!is_g1_day(&ni), "no income: the calendar month");
    }

    /// Stage 4: G1 (the plan by money month) and G2 (the treat line); no other G.
    #[test]
    fn stage4_codes_are_known() {
        assert!(valid_code("G1") && valid_code("G2"));
        for bad in ["G9", "G", "G12", "G0"] {
            assert!(!valid_code(bad), "{bad}");
        }
    }

    #[test]
    fn codes_are_only_the_listed_ones() {
        for ok in ["D1", "D8", "removed:tax", "R:S2-R28"] {
            assert!(parse_rules(&format!("x\t*..*\t{ok}\twhy\n")).is_ok(), "{ok}");
        }
        for bad in ["D9", "bug", "removed:", "R:", "R:whatever"] {
            assert!(parse_rules(&format!("x\t*..*\t{bad}\twhy\n")).is_err(), "{bad}");
        }
        assert!(parse_rules("x\t*..*\tD1\n").is_err(), "a rule needs a reason");
    }

    /// Stage 6 (the payments model): a ruling `R:S6-R<n>`; no other stage's R prefix.
    #[test]
    fn stage6_ruling_codes_are_known() {
        assert!(valid_code("R:S6-R1"));
        for bad in ["R:S6-R", "R:S6-Rx", "R:S7-R1", "R:S6-1"] {
            assert!(!valid_code(bad), "{bad}");
        }
    }

    /// Stage 7 (office travel, simpler tags): a ruling made while building, `R:S7-T<n>`.
    #[test]
    fn stage7_ruling_codes_are_known() {
        assert!(valid_code("R:S7-T4"));
        for bad in ["R:S7-T", "R:S7-Tx", "R:S8-T1"] {
            assert!(!valid_code(bad), "{bad}");
        }
    }

    #[test]
    fn stage3_codes_are_known() {
        let rules = parse_rules("goal.*.saved\t*..*\tE2\tpause after the move is a take back\n").expect("E2 is a Stage 3 code");
        assert!(classify(vec![diff(date!(2026 - 12 - 01), "goal.g.saved")], &rules).is_ok());
        assert!(parse_rules("goal.*.saved\t*..*\tE1\twhy\n").is_ok(), "E1");
        assert!(parse_rules("goal.*.saved\t*..*\tE9\twhy\n").is_err(), "E9 is not a code");
    }
}
