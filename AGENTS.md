# AGENTS.md — Lectern agent operating manual

> This file is the contract for every coding agent working in this repository.
> Read it in full before your first tool call. It defines *what* to build, *in what
> order*, *how each step is proven done*, and *where every artefact goes*.

**Project:** Lectern — a self-hosted public digital library with anonymous read
access, admin-only uploads, and a read-heavy PDF delivery workload.

**Stack:** Rust (Tokio · Hyper · Axum · Tower) · SQLite (WAL) · TypeScript + PDF.js
· Lean 4 · Debian + systemd · Tailscale Funnel.

**Current status: Phase 0 (research and architecture).** No application code exists.
Do not create crates, servers or schemas until the Phase 0 gate in
[docs/plan.md](docs/plan.md#phase-0--research-and-architecture-decisions) is signed off.

**Companion documents (read in this order):**

| Document | Why you need it |
| --- | --- |
| [docs/requirements.md](docs/requirements.md) | The requirement IDs (`P-`, `N-`, `S-`, `V-`, `O-`, `C-`) your work must trace to |
| [docs/plan.md](docs/plan.md) | Phases, task IDs, blocked-by edges, exit gates |
| [docs/testing.md](docs/testing.md) | Test layers, commands, benchmark protocol, evidence format |
| [docs/formal-verification.md](docs/formal-verification.md) | Lean 4 scope, `sorry` policy, cross-language conformance |
| [docs/adr/README.md](docs/adr/README.md) | The Phase 0 decision queue you must close |

---

## 1. Non-negotiable rules

These override convenience, speed and your own preferences. If a task appears to
require breaking one, stop and report — do not quietly reinterpret it.

1. **Memory safety is an architectural requirement.**
   Every application crate carries `#![forbid(unsafe_code)]`. No raw pointers, no
   transmutes, no manual allocation, no custom allocator. If a dependency needs
   `unsafe`, it must be justified in an ADR-style note and pass audit — that is a
   reviewable decision, not a detail.
   This is enforced mechanically, not by good intentions — see rule 11 and
   [docs/lint-policy.md](docs/lint-policy.md).
2. **No unmeasured performance claims.** "Faster" requires a record in
   `docs/benchmarks/results/` produced by the protocol in
   [docs/testing.md](docs/testing.md#5-benchmark-record-protocol). Theoretical
   complexity may be stated with its assumptions in
   [docs/formal-verification.md](docs/formal-verification.md); it is not a result.
3. **No new dependency without a recorded reason.** Add an entry to
   `docs/dependency-log.md` (create it with the first dependency) covering purpose,
   transitive count, `unsafe` usage, native code, maintenance, licence, and whether
   `std` can replace it.
4. **The PDF byte path never buffers whole documents.** No `Vec<u8>` of a PDF, no
   read-then-write of full files, no database transactions held open while a client
   streams. See `S-12`, `N-9`.
5. **Unsafe shortcuts are not the plan.** Do not reach for a custom B-tree, custom
   allocator, lock-free queue or direct SQLite internal-page access. Bypassing
   SQLite's public C API is forbidden in shipping code; it may only appear as a
   throwaway spike documented under `docs/spikes/`.
6. **Writes are serialised.** Exactly one write coordinator touches the database.
   Readers use read-only connections and short transactions.
7. **Anonymous means anonymous.** No account system, no cookies required to read.
   Administration is never reachable through the public entry point.
8. **Untrusted input is handled out of band.** PDF parsing happens in the worker
   process with size, time and memory limits — never in a public request handler.
9. **Proofs are not optional decoration.** Every Lean theorem added must compile in
   CI and contain no unapproved `sorry` (`V-1`, `V-2`).
10. **Scope discipline.** Do the phase you were assigned. Do not start the next
    phase's work, do not refactor unrelated code, do not add features that no
    requirement ID maps to.
11. **The lint gate is the contract, enforced by the build.** Unsafe code, panics on
    the request path, whole-file reads, unbounded spawns, `OFFSET` pagination, SQL
    built with `format!`, intentional leaks and blocking calls in async code are not
    review comments — they are `error[L0xx]` findings that fail `scripts/lint.sh` and
    CI before any test runs. Every finding prints the rule ID, the reason it exists,
    and the corrected pattern. `scripts/lint-selftest.sh` proves each rule still
    fires; keep it green or the gate is theatre.

---

## 2. Output contract — everything is markdown

All deliverables an agent produces as *knowledge* are markdown files in `docs/`.
Code and configuration are the only non-markdown output, plus generated benchmark
data (whose summary and interpretation must still be markdown).

### 2.1 Document locations

| Kind of output | Path | Created by |
| --- | --- | --- |
| Requirement changes | `docs/requirements.md` | any phase, via PR note |
| Lint rules and their rationale | `docs/lint-policy.md` | Phase 0 |
| Architecture | `docs/architecture.md` | Phase 2 |
| Database design and query plans | `docs/database.md` | Phase 3 |
| Formal methods | `docs/formal-verification.md` | Phase 4 |
| Frontend | `docs/frontend.md` | Phase 5 |
| PDF delivery | `docs/pdf-delivery.md` | Phase 6 |
| Administration and worker | `docs/administration.md` | Phase 7 |
| Performance results | `docs/performance.md` | Phase 8 |
| Security model and threat model | `docs/security.md` | Phase 0 and Phase 9 |
| Storage layout and volumes | `docs/storage.md` | Phase 0 |
| Deployment and runbook | `docs/deployment.md`, `docs/runbook.md` | Phase 1 |
| Backup and restore | `docs/backup-restore.md` | Phase 9 |
| Decisions | `docs/adr/NNNN-*.md` | Phase 0, then rarely |
| Phase exit gate records | `docs/gates/phase-N.md` | end of each phase |
| Benchmark records | `docs/benchmarks/results/<id>.md` | any performance work |
| Spikes (throwaway research) | `docs/spikes/<slug>.md` | Phase 0 only |
| Per-task work notes | `docs/plans/<task-id>.md` | when a task touches >3 files |

### 2.2 Front matter (required on every markdown file in `docs/`)

```yaml
---
status: draft | active | accepted | superseded
phase: 0
updated: 2026-12-07
evidence: docs/benchmarks/results/example.md   # or "none"; relative links only
---
```

`evidence: none` is a valid, honest value for design docs. A phase gate record
with `evidence: none` is invalid — gates require links to the artefacts that prove
the gate condition.

### 2.3 Writing rules

- Requirements are referred to by ID (`S-12`, `N-4`), never re-described loosely.
- Every number has a unit and a source (benchmark record, upstream doc, or
  "assumption — see ADR-0003"). No unexplained round numbers.
- Every benchmark claim names hardware, toolchain version, dataset and cache state.
- Mark unresolved things `TBD` with the task ID that resolves them. Silent gaps are
  worse than visible ones.
- Keep documents short enough to be read in one sitting. Split rather than sprawl.

---

## 3. Verification commands

These are the target commands. A command is only listed here once it works; when you
create one, add it in the same change and keep this section current.

```bash
# Workspace (exists from Phase 2)
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Safety and supply chain (from Phase 2)
cargo deny check
cargo audit

# Policy lint gate (no dependencies; runs before any test)
bash scripts/lint.sh
bash scripts/lint-selftest.sh

# Formal verification (from Phase 4)
cd formal && lake build

# Load (from Phase 8)
k6 run tests/load/catalogue.js
```

**Rules for verification:**

- Never report a check as passing unless you ran it in this session and saw it exit 0.
- Never pipe a checked command through `head`/`tail` without preserving its exit
  status (`set -o pipefail`).
- Never make a check pass by weakening an assertion, adding `#[ignore]`, adding an
  `allow` attribute, or deleting the failing test. Fix the cause or report the
  failure.
- If a required check cannot run in the current environment (no network, no Lean
  toolchain), say exactly that in your report. "Not run" is not "passed".

---

## 4. Per-task protocol

1. **Locate.** Find your task ID in [docs/plan.md](docs/plan.md). Read its
   acceptance criteria and every document it links. Do not infer scope.
2. **Check the gate.** Confirm the previous phase gate record exists and is
   `accepted`. If not, stop.
3. **Plan (only if warranted).** If the task touches more than three files or
   changes a public interface, write `docs/plans/<task-id>.md` with intent, files
   touched, risks and the verification you will run. Not required for small edits.
4. **Implement** the smallest change that satisfies the acceptance criteria.
5. **Verify** with the narrowest sufficient check; widen only when the change
   crosses a boundary (HTTP surface, storage layout, schema, concurrency limits).
6. **Record.** Update the owning document, add benchmark records for any perf work,
   and update `docs/requirements.md` status if you can now prove a requirement.
7. **Report.** State what changed, which commands ran with their result, what you
   did *not* verify, and which task IDs are now satisfied.

**Never** mark a phase gate accepted. Gates are signed by a human reviewer in
`docs/gates/phase-N.md`; an agent may fill the evidence rows and propose acceptance.

---

## 5. Phase map and hard gates

Full detail in [docs/plan.md](docs/plan.md). Summary:

| Phase | Produces | Exit gate (short form) | Gate record |
| --- | --- | --- | --- |
| 0 | ADRs, perf budget, schema draft, Lean target list | All five ADRs accepted with evidence | `gates/phase-0.md` |
| 1 | Debian VM, systemd, tunnel, firewall | Restart-safe service reachable publicly; no admin exposure | `gates/phase-1.md` |
| 2 | Axum server skeleton, limits, logging | Health + graceful shutdown + concurrency limits tested | `gates/phase-2.md` |
| 3 | Schema, WAL, read pool, writer queue, indexes | Query plans captured; keyset beats offset on measured data | `gates/phase-3.md` |
| 4 | Lean project + proofs + conformance harness | `lake build` clean, zero unapproved `sorry`, conformance green | `gates/phase-4.md` |
| 5 | Catalogue frontend | Browse, search, detail, authors, categories from real data | `gates/phase-5.md` |
| 6 | Range-based PDF delivery + reader | Range matrix passes; RSS bounded under concurrent reads | `gates/phase-6.md` |
| 7 | Admin auth, upload, worker pipeline | Unpublished files unreachable; pipeline recovers from crashes | `gates/phase-7.md` |
| 8 | Profile, tune, load test to 500 users | Results documented; bottleneck named with evidence | `gates/phase-8.md` |
| 9 | Audit, fuzz, backup drill, launch | All `docs/gates/release.md` rows pass | `gates/release.md` |

**A phase may not begin before the previous gate record exists.** Work that is
blocked on a decision waits for that ADR; it does not guess and proceed.

---

## 6. Prohibited actions

- Introducing `unsafe` in application code, or `#[allow(unsafe_code)]`.
- Accessing SQLite internals instead of its public API in shipping code.
- Holding a read transaction open across a long file stream (`S-13`).
- Parsing PDFs on the public request path (`S-6`).
- Caching whole PDFs or spawning unbounded tasks/connections (`S-8`).
- Adding a framework layer, ORM or SPA build system that no ADR approved.
- Rewriting working code for taste during a different task.
- Editing another phase's documents to "fix" them; open a note instead.
- Any destructive git operation (`reset --hard`, `push --force`) or deployment
  without an explicit human instruction.
- A `policy-allow:` comment without `reason=`, or used instead of fixing the cause.
- Silencing the gate with `#[allow(...)]`, `#[ignore]`, a `clippy.toml` exclusion or
  a directory skip.

---

## 7. When to stop and ask

Stop and report rather than guess when:

- A requirement is contradictory or has no ID to trace to.
- An ADR is undecided and the task depends on it.
- A benchmark contradicts a design assumption (for example, keyset pagination is
  not faster on the real dataset).
- A dependency would need `unsafe`, native code, or a licence review.
- The only way to pass a gate is to relax a safety or verification rule.

Report format: what you tried, what the evidence says, the options with trade-offs,
and what you need decided. Then wait.
