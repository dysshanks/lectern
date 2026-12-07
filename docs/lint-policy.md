---
status: active
phase: 0
updated: 2026-12-07
evidence: none
---

# Lint policy — the rules are the contract

Enforced by `scripts/lint.sh` · Self-tested by `scripts/lint-selftest.sh` · Run in CI
before any test

"Don't write unsafe, slow or hacky code" is not a rule, it is a wish. This
document turns each of those wishes into a rule with an ID, a reason, and a
correct pattern. The machinery that enforces it prints exactly the text you find
here, at the line that broke it.

---

## 1. Three lines of defence

| Line | Mechanism | Catches | Authority |
| --- | --- | --- | --- |
| 1 | `rustc` + `clippy` deny-by-default per crate (`unsafe_code = "forbid"`, `clippy::all`, `clippy::pedantic`, `-D warnings`) | type-level and API-level mistakes, style that hides bugs | compiler |
| 2 | `clippy.toml` `disallowed-methods` with `reason` | named APIs we have decided not to use (`std::fs::read`, `transmute`, `Command::new`, `thread::sleep`) | compiler, with our message |
| 3 | `tools/policy-lint` (`L001`–`L013`) | shortcuts the compiler cannot see: whole-file reads, unbounded spawns, `OFFSET`, SQL by `format!`, intentional leaks | project gate |

Line 1 and 2 are free. Line 3 exists because the expensive mistakes in this
project are architectural, not syntactic.

**There is no warning tier.** A finding fails the gate. A warning is a suggestion,
and none of these are suggestions.

---

## 2. Rule catalogue

### L001 — unsafe block, function, impl or trait

*Scope:* all code.

**Why:** Lectern claims that no application code contains `unsafe`. One block
invalidates that claim and transfers the obligation to prove the absence of
undefined behaviour to every future reader of that file.

**Instead:**

```rust
#![forbid(unsafe_code)]           // crate root

fn checksum(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()      // safe wrapper, no raw pointers
}
```

If a crate genuinely needs `unsafe`, that is an architectural decision with an
ADR, a dependency log entry and an audit — not a block inside a handler.

### L002 — suppression attribute for unsafe code

*Scope:* all code. Pattern: `#[allow(unsafe_code)]`,
`#[allow(clippy::undocumented_unsafe_blocks)]`.

**Why:** suppressing the safety lint converts a build-time guarantee into a
comment that no tool reads.

**Instead:**

```rust
#![forbid(unsafe_code)]           // fix the cause, not the attribute
```

### L003 — `mem::transmute`-style reinterpretation

*Scope:* all code.

**Why:** the shortest path to undefined behaviour, and it breaks silently when a
type changes.

**Instead:**

```rust
let n = u32::from_le_bytes(header);   // explicit, checked, documented
let kind = Kind::try_from(raw)?;      // TryFrom instead of reinterpretation
```

### L004 — `unwrap()` or `expect()` on a fallible call

*Scope:* production code (tests, benches and examples are exempt).

**Why:** a panic in a handler becomes a 500 at best; it can also poison shared
locks, and under `panic = "abort"` it takes the process down for one bad row.

**Instead:**

```rust
let book = repo.find(id).await.ok_or(ApiError::NotFound(id))?;

let row = stmt
    .query_row((id,), map_row)
    .map_err(ApiError::Database)?;
```

If a call truly cannot fail, make that structural (`NonZeroU64`, a newtype with a
private constructor) instead of asserting it at runtime.

### L005 — `panic!`, `todo!`, `unimplemented!` in production code

*Scope:* production code.

**Why:** these turn an unimplemented edge case into a crashed request, and the
type signature lies about it.

**Instead:**

```rust
return Err(PublishError::NotValidated(book_id));  // caller maps it to 409

// or make the state unrepresentable:
enum Doc {
    Quarantined(PathBuf),
    Published(StorageKey),   // no "neither" variant exists
}
```

### L006 — whole-file read into memory

*Scope:* all code. Pattern: `fs::read(`, `fs::read_to_string(`.

**Why:** a 200 MB PDF times 25 concurrent readers is 5 GB of RSS for bytes that
only need to pass through. This is the fastest way to lose the memory budget and
the first thing the OS page cache already does better for us.

**Instead:**

```rust
let file = tokio::fs::File::open(path).await?;
let limited = file.take(max_bytes);       // bounded
let body = ReaderStream::new(limited);    // streamed, not buffered
```

### L007 — task or thread spawned outside a bounded set

*Scope:* all code. Pattern: `tokio::spawn(`, `thread::spawn(`.

**Why:** unbounded spawning defeats every limit we configured — the handler simply
bypasses the semaphore — and memory plus file descriptors grow until the OOM
killer intervenes.

**Instead:**

```rust
let permits = Arc::new(Semaphore::new(MAX_JOBS));
let permit = permits.clone().acquire_owned().await?;
let mut set = JoinSet::new();     // bounded by permits, drained every loop
set.spawn(async move {
    let _p = permit;
    job.run().await
});
```

A supervised task set (or a dedicated worker process) also gives you shutdown:
permits are released, jobs are observable, and nothing is orphaned.

### L008 — `OFFSET`-based pagination

*Scope:* all code.

**Why:** page 500 makes the database scan and discard 10,000 rows, and concurrent
inserts shift the window so readers see duplicates or miss items. Both problems
disappear with a cursor.

**Detection note:** the rule matches the uppercase keyword `OFFSET `. Lowercase
`offset ` appears in prose, log fields and variable names, and a rule that fires on
them is a rule people learn to ignore. SQL in this repository uses uppercase keywords
(prepare a `cargo fmt`-stable query string in `lectern-database/src/queries.rs` and the
convention holds); a lowercase keyword is caught in review, not here.

**Instead:**

```sql
SELECT id, title, sort_key FROM books
WHERE (sort_key, id) > (?1, ?2)   -- keyset cursor
ORDER BY sort_key, id
LIMIT ?3
```

### L009 — SQL assembled with `format!`

*Scope:* all code.

**Why:** it defeats prepared-statement caching, makes `EXPLAIN QUERY PLAN` review
impossible, and turns any unescaped value into an injection path.

**Instead:**

```rust
let stmt = conn.prepare_cached(
    "SELECT id, title FROM books WHERE title LIKE ?1 LIMIT ?2",
)?;
stmt.query((prefix, limit))
```

### L010 — external process spawned

*Scope:* all code. Pattern: `Command::new(`, `process::Command`.

**Why:** shelling out from a request creates an execution surface with no timeout,
no memory limit and no input guarantee. PDF tooling is exactly where hostile input
arrives.

**Enforcement note:** scoped to `L010`, not `clippy.toml`, because tests legitimately
invoke `rustc` and this linter. The `policy-allow` comment (with `reason=`) is the visible
price of that exception, which is the point.

**Instead:**

```rust
let job = Job::new(upload_id);   // worker owns sandboxing + timeouts
queue.send(job).await?;          // never spawn from a request handler
```

### L011 — intentional memory leak

*Scope:* all code. Pattern: `Box::leak(`, `mem::forget(`.

**Why:** a leak is the quick way past the borrow checker, and it converts a bounded
design into one that only fails after days of production traffic.

**Instead:**

```rust
let config: Arc<Config> = Arc::new(loaded);  // share once, drop normally
// or restructure ownership so the borrow ends before the await
```

### L012 — unstructured stdout logging

*Scope:* production code. Pattern: `println!`, `eprintln!`, `dbg!`.

**Why:** stdout bypasses tracing fields, levels and request correlation, cannot be
filtered, and under systemd is indistinguishable from a panic.

**Enforcement note:** this rule is *not* a `clippy.toml` entry. Clippy cannot scope a
disallowed macro to production code, and benchmarks legitimately print the numbers they
exist to produce. Banning `println!` globally would force `#[allow]` into every bench —
the silencing this document forbids. The scoped rule wins over the blunt one, which is
also why `clippy.toml` has no `disallowed-macros` section.

**Instead:**

```rust
tracing::info!(book_id, bytes, "published document");
tracing::warn!(upload_id, reason = %err, "validation rejected");
```

### L013 — blocking call on an async worker

*Scope:* production code. Pattern: `std::fs::`, `thread::sleep(`, `std::net::TcpStream`.

**Why:** a blocking call parks a runtime worker thread. On 4 vCPU, a handful of
blocking reads stall every in-flight request — including the range request that
was supposed to be pure I/O.

**Instead:**

```rust
tokio::fs::read_to_string(path).await?          // async equivalent
tokio::time::sleep(retry_delay).await
spawn_blocking(move || pdf::extract(path)).await?   // CPU-bound, off the runtime
```

---

## 3. What a failure looks like

```text
error[L006] whole-file read into memory
  --> crates/lectern-api/src/files.rs:31:18
   |
31 |     let bytes = std::fs::read(path)?;
   |                  ^^^^^^^^^
   |
  why:
    A 200 MB PDF times 25 concurrent readers is 5 GB of RSS for bytes that only
    need to pass through. This is the single fastest way to lose the memory budget.
  instead:
    let mut file = tokio::fs::File::open(path).await?;
    let mut limited = file.take(max_bytes);          // bounded
    let body = ReaderStream::new(limited);           // streamed, not buffered
  rule: docs/lint-policy.md#l006
  exception: // policy-allow: L006 reason="..." above this line
```

Every message answers three questions: **which rule**, **why it exists**, and
**what to write instead**. A linter that only says "no" teaches nobody.

---

## 4. Exceptions

A rule may be wrong for one line of code. That is allowed, and it must be visible:

```rust
// policy-allow: L004 reason="startup only: config was validated above; a failure here is fatal"
let config = load_config().expect("validated config");
```

Rules for exceptions:

1. The ID must be named; `*` is accepted only with an ADR reference in the reason.
2. `reason=` is mandatory — a suppression without one is itself an error (`ALLOW`).
3. The comment goes on the line or the line directly above the finding.
4. Suppressions are counted in the gate output and reviewed, never silently
   accumulated. If one file needs three, the rule or the design is probably wrong —
   open an ADR instead.
5. An undocumented suppression is reported once as `error[ALLOW]` and the underlying
   rule is not reported separately, so there is exactly one fix: add `reason=`.
   There is no `policy-allow: ALLOW` escape hatch.

**Never** silence the gate by adding `#[allow(...)]`, `#[ignore]`, a `clippy.toml`
exclusion, or a directory skip. Those hide the rule; a `policy-allow` documents it.

---

## 5. Running it

```bash
bash scripts/lint.sh            # the gate: policy lints + fmt + clippy
bash scripts/lint-selftest.sh   # proves every rule still fires
tools/.build/policy-lint --list # rule table
tools/.build/policy-lint path/  # scan a subtree
```

Exit codes: `0` clean, `1` findings, `2` usage or I/O error. CI treats `1` as a
build failure before any test runs, so a violating change never reaches a green
pipeline.

---

## 6. Adding a rule

1. Add a `Rule` entry in `tools/policy-lint/main.rs` with a unique ID, a one-line
   title, the exact needles, a **why** that names the real failure mode, and a
   **better** snippet that compiles.
2. Add the same rule to this document with the same wording.
3. Add a triggering line to `tools/policy-lint/fixtures/bad.rs`. The self-test fails
   if any declared rule has no fixture — coverage is enforced, not hoped for.
4. Add the corrected pattern to `tools/policy-lint/fixtures/good.rs`.
5. If clippy can express it, prefer `clippy.toml` with a `reason` and skip the
   custom rule entirely.

---

## 7. Known limits

- `policy-lint` is a line scanner, not a type checker. It cannot see data flow, and
  it does not understand `/* */` blocks. Clippy is the first line for a reason.
- Test scope is approximated: files under `tests/`, `benches/`, `examples/`,
  `*_test.rs`, and everything after the first `#[cfg(test)]` in a file are exempt
  from production-only rules (`L004`, `L005`, `L012`, `L013`). This is documented
  rather than guessed at, and it errs toward allowing test conveniences.
- The gate cannot judge architecture. It stops the known shortcuts; an ADR is still
  required for a new abstraction, and review is still required for a new dependency.
