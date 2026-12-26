# Treats and monthly practice | 24 December 2026

## Where to resume

Local work in the flinderax checkout on develop. No push, deployment, production write or automatic enrolment. Other work on navigation and sheets is happening in this checkout. Review and stage only the files or hunks for this feature. Keep migration 20270101000070_practice.sql, src/db/practice.rs and web/src/me/Practice.tsx with the tracked changes. The migration runs through the existing SQLx migrator.

## Try it

1. Open Me → Treats → Choose a practice. Choose one behaviour, a cue and a free reward. January suggests winding down. Try putting the phone on a charger out of reach after brushing your teeth. The longer version gives screens a 30-minute break before bed. Count the action even when sleep is difficult.
2. Check in from Today. Both versions earn one stamp. Take a break whenever needed. Four distinct days in the same calendar month unlock one free reward. They can be apart. Use Treats to correct a day, pause, edit a cue, mark rewards enjoyed or undo. The next month offers a new suggestion or the previous plan. Earlier earned rewards remain in History. Unfinished sets start fresh monthly.
3. For paid rewards start the jar separately and confirm the actual savings transfer in Money. Check gym and healthy eating in Me → Good weeks. Spending is automatic. Enjoy a funded treat, make the real transfer yourself, then confirm it. Joy records transfers and never instructs a bank.

## Decisions

- Keep existing 3/3 good-week runs and free-treat week requirements. Starting with weeks ending 25 December 2026 or later, one, two and three targets earn 5%, 15% and 25% of the budget. At least one positive gym or healthy entry is required. Unticked weeks earn nothing. Twenty units fill a budget. Apply the cap to the whole period and limit releases to fills. Frozen results store their units. Legacy rows still give 5 units for a full week and zero otherwise. Last week stays editable until frozen.
- A paid claim requires unlocked and funded cash. Recheck the pending transfer without allowing its higher accounting priority to displace goals. A tighter goal deadline preserves already used current fills up to available savings. A reversed transfer can leave a real deficit. Surface it separately, offset future fills, and never post a fictitious deposit. Pausing keeps earned money and frozen period budgets. Free week-only rewards work before the jar starts.
- The new practice is independent of paid rewards. No financial punishment, streak reset penalty, automatic charges, public rankings or new notifications. The four-day interval, monthly cadence and percentages are product choices to test. No clinical result is promised. Watch completed days, return after gaps and whether rewards are actually enjoyed. At each month boundary decide whether to repeat or change the cue.
- The six suggestions cover sleep routine, walking, focused study, connection, food prep and phone use. Check-ins and reward history belong to the signed-in person. Their own export includes them. Scoped tokens and partners cannot read the private practice routes. The Today summary exposes only the available jar figure alongside existing money data.

## Implementation map

- src/db/practice.rs, src/db/mod.rs, src/http/week.rs, src/http/export.rs, src/ts_bindings.rs and web/src/services/generated.ts handle GET and POST /api/week/practice, persistence, export and types. POST supports plan, check, pause and enjoy. Day edits use the server calendar. Null small removes a check-in. The expected enjoyed count guards duplicate redemptions.
- src/db/week.rs and src/rules/week/{mod,out}.rs decide and freeze rewards. src/rules/money/{budget,treat_jar,treats,mod}.rs handle commitments, reconciliation, cash coverage and claims. src/http/today.rs reports cash-backed amounts.
- web/src/me/{Practice,Treats,Week}.tsx, web/src/pages/Today.tsx and web/src/today/WeekTicks.tsx contain the UI. Tests live beside the rules and in tests/api/{money/treats,week,lifecycle}.rs and web/src/me.
- Regenerate bindings after Rust type changes with UPDATE_GOLDEN=1 cargo test --offline --lib ts_bindings. Run cargo test --offline --lib --test api --no-fail-fast and the web checks. Browser smoke test at 375 px and desktop with a throwaway database before release. Confirm overdue month rollover and a partial savings move after a changed goal deadline.

## Evidence and limits

[CDC sleep guidance](https://www.cdc.gov/sleep/about/) recommends at least seven hours for adults aged 18–60. [WHO activity guidance](https://www.who.int/initiatives/behealthy/physical-activity) gives weekly activity and strengthening goals. A short walk is a starting point. [WHO social connection](https://www.who.int/news-room/questions-and-answers/item/social-connection) describes relationship quality and support. [Progress monitoring meta-analysis](https://pubmed.ncbi.nlm.nih.gov/26479070/) supports recording progress. [Implementation intentions review](https://pubmed.ncbi.nlm.nih.gov/31923898/) reports variable effects. [Temptation bundling trial](https://pmc.ncbi.nlm.nih.gov/articles/PMC4381662/) motivates pairing a favourite podcast with walks. Effects may fade.

## Verification log

The first full run passed 658 API tests with 2 ignored. Two library tests could not open sockets in the sandbox. The database guard required an explicit read-only comment for the practice GET snapshot, now added. The first 22 focused web tests passed. Initial web typecheck surfaced an unrelated concurrent sheet.test.tsx edit. See the latest results below.

### Latest checkpoint

- Rust rerun passed 1,088 library tests and 659 API tests. Two existing API tests are ignored. The only filtered tests were the MCP sidecar and weather tests, both denied a localhost TCP bind on the first run.
- The command was `cargo test --offline --lib --test api --no-fail-fast -- --skip the_sidecar_starts_on_first_use_and_stops_when_idle --skip the_first_look_waits_only_briefly`.
- From web, `bun test src/me/{Practice,Treats,Week}.test.tsx src/pages/Today.test.tsx src/today/today.test.tsx` passed 24 tests. Typecheck and focused ESLint reported no errors on the rerun. The production web build succeeded. Scoped git diff --check was clean.
- New tests cover a reserve shortfall before and after a claim, a moved reward surviving a goal edit, undo with an explicit deficit, scheduling and cancellation, free rewards without the jar, partial weekly credit and freezing, private practice history, duplicate days, pauses, undo, month rollover, January setup and returning after a gap.
- Remaining release checks are a full unrestricted check including both socket tests, browser testing against a disposable server and reviewing the diff alongside concurrent edits. Specifically try a partial transfer and a later bank correction, and inspect mobile wrapping with a long cue. No release was requested. The local source includes all changes and this file. Nothing was staged by this task.
