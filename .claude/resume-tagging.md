# Resume: Personal spend accuracy + UPI remark tagging (started 2026-12-06)

Context: Personal "left" showed ₹487. Real figure ≈ ₹5,057 once fixed.
Tick each step when done. If a session ends, start a new one with: "continue .claude/resume-tagging.md".

## 1. Data fixes via joy MCP (live app, user approved 2026-12-06)
- [x] Purvashree credit ₹2,220 on 2026-12-01, txn `ERE9DOderyQ_-2CIewkXC` → category `refund` (paid back food: Shreemahalaxmi ₹1,500 + A Grade Samosa ₹720 on 30 Nov)
- [x] Tejas Rajendra debit ₹3,350 on 2026-12-01, txn `gVr0dC5EHrfjRU_QngapQ` → category `transfer` (paid from last month's savings)

## 2. [DONE, uncommitted] Matching bug: `src/planner/spend.rs` `matched_payments`
Bug: a fixed payment is "paid" by ANY debit of the exact amount within 3 days, whatever its category.
Rajesh Footwere ₹1,000 (shopping, 1 Dec) was eaten as the ₹1,000 donation commitment → spend understated.
Also: `bank_spend_and_paid` (src/handlers/dashboard.rs:144) filters out category `bills` etc. in SQL
before matching, so Arati Kadam ₹4,000 (bills) never marks "house expenses" paid → shows "late".
Fix:
- Query all spending-account debits; matcher considers them all for "paid".
- A row whose category is an everyday spend (food, shopping, groceries, ...) must not match a
  commitment; only categories outside the allowance or uncategorized/other may match.
- Only rows that are against_allowance and not matched count as spend.
- Add tests in spend.rs (footwear vs donation; bills row marks house paid).

## 3. [DONE, uncommitted; no migration: remark read from raw_text] UPI remarks (user now writes a note in each UPI payment)
HDFC statement narration shape:
`UPI-<PAYEE>-<VPA>-<IFSC>-<12-digit ref>-<REMARK>`
e.g. `UPI-WASHING CENTRE-...@YBL-YESB0YBLUPI-670226754612-CAR CLEANING`
     `UPI-BLUE TOKAI COFFEE RO-...@PTY-YESB0MCHUPI-670309979956-BLUE TOKAI DIYA`
     `UPI-MUKESHKUMAR SAW-...@OKICICI-IBKL0000190-670323015251-CAB RIDE TO METRO`
     `UPI-SUNIL KUMAR RAMVRIKS-...@OKHDFCBANK-KKBK0001495-670301018100-BIKE TO STATION`
Plan:
- Pure fn: extract remark (text after the 12-digit ref) from narration; skip default remarks
  ("UPI", "PAYMENT FROM PHONE", "SENT USING PAYTM", "NA", empty).
- Keyword rules on the remark → category (CAB/AUTO/BIKE/METRO/TRAIN/BUS → transport; FOOD/LUNCH/
  DINNER/CHAI/COFFEE → food; GROCER → groceries; CLEANING/LAUNDRY → household; MEDIC → health;
  a partner name like DIYA or DATE → dates). Remark beats payee rules; never overrides a locked category.
- Store remark on the transaction (new migration: `transactions.note TEXT`, named after the newest
  migration file, not today's date) and include it in export.
## 4. [DONE, uncommitted] MCP
- `money_transactions` and `money_uncategorized_payees` return `note`, so Claude can tag by it.
- Tool descriptions mention the note.

## 5. [DONE 2026-12-06: cargo test, clippy, typecheck, web lint, mcp test all clean] Left: commit to develop (files: src/planner/spend.rs src/handlers/dashboard.rs src/narration.rs src/handlers/ingest/mod.rs src/handlers/ingest/statement.rs mcp/src/tools.ts .sqlx/), then release.

## DONE 2026-12-07: committed 5dedc87, released as 6265443, live Personal left = ₹5,057.
