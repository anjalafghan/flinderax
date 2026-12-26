# Stage 4 notes: the good week, treats, People, Health

Stage 4 of the rebuild (plan `docs/superpowers/plans/2026-12-13-rebuild-stage-4-good-week.md`,
rulings `docs/superpowers/rulings/stage-4.md` and the S4-R lines of its ledger). Tasks 0–3 ran
before the money-first cutover; Tasks 4–10 were built on `stage4-engine` and `stage4-people` and
merged into `develop` after it; Task 11 (this proof) and week recording finished on 18 Dec 2026.
Counts only: no names, merchants or per-row amounts.

## What it added

- The weekly check: gym, ate healthy and spent within means; this week and last can be changed,
  nothing older; a food debit asks "Was {Weekday} healthy?" and never ticks (`/api/week`).
- The treat jar: a savings-split line after the safety minimums, an earmark in the reserve, a
  quarter unlocked per good week, the rest swept to the next need goal at month end, spent only as
  a take back (`/api/treats`).
- People (catch-ups, dates, facts, follow-ups; `/api/people`) and Health (weight and waist each
  quarter; `/api/health`).
- Notifications: the morning and evening digests, counts only (`/api/push`, `push_sent`).
- Stage 4 lines since its start (`fdb6e77`), `next/src`, `next/tests`, `next/web/src` and
  `next/migrations`: 50,985 added, 3,114 removed (476 files; this includes the cutover and Stage 5
  work merged meanwhile).

## Proof on the production copy (18 Dec 2026)

- **The copy.** A fresh `sqlite3 .backup` of `local-data/joy.db`, the old app's final database
  (frozen at the 15 Dec cutover), into a scratch folder; the file itself is only read (S4-R28).
- **Checker** (`cd next/compare && SQLX_OFFLINE=true cargo run --release -- --old <backup> --work
  <scratch>`): exit 0, 2025-11-10..2026-12-18, 404 days × 6 users, UNEXPLAINED 0. Per code: G1 8
  (3 days), R:S2-R29 6 (1 day), R:S2-R40 24 (12 days), R:S6-R1 144 (50 days). No new allow line.
- **The jar in the old meaning.** `compare/src/metrics.rs` counts the `TreatJar` earmark as reserve
  savings for `reserve.free_before_goals`; test `the_jar_is_reserve_savings_for_the_old_meaning`
  (a ₹1,000 jar leaves the figure as it was). The second checker run with `treat_since` set was
  not made (S4-R29).
- **Conversion** (a fresh `joy import --from <backup> --to <new> --archive <dir>`; old → new):
  people 0 → 0, person dates 0 → 0, person facts 0 → 0, follow-ups 0 → 0, touches → catch-ups
  0 → 0, health marks 2 → 2, rewards and perks → treats 0 → 0. Week ticks 17: gym 6 (the workout
  habit's 4 + 2 days), healthy 11 (per week the union of the healthy habits, S4-R4: 5 + 2 + 3 + 1).
  Accounts 4 → 4, Σ balances equal. `foreign_key_check` and `integrity_check` ok.
  Treat jars started by the import: 1.
- **By hand.** The pulled production copy (`bun run pull-prod`, `next:dev -- --pulled`, 18 Dec)
  was opened at phone and desktop width as the owner: This week, Treats, People and Health load with
  their rows. The partner seeing none of it is pinned by `partner_sees_none_of_it` in every Stage 4
  API module (S4-R32).

## Finished on 18 Dec

- **Week recording is on** (`db::week::WEEK_FREEZE_LIVE = true`, S4-R31). The first look at a
  person's plan after the deploy freezes every ended week since their first tick, once; a frozen
  verdict is never rewritten. Test `decided_weeks_are_recorded`.
- **An ended week's plan leaves out later goal money** (S4-R30): the week's loader reads goals as
  of the week's last day, so a lump contribution made afterwards cannot move the share the week is
  judged on. Test `a_later_lump_contribution_leaves_an_ended_weeks_share`.

## For Stage 5 (already merged; kept for the record)

- Today reads `plan.week`, `plan.treat_jar.unlocked_paise` and `PeopleOut.nudge`.
- Scoped tokens are denied `/api/week`, `/api/treats`, `/api/people`, `/api/health` and `/api/push`
  (`TOKEN_DENIED` in `http/tokens/scopes.rs`): the connector reaches none of Stage 4.
- This week, Treats and Health live under Me; People under Us.

## Still open

- A G1 classification test in `next/compare` (a non-vanishing difference on a G1 day is not G1).
- Count lines in the import report for dropped history of switched-off habits, relocked rewards,
  dropped stars and preset-less custom habits (all are in the removed archive today).
