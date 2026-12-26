#!/usr/bin/env bash
# Test for stage5-metrics.sh: the counts on a small throw-away git tree.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

cd "$tmp"
git init -q .
mkdir -p src web/src
printf 'fn a() {}\n// two\n// three\n' > src/a.rs
printf 'pub fn r() {\n  Router::new().route("/x", get(x))\n  ;\n}\n' > src/b.rs
printf 'export const x = 1;\n' > web/src/x.ts
printf 'export const generated = 1;\nexport const more = 2;\n' > web/src/generated.ts
printf '{"a":1}\n{"b":2}\n' > web/src/thing_golden.json
git add -A >/dev/null
git -c user.email=t@t -c user.name=t commit -qm t

out="$(bash "$here/stage5-metrics.sh" "$tmp")"
fail=0
expect() {
  if ! grep -qx "$1" <<<"$out"; then
    echo "FAIL: expected line '$1' in:" >&2
    echo "$out" >&2
    fail=1
  fi
}
expect "rust_lines=7"   # 3 + 4
expect "routes=1"
expect "ts_lines=1"     # generated.ts is not counted
expect "bundle_bytes=0" # no web/package.json in the tree
[[ $fail == 0 ]] && echo "stage5-metrics-test: ok"
exit $fail
