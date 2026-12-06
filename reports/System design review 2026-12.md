# joy: system design review (2026-12-05)

## 1. Requirements and assumptions

- **Users:** one household (1–2 people). No growth planned. Load is a few requests a minute at peak.
- **Goals, in order:** cheapest to run, light on memory and CPU, fast to open on a phone.
- **Data:** the SQLite database is about 1 MB locally. Even after years it will fit in RAM many times over.
- **Constraint:** keep the current rules from CLAUDE.md (paise, the 404 rule for sealed slips, token scopes, and so on).

## 2. The system today

```
 phone (PWA, React SPA, offline outbox)          Claude (MCP client)
            │ HTTPS, cookie + X-Joy                    │ HTTPS, scoped Bearer token
            ▼                                          ▼
 ┌───────────────── Fly machine "joy" (sin, shared-cpu-1x, 256 MB, suspends when idle) ──────────┐
 │  joy (Rust, axum)  ──/mcp proxy──►  bun mcp/src/http.ts (loopback :3001, always running)     │
 │   │  ▲                                  │ calls back /api/* with the same token               │
 │   │  └──────────────────────────────────┘                                                    │
 │   ├─ static SPA from /app/dist (pre-built .br/.gz)                                           │
 │   ├─ SQLite WAL /data/joy-app.db (pool of 3, 2 MB cache each)                                │
 │   ├─ first request of the day: VACUUM INTO backup (keeps 7) + housekeeping                   │
 │   └─ outbound: Open-Meteo weather, Web Push                                                  │
 └──────────────────────────────────────────────────────────────────────────────────────────────┘
            ▲ 07:30 / 19:00 IST                          ▲ daily, from your Mac
   GitHub Actions "Notify" (curl)              scripts/pull-backup.sh (off-volume copy)
```

Size: about 59k lines of Rust (planner 20k, handlers 15.5k, Dates 14k), 67k lines of TS in `web/`, 1.9k in `mcp/`, 69 migrations.

### What is already right (keep it)

- One process, one SQLite file, WAL, small pool, small page cache, `PRAGMA optimize`. Right for this load.
- `auto_stop_machines = 'suspend'` with `min_machines_running = 0`: you pay for the machine only while it is used, and it wakes in a few hundred ms.
- No in-process scheduler. Daily jobs run on the first request of the day, and push runs from a free GitHub cron. That lets the machine sleep.
- Static files are compressed once at build time (`precompressed_br`); runtime compression only touches API JSON.
- The web app splits pages into 43 lazy chunks. The first JS chunk is 78 KB compressed.
- Release cross-compiles on the Mac and pushes a copy-only image (no Fly builder).
- Running cost is about **$2/month** (ADR-0001), and Fly's floor is not much lower. The work left is less about dollars and more about removing traps and dead weight.

## 3. Findings, most important first

### F1. The GitHub deploy workflow would bring back the 50 GB builder (cost trap)

`.github/workflows/fly-deploy.yml` runs `flyctl deploy --remote-only --depot=false` after every green CI run on `master`. The `FLY_API_TOKEN` secret **is set**. It has not fired only because CI on master has been red (28 of the last 30 runs were skipped). Once CI goes green, every release will:

1. deploy twice (`bun run release` already deploys), and
2. build on Fly's remote builder, which brings back the ~$7.50/month 50 GB volume that ADR-0001 removed, and takes about 35 minutes.

**Fix:** delete `fly-deploy.yml` and run `gh secret delete FLY_API_TOKEN` (also revoke the token on Fly). `release.sh` is the only deploy path. Do this **before** F2.

### F2. CI on master is red because of one advisory

The only failing job is `audit`: RUSTSEC-2026-0387 in `crypto-bigint 0.5.5`, which comes in through `web-push-native → jwt-simple / p256`. No patched 0.5.x exists, and `web-push-native 0.5` cannot move to 0.7.

Practical risk is close to zero. The affected code signs the VAPID JWT with the server's own key during a scheduled push run, so an attacker cannot time it. **Fix:** add `.cargo/audit.toml` with `ignore = ["RUSTSEC-2026-0387"]` and a one-line reason, and look again when `web-push-native` updates. A red CI also hides real failures and turns off the release script's "skip checks when CI passed" shortcut, so every release runs the checks again.

### F3. The Bun MCP sidecar is the largest steady memory user

`mcp_proxy::start` starts `bun run mcp/src/http.ts` at boot and keeps it running. Measured idle: **~50 MB RSS**, about 20% of the 256 MB machine, kept for a connector you use now and then. It also adds the Bun binary (~90 MB) to the image and a second language toolchain, lockfile and test suite. It doesn't add dollars, because suspend keeps the whole RAM image either way. It does cut headroom: photo uploads decode images with the `image` crate, and that is the spike that could run out of memory.

Options:

| Option | Work | Gain |
|---|---|---|
| A. Start Bun on the first `/mcp` request and stop it after ~10 min idle | Small (in `mcp_proxy.rs` only) | ~50 MB back most of the time; first MCP call ~300 ms slower |
| B. Port the tools to Rust (`rmcp`) and call handlers in-process | Medium (1.9k lines, about 1,000 of them tools) | Removes Bun, the proxy, the loopback auth round trip and the `mcp/` toolchain |
| C. Leave it | None | None |

**Recommendation:** do A now. Do B only when the MCP tools next need real work, because it also removes a whole language from the stack.

### F4. Duplicated small helpers (low risk, quick cleanup)

An earlier cleanup moved date parsing into `planner::dates` but left one-line wrappers behind:

- `parse_date` wrappers around `parse_ymd_prefix` in 6 handlers (autopost, goals, year, bills, joy, ingest), and `parse_day` / `parse_date` wrappers around `parse_ymd` in diet (handler and planner), reconcile, and `planner/life.rs`. Call `planner::dates::*` directly. `joy/schedule.rs::parse_date` writes the parse out by hand again; check its behaviour, then point it at `parse_ymd`.
- `month_key` defined 6 times (review, projection, dates, habits, diet, reward_fund), `day_label` 5 times, `month_label` 4 times, `rupees` 4 times (2 only in tests). Keep one of each in `planner::dates` / `Ctx::money`, and keep any that differ only because they behave differently.
- `unprocessable(msg)` defined 5 times (history, followups, facts, diet, people). Move one into `handlers::common` beside `bad_request`.

Follow the golden-snapshot rule from memory: snapshot first, then remove.

### F5. One-time code that runs on every boot or never

- `backfill_alert_snapshots` runs at every start. It costs one `EXISTS` query now, but it is a migration that has already been done. Remove it, or move it behind a CLI command like the others.
- The CLI commands `backfill-visits` and `enrich-slips` are one-time jobs. Keep them only if you will run them again.
- The `"Running migrations"` log line comes after migrations have already run (`main.rs`). Small, but it misleads when you read logs.

### F6. Stale configuration that describes things that no longer exist

- `fly.toml`'s header and `deploy/redirect/` (Caddy, `joy-jar` app) describe a redirect app that ADR-0001 says is gone, and `fly apps list` agrees. If links to `joy-jar.fly.dev` no longer matter, delete `deploy/redirect/` and fix the comment. If they do matter, the app has to come back: with `auto_stop = 'stop'` it costs almost nothing.
- `docs/backups.md` mentions `BACKUP_KEY`/`AWS_*` secrets to unset. Check `fly secrets list` once and remove them.

### F7. Not worth doing (looked at and rejected)

- **Changing the database, adding a cache or a queue:** SQLite at 1 MB with WAL is already faster than any network hop.
- **`tokio` current-thread runtime:** on one vCPU it would save a thread or two (a few MB) and risks stalling on argon2 and image decoding. Skip it.
- **`stop` instead of `suspend`:** saves cents and makes every first open a cold start.
- **Leaving Fly** for a free tier or a home server: ~$2/month is not worth moving a SQLite volume, signed links and push.
- **Web "bits" (7k lines of decorative components, 3 using WebGL):** all are used. They cost phone battery and bundle size, not server money, so this is a taste call, not an infrastructure one.

## 4. Suggested order

1. F1: delete the auto-deploy workflow and the secret (5 minutes, prevents a recurring $7.50/month).
2. F2: add the audit ignore so master goes green (5 minutes).
3. F6: delete stale redirect config and old secrets (10 minutes).
4. F3 option A: lazy-start the MCP sidecar (about an hour, with a test).
5. F4 + F5: helper cleanup and removing boot-time leftovers (an hour or two; golden snapshots first).

## 5. What to revisit later

- If you add a third person or a second device type, nothing here changes. The design has years of headroom.
- If photos grow past a few hundred MB, the 1 GB volume and the off-volume pull become the constraint. Watch `du -sh /data` in the backup puller's output.
- If `web-push-native` releases a version on the RustCrypto 0.7 line, upgrade it and remove the audit ignore.
