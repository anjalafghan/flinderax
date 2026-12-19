# Joy financial plan

## Accounting contract

The existing bank ledger owns cash. One user-confirmed transfer may have multiple observations (tap, debit SMS, credit SMS and both statements). Match by user, account, side, amount, time and reference where available. Preserve distinct equal transfers. Never post a new balance move for a planning decision. Retain the existing keyed write, undo, statement enrichment and partial cover paths.

The spending month is a calendar month. Late-month pay can fund the following month. Actual payment dates still determine bank cash and due dates. Expected income is shown separately. A target allowance uses only own income. Keep a personal cushion and the shared contribution separate. A planned purchase may draw from several explicitly selected sources. Shared leftovers persist. Personal leftovers await a decision (keep, save or split). No automatic loan from next month.

Protect card repayment and fixed bills before voluntary transfers. A statement payment settles a liability once. Emergency money is protected. Freedom savings may be deliberately drawn and replenished. Unknown credits require an explanation before assignment. An expense category and its source of funding can differ. Household advances remain receivable. Train reloads move cash. Actual fares consume travel. Date travel and experiences can link to one outing without changing their total.

## Delivery and rollout

Keep Rust authoritative for money in integer paise. Reuse the authenticated API, typed web client, existing scoped MCP transport and shared date jar. No user-specific presets or statements in fixtures. Never reset an existing database. Migrations must be additive. Keep historical date IDs, couple links, media files and permissions. Check changes against a disposable copy before release. Neither a local test nor passing CI authorizes deployment.

## Acceptance scenarios

- Salary arrives before month start, on time or late. No second reset.
- Split investments and donations. Personal excess reduces personal funds exactly once.
- Reversible allocation, direct reserve spend, wallet reload and grocery reimbursement.
- Shared rollover survives multiple months and never increases personal money.
- Fixed, flexible, recurring and finite plans have honest deadlines and expose shortages.
- Tap then bank evidence, bank evidence then tap, retries and same-amount distinct transfers.
- Card purchases, card-funded bills and partial settlement preserve coverage.
- App and connector agree for the same user and date. Money-only tokens cannot read private date metadata.
- Existing accounts, authentication, photos and date history survive migration and rollback rehearsal.
