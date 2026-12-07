---
status: active
phase: 7
updated: 2026-12-07
evidence: crates/lectern-api/src/admin.rs
---

# Administration and worker

Single operator, API only. There is no admin UI: the surface is seven JSON/byte routes on
the same listener, protected by a bearer token, and they are unreachable when the token is
not configured.

## 1. Authentication

`LECTERN_ADMIN_TOKEN` holds a bearer token, minimum 16 characters, compared in constant
time. Rules:

- Unset or empty → every admin route answers `503 admin_disabled`. Fail closed, not open.
- Missing or wrong `Authorization: Bearer …` → `401`.
- The comparison iterates the full length with `diff |= a ^ b`; no early return on a
  content mismatch. Length mismatch returns immediately (length is not the secret).
- No sessions, no cookies, no user table: therefore no CSRF surface and no password store.
  Rotation is "change the environment variable and restart both units".
- The public entry point must not forward the admin paths. Funnel exposes the listener, so
  this is a deployment rule (`docs/security.md` §7), not something the token makes safe on
  its own.

## 2. Routes

| Method | Path | Effect |
| --- | --- | --- |
| `POST` | `/api/admin/uploads` | Create metadata; returns `{book_id, upload_url, max_bytes}` |
| `PUT` | `/api/admin/uploads/{id}/content` | Stream the PDF body; `202` on success |
| `GET` | `/api/admin/books` | List every book, including unpublished; keyset paginated |
| `GET` | `/api/admin/books/{id}` | Full metadata for any state, including authors and categories |
| `PATCH` | `/api/admin/books/{id}` | Edit metadata and replace authors/categories |
| `POST` | `/api/admin/books/{id}/publish` | Move validated bytes to `published/` and publish |
| `POST` | `/api/admin/books/{id}/unpublish` | Retract to `unpublished`; bytes stay in place |

The upload is two requests on purpose. Multipart parsing would add a dependency and a
parser on the hot path; `POST` metadata then `PUT` raw bytes keeps the byte path trivial and
lets the server reject an oversized body from `Content-Length` before reading it.

## 3. Upload flow

```text
POST /api/admin/uploads
  validate title (1..=512), ≤16 authors, ≤16 categories, slug alphabet
  insert books + authors + categories + files(quarantined, bytes=0, sha256='')
  insert jobs(pending)
        │
        ▼
PUT /api/admin/uploads/{id}/content
  require files.state = quarantined
  reject Content-Length > LECTERN_MAX_UPLOAD_BYTES          413
  create staging/{key}.part
  stream body, counting bytes; > limit → delete staging, 413
  flush + sync, rename staging → quarantine/{key}
  update files.bytes, enqueue job if none open
                                                       202
```

A rejected or aborted upload leaves no file: the staging file is removed on every error
path. The generated `storage_key` is created with the book row, never derived from the
client's filename.

## 4. Worker pipeline

`lectern worker` runs in its own process (`infrastructure/systemd/lectern-worker.service`).
It claims **one** job at a time:

```text
claim_job (oldest pending, mark running, attempts += 1)
  read files row → storage_key → quarantine/{key}
  reject: missing, empty, > limit, no %PDF- signature, no %%EOF in the last 4 KiB
  otherwise: SHA-256 over the whole file, record sha256 + actual bytes, state = validated
finish_job (done, or failed with the reason)
```

- The signature check reads 8 bytes, then the hash streams in 64 KiB chunks.
- `%%EOF` must appear in the final 4 KiB; a truncated file is rejected, not published.
- A failed job is terminal (`failed`). The file stays `quarantined`; an admin can `PUT` the
  bytes again, which resets the checksum and queues a new job.
- At startup the worker requeues rows left in `running` by a killed process.
- No metadata extraction, page counting, cover or thumbnail generation exists (`P-12`
  stays open).

### State machine

```text
registered → quarantined --validate--> validated --publish--> published
                                                  <--unpublish--
                 \--reject--> failed (job), file stays quarantined
```

`publish` requires the file row in `validated`. The handler moves bytes first
(`quarantine → published`) and commits the state change second; if the commit fails the
file is moved back. A book cannot become visible while its bytes are still in quarantine
(`S-11`).

## 5. Metadata edits and unpublish

`PATCH` accepts partial metadata; omitted or `null` fields mean "unchanged". A new title
recomputes `sort_title` in the same statement, so keyset order stays consistent. Edits are
allowed in every state, including published, and invalidate the cached published detail.

`authors` and `categories` are replacement lists: when present, they replace the current
relations in the same transaction. `[]` clears the list; omitting the field leaves it alone.
Validation rejects more than 16 of either, empty/overlong author names, invalid category
slugs, and category names longer than 256 characters.

`page_count` cannot be negative. Unpublishing remains available when the bytes should stop
being served; metadata-only corrections do not require it.

Every mutation writes an `audit_log` row (register, publish, unpublish, metadata update).
There is no endpoint to read the audit log yet; it is inspected with `sqlite3`.

## 6. Environment

| Variable | Default | Effect |
| --- | --- | --- |
| `LECTERN_ADMIN_TOKEN` | unset | Enables admin routes; unset disables them (`503`) |
| `LECTERN_MAX_UPLOAD_BYTES` | `209715200` (200 MiB) | Hard ceiling, checked twice |
| `LECTERN_STORAGE_ROOT` | `/srv/lectern` | `staging/`, `quarantine/`, `published/` |
| `LECTERN_DB` | `/srv/lectern/db/lectern.sqlite` | Catalogue and job queue |

## 7. Sandbox: implemented and not

Implemented: a separate process, unprivileged user, `PrivateNetwork=yes`, `PrivateTmp`,
`ProtectSystem=strict`, `MemoryMax=1G`, `TasksMax=64`, no writable paths outside storage
and the database. The parser never executes document content and there is no PDF renderer
in the worker.

Not implemented: seccomp, user/mount namespaces, CPU-time and wall-clock limits inside the
process, and a parser library at all (validation is signature + trailer + hash). The
systemd unit is containment, not a sandbox. `S-6` is recorded as **partial** in
`docs/gates/phase-7.md`; Phase 9 owns the gap.

## 8. Failure behaviour

| Failure | Observed behaviour |
| --- | --- |
| Worker killed while holding a job | Row stays `running`; next start requeues it |
| Invalid or truncated PDF | Job `failed`; file stays quarantined; `404` on delivery |
| Upload exceeds the limit | `413`; staging file removed |
| Publish database error | File moved back to quarantine; book stays unpublished |
| Token unset | Admin routes `503`; public reads unaffected |

Not exercised: killing the worker exactly between the file move and the commit, a disk-full
publish, and a corrupted file that still carries `%PDF-`/`%%EOF`. Those are Phase 9 failure
injections, and this document does not claim them.
