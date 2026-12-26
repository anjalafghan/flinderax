# Arjun's June 2026: a stress test of joy's money side

Tested 7 Dec 2026 against `develop` at 458719a. Run on a throwaway local server with its own empty database. Production and `local-data/` were not touched, and nothing was sent through the `joy` MCP connector.

## How it was run

- **Who:** a fictional 29-year-old in Mumbai. Opening position: three bank accounts, cash, and four credit cards, ₹37,700 owed across them. He set up his salary and fixed payments (rent, flat share, SIPs, car EMI, subscriptions, insurance) the way a real user would.
- **How data went in:** day by day, 1 to 30 June, through the same doors a real phone uses.
  - Anything that touched a bank or card arrived as a realistic bank SMS on `/api/hook/ingest`: 89 texts, plus one deliberate re-forward, across HDFC, ICICI, SBI and Axis formats.
  - Cash and "payment method not stated" items were typed in through `/api/ingest/transactions/create`.
  - Scripted human mistakes: a forgotten breakfast added two days late, a typo then a correction, the same SMS forwarded twice, a hand entry plus the bank's SMS for the same spend (both orders), and counting the wallet at month end.
- **Checking:** an independent ledger (`harness/replay.py`) tracked the truth. The app's answers were read at 1, 7, 14, 20, 25 and 30 June.
- **Stress tests A–H, plus ten extra edge cases:** run on separate test users (`harness/stress.py`, `harness/stress2.py`).
- **Clock:** joy has no clock override, so the test binary carried a 10-line patch (`harness/fake-clock.patch`): a file names "today". One consequence: `/api/moves/transfers` filters with SQLite's real `date('now')`, so it returned nothing for June. That result is a test artifact and is ignored below.

## Scorecard (the scenario's own weights)

| Capability | Weight | Score | Why |
|---|---|---|---|
| Transaction understanding | 15 | 9 | Every SMS parsed: amount, date, direction, lakh commas, card vs account. OTPs, collect requests and mandates are ignored. Own transfers read as "a friend paid you back"; bank-side card bill payments and SIPs read as spending. |
| Account balance accuracy | 20 | 10 | ICICI and SBI exact every day. HDFC drifts by every debit-card spend. Cash never moves. A late salary is counted twice. |
| Credit card liability | 15 | 11 | All four cards' outstanding exact every day, refunds and payments included; EMI conversion works. The bill disappears on statement day. |
| Transfers and reimbursements | 10 | 3 | HDFC→SBI recognised. Other own transfers mislabelled. Partial paybacks are not netted. Nothing tracks who owes what. A false payback match hides real income. |
| Refunds and duplicates | 10 | 5 | Refunds are never income and lower the card. Exact re-forwards are dropped. A hand entry plus the SMS is never caught, and the duplicate insight stays empty. |
| Categorisation | 10 | 4 | 52% of June's spending (₹1,13,508) is "uncategorized": rent, flat share, SIPs, card bills, most restaurants. |
| Natural-language operation (via MCP) | 10 | 3 | No way to fix an amount, delete, say which account or card, add a note, or ask "who owes me". |
| Summaries and insights | 10 | 4 | Spending overstated by ₹41,350. Investments shown as ₹0. A health score of 100 with "nothing urgent" in a month spent ₹54k over income. |
| **Total** | **100** | **49** | |

The core is better than the score suggests. Every one of the 150 real spends was counted exactly once, all four cards matched the ledger to the rupee every day, and two of three bank accounts never drifted. Almost every point lost is about what money *is* (a transfer, an investment, a payback, a card bill), not whether it was seen.

## June: truth vs the app

| | Truth | App | Note |
|---|---|---|---|
| Income | ₹1,07,500 (+₹350 cashback) | ₹1,08,200 | Rhea's ₹700 dinner share counted as income; cashback filed as refund |
| Spending, gross | ₹1,74,081 | ₹2,15,431 | +₹41,350, broken down below |
| Arjun's own share | ₹1,62,351 | not computed | reimbursements are never netted |
| Investments | ₹17,000 | ₹0 (counted as spending) | `analytics.invested_paise = 0`, `sips: []` |
| HDFC | ₹38,510 | ₹50,160 | +₹11,650 = exactly the nine debit-card spends |
| ICICI | ₹27,250 | ₹27,250 | ✓ every checkpoint |
| SBI (vacation) | ₹22,000 | ₹22,000 | ✓ every checkpoint |
| Cash | ₹4,555 | ₹3,500 until typed in | ATMs don't add; cash spends don't subtract |
| HDFC Millennia owed | ₹26,562 | ₹26,562 | ✓ |
| ICICI Amazon Pay owed | ₹24,529 | ₹24,529 | ✓ |
| SBI Cashback owed | ₹15,129 | ₹15,129 | ✓ |
| Axis Flipkart owed | ₹9,699 | ₹9,699 | ✓ (refund applied) |
| Loan to a friend | ₹1,000 out, ₹1,000 back, ₹0 open | two "lent" rows, no balance | no receivables concept |
| Net worth change | −₹52,051 | `net_worth_change_paise: null` | |

**The ₹41,350 overstatement, line by line.** Real spending was counted exactly once, so this is the whole gap:

| What | Amount | Why |
|---|---|---|
| SIPs + one-off MF | ₹17,000 | `ACH-DR ICCL … SIP` matches no rule. The matching ₹10,000/₹5,000 SIP commitments on the 1st are not used to categorise |
| Card bills paid from HDFC | ₹12,500 | "debited … towards payment of HDFC Bank Credit Card XX9031" has no merchant (candidates containing "card" are skipped); "SBI CARDS AND PAYMENT SERVICES" matches nothing. Only the CRED payment was recognised |
| ATM withdrawals | ₹5,000 | `is_spending("cash")` is true, and the cash spends typed in by hand count too. Every ATM rupee is counted twice |
| ICICI→HDFC own transfer | ₹3,000 | its credit was paired with a same-amount card payment as a "payback", leaving the transfer's debit as spending |
| Silent duplicates | ₹3,850 | battery ₹1,850 (hand, then SMS) and petrol ₹2,000 (SMS, then hand) |

## Bugs, most serious first

1. **A late salary is counted twice.** The salary income (1st, HDFC) is auto-posted into the balance on the 1st with no bank text. When the real SMS came on 4 July, outside the ±2-day match window (`planner::autopost::MATCH_WINDOW_DAYS`), `move_balance` added it again. HDFC read ₹2,58,000 against a true ₹1,53,000. For 1–3 July the app also claimed money that hadn't arrived (stress test H). A late salary is common in India; this one inflates safe-to-spend by a full month's pay.
2. **The card bill vanishes on statement day.** A ₹20,000 buy on 29 June shows as due 20 July until 4 July. From 5 July (statement day) the bills list is empty and the breakdown says it falls due 20 August. Due dates roll with the calendar, but amounts only come from the last snapshot; unbilled spend never becomes "due" (`handlers/card_cycle.rs:236`, `planner::card_amounts`). A user trusting the app would miss the payment and pay late fees (stress test C).
3. **Debit-card spends hit no account.** "Spent on HDFC Bank Debit Card XX5310" carries the card's digits, not the account's, and an account has only one `last_4_digits` (`match_instrument`, `ingest/mod.rs:158`). ₹11,650 of HDFC spending never left the balance.
4. **A false payback hides real income.** ₹2,000 from "PRIYA DESIGN STUDIO" over UPI on the day of a ₹2,000 petrol spend was filed as a payback, making both rows `lent`: the income and the spend both disappear (`follow_up::match_payback`). Any UPI credit matching an earlier spend to within ₹10 qualifies; nothing checks it came from a person who could owe him.
5. **Own transfers become "X paid you back".** HDFC→ICICI ₹5,000 and ICICI→HDFC ₹3,000 both got the hint "ARJUN SINGH paid you back…". Setting the holder name doesn't help: `holder_names` is only read by statement import (`narration.rs`), never by SMS ingest. The second pairing grabbed the wrong debit.
6. **ATM withdrawals count as spending and cash never moves.** The cash account sat at its opening ₹3,500 all month. With ATM rows counted and cash spends typed in, ₹5,000 withdrawn plus ₹4,200 spent showed as ₹9,200 of spending, and the ₹800 that went missing is invisible (stress test E).
7. **Hand entry plus SMS are never flagged as duplicates.** The insight groups on exact normalised merchant + amount + day (`planner/insights.rs:270`), so typed "Shell petrol" never meets the bank's "SHELL PETROL BANDRA". `insights.duplicates` was `[]` all month (stress test A).
8. **A credit on a credit card can become income.** "INR 899.00 credited to your Axis Bank Card … from AMAZON" (no "refund" word) was filed `income`. A credit on a credit card is never income; it is a refund or a payment.
9. **Old SMS are re-dated to today.** A 10 March text forwarded on 24 July was stored as 24 July and moved today's balance (`MAX_ALERT_AGE_DAYS = 90`). Nothing tells the user.
10. **An amount fix answers success and changes nothing.** `POST /transactions/update` with `amount_paise` returns `status: true` (unknown fields are ignored). There is no way to change an amount, only delete and re-add.
11. **Manual entries accept absurd values.** `amount_paise = 10^15` (₹10 lakh crore) and a date in 2031 are accepted, and the ₹10 lakh crore flowed into the month's spend summary. Account creation already uses `validate::bounded_amount`; transactions don't.
12. **A payee name becomes the whole SMS.** When no merchant is found, `analytics.top_payees` shows the entire bank text, with its unmasked reference number, as the payee "name".

## Fixed since (7 Dec 2026), and the re-run

Each fix has a test in `src/handlers/ingest/month_regressions.rs` or beside the rule it changed.

1. **Late salary.** A salary text up to 7 days either side of payday is the salary already auto-posted (`planner::autopost::INCOME_WINDOW_DAYS`); fixed payments keep ±2 days. Each posting stands for one text, so a second same-sized credit (a bonus) still counts.
2. **Bill on statement day.** When a card's last snapshot predates the latest statement, what was unbilled becomes due now (`planner::after_statement` for the breakdown, `planner::card_alert::close_statement` before a card text adds to the next bill).
3. **Debit cards.** An account's digits may list its debit cards too: "4821, 5310" (Accounts page and API).
4. **False payback.** A business paying in ("… DESIGN STUDIO", "PVT LTD") is never a payback.
5. **Own transfers.** The same amount leaving one of your accounts and reaching another within a day makes both rows `transfer`. Holder names now apply to bank texts too.
6. **ATM.** With exactly one cash wallet, an ATM withdrawal moves into it and is a transfer, not spending. Hand entries can name the wallet, so cash spends come out of it.
7. **Duplicates.** A hand entry and a bank text of the same amount within a day that share a word or a category are flagged.
8. **Card credits.** A credit on a credit card that isn't a bill payment is a refund, never income.
9. **Old texts.** A text 90 to 400 days old keeps its own date, moves no balance and says so in the hint.
10. **Amount fixes.** `transactions/update` changes the amount or day of a hand entry, and moves its account by the difference. A bank row refuses with a reason, and deleting a hand entry puts its account back. The MCP gained `money_fix_transaction` and `money_accounts`, and `money_add_transaction` takes `account_id` / `card_id`.
11. **Bounds.** Hand entries use `validate::bounded_amount`, can't be in the future, and can't be more than 3 years back.
12. **Payee names.** A whole bank text is never a payee name in analytics.

The words of the bank text now also recognise card bills paid from the bank and SIPs or mutual funds, so those are no longer spending.

**Re-run of the same month** (fixed build; HDFC's digits saved as "4821, 5310"):

| | Truth | Before | After |
|---|---|---|---|
| HDFC | ₹38,510 | ₹50,160 | ₹38,510 ✓ |
| ICICI / SBI | ₹27,250 / ₹22,000 | ✓ | ✓ |
| Cash | ₹4,555 | ₹3,500 | ₹4,555 ✓ |
| All four cards | ₹75,919 | ✓ | ✓ |
| Spending, gross | ₹1,74,081 | ₹2,15,431 | ₹1,77,931: the ₹3,850 gap is the two duplicates, now flagged |
| Investments | ₹17,000 | ₹0 | ₹17,000 ✓ |
| Uncategorized share | | 52% | 46% |

**Still open:**
- Rent and flat share sent to people aren't matched to their fixed payments, and many restaurants are unknown, so 46% of spending is still uncategorized.
- A partial payback (Rhea's ₹700) still counts as income.
- Nothing tracks who owes what.
- The health card ignores a month spent over income.
- The MCP still can't delete or split.

## What it got right

- 89 of 89 SMS parsed. Amounts, dates and directions were right, including the HDFC, ICICI (3-digit `XX314`), SBI, Axis and HDFC-card formats, lakh commas and paise. Collect requests, mandates and OTP-style texts were rightly ignored.
- All four cards' outstanding matched the ledger to the rupee at every checkpoint: spends, the Axis refund, four bill payments, ICICI's "Avl Limit".
- ICICI and SBI balances were exact every day. HDFC→SBI vacation savings were recognised as transfers, on both sides.
- Salary, rent, flat share, SIPs and car EMI on the 1st and 16th were **not** double-posted when their SMS arrived on the same day.
- An out-of-order SMS with an older "Avl bal" did not overwrite a newer balance.
- The same SMS forwarded twice was dropped as a duplicate.
- A partial card refund lowered the card's due correctly (₹3,000 − ₹1,200 = ₹1,800).
- EMI conversion: the TV's ₹48,000 left the month's spending, the card shows a ₹4,267 monthly EMI, and ₹43,733 is "loan not due" (interest isn't modelled).
- A split laptop payment (₹30,000 UPI + ₹50,000 card) shows as one merchant, CROMA RETAIL, ₹80,000 ×2, in top merchants.
- Cancelling Netflix kept June's charge and removed it from upcoming bills.
- A full payback (₹1,500 dinner, ₹1,500 back over UPI) was matched and netted, with a clear hint.
- A balance going negative produced a useful hint: "money that came in was probably missed".
- The 25 June dashboard (safe-to-spend ₹0, red) is directionally right: real net liquidity was about ₹2k once card debt counts.

## Answers to Arjun's questions on the day

| Question | App's answer | Truth |
|---|---|---|
| "How much do I have?" (25 Jun) | Safe to spend ₹0, short ₹13,709; HDFC ₹68,160 | HDFC ₹56,510; with ICICI, SBI and cash, ~₹2k net after ₹81,869 of card debt and ₹21k of not-yet-placed spends |
| "Can I afford a ₹15k weekend trip?" | "Yes, but partly from savings" | Only by adding to card debt |
| "Did I spend more than I earned?" | Yes, ₹2,15,431 vs ₹1,08,200 | Yes, ₹1,62,351 own share vs ₹1,07,850 |
| "How much did I invest?" | ₹0 | ₹17,000 |
| "How much do friends owe me?" | no answer anywhere | ₹0 at month end (₹3,750, ₹1,800 and ₹1,000 were owed for days) |
| "How much on dates?" | ₹850 (only one typed entry used the `dates` category) | ₹27,420 gross with Rhea |
| "How much on my car?" | no car category; spread across transport, fuel, bills, uncategorized | ₹13,699 + ₹7,900 fuel + ₹11,500 EMI |
| "Total card outstanding?" | ₹75,919 | ₹75,919 ✓ |
| Health card | score 100, "Nothing urgent: keep saving steadily" | spent ₹54k over income; card debt doubled |

## Gaps for an LLM driving it through the MCP

`money_add_transaction` takes no account or card, so "paid 220 lunch by GPay" can't lower HDFC. Beyond that, there is no tool to:
- delete or change an amount ("actually 350, not 530");
- add a note ("what was this 1,800 for?");
- split a bill or record a share;
- record "Karan owes me 3,750" and settle it later;
- link a refund to its purchase;
- adjust cash.

## Problems in the scenario itself

- The ₹750 "cancelled restaurant booking" refund came to HDFC via GPay, but the only booking (₹2,000) was on HDFC Millennia. No June payment matches it. The ₹1,200 Axis refund is also for a purchase outside June.
- The payment method isn't stated for ₹39,677 going out and ₹12,030 coming in. Under the scenario's own rule 3 those can't be placed on any account, so no app could fully reconstruct the bank balances. The ledger tracks them as "unattributed".
- Card bill payments on 29 June, both SBI vacation transfers' sources, the ₹3,000 to his parents and the ₹2,000 one-off MF don't say which account paid. HDFC was assumed and noted in `harness/month.py`.
- Stress test A names a ₹1,850 petrol spend; the month's ₹1,850 is a car battery. The battery was used.
- Rhea's ₹1,000 "for anniversary expenses" and the flatmate's ₹500 "for an earlier purchase" don't say which spend they belong to.

## Re-running it

```bash
cd reports/arjun-june-2026/harness
# build a test binary with fake-clock.patch applied (scratch worktree), then start it on :3911 with
# SIGNUP_CODE=test-code JOY_FAKE_TODAY_FILE=<file> and a fresh DATABASE_URL; then:
python3 -c "import joy; joy.post('/api/common/register',{'user_name':'arjun','user_password':'arjun-pass-123','signup_code':'test-code'})"
python3 seed.py && python3 replay.py && python3 stress.py
```

`replay_out.json` holds every request, the app's answer and the expected ledger at each checkpoint; `final_txns.json` is June as the app stored it; `stress_clean.txt` is the stress run.
