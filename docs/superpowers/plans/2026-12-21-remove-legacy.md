# Remove the old app, trim the build (plan, 21 Dec 2026)

The owner ended the rollback window early (21 Dec: "the next app is perfect… remove the legacy
code"). Production keeps its rollback: the old image (`logs/cutover/rollback.txt`) and the old
source at `e8a9ebe` stay; everything removed here stays in git at `2a00d4a7` (the last commit with
the old app, the compare checker and the cutover importer).

## Tasks

1. **Old app out.** Delete `/src`, `/web`, `/mcp`, `/tests`, `/migrations`, `/.sqlx`, `/e2e`,
   root `Cargo.toml`/`Cargo.lock`, `Dockerfile*`, `docker-entrypoint.sh`, `fly.old-app.toml`,
   `.dockerignore`, `playwright.config.ts`, old scripts (`release.sh`, `build-prebuilt.sh`,
   `check_release.sh`, `dev-prod.sh`, `dev.ts`, `pull-backup.sh`, `seed-demo.ts`), and
   `next/compare` (it builds the old app as a library). Root `package.json` keeps only next's
   scripts. `pull-prod.sh` loses `--old`; `tidy-target.sh` loses the old folders; CI runs next's
   checks. Keep `rust-toolchain.toml` and `.cargo/config.toml` (they apply to next).
   Done: `bash next/scripts/check.sh` green.
2. **Cutover scaffolding out.** `next/src/import` (the one-time import of the old database, not
   `POST /api/import`), the entrypoint's import branch, `JOY_CUTOVER_IMPORT`, `cutover-*.sh`,
   `next:cutover-verify`, the old-database fixtures. Boot with no database still refuses.
   Done: check.sh green, `next:image-smoke` boots.
3. **Build size and speed.** Unused crates and packages out; release profile and image checked;
   web bundle measured before and after. Done: numbers recorded below, check.sh green.
4. **next/ to the root.** `git mv` every file of next/ up one level; fix every path in scripts,
   package.json, Dockerfiles, CI, docs. Done: `check.sh --e2e` green from the root,
   `RELEASE_DRY_RUN=1 bun run release` green.
5. **Docs.** CLAUDE.md, CUTOVER.md (rollback now takes `fly.old-app.toml` from `e8a9ebe`), the
   simplify plan's S2 marked done.

## Rulings
- Compare checker goes with the old app (it cannot build without it). Cost if wrong: no
  old-vs-new day-by-day check on later money changes; restorable from `2a00d4a7`.
- Cutover importer goes too. A rollback still works (old image + `joy-app.db`, untouched); cutting
  over a second time would restore the importer from `2a00d4a7`. Cost if wrong: a second cutover
  needs a cherry-pick first.

## Numbers
(filled in by task 3)
