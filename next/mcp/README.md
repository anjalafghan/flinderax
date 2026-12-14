# joy connector (next)

The Claude connector for joy: money reads, the Date Jar, and a few keyed writes, all through joy's own API with **your scoped API token**. The server checks the token's scopes on every call and records every write in the audit log. A tool you have no scope for is simply not offered.

## Get a token

On joy's **Me** page, make an API token and give it the scopes you want:

| Scope | What it opens |
|---|---|
| `money:read` | money reads (summary, accounts, cards, transactions, bills, goals, wants, questions, transfers, spare money, "Can I afford it?", the unread bank texts) |
| `dates:read` | the Date Jar reads, and "Was this one date?" (`dates_groups`) |
| `money:read` + `dates:read` | also `query` / `query_schema` (SQL over your export) |
| `money:write` | set a category, a transfer's purpose, a balance; run the bank-text parser |
| `dates:write` | fill in a hand-marked slip; make a date from payments; link payments to a date |
| `inbox:write` | clear a bank text from the unread inbox |

The token is shown once. Keep it in your Claude settings, not in a file in this repository.

## Connect: local (stdio)

From a checkout of this repository (run `bun install --cwd next/mcp` once). Remove any earlier `joy` connector first, so its stored settings (the old one kept your password) go with it:

```sh
claude mcp remove joy
claude mcp add joy -e JOY_TOKEN=<your joy_ token> -- bun run <absolute path to the repo>/next/mcp/src/index.ts
```

Add `-e JOY_URL=<joy's address>` to point it somewhere other than `https://joy.fly.dev` (for example `http://localhost:3300` for a local server).

## Connect: remote (`/mcp`)

joy serves the same connector at `<joy's address>/mcp` (started on the first call, stopped after 10 quiet minutes). Add it as a remote MCP server (HTTP transport) with the header:

```
Authorization: Bearer <your joy_ token>
```

For example (again removing any earlier `joy` connector first):

```sh
claude mcp remove joy
claude mcp add --transport http joy <joy's address>/mcp --header "Authorization: Bearer <your joy_ token>"
```

## Moving from the old connector

The old connector (`/mcp` at the repository root) signed in with `JOY_USERNAME` and `JOY_PASSWORD`. This one does not read them: it uses only `JOY_TOKEN`. When you switch, run `claude mcp remove joy` before adding this one (above), so `JOY_USERNAME` and `JOY_PASSWORD` are removed with the old settings and your password is no longer stored there.

## Develop

```sh
bun run --cwd next/mcp typecheck
bun run --cwd next/mcp test
```

`next/scripts/check.sh` runs both. `next/tests/api/route_contract.rs` checks that every `/api/...` path in `src/` reaches a server route, and `client.ts::WRITE_PATHS` lists the only paths a tool may write.
