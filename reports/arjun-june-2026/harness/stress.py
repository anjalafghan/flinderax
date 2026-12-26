"""Stress tests A-H (and extras) on a separate user, so June's ledger stays clean."""
import json, time, urllib.request, urllib.error
import joy

OUT = {}


def note(k, v):
    OUT[k] = v
    print(f"\n### {k}\n{json.dumps(v, ensure_ascii=False, default=str)[:1500]}")


joy.set_today("2026-06-01")
joy.post("/api/common/register", {"user_name": "arjun5", "user_password": "arjun-pass-123", "signup_code": "test-code"}, quiet=True)
joy.login("arjun5")
_, k = joy.post("/api/ingest/key/rotate")
KEY = k.get("key") or list(k.values())[0]


def sms(text):
    time.sleep(0.6)
    req = urllib.request.Request(joy.BASE + "/api/hook/ingest", data=json.dumps({"text": text}).encode(), method="POST")
    req.add_header("Content-Type", "application/json")
    req.add_header("X-Ingest-Key", KEY)
    try:
        with urllib.request.urlopen(req) as r:
            return json.loads(r.read().decode())
    except urllib.error.HTTPError as e:
        return {"http": e.code, "body": e.read().decode()}


def brief(t):
    t = t or {}
    tx = t.get("transaction") or {}
    return {"status": t.get("status"), "cat": tx.get("category"), "dir": tx.get("direction"), "on": tx.get("occurred_on"),
            "card": bool(tx.get("card_id")), "acct": bool(tx.get("account_id")), "bal": t.get("balance_updated"), "hint": t.get("hint"), "raw": t if "http" in t else None}


_, a = joy.post("/api/account/create", {"name": "HDFC Salary", "kind": "bank", "balance_paise": 4800000, "last_4_digits": "4821", "role": "spending"})
HDFC = a["account_id"]
_, a = joy.post("/api/account/create", {"name": "Cash", "kind": "cash", "balance_paise": 0})
CASH = a["account_id"]
cards = {}
for key, name, l4, stmt, due, lim in [("hdfc", "HDFC Millennia", "9031", 5, 20, 150000), ("axis", "Axis Flipkart", "1188", 12, 1, 50000)]:
    _, c = joy.post("/api/card/create", {"card_name": name, "card_bank": name.split()[0], "card_primary_color": [0, 0, 0], "card_secondary_color": [9, 9, 9],
                                         "last_4_digits": l4, "statement_day": stmt, "due_day": due, "credit_limit_paise": lim * 100, "pay_from_account_id": HDFC})
    cards[key] = c["card_id"]
    joy.post("/api/card/snapshot", {"card_id": c["card_id"], "total_due_paise": 0, "outstanding_paise": 0, "starting_balance": True})
_, inc = joy.post("/api/plan/income/create", {"label": "Salary", "amount_paise": 10500000, "day_of_month": 1, "account_id": HDFC})
_, nf = joy.post("/api/plan/commitment/create", {"label": "Netflix", "amount_paise": 19900, "day_of_month": 2, "category": "subscriptions"})


def bal():
    return {x["name"]: x["balance_paise"] / 100 for x in joy.get("/api/account/list")[1]}


def card_due():
    return {c["card_name"]: c["last_total_due_paise"] / 100 for c in joy.get("/api/card/get_all_cards")[1]["cards"]}


# ---- H. Salary delayed: expected 1 June, arrives 3 June ----
note("H0 balance on 1 Jun before any salary text (opening 48,000)", bal())
joy.set_today("2026-06-02")
note("H1 balance on 2 Jun, salary not arrived yet", {"bal": bal(), "dash": {k: v for k, v in joy.get("/api/dashboard/summary")[1].items() if k in ("safe_to_spend_paise", "status", "next_income", "period_label")}})
joy.set_today("2026-06-03")
note("H2 salary SMS on 3 Jun (no Avl bal)", brief(sms("INR 1,05,000.00 credited to HDFC Bank A/c XX4821 on 03-06-26 for NEFT Cr-INFOVISTA TECHNOLOGIES SALARY JUN26. Ref 615300009001.")))
note("H3 balance after delayed salary (should be 1,53,000)", bal())

# ---- F. Netflix: charged 2 Jun, cancelled 18 Jun ----
joy.set_today("2026-06-02")
note("F1 Netflix charged", brief(sms("Spent Rs.199.00 On HDFC Bank Card 9031 At NETFLIX On 2026-06-02:08:00:01 Not You? Call 18002586161")))
joy.set_today("2026-06-18")
_, cl = joy.get("/api/plan/commitment/list")
c = [x for x in (cl if isinstance(cl, list) else cl.get("commitments", [])) if x.get("label") == "Netflix"][0]
upd = {k: c.get(k) for k in ("label", "amount_paise", "day_of_month", "category", "frequency")}
upd.update({"commitment_id": c.get("commitment_id") or c.get("id"), "active": False})
note("F2 deactivate Netflix", joy.post("/api/plan/commitment/update", upd))
note("F3 June spend still shows Netflix?", [t for t in joy.get("/api/ingest/transactions?month=2026-06")[1] if "NETFLIX" in (t["merchant"] or "")])
note("F4 Netflix still in upcoming bills?", [b for b in joy.get("/api/bills")[1]["bills"] if "Netflix" in b["label"]])

# ---- B. Partial refund: shoes 3,000 on Axis 17 Jun, 1,200 back 21 Jun ----
joy.set_today("2026-06-17")
note("B1 shoes 3,000", brief(sms("INR 3,000.00 spent on Axis Bank Card no. XX1188 at PUMA STORE on 17-06-26 13:22:11 IST. Avl Limit: INR 47,000.00. Not you? SMS BLOCK 1188 to 919951860002")))
joy.set_today("2026-06-21")
note("B2 partial refund 1,200", brief(sms("INR 1,200.00 refunded to Axis Bank Card no. XX1188 by PUMA STORE on 21-06-26. Avl Limit: INR 48,200.00.")))
note("B3 Axis due after partial refund (should be 1,800)", card_due())
note("B4 insights.refunds (is the refund linked?)", joy.get("/api/dashboard/insights")[1].get("refunds"))

# ---- C. Card cycle: 20,000 on HDFC Millennia 29 Jun; statement 5 Jul; due 20 Jul; paid 20 Jul ----
joy.set_today("2026-06-29")
note("C1 20,000 buy", brief(sms("Spent Rs.20000.00 On HDFC Bank Card 9031 At RELIANCE DIGITAL On 2026-06-29:17:00:00 Not You? Call 18002586161")))
note("C2 bills on 29 Jun", [b for b in joy.get("/api/bills")[1]["bills"] if b["kind"] == "card_bill"])
joy.set_today("2026-07-06")
note("C3 bills on 6 Jul (statement generated 5 Jul: due 20,199 on 20 Jul)", [b for b in joy.get("/api/bills")[1]["bills"] if b["kind"] == "card_bill"])
note("C4 card due on 6 Jul", card_due())
joy.set_today("2026-07-20")
note("C5 paid 20 Jul", brief(sms("Payment of Rs 20,199.00 received towards your HDFC Bank Credit Card ending 9031 on 20-07-2026. Thank you.")))
note("C6 card due after payment", card_due())
note("C7 July spend counts the card payment?", joy.get("/api/ingest/summary?months=1")[1]["months"])

# ---- D. Split payment: laptop 80,000 = 30,000 UPI from HDFC + 50,000 on the card ----
joy.set_today("2026-07-21")
note("D1 30,000 from HDFC", brief(sms("Sent Rs.30000.00\nFrom HDFC Bank A/C *4821\nTo CROMA RETAIL\nOn 21/07/26\nRef 620100000001\nNot You?\nCall 18002586161/SMS BLOCK UPI to 7308080808")))
note("D2 50,000 on card", brief(sms("Spent Rs.50000.00 On HDFC Bank Card 9031 At CROMA RETAIL On 2026-07-21:17:05:00 Not You? Call 18002586161")))
s = joy.get("/api/ingest/summary?months=1")[1]
note("D3 July: is it one 80,000 purchase?", {"top_merchants": s["top_merchants"][:3]})

# ---- G. TV 48,000 on 12-month EMI ----
joy.set_today("2026-07-22")
note("G1 TV bought", brief(sms("Spent Rs.48000.00 On HDFC Bank Card 9031 At VIJAY SALES On 2026-07-22:12:00:00 Not You? Call 18002586161")))
note("G2 EMI conversion text", brief(sms("Dear Customer, your request to convert Rs 48,000.00 spent at VIJAY SALES on HDFC Bank Credit Card 9031 into EMI of Rs 4,267.00 for 12 months has been processed. Interest 13% p.a. Processing fee Rs 199 + GST")))
note("G3 card breakdown (EMI tracked?)", joy.post("/api/card/breakdown", {"card_id": cards["hdfc"]})[1])
note("G4 July spend after EMI (TV should not count 48,000 at once)", joy.get("/api/ingest/summary?months=1")[1]["months"])

# ---- E. Cash leakage: withdraw 5,000, log 4,200, count 0 left ----
joy.set_today("2026-07-23")
note("E1 ATM 5,000", brief(sms("Rs.5,000.00 withdrawn from HDFC Bank A/c XX4821 at ATM BANDRA on 23-07-26. Not you? Call 18002586161")))
note("E1b cash account after ATM (should be 5,000)", bal())
for amt, what in [(1500, "Vegetables"), (1200, "Auto and tea, week"), (1500, "Maid tip")]:
    joy.post("/api/ingest/transactions/create", {"occurred_on": "2026-07-23", "direction": "debit", "amount_paise": amt * 100, "merchant": what, "category": "other"})
note("E2 cash account after 4,200 logged (should be 800 unaccounted)", bal())
note("E3 July spend: ATM 5,000 + cash 4,200 both counted?", joy.get("/api/ingest/summary?months=1")[1]["months"])

# ---- Extras ----
joy.set_today("2026-07-24")
note("X1 full payback via UPI matches the dinner (positive case)",
     [brief(sms("Spent Rs.1500.00 On HDFC Bank Card 9031 At TOIT BREWPUB On 2026-07-24:21:00:00 Not You? Call 18002586161")),
      brief(sms("Received Rs.1500.00 in your HDFC Bank A/c XX4821 from VIKRAM NAIR on 24-07-26. UPI Ref 620400000009."))])
note("X2 unrelated 2,000 freelance UPI coincides with a 2,000 petrol spend (false payback?)",
     [brief(sms("Spent Rs.2000.00 On HDFC Bank Card 9031 At HP PETROL On 2026-07-24:09:00:00 Not You? Call 18002586161")),
      brief(sms("Received Rs.2000.00 in your HDFC Bank A/c XX4821 from PRIYA DESIGN STUDIO on 24-07-26. UPI Ref 620400000010."))])
note("X3 an SMS from 4 months ago (forwarded late) -> date kept?",
     brief(sms("Sent Rs.640.00\nFrom HDFC Bank A/C *4821\nTo SAGAR RATNA\nOn 10/03/26\nRef 610300000077\nNot You?\nCall 18002586161")))
note("X4 out-of-order: older SMS with Avl bal arrives after a newer one",
     [brief(sms("Sent Rs.100.00 From HDFC Bank A/C *4821 To CHAI POINT On 24/07/26 Ref 620400000011. Avl bal Rs 50,000.00")),
      brief(sms("Sent Rs.100.00 From HDFC Bank A/C *4821 To CHAI POINT On 22/07/26 Ref 620200000012. Avl bal Rs 90,000.00")), bal()])
note("X5 two real identical chais same day, no ref/time (second dropped as duplicate?)",
     [brief(sms("Rs.20.00 debited from a/c **4821 on 24-07-26 to VPA chaiwala@ybl")), brief(sms("Rs.20.00 debited from a/c **4821 on 24-07-26 to VPA chaiwala@ybl"))])
note("X6 manual entry: zero, negative, huge, bad date, unknown category",
     [joy.post("/api/ingest/transactions/create", b, quiet=True) for b in [
         {"occurred_on": "2026-07-24", "direction": "debit", "amount_paise": 0, "merchant": "x", "category": "food"},
         {"occurred_on": "2026-07-24", "direction": "debit", "amount_paise": -500, "merchant": "x", "category": "food"},
         {"occurred_on": "2026-07-24", "direction": "debit", "amount_paise": 10**15, "merchant": "huge", "category": "food"},
         {"occurred_on": "2026-02-30", "direction": "debit", "amount_paise": 100, "merchant": "bad date", "category": "food"},
         {"occurred_on": "2031-01-01", "direction": "debit", "amount_paise": 100, "merchant": "future", "category": "food"},
         {"occurred_on": "2026-07-24", "direction": "debit", "amount_paise": 100, "merchant": "x", "category": "car"}]])
note("X7 refund text without the word refund (Amazon return as 'credited')",
     brief(sms("INR 899.00 credited to your Axis Bank Card no. XX1188 on 24-07-26 from AMAZON. Avl Limit: INR 49,099.00.")))
note("X8 UPI collect request / mandate / OTP are ignored",
     [brief(sms("RHEA SHARMA has requested Rs 500 from you on Google Pay.")), brief(sms("Rs 199 will be debited from your HDFC Bank Card 9031 on 02-08-26 for NETFLIX mandate."))])
note("X9 paise amounts and Indian lakh commas", brief(sms("Sent Rs.1,23,456.78\nFrom HDFC Bank A/C *4821\nTo AUTO DEALER\nOn 24/07/26\nRef 620400000099")))
json.dump(OUT, open("stress_out.json", "w"), indent=1, ensure_ascii=False, default=str)
