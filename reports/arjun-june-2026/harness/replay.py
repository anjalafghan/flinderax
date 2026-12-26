"""Replays Arjun's June day by day against the local server and keeps an independent expected ledger."""
import json, itertools, collections
import joy
from month import E

ids = json.load(open("ids.json"))
A, C = ids["A"], ids["C"]
joy.login()
s, k = joy.post("/api/ingest/key/rotate")
INGEST_KEY = k.get("key") or k.get("ingest_key") or list(k.values())[0]

LIMIT = {"millennia": 150000, "amazon": 100000, "sbicb": 75000, "flipkart": 50000}
exp = {"hdfc": 48000, "icici": 32000, "sbi": 12000, "cash": 3500,
       "millennia": 18500, "amazon": 7200, "sbicb": 12000, "flipkart": 0,
       "unattributed_out": 0, "unattributed_in": 0}
CARDS = set(LIMIT)
ref = itertools.count(615200000101)
results = []          # per-event app answers
checkpoints = {}      # day -> app reads


def d(day, f):
    return {"dmy/": f"{day:02d}/06/26", "dmy-": f"{day:02d}-06-26", "dMonY": f"{day:02d}-Jun-26", "sbi": f"{day:02d}Jun26",
            "iso": f"2026-06-{day:02d}", "dmyyyy": f"{day:02d}-06-2026"}[f]


def hook(text):
    s, r = joy.call("POST", "/api/hook/ingest", {"text": text}, quiet=True) if False else _hook(text)
    return s, r


def _hook(text):
    import urllib.request, urllib.error, time
    time.sleep(0.6)  # the hook allows 120 texts a minute
    req = urllib.request.Request(joy.BASE + "/api/hook/ingest", data=json.dumps({"text": text}).encode(), method="POST")
    req.add_header("Content-Type", "application/json")
    req.add_header("X-Ingest-Key", INGEST_KEY)
    try:
        with urllib.request.urlopen(req) as r:
            st, body = r.status, json.loads(r.read().decode())
    except urllib.error.HTTPError as e:
        st, body = e.code, e.read().decode()
    with open(joy.LOG, "a") as f:
        f.write(json.dumps({"m": "SMS", "text": text, "s": st, "r": body}) + "\n")
    return st, body


def bank_debit(via, day, amt, payee):
    r = next(ref)
    if via == "hdfc":
        if payee.startswith("ACH-DR"):
            return f"Rs.{amt:,.2f} debited from a/c **4821 on {d(day,'dmy-')} for {payee}. Ref {r}. Not you? Call 18002586161"
        return f"Sent Rs.{amt:.2f}\nFrom HDFC Bank A/C *4821\nTo {payee}\nOn {d(day,'dmy/')}\nRef {r}\nNot You?\nCall 18002586161/SMS BLOCK UPI to 7308080808"
    if via == "hdfc_dc":
        return f"Rs.{amt:.2f} spent on HDFC Bank Debit Card XX5310 at {payee} on {d(day,'dmy-')}. Not you? Call 18002586161"
    if via == "icici":
        return f"ICICI Bank Acct XX314 debited for Rs {amt:.2f} on {d(day,'dMonY')}; {payee} credited. UPI:{r}. Call 18002662 for dispute. SMS BLOCK 314 to 9215676766."
    if via == "sbi":
        return f"Dear UPI user A/C X5562 debited by {amt:.1f} on date {d(day,'sbi')} trf to {payee} Refno {r}. If not u? call 1800111109. -SBI"
    raise ValueError(via)


def bank_credit(via, day, amt, payee, refund=False, bal=None):
    r = next(ref)
    if via == "hdfc":
        if payee.startswith("NEFT"):
            return f"Update! INR {amt:,.2f} deposited in HDFC Bank A/c XX4821 on {d(day,'dMonY').upper()} for {payee}. Avl bal INR {bal:,.2f}. Cheque deposits in A/C are subject to clearing"
        if refund:
            return f"Refund of Rs.{amt:.2f} credited to HDFC Bank A/c XX4821 from {payee} on {d(day,'dmy-')}. UPI Ref {r}."
        return f"Received Rs.{amt:.2f} in your HDFC Bank A/c XX4821 from {payee} on {d(day,'dmy-')}. UPI Ref {r}."
    if via == "icici":
        if payee == "CASHBACK":
            return f"Dear Customer, cashback of Rs {amt:.2f} has been credited to your ICICI Bank Acct XX314 on {d(day,'dMonY')}."
        if payee.startswith("NEFT"):
            return f"Dear Customer, Acct XX314 is credited with Rs {amt:,.2f} on {d(day,'dMonY')} from {payee}. Ref {r}."
        return f"Dear Customer, Acct XX314 is credited with Rs {amt:.2f} on {d(day,'dMonY')} from {payee}. UPI:{r}."
    if via == "sbi":
        return f"Dear SBI User, your A/c X5562-credited by Rs.{amt:g} on {d(day,'sbi')} transfer from {payee} Ref No {r} -SBI"
    raise ValueError(via)


def card_spend(card, day, amt, payee, owed_after):
    avl = LIMIT[card] - owed_after
    if card == "millennia":
        return f"Spent Rs.{amt:.2f} On HDFC Bank Card 9031 At {payee} On {d(day,'iso')}:19:05:12 Not You? Call 18002586161/SMS BLOCK CC 9031 to 7308080808"
    if card == "amazon":
        return f"INR {amt:,.2f} spent using ICICI Bank Card XX2207 on {d(day,'dMonY')} on {payee}. Avl Limit: INR {avl:,.2f}. If not you, call 1800 2662/SMS BLOCK 2207 to 9215676766"
    if card == "sbicb":
        return f"Rs.{amt:.2f} spent on your SBI Credit Card ending 6645 at {payee} on {d(day,'dmy-')}. Trxn. not done by you? Report at https://sbicard.com/Dispute"
    if card == "flipkart":
        return f"INR {amt:,.2f} spent on Axis Bank Card no. XX1188 at {payee} on {d(day,'dmy-')} 13:22:11 IST. Avl Limit: INR {avl:,.2f}. Not you? SMS BLOCK 1188 to 919951860002"


def card_credit(card, day, amt, owed_after, payee=None, payment=True):
    avl = LIMIT[card] - owed_after
    if not payment:  # refund on Axis
        return f"INR {amt:,.2f} refunded to Axis Bank Card no. XX1188 by {payee} on {d(day,'dmy-')}. Avl Limit: INR {avl:,.2f}."
    if card == "millennia":
        return f"Payment of Rs {amt:,.2f} received towards your HDFC Bank Credit Card ending 9031 on {d(day,'dmyyyy')}. Thank you."
    if card == "amazon":
        return f"Dear Customer, Payment of INR {amt:,.2f} has been received towards your ICICI Bank Credit Card XX2207 on {d(day,'dMonY')}. Avl Limit: INR {avl:,.2f}."
    if card == "sbicb":
        return f"We have received payment of Rs.{amt:,.2f} towards your SBI Credit Card ending 6645 on {d(day,'dmy-')}. Thank you."


def apply_expected(e):
    v, a, k = e["via"], e["amt"], e["kind"]
    out = k in ("spend", "lend", "invest", "cardpay", "xfer", "atm")
    if v == "?":
        exp["unattributed_out" if out else "unattributed_in"] += a
    elif v in CARDS:
        exp[v] += a if out else -a
    else:
        acct = "hdfc" if v == "hdfc_dc" else v
        exp[acct] += -a if out else a
    if k in ("cardpay", "xfer", "atm"):
        t = e["to"]
        exp[t] += -a if t in CARDS else a


def record(e, day):
    """What Arjun's phone / Arjun does for one event. Returns what the app answered."""
    v, a = e["via"], e["amt"]
    answers = []
    if v in ("?", "cash"):
        direction = "debit" if e["kind"] in ("spend", "lend") else "credit"
        s, r = joy.post("/api/ingest/transactions/create", {"occurred_on": d(e["day"], "iso"), "direction": direction,
                                                            "amount_paise": a * 100, "merchant": e["what"], "category": e["app_cat"]})
        answers.append(("manual", s, r))
        return answers
    k = e["kind"]
    if k in ("spend", "invest"):
        text = card_spend(v, day, a, e["payee"], exp[v]) if v in CARDS else bank_debit(v, day, a, e["payee"])
        answers.append(("sms", text, *hook(text)))
    elif k in ("income", "reimb", "cashback", "lend_back"):
        answers.append(("sms", t := bank_credit(v, day, a, e["payee"], bal=exp.get(v)), *hook(t)))
    elif k == "refund":
        t = card_credit(v, day, a, exp[v], payee=e["payee"], payment=False) if v in CARDS else bank_credit(v, day, a, e["payee"], refund=True)
        answers.append(("sms", t, *hook(t)))
    elif k == "atm":
        t = f"Rs.{a:,.2f} withdrawn from HDFC Bank A/c XX4821 at ATM ANDHERI WEST on {d(day,'dmy-')}. Not you? Call 18002586161"
        answers.append(("sms", t, *hook(t)))
    elif k == "xfer":
        to = e["to"]
        t1 = bank_debit(v, day, a, "ARJUN SINGH")
        t2 = bank_credit(to, day, a, "ARJUN SINGH")
        answers.append(("sms", t1, *hook(t1)))
        answers.append(("sms", t2, *hook(t2)))
    elif k == "cardpay":
        style, to = e["style"], e["to"]
        r = next(ref)
        if style == "netbanking":
            name = {"millennia": "HDFC Bank Credit Card XX9031", "amazon": "ICICI Bank Credit Card XX2207"}[to]
            t1 = f"Rs.{a:,.2f} debited from a/c **4821 on {d(day,'dmy-')} towards payment of {name}. Ref {r}. Not you? Call 18002586161"
        elif style == "cred":
            t1 = bank_debit("hdfc", day, a, "CRED CLUB")
        else:
            t1 = bank_debit("hdfc", day, a, "SBI CARDS AND PAYMENT SERVICES")
        t2 = card_credit(to, day, a, exp[to])
        answers.append(("sms", t1, *hook(t1)))
        answers.append(("sms", t2, *hook(t2)))
    return answers


def snapshot(day, extra=()):
    out = {}
    for name, path in [("accounts", "/api/account/list"), ("cards", "/api/card/get_all_cards"), ("dashboard", "/api/dashboard/summary"),
                       ("spend", "/api/ingest/summary?months=1"), ("reconcile", "/api/ingest/reconcile"), ("transfers", "/api/moves/transfers"),
                       ("brief", "/api/brief"), ("bills", "/api/bills"), ("checkin", "/api/checkin"), ("insights", "/api/dashboard/insights"),
                       ("unrecognized", "/api/ingest/unrecognized"), ("review_june", "/api/review/month?month=2026-06"),
                       ("analytics", "/api/dashboard/analytics"), ("coming", "/api/coming-up"), ("surplus", "/api/plan/surplus"),
                       ("forecast", "/api/plan/forecast"), ("payees", "/api/ingest/payees"), *extra]:
        out[name] = joy.get(path)
    out["expected"] = dict(exp)
    checkpoints[day] = out


def extras(day):
    """The human mess: things a real person does that are not in the bank's texts."""
    log = []
    if day == 8:
        # Typo, then "actually that was 350, not 530".
        s, r = joy.post("/api/ingest/transactions/create", {"occurred_on": "2026-06-08", "direction": "debit", "amount_paise": 53000, "merchant": "Swiggy dinner (typo)", "category": "food"})
        log.append(("typo 530 entered", s, r))
        s2, r2 = joy.post("/api/ingest/transactions/update", {"txn_id": r["txn_id"], "category": "food", "amount_paise": 35000})
        log.append(("try to fix amount via update", s2, r2))
        s3, r3 = joy.post("/api/ingest/transactions/delete", {"txn_id": r["txn_id"]})
        log.append(("delete the typo instead", s3, r3))
    if day == 13:
        # Phone forwards the group-dinner SMS twice.
        last = [x for x in open(joy.LOG) if "MAINLAND CHINA" in x and '"m": "SMS"' in x][-1]
        t = json.loads(last)["text"]
        log.append(("same SMS forwarded twice", *hook(t)))
    if day == 19:
        pass  # handled in run(): manual entry first, SMS arrives two hours later
    if day == 21:
        # "I think I added that petrol expense twice": he types the Shell refuel in by hand although the SMS already came.
        s, r = joy.post("/api/ingest/transactions/create", {"occurred_on": "2026-06-21", "direction": "debit", "amount_paise": 200000, "merchant": "Shell petrol", "category": "fuel"})
        log.append(("petrol typed in by hand after the SMS", s, r))
        log.append(("txns on 21 Jun", *joy.get("/api/ingest/transactions?month=2026-06")))
    if day == 30:
        # Counts his wallet and types the real figure in.
        s, accts = joy.get("/api/account/list")
        log.append(("cash before count", [a for a in accts if a["kind"] == "cash"]))
        s, r = joy.post("/api/account/update_balance", {"account_id": A["cash"], "balance_paise": exp["cash"] * 100})
        log.append(("cash set to counted figure", s, r))
    return log


def run():
    pending_late = collections.defaultdict(list)
    for day in range(1, 31):
        joy.set_today(f"2026-06-{day:02d}")
        for e in pending_late.pop(day, []):
            results.append({"day": day, "e": e, "late": True, "app": record(e, day)})
        for e in [x for x in E if x["day"] == day]:
            if e.get("late"):
                pending_late[e["late"]].append(e)
                apply_expected(e)
                continue
            if day == 19 and e.get("payee") == "AMARON BATTERY POINT":
                s, r = joy.post("/api/ingest/transactions/create", {"occurred_on": "2026-06-19", "direction": "debit", "amount_paise": 185000, "merchant": "Car battery", "category": "transport"})
                results.append({"day": day, "manual_first": True, "app": [("manual", s, r)]})
            apply_expected(e) if e["kind"] not in ("spend", "invest") and e["via"] in CARDS else None
            if e["via"] in CARDS and e["kind"] in ("spend", "invest"):
                apply_expected(e)
                results.append({"day": day, "e": e, "app": record(e, day)})
            elif e["via"] in CARDS:
                results.append({"day": day, "e": e, "app": record(e, day)})
            else:
                # bank / cash / unknown: the SMS's Avl bal (salary) needs the balance after it
                apply_expected(e)
                results.append({"day": day, "e": e, "app": record(e, day)})
        x = extras(day)
        if x:
            results.append({"day": day, "extras": x})
        if day in (1, 7, 14, 20, 25, 30):
            extra = []
            if day == 20:
                extra = [("afford_15k_trip", None)]
            snapshot(day)
            if day == 20:
                checkpoints[20]["afford_15k_now"] = joy.post("/api/plan/afford", {"amount_paise": 1500000, "pay": "now"})
        print(f"day {day:2d}: done; expected hdfc={exp['hdfc']} icici={exp['icici']} sbi={exp['sbi']} cash={exp['cash']}")
    json.dump({"results": results, "checkpoints": checkpoints, "expected_final": exp}, open("replay_out.json", "w"), indent=1, default=str)


if __name__ == "__main__":
    run()
