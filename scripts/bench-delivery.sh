#!/usr/bin/env bash
# Measures published-PDF delivery on loopback. Produces the numbers for
# docs/benchmarks/results/BENCH-pdf-001.md.
#
#   SIZE_MB=200 ITERATIONS=3 bash scripts/bench-delivery.sh
#
# This is a local server-cost measurement, not a statement about the public tunnel or the
# target VM. It uses a generated file (zeros), so it measures the transfer path, not PDF
# decoding. The fixture writes the file row directly; it is a benchmark harness, not the
# upload path.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

size_mb="${SIZE_MB:-200}"
iterations="${ITERATIONS:-3}"
range_bytes=$((1024 * 1024))
concurrencies=(1 10 50)
port="${PORT:-18080}"
work="$(mktemp -d)"
pid=""

cleanup() {
  if [ -n "$pid" ]; then kill "$pid" 2>/dev/null || true; fi
  rm -rf "$work"
}
trap cleanup EXIT

export LECTERN_DB="$work/db.sqlite"
export LECTERN_STORAGE_ROOT="$work"
export LECTERN_BIND="127.0.0.1:$port"
export LECTERN_STATIC_DIR="$root/web/dist"
export LECTERN_ADMIN_TOKEN="benchmark-not-used-0001"

echo "== build ==" >&2
cargo build --release -p lectern-cli >/dev/null
bin="$root/target/release/lectern"

"$bin" migrate >/dev/null
"$bin" seed --books 1 >/dev/null

pdf="$work/bench.pdf"
{
  printf '%%PDF-1.5\n'
  head -c $((size_mb * 1024 * 1024)) /dev/zero
  printf '\n%%EOF\n'
} > "$pdf"
size=$(stat -c%s "$pdf")
sha=$(sha256sum "$pdf" | cut -d' ' -f1)
key="bench_delivery"
mkdir -p "$work/published"
mv "$pdf" "$work/published/$key"
sqlite3 "$work/db.sqlite" <<SQL
UPDATE files SET storage_key = '$key', volume = 'primary', sha256 = '$sha',
                 bytes = $size, state = 'published'
 WHERE book_id = (SELECT id FROM books ORDER BY id LIMIT 1);
SQL

"$bin" server >"$work/server.log" 2>&1 &
pid=$!
url="http://127.0.0.1:$port/api/files/1"
for _ in $(seq 1 100); do
  if curl -fsS "http://127.0.0.1:$port/readyz" >/dev/null 2>&1; then break; fi
  sleep 0.1
done
curl -fsS "http://127.0.0.1:$port/readyz" >/dev/null

rss() { awk '/VmHWM/ {print $2}' "/proc/$pid/status"; }
rss_start=$(rss)

pct() { # file, percentile -> milliseconds
  sort -n "$1" | awk -v p="$2" '{v[NR]=$1} END {
    if (NR == 0) exit 1;
    i = int(NR * p / 100); if (i < 1) i = 1; if (i > NR) i = NR;
    printf "%.2f", v[i] * 1000
  }'
}

echo "== range requests: 1 MiB, $iterations rounds ==" >&2
for round in $(seq 1 "$iterations"); do
  for c in "${concurrencies[@]}"; do
    pids=()
    for _ in $(seq 1 "$c"); do
      curl -sS --max-time 120 -o /dev/null -r "0-$((range_bytes - 1))" \
        -w '%{time_starttransfer} %{speed_download}\n' "$url" >> "$work/c$c.$round" &
      pids+=("$!")
    done
    # Wait for the curls only; a bare `wait` would also wait for the server process.
    for child in "${pids[@]}"; do wait "$child"; done
  done
done

echo "== full file: single stream, $iterations runs ==" >&2
for _ in $(seq 1 "$iterations"); do
  curl -sS --max-time 120 -o /dev/null -w '%{time_total} %{speed_download}\n' "$url" >> "$work/full"
done

rss_after_range=$(rss)

echo "== full file: 10 concurrent ==" >&2
pids=()
for _ in $(seq 1 10); do
  curl -sS --max-time 120 -o /dev/null -w '%{time_total} %{speed_download}\n' "$url" >> "$work/full10" &
  pids+=("$!")
done
for child in "${pids[@]}"; do wait "$child"; done
rss_peak=$(rss)

echo
echo "### Range requests (1 MiB each, $iterations rounds)"
echo
echo "| Concurrent | Requests | TTFB p50 ms | TTFB p95 ms | TTFB p99 ms | Mean MB/s |"
echo "| --- | --- | --- | --- | --- | --- |"
for c in "${concurrencies[@]}"; do
  cat "$work"/c$c.* > "$work/all$c"
  n=$(wc -l < "$work/all$c")
  p50=$(pct "$work/all$c" 50)
  p95=$(pct "$work/all$c" 95)
  p99=$(pct "$work/all$c" 99)
  mean=$(awk '{s += $2} END {printf "%.1f", s / NR / 1048576}' "$work/all$c")
  echo "| $c | $n | $p50 | $p95 | $p99 | $mean |"
done

echo
echo "### Full document ($size bytes)"
echo
echo "| Scenario | Runs | Median time s | Mean MB/s |"
echo "| --- | --- | --- | --- |"
median=$(sort -n "$work/full" | awk '{v[NR]=$1} END {printf "%.3f", v[int((NR + 1) / 2)]}')
mean=$(awk '{s += $2} END {printf "%.1f", s / NR / 1048576}' "$work/full")
echo "| single stream | $(wc -l < "$work/full") | $median | $mean |"
median=$(sort -n "$work/full10" | awk '{v[NR]=$1} END {printf "%.3f", v[int((NR + 1) / 2)]}')
mean=$(awk '{s += $2} END {printf "%.1f", s / NR / 1048576}' "$work/full10")
echo "| 10 concurrent | $(wc -l < "$work/full10") | $median | $mean |"

echo
echo "### Process"
echo
echo "| Point | VmHWM KiB |"
echo "| --- | --- |"
echo "| after startup | $rss_start |"
echo "| after range runs | $rss_after_range |"
echo "| peak after 10 full downloads | $rss_peak |"
