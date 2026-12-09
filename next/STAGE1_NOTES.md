# Stage 1 on the production copy

Run on 9 Dec 2026 against a fresh `bun run pull-prod` (pulled the same day): the old app on
`:3200` (`bun run dev:prod`) and the rebuilt one on `:3300` (`bun run next:dev`, which imports
`local-data/joy.db` afresh each run). Counts and structure only; no personal content.

## Import

- Every kept table: old = new (35 tables, from 6 users, 1 couple, 826 transactions, 339 slips,
  68 kept dates, 15 date photos). `foreign_key_check` and `integrity_check` are ok.
- All 91 tables of the old database appear in the report: kept, archived as removed (30 tables
  plus 3 dropped columns), or recorded as waiting for later stages (26 tables).

## Old (:3200) against new (:3300), signed in as each partner

Compared through the Date Jar's GET API (`/api/couple`, `/api/dates/{jar,slips,kept,custom,regulars,year,pending-happened,packs}`,
`/api/joy/{summary,settle}`), key by key and array by array, and in a browser (Jar, Slips, Kept,
Museum, Calendar).

Identical for both partners: couple, jar, custom days, regulars, year, pending "did it happen?",
packs. Kept and Museum show the same 9 date cards; all 21 photo links load on both and are
byte-identical. No page shows an error and no request fails on either side.

Differences, each explained:

| Where | Difference | Why |
| --- | --- | --- |
| `/api/dates/slips` items | `vetoed_by`, `my_want`, `both_want` only in old (every slip) | Removed features: vetoes and quiet marks (`joy_vetoes`, `joy_wants` are archived). |
| `/api/dates/kept` | `savings` only in old | Removed feature: the Dates savings jar (`joy_savings` archived, `joy_history.from_savings` archived). |
| `/api/joy/summary` | `dates_saving_paise` is 0 in new; `partner_paise`, `month.your_share_paise`, `month.your_budget_paise`, `recent[].your_share_paise` differ | Expected until Stage 2: the trips RD's monthly payment comes from commitments, which are not rebuilt yet, so `dates_saving` is 0. Every one of these figures differs from the old one by exactly that monthly payment (checked for both partners). |
| `/api/joy/settle` | `your_share_bps`, `balance_paise` differ | The same: the share is derived from what the partner covers less the trips RD payment. |

Nothing needed fixing.

## Export

`GET /api/export` is new in this stage (the plan had left it out). It follows the old export's
shape for the tables the new schema has, and tightens one thing: put-backs, draws and pairs of a
slip still sealed for you are left out too (the old export sent them with the slip's id).

## Schema notes

- The baseline migration's header (`migrations/20270101000000_baseline.sql`, line 8) says
  `joy_checkins` is left out; migration `20270101000002_joy_checkins.sql` adds it back. Migrations
  are checksummed, so the header stays as it is.
- Migration `20270101000003_balance_moves.sql` (the freshness model, R17): `accounts.base_paise` is
  the real figure at `balance_as_of`, `balance_moves` the amount-only moves; `balance_paise` is the
  real figure plus the moves dated after it. The importer starts every account with its old
  balance as the real figure and no moves.

Items left for cutover are in `CUTOVER.md`.
