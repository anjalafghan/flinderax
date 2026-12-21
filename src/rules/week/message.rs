//! The end-of-week words, in the app and in the evening push. Fixed copy. The push carries counts
//! only, never a name or an amount.

use time::Date;

use super::{ordinal, Verdict};
use crate::rules::ingest::format_inr;

/// The good-week sentence without the jar.
fn good_words(run: i64) -> String {
    if run >= 2 { format!("3 of 3 this week, your {} good week in a row.", ordinal(run)) } else { "3 of 3 this week: a good week.".to_string() }
}

/// What the ticks still missing are called, joined with " and ".
fn missing(v: &Verdict) -> String {
    [(v.gym_met, "the gym"), (v.healthy_met, "eating well"), (v.within_means, "spending within your means")]
        .iter()
        .filter(|(met, _)| !met)
        .map(|(_, words)| *words)
        .collect::<Vec<_>>()
        .join(" and ")
}

/// The in-app words for a week that has ended. `run` is the good weeks in a row ending with it;
/// `jar_unlocked` the treat jar's unlocked money, `None` with no jar or before it starts (then the
/// jar sentence is left out, S4-R8); `next_week_starts` the next week's first day.
pub fn end_of_week(v: &Verdict, run: i64, jar_unlocked: Option<i64>, next_week_starts: Date) -> String {
    if v.good {
        match jar_unlocked {
            Some(jar) => format!("{} Treat jar {}.", good_words(run), format_inr(jar)),
            None => good_words(run),
        }
    } else if v.met > 0 {
        format!("{} of 3 this week, nearly there. Next week, {} makes it a good one.", v.met, missing(v))
    } else {
        format!(
            "A fresh week starts {}. The gym, eating well and spending within your means make it a good one.",
            next_week_starts.weekday()
        )
    }
}

/// The evening push's words: counts only, never the jar's amount.
pub fn end_of_week_push(v: &Verdict, run: i64) -> String {
    if v.good { good_words(run) } else { format!("{} of 3 this week. Next week is a fresh start.", v.met) }
}
