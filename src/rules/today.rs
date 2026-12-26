//! What Today says in words (Stage 5): the alerts, the week's ticks and "how life is going" in one
//! line. Pure: counts in, fixed copy out. Amounts go through `format_inr`; nothing here is relative
//! time, and nothing says "behind" without when it is fixed or what fixes it.

use serde::Serialize;
use time::Month;

use crate::rules::ingest::format_inr;
use crate::rules::money::calendar::month_name;

use crate::rules::week::out::WeekOut;

/// What an alert is about; the order of the variants is the order Today shows them in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum AlertKind {
    Gap,
    Question,
    Texts,
    DidItHappen,
    Duplicates,
}

/// One line of "needs a look": what it says, how many it counts and where it leads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct Alert {
    pub kind: AlertKind,
    pub count: i64,
    pub text: String,
    pub to: String,
}

/// The week's ticks, as Today shows them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct WeekBrief {
    pub gym_days: i64,
    pub gym_target: i64,
    pub healthy_days: i64,
    pub healthy_target: i64,
    pub within_means: bool,
    pub money_tracked: bool,
    pub met: i64,
    pub run: i64,
    /// Anything ticked this week yet.
    pub ticked: bool,
}

/// `GET /api/today`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct TodayOut {
    pub alerts: Vec<Alert>,
    pub week: WeekBrief,
    /// The treat jar's unlocked money; `None` until the jar is wired in (Task 9).
    pub treat_jar_paise: Option<i64>,
    /// The People nudge; `None` until People is wired in (Task 9).
    pub people_nudge: Option<String>,
    /// "2 of 3 this week, a good-week run of 3, and …".
    pub life_line: String,
}

/// An account short of its earmarks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GapIn {
    pub account_id: String,
    pub name: String,
    pub short_paise: i64,
    pub reserve: bool,
    /// `YYYY-MM`.
    pub back_on_track_by: Option<String>,
    pub no_refill_goal: Option<String>,
}

/// The counts the alerts are made of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlertCounts {
    pub gaps: Vec<GapIn>,
    pub questions: i64,
    pub reserve_name: String,
    pub texts: i64,
    pub did_it_happen: i64,
    pub duplicates: i64,
}

/// What the life line is made of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifeIn {
    pub met: i64,
    pub ticked: bool,
    pub run: i64,
    pub jar_unlocked_paise: Option<i64>,
    pub catch_ups_due: Option<i64>,
}

fn plural(n: i64, one: &str, many: &str) -> String {
    if n == 1 { format!("{n} {one}") } else { format!("{n} {many}") }
}

/// "March" from `2027-03`; `None` for anything else.
fn month_of(ym: &str) -> Option<&'static str> {
    let m: u8 = ym.get(5..7)?.parse().ok()?;
    Some(month_name(Month::try_from(m).ok()?))
}

fn gap_text(g: &GapIn) -> String {
    let (name, short) = (&g.name, format_inr(g.short_paise));
    if g.reserve {
        if let Some(month) = g.back_on_track_by.as_deref().and_then(month_of) {
            return format!("{name} is {short} short, back on track by {month}");
        }
        if let Some(goal) = &g.no_refill_goal {
            return format!("{name} is {short} short: give {goal} a date in Goals to set a refill");
        }
    }
    format!("{name} is {short} short: tap to see why")
}

/// The alerts, in the order Today shows them; a zero count gives none.
pub fn alerts(c: &AlertCounts) -> Vec<Alert> {
    let mut out: Vec<Alert> = c
        .gaps
        .iter()
        .filter(|g| g.short_paise > 0)
        .map(|g| Alert { kind: AlertKind::Gap, count: 1, text: gap_text(g), to: format!("/money/accounts#account-{}", g.account_id) })
        .collect();
    let mut push = |kind, count: i64, text: String, to: &str| {
        if count > 0 {
            out.push(Alert { kind, count, text, to: to.to_string() });
        }
    };
    push(AlertKind::Question, c.questions, format!("{} from {} to explain", plural(c.questions, "withdrawal", "withdrawals"), c.reserve_name), "/money#questions");
    push(AlertKind::Duplicates, c.duplicates, format!("{} entered twice", if c.duplicates == 1 { "1 thing looks".to_string() } else { format!("{} things look", c.duplicates) }), "/money#duplicates");
    push(AlertKind::Texts, c.texts, format!("{} joy couldn't read", plural(c.texts, "bank text", "bank texts")), "/money#texts");
    push(AlertKind::DidItHappen, c.did_it_happen, format!("Did it happen? {} to confirm", plural(c.did_it_happen, "date", "dates")), "/joy");
    out
}

/// This week's ticks for Today.
pub fn week_brief(w: &WeekOut) -> WeekBrief {
    WeekBrief {
        gym_days: w.this.gym_days,
        gym_target: w.gym_target,
        healthy_days: w.this.healthy_days,
        healthy_target: w.healthy_target,
        within_means: w.this.within_means,
        money_tracked: w.this.money_tracked,
        met: w.this.met,
        run: w.run,
        ticked: w.this.gym_days + w.this.healthy_days > 0,
    }
}

fn friends(n: i64) -> String {
    const WORDS: [&str; 10] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine"];
    let count = usize::try_from(n).ok().and_then(|i| WORDS.get(i).map(|w| w.to_string())).unwrap_or_else(|| n.to_string());
    if n == 1 { "one friend is due a call".to_string() } else { format!("{count} friends are due a call") }
}

/// How life is going, in one line.
pub fn life_line(l: &LifeIn) -> String {
    let mut parts = vec![if l.met == 0 && !l.ticked { "A fresh week".to_string() } else { format!("{} of 3 this week", l.met) }];
    if l.run >= 2 {
        parts.push(format!("a good-week run of {}", l.run));
    }
    if let Some(p) = l.jar_unlocked_paise.filter(|p| *p > 0) {
        parts.push(format!("treat jar {}", format_inr(p)));
    }
    if let Some(n) = l.catch_ups_due.filter(|n| *n > 0) {
        parts.push(friends(n));
    }
    match parts.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{}, and {last}.", rest.join(", ")),
        Some((only, _)) => format!("{only}."),
        None => String::new(),
    }
}

#[cfg(test)]
#[path = "today_tests.rs"]
mod tests;
