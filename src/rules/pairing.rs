//! One to one, nearest first: the pairing several money rules share (a CRED credit and its debit,
//! a transfer's two sides, a fixed payment's due date and its debit, an auto-posting and its bank
//! row, a hand-typed card row and the bank's copy of it).

use time::Date;

/// Anything that happened on a day.
pub trait Dated {
    fn day(&self) -> Date;
}

impl<T: Dated + ?Sized> Dated for &T {
    fn day(&self) -> Date {
        (**self).day()
    }
}

/// A thing paired with the day it is matched on.
impl<T> Dated for (Date, T) {
    fn day(&self) -> Date {
        self.0
    }
}

/// For each of `wanted`, in order, the candidate it takes: one no earlier wanted took, that `fits`
/// it and is at most `days` days away. The nearest wins; on a tie the smaller `tiebreak`, then the
/// one first in `candidates`. A wanted with none takes nothing. (wanted index, candidate index)
/// pairs, in `wanted` order; every candidate is in at most one.
pub fn nearest_pairs<W: Dated, C: Dated, K: Ord>(
    wanted: &[W],
    candidates: &[C],
    days: i64,
    fits: impl Fn(&W, &C) -> bool,
    tiebreak: impl Fn(&W, &C) -> K,
) -> Vec<(usize, usize)> {
    let mut used = vec![false; candidates.len()];
    let mut pairs = Vec::new();
    for (wi, w) in wanted.iter().enumerate() {
        let best = candidates
            .iter()
            .enumerate()
            .filter(|(ci, c)| !used[*ci] && fits(w, c))
            .map(|(ci, c)| (ci, (c.day() - w.day()).whole_days().abs()))
            .filter(|&(_, gap)| gap <= days)
            // `min_by_key` keeps the first of equal keys: the one first in `candidates`.
            .min_by_key(|&(ci, gap)| (gap, tiebreak(w, &candidates[ci])));
        if let Some((ci, _)) = best {
            used[ci] = true;
            pairs.push((wi, ci));
        }
    }
    pairs
}

/// One to one, as many pairs as there can be of `wanted` and `candidates` things, and of the ways to
/// make that many, the one of the least total `cost` (`None`: the two never pair). (wanted index,
/// candidate index) pairs, in `wanted` order. For pairs with some give in what fits, where taking
/// each one's nearest could leave another with none.
pub fn most_pairs(wanted: usize, candidates: usize, cost: impl Fn(usize, usize) -> Option<i64>) -> Vec<(usize, usize)> {
    let edges: Vec<Vec<(usize, i64)>> = (0..wanted).map(|w| (0..candidates).filter_map(|c| Some((c, cost(w, c)?))).collect()).collect();
    let mut of_wanted: Vec<Option<(usize, i64)>> = vec![None; wanted];
    let mut of_candidate: Vec<Option<usize>> = vec![None; candidates];
    loop {
        // The cheapest way to pair one more: from a wanted with none, through pairs that change
        // over, to a candidate with none.
        let mut to_wanted: Vec<Option<i64>> = of_wanted.iter().map(|p| p.is_none().then_some(0)).collect();
        let mut to_candidate: Vec<Option<(i64, usize)>> = vec![None; candidates];
        let mut changed = true;
        while changed {
            changed = false;
            for (w, edges) in edges.iter().enumerate() {
                let Some(so_far) = to_wanted[w] else { continue };
                for &(c, cost) in edges.iter().filter(|(c, _)| of_wanted[w].is_none_or(|p| p.0 != *c)) {
                    let there = so_far + cost;
                    if to_candidate[c].is_some_and(|t| t.0 <= there) {
                        continue;
                    }
                    to_candidate[c] = Some((there, w));
                    changed = true;
                    if let Some((other, (_, given_up))) = of_candidate[c].and_then(|o| Some((o, of_wanted[o]?))) {
                        to_wanted[other] = Some(there - given_up);
                    }
                }
            }
        }
        let end = (0..candidates).filter(|&c| of_candidate[c].is_none()).filter_map(|c| Some((to_candidate[c]?.0, c))).min();
        let Some((_, mut c)) = end else { break };
        while let Some((_, w)) = to_candidate[c] {
            let before = of_wanted[w];
            of_wanted[w] = edges[w].iter().copied().find(|e| e.0 == c);
            of_candidate[c] = Some(w);
            match before {
                Some((b, _)) => c = b,
                None => break,
            }
        }
    }
    of_wanted.into_iter().enumerate().filter_map(|(w, p)| Some((w, p?.0))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    /// (day, amount, name)
    type Item = (Date, (i64, &'static str));

    fn at(day: Date, amount: i64, name: &'static str) -> Item {
        (day, (amount, name))
    }

    fn same_amount(w: &Item, c: &Item) -> bool {
        w.1.0 == c.1.0
    }

    fn names(wanted: &[Item], cands: &[Item], pairs: &[(usize, usize)]) -> Vec<(&'static str, &'static str)> {
        pairs.iter().map(|&(w, c)| (wanted[w].1.1, cands[c].1.1)).collect()
    }

    #[test]
    fn the_nearest_that_fits_within_the_window_is_taken() {
        let wanted = [at(date!(2026 - 12 - 10), 500, "w")];
        let cands = [
            at(date!(2026 - 12 - 07), 500, "three days"),
            at(date!(2026 - 12 - 11), 400, "wrong amount"),
            at(date!(2026 - 12 - 12), 500, "two days"),
            at(date!(2026 - 12 - 20), 500, "too far"),
        ];
        let pairs = nearest_pairs(&wanted, &cands, 3, same_amount, |_, _| ());
        assert_eq!(names(&wanted, &cands, &pairs), vec![("w", "two days")]);
    }

    #[test]
    fn the_window_is_inclusive_and_nothing_outside_it_pairs() {
        let wanted = [at(date!(2026 - 12 - 10), 500, "w"), at(date!(2026 - 12 - 10), 500, "x")];
        let cands = [at(date!(2026 - 12 - 13), 500, "edge"), at(date!(2026 - 12 - 06), 500, "out")];
        let pairs = nearest_pairs(&wanted, &cands, 3, same_amount, |_, _| ());
        assert_eq!(names(&wanted, &cands, &pairs), vec![("w", "edge")]);
    }

    #[test]
    fn one_to_one_in_wanted_order() {
        // Both want the 11th; the first in order gets it, the second the next nearest.
        let wanted = [at(date!(2026 - 12 - 12), 500, "later"), at(date!(2026 - 12 - 10), 500, "earlier")];
        let cands = [at(date!(2026 - 12 - 11), 500, "11th"), at(date!(2026 - 12 - 08), 500, "8th")];
        let pairs = nearest_pairs(&wanted, &cands, 3, same_amount, |_, _| ());
        assert_eq!(pairs, vec![(0, 0), (1, 1)]);
        // Three wanted, two candidates: the last goes without.
        let wanted = [at(date!(2026 - 12 - 10), 500, "a"), at(date!(2026 - 12 - 10), 500, "b"), at(date!(2026 - 12 - 10), 500, "c")];
        let pairs = nearest_pairs(&wanted, &cands, 3, same_amount, |_, _| ());
        assert_eq!(pairs, vec![(0, 0), (1, 1)]);
    }

    #[test]
    fn a_tie_on_distance_goes_to_the_smaller_tiebreak() {
        let wanted = [at(date!(2026 - 12 - 10), 500, "w")];
        let cands = [at(date!(2026 - 12 - 12), 500, "zeta"), at(date!(2026 - 12 - 08), 500, "beta"), at(date!(2026 - 12 - 08), 500, "alpha")];
        let by_name = nearest_pairs(&wanted, &cands, 3, same_amount, |_, c| c.1.1);
        assert_eq!(names(&wanted, &cands, &by_name), vec![("w", "alpha")]);
        let by_day_then_name = nearest_pairs(&wanted, &cands, 3, same_amount, |_, c| (c.0, c.1.1));
        assert_eq!(names(&wanted, &cands, &by_day_then_name), vec![("w", "alpha")]);
        let later_first = nearest_pairs(&wanted, &cands, 3, same_amount, |_, c| std::cmp::Reverse(c.0));
        assert_eq!(names(&wanted, &cands, &later_first), vec![("w", "zeta")]);
    }

    #[test]
    fn the_tiebreak_never_beats_distance() {
        let wanted = [at(date!(2026 - 12 - 10), 500, "w")];
        let cands = [at(date!(2026 - 12 - 12), 500, "aaa far"), at(date!(2026 - 12 - 11), 500, "zzz near")];
        let pairs = nearest_pairs(&wanted, &cands, 3, same_amount, |_, c| c.1.1);
        assert_eq!(names(&wanted, &cands, &pairs), vec![("w", "zzz near")]);
    }

    #[test]
    fn the_tiebreak_may_read_the_wanted_side() {
        // Prefer a candidate with the same name initial as the wanted one.
        let wanted = [at(date!(2026 - 12 - 10), 500, "kotak")];
        let cands = [at(date!(2026 - 12 - 11), 500, "hdfc"), at(date!(2026 - 12 - 09), 500, "kotak debit")];
        let pairs = nearest_pairs(&wanted, &cands, 3, same_amount, |w, c| w.1.1[..1] != c.1.1[..1]);
        assert_eq!(names(&wanted, &cands, &pairs), vec![("kotak", "kotak debit")]);
    }

    #[test]
    fn a_full_tie_goes_to_the_first_candidate() {
        let wanted = [at(date!(2026 - 12 - 10), 500, "w"), at(date!(2026 - 12 - 10), 500, "x")];
        let cands = [at(date!(2026 - 12 - 11), 500, "first"), at(date!(2026 - 12 - 11), 500, "second")];
        let pairs = nearest_pairs(&wanted, &cands, 3, same_amount, |_, _| ());
        assert_eq!(names(&wanted, &cands, &pairs), vec![("w", "first"), ("x", "second")]);
    }

    #[test]
    fn a_wanted_that_fits_nothing_takes_nothing_and_blocks_nobody() {
        let wanted = [at(date!(2026 - 12 - 10), 900, "nothing fits"), at(date!(2026 - 12 - 10), 500, "w")];
        let cands = [at(date!(2026 - 12 - 10), 500, "only")];
        let pairs = nearest_pairs(&wanted, &cands, 3, same_amount, |_, _| ());
        assert_eq!(pairs, vec![(1, 0)]);
    }

    #[test]
    fn references_are_dated_too() {
        let items = [at(date!(2026 - 12 - 10), 500, "w"), at(date!(2026 - 12 - 12), 500, "c")];
        let wanted: Vec<&Item> = vec![&items[0]];
        let cands: Vec<&Item> = vec![&items[1]];
        assert_eq!(nearest_pairs(&wanted, &cands, 3, |w, c| same_amount(w, c), |_, _| ()), vec![(0, 0)]);
        assert!(nearest_pairs(&wanted, &cands, 1, |w, c| same_amount(w, c), |_, _| ()).is_empty());
    }

    proptest::proptest! {
        /// Against every way to pair up to five things: as many pairs, at the same cost.
        #[test]
        fn prop_most_pairs_is_the_best_there_is(costs in proptest::collection::vec(proptest::collection::vec(proptest::option::of(0i64..20), 5), 1..6)) {
            fn best(costs: &[Vec<Option<i64>>], used: &mut Vec<bool>) -> (i64, i64) {
                let Some((first, rest)) = costs.split_first() else { return (0, 0) };
                let mut top = best(rest, used);
                for (c, cost) in first.iter().enumerate() {
                    let Some(cost) = cost else { continue };
                    if !used[c] {
                        used[c] = true;
                        let (n, spent) = best(rest, used);
                        used[c] = false;
                        top = top.max((n + 1, spent - cost));
                    }
                }
                top
            }
            let pairs = most_pairs(costs.len(), 5, |w, c| costs[w][c]);
            let mut seen: Vec<usize> = pairs.iter().map(|p| p.1).collect();
            seen.sort_unstable();
            seen.dedup();
            proptest::prop_assert_eq!(seen.len(), pairs.len(), "one to one");
            let spent: i64 = pairs.iter().map(|&(w, c)| costs[w][c].unwrap()).sum();
            proptest::prop_assert_eq!((pairs.len() as i64, -spent), best(&costs, &mut vec![false; 5]));
        }
    }
}
