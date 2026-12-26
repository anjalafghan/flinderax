# Today's money card: seven boxes (design, 19 Dec 2026)

Approved by the owner in chat, 19 Dec 2026.

## Intent
Today's card shows only Myself and Dates. The owner wants the month split into the places the money goes, on Today itself: **Myself, Dates, Goals, Savings, Office travel, Donation, Travel**.

## Goals / non-goals / anti-goals
- Goal: seven tappable boxes on Today, in that order, each saying one thing at a glance.
- Non-goal: no money rule changes. Myself and Dates keep exactly today's figures; the new boxes only read figures the plan already holds or sums existing categories.
- Anti-goal: a box that disagrees with Money > Spending or the plan (every figure comes from the same rows as `spent_by_category` / `plan.fixed` / `budget` / reserve balance).

## The boxes
| Box | Shows | Source |
|---|---|---|
| Myself | unchanged pot (left of allowance, bar, per day, held back) | `pots.myself` |
| Dates | unchanged pot, plus a line "of which date travel ₹X" (my call: a line, not an eighth box) | `pots.dates`, `spent_by_category` for `date_travel` |
| Goals | this month's set-aside across goals: "₹X of ₹Y set aside" (owner: goals month) | `budget` (`needs_goals_paise` + `wants_goals_paise`, skips and holds respected) |
| Savings | the reserve balance (owner's pick), with the gap/short line if any | `accounts` role Reserve `balance_paise`, `pots.savings` |
| Office travel | fixed payment: "₹paid of ₹amount", still unpaid until payday | `plan.fixed` entry whose commitment category is `office_travel` |
| Donation | fixed payment: "₹paid of ₹amount" | `plan.fixed` entry whose commitment category is `donation` |
| Travel | this month's spend on `travel` (any trip, e.g. meeting friends); a total, no allowance, no bar | `spent_by_category`, category `travel` |

Office travel is fixed and marked as such; Travel is everything else; Date travel (`date_travel`) is travel paid from the Dates budget.

## Layout
Myself and Dates stay the two large boxes. The other five are smaller boxes below (two to a row at phone width, every control at least 44px, nothing wrapping mid-word at 375px). Each box opens a sheet with its working, like Myself and Dates do today. Missing data hides a box (no Dates budget: no Dates box; no Donation commitment: no Donation box).

## Constraints
- Money is integer paise; the server sends finished figures, the web formats and does no rules (design: `docs/design.md`, tokens, no hex).
- The server type is generated (`ts_rs`): extend `Pots`/`Plan`, run `UPDATE_GOLDEN=1 cargo test ts_bindings`; golden snapshots change only by the new fields.
- A new feature needs a line in `next/e2e/reach.spec.ts`.

## Approaches considered
1. **Server computes the new boxes into `Pots`, web only draws (chosen).** Matches the layering rule (rules on the server, web draws) and the simplify plan's W3. Cost: golden snapshot gains fields.
2. Web derives the boxes from `plan.fixed`, `budget` and a spending call. Rejected: puts money rules in the web, against the simplify plan.
3. Carve Donation/Travel out of Myself as their own allowances. Rejected by the owner (display only).

## Left to the builder
Exact wording of each box line, sheet contents, and how `plan.fixed` entries are matched to their category (add a category field to `FixedOut` rather than matching labels).
