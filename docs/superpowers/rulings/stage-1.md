# Stage 1 rulings (decisions made during the build)

Each line: what was decided — why — what it costs if wrong.

- R5: error body follows the old app {code,message,field}, not the brief's {error,code} — old app is the authority for ported behaviour — cost: none.
- R6: joy_*/couples tables keep verbatim column defs (incl. CURRENT_TIMESTAMP text) so ported jar SQL comparisons keep working; UTC-Z applies to all other tables — cost if wrong: jar timestamps converted in a later stage.
- R7: analyses, reminder_feeds, dismissed_recurring go to PENDING (copied verbatim; Stage 2 imports reminder_feeds with bills, analyses with the MCP in Stage 5) — they're user data not covered by the plan's lists — cost: none, re-imported later.
- R8: balance_as_of = latest snapshot time even when the old account changed later; that is the last bank-confirmed time, and Stage 2's freshness label explains later estimated moves — cost if wrong: a label reads older than the last change.
- R9: a kept table absent from the old DB keeps failing the import (stricter than the literal ruling; safer) — cost: none.
- R10: starter slips are seeded by a new migration `next/migrations/20270101000001_jar_seed.sql` (copied from the old seed migrations); the importer replaces joy_seed_activities wholesale from the old DB (old is authoritative) so import into a seeded target works — cost if wrong: seed rows differ from prod until re-import.
- R11: joy_checkins is kept (meet-in-the-middle needs it; the plan's archive listing was a mistake — the jar stays whole) — cost: none.
- R12: no plan task builds GET /api/export + lifecycle test; Task 8 adds them (all user tables incl. joy_checkins, deny list test) — cost: one more step in T8.
- R13: set_balance writes on equal as_of (later arrival wins within the same minute) — tighter than the old same-day rule — cost: none.
- R14: Me carries the jar's partner + settle-up cards and Sign out (moved from the old Settings page) — no other place to sign out or manage the partner — cost: Stage 4 reshapes Me.
- R15: export omits put-backs/draws/pairs that reference a slip still sealed for the caller (stricter than old; surprise rule) — cost: none.
- R16: folded the deferred 'sealed predicate omits did_it' minor into Task 8 fix round 1 (same file, privacy-adjacent, tiny) — cost: none.
- R17: balance freshness model = a real figure (bank Avl Bal, statement, typed) is the truth at its as_of; amount-only moves dated after it adjust it (replayed, never double-counted); a real figure older than the newest real figure is refused; a newer one supersedes and only moves after it apply; an estimate never advances the real as_of. Label = real figure's age + "N moves since". — why: fixes both T6 freshness minors and makes "updated 5 min ago" literally true — cost if wrong: accounts columns + ingest rework in Stage 2.
- R18: fix wave also takes cheap minors (test template dedupe, no plain ingest key in idempotency store, dummy hash at startup, config consolidated into Config/AppState, baseline joy_checkins note in a docs file not the checksummed migration); CI job for next/ added to .github/workflows/ci.yml on the rebuild branch only. — cost if wrong: a slightly larger fix diff.
- R19: residual minors parked to Stage 2 plan: ATM re-file reversal should reuse the recorded move's `at` (balance_moves.txn_id); column defaults 'now' bypass app clock; statement save_layout outside tx; imported estimate bases treated as real (CUTOVER line). — cost if wrong: a wallet drift of one ATM amount in a rare minute-wide window until Stage 2.
