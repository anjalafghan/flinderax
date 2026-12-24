# Three Taps Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every feature opens within 3 taps from any page, and adding a slip or updating a payment is saved within 3.

**Architecture:** One "Add or update" sheet, opened by a + in the shell, plus one form per kind of record, shown in the existing `Sheet` from the + and from the record's own row. Budget absorbs the pages below it. A tap-counting browser test is written first and drives the rest.

**Tech Stack:** React 19, React Query, Tailwind v4, Bun tests, Playwright. No server change.

**Spec:** `docs/superpowers/specs/2026-12-24-three-taps-and-fonts-design.md`, "How a tap is counted" and Parts 2 and 3. Part 1 (fonts) is done.

**Execution:** native, in this session, one task per commit on `develop`. Nothing is released until every task is done and the owner says so.

## Global Constraints

- Counts as a tap: every tab, button, link or row, including Save. Does not: typing, scrolling, swiping, choosing values in an open form.
- Allowed after the third tap: "Are you sure?" on a delete, "Both are real, save" and "Save it anyway", later steps of a flow in steps.
- No change to a money rule, route or table. Existing write hooks are reused, so `Idempotency-Key`, the outbox and `SaveAnyway` keep working.
- A bank's payment keeps its amount and day; a typed card payment's amount can't be edited.
- Never two sheets at once. Each form exists once.
- Controls at least 44px tall; nothing wraps mid-word or runs off at 375px. Colours by token, never hex.
- Destructive actions come last, apart from the rest, and ask once.
- The repository is public: made-up names in tests. Commit by path; the owner has unrelated changes in the tree.

## Review Focus

1. A tap outside the sheet, or the phone's Back, with a half-typed form: the sheet asks before it throws the text away (Task 2).
2. No signal while saving from the sheet: the save joins the outbox, the sheet closes and says it is waiting (Task 3).
3. A double tap on Save: one record (Task 3).
4. A payment that changes or goes while its sheet is open, because a refetch lands: the form keeps what was typed (Task 4).
5. An old address (`/money/goals`, `/money/fixed#…`) from a notification or a bookmark: it lands on the right section of Budget (Task 6).

## Files

- Create `web/src/add/AddButton.tsx`: the + for the bar and the sidebar.
- Create `web/src/add/AddSheet.tsx`: the menu, the payment lists and which form is open.
- Create `web/src/add/SlipQuick.tsx`: the three-field slip form, in shell components, since Dates' styles load only in Us.
- Create `web/src/money/transactions/TxnForm.tsx`, `web/src/money/goals/GoalSheet.tsx`, `web/src/money/fixed/PaymentSheet.tsx`, `web/src/money/wants/WantSheet.tsx`, `web/src/money/plan/{IncomeSheet,SettingSheet,AccountSheet}.tsx`, `web/src/money/cards/CardActions.tsx`.
- Move `web/src/money/wants/Sheet.tsx` to `web/src/components/ui/sheet.tsx`.
- Create `e2e/taps.ts` (the counter) and `e2e/taps.spec.ts` (the limits).

### Task 1: The counter

**Produces:** `tapper(page): { tap(l: Locator): Promise<void>; count(): number }` in `e2e/taps.ts`; `LIMIT = 3`.

- [ ] **Step 1:** Write `e2e/taps.ts`. `tap` clicks and adds one; nothing else counts.
- [ ] **Step 2:** In `reach.spec.ts`, `from_today` uses it, starting after Today is on screen. A row whose control is a button that opens something counts one more. Assert `count() <= LIMIT`, listing every feature over it with its count.
- [ ] **Step 3:** Add the missing rows. Us: write, change, plan, take out and put back a slip; mark a day; a kept date's day, time, cost, line, photo and removal; a regular's edit, night amount and stop; Middle; a year's photo and story. Money: fix, file and delete a payment; a card's edit, charge, EMI and figures. People: a date, a fact, a follow-up. Me: delete a reading, edit a treat.
- [ ] **Step 4:** Run it. Expected: FAIL, naming at least 23 features. Keep the list in the commit message; mark those rows `todo: true`, which the test reports but does not fail on. Every later task removes its own, and Task 9 removes the flag.

### Task 2: The sheet and the +

**Produces:** `Sheet({ title, onClose, onBack?, dirty?, children })`; `useAddSheet(): { open(): void }`; `AddButton({ place: "bar" | "side" })`.

- [ ] **Step 1:** Unit tests: `onBack` shows a "Back" button of 44px; with `dirty`, Escape and a tap outside show "Leave without saving?" with "Keep writing" and "Leave"; browser Back closes the sheet and stays on the page.
- [ ] **Step 2:** Move and extend `Sheet`; update its importers.
- [ ] **Step 3:** The phone bar becomes five columns: Today, Money, +, Us, Me. The + is a round `bg-primary` button named "Add or update". The sidebar gets an "Add" pill under the wordmark. Neither shows on `/auth` or `/joy/e/`.
- [ ] **Step 4:** `AddSheet` is loaded lazily, and preloaded on `pointerenter` and `touchstart`. Its menu: Slip, Payment, Kept date, Fixed payment, Goal, Person.
- [ ] **Step 5:** Check at 375px that the five columns fit and that the bar still dims in the Us show. Commit.

### Task 3: Adding, saved in 3

**Consumes:** Task 2. **Produces:** `SlipQuick({ onDone })`.

- [ ] **Step 1:** `e2e/taps.spec.ts`: "a slip is saved in 3 taps from Money": +, Slip, type "Kite flying" and 200, Save; then the count is 3, the page is still Money and the slip is in Slips. A second test: Save tapped twice makes one slip.
- [ ] **Step 2:** `SlipQuick`: the idea (required, 120 characters), cost for both of us (required, 0 is free), how long. It reads the form's defaults and saves with `saveSlip`, as `SlipFormPage` does. "Add more" opens the full page with what was typed. A duplicate shows the server's words and "Save it anyway".
- [ ] **Step 3:** With no couple yet, Slip and Kept date lead to `/joy`.
- [ ] **Step 4:** Payment, Fixed payment, Goal and Person show `AddTxn`, `PaymentForm`, `GoalForm` and the person form in the sheet. Kept date goes to `/joy/kept#add`, whose form is then open.
- [ ] **Step 5:** Offline test: the save says it is waiting for signal, as other queued saves do. Commit.

### Task 4: Updating a payment, saved in 3

**Produces:** `TxnForm({ t, onDone })`; `PaymentSheet({ payment, onDone })`.

- [ ] **Step 1:** `taps.spec.ts`: from Today, file a bank payment (+, the payment, Food); fix a typed one (+, the payment, change 120 to 150, Save); change a fixed payment (+, the payment, change its amount, Save). Each is saved at count 3 or less.
- [ ] **Step 2:** `TxnForm` takes over what opens under `TxnRow`: "Remember for this payee" first, then the category choices, funding choices and Delete. For a typed payment, amount, day, payee and category are fields with one Save, sent as one `UpdateTxn`. Its state starts from `t` and is not reset by a refetch.
- [ ] **Step 3:** `PaymentSheet` is `PaymentForm` with Put off and Delete under it. An EMI's row opens the EMI form.
- [ ] **Step 4:** The sheet lists Just paid (8, newest first), Fixed payments (all, next day first, switched off last), then Earlier payments, one month at a time through `useTxns` as the end scrolls into view. It stops after 3 empty months in a row.
- [ ] **Step 5:** `TxnRow` becomes one button, "Tea stall, ₹120, Food", which opens `TxnForm` in a sheet. With `tick` it stays a tick box. Update its tests. Commit.

### Task 5: Budget's rows

**Produces:** `GoalSheet({ goal, onDone })`, `WantSheet({ envelope, onDone })`.

- [ ] **Step 1:** Take `todo` off the goal and want rows in `reach.spec.ts` and run it. Expected: FAIL.
- [ ] **Step 2:** `GoalSheet`: put money in, the goal's fields, then Skip this month, Bought it and Archive, each under the same conditions as today. A put-away goal offers Restore.
- [ ] **Step 3:** `WantSheet`: the monthly amount, Pause or Resume, Take back, Bought it, Move up and Move down. Take back shows its form in the same sheet.
- [ ] **Step 4:** Rows on Budget open them. The ⋯ and More buttons go. Run the test, then commit.

### Task 6: Budget takes in its pages

- [ ] **Step 1:** Tests: `/money/goals`, `/money/fixed` and `/money/plan` land on `#goals`, `#bills` and `#pay` of Budget, with the section in view. A goal, a fixed payment, an income and a setting each open at count 3.
- [ ] **Step 2:** Budget's order: goals (summary, gaps, fill order, put-away), wants, bills and fixed payments, pay and settings, targets. Lists stay cut as `docs/design.md` says.
- [ ] **Step 3:** `IncomeSheet` and `SettingSheet` hold one income and one setting. "Assumptions" on Budget opens the review's `Editor` in the sheet. Financial review stays a page.
- [ ] **Step 4:** Point every link in `web/src`, and the paths the server puts in actions and notifications, at addresses that still work. Commit.

### Task 7: Accounts and cards

**Produces:** `AccountSheet({ account, onDone })`, `CardActions({ front, cards })`.

- [ ] **Step 1:** Take `todo` off the account and card rows. Expected: FAIL.
- [ ] **Step 2:** Tapping an account opens its balance, details and other actions.
- [ ] **Step 3:** Under the front card: Type in figures, Add an EMI, Add a charge, Edit card. Each opens its form with a "Which card" field set to the front card. Its EMIs and charges are rows that open their forms. The card's page keeps its history. Commit.

### Task 8: Us and Me

- [ ] **Step 1:** Take `todo` off the remaining rows. Expected: FAIL.
- [ ] **Step 2:** Kept: an opened date shows its fields without "More" or inner folds; Remove from Kept comes last. A planned date has "Change this date". A sealed surprise is unchanged, and still answers as before to the partner it is for.
- [ ] **Step 3:** Slips in the drawer are rows with Put back. A regular's page shows its fields, night amounts and Stop. A person's page shows its forms open. Year becomes a tab after Calendar.
- [ ] **Step 4:** Tapping a health reading offers Delete; "Tidy up" goes there and on card history. A treat's row opens its form.
- [ ] **Step 5:** Add an API test that a partner's transactions, slips and kept lists give the + sheet nothing about a sealed surprise. Commit.

### Task 9: Close

- [ ] **Step 1:** Remove the `todo` flag from `reach.spec.ts`. Expected: every feature at 3 or fewer.
- [ ] **Step 2:** In `docs/design.md`, replace "a row has one control" with the three rules, add the + and the limit; add the limit to `CLAUDE.md`'s Testing part.
- [ ] **Step 3:** Look at every changed page on a copy of real data at 375px and on desktop, light and dark.
- [ ] **Step 4:** Run `bun run check -- --e2e`. Expected: all clean. Have one fresh reviewer read the whole change, and fix what is found.
- [ ] **Step 5:** Ask before releasing.
