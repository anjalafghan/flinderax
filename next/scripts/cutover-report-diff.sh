#!/usr/bin/env bash
# Compare the cutover import's report, as `fly logs` printed it on the cutover boot, with a report
# from importing the same frozen /data/joy-app.db here (preflight F-C4: the verification compares
# import reports, never live table counts, which change on first use).
#
#   bash next/scripts/cutover-report-diff.sh logs/cutover/deploy-logs.txt logs/cutover/verify/local-report.txt
#
# Both files may hold anything else around the report (fly's log prefixes, other log lines). The
# compared part runs from the "table old new" header to the "Notes" heading: the per-table old and
# new counts, the archived and pending counts, the repairs and the integrity lines. Archive file
# paths are blanked (their names carry the day). Prints counts only. Exit 0 when the two agree and
# no table says MISMATCH; 1 when they differ; 2 when a report is missing.
set -euo pipefail
# shellcheck source=cutover-lib.sh
source "$(dirname "$0")/cutover-lib.sh"
PROD="${1:?usage: cutover-report-diff.sh <fly log with the cutover report> <local import report>}"
LOCAL="${2:?usage: cutover-report-diff.sh <fly log with the cutover report> <local import report>}"

# The report block of one file, normalised: fly's prefix, colour codes and Fly's own lines gone
# (cutover-lib.sh), runs of spaces made one, archive paths blanked. The last report in the file wins
# (a crash-looped boot may have printed none, or an earlier failed one).
extract() {
  fly_log_clean "$1" | awk '
    /^ *table +old +new *$/ { n++; delete block; i = 0; on = 1 }
    on && /^ *Notes *$/ { on = 0; last = n; for (k = 1; k <= i; k++) keep[n, k] = block[k]; count[n] = i }
    on { block[++i] = $0 }
    END { for (k = 1; k <= count[last]; k++) print keep[last, k] }
  ' | sed -E 's/[[:space:]]+/ /g; s/^ //; s/ $//; s/ (archived to|recorded in) .*$/ \1 <file>/' | grep -v '^$' || true
}

P="$(extract "$PROD")"
L="$(extract "$LOCAL")"
[[ -n "$P" ]] || { echo "no import report found in $PROD (look for 'cutover import' lines: did the import run?)" >&2; exit 2; }
[[ -n "$L" ]] || { echo "no import report found in $LOCAL" >&2; exit 2; }

tables() { awk '/^table old new$/ { on = 1; next } on && NF == 0 { exit } on && /^Removed features/ { exit } on' <<<"$1"; }
echo "production report: $(tables "$P" | wc -l | tr -d ' ') tables, $(grep -c 'MISMATCH' <<<"$P" || true) with old != new"
echo "local report:      $(tables "$L" | wc -l | tr -d ' ') tables, $(grep -c 'MISMATCH' <<<"$L" || true) with old != new"

status=0
if grep -q 'MISMATCH' <<<"$P"; then
  echo "the production import reported a table whose new count differs from its old count:"
  grep 'MISMATCH' <<<"$P" | awk '{ print "  " $1 }'
  status=1
fi
if [[ "$P" != "$L" ]]; then
  echo "the two reports differ (lines only in production '<', only local '>'):"
  diff <(echo "$P") <(echo "$L") | grep -E '^[<>]' | sed 's/^/  /' || true
  status=1
fi
if [[ $status -eq 0 ]]; then echo "the reports agree"; fi
exit $status
