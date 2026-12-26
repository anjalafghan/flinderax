import json, time, urllib.request, urllib.error, joy
def sms(key, text):
    time.sleep(0.6)
    req = urllib.request.Request(joy.BASE + "/api/hook/ingest", data=json.dumps({"text": text}).encode(), method="POST")
    req.add_header("Content-Type", "application/json"); req.add_header("X-Ingest-Key", key)
    with urllib.request.urlopen(req) as r: return json.loads(r.read().decode())
def setup(user):
    joy.set_today("2026-06-01")
    joy.post("/api/common/register", {"user_name": user, "user_password": "arjun-pass-123", "signup_code": "test-code"}, quiet=True)
    joy.login(user)
    key = list(joy.post("/api/ingest/key/rotate")[1].values())[0]
    _, a = joy.post("/api/account/create", {"name": "HDFC Salary", "kind": "bank", "balance_paise": 4800000, "last_4_digits": "4821", "role": "spending"})
    joy.post("/api/plan/income/create", {"label": "Salary", "amount_paise": 10500000, "day_of_month": 1, "account_id": a["account_id"]})
    return key, a["account_id"]
bal = lambda: joy.get("/api/account/list")[1][0]["balance_paise"] / 100
# H-late: July salary arrives on 4 July
key, acct = setup("arjun3")
for d in ["2026-06-20", "2026-07-01", "2026-07-02", "2026-07-03"]:
    joy.set_today(d); print("H-late", d, "HDFC", bal())
joy.set_today("2026-07-04")
r = sms(key, "INR 1,05,000.00 credited to HDFC Bank A/c XX4821 on 04-07-26 for NEFT Cr-INFOVISTA TECHNOLOGIES SALARY JUL26. Ref 620400005555.")
print("H-late SMS on 4 Jul ->", r["status"], r.get("balance_updated")); print("H-late HDFC after", bal(), "(truth 153,000)")
# C3: card bill visibility across the statement date
key, acct = setup("arjun4")
_, c = joy.post("/api/card/create", {"card_name": "HDFC Millennia", "card_bank": "HDFC", "card_primary_color": [0,0,0], "card_secondary_color": [9,9,9], "last_4_digits": "9031", "statement_day": 5, "due_day": 20, "credit_limit_paise": 15000000, "pay_from_account_id": acct})
joy.post("/api/card/snapshot", {"card_id": c["card_id"], "total_due_paise": 0, "outstanding_paise": 0, "starting_balance": True})
joy.set_today("2026-06-29")
sms(key, "Spent Rs.20000.00 On HDFC Bank Card 9031 At RELIANCE DIGITAL On 2026-06-29:17:00:00 Not You? Call 18002586161")
for d in ["2026-06-29", "2026-07-04", "2026-07-05", "2026-07-06", "2026-07-19", "2026-07-21"]:
    joy.set_today(d)
    b = [x for x in joy.get("/api/bills")[1]["bills"] if x["kind"] == "card_bill"]
    bd = joy.post("/api/card/breakdown", {"card_id": c["card_id"]})[1]
    print("C", d, "bills:", [(x["date"], x["amount_paise"]/100) for x in b], "| breakdown due_now", bd["due_now_paise"]/100, "due", bd["due_date"], "next_bill_est", bd["next_bill_est_paise"]/100, bd["next_due_date"])
