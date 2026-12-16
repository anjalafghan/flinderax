# Joined-up payments model: owner's requirements (16 Dec 2026)

Owner chose "Only the big version" and "One list". The past is cleared (the Main Card bill due 13 Dec was paid); the next Main Card bill gets mapped together with the owner.

## Order at payday
1. Card EMI instalments first — counted on the SAVINGS side, moved to the card's pay-from account (Kotak) and held for that card's bill.
2. Needs and bills.
3. SIP (fixed, auto-debited, still counted).
4. Wants: Dates, envelopes, Myself.

## One list (bills, EMIs, envelopes), each with
- comes from: want or need (EMIs: savings side, per the order above)
- optional end month (an EMI: its last instalment)
- pause until a month (needs too). For a card EMI, "pause" = take it from savings that month; the bank bills it anyway.
- paid by: a bank account or a card. Card-paid → its money moves to the card's pay-from account at payday and is held as card money until that card's bill is paid. An envelope bought on a card keeps its money in Kotak as card money for that bill.
- EMIs move from card_emis into the commitments list (AC EMI on Main Card ₹3,815/month: ₹3,657 principal + ₹158 interest, ₹7,475.82 principal left, 2 left — 23 Dec and 23 Jan bills).

## The card bill split (each statement)
- Bill total = EMI instalment(s) (already held in Kotak) + everything else.
- Everything else = card spending = already spent out of wants (Myself/Dates go down; can reach 0).
- Action: "Move ₹X HDFC → Kotak" before the due date; tapping it opens that bill: total due, EMI part (held), card spending part (to move), due date.
- One bill carries one month's instalment (confirmed from the 23 Nov Millennia statement).

## Data to set (owner gave it)
- Main Card (HDFC Millennia ****7420): statement day 23, due day 13. Credit limit on the statement ₹3,22,000 (app has ₹3,14,496).

## Connector
- Tools: add / change / pause / end a payment (any kind, incl. EMI); set a card's statement and due day; read a card bill's split.

## Must hold
- Integer paise; tests first; checker clean apart from the intended EMI-first difference (record as tagged, accepted); export/import/lifecycle cover the moved data; a migration only adds (card_emis rows copied, the old table kept until a later cleanup).
