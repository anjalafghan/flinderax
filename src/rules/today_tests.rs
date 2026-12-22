use super::*;

fn life(met: i64, ticked: bool, run: i64, jar: Option<i64>, due: Option<i64>) -> String {
    life_line(&LifeIn { met, ticked, run, jar_unlocked_paise: jar, catch_ups_due: due })
}

#[test]
fn life_line_reads_like_the_spec() {
    assert_eq!(life(2, true, 3, Some(75_000), Some(1)), "2 of 3 this week, a good-week run of 3, treat jar ₹750, and one friend is due a call.");
}

#[test]
fn life_line_fresh_week() {
    assert_eq!(life(0, false, 0, None, None), "A fresh week.");
}

#[test]
fn life_line_drops_empty_parts() {
    assert_eq!(life(3, true, 1, Some(0), Some(0)), "3 of 3 this week.");
    assert_eq!(life(3, true, 1, Some(0), Some(2)), "3 of 3 this week, and two friends are due a call.");
    assert_eq!(life(1, true, 0, None, Some(12)), "1 of 3 this week, and 12 friends are due a call.");
}

#[test]
fn a_ticked_week_with_nothing_met_is_still_a_week() {
    assert_eq!(life(0, true, 0, None, None), "0 of 3 this week.");
}

fn reserve_gap(by: Option<&str>, goal: Option<&str>) -> GapIn {
    GapIn { account_id: "k".into(), name: "Kotak".into(), short_paise: 787_900, reserve: true, back_on_track_by: by.map(Into::into), no_refill_goal: goal.map(Into::into) }
}

fn counts(gaps: Vec<GapIn>, questions: i64, texts: i64, did: i64) -> AlertCounts {
    AlertCounts { gaps, questions, reserve_name: "Kotak".into(), texts, did_it_happen: did, duplicates: 0 }
}

#[test]
fn alerts_in_order_and_worded() {
    let got = alerts(&counts(vec![reserve_gap(Some("2027-03"), None)], 2, 1, 1));
    let kinds: Vec<AlertKind> = got.iter().map(|a| a.kind).collect();
    assert_eq!(kinds, [AlertKind::Gap, AlertKind::Question, AlertKind::Texts, AlertKind::DidItHappen]);
    let texts: Vec<&str> = got.iter().map(|a| a.text.as_str()).collect();
    assert_eq!(texts, ["Kotak is ₹7,879 short, back on track by March", "2 withdrawals from Kotak to explain", "1 bank text joy couldn't read", "Did it happen? 1 date to confirm"]);
    let to: Vec<&str> = got.iter().map(|a| a.to.as_str()).collect();
    assert_eq!(to, ["/money/accounts#account-k", "/money#questions", "/money#texts", "/joy"]);
    assert_eq!(got.iter().map(|a| a.count).collect::<Vec<_>>(), [1, 2, 1, 1]);
}

#[test]
fn plurals() {
    let got = alerts(&counts(vec![], 1, 3, 4));
    let texts: Vec<&str> = got.iter().map(|a| a.text.as_str()).collect();
    assert_eq!(texts, ["1 withdrawal from Kotak to explain", "3 bank texts joy couldn't read", "Did it happen? 4 dates to confirm"]);
}

#[test]
fn a_reserve_gap_without_a_date_says_what_fixes_it() {
    let got = alerts(&counts(vec![reserve_gap(None, Some("Backup"))], 0, 0, 0));
    assert_eq!(got[0].text, "Kotak is ₹7,879 short: give Backup a date in Goals to set a refill");
    let got = alerts(&counts(vec![reserve_gap(None, None)], 0, 0, 0));
    assert_eq!(got[0].text, "Kotak is ₹7,879 short: tap to see why");
}

#[test]
fn another_account_taps_to_see_why() {
    let other = GapIn { account_id: "h".into(), name: "HDFC".into(), short_paise: 150_000, reserve: false, back_on_track_by: Some("2027-03".into()), no_refill_goal: Some("Backup".into()) };
    let got = alerts(&counts(vec![other], 0, 0, 0));
    assert_eq!(got[0].text, "HDFC is ₹1,500 short: tap to see why");
    assert_eq!(got[0].to, "/money/accounts#account-h");
}

#[test]
fn no_alert_for_zero() {
    assert_eq!(alerts(&counts(vec![], 0, 0, 0)), []);
}

#[test]
fn no_alert_says_behind() {
    for q in 0..3 {
        for t in 0..3 {
            for d in 0..3 {
                for gap in [None, Some(reserve_gap(Some("2027-03"), None)), Some(reserve_gap(None, Some("Backup"))), Some(reserve_gap(None, None))] {
                    for a in alerts(&counts(gap.into_iter().collect(), q, t, d)) {
                        assert!(!a.text.to_lowercase().contains("behind"), "{}", a.text);
                        if a.kind == AlertKind::Gap {
                            assert!(["back on track by", "give ", "tap to see why"].iter().any(|s| a.text.contains(s)), "{}", a.text);
                        }
                    }
                }
            }
        }
    }
}
