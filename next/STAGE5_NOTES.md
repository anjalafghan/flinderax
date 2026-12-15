# Stage 5 notes

## Before

Taken at `26149cc` (develop) with `bash next/scripts/stage5-metrics.sh <tree> --url URL --token-cookie FILE`,
on a copy of the local production copy (`local-data/`, 15 Dec). Both servers were debug builds on a
busy laptop, so the milliseconds only compare with each other (and with the after run done the same way);
the endpoint list is the exact set the home page requests.

Old app (repo root, :3398 copy of `joy.db`; the old binary built 14 Dec):

```
rust_lines=75408
ts_lines=76931
routes=292
bundle_bytes=1961367
today_endpoints=/api/card/get_all_cards,/api/checkin,/api/coming-up,/api/couple,/api/couple-goals,/api/dashboard/habits,/api/dashboard/history,/api/dashboard/insights,/api/dashboard/summary,/api/dates/kept,/api/diet,/api/joy/summary,/api/moves/transfers,/api/people,/api/plan/lifeline,/api/plan/surplus,/api/public/dates/history/71/photos/17,/api/rewards/discipline
today_ms_p50=4
today_ms_p95=60
```

next/ (this commit, :3399 copy of `next.db`, an import of the same copy):

```
rust_lines=71661
ts_lines=39166
routes=179
bundle_bytes=1090424
today_endpoints=/api/dashboard/summary
today_ms_p50=32
today_ms_p95=36
```

## Task 4: instants and days

- The Date Jar no longer reads SQLite's local-time modifier or the process `TZ`: days come from `AppState::today` / `utc_offset_minutes` (`Ctx` now carries `now` and `offset_minutes`). `'utc'` modifiers (planned time, kept day at noon) became an explicit `- offset*60`.
- Signature changes (callers outside the Jar must follow): `jar::pending::pending(db, user, today, offset_minutes)`, `jar::db::{spent_in_month(.., offset), spent_this_month, month_offset(today, back) (sync), local_payload(.., today, offset)}`, `txn_candidates` / `auto_link_date` take `offset_minutes`.
- No Jar `DATETIME` text column leaves the server today (settlements and invites are not served), so no output struct needed `parse_old_sqlite_ts`; `every_instant_sent_is_utc` guards that and passed from the start.
- Startup TZ check removed; `TZ=Asia/Kolkata` stays in `fly.toml`.
- Checker: UNEXPLAINED 0, no new differences, no allow lines added.
