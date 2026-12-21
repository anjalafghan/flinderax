# 21 Dec 2026: what "Needs" means on Kept money (S5-R5 amended)

**Ruling.** Needs on the Kept money card is the fixed payments of bucket `needs` or `wants` only. Fixed payments of bucket `savings` (a SIP, shown as "invest") and `dates` (an RD for trips) are not counted; they are named under the Needs bar as "Not counted here", matching Today's order list, which already splits Needs, Invest and Saved for dates.

**Why.** The owner read "Needs ₹460 of ₹32,902" as their needs. ₹27,000 of that was the SIP and the trips RD, already paid, which made the bar nearly all red. Real needs were ₹5,902.

**Scope.** Only the Needs pot's sums change (`rules/money/pots.rs`). `p.fixed`, `fixed_left_paise`, safe-to-spend and every other figure are untouched. `NeedsOut` also carries `items` (the rows counted) and `also_paid` (the rows left out, with `kind` `invest` or `dates` and whether paid), so the card can say what is in each figure.

**Savings row.** The card now says why savings are short: how much was taken from which goals (`plan.budget.goals[].drawn_paise`) and when it goes back (`savings.refill`), instead of a bare "taken out". Display only.
