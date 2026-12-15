# Shared by cutover-verify.sh and cutover-report-diff.sh (sourced, never run): reading the cutover
# boot's import report out of saved `fly logs` output. Tested against a real `fly logs` sample's
# line shape by cutover-scripts-test.sh (testdata/fly-logs-sample.txt, final review M-4).
#
# A `fly logs` line (flyctl colours it even into a file or a pipe):
#   ESC[2m2026-12-14T14:01:31ZESC[0m app[<machine>] ESC[32msinESC[0m [ESC[34minfoESC[0m]<message>
# Sources other than `app` (proxy, runner) are Fly's own lines and may land between the report's
# lines; they are dropped. Lines without the prefix (a local report) pass through unchanged.

# The messages of the app's own lines, colour codes and `\r` gone; other Fly sources dropped.
fly_log_clean() {
  local fly='^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9:.]+Z +'
  local tail=' +[a-z0-9]+ +\[[a-z]+\]'
  sed -E -e $'s/\x1b\\[[0-9;]*[A-Za-z]//g' -e 's/\r$//' \
    -e "/${fly}[a-z_-]+\\[[^]]*\\]${tail}/{/${fly}app\\[/!d;}" \
    -e "s/${fly}app\\[[^]]*\\]${tail} ?//" "$1"
}

# From a cleaned log: the fingerprint the entrypoint logged before copying, as two lines
# "<path> <sha256 or (none)>" for joy-app.db and joy-app.db-wal.
logged_fingerprint() {
  awk '/^cutover import: the old database before copying:/{on=1; next} on && /joy-app\.db(-wal)?$/ {print $NF, ($1=="(none)" ? "(none)" : $3); n++} on && n==2 {exit}' "$1"
}

# The "table old new" section ($2 = tables) or the repairs ($2 = repairs) of a cleaned report,
# whitespace squeezed. The last report in the file wins (a crash-looped boot may have printed an
# earlier, failed one).
report_section() {
  awk -v want="$2" '
    { gsub(/[ \t]+/, " "); sub(/^ /, ""); sub(/ $/, "") }
    (want == "tables" && $0 == "table old new") || (want == "repairs" && $0 == "Repairs (rows changed while copying)") { on = 1; n++; i = 0; next }
    on && ($0 == "" || /^(Removed features|Waiting for later|Repairs|Checks on the new|Notes)/) { on = 0; next }
    on { line[n, ++i] = $0; count[n] = i }
    END { for (k = 1; k <= count[n]; k++) print line[n, k] }
  ' "$1"
}
