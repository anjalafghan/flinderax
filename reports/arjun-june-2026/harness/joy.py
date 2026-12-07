"""Tiny client for the local test server. Every call is logged to log.jsonl."""
import json, os, urllib.request, urllib.error, uuid

BASE = "http://localhost:3911"
RUN = "/private/tmp/claude-501/s/338793421908/scratchpad/run"
LOG = os.path.join(os.path.dirname(__file__), "log.jsonl")
TOKEN = None


def set_today(d):
    with open(os.path.join(RUN, "today"), "w") as f:
        f.write(d)


def call(method, path, body=None, key=None, quiet=False):
    data = None if body is None else json.dumps(body).encode()
    req = urllib.request.Request(BASE + path, data=data, method=method)
    req.add_header("Content-Type", "application/json")
    if TOKEN:
        req.add_header("Authorization", "Bearer " + TOKEN)
    if method == "POST":
        req.add_header("Idempotency-Key", key or str(uuid.uuid4()))
    try:
        with urllib.request.urlopen(req) as r:
            status, text = r.status, r.read().decode()
    except urllib.error.HTTPError as e:
        status, text = e.code, e.read().decode()
    try:
        out = json.loads(text) if text else None
    except ValueError:
        out = text
    with open(LOG, "a") as f:
        f.write(json.dumps({"m": method, "p": path, "b": body, "s": status, "r": out}) + "\n")
    if status >= 400 and not quiet:
        print(f"!! {method} {path} -> {status}: {text[:300]}")
    return status, out


get = lambda p, **k: call("GET", p, **k)
post = lambda p, b=None, **k: call("POST", p, b if b is not None else {}, **k)


def login(user="arjun", pw="arjun-pass-123"):
    global TOKEN
    s, r = post("/api/common/login", {"user_name": user, "user_password": pw})
    TOKEN = r["access_token"]
    return TOKEN


def rs(paise):
    return None if paise is None else paise / 100
