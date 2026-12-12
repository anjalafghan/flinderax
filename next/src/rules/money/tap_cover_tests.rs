//! Tests for `rules::money::tap_cover`: the shapes that broke the incremental matcher (S3-R6),
//! and the invariants over random taps and rows.

use proptest::prelude::*;
use time::{macros::date, Duration};

use super::*;

const DAY: Date = date!(2026 - 12 - 10);

fn tap(id: &str, rupees: i64) -> Tap {
    Tap { id: id.into(), day: DAY, order: id.into(), amount: rupees * 100, from: "hdfc".into(), to: "kotak".into(), held_from: 0, held_to: 0, since: None }
}

/// A row on day `d` (0 = the taps' day): a pair, a credit alone or a debit alone.
fn row(id: &str, rupees: i64, d: i64, debit: bool, credit: bool) -> Row {
    Row {
        id: id.into(),
        to: credit.then(|| "kotak".into()),
        from: debit.then(|| "hdfc".into()),
        day: DAY + Duration::days(d),
        order: id.into(),
        amount: rupees * 100,
        held: 0,
    }
}

fn pair(id: &str, rupees: i64, d: i64) -> Row {
    row(id, rupees, d, true, true)
}

fn credit(id: &str, rupees: i64, d: i64) -> Row {
    row(id, rupees, d, false, true)
}

fn debit(id: &str, rupees: i64, d: i64) -> Row {
    row(id, rupees, d, true, false)
}

/// What a working leaves: each tap's (seen on the spending side, seen on the reserve side), and
/// what of each pair is its own.
struct Outcome {
    seen: Vec<(i64, i64)>,
    own: i64,
    /// The spending account's moves: debits shown, and what each tap stands for beyond them.
    spending_out: i64,
    reserve_in: i64,
}

fn work(taps: &[Tap], rows: &[Row]) -> Outcome {
    let shares = cover(taps, rows);
    let seen: Vec<(i64, i64)> = taps.iter().map(|t| super::seen(t, rows, &shares)).collect();
    let own_total = rows.iter().filter(|r| r.to.is_some() && r.from.is_some()).map(|r| own(r, &shares)).sum();
    let debits: i64 = rows.iter().filter(|r| r.from.is_some()).map(|r| r.amount).sum();
    let credits: i64 = rows.iter().filter(|r| r.to.is_some()).map(|r| r.amount).sum();
    let mut spending_out = debits;
    let mut reserve_in = credits;
    for (t, (f, to)) in taps.iter().zip(&seen) {
        let st = stands(t.amount, *f, *to);
        spending_out += (st - f).max(0);
        reserve_in += (st - to).max(0);
    }
    Outcome { seen, own: own_total, spending_out, reserve_in }
}

#[test]
fn three_taps_a_pair_and_a_credit_alone() {
    // Taps ₹10,000, ₹5,000, ₹3,000; a ₹12,000 pair and a ₹9,000 credit with no debit.
    let taps = [tap("a", 10_000), tap("b", 5_000), tap("c", 3_000)];
    let o = work(&taps, &[pair("p", 12_000, 0), credit("c9", 9_000, 1)]);
    assert_eq!(o.seen, [(1_000_000, 1_000_000), (200_000, 500_000), (0, 300_000)]);
    assert_eq!(o.own, 0, "the credit's other ₹3,000 waits for its debit");
    // HDFC: the ₹12,000 debit and the ₹6,000 the bank shows only on Kotak's side.
    assert_eq!(o.spending_out, 1_800_000);
    assert_eq!(o.reserve_in, 2_100_000, "Kotak is the bank");
}

#[test]
fn two_taps_a_credit_then_a_bigger_pair() {
    // The pair shows the taps first (its debit is seen); the credit alone shows only their last
    // ₹3,000, and its other ₹3,000 waits for a debit. HDFC is down what was tapped.
    let taps = [tap("a", 10_000), tap("b", 5_000)];
    let o = work(&taps, &[credit("c6", 6_000, 0), pair("p", 12_000, 1)]);
    assert_eq!(o.seen, [(1_000_000, 1_000_000), (200_000, 500_000)]);
    assert_eq!(o.own, 0);
    assert_eq!(o.spending_out, 1_500_000);
    assert_eq!(o.reserve_in, 1_800_000, "Kotak is the bank");
    // Without the first tap, the pair covers the ₹5,000 one and the credit is left alone.
    let o = work(&taps[1..], &[credit("c6", 6_000, 0), pair("p", 12_000, 1)]);
    assert_eq!((o.seen[0], o.own, o.spending_out), ((500_000, 500_000), 700_000, 1_200_000));
}

#[test]
fn a_pair_or_a_credit_first_is_the_same() {
    // S3-R4's I-1 both ways round: the ₹7,000 pair and ₹3,000 of the ₹6,000 credit.
    for rows in [[credit("c6", 6_000, 0), pair("p7", 7_000, 1)], [pair("p7", 7_000, 0), credit("c6", 6_000, 1)]] {
        let o = work(&[tap("a", 10_000)], &rows);
        assert_eq!((o.seen[0], o.own, o.spending_out, o.reserve_in), ((700_000, 1_000_000), 0, 1_000_000, 1_300_000));
    }
}

#[test]
fn a_credit_alone_shows_the_reserve_side_for_its_amount() {
    // S3-R9: ₹6,000 into Kotak with no debit shows ₹6,000 of a ₹10,000 tap on Kotak's side, as a
    // pair does; only HDFC's side stays unseen (S2-R20), so Kotak is the bank.
    let o = work(&[tap("a", 10_000)], &[credit("c6", 6_000, 0)]);
    assert_eq!((o.seen[0], o.reserve_in, o.spending_out), ((0, 600_000), 600_000, 600_000));
    let o = work(&[tap("a", 10_000)], &[credit("c4", 4_000, 0)]);
    assert_eq!((o.seen[0], o.reserve_in), ((0, 400_000), 400_000));
    let o = work(&[tap("a", 10_000)], &[credit("c4", 4_000, 0), credit("c3", 3_000, 1)]);
    assert_eq!((o.seen[0], o.reserve_in, o.spending_out), ((0, 700_000), 700_000, 700_000));
    // A debit alone still counts only once the debits reach the tap.
    assert_eq!(work(&[tap("a", 10_000)], &[debit("d6", 6_000, 0)]).seen, [(0, 0)]);
    // With the rest the credits show it all.
    assert_eq!(work(&[tap("a", 10_000)], &[credit("c6", 6_000, 0), credit("c4", 4_000, 1)]).seen, [(0, 1_000_000)]);
    // A credit bigger than the tap shows the tap; its excess waits for its debit (S3-R5).
    let o = work(&[tap("a", 10_000)], &[credit("c12", 12_000, 0)]);
    assert_eq!((o.seen[0], o.own), ((0, 1_000_000), 0));
    // A small credit beside a part and its rest is not taken: the pairs show the tap.
    assert!(cover(&[tap("a", 10_000)], &[pair("p6", 6_000, 0), credit("x", 500, 1), pair("p4", 4_000, 2)]).iter().all(|s| s.row != "x"));
}

#[test]
fn ties_break_by_the_order_given_never_by_id() {
    // S3-R10: two taps recorded in the same second; the one stored first (its rowid, part of
    // `order`) is worked first, whatever their ids.
    for (first, second) in [("zz", "aa"), ("aa", "zz")] {
        let mut a = tap(first, 10_000);
        a.order = "2026-12-10T04:30:00Z#000000000001".into();
        let mut b = tap(second, 5_000);
        b.order = "2026-12-10T04:30:00Z#000000000002".into();
        let shares = cover(&[a, b], &[pair("p12", 12_000, 0)]);
        let of = |id: &str| shares.iter().find(|s| s.tap == id).map_or(0, |s| s.paise);
        assert_eq!((of(first), of(second)), (1_000_000, 200_000));
    }
}

#[test]
fn the_taps_of_a_day_take_the_transfer_that_covers_them() {
    // The production copy, 5 Dec: a card bill tapped as ₹119 and the period's ₹27,659, one ₹27,780
    // transfer for both, a ₹27,000 transfer the same day, and small credits around them.
    let taps = [tap("bill", 119), tap("save", 27_659)];
    let mut rows = vec![pair("p27000", 27_000, 0), pair("p27780", 27_780, 0)];
    for (i, r) in [83, 180, 250, 100, 15, 580, 1, 43].iter().enumerate() {
        rows.push(credit(&format!("small{i}"), *r, i as i64 % 3 - 1));
    }
    let shares = cover(&taps, &rows);
    assert_eq!(
        shares,
        [Share { tap: "bill".into(), row: "p27780".into(), paise: 11_900 }, Share { tap: "save".into(), row: "p27780".into(), paise: 2_765_900 }]
    );
    let o = work(&taps, &rows);
    assert_eq!(o.own, 2_700_000 + 200, "the ₹27,000 transfer and ₹2 are their own");
    // One tap: the smallest pair that covers it, before parts of others.
    let shares = cover(&[tap("a", 10_000)], &[pair("p6", 6_000, 0), pair("p12", 12_000, 1)]);
    assert_eq!(shares, [Share { tap: "a".into(), row: "p12".into(), paise: 1_000_000 }]);
}

#[test]
fn three_taps_three_pairs() {
    let taps = [tap("a", 10_000), tap("b", 5_000), tap("c", 3_000)];
    let o = work(&taps, &[pair("p1", 9_000, 0), pair("p2", 9_000, 0), pair("p3", 3_000, 1)]);
    assert!(o.seen.iter().zip(&taps).all(|((f, t), tap)| *f == tap.amount && *t == tap.amount), "{:?}", o.seen);
    assert_eq!(o.own, 300_000, "₹21,000 moved: ₹18,000 tapped and ₹3,000 its own");
    assert_eq!((o.spending_out, o.reserve_in), (2_100_000, 2_100_000));
}

#[test]
fn two_taps_three_pairs_leave_nothing_unseen() {
    let taps = [tap("a", 10_000), tap("b", 5_000)];
    let o = work(&taps, &[pair("p6", 6_000, 0), pair("p7", 7_000, 0), pair("p4", 4_000, 1)]);
    assert_eq!(o.seen, [(1_000_000, 1_000_000), (500_000, 500_000)]);
    assert_eq!(o.own, 200_000);
    assert_eq!((o.spending_out, o.reserve_in), (1_700_000, 1_700_000));
}

#[test]
fn undoing_the_first_tap_gives_its_part_back() {
    let rows = [pair("p", 20_000, 0)];
    let both = work(&[tap("a", 10_000), tap("b", 5_000)], &rows);
    assert_eq!(both.own, 500_000);
    let undone = work(&[tap("b", 5_000)], &rows);
    assert_eq!(undone.seen, [(500_000, 500_000)]);
    assert_eq!(undone.own, 1_500_000, "the ₹15,000 the first tap had is the pair's own");
}

#[test]
fn an_exact_transfer_is_the_tap_and_parts_go_back() {
    // S2-R23, in either order.
    for rows in [[pair("p6", 6_000, 0), pair("p10", 10_000, 0)], [pair("p10", 10_000, 0), pair("p6", 6_000, 0)]] {
        let shares = cover(&[tap("a", 10_000)], &rows);
        assert_eq!(shares, [Share { tap: "a".into(), row: "p10".into(), paise: 1_000_000 }]);
    }
}

#[test]
fn a_part_leaves_the_rest_unseen_and_the_late_rest_links() {
    let t = [tap("a", 20_000)];
    let o = work(&t, &[pair("p12", 12_000, 0)]);
    assert_eq!(o.seen, [(1_200_000, 1_200_000)]);
    assert_eq!(o.spending_out, 1_200_000, "the tap stands for what the bank showed (S2-R20)");
    // The ₹8,000 rest five days on (S2-R50 b), and not a different amount.
    let o = work(&t, &[pair("p12", 12_000, 0), pair("p8", 8_000, 5)]);
    assert_eq!((o.seen[0], o.own), ((2_000_000, 2_000_000), 0));
    let o = work(&t, &[pair("p12", 12_000, 0), pair("p7", 7_000, 5)]);
    assert_eq!((o.seen[0], o.own), ((1_200_000, 1_200_000), 700_000));
    // A tap shown in full ("I moved less") takes nothing more (S3-R1).
    let less = [tap("a", 12_000)];
    let o = work(&less, &[pair("p12", 12_000, 0), pair("p8", 8_000, 1)]);
    assert_eq!((o.seen[0], o.own), ((1_200_000, 1_200_000), 800_000));
}

#[test]
fn each_side_is_seen_on_its_own() {
    // One credit into Kotak; HDFC paid it as two debits sent to SELF.
    let o = work(&[tap("a", 10_000)], &[debit("d6", 6_000, -1), debit("d4", 4_000, 0), credit("c10", 10_000, 0)]);
    assert_eq!(o.seen, [(1_000_000, 1_000_000)]);
    assert_eq!((o.spending_out, o.reserve_in), (1_000_000, 1_000_000));
    // Taps of one day that one transfer shows (a bill and the spends since).
    let o = work(&[tap("a", 1_000), tap("b", 2_000)], &[credit("c", 3_000, 0)]);
    assert_eq!(o.seen, [(0, 100_000), (0, 200_000)]);
}

#[test]
fn rows_far_away_or_the_other_way_are_not_the_taps() {
    let mut other = pair("x", 10_000, 0);
    other.to = Some("rd".into());
    let o = work(&[tap("a", 10_000)], &[pair("far", 10_000, 4), other, credit("c", 4_000, -4)]);
    assert_eq!(o.seen, [(0, 0)]);
}

#[test]
fn what_others_hold_is_not_free() {
    let mut p = pair("p", 10_000, 0);
    p.held = 600_000;
    let mut t = tap("a", 10_000);
    t.held_to = 300_000;
    t.held_from = 300_000;
    let shares = cover(&[t], &[p]);
    assert_eq!(shares, [Share { tap: "a".into(), row: "p".into(), paise: 400_000 }]);
}

/// S3-R33 (C3): a take back's tap takes a pair from the day the take back was made, however many
/// days before the tap it came (within the question window); a plain tap only within MATCH_DAYS.
#[test]
fn a_take_backs_tap_takes_rows_from_its_take_back_day() {
    let late = Tap { since: Some(DAY - Duration::days(5)), ..tap("tb", 2000) };
    let shares = cover(std::slice::from_ref(&late), &[pair("p", 2000, -5)]);
    assert_eq!(shares, [Share { tap: "tb".into(), row: "p".into(), paise: 200_000 }]);
    // A row from before the take back was made, beyond MATCH_DAYS of the tap, is not its.
    assert!(cover(std::slice::from_ref(&late), &[pair("p", 2000, -6)]).is_empty());
    // Within MATCH_DAYS of the tap stays as it was, even before the take back.
    assert_eq!(cover(&[Tap { since: Some(DAY), ..late.clone() }], &[pair("p", 2000, -3)]).len(), 1);
    // Never past the question window.
    let old = Tap { since: Some(DAY - Duration::days(QUESTION_DAYS)), ..late };
    assert!(cover(&[old], &[pair("p", 2000, -QUESTION_DAYS)]).is_empty());
    // A plain tap: five days is too far.
    assert!(cover(&[tap("t", 2000)], &[pair("p", 2000, -5)]).is_empty());
}

// ---------- properties ----------

fn arb_tap() -> impl Strategy<Value = Tap> {
    (0..6i64, 0..4u8, 1..40i64, 0..2u8, 0..12i64).prop_map(|(d, o, r, h, since)| Tap {
        id: String::new(),
        day: DAY + Duration::days(d),
        order: format!("{o}"),
        amount: r * 50_000,
        from: "hdfc".into(),
        to: if h == 0 { "kotak".into() } else { "rd".into() },
        held_from: 0,
        held_to: 0,
        // Some taps are take backs' (S3-R33): made up to 7 days before the tap.
        since: (since >= 5).then(|| DAY + Duration::days(d) - Duration::days(since - 5)),
    })
}

fn arb_row() -> impl Strategy<Value = Row> {
    (-2..12i64, 0..4u8, 1..40i64, 0..3u8, 0..5i64).prop_map(|(d, o, r, kind, held)| {
        let amount = r * 50_000;
        Row {
            id: String::new(),
            to: (kind != 1).then(|| "kotak".into()),
            from: (kind != 2).then(|| "hdfc".into()),
            day: DAY + Duration::days(d),
            order: format!("{o}"),
            amount,
            held: (held * 50_000).min(amount),
        }
    })
}

fn named(mut taps: Vec<Tap>, mut rows: Vec<Row>) -> (Vec<Tap>, Vec<Row>) {
    for (i, t) in taps.iter_mut().enumerate() {
        t.id = format!("t{i}");
    }
    for (i, r) in rows.iter_mut().enumerate() {
        r.id = format!("r{i}");
    }
    (taps, rows)
}

proptest! {
    #[test]
    fn shares_never_exceed_a_row_or_a_tap(taps in prop::collection::vec(arb_tap(), 0..5), rows in prop::collection::vec(arb_row(), 0..8)) {
        let (taps, rows) = named(taps, rows);
        let shares = cover(&taps, &rows);
        for r in &rows {
            let taken: i64 = shares.iter().filter(|s| s.row == r.id).map(|s| s.paise).sum();
            prop_assert!(taken + r.held <= r.amount, "row {} taken {taken} held {} of {}", r.id, r.held, r.amount);
        }
        for t in &taps {
            let (from, to) = seen(t, &rows, &shares);
            prop_assert!(from <= t.amount && to <= t.amount, "tap {} seen ({from}, {to}) of {}", t.id, t.amount);
            let all: i64 = shares.iter().filter(|s| s.tap == t.id).map(|s| s.paise).sum();
            // A pair shows both sides with one share: together the shares never pass both sides.
            prop_assert!(all <= 2 * t.amount);
        }
        prop_assert!(shares.iter().all(|s| s.paise > 0));
    }

    #[test]
    fn the_order_rows_and_taps_arrive_in_does_not_matter(
        taps in prop::collection::vec(arb_tap(), 0..5),
        rows in prop::collection::vec(arb_row(), 0..8),
        seed in any::<u64>(),
    ) {
        let (taps, rows) = named(taps, rows);
        let want = cover(&taps, &rows);
        let mut shuffled_rows = rows.clone();
        let mut shuffled_taps = taps.clone();
        // A deterministic shuffle from the seed.
        let mut s = seed | 1;
        let mut next = |n: usize| { s ^= s << 13; s ^= s >> 7; s ^= s << 17; (s % n.max(1) as u64) as usize };
        for i in (1..shuffled_rows.len()).rev() { let j = next(i + 1); shuffled_rows.swap(i, j); }
        for i in (1..shuffled_taps.len()).rev() { let j = next(i + 1); shuffled_taps.swap(i, j); }
        prop_assert_eq!(cover(&shuffled_taps, &shuffled_rows), want);
    }

    #[test]
    fn the_balances_add_up(taps in prop::collection::vec(arb_tap(), 0..5), rows in prop::collection::vec(arb_row(), 0..8)) {
        // Every rupee a row shows is either a tap's share or its own (or still free on a credit or a
        // debit alone), and no tap stands for more than it was.
        let (taps, rows) = named(taps, rows);
        let shares = cover(&taps, &rows);
        for r in &rows {
            let taken: i64 = shares.iter().filter(|s| s.row == r.id).map(|s| s.paise).sum();
            prop_assert_eq!(taken + own(r, &shares) + r.held, r.amount);
        }
        for t in &taps {
            let (from, to) = seen(t, &rows, &shares);
            let st = stands(t.amount, from, to);
            prop_assert!(st <= t.amount && st >= from.max(to).min(t.amount));
        }
    }

    #[test]
    fn kotak_is_the_bank_once_a_credit_is_there(taps in prop::collection::vec(arb_tap(), 0..5), rows in prop::collection::vec(arb_row(), 0..8)) {
        // S3-R9: a tap the reserve has not shown in full leaves no credit alone near it with money
        // free, so a credit always shows a tap's reserve side for its amount (as a pair does).
        let (taps, rows) = named(taps, rows);
        let shares = cover(&taps, &rows);
        for t in &taps {
            let (_, to) = seen(t, &rows, &shares);
            if to >= t.amount {
                continue;
            }
            for r in rows.iter().filter(|r| r.to.as_deref() == Some(t.to.as_str()) && r.from.is_none() && (r.day - t.day).whole_days().abs() <= MATCH_DAYS) {
                let taken: i64 = shares.iter().filter(|s| s.row == r.id).map(|s| s.paise).sum();
                prop_assert_eq!(r.amount - r.held - taken, 0, "tap {} seen {} of {} on the reserve side, credit {} has money free", t.id, to, t.amount, r.id);
            }
        }
    }
}

proptest! {
    /// S3-R19 / S3-R27 (T5 Minor 1): `relink` holds what an answer explains as anything but "moved to
    /// spending" from every tap by adding it to the row's `held`, which can then pass the row's
    /// amount. Whatever the taps, that part is never taken, a row answered otherwise in full gives
    /// nothing, and what a row keeps (`own`) never goes below ₹0.
    #[test]
    fn an_answer_otherwise_is_never_taken(taps in prop::collection::vec(arb_tap(), 0..5), rows in prop::collection::vec(arb_row(), 1..8), other in prop::collection::vec(0..45i64, 8)) {
        let (taps, mut rows) = named(taps, rows);
        for (r, o) in rows.iter_mut().zip(&other) {
            r.held += (o * 50_000).min(r.amount + 100_000);
        }
        let shares = cover(&taps, &rows);
        for r in &rows {
            let taken: i64 = shares.iter().filter(|s| s.row == r.id).map(|s| s.paise).sum();
            prop_assert!(taken <= (r.amount - r.held).max(0), "row {} took {taken} of {} with {} held", r.id, r.amount, r.held);
            if r.held >= r.amount {
                prop_assert_eq!(taken, 0);
            }
            prop_assert!(own(r, &shares) >= 0);
        }
    }
}
