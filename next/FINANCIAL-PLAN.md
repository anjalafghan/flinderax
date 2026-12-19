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

## Reviewing an opening

Use a private standalone SQLite backup in DELETE journal mode. A live WAL database copied without its sidecar can omit recent transactions. The ignored test below reads the file into memory, applies the same SQLx migrations as the application, and rehearses the transition there. It never writes to the file. Keep backups and reports outside version control.

```sh
JOY_REVIEW_DB=/absolute/path/to/standalone-backup.db JOY_REVIEW_MONTH=YYYY-MM \
  SQLX_OFFLINE=true cargo test --test calendar_review -- --ignored
```

Use the final legacy spending month. The rehearsal retains each income owner's existing period key on the first day of that month, checks that it still applies on the last day, then verifies two first-of-month boundaries, account arithmetic, database integrity and foreign keys. It does not approve an opening. Reconcile actual bank balances against later statements, pending transfers, card charges, named goals, shared cash and remaining bills before enabling a calendar. A projection is never proof that cash arrived.

An empty `calendar_cutover` keeps legacy periods. Calendar users retain their actual salary dates and suppress scheduled income postings. A spending-account credit matching the source and arriving after the configured threshold is reserved for the following month. Leave any salary with a different amount or account for individual review. Earlier synthetic postings require reconciliation. The separate verified-income switch can be enabled in Pay and settings before cutover. It leaves automatic fixed payments available.

## Shared and personal choices

The Money and Dates contribution control confirms a budget decision only. Bank evidence or a verified balance is still necessary. Fronting uses the full contribution, including the amount funding the shared deposit. The server rechecks the reviewed state and both personal allowance and available cash. A changed amount or month requires a new decision. Existing shared rollover choices are stored in the date jar.

For a spending-account debit tagged donation, bills, fees or office travel, choose **Extra · Pay from Myself** on Transactions. The ordinary tag remains. Reverting restores regular matching, and a category change removes the override. Reserve withdrawals still use the existing question flow.

The Claude connector reads `money_calendar_targets` and `money_dates_funding` under the existing money read scope. Neither can change a decision or post cash.
