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
