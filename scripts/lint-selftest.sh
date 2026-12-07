#!/usr/bin/env bash
# Proves the lint gate still works. A linter nobody tests rots silently:
# it can stop matching, stop firing, or lose a rule without anyone noticing.
#
#   bad.rs   must fail, and must report every rule declared in --list
#   good.rs  must pass
#
# CI runs this before scripts/lint.sh.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

build_dir="tools/.build"
mkdir -p "$build_dir"
rustc --edition 2021 -O tools/policy-lint/main.rs -o "$build_dir/policy-lint"
bin="$build_dir/policy-lint"

fail=0

echo "== bad fixture must fail =="
if "$bin" tools/policy-lint/fixtures/bad.rs >/dev/null 2>&1; then
  echo "FAIL: bad.rs passed the gate"
  fail=1
else
  echo "ok: bad.rs rejected"
fi

echo "== good fixture must pass =="
if "$bin" tools/policy-lint/fixtures/good.rs >/dev/null 2>&1; then
  echo "ok: good.rs accepted"
else
  echo "FAIL: good.rs was flagged"
  "$bin" tools/policy-lint/fixtures/good.rs || true
  fail=1
fi

echo "== every declared rule must fire on bad.rs =="
reported="$("$bin" tools/policy-lint/fixtures/bad.rs 2>/dev/null | sed -n 's/^error\[\(L[0-9]*\)\].*/\1/p' | sort -u || true)"
declared="$("$bin" --list | sed -n 's/^| \(L[0-9]*\) |.*/\1/p' | sort -u)"
missing="$(comm -23 <(printf '%s\n' "$declared") <(printf '%s\n' "$reported"))"
if [ -n "$missing" ]; then
  echo "FAIL: rules with no fixture coverage:"
  printf '  %s\n' $missing
  fail=1
else
  echo "ok: all $(printf '%s\n' "$declared" | wc -l | tr -d ' ') rules exercised"
fi

echo "== suppression without reason must fail =="
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
printf '%s\n' \
  '// policy-allow: L004' \
  'fn f() -> u8 { let v: Option<u8> = None; v.unwrap() }' > "$tmp/a.rs"
if "$bin" "$tmp/a.rs" >/dev/null 2>&1; then
  echo "FAIL: undocumented suppression was accepted"
  fail=1
else
  echo "ok: undocumented suppression rejected"
fi

printf '%s\n' \
  '// policy-allow: L004 reason="startup path; process exits immediately"' \
  'fn f() -> u8 { let v: Option<u8> = None; v.unwrap() }' > "$tmp/b.rs"
if "$bin" "$tmp/b.rs" >/dev/null 2>&1; then
  echo "ok: documented suppression accepted"
else
  echo "FAIL: documented suppression was rejected"
  "$bin" "$tmp/b.rs" || true
  fail=1
fi

if [ "$fail" -ne 0 ]; then
  echo "lint self-test: FAILED"
  exit 1
fi
echo "lint self-test: clean"
