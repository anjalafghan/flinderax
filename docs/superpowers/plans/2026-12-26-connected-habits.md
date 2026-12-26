# Connected habits | 26 December 2026

The first milestone is one private weekly routine that works across Me, Today and Us. Leave existing gym, food, spending, monthly practice and Treat calculations in charge of their own data. No automatic enrolment or money movements.

## 1. Me and Today

- Give Me a Habits landing page and keep Settings one tab away. Use the existing week start and Joy's calendar. Show existing week progress and monthly practice alongside the new tracker.
- Allow private named goals of 1–7 days per week, editable targets, pause/resume, one-tap completion and correction on any elapsed day this week. Persist one answer per habit and day. Include private records in the owner's export only.
- Show active goals on Today with the same data and actions. Avoid extra setup prompts there. Test ownership, repeated taps, invalid dates, corrections, rollover and navigation.

## 2. Us integration

- Offer an optional Time together goal. Count distinct local days of confirmed, visible dates from the existing history. Recompute on read so cancellation, reveal and rescheduling need no duplicate ledger or background job. Never infer completion from a purchase. Keep counts private and independent of Treats.
- Add tests for multiple dates, surprises, boundaries and corrections. Later add private confirmation for other activities on the same outing and a shared activity view using source IDs with reversible projections.

## 3. Daily planning

- Add preferred days, minimum versions, intentional rest and flexible rescheduling. Model work and commute windows explicitly, with optional energy input. Keep timing suggestions separate from recorded achievements.
- Combine visible plans, personal goals and the existing daily money decision on Today. Show the next useful action first. Test collisions, stale plans and no available alternative. Never change a date, transfer money or reschedule without consent.

## 4. Reflection and personality

- Add historical target versions before comparing periods. Build a private weekly recap from actual entries, visible memories and existing financial summaries. Include gaps without treating missing data as failure.
- Add quiet contextual copy and reduced-motion-aware feedback after the underlying facts are reliable. Check 375 px and desktop, keyboard navigation, privacy, empty weeks and new-year rollover before release.

## Local checkpoint | 26 December

Milestone 1 and the confirmed-date goal in milestone 2 are implemented locally. In Me → Add habit, enter a name or select Count confirmed dates from Us. Settings moved to /me/settings. Today shows active goals. Tap Check in or Done to reverse it. Me allows corrections for the current week. Pausing hides a goal from Today and blocks manual changes. A resumed linked goal reads the full current week again, including confirmations during the pause.

Migration 20270101000071_personal_habits.sql follows the existing uncommitted 000070 practice migration. GET and POST /api/week/habits use the session owner, configured week start and local date. The Dates link uses confirmed_at and the visible, non-cancelled history. On Today, Yes, we went refreshes the tracker immediately. No partner's personal progress is shared. There is no separate activity store yet. The next work is private activity confirmation, preferred days and planning conflicts.

The checkout already had work in progress on Three Taps and practice. A missing TxnForm import prevented the app from building. The Add sheet now opens the existing transaction controls via a small adapter. The larger Three Taps redesign of that form is separate.

Checks passed for 766 web tests, web typecheck, focused lint, production build, 661 API tests and 1,088 library tests. Two ignored API tests. The weather and MCP sidecar library tests could not bind localhost. The same restriction prevents running the throwaway server for Playwright. Both cases in e2e/habits.spec.ts were discovered with --list. Run them and the navigation tests before release. No push or deployment.

## Second local checkpoint | 26 December

The current implementation covers the rest of milestones 2–4. Migration 20270101000072_habit_planning.sql follows 71. All changes are local.

- Me → Add habit → Preferred days & short version sets weekdays, a start time, duration and an optional minimum. A blank schedule stays flexible. Work & commute starts with an editable weekday template (09:00–18:00, no office days, no commute). Nothing is applied until saved. Work and travel must fit within one day.
- Today prioritises clashes then scheduled custom habits. It shows today's planned dates for users with a preferred schedule or linked goal, alongside the existing money decision. The planner checks visible date durations, work, travel and other scheduled habits. A move keeps the start time and offers later free days in the current week. The server checks again at save time. No available alternative means no move. Joy never moves the shared outing. Energy is optional and specific to the local day.
- Adjust today records rest, a short version or a move. These appear separately from full check-ins. A full check supersedes that day's choice. Changes to custom goals have no effect on the established gym, food, spending, practice or Treat calculations.
- Us → Kept → My habits leads to the private link. Enable Count confirmed dates from Us to associate additional manual goals with this week's confirmed outings. Links use history IDs. The calendar reads the union of manual days and currently visible sources, so moving, hiding or cancelling an outing changes the projection without deleting an independent manual log. Activity choices stay private.
- Me → Last week uses the last saved name, target and pause state as of the end of that week. No historical goal is inferred before the first recorded version. The recap uses real checks, short versions, rest days, confirmed memories and the existing week spending summary. It makes no inference about why a day is blank.
- New motion uses transform and opacity on checks, stamps, press feedback, goal indicators and weekly progress. The new effects respect reduced motion independently of the older global motion policy. No timer or particle loop. The milestone animation stops on undo and does not play on initial mount.
- Test coverage includes private links, hidden surprises, cancellation, linked and manual deduplication, overnight dates, conflicting work hours, stale moves, partial progress, energy reset, empty weeks, historical targets across New Year and reduced motion. The sandbox denies local TCP binds and Chromium's macOS Mach port registration. Before release run the real browser suite at 375 and 1280 px, verify keyboard navigation and inspect motion in both themes.

## Third checkpoint: checked and corrected | 26 December

The two checkpoints above were reviewed against the code, and everything they could not run was run. All changes are still local and uncommitted.

Wrong, now fixed (each with a test that failed first, unless noted):

- A confirmed date moved to a later day neither counted nor held its new time, so a habit could be moved on top of it. It is a plan again until that day.
- A kept date with no time clashed with habits at the moment it was put in. Only a date someone gave a time can clash.
- The same move sent twice (a repeated tap, a lost answer) was refused as stale. It is now done once.
- Every check-in disabled its button while saving, so the keyboard lost its place. Taps are now sent one at a time and the button stays.
- On wide screens the Habits buttons were 32px tall; every control in the habits cards is now at least 44px.
- A blank Minutes box in a folded section stopped Save without a word, or made the server refuse a habit with no preferred days.
- Looked at, no test: a long short-version button spilled out of its pill, and the day-tile labels were 10px (the smallest allowed is 13px). A moved day now says "Later".
- The work-hours form started from one person's real pattern. The repository is public, so it now starts from plain weekdays, 09:00 to 18:00, no office days and no commute. Type your own once.

Tidied: the planner's types live in `rules/habit_plan.rs`, so the pure rules no longer import from `db`; the planner has unit tests of its own; the export lists habits before the tables that point at them.

Before release:

- [x] `e2e/habits.spec.ts` in a real browser at 375 and 1280px: shared check-in, planning by keyboard alone, a confirmed date counting for its owner only
- [x] Every tab opens at both widths with no console error (`e2e/nav.spec.ts`)
- [x] Keyboard: planning, rest and undo, a visible focus ring, focus kept after a check
- [x] Me, Today, Us > Kept and Last week looked at in both themes at both widths; nothing wider than the screen
- [x] Motion: one beat on a gain, none with reduced motion
- [x] Six habit lines in `e2e/reach.spec.ts`, each within three taps
- [ ] The whole of `e2e/reach.spec.ts`: its money rows failed on the unfinished Three Taps work, before the habit rows came up. The habit rows passed on their own.
- [ ] The full `bun run check -- --e2e` on the finished tree
- [ ] A look on a real phone. No screen reader was tried.
