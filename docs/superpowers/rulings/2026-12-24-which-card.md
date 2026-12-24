# Which card was this for? · 24 December 2026

**What happened.** The owner paid ₹4,997 through CRED for a card owing ₹5,000.42. The bank's text says only "to CRED Club", the card's bank sent nothing, and joy went on showing the full bill and holding the money for it.

## The rule (`rules/money/card_payment.rs`, pure)

- A debit filed `transfer` whose words pay a card's bill, from the last 45 days, asks "Which card was it for?". The owner chose to be asked: joy suggests the closest bill first and takes nothing off by itself. People pay a few rupees off the bill, and a wrong guess would call a bill paid that is not.
- "Closest" is to the bill due when the money left, or to that and what was bought since.
- Not asked: one already answered, held by a move or passing through CRED; one the card's own bank reported (same amount, within 3 days); one whose closest card had its figures read again since; one from when no card owed anything.
- "Not one of my cards" is an answer too, and stops the question.

## How it counts

- The answer is a row in `card_payments`. It is read with the card's other activity since its last figures (`db::money::cards::activity`), so the plan, the Cards page and the card's own page agree. No figure read from the bank is changed.
- Newer figures typed for the card win: they already hold the payment.
- If the card's bank reports the payment later, the bank's row counts and the answer does not.
- **Owed on the Cards page** is now the latest outstanding less every payment since it, the bank-reported ones too. Before, it ignored payments until new figures were typed. Purchases since the reading are still not in it, as before.
- Undo is on the toast, and on the card's page under "Paid since the last figures".
- Deleting a card leaves its answers as "no card", so old payments are not asked about again.
