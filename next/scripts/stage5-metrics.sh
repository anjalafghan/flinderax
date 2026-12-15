#!/usr/bin/env bash
# Size and speed numbers for the Stage 5 before/after report. One key=value per line.
#
#   bash next/scripts/stage5-metrics.sh <tree> [--url URL --token-cookie FILE]
#
# <tree> is a checkout root with src/ and web/ (the old app: the repo root; the rebuilt app: its next/
# folder). Counts use tracked files only; generated bindings and golden snapshots are left out, and
# for the repo root so is next/.
#   rust_lines, ts_lines   tracked *.rs and *.ts(x) lines
#   routes                 count of `.route("` in the tree's src/
#   bundle_bytes           sum of web/dist/**/*.js and *.css after the tree's web build (0 with no web/)
# With --url (a running server) and --token-cookie (a file holding the joy_session cookie value):
#   today_endpoints        the /api/ paths the home page requests (a headless browser run, comma list)
#   today_ms_p50, _p95     20 warm requests per endpoint, in milliseconds, over all of them
set -euo pipefail
TREE="${1:?usage: stage5-metrics.sh <tree> [--url URL --token-cookie FILE]}"
shift
URL=""
COOKIE_FILE=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --url) URL="${2:?}"; shift 2 ;;
    --token-cookie) COOKIE_FILE="${2:?}"; shift 2 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done
HERE="$(cd "$(dirname "$0")" && pwd)"
cd "$TREE"

tracked() { # tracked <extended regex> : the files to count, null separated
  git ls-files -z | { grep -zE "$1" || true; } \
    | { grep -zvE '(^|/)generated\.ts$|_golden\.json$|(^|/)golden/|^next/' || true; }
}
lines() { # lines <regex> : total lines of the matching tracked files
  tracked "$1" | xargs -0 cat 2>/dev/null | wc -l | tr -d ' '
}
echo "rust_lines=$(lines '\.rs$')"
echo "ts_lines=$(lines '\.tsx?$')"
echo "routes=$({ tracked '^src/.*\.rs$' | xargs -0 cat 2>/dev/null | grep -o '\.route("' || true; } | wc -l | tr -d ' ')"

bundle=0
if [[ -f web/package.json ]]; then
  bun run --cwd web build >/dev/null 2>&1 || { echo "web build failed" >&2; exit 1; }
  bundle="$(find web/dist \( -name '*.js' -o -name '*.css' \) -print0 | xargs -0 stat -f%z 2>/dev/null | awk '{s+=$1} END {print s+0}')"
fi
echo "bundle_bytes=$bundle"

[[ -n "$URL" ]] || exit 0
[[ -f "$COOKIE_FILE" ]] || { echo "--token-cookie needs a file" >&2; exit 2; }
COOKIE="$(tr -d '\n' < "$COOKIE_FILE")"

# The paths the home page asks for: open it in a headless browser signed in with the cookie.
# (run from the repo root, where playwright is installed)
endpoints="$(cd "$HERE/../.." && URL="$URL" COOKIE="$COOKIE" bun -e '
  import { chromium } from "@playwright/test";
  const b = await chromium.launch();
  const ctx = await b.newContext();
  await ctx.addCookies([{ name: "joy_session", value: process.env.COOKIE, url: process.env.URL }]);
  // The page treats a login as signed in by the harmless s_ id in localStorage (the cookie is the token).
  await ctx.addInitScript(() => localStorage.setItem("token", "s_metrics"));
  const page = await ctx.newPage();
  const seen = new Set();
  page.on("request", (r) => {
    const u = new URL(r.url());
    if (u.pathname.startsWith("/api/")) seen.add(u.pathname);
  });
  await page.goto(process.env.URL + "/", { waitUntil: "networkidle" });
  await b.close();
  console.log([...seen].sort().join(","));
')"
echo "today_endpoints=$endpoints"

times="$(mktemp)"
trap 'rm -f "$times"' EXIT
IFS=',' read -ra paths <<<"$endpoints"
for p in ${paths[@]+"${paths[@]}"}; do
  [[ -n "$p" ]] || continue
  curl -s -o /dev/null -b "joy_session=$COOKIE" "$URL$p" # warm up
  for _ in $(seq 20); do
    curl -s -o /dev/null -w '%{time_total}\n' -b "joy_session=$COOKIE" "$URL$p" >>"$times"
  done
done
sort -n "$times" | awk '{ a[NR] = $1 * 1000 }
  END { if (NR == 0) { print "today_ms_p50=0"; print "today_ms_p95=0"; exit }
        printf "today_ms_p50=%.0f\n", a[int((NR + 1) / 2)]
        i = int(NR * 0.95); if (i < 1) i = 1
        printf "today_ms_p95=%.0f\n", a[i] }'
