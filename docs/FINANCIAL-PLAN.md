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

## Month close

On calendar plans, open **Myself** on Today or visit Money. The personal split uses the smaller of the previous tracked remainder and cash still free after the new month's obligations, shared funds and personal allowance. Missing tracking offers no automatic carry. Outstanding questions, uncovered savings or an account gap pause the choice. The server checks the amount again when saving. An odd paise on a half split goes to savings. Undo is available before an allocation move or skip while the split is still backed. Once moved, use the reserve withdrawal flow.

Confirmed or explicitly fronted shared funding can carry forward automatically at settlement. A previously decided jar month wins. Missing confirmation or changed contributions leave the month for review. Neither rollover creates a bank transaction.

## Household groceries

From the calendar bridge onward, spending-account and card purchases tagged Groceries open claims automatically. The money stays unavailable to Myself until repaid. Card purchases already count in the card snapshot. Choose **Make personal** on a purchase to exclude it, or reclaim it later. In Transactions, mark an eligible spending-account credit as a parental repayment. Each credit counts once, in the month received, up to the claims outstanding on that date. A partial repayment leaves the balance open. Undo a repayment before excluding a purchase that backs it. A changed credit requiring review cannot increase the allowance.

These decisions never create a second ledger entry. The connector can read the household balance and personal month-close choice with `money_groceries` and `money_rollover`.

## Confirmed partner SMS

A verified reference transaction in `dates_credit_rules` opts one owner and couple in. Its month records which Dates budget the payment funded. A later SMS must match the spending account, exact normalized sender, agreed amount and a unique 12-digit bank reference. A single eligible credit in the final seven days of the previous month or first seven days of the budget month counts once, from the start of the budget month or receipt, whichever comes later. Multiple matches require review. A matching credit releases a personal advance. Return to waiting overrides detection for that month. Removing the rule stops future detection. The rule reads existing ledger rows and never posts a transfer.
