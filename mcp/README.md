# joy-mcp: connector

An MCP server that lets Claude read joy (money and Dates) over the existing API. It writes only to the paths
`writable` in `src/client.ts` allows: a report on the Review page, a new transaction, joy's own text parser, clearing
an item from the unrecognised-alert inbox, tagging a payee's untagged rows, and filling in the blanks of a hand-marked
day's slip. It never deletes a transaction and only
ever fills a blank category (rows already tagged or locked by hand are skipped), and every write carries an
`Idempotency-Key`, so a retry or a second run is done once. The server's own privacy rules still apply: surprises
sealed for you answer 404, and neither partner's quiet marks nor answers are returned.

## Tools

Plain reads are rows in `src/tools.ts`; anything with logic (masking, a write, a computed answer) is registered with
`tool()` from `src/register.ts`. Every tool and prompt names the scopes it needs, and a remote token only sees the ones
its scopes cover; the server checks the same scopes per path (`required_scopes` in `src/app.rs`).

- Both scopes: `get_brief`, `pace_status`, `query_schema` and `query` (read-only SQL over the full export, loaded into an in-memory SQLite database; one SELECT, long digit runs masked).
- `money_*`: summary, insights, analytics, forecast, bills, year outflows, goals, accounts,
  transactions, uncategorized payees, month review, check-in, `money_reconcile` (which bank balances moved by money joy
  never recorded), `money_unrecognized`, `money_can_i_spend` (POSTs `/api/plan/afford`, which needs only money:read), `money_surplus`; `rewards_fund`, `rewards_list`.
- `dates_*`: coming up, jar, slips, packs, kept, regulars, year, month, summary, settle, near, custom; `preview_draw`,
  `pending_did_it_happen`.
- Writes: `save_analysis` (analysis:write), `money_add_transaction`, `money_parse_text`, `money_categorize_payee`, `money_set_category`
  (money:write), `money_dismiss_unrecognized` (inbox:write), `dates_dress_custom` (dates:write).
- Prompts: `analyse_money`, `sort_inbox`, `plan_outing`, `dress_custom_dates`.

Money is integer paise.

## Sorting the bank texts joy could not read

Texts the regexes miss wait 30 days in the inbox. Claude becomes the fallback parser, with no API key or LLM in the server:

- `money_unrecognized` lists them, with numbers of 8+ digits masked to the last 4.
- `money_add_transaction` takes rupees as text ("1,250.50"), converts them to paise exactly, and saves the transaction.
  With an `alert_id` it is keyed on that alert, so it can't post twice, and it clears the alert once the transaction is
  saved (when the token also has inbox:write; otherwise the alert stays until it expires).
- `money_parse_text` sends a cleaned-up text through joy's own parser, which also matches the card or account.
- `money_dismiss_unrecognized` clears an OTP, a promo and the like.
- The `sort_inbox` prompt runs the whole pass and shows you a table to approve before it adds anything. Run it weekly.

## Tagging untagged spending

- `money_uncategorized_payees` lists payees with untagged debits, biggest first, with joy's suggestion where it has one.
- `money_categorize_payee` gives one payee's untagged rows a category (`remember: true` also saves a rule for future
  imports). It calls `POST /api/ingest/payees/categorize`, which fills blanks only.
- `money_set_category` re-tags one transaction, even a tagged one, through `POST /api/ingest/transactions/update`
  (the app's own correction: it locks the row and remembers the payee). `money_transactions` takes a `month`.

## Planning a day out

`dates_near` takes a station or area ("CSMT", "Bandra"...) plus an optional budget and max hours, and returns a short
list of slips grouped as near, short hop and anywhere. The `plan_outing` prompt wraps it: say "I'll be at CSMT tomorrow"
and Claude builds itineraries, checking `dates_coming_up` and `dates_kept` for clashes. Add areas in `src/near.ts`.

## Use with Claude Code / Claude Desktop

```json
{
  "mcpServers": {
    "joy": {
      "command": "bun",
      "args": ["run", "/path/to/flinderax/mcp/src/index.ts"],
      "env": { "JOY_USERNAME": "...", "JOY_PASSWORD": "..." }
    }
  }
}
```

Or `claude mcp add joy -e JOY_USERNAME=... -e JOY_PASSWORD=... -- bun run /path/to/flinderax/mcp/src/index.ts`.

Environment: `JOY_URL` (default https://joy.fly.dev), and either `JOY_TOKEN` (a bearer token) or
`JOY_USERNAME` + `JOY_PASSWORD` (signs in, and again if the session expires).

## Remote (Claude on the phone, claude.ai, scheduled agents)

The same tools are served at `https://joy.fly.dev/mcp` over Streamable HTTP. Joy starts
`src/http.ts` under Bun on loopback (`src/mcp_proxy.rs`) and forwards `/mcp` to it, so there is no
second app to deploy. Add a custom connector with that URL and a scoped API token from Settings
(Bearer `joy_…`); a read-only token only ever sees the read tools. Login tokens and passwords are
refused. Locally, set `JOY_MCP_ENTRY=$PWD/mcp/src/http.ts` when running the server to turn it on.

## Develop

`bun install && bun test` in this folder. Add a plain read by adding a row to `src/tools.ts`, anything else with
`tool()`; when it calls a new path, add that path to `every_mcp_read_path_passes_the_scope_check` in `tests/api_tokens.rs`.
