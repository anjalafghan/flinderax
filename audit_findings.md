# Flinderax audit — 2026-11-08

13 Haiku agents, one per area, read the code. Opus then checked the highest-severity findings against the code.
**✔** = checked against the code by me. Other findings are the agents' reports and may be "plausible" only.

Baseline: `cargo test` 259/259 pass · `cargo clippy --all-targets` **fails** (`src/planner/projection.rs:748` `8_738_500 * 0`, erasing_op) + ~100 warnings · web `tsc` clean, `eslint` 16 errors (mostly `any` in `proto/decoder.ts`, `CardDetailsPage.tsx`, `test/matchers.d.ts`).

---

## Critical

| #    | Where                                                                                                                             | Issue                                                                                                                                                                                                                                                             |
| ---- | --------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| C1 ✔ | git history (`fly.toml` @ edccf62, `.env` @ 6a8335f), repo is **PUBLIC**                                                          | `PASETO_KEY` was committed. If production still uses it, anyone can mint an admin token and forge signed photo/ICS links (`url_key()` falls back to SHA-256 of the key). **Rotate the key**, then purge history.                                                  |
| C2 ✔ | `src/handlers/projection.rs` (no `tenure_months` check) → `src/planner/projection.rs:394` → `src/planner/cycle.rs:15` `.expect()` | A scenario item with a huge tenure makes the date past year 9999. `.expect()` then panics, and `panic = "abort"` kills the server. One request from any signed-in user takes it down. Huge tenure also allocates one Flow per month, which can run out of memory. |
| C3 ✔ | `src/planner/goals.rs:85-86`                                                                                                      | A dated goal that is "Behind" and gets a tiny `give` pushes `reached_by` past year 9999. The same `.expect()` panics and aborts the process on `GET /api/goals`.                                                                                                  |
| C4 ✔ | `src/joy/api/year.rs:463` `replace_word`                                                                                          | Cuts the original text at byte offsets found in its `to_lowercase()` copy. A name like "Cafe İzmir" before a partner's name garbles the text or panics. The panic aborts the server again on every load of that year page.                                        |

## High

| #               | Where                                                                              | Issue                                                                                                                                                                                                                                                        |
| --------------- | ---------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| H1 ✔            | `src/joy/db.rs:354`, `src/joy/api/wishlist.rs:476`                                 | Deleting a slip cascades to every kept date, memory and task made from it. Spend totals drop, and money paid from the jar is lost with no refund. (2 agents found this independently.)                                                                       |
| H2 ✔            | `src/statement.rs:147-148`                                                         | A header "Debit/Credit" matches both the debit and the credit checks. The amount column is never read, so every row is skipped.                                                                                                                              |
| H3 ✔            | `src/handlers/ingest.rs:706,733`                                                   | The duplicate key includes the account or card id (or `""`). Re-importing the same file against a different target duplicates every row.                                                                                                                     |
| H4 ✔            | `src/handlers/ingest.rs:750`                                                       | Alert matching is not scoped by card or account. An alert on card A causes a statement row on account B to be silently dropped.                                                                                                                              |
| H5 ✔            | `src/handlers/card_cycle.rs:593-600`                                               | "Spent this period" only adds back the first (base) bill's payment. Repayments across more than one cycle undercount spend. Cards with no cycle days (`_ => 0`) read as 0 spent after a payoff.                                                              |
| H6 ✔            | `web/src/services/api.ts:66-80`                                                    | Every 401, including a wrong password on login, reloads `/auth` and the request never resolves. The user sees no error.                                                                                                                                      |
| H7              | `src/joy/photos.rs:36-43`                                                          | `max_alloc` is not applied to JPEG output in `image` 0.25. A 12000×12000 JPEG decodes to about 432 MB, about 864 MB if rotated. Uploads have no concurrency limit, so this can run the VM out of memory.                                                     |
| H8              | `src/joy/api/history.rs:683,783`, `wishlist.rs:323`, `goals.rs:250`, `moves.rs:93` | Money amounts have no upper bound. Two huge values overflow SQLite `SUM()`, and `/jar`, `/kept`, `/goals` and the dashboard return 500 until the data is fixed. In Rust, the arithmetic wraps silently. **Fix in one place: a shared max-amount validator.** |
| H9              | `src/planner/goals.rs:72` + `handlers/goals.rs:138`                                | A target of `i64::MAX` overflows `needs`, which hands phantom money to the goals listed after it.                                                                                                                                                            |
| H10 ✔ (partial) | `src/handlers/export.rs:70`, `wishlist.rs:52`                                      | A sealed surprise's slip still appears in the partner's slip list and in their export. The comment in `export.rs` says it is kept out.                                                                                                                       |
| H11             | tests                                                                              | No tests cover deferred settlement (the legacy test is disabled), moves record/undo, card delete_transaction/reset, or `import_joy`.                                                                                                                         |

## Medium

**Money / planner**

- `projection.rs:490` – a fixed deposit whose maturity date has already passed never pays out and keeps compounding.
- `projection.rs:556,604` – maturity values are keyed by the item _name_, so items with the same name share one value.
- `projection.rs:577` – maturities beyond 60 months are truncated to the month-60 balance.
- `projection.rs:480` – scenario items dated before today are silently ignored.
- `handlers/projection.rs:147` – a shortfall that is already in the baseline is dropped even when the purchase makes it worse, so a "fits" verdict can be false.
- `projection.rs:465` – the card bill is debited only on its exact `next_due_date`. If that date is missing or past, the bill drops out.
- `handlers/plan.rs:157` – a partial commitment update resets frequency, category and active to defaults (for example, it resumes a paused yearly bill as monthly).
- `autopost.rs:119` – an alert without "Avl Bal" stops the scheduled posting, but the balance is never updated. The 2-day/5% match window also over-matches.
- `autopost.rs:101` – changing a commitment's day double-posts that month.
- `alerts.rs:286` – refunds and cashback are classified as income, which inflates the savings rate.
- `ingest.rs:161` – two identical same-day charges with no reference collapse into one.
- `ingest.rs:174` – `INSERT OR IGNORE` swallows CHECK violations, reports them as "duplicate", and skips the balance update.
- `card.rs:706` ✔ – `defer_update` has no sign check, so a negative settle lowers the total due.
- `card_cycle.rs:204,298` – uncleared pending charges vanish after 30 days.
- `card.rs:567-600,434` – `ORDER BY timestamp` has no tiebreaker, so the wrong "latest" event can be picked on delete.
- `moves.rs:110` – moves are not idempotent, so a double-submit or retry moves the money twice.
- `dashboard.rs:210-227` – deleting an account or card, or toggling `locked`, rewrites past net worth.
- Legacy money stored as `REAL` and handled as `f32` (`initial_schema.sql`, `card.rs:835`, `card_cycle.rs:88`).

**Dates / Joy**

- `db.rs:1025` – deleting a savings deposit has no balance check, so the jar can go negative.
- `decide.rs:618` – the peek cap trusts the client-sent `used`, so rerolls are unlimited.
- `decide.rs:943`, `wishlist.rs:126` – accept and plan ignore vetoes and archived slips.
- `api/mod.rs:495` – `decide_month` commits before `add_saving`. If that fails, the leftover is lost for good.
- `db.rs:287` – `save()` commits before `set_pairs`. If `set_pairs` fails, a retry creates a duplicate slip.
- `year.rs:573` vs `db.rs:678` – gross and net "spent" are shown on the same page.
- `regular.rs:193,198,220` – a bad amount or `record_visit == false` returns 200 ok with nothing saved. `regular.rs:503`: "₹400" is stored as cost 0.
- `schedule.rs:322` – `fit()` ignores the current time, so "today" slots can start in the past.

**Security**

- `common.rs:97-101` – the per-username login bucket lets anyone lock out a known user.
- The Joy API token is stored in plaintext. Daily `VACUUM INTO` backups are unencrypted and kept 7 days.

**Web**

- `AuthProvider.tsx:19` – logout doesn't clear the React Query cache, so the next user briefly sees the previous user's data.
- `WhatIfPage.tsx:77` – `useDebounced` gets a fresh object every render, so the page re-renders every 250 ms.
- `utils/joy.ts:41` – the UTC `synced_at` is sliced as a local date. `daysAgo` uses elapsed hours, not calendar days.
- `joy/plan.ts:24` ✔ – after 23:00, "Tonight" picks 01:00 the next day.

## Low (abbreviated)

- **Auth:** no token revocation (role is frozen for 24h); username enumeration through the 409 and login timing; the invite join has no rate limit; PASETO errors leak on 401; no CSP; the token is in localStorage.
- **Ingest:**
  - `parse_amount` drops the `-` sign.
  - Negative values in the debit/credit columns lose their sign.
  - The delimiter sniff uses the first line containing "ate".
  - Dates with letters and a time are never stripped.
  - A stray quote swallows the rest of the file.
  - `import_joy.rs` HashMap indexing panics on dangling references.
- **Cards:** `update()` doesn't check rows_affected; UTC vs IST `created_at`; a cache race keeps a stale list for an hour; negative `amount_due` is accepted.
- **Joy:**
  - `unveto` clears both partners' vetoes.
  - A note-only post clears the rating.
  - 403 vs 404 reveals that a sealed surprise exists.
  - The `back` path check accepts `/\evil.example`.
  - Photo files are deleted before their DB row.
  - `swap_plan_b` ignores a false result and leaves the old tasks.
  - The month and year pages pick a different "best night".
  - `Path<i32>` returns 400, not 404.
  - A bad `budget` in the middle jar means no cap.
  - A failed weather fetch overwrites a good cache entry.
  - `end_by` is hard-coded to 22:00.
- **Tax / review:**
  - FYs before 2025 fall back to the _latest_ slabs.
  - The month "2026-1" isn't normalised.
  - The month close uses today's plan for past months.
  - The amount regex has no word boundary.
- **Web:**
  - The server's error text is hidden on the auth page (`error.response?.data`).
  - Stale full-object commitment updates can race.
  - The ₹100L/₹1Cr label boundary is wrong.
  - The XHR upload has no `onabort`/`ontimeout` handler.
  - The partner-share field rounds paise.
  - A few timers aren't cleared.
- **Schema:** `auto_postings` rows are orphaned; missing indexes (`joy_history.activity_id`, …); `tasks.md` is stale.
- **Misc:** `backup.rs:32` marks the backup done before it runs; `/api/joy/partner` returns success with no link.

## Product: is it really one app? (merge review)

Not bugs: places where money and Dates still behave like two apps sharing a login. All checked against the code.

**P1 – The app still treats Joy as an external service**

- Money → Spending still shows a "Joy date budget" box (`SpendingPage.tsx:103`, `JoyConnect.tsx`) that asks for a Joy address and an API token, so the app would be linked to itself over HTTP. "Joy couldn't be reached" and "last sync failed" are leftovers from that.
- `handlers/joy.rs` and `handlers/review.rs:100` read the local couple tables, then fall back to the remote `joy_links` fetch. The fallback, `joy_links` and the plaintext token (see Security) can all go.
- Mixed naming: "joy" (the app), "Joy" (the old link), "Dates" (the tab), plus `FLINDERAX_UTC_OFFSET_MINUTES` and `flinderax-whatif-v1`.

**P2 – Two sources of truth for the same thing**

| Concept                 | Money side                                                                                    | Dates side                                       |
| ----------------------- | --------------------------------------------------------------------------------------------- | ------------------------------------------------ |
| Partner covers ₹X/month | JoyConnect form                                                                               | Dates → Settings (`set_partner` writes both)     |
| Saving up               | Goals / sinking funds                                                                         | `joy_savings` jar                                |
| Budget                  | Spending allowance in the Plan                                                                | Dates monthly budget with rollover               |
| What a date cost        | Bank-alert transaction, guessed as a date by matching within ±1 day and 5% (`planner/joy.rs`) | `actual_cost` / other spending, typed in by hand |
| Who owes whom           | Not modelled                                                                                  | `joy_settlements` (settle-up)                    |

So every date is recorded twice and the two records are tied together only by a guess. A settle-up never changes an account balance. Money paid from the jar never shows up in Goals. The Dates budget isn't part of the Plan's needs / spending / savings split.

**P3 – Safe to Spend doesn't know about dates.** `src/planner/` (Safe to Spend, bills, afford, projection) has no Dates input. A date planned for Saturday with an estimated cost isn't held back and doesn't appear in "due soon". "Can I afford it?" and What-if ignore planned dates too. The Today dashboard shows the Dates card next to a main number that doesn't include it.

**P4 – Money is per person, Dates is per couple.** A partner who signs up only for Dates lands on Today, with an empty Safe to Spend and "No cards yet. Add your first card". The sign-in page's "Your money and your dates, in one place" doesn't hold for them. They need either a Dates home screen or a "not using money" state.

**P5 – You can see the seams in the UI**

- Dates pages render the global header ("joy" wordmark, five tabs, and the "Add card" button), then Dates' own "joy" wordmark with Jar/Slips/Kept, then a third subnav row (`DatesApp.tsx:27`). That's two logos, three rows of navigation, and "Add card" inside the date jar.
- Dates keeps its own fonts and tokens (Fraunces/Caveat, `.joy` scope), so it doesn't match the Ethereal theme on the other tabs.
- Settings live in four places: Plan settings, Dates → Settings, the ingest key on Spending, and the Joy link on Spending.

**P6 – Review, export and calendars only half-merged.** Month close gets one sentence about dates and doesn't reconcile them against transactions. The export keeps the two sides in separate sections. Bill due dates and planned dates are two separate calendars (Dates has its own ICS export), and there's no single "what's coming up" list.

**Suggested order:** (1) remove the remote Joy link (P1); (2) hold planned dates in Safe to Spend and "due soon" (P3); (3) keep one record per date by linking the matched transaction to it and filling in the actual cost (P2); (4) give Dates-only partners a home screen, and add one header and one settings page (P4, P5).

## Suggested fix order

1. Rotate `PASETO_KEY` (C1).
2. Remove the panic paths: return an `Option` from `cycle::clamped` and bound tenure, months and year everywhere (C2, C3). Fix `replace_word` (C4). Consider `panic = "unwind"` plus `CatchPanicLayer` as a safety net.
3. Add a shared amount validator, positive and capped at about ₹10^12 (H8, H9, negative-amount items).
4. Fix the slip delete (soft-delete/archive) and the surprise leak (H1, H10).
5. Fix the statement import (H2–H4) and card spend (H5).
6. Fix login 401 handling (H6) and the JPEG decode limit (H7).
