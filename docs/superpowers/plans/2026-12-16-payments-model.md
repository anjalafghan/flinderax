# Joined-up payments model: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development. One implementer, tests first. Steps use `- [ ]`.

**Goal:** Bills, EMIs and envelopes are one list (`commitments`). Each one is a want or a need, can end, can be paused, and is paid from a bank account or a card. Card EMI instalments come first, on the savings side, and are held in the card's pay-from account (Kotak) until the bill. A card bill splits into the EMI part (already held) and card spending (already spent from wants, to move HDFC → Kotak).

**Spec (binding):** `docs/superpowers/plans/2026-12-16-payments-model-requirements.md` (owner's words, 16 Dec).

**Architecture:** reuse what is there. `commitments` already has `bucket` (needs/savings/wants), `end_month`, `account_id` and `waiting_from`. Add two columns: `card_id` (paid by this card) and `paused_until`. Copy `card_emis` rows in. `budget()` adds a first savings line, "Card EMIs". Card money in the pay-from account already exists (`EarmarkKind::CardMoney*`, `earmarks::card_home`); card commitments feed it. Card spends that arrived as texts are already counted; only the part of a statement nobody saw is new.

**Worktree:** `/Users/anjalafghan/Documents/rust/flinderax-emi`, branch `w-emi`, from develop a544d17.

## Global Constraints

- Integer paise only. Rupees in forms go through `validate::paise_from_text`.
- New migration `next/migrations/20270101000032_payments_model.sql`. It only adds: `ALTER TABLE commitments ADD COLUMN card_id TEXT REFERENCES cards (card_id) ON DELETE SET NULL`, `ADD COLUMN paused_until TEXT` ('YYYY-MM'). Copy every `card_emis` row into `commitments` with `bucket='savings'`, `card_id`, `amount_paise=monthly_paise`, `start_month=as_of_month`, `end_month = as_of_month + months_left - 1`, `category='emi'`, `day_of_month` = the card's `due_day` or 1, `account_id` = the card's `pay_from_account_id`, `label`. Keep the `card_emis` table (dropped in a later cleanup); nothing reads it for the plan after this.
- A commitment with `card_id` set never also matches a bank debit (EMIs are billed on the card, never a bank text).
- Paused: `paused_until` ≥ month → contributes 0 that month (needs too). For a card EMI, pause means the bill's EMI part is not held that month, so it is taken from savings, as the requirements say.
- Every new table column is in `GET /api/export` and import, and `tests/api/lifecycle.rs` stays green.
- Checker (`next/compare`): the only allowed new difference is "card EMI counted first", tagged and accepted as a ruling (S6-R1). Everything else UNEXPLAINED: 0.
- Connector writes go through the existing scoped-token audit. New tools need `Change money` scope.
- Plain-English UI copy in the owner's words: "Card EMIs", "Paid by Main Card", "Pause until", "Ends after".

## Review Focus

1. An EMI whose last month has passed contributes 0, and the bill split shows no EMI part afterwards.
2. A paused need (house) in its paused month: needs drop, Myself unchanged, savings go up by the same amount.
3. No double count: a card spend that arrived as a bank text and is also on the statement counts once.
4. A card with no statement or due day: EMIs still count first in the plan; the bill split says "set the card's days".
5. Income below needs + EMIs: savings floor at 0 and nothing goes negative (saturating maths, as now).

---

### Task 1: Data and plan maths

**Files:** migration 0032; `src/rules/money/input.rs` (`CommitmentIn`); `src/rules/money/calendar.rs` (`monthly_equivalent`); `src/rules/money/budget.rs`; the commitment loader in `src/db/money/`; `.sqlx/`.

**Interfaces (produces):**
- `CommitmentIn { card_id: Option<String>, paused_until: Option<i32>, .. }`, `CommitmentIn::is_paused(&self, mi: i32) -> bool`, `CommitmentIn::is_card_emi(&self) -> bool` (`card_id.is_some() && bucket == Savings`).
- `Budget.card_emis_paise: i64`, and `savings_split[0] = SplitLine { key: "card_emis", label: "Card EMIs", .. }`.
- `sip_paise` excludes card EMIs; `rest_savings = savings_total − card_emis − sip`.

- [ ] Tests first in `budget.rs` / `calendar.rs`:
  - `card_emi_is_the_first_savings_line`: income 80,867; EMI 3,815 (card, savings); SIP 25,000. Assert `savings_split[0] == ("card_emis", 381500)`, `sip_paise == 2500000`, `rest_savings == savings_total − 381500 − 2500000`.
  - `card_emi_ends_after_its_end_month`: end 2027-01. Assert 381500 in Jan 2027, 0 in Feb 2027.
  - `paused_need_counts_nothing_until_after`: house ₹4,000 paused until 2027-01. Assert needs drop by 400000 in Jan, back in Feb, `personal` unchanged.
  - `migration_copies_card_emis` (db test): AC row (monthly 381500, months_left 3, as_of 2026-11) becomes a commitment with `end_month = '2027-01'`, `card_id` set, `bucket='savings'`.
- [ ] Implement: `monthly_equivalent` returns 0 when `is_paused`; budget splits card EMIs from SIP; the loader reads both new columns.
- [ ] Commit.

### Task 2: Card money and the bill split

**Files:** `src/rules/money/earmarks.rs` (card money); `src/db/money/cards.rs` (`CardBreakdown`); `src/rules/money/cards.rs`.

**Interfaces (produces):**
- Each card's held card money adds that period's card EMI instalments, held in `card_home(pay_from)`.
- `CardBreakdown` gains `bill_split: Option<BillSplit>`, where `BillSplit { total_due_paise, emi_paise, card_spending_paise, already_moved_paise, to_move_paise, due_date }`. `card_spending = total_due − emi`; `to_move = card_spending − already_moved` (moves to the card's pay-from account this cycle), floored at 0.
- The statement's card spending that no bank text recorded, `unseen = card_spending − card spends already counted in that cycle` (floored at 0), counts as spent from Myself in the period of the statement (`PlanInput.bank_spent`-style input, once per statement).

- [ ] Tests first:
  - `bill_10000_with_emi_3815_moves_6185`: Assert `emi_paise == 381500`, `card_spending == 618500`, `to_move == 618500`.
  - `card_spend_seen_as_text_is_not_counted_twice`: a ₹49 card text in the cycle and a statement of ₹49 + EMI. Assert `unseen == 0`.
  - `unseen_card_spending_lowers_myself_once`: statement card spending ₹1,000, nothing seen. Assert Myself drops by 100000 in that period only.
  - `emi_is_held_in_the_pay_from_account`: earmarks for Kotak include card money ≥ 381500 after payday.
  - `card_without_days_has_no_split`: `bill_split == None`.
- [ ] Implement, regenerate ts-rs bindings (`UPDATE_GOLDEN=1 cargo test ts_bindings`), commit.

### Task 3: Screens

**Files:** `web/src/money/fixed/` (the fixed-payments form and list); the Cards page; the "Move ₹X HDFC → Kotak" action.

- [ ] Tests first (`*.test.tsx`):
  - The form has "Want or need", "Paid by" (accounts and cards), "Ends after" (optional month) and "Pause until" (optional month).
  - The list shows "AC EMI · ₹3,815 · Paid by Main Card · 1 left".
  - The bill sheet opened from the move action shows total due, "EMI part, already in Kotak", "Card spending, to move" and the due date.
- [ ] Implement with existing `panel.tsx` blocks. Commit.

### Task 4: Connector tools

**Files:** `next/mcp/src/tools.ts` (+ `tools.test.ts`); `src/http/money/plan.rs` (create/update accept `card_id`, `paused_until`); `route_contract` stays green.

**Tools:**
- `money_payment_save`: add or change one fixed payment (`commitment_id?`, `label`, `amount_rupees`, `bucket`, `frequency`, `day`, `paid_by_account_id | paid_by_card_id`, `end_month?`, `paused_until?`). It calls `/api/plan/commitment/create|update`.
- `money_payment_end`: sets `end_month` to the current month (no delete).
- `money_card_days`: sets `statement_day` and `due_day` (`/api/card/update`).
- `money_card_bill`: reads `bill_split` (`/api/card/breakdown`).

- [ ] Tests first: each tool posts to its route with paise built from rupees, and is refused without `Change money` scope. Commit.

### Task 5: Checks

- [ ] `bash next/scripts/check.sh`; `bun run next:e2e`; checker on `cmp15/o2.db`. Expected: UNEXPLAINED 0, with the S6-R1 difference only. Record S6-R1 in `docs/superpowers/rulings/`.
