# UI vs feature gaps (next/), 18 Dec 2026

Audit: every write route in `next/src` checked against what `next/web/src` lets a person do.
Goal: anything the server supports for a person has a control in the web app. No new server
features; only one small server change (health readings carry their id so they can be deleted).

Each batch touches its own files, so the batches run side by side. Every batch: follow
`docs/design.md` and the existing forms (`PaymentForm`, `Labelled`, `MoneyInput`, `pillClass`),
amounts typed in rupees go through `toPaise`, add tests next to the code, keep web typecheck,
lint and tests clean.

## A. Cards (`web/src/pages/Cards.tsx`, `CardDetail.tsx`, `web/src/money/cards/*`)
1. Add a card (`/api/card/create`): name, bank, last 4, statement day, due day, limit, pay-from account, colours.
2. Edit a card (`/api/card/update`) from its page, pre-filled. (The bill sheet already tells people to set the card's days.)
3. Delete a card (`/api/card/delete`) with a confirm.
4. Clear a card's history (`/api/card/reset`) with a confirm.
5. EMIs on the card page: list `breakdown.emis`, add / edit / delete (`/api/card/emi/*`).
6. Not posted yet: list `breakdown.pending_charges` (and the stale total), add one, clear one (`/api/card/pending/*`).

## B1. Transactions and imports (`web/src/money/transactions/*`, `pages/Transactions.tsx`, `money/StatementImport.tsx`)
1. Edit a hand-typed row's payee, amount, day; "remember for this payee" when re-filing (`/api/ingest/transactions/update`).
2. Uncategorised payees panel: file a payee's rows at once (`/api/ingest/payees`, `/payees/categorize`).
3. Column mapping when an upload answers `needs_mapping` (`/statement/preview`, `mapping`, `save_profile`, `label`).
4. "Re-file imported rows" (`/api/ingest/recategorize`).

## B2. Accounts, goals, fixed payments (`money/plan/AccountsSection.tsx`, `money/goals/*`, `money/fixed/PaymentForm.tsx`)
1. Account create: opening balance, institution; for FD/RD: rate, maturity, renewal, payout account, kept for Dates, locked.
2. Edit on every account, not only wallets.
3. Goal contribute: note. Goal create: holding account, emergency-fund kind.
4. Fixed payment: "Goes to account" (`to_account_id`) and "Starts" (`start_month`).

## C. Dates jar (`web/src/joy/**`, `web/src/money/DateGroups.tsx`)
1. Stop sharing an envelope link: slip (`/slips/{id}/unshare`) and kept date (`/history/{id}/unshare`).
2. Settle: note.
3. Kept date "change time": expected cost.
4. A night's place in EditAmount; edit price / place and delete for each past night on the regular's page.
5. Past night: "somewhere else" place and "We skipped it".
6. Budget spend: "for which date?" (`history_id`).
7. Payment group to a new date: place and day.
8. Fill in details of a hand-marked day (`/api/dates/custom`, `/slips/{id}/dress`).

## D. People, me, health, treats, tokens (`web/src/people/*`, `web/src/me/*`, `pages/Me.tsx`, health server)
1. Treat jar on / off (`/api/treats/settings`); show whether it is on.
2. Edit a person's date; label and remind-days on add and edit; show the label.
3. Health: delete a reading (server: `Point` gets `mark_id`, ts-rs regenerated); optional note on add.
4. Token expiry on create (Never / 30 / 90 / 365 days).
5. "Download my data" (`/api/export`).
6. People: note on add; "Coming up" list from `upcoming`.
7. Health: "next weigh-in by"; Settings: "Signed in as".

Left out on purpose: the reminders calendar link (the feed is still empty until Stage 4), MCP-only
reads (`preview-draw`, `pending-happened`), routes with no edit counterpart on the server.

## Then
`bash next/scripts/check.sh --e2e`, then a pass for optimising Rust, TypeScript and the tests.
