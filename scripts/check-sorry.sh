#!/usr/bin/env bash
# Fails on any `sorry` in formal/ that is not justified in formal/sorry-allowlist.txt.
#
# Allowlist format, one entry per line:
#   <module>:<theorem> — <reason> — <task ID that removes it>
# Lines starting with # are comments. An entry must name the module and theorem so a
# reviewer can find it; a bare "sorry is fine here" is not an entry.
set -euo pipefail

cd "$(dirname "$0")/.."

allow_file="formal/sorry-allowlist.txt"
found="$(grep -rn --include='*.lean' -E '(^|[^A-Za-z0-9_])sorry([^A-Za-z0-9_]|$)' formal --exclude-dir=.lake || true)"

if [ -z "$found" ]; then
  echo "check-sorry: clean (no sorry in formal/)"
  exit 0
fi

entries=()
if [ -f "$allow_file" ]; then
  while IFS= read -r line; do
    [ -z "$line" ] && continue
    case "$line" in \#*) continue ;; esac
    entries+=("$line")
  done < "$allow_file"
fi

status=0
while IFS= read -r hit; do
  [ -z "$hit" ] && continue
  justified=0
  for entry in ${entries[@]+"${entries[@]}"}; do
    ident="${entry%% — *}"
    if [ -n "$ident" ] && [[ "$hit" == *"$ident"* ]]; then
      justified=1
      break
    fi
  done
  if [ "$justified" -eq 0 ]; then
    echo "check-sorry: unjustified: $hit" >&2
    status=1
  fi
done <<< "$found"

exit "$status"
