"""Day 0 (1 June 2026, morning): Arjun sets up the app the way a real user would."""
import json, joy

joy.set_today("2026-06-01")
joy.login()

A = {}
for key, name, bal, last4, role in [
    ("hdfc", "HDFC Salary", 48000, "4821", "spending"),
    ("icici", "ICICI Savings", 32000, "7314", "other"),
    ("sbi", "SBI Savings (vacation)", 12000, "5562", "reserve"),
]:
    s, r = joy.post("/api/account/create", {"name": name, "kind": "bank", "balance_paise": bal * 100, "last_4_digits": last4, "role": role})
    A[key] = r["account_id"]
s, r = joy.post("/api/account/create", {"name": "Cash wallet", "kind": "cash", "balance_paise": 3500 * 100})
A["cash"] = r["account_id"]

C = {}
for key, name, bank, last4, limit, owed, stmt, due in [
    ("millennia", "HDFC Millennia", "HDFC", "9031", 150000, 18500, 15, 4),
    ("amazon", "ICICI Amazon Pay", "ICICI", "2207", 100000, 7200, 18, 5),
    ("sbicb", "SBI Cashback", "SBI", "6645", 75000, 12000, 10, 30),
    ("flipkart", "Axis Flipkart", "Axis", "1188", 50000, 0, 12, 1),
]:
    s, r = joy.post("/api/card/create", {
        "card_name": name, "card_bank": bank, "card_primary_color": [20, 20, 20], "card_secondary_color": [200, 200, 200],
        "last_4_digits": last4, "statement_day": stmt, "due_day": due, "credit_limit_paise": limit * 100,
        "pay_from_account_id": A["hdfc"],
    })
    C[key] = r["card_id"]
    joy.post("/api/card/snapshot", {"card_id": C[key], "total_due_paise": owed * 100, "outstanding_paise": owed * 100, "starting_balance": True})

joy.post("/api/plan/income/create", {"label": "Salary", "amount_paise": 105000_00, "day_of_month": 1, "account_id": A["hdfc"]})

for label, amt, day, acct, cat, extra in [
    ("Rent", 22000, 1, "hdfc", "rent", {}),
    ("Flat share (guard, maid, household)", 11000, 1, "hdfc", "household", {}),
    ("SIP Nifty 50 index", 10000, 1, "hdfc", "investments", {}),
    ("SIP small-cap", 5000, 1, "hdfc", "investments", {}),
    ("Car EMI", 11500, 16, "hdfc", "emi", {}),
    ("Netflix", 199, 2, None, "subscriptions", {}),
    ("Spotify family share", 399, 11, None, "subscriptions", {}),
    ("Cloud storage", 499, 19, None, "subscriptions", {}),
    ("Internet", 999, 5, None, "bills", {}),
    ("Car insurance", 2499, 1, None, "bills", {"frequency": "yearly", "due_month": 6}),
]:
    body = {"label": label, "amount_paise": amt * 100, "day_of_month": day, "category": cat, **extra}
    if acct:
        body["account_id"] = A[acct]
    joy.post("/api/plan/commitment/create", body)

json.dump({"A": A, "C": C}, open("ids.json", "w"), indent=1)
print(json.dumps({"A": A, "C": C}, indent=1))
s, r = joy.get("/api/account/list"); print([(a["name"], a["balance_paise"] / 100) for a in r])
s, r = joy.get("/api/card/get_all_cards"); print([(c["card_name"], c["last_total_due_paise"] / 100) for c in r["cards"]])
