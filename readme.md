# joy

A private app for one household: money (budget, cards, goals, bank-text parsing) and the date jar
(ideas for dates to draw, keep and remember). Not a product; there is no public sign-up.

## What is in it

- `src/`: one Rust server (axum, SQLite through sqlx) that serves the JSON API and the built web app.
- `web/`: the React 19 single-page app, bundled and tested with Bun.
- `mcp/`: the MCP connector (TypeScript, Bun). The server starts it on the first `/mcp` request.
- `migrations/`, `.sqlx/`: the database schema and the offline query data (commit both with SQL changes).
- `e2e/`: Playwright browser tests. `scripts/`: checks, release, local dev, backups.

## Checks

```
bun install --cwd web && bun install --cwd mcp   # once
bun run check              # Rust tests, clippy, web typecheck/lint/tests, connector, scripts
bun run check -- --e2e     # the same plus the browser tests (the release gate)
```

Logs for each check are in `target/check-logs/`.

## Run it on a copy of production

```
bun run pull-prod          # copies the live database and photos into local-data/ (needs flyctl)
bun run dev -- --pulled    # builds the web app and serves the copy at http://localhost:3300
```

Every password in the copy is `local-pass-123`. `local-data/` is git-ignored.

## Release

Commit to `develop`, then `bun run release`. It runs the checks, pushes, builds on this Mac and
deploys to Fly (`bun run deploy:status` shows where it is). Details are in CLAUDE.md.

## More

- `CLAUDE.md`: layout, rules that must keep holding (money is integer paise), SQL and release notes.
- `docs/design.md`: the look and the design tokens.
- `docs/backups.md`: backups and restore.
