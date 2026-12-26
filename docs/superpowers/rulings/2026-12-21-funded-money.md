# Funded money · 21 December 2026

**Principle.** Every rupee shown as available must exist and must not already be promised elsewhere.

An outside review of the 21 Dec setup found the arithmetic right but the picture wrong: Kotak savings held ₹57,221.09 against ₹80,648.37 of promises, yet Goals showed savings backup as ₹23,844.44 saved, and said it would be reached in **Feb 2103** (this month's ₹106.57 share divided into what is left). This ruling separates what the plan has *allocated* from what is *funded*, and dates goals from the month walk.

## Terms

- **Allocated**: what the plan has earmarked. A goal's saved money, a bill's set-aside, card money in the reserve. Unchanged by this ruling.
- **Funded**: the part of an allocation backed by the account's cash, once everything ranked above it is paid.
- **Awaiting**: allocated less funded. It is not there; nothing may call it spendable.
- **Available**: for an account, its free money (never below zero). For a goal, funded money usable without a named withdrawal: all of it for an unprotected goal, none for a protected one (emergency or safety net).
- **Overdrawn**: a balance below zero. It funds nothing and is said beside what awaits: `awaiting + overdrawn` is the account's gap, the same figure the earmarks already show (`gap.paise`, Today's "savings are … short").

Protection and backing are separate. A protected goal can be underfunded, and protection never makes its money count as there.

## Who is paid first

Inside each account, never across accounts (`rules/money/funding.rs`):

1. **Card money**: card money in the reserve, card money still to move.
2. **Committed**: fixed payments due before payday, pay that came early, a tap the bank hasn't shown yet, bill set-asides, money taken back out of an envelope to move back (already spent from the spending account).
3. **The emergency fund**: a need that is not something to buy.
4. **Planned spending**: needs to buy, then envelopes, then the treat jar.
5. **Other safety money**: a protected need to buy (the opportunity fund; today, *savings backup*).
6. **Shares of what is left**: Dates, left to spend, locked money. These are already cut to what is there, so they never await.

Inside a tier the plan's own order holds: goals by the owner's priority, needs before wants. A gap falls on the bottom of the list first.

Nothing here writes a record. Contributions, draws, answers and balances stay as they are. Funding is worked out afresh on every plan from the earmarks.

### The 21 Dec snapshot, to the paisa

Kotak ₹57,221.09 · cards ₹18,498.88 · bills ₹14,458.33 · Birthday and its pending take back ₹6,243.27 · Emergency ₹17,603.45 · savings backup ₹23,844.44. Total allocated ₹80,648.37; awaiting ₹23,427.28, all of it savings backup's: **₹417.16 funded of ₹1,00,000**. Pinned in `funding_tests.rs::the_owners_kotak_snapshot_to_the_paisa`.

## When a goal is fully funded

`rules/money/funding_ahead.rs` walks the current money month and 60 more using the engine's own `budget()` and `ahead::periods`. Income, fixed payments, the SIP, card EMIs ending, yearly bills' monthly shares, goal priorities (a goal that fills hands its share on), scheduled skips and repeating goals all behave as in the plan. After each period's move, every account is funded again in the order above. A goal is fully funded once its saved money reaches its target **and** the gap no longer falls on it.

- A gap in the reserve closes only with money that arrives unearmarked: the plain savings the goals don't take (including a skipped need's share) and "Just spending" moved back. A goal's share raises its allocation and the balance alike, so it never closes a gap.
- A spending shortfall carries forward. From the next money month onward, only disposable income routed to that account can close it. The projection assumes that remaining personal money goes toward the shortfall after essentials, fixed commitments, EMIs, planned goals, the treat jar and the reserve move. Multiple spending accounts share that limit. No available pay means no projected refill.
- A monthly envelope amount is a plan. The forecast protects amounts already moved and divides the remaining affordable allowance in priority order after Dates, fixed spending and instalments. Multiple paydays in one money month fund one monthly budget. The configured amounts stay unchanged.
- The walk assumes scheduled pay arrives and the affordable moves are made. It holds the reserve's other promises (card money, set-asides, the treat jar) at today's figures. A yearly bill's share moves in and is paid out, so it leaves the gap where it was; its cost is already inside the budget the goals share.
- **Behind this month is not late.** `status: behind` is this month's share against its pace. The forecast's outlook (`on_time`, `late`, `open`, `done`, `unknown`) is against its date. A goal behind this month but on course says so in one line and carries no fixes. A goal projected late gets "Move the date to {projected month}" (and `reached_by` is that month), then "Put in … more a month" and "Move it higher in the list"; one with no projected month gets the last two. `funding_ahead::say_fixes` is the only place these are written: `goal_plan` no longer works out `reached_by` or a behind goal's fixes from one month's share.
- **No reliable date** (nothing goes in, the want has no date, or it isn't reached within 5 years) says so plainly. It never prints a far-off year.

On the 21 Dec data: Emergency fund fully funded by Sep 2027 (its date); savings backup by **Jan 2028**, in time for Mar 2028. Card EMIs ending from Feb 2027 raise what is saved. Once Emergency is full its share goes to the backup, and once the backup is full on paper the leftover savings close the gap.

## Closing a gap

For each account outside the spending pool that holds less than it promises (`plan.funding.recovery`, `GET /api/goals` `recovery`), three ways, with each goal's projected month under each:

1. **Wait**: the month the savings the goals don't take close it (`from_savings_by`), if the monthly move is made. 21 Dec: Jan 2028.
2. **Move the gap in** (`transfer_paise`) from another account, only if the money really exists. 21 Dec: savings backup fully funded by Dec 2027.
3. **Lower the allocation**: lower the goals the gap falls on to what is really there (`reduce`), with a minus amount in Put money in (a new contribution row, so history stays). This month's share is not re-paced (F-C1), so this month's savings stay plain savings. 21 Dec: Jan 2028, the same as waiting, since the same money has to be saved either way.

Joy never moves money or lowers a goal by itself. The daily check already shows the spending shortfall in `in_hand.short`. Recovery leaves it there to avoid counting it twice.

## Where the figures are used

- **Goals** (`/money/goals`, connector `money_goals`): each goal reads "₹417.16 funded of ₹1,00,000", then "₹23,844.44 allocated · ₹23,427.28 awaiting funding", then its forecast. The bar fills to funded money. The Funded tile replaces "Counted as saved". The account's card shows what is in it, what is promised, what awaits and the three ways it closes.
- **Today**: the month line adds "the savings your goals don't take cover it by {month}". Kept money › Savings says the gap as "awaiting funding" and lists the reserve's earmarks in the order they are paid, with "₹417.16 of ₹23,844.44" where part awaits.
- **Budget › Goals** reads funded money and the forecast.
- **Financial review / emergency cover** counts the emergency fund's *funded* money. This replaces the household-planning ruling's "after any account deficit", which took the whole deficit off the emergency fund first, the opposite of the order above. On 21 Dec, emergency cover goes from ₹0 to ₹17,603.45.
- A goal is ready to buy only when its funded money covers the target. A fully allocated goal with a shortfall awaits funding.
- **Afford** counts only an envelope's funded money. A pending transfer counts only while the reserve still covers it in full. A transfer that already happened can still be confirmed after the bank balance falls.
- **Pause** can return only the funded part of this period's move. **Bought** from spending or a card can request a transfer or hold only up to the funded amount. The rest of the allocation used by the purchase is released without moving cash. An actual reserve withdrawal is reconciled against its recorded debit because the balance already reflects it.
- **Take back to spending** refuses more than the envelope's funded money (`WantRefusal::NotBacked`, 422 `amount_paise`): moving unfunded money would spend cash owed to cards and bills. Leaving it in savings is allowed; it only lowers the allocation, which closes the gap.
- **Safe to Spend** is unchanged by a goal's gap. (Since 22 Dec, card money and bills the reserve can't cover do lower it: `2026-12-22-left-to-spend.md`, which also replaces the wording on the screens below.) It is the spending account's own free money. A reserve gap is recovered from savings the goals don't take, which are outside the personal allowance, so taking it off Safe to Spend would deduct the shortfall twice.
- **Spare money** is unchanged. It was already zero while the reserve is short.
- **Connector**: `money_summary` carries `funding`. `money_goals` carries each goal's `funding`, `accounts` and `recovery`. Both descriptions say awaiting money isn't there.

## Conflicts settled

- **Card money now ranks above fixed payments.** The gap sentence's order (`earmarks_gap::what_is_short`) used to name card money before fixed payments; it now follows the funding order. Wording only.
- **Money taken back to move back** is committed (tier 2), not with its envelope. The review grouped it with Birthday. It was already spent from the spending account, so it is owed. Both rank above the opportunity fund, so the snapshot's ₹417.16 is unchanged.
- **Emergency cover** (above) now follows the funding order.
- **A goal the review called the opportunity fund** is any protected need to buy. "Savings backup" is the only one today.

## Cost

The forecast walks 60 periods, plus one more walk when a gap exists: about 6 ms per plan in a debug build. Callers that read only a budget (an ended week's share, Afford's and the wants checks' re-plans, the calendar targets, the move split) use `plan_unforecast`.
