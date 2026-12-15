# joy, simplified: design

9 Dec 2026. Written from a brainstorm with the owner (the only user besides their partner). Read `CLAUDE.md` and `docs/design.md` alongside this; every rule there keeps holding unless this document says it changes.

## Why

joy has grown to ~126k lines, 39 screens, 85 migrations and several systems that do the same job (five reward systems, seven forecast-like planners). The owner can no longer tell which number to believe, and their biggest fear is "not living life because of a maths or logic error". They want an app they will use for decades (marriage, kids) that answers, quickly and warmly:

- **In the middle of the day:** how much I have left to spend, how much I've spent, how this month is going, anything I must know about, and how life is going in one line.
- **When relaxed:** the budget, next month's goals, and "can I afford this bag or these shoes, now or in a few months?"
- **Living better:** a good week is *gym, eating healthy, spending within my means*. Good weeks earn treats.

The owner said the money maths "scares me, which is good as a reality check", but they want it told optimistically. Honest numbers, hopeful framing.

## Goals

1. Fewer features, one engine: remove what is unused, merge what is duplicated, so every money figure comes from one calculation.
2. Trust: every rupee in each account adds up to the real bank balance; any gap is shown, explained, and never silent.
3. Wants you can rearrange without maths: pause or take back want money in a few taps; needs and savings cannot be touched from these flows.
4. A weekly life check with a treat jar that actually pays.
5. People catch-ups and quarterly health readings, kept for decades.
6. "Updated …" labels that are true to the minute.
7. Faster and lighter: fewer endpoints, smaller bundle, dependencies current.

## Non-goals

- Linking an investment portfolio. The owner does not want it.
- Long-range life forecasts (decades, net worth, retirement). They are removed, because without the portfolio they mislead.
- Changing the Date Jar beyond the removals listed below. "The jar is perfectly fine."
- Downtime while the new app is built: the old app stays live until cutover.

## Anti-goals (a failure even if it technically works)

- A number on one screen that disagrees with another.
- A figure that is off and joy does not say so.
- Want money that is easy to grab on a whim (it stays in Kotak, out of sight).
- Any flow that offers needs, the emergency fund, backup savings or the SIP as a source of money.
- Copy that frightens without saying when or how it gets better.
- Losing any data the owner entered.

## Facts from the live data (9 Dec 2026)

These shaped the design; the builder should not need to rediscover them.

- **Used:** transactions 826, statements 22, commitments 13, goals 9, cards 3, Dates slips 339 and history 68, photos 15, memories 16, nights 7, peeks 89, draws 75.
- **Empty or nearly:** people, person_facts, touches, followups, gifts, gift_seasons, education_plan, tax_entries, job_leads, checkins, every `discipline*` table, rewards, reward_claims, dates_goals*, dates_savings, dates_wants, dates_vetoes, planned_outflows, pending_charges, dismissed_recurring; whatif_scenarios 1, life_profiles 1, life_choices 1, health_marks 2, reward_months 2 (both paid ₹0).
- **The ₹28k to ₹5k shock:** the wants allowance ₹28,460 is Dates ₹16,000 + Claude and Birthday want goals ₹5,064 + personal ₹5,397. The owner is fine with this split; the problem is that the screen shows it only as subtractions from a bank balance.
- **The ₹7,998 "gap" in Kotak was real, not a bug.** On 5 Dec Kotak held ₹54,784; ₹2,450 left on 8 Dec (a ₹2,000 Christmas gift and ₹450 transport) and ₹32,910 on 9 Dec (gold). The goals that still count as saved total ₹26,345 plus ₹958 bills set aside, against ₹19,424 in the account. joy showed this only as a small `short_paise` number on the goals list and never asked what the withdrawals were.
- **Spread payments** (office travel ₹2,000, donation ₹1,000) already exist (`commitments.spread`), but they only count debits from the spending account. Transport paid from Kotak is missed.
- **Suspect income:** 40 Kotak credits whose merchant ends "PAID VIA CRE" (CRED UPI on a card, each paired with an equal debit) are categorised `income`, ₹44,413 in all. Check whether any review or score treats them as income.

## Approaches considered

1. **Rebuild from scratch and move the data.** The cleanest code and schema, with no legacy carried over. Its risk is new maths with no proof that it agrees with the old, so the rebuild has to bring its own proof (see "How the rebuild proves itself"). **Chosen by the owner** ("I trust you").
2. **Cut and consolidate in place, in releasable stages, with golden snapshots pinning the money maths.** Safer step by step, but it keeps the old shape: 85 migrations, the old schema, and the large files. This was the builder's first pick; the owner chose 1.
3. **Hide unused parts and build on top.** Quick, but the duplication and confusion stay. Rejected.

## How the rebuild is done

- **Where:** a new app in `next/` in this repo (a Rust crate and a `web/`), built beside the old one. The old app stays live on Fly until cutover. At cutover the old code is deleted and `next/` moves to the root. *My call.*
- **Stack:** the same, because it works and the design system is written for it: Rust, axum 0.8, SQLite through sqlx, React 19, Bun, Tailwind and shadcn/ui, and the tokens, fonts and look in `docs/design.md`. Versions are the current releases at build time. *My call.*
- **Structure:** layers kept strictly apart from day one: pure rules (no IO, `today` passed in), SQL helpers, HTTP. No file over ~600 lines. One engine module owns all money maths.
- **The Date Jar is ported, not rewritten.** The owner loves it as it is, and its rules are subtle (sealed surprises answer 404, "meet in the middle" never reveals answers, the peek and history rules). Its code and tables come across intact, minus the cuts below. *My call; the owner can ask for a rewrite later.*
- **Schema:** one fresh baseline migration, designed for the features below only. Money stays integer paise. Every timestamp is stored as UTC with an explicit zone.
- **Data:** an importer reads the old database and writes the new one. It is repeatable (run it again on a fresh production copy and get the same result) and prints a count per table, old against new. Rows of removed features are written to an archive JSON in the backups, not into the new schema.
- **Things that must survive cutover:** logins and sessions (same `PASETO_KEY`, same cookie), every signed photo, calendar and envelope link (same `DATES_URL_KEY` derivation), push subscriptions, photos on the volume, the bank-text hook URL and its token, and the API paths the MCP uses (or a new MCP shipped at the same time).
- **All rules in `CLAUDE.md` that cover kept features carry over:** surprises, idempotency keys, scoped tokens and audit, the export or deny-list test, route templates in logs, the CSP and self-hosted fonts.

## How the rebuild proves itself

Trust is the owner's biggest fear, so the new maths has to be shown to agree with the old before anyone relies on it.

- **A side-by-side checker.** It runs on the production copy. For every day from the first statement to today, it sets `today` to that day and computes both the old figures (the old planner, called as a library) and the new ones. That covers safe to spend, the budget split, each goal's monthly amount and saved total, card bills, spread payments, the Dates budget, and each account's balance.
- **Every difference is either zero or explained.** Explained means a known, intended change, such as the Kotak gap now being shown, the treat line in savings, or spread payments counting Kotak debits. The checker's report is a page the owner reads before cutover.
- **The invariants are tests in the new app:** every account's earmarks add up to its balance; no flow creates or destroys paise; pausing, taking back, the treat jar and month end each leave the total unchanged.
- **Cutover happens only when** the checker shows no unexplained difference, every check passes, and the owner has used the new app on the production copy for at least a few days.
- **Rollback:** the old image and the old database file stay on the volume, read-only, for 30 days. Going back loses anything entered after cutover, so cutover is done at a quiet moment, right after a fresh import.

## What the new app has

The build order follows the stages below. Each stage is usable on the production copy before the next starts (`bun run pull-prod`, then the new app's dev server against an imported copy). "Removed" means it is simply not built, and its old rows go to the archive.

### Stage 1: the skeleton, the importer, and what is left out

**Removed** (screens, routes, handlers, planner modules, MCP tools, push nudges, tests, and their rules in `CLAUDE.md`):

- Life page, life line, projection, year ahead (money), forecast, what-if, calibration, glance, the money check-in (monthly or quarterly) page, wedding page (a wedding is an ordinary goal from now on).
- Education plan, tax, Work page, job leads.
- Disciplines, goal and streak rewards, `activity_log` points, streaks, the reward fund, the Rewards page. (Replaced in stage 4.)
- Dates savings goals (`joy_savings`, `dates_goals*`) and quiet marks and vetoes (`joy_wants`, vetoes). Trip saving is the trips RD; a bigger date plan is an ordinary goal.
- Planned outflows (a known future cost is a goal with a date).
- Gifts and gift seasons, from People. *My call: the owner asked for catch-ups and follow-ups only.*

**Also removed** (*my calls*, from the reviewer's pass): the road ahead (`planner/road.rs`, built on the life plan), couple goals (a wedding or child is an ordinary goal; shared goals can come back once there is a real need), the Date Jar's "paid from savings" (`from_savings`, never used, depends on Dates savings).

**Merged** (*my calls*): diet habits and diet weeks become the stage 4 weekly check (their rows migrate in: a habit's `days_hit` becomes ticked days; the eating-out cap becomes part of the food nudge); insights and analytics become one Spending page; guidance (the salary-based setup plan) becomes the first-run setup and the single place salary and SIP are typed (it is typed in three places today).

**Kept:** month review (under Me), recurring-payment spotting, the weekly digest (retargeted to the new features, counts only), spare money in the reserve (it only ever works on positive free money, so it runs after any gap is refilled and after the treat jar's earmark).

**Rule for anything not named here:** it survives only if a kept screen, the engine or the MCP uses it; otherwise it goes in stage 1.

**Kept as they are:** pending charges (card spends not yet billed; needed for card bills; no screen of their own), the rest of the Date Jar, statements and bank texts, cards, accounts, fixed payments, goals, people (see stage 4), health readings.

**Data:** the importer (see "How the rebuild is done") brings across everything kept and writes every removed feature's rows to the archive JSON. The new app's `GET /api/export` covers every table it has, with the same export-or-deny-list test. Stage 1 also brings the sign-in, sessions, the bank-text hook and the ported Date Jar, so the new app can be signed into on the production copy from the start.

**"Can I afford it" survives** without the 12-month projection: it is rebuilt in stage 3 on top of goals and wants envelopes.

**Success:** report lines of Rust and TS, migrations, routes and the web bundle size, old against new.

### Stage 2: one money engine you can trust

- **One calculation.** One engine module (safe to spend, the budget split, pots, the monthly order, earmarks) is the only source. Every screen and MCP tool reads it, and nothing recomputes money on its own. The side-by-side checker compares it with the old `planner::compute` from this stage on.
- **Every rupee adds up.** For each account the engine returns an earmark list that sums exactly to its balance: each want envelope, each need goal, bills set aside, card money, the treat jar (stage 4), and **free**. Free can be negative: that is a **gap**, shown in red on Today and on the account, with the transactions that caused it ("₹32,910 on 9 Dec took ₹7,876 of goal money"). An invariant test asserts the sum for every account in every fixture, and a property test asserts no flow creates or destroys paise.
- **Show the working.** Each headline figure has a "how" line in rupees, built from the same breakdown the engine returns (`₹28,460 wants − ₹16,000 Dates − ₹5,064 Claude and Birthday = ₹5,397`). No separate explanation code that can drift.
- **Money leaving Kotak gets one question.** Any reserve debit that is not a known move, card bill or auto-posting goes to the inbox: "₹2,450 left Kotak on 8 Dec. What was it?" with choices *A want* (pick the envelope, or "a want from savings"), *A need or bill* (pick it; counts towards a spread payment like office travel), *Invested*, *Moved to HDFC*, *Split…*. A split lets one withdrawal be part gift and part transport.
- **Which answers lower goal money** (*my call*): *Moved to HDFC* lowers nothing in the reserve beyond the move itself (the money is now in the spending account). *A need or bill* draws first on that bill's own set-aside or goal money if it has any, then on free. *A want* draws on the chosen envelope, or on free for "a want from savings". *Invested* (anything outside the SIP, which is paid from HDFC) draws on free. In every case, when free runs out the rest is a dip:
- **A dip comes out of free savings first, then need goals from the lowest priority up** (Backup before Emergency). Want envelopes are touched only if the owner picks one. Goals then refill at their normal monthly amount, and their status says when they are whole again ("back on track by March"), not just "behind". *My call on the order; the owner agreed the gold should simply lower the goals and refill on schedule.*
- **Spread payments count debits from any of the owner's accounts** in the category, or a Kotak withdrawal answered as that bill.
- **Bank texts check the engine.** When an alert carries "Avl Bal", compare it to the balance joy expected; if they differ, say so with the amount and keep the bank's figure.
- **Fix the "PAID VIA CRE" income** if any figure counts it.

### Stage 3: wants as envelopes

- **One Wants screen** (under Money → Budget): each want goal is an envelope showing what's in it, what it takes a month, and when it's ready. Dates is shown as its own line with its share of wants, so the split is visible, not discovered.
- **"I want to buy something":** type a price. joy answers *fits* (from personal spending left), or *fits if you pause …* / *fits if you take back …*, choosing the lowest-priority wants first, one tap to apply. It never offers needs, the emergency fund, backup savings or the SIP. If nothing fits this month, it says which month it will ("in February, if you pause Perfume once").
- **Pause** (the existing `goal_skips`): allowed at any time in the period, including after the monthly move. If the money already moved, pausing turns into a take back of this month's amount.
- **Take back** (money already in Kotak): a deliberate step. One screen says what moves and what changes ("Take ₹2,000 from Shoes? Shoes is ready in March, not January"), then shows the bank move to make (Kotak → HDFC), and only when the move is confirmed ("I moved it", or a matching HDFC credit through the existing transfer matching) does personal spending money go up. It is recorded as a negative goal contribution, so the maths stays in the one ledger.
- **How far ahead "can I afford it" looks:** up to 12 months, walking the engine's own month plan forward (pay in, fixed payments out, each goal's monthly amount, envelopes filling), not the deleted projection. *My call:* the EMI option stays (a card EMI is in use), with its fee and GST maths, reworked onto the same month walk.
- **Want money stays in Kotak** (the owner's decision: what's visible gets spent). The Today screen never shows want envelope balances as spendable.

### Stage 4: the good week, treats, people, health

- **The weekly check.** Three ticks: **Gym** (days, own target, default 3), **Ate healthy** (days, own target, default 5), **Spent within means** (automatic: the week's personal spending is at or under the week's share of the personal allowance). A week is **good** when all three are met. Ticks can be changed for this week and last week only (as `discipline::check_refusal` does today).
- **Food nudge.** A food debit from a delivery or restaurant merchant on a day asks "Was Tuesday healthy?" instead of silently ticking. The owner answers; joy never decides for them.
- **Whose it is:** everything in stages 2 to 4 is per person, like all money tables today. The partner gets the same features on their own data and never sees the other's ticks, envelopes or jar. Dates stays the couple's.
- **The treat jar.** A treat budget of ₹1,000 a month, paid from savings: a real line in the monthly savings split inside `planner::compute` (after the safety-net goals' minimums, *my call*), which is why goal amounts shrink by that much while it lasts. Its balance is an earmark in Kotak. Each good week unlocks a quarter of it, never more than the month's budget. Money not unlocked by the month's end goes to the next need goal in line as a real goal contribution. Unlocked money stays in the jar until spent, up to three months' budget (*my call*). Spending a money treat works like a take back (Kotak → HDFC). **Treats are a list the owner writes:** money treats (a perfume, a dinner) and free ones (a lazy Sunday, a movie night), each unlocked by a number of good weeks or a jar amount.
- **After the ₹2 lakh safety net** (Emergency ₹1 lakh plus Backup ₹1 lakh both full), joy proposes each month's treat budget from what was saved and invested the month before (5% of it, between ₹1,000 and ₹5,000; *my call on the numbers*), and the owner approves it. Until then saving goes hard at those two goals.
- **End-of-week message** (in app and in the evening digest, counts only, per the notifications rule): warm and specific, "3 of 3 this week, your second good week in a row. Treat jar ₹750."
- **People:** kept and simplified to who, how often to catch up, last catch-up, follow-ups, important dates and plain notes (facts). joy nudges when a catch-up is overdue or a follow-up is due. Logging a catch-up takes one tap.
- **Health:** weight and waist every three months, with a reminder when one is due, and a chart over years.

### Stage 5: Today, freshness, navigation, tech

- **Today** (the home screen) in this order: left to spend until payday (with the how line), spent this month, a one-sentence month status, alerts (gaps, Kotak withdrawals to explain, unrecognised texts, "did it happen?"), this week's three ticks and the treat jar, one People nudge. **How life is going in one line** comes from those: "2 of 3 this week, a good-week run of 3, treat jar ₹750, and one friend is due a call."
- **Navigation:** four places: **Today**, **Money** (Overview, Spending, Cards, Accounts, Budget with Wants and Can I afford it), **Us** (the Date Jar pages and People), **Me** (This week, Month review, Treats, Health). *My call; the builder can adjust names.*
- **Tone rules** for all copy: lead with what's going well; never "behind" without when it is fixed and what fixes it; numbers stay exact.
- **Freshness, true to the minute:**
  - The server sends absolute UTC instants (`…Z`) for every "as of"; it never sends "N days ago" text for money. Fix every `CURRENT_TIMESTAMP` value (stored as UTC without a zone) to be read as UTC.
  - The web renders relative time from those instants and re-renders every minute ("just now", "5 min ago", "2 h ago", "yesterday 18:40", "5 Dec").
  - Two kinds of freshness are shown separately: **the bank's figure** ("HDFC balance from bank text, 10:04 today", or "Estimated: statement 5 Dec + 3 texts since") and **this screen's data** ("Refreshed 2 min ago", from React Query's fetch time). An amount-only text moves the estimate and says it is an estimate.
  - Data refetches on focus, on reconnect and after any ingest; the offline cache labels itself "Offline, from 09:12".
- **Tech:** update Rust and Bun dependencies to current, keep `cargo audit` clean, rebuild the MCP tools for the new API, and rewrite `CLAUDE.md` and `docs/` for the new app at cutover. Report the before and after: lines, routes, endpoints hit by Today, bundle size, Today's server time on the production copy.

## Constraints (from `CLAUDE.md`, carried into the new app)

Integer paise only; surprise slips answer 404; route templates in logs; signed links; export or deny list for every user table; never edit a migration; `cargo sqlx prepare` after SQL changes; `Idempotency-Key` on new POSTs; the design tokens and fonts in `docs/design.md`; generated TS types for shared API structs; check UI on the production copy.

## Left to the builder

The order of work inside a stage, file and module names, how to split the large files touched, test fixtures, exact copy (within the tone rules), the merchant list for the food nudge, chart choices, and the exact layout of each screen within `docs/design.md`.
