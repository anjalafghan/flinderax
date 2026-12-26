# The same thing entered twice · 22 December 2026

**Principle.** Joy is used by a person, and people enter things twice. It should say so, as any good software does, instead of counting both or hiding the problem behind special handling. One rule covers everything the plan counts.

## The rule (`rules/money/duplicates.rs`, pure)

| Two… | look like one when |
|---|---|
| Fixed payments | the name is the same; or the amount is the same and one name says all the other does ("Claude", "Claude subscription"); or the amount is the same and one of them is a card's EMI. Only if they run in any same month. |
| Goals, or a goal and a fixed payment | the name is the same, or the amount is the same and one name says all the other does |
| Accounts; cards | the name or the last digits are the same (a card and an account never are) |
| Incomes | the name is the same, or the amount and the day |
| Charges waiting on a card | the amount is the same and the names are alike |
| Payments typed by hand | the bank already sent it to that card (3 days either way), or the same day, amount and payee was typed before |

- Words such as "EMI" or "payment" do not tell names apart.
- Switched off, ended and put-away records count nothing, so they are never duplicates.
- An edit is stopped only for a likeness it makes itself. Changing the day of something that already looked like another is not.

## What happens

- **Adding or renaming**: 422, `code: "duplicate"`, the field, and a message naming what is already here. Never 409: the web's outbox keeps and retries those.
- **"Both are real, save"** sends the same request with `X-Add-Anyway: 1`. The pair is remembered (`not_duplicates`) and never asked about again. The connector has `add_anyway`, to be used only when the person says both are real.
- **Already here twice**: `GET /api/money/duplicates`, one line on Today and "Entered twice?" on Money. This is where pairs nobody typed show up (a bank text books an EMI that was also typed). Joy never merges or deletes by itself.
- **Undo of "put away"** is never refused; a pair it brings back is listed.

## A card's EMI

It is one record, shown on the card and in Fixed payments under one id, and counted once. It was never a duplicate, but nothing said so: the Fixed payments page now does. Typing the same EMI in by hand would have counted twice, and is now refused, whichever was there first.

## Bank rows recorded twice

A bank prints a line under its transaction date in one export and its value date in another. The import key holds the date, so overlapping imports stored both. On the owner's data on 22 Dec: six pairs (four Kotak interest credits, two UPI payments), all from two imports in November. No balance was wrong, because statement rows move none. History was: the interest counted twice as income, ₹50 twice in September's Dates.

- An import now treats a line as already here when the same line sits under the day beside it. Only a line that names itself is matched: the same bank reference (8 digits or more), or words that hold a full date. "ACH autopay" two days running is two payments. So are two lines in one file.
- "Remove" takes out the row nothing rests on (a date, a move, an answer, a balance); typed by hand goes before the bank's. If something rests on both, no remove is offered. Importing the statement again does not bring it back.
