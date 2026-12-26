# Household planning · 21 December 2026

## What can be used

Emergency and safety-net need goals require the owner to select them explicitly. An ordinary withdrawal can use unassigned cash and eligible flexible goals. Any amount still uncovered remains visible as a gap. Replaying earlier answers can expose gaps where the old rules implicitly used protected money. Review the source before changing an answer. The migration itself makes no changes to past answers, balances or contributions.

Emergency runway uses the amount actually backed in each account for the Emergency goal, plus explicitly selected accessible locked deposits. (Amended by `2026-12-21-funded-money.md`: "backed" is the goal's funded money in the funding order, so an account deficit falls on planned spending and other safety money before the emergency fund, instead of on the emergency fund first.) Dates deposits and wallets are excluded. Check withdrawal restrictions before including a deposit. Other protected goals may have a different job, so protection alone never counts as emergency cover.

Use total monthly essentials excluding card instalments, with recorded Needs as the minimum. Add card instalments once. Lifestyle cover uses at least this amount and includes the owner's allowance. Six months is an editable starting target. Cover stays provisional until essential expenses are confirmed.

A skipped need stays in savings. A skipped want restores the allowance. Health spending counts regardless of amount unless the owner records a different source. Changing a debit's funding on Transactions changes allowance usage only. Record the actual transfer or withdrawal separately.

A refill pays down withdrawals in order, with only positive contributions to that goal after the draw. Same-day credits need a known later instant. Cap the outstanding amount at the gap to target. Keep the original withdrawals for the ledger. The remaining schedule starts this month and uses the recorded pace. Elapsed time alone repays nothing.

## New borrowing

Check every instalment for a purchase today, starting next month and running for up to 24 months. Use the smaller of half the personal amount after existing instalments and available household income after essentials and commitments. Reject a deficit, overdue or declared revolving debt, an uncovered account, or a processing fee that needs cash still in transit. Warn separately about a 20% income cut, missing costs, a depleted cushion and underfunded savings. The estimate includes the existing processing-fee tax assumption. Verify issuer charges separately.

## Financial review

Open **Today → Pots and payments → Financial review** or **Money → Budget → Financial review**. The API and connector use the same Rust calculations. Amounts in the editable profile and payment inputs are rupee strings. Calculated amounts are integer paise. Runway months are tenths.

- Saving reserves the positive annual tax estimate less TDS and other payments. This hold can displace an optional savings transfer or reduce spendable cash. Update the estimate after paying and when the tax year changes. Never enter the same liability as a fixed payment.
- Policy targets and cover are estimates. Expired policies are excluded. Check overlapping cover, exclusions and renewals. Keep premium payments in the ordinary budget.
- Retirement uses monthly compounding at nominal annual rates divided by twelve, inflation-linked withdrawals and a pension expressed at retirement. Update age, assets and contribution assumptions at each review. Returns and step-ups are scenarios. Schedule actual transfers separately.
- Save one balance sheet per month. A second save replaces the same month. Include external assets and debts only once. Optional flows explain investment changes since the prior saved month and separate principal from interest. The change can include stale valuations and omitted transactions.
- Stress tests are independent. Delayed pay reserves new card commitments on payday and charges fixed needs when due. Job loss uses essential monthly targets. The pay-cut and partner cases show peak monthly gaps. Other scenarios model medical and repair shocks, employer health cover ending and falling equity values.

No review posts cash. The version check refuses stale saves, and a new month requires a fresh snapshot. The migration adds per-user profiles and history. No household figures are seeded.
