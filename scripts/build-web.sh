#!/usr/bin/env bash
# Compile the TypeScript sources into web/dist.
#
# The compiler is a pinned npm tarball unpacked into tools/.tooling, so the build needs no
# npm install, no lockfile drift and no network at build time.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

tsc="tools/.tooling/tsc5/package/bin/tsc"
if [ ! -f "$tsc" ]; then
  echo "web build: missing $tsc (see docs/frontend.md §build)" >&2
  exit 1
fi

node "$tsc" -p web/tsconfig.json
echo "web build: web/dist"
