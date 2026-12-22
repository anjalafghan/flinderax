# Left to spend is yours to spend · 22 December 2026

**Principle.** Spending every rupee Joy shows as Safe to spend must break nothing: not the emergency fund, the month's savings, a card bill, a bill, Dates or a goal.

The funded-money work (`2026-12-21-funded-money.md`) fixed what *goals* claim. A review on 22 Dec tested the other half, the spending figure, and found three places where money that was already needed was shown as free. None changed the owner's figures that day except the third.

## What was wrong

1. **Personal money came before the month's savings.** With cash short, the savings move was cut and personal money kept whole. Test household: ₹8,709.67 "left to spend" while ₹33,709.67 of the month's savings had no money.
2. **A reserve that could not pay its card bills was ignored.** The savings account pays the cards. When it held too little, Safe to spend did not know. Test household: "₹10,000 left, on track" with ₹8,000 of the card bill unpaid.
3. **"Can I afford…?" offered money on its way back twice.** On the owner's own data: ₹127.14 was coming back from Birthday, Dates was short by the same ₹127.14, and the answer for ₹4,000 counted it as free.

## The order of cash in the spending account

1. What is owed: fixed payments, card money still to move, and **the card money and bills the reserve can't pay** (`Bills {account} can't cover`, `HeldKind::ReserveBills`).
2. This month's savings move.
3. Dates.
4. Personal: Safe to spend. What is left after 1 to 3, never more than what is left of the allowance.

- What the reserve owes is worked out per account (`earmarks_reserve::owed_short`), because a card can be paid from an account the savings move does not go to. The savings move counts towards a shortage only in the account that receives it, so nothing is held twice.
- **Making the month's move never changes what is left** (`prop_the_months_move_leaves_what_is_left`).
- A **goal** gap in the reserve still does not lower Safe to spend: goals wait, bills can't. This is the one part of the funded-money ruling's "Safe to Spend is unchanged" that stands; card money and bills the reserve can't cover now do lower it.
- **Kept from S7-T1:** when a budgeted need (office travel) goes past its budget, the overrun comes out of the savings move, never out of personal money (`SpendSeen::budget_over`).
- When bills in the reserve are uncovered, an urgent action says how much to move and where.

## Money on its way back

A take back still to move counts in "Can I afford…?" only for what it adds to personal money once it has landed, found by planning again with it moved (`afford::arriving`). An overrun, Dates, savings or a bill it is already needed for takes its part first.

The same goes for the steps an answer offers. If the spending account is already short, what is taken back fills that first, so the steps bring the price **and** what is short ("Already short" in the working, and a sentence says so). When the envelopes can't cover both, the answer is a later month. Once the steps are made, asking again says it fits.

## Where your money is

`plan.standing` (`rules/money/standing.rs`) splits everything in the accounts once: yours to spend, cards and bills, Dates, savings and goals, on its way between accounts, kept for after payday, locked deposits. The parts add up to the balances, the first is Safe to spend itself, and what is promised beyond the balances is said in one sentence with when it closes. It says cards and bills are covered only when every one of them is. Investments outside these accounts are not in it.

On 22 Dec: ₹1,58,210.62 = ₹0 yours + ₹33,605.14 cards and bills + ₹5,779.60 Dates + ₹24,136.74 savings and goals + ₹127.14 on its way + ₹94,562 locked. Beyond it, ₹23,427.28 promised to savings backup, on course for January 2028.

## The screens

- **Today** answers in order: what can I spend, where is my money, can I afford something, what needs an answer. A shortage is said once, in the "Where your money is" card, so the gap alert is not repeated under it (the connector still gets the alert).
- **Money › Overview** no longer repeats Today's daily check. It goes: balance, next steps, questions, spending, accounts. "Was this one date?" asks one at a time; "Your month, in order" is folded.
- **Goals** shows what is saved, when it will be ready and one button per goal. Edit, skip and archive are under More; the ways to close a gap and the fill order are folded.
- **Words.** The screens no longer say allocated, funded or awaiting funding. "Saved" means money that is really there, and the rest is "promised to it but isn't in the bank yet". The API and connector keep the terms.

## Tests

`protect_tests.rs`, `standing_tests.rs`, `afford_tests::money_on_its_way_back_that_is_already_needed_is_not_offered_again`, and the properties `prop_spending_all_that_is_left_breaks_nothing`, `prop_the_months_move_leaves_what_is_left`, `prop_standing_counts_every_rupee_once`, `prop_what_fits_now_is_there_once_the_money_lands`, `prop_the_steps_make_it_fit`. Server tests whose household had too little cash for the month's savings were given enough, or now expect ₹0. The golden scenarios that changed are listed as D10.
