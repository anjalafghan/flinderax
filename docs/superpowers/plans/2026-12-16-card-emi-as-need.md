> SUPERSEDED 16 Dec: owner chose the joined-up payments model only (one list, want/need, end month, pause until, paid by card). Not built.

# Card EMIs count as a need (small plan)

Owner (16 Dec): "yes exactly as a need … very simple plan, clean logic, don't overthink it". Ruling CE-R1: an EMI is a need like house expenses — it comes off the savings side (Myself unchanged), because the owner said "exactly as a need" and did not pick Myself — cost if wrong: one-line move to the allowance side.

Worktree: /Users/anjalafghan/Documents/rust/flinderax-emi (branch w-emi, from develop a544d17).

1. rules/money/budget.rs (tests first): needs += every card EMI's instalment for the period's month (`cards::emi_effective(..).0` over `input.emis`), as its own line "<label> EMI · <card> · N left". It is a reserve need held in the card's pay-from account (reserve_needs), so Kotak has it when the bill is paid. Ends by itself after the last instalment. Never double-counted with card money: instalments never arrive as bank texts (test: a card with a cycle + an EMI holds it once). Today Main Card AC ₹3,815, 2 left (Dec, Jan).
2. Money page: the EMI line shows with the fixed payments (same component, no new UI).
3. MCP (next/mcp): tools money_card_emi_add / money_card_emi_update / money_card_emi_end (→ /api/card/emi/create|update|delete), money_card_set_cycle (→ /api/card/update: statement_day, due_day), money_add_fixed_payment (→ the existing commitment create route). Scope "money:write"; audited like other writes; tests in server.test.ts; route_contract stays green.
4. Checks: check.sh, `NEXT_E2E_PORT=<port> bun run next:e2e`, checker — the only expected difference is needs + the EMI instalment while it runs (record it as an accepted, tagged difference with a ruling). Then Sonnet review → merge into develop → release (pull-prod, migration trial if any, snapshot, push, next:deploy).
