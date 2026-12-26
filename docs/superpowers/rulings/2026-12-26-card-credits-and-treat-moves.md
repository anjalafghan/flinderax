# Card credits and treat moves · 26 December 2026

Fixes from a review of the money rules. Amounts here are made up.

## A bill paid through Bharat Bill Pay (`rules/classify.rs`)

- HDFC's card statement writes it "BPPY PYMT …". Both words now mark a payment in, so the credit is a `transfer`, not a `refund`.
- A card credit whose text says refund, reversal or cashback is a refund, even when it came by UPI.
- "LATE PYMT FEE WAIVER" is a charge given back, not a payment: a fee, charge, waiver or interest word beats "payment" and "pymt". It does not beat UPI, NEFT, IMPS, BBPS or BPPY, where the words can be the payer's own remark.
- Rows already filed wrongly are left as they are. Once a payment is placed on a card, the credit that reports it counts as the payment even if it was filed as a refund: in the bill, the month's card spending and the week's (`cards::filed_as`).

## One payment, two records (`rules/money/card_payment.rs`)

- The card's own credit is the same payment as the bank's debit when it is the same amount or up to ₹5 more, within 3 days (`SAME_PAYMENT_EXTRA`, `SAME_PAYMENT_DAYS`). It is never less: a smaller credit is something else. `same_payments` is the only place this is decided.
- The card's figure counts, because that is what came off the bill. ₹4,997 paid and ₹5,000 credited takes ₹5,000 off, once.
- One credit answers for one payment. As many payments as possible get a credit (one left without would come off the bill twice), then the closest amounts, then the closest days (`pairing::most_pairs`). A credit that answers for a payment already placed cannot also explain an unplaced one, which is still asked about.
- A payment the card's bank credits in two parts counts once: two credits filed as payments, within 3 days, that add up to it by the same ₹5 rule.

Known, left as it is:

- Three or more parts are not joined, so such a payment comes off twice. Typing the card's figures puts it right.
- Paid on the 24th, figures typed later that day, the card's credit dated the 25th: the credit still comes off those figures. Nothing stored says whether they already held the payment: a card can post it a day later. Leaving it off would be a guess too. Typing the figures again once the credit is in puts it right.

## "I moved it" after the money moved (`rules/money/treats.rs`, `db/money/tap_links.rs`)

- A treat can be confirmed when the reserve covers it, or when the bank already shows it leaving: a reserve debit of exactly its amount, on or after the day it was enjoyed, that nothing else explains. A card's bill, a fixed payment, or a debit answered as something else does not count.
- `already_left` shares the rows out the same way as the tap itself, so what is offered can always be linked to a whole debit. The reserve's balance does not move again.
- How taps find their debits is unchanged. With a like debit from the days before, the tap may link that one and leave the later one as a question. The balance is right either way. Preferring the later one was tried and dropped: it could take the only debit another take back could reach.
- Two treats of one amount can both be offered one debit. The first confirmed takes it, and the other is refused.
- The page then says "₹250 has already left Kotak. If it was for this treat, say you moved it", not "Move ₹250".

## Treat money already used (`budget.rs`, `move_share.rs`)

- What the jar has given out (treats, sweeps, draws) stays the jar's, before any goal is filled. The rest of the jar's line keeps its place after the safety net.
- What it has given out is worked out from treats, sweeps, draws and earlier periods' fills, never from this period's own fills. So a move undone and recorded again, or savings that dip and recover, end where they were.
- A fill is never more than was moved. Until enough is moved, the gap shows as a shortfall. A shortfall left from an earlier period is made good from this period's savings, before goals.
- Example: ₹20,000 moved, ₹250 of it spent on a treat, then Emergency needs ₹75,750. The jar keeps ₹250 and Emergency gets ₹19,750. Before, Emergency got all ₹20,000 and the ₹250 was counted twice.

## A card whose only row is a refund (`card_spend.rs`, `week/cards.rs`, `card_paid.rs`)

- A card's rows say what was spent only when there is a purchase among them. With a refund alone, its readings do. The month, the week and the payments a card pays use the same rule.
