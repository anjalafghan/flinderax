# Stage 5 notes

## Task 4: instants and days

- The Date Jar no longer reads SQLite's local-time modifier or the process `TZ`: days come from `AppState::today` / `utc_offset_minutes` (`Ctx` now carries `now` and `offset_minutes`). `'utc'` modifiers (planned time, kept day at noon) became an explicit `- offset*60`.
- Signature changes (callers outside the Jar must follow): `jar::pending::pending(db, user, today, offset_minutes)`, `jar::db::{spent_in_month(.., offset), spent_this_month, month_offset(today, back) (sync), local_payload(.., today, offset)}`, `txn_candidates` / `auto_link_date` take `offset_minutes`.
- No Jar `DATETIME` text column leaves the server today (settlements and invites are not served), so no output struct needed `parse_old_sqlite_ts`; `every_instant_sent_is_utc` guards that and passed from the start.
- Startup TZ check removed; `TZ=Asia/Kolkata` stays in `fly.toml`.
- Checker: UNEXPLAINED 0, no new differences, no allow lines added.
