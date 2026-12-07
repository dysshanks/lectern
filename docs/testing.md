---
status: draft
phase: 0
updated: 2026-12-07
evidence: none
---

# Testing and measurement

Five layers, deliberately separate. Each answers a different question and none
replaces another:

| Layer | Tool | Question answered |
| --- | --- | --- |
| Unit | `cargo test` | Does this function do what its contract says? |
| Property | `proptest` | Does it hold for inputs nobody wrote by hand? |
| Formal | Lean 4 | Is the algorithm correct under stated assumptions? |
| Policy lint | `policy-lint`, `clippy` | Is this a banned shortcut, and does the message say why? |
| Fuzz | `cargo-fuzz` | Does hostile input break it? |
| Load / benchmark | k6, `criterion` | What does it actually cost on this hardware? |

---

## 1. Unit and integration

- Naming: `tests/<area>_<behaviour>.rs`; test names state the behaviour, not the
  function name.
- Every hot query gets an integration test against a real migrated SQLite file, not
  an in-memory substitute, because page sizes, WAL and pragmas are part of the thing
  under test.
- Any test touching time, randomness, filesystem layout or the network takes those as
  injected parameters. No `sleep`-based synchronisation.
- Tests that need fixtures generate them deterministically from a seed committed in
  the test.

### Required cases by area

**Database**
- Indexed search equals a reference linear scan over the same data.
- Concurrent readers during a write commit.
- Recovery after an interrupted write (kill between prepare and commit).
- WAL checkpoint behaviour with a long-running read open.
- Pagination across insertions and deletions between pages (cursor stability).
- Foreign-key and uniqueness constraints reject the documented bad states.

**Storage**
- Path traversal rejected (`..`, absolute paths, symlinks, encoded separators).
- Checksum mismatch detected on read and on publish.
- Publication interruption leaves no visible half-state.
- Registry with two volumes resolves correctly and survives a volume going offline.

**HTTP**
- Range matrix: `0-`, `0-0`, `-500`, middle ranges, `start=end`, EOF boundary,
  unsatisfiable (expect `416` + `Content-Range: bytes */len`), oversized ranges.
- Concurrent reads of the same PDF.
- Client abort mid-stream releases the handle and the concurrency permit.
- Rate limiting and queue rejection return documented status codes.

**Security**
- Unpublished, quarantined and deleted documents return `404` (not `403` — do not
  confirm existence).
- Admin routes reject unauthenticated and incorrectly authenticated requests.
- Upload of malformed PDFs and oversized bodies fails cleanly.

---

## 2. Property tests

| Property | Module |
| --- | --- |
| Keyset pagination over a random ordered set yields each element exactly once, in order | `lectern-database` |
| Cursor encode/decode round-trips for arbitrary keys | `lectern-database` |
| Page size is never exceeded regardless of requested limit | `lectern-api` |
| Range header parsing yields a range within the file or a rejection | `lectern-api` |
| Storage key generation never collides across arbitrary names | `lectern-storage` |
| Cache capacity never exceeds its configured bound | `lectern-core` |
| Publication state machine never transitions from `quarantined` to `published` | `lectern-worker` |

---

## 3. Cross-language conformance (`V-3`)

Lean proves properties about a *specification*; it does not prove the Rust code
matches it. Close that gap mechanically:

1. The Lean project exports a small executable conformance driver (`formal/Main.lean`)
   that emits JSON vectors: input, expected output.
2. Vectors are committed under `conformance/`.
3. `crates/lectern-database/tests/conformance.rs` loads each vector, runs the real
   implementation and diffs the result.
4. Regenerating vectors is a documented command and the diff is reviewed — a silent
   change to expectations is a bug.

At minimum: ordered index lookup, prefix matching, keyset pagination progression,
cache eviction order.

---

## 4. Fuzzing

- Targets: upload body handling, PDF structure validation, metadata extraction,
  range header parser, cursor decoding.
- Implemented targets live in `fuzz/fuzz_targets/`: `range_header.rs`, `cursor.rs`,
  `storage_key.rs`. They assert the documented invariants (range inside the file, no panic
  on cursor decode, accepted key is a single safe component).
- **No campaign has been run**: `cargo-fuzz` is not installed in this environment and no
  corpus is committed. Treat the targets as prepared work, not as coverage.
- Every discovered crash becomes a committed regression case before the fix.
- Fuzz runs are time-boxed in CI (smoke) and longer locally (campaigns recorded in
  `docs/security.md`).

---

## 5. Benchmark record protocol

Every performance claim in any document must point at a record with these fields:

```markdown
---
status: accepted
phase: 8
updated: 2026-12-07
evidence: none
---

# BENCH-<area>-<NNN> — <what is compared>

## Environment
CPU / RAM / storage device / filesystem / kernel / VM vCPU & RAM
Network path and measured link capacity (from docs/network.md)
Compiler version, profile, feature flags, RUSTFLAGS
SQLite version and pragmas (if relevant)

## Dataset
Generator, seed, document count, size distribution, title/author distribution
Filesystem and page-cache state (cold / warm), and how cold was achieved

## Method
Exact command, repetitions, warm-up, what is measured at which point in the request

## Results
| Variant | p50 | p95 | p99 | throughput | peak RSS | CPU | errors |
(median of N runs; note variance)

## Interpretation
What this supports, what it does not, the conditions under which it would flip.
```

Rules:

- Three runs minimum; report median and flag variance above 10%.
- Cold-cache runs state how the cache was dropped and that the drop itself was
  measured not to dominate.
- Never compare numbers collected on different hardware, datasets or cache states
  without labelling them incomparable.

---

## 6. Datasets

Committed generators, not committed blobs (PDFs are large; `C-1` applies to the host,
not the repo).

| Dataset | Size | Shape | Used for |
| --- | --- | --- | --- |
| `tiny` | 50 docs | hand-written edge cases | unit, integration |
| `uniform-1k` | 1,000 | uniformly distributed titles/authors | correctness at realistic scale |
| `uniform-10k` | 10,000 | upper bound of `C-6` | DB and page-cache scale |
| `clustered-10k` | 10,000 | heavy author/category clustering, popular-title skew | search and cache realism |
| `pdf-200mb` | 1 doc | real 200 MB PDF | transfer benchmarks (`C-7`) |

Document why `clustered-10k` exists: uniform data flatters indexes and hides cache
thrash. Both are required.

---

## 7. Load tests

Levels: **25, 50, 100, 250, 500** concurrent simulated users. Stop increasing when
the bottleneck is unambiguous and documented — do not test to 500 for the sake of the
number.

Scenarios:

1. `catalogue-browse` — listing + pagination, no PDF bytes.
2. `search` — mixed query types.
3. `read-pdf-range` — realistic PDF.js pattern: initial ranges, then scattered page
   ranges, then abort.
4. `mixed` — 80 % catalogue, 20 % PDF, which is the expected real shape.
5. `worker-active` — scenario 4 with the worker processing uploads (`N-7`).

Record per scenario: p50/p95/p99, request rate, error rate, peak RSS, CPU, bytes out,
and the achieved fraction of measured link capacity.

### Link ceiling sanity check

Do not present application throughput without the corresponding ceiling:

| Uplink | Theoretical | Planning figure (≈70–80 %) |
| --- | --- | --- |
| 50 Mbps | 6.25 MB/s | ~4.7 MB/s |
| 100 Mbps | 12.5 MB/s | ~9.4 MB/s |
| 200 Mbps | 25 MB/s | ~19 MB/s |
| 500 Mbps | 62.5 MB/s | ~47 MB/s |
| 1 Gbps | 125 MB/s | ~94 MB/s |

The tunnel is measured, not assumed: `docs/network.md` records the observed
throughput through Tailscale Funnel before any conclusion about the server is drawn.

---

## 8. Policy lints are tests

A banned shortcut is not a review preference. `docs/lint-policy.md` defines rules with
IDs, each printing its reason and a corrected example; `scripts/lint.sh` fails the build
on any finding, and Phase 2 adds `tests/policy.rs` so the same gate runs inside
`cargo test`.

Three lines, in order of authority: deny-by-default compiler lints, `clippy.toml`
`disallowed-*` entries with a `reason`, then `tools/policy-lint` for project rules the
compiler cannot express (L001–L013: unsafe, panics on the request path, whole-file
reads, unbounded spawns, `OFFSET`, SQL by `format!`, process spawning, leaks, stdout
logging, blocking calls on async workers).

Rules for the gate itself:

- No warning tier. Every finding fails.
- An exception requires `// policy-allow: LNNN reason="..."`; a suppression without a
  reason is its own error, so exceptions stay visible and reviewed.
- `scripts/lint-selftest.sh` asserts that every declared rule still fires on a bad
  fixture and that the good fixture passes. A linter whose rules silently stop
  matching is worse than none, because it is believed.

## 9. What "passing" means

- Unit/property/conformance: zero failures, no skipped tests without a linked issue.
- Lean: builds, no unapproved `sorry`.
- Fuzz: no new crashes in the time-box; corpus clean.
- Load: meets the numeric budget in `docs/performance-budget.md`, error rate near
  zero, and no resource grows without bound during the run.
- Policy lint: zero findings, self-test green, no undocumented suppressions.
- Any check that could not run is reported as **not run**, never as passing.
