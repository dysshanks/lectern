#!/usr/bin/env bash
# The Lectern lint gate.
#
# Three lines of defence, in order of authority:
#   1. rustc/clippy deny-by-default lints (see docs/lint-policy.md)
#   2. clippy.toml disallowed-* entries, each with a written `reason`
#   3. policy-lint, the project rules clippy cannot know
#
# Run before every commit. CI runs this exact script, so "passes locally"
# and "passes in CI" mean the same thing.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

build_dir="tools/.build"
mkdir -p "$build_dir"
rustc --edition 2021 -O tools/policy-lint/main.rs -o "$build_dir/policy-lint"

echo "== policy lints =="
"$build_dir/policy-lint" "$@"

if [ -f Cargo.toml ]; then
  echo "== formatting =="
  cargo fmt --all --check
  echo "== clippy (deny warnings, deny disallowed) =="
  cargo clippy --workspace --all-targets --all-features -- -D warnings
fi

if [ -f formal/lakefile.toml ] && [ -f scripts/check-sorry.sh ]; then
  echo "== lean sorry audit =="
  bash scripts/check-sorry.sh
fi

echo "lint gate: clean"
