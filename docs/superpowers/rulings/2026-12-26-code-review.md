# Code review | 26 December 2026

Three reviewers read the server, the web app and the design; each finding was checked in the code before it was fixed. Money decisions are in `2026-12-26-card-credits-and-treat-moves.md`.

## Decided

- **One save hook.** Four copies became `useKeyedWrite`. The same thing sent again after an error or a lost answer carries the same key, so the server does it once. A secret's save (a new token) keeps a fresh key each time, because the server never repeats a secret.
- **Money is not queued offline.** The three-taps plan wanted every save from the + to wait in the outbox. Only slips do. A money save can be refused as "entered twice", and a refusal hours later, with the form gone, is easy to miss. Without signal the form stays as typed and says so.
- **Budget is one page.** Goals, wants, bills, fixed payments, pay and settings are its sections, and the old addresses lead to them.
- **Captions are 13px on phones** (12px from 768px). A choice for reading, not a rule from the 7 Dec mockups.
- **"Tidy up" stays** on a card's history: it guards the button that clears every figure.
- **Paid treats** open only when the reserve covers every goal in full. While it is short, earned money shows as earned but stays locked. Free treats do not wait for it.

## Not done

- Loading the plan still re-reads an account's balance history for every stored answer (`db/money/dated.rs`). Small today; worth a look past about 50 answers.
- Hand-written types in `web/src/joy/api.ts` have no generated twin yet.
