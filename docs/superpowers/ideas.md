# Ideas set aside for later (not in any stage yet)

Each idea: what the owner asked for, the date, and what it would touch. Not built until the owner picks it up.

## Wallet accounts (railway RWallet first) — owner, 12 Dec 2026

The owner recharges the Indian Railways RWallet and pays fares from it, and wants it to work like any other account.

- A new account of kind `wallet` (for example "RWallet") with a balance, set from the wallet's own texts ("Available Balance Rs.265.53" is a real figure under R17).
- A recharge from HDFC is an own-money transfer HDFC → wallet (like the reserve pairing), not spending at the moment of the recharge.
- A wallet debit ("Rs.15.00 debited from your RWallet Account") is spending from the wallet, counted against the allowance and filed as transport.
- Today (ruling S3-R20) the parser ignores wallet texts and the import drops the old ones, so nothing is double counted. Building wallet accounts replaces that rule: wallet texts would be read into the wallet account instead.
- Open questions for when it is picked up:
  - Is the recharge or the fare the spending moment? Counting both would double count.
  - Do other wallets (Paytm, Amazon Pay) join the same kind?
