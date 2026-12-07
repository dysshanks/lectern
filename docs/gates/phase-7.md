---
status: proposed
phase: 7
updated: 2026-12-07
evidence: crates/lectern-api/tests/api.rs
---

# Phase 7 gate

## Conditions

| # | Condition | Evidence | Result |
| --- | --- | --- | --- |
| 1 | Admin auth: constant-time bearer compare, fail-closed when unset | `admin.rs`; `admin_requires_a_bearer_token_and_fails_closed` (`401`, `401`, `503`, then `201`) | pass |
| 2 | Every admin route checked server-side | middleware applied to the admin router only | pass |
| 3 | Upload streams to `staging/`, limit enforced before and during transfer | `upload_content`; `oversized_upload_is_rejected_before_a_file_is_kept` | pass |
| 4 | Complete upload promoted to `quarantine/`; partial upload removed | `upload_content`, `Storage::promote` | pass |
| 5 | Worker: claims one job, validates signature/trailer/size, records SHA-256 | `lectern-worker`; three worker integration tests | pass |
| 6 | Publication requires `validated`; unpublish is reversible | `publish_book`, `publication_requires_validation_and_is_reversible` | pass |
| 7 | Published file served; quarantine and unpublished return `404` | `upload_validate_publish_serves_the_file` | pass |
| 8 | Metadata and author/category editing in any state; audit row written | `update_metadata`, `admin_patch_replaces_authors_and_categories`, `published_metadata_can_be_edited` | pass |
| 9 | No half-published record when publication fails | file moved first, moved back on database failure | pass by construction, not injected |
| 10 | Worker sandbox: resource limits, no network, no script execution | systemd unit with `PrivateNetwork`, `MemoryMax`; no seccomp/namespace isolation | **partial** |
| 11 | Kill the worker mid-publish; corrupt a file; verify recovery | — | **not run** |
| 12 | Audit trail records every mutation | `audit_log` writes in register/upload/publish/unpublish/metadata | pass |

## Requirements closed

| ID | Status | Evidence |
| --- | --- | --- |
| P-5 | met | admin auth tests |
| P-6 | met | create + stream upload |
| P-7 | met (metadata) | `PATCH /api/admin/books/{id}` + audit |
| P-8 | met | publish/unpublish tests |
| S-6 | partial | parsing isolated in the worker process; no OS sandbox |
| S-9 | met | middleware on the admin router |
| S-14 | met | `Content-Length` check + counted stream + staging cleanup |
| O-1 | partial | units written, not installed on a host |
| O-5 | partial | worker requeues `running` jobs at startup; server drain unchanged |

## Deviations from the plan

- **Authentication is a single bearer token, not a session.** One operator, no user table,
  no cookies, therefore no CSRF surface. Rotation is "change the environment variable and
  restart"; there is no multi-user model and none is implied.
- **Uploads are two requests** (`POST` metadata, `PUT` bytes) instead of multipart. This
  keeps the byte path free of multipart parsing and lets the limit be checked from
  `Content-Length` before reading. The ticket returns the upload URL.
- **The worker validates structure only**: `%PDF-` signature, `%%EOF` in the last 4 KiB,
  size ceiling, SHA-256. No metadata extraction, no covers, no page count, no rendering.
  `P-12` stays open.
- **`S-6` is not fully met.** The worker runs unprivileged in its own process with
  `PrivateNetwork=yes` and a memory cap, but there is no seccomp filter, no filesystem
  namespace and no CPU/time limit inside the process. The gap is named in
  `docs/security.md` §worker rather than softened.
- **No failure injection.** Killing the worker mid-publish and re-uploading corrupt bytes
  were not exercised; the recovery argument is the transaction plus the startup requeue.

## Known gaps carried forward

| Gap | Owning task |
| --- | --- |
| Worker sandbox (seccomp, namespaces, CPU/time limits) | Phase 9 (`S-6`) |
| Failure injection and crash recovery drills | Phase 9 (`P7-T7`, `O-5`) |
| Metadata extraction, covers, thumbnails | Phase 8/9 (`P-12`) |
| Upload progress and resume | not planned |
| Admin UI | deliberately absent; API only |

## Acceptance

- Proposed by: agent, 2026-12-07
- Accepted by: —
