---
status: active
phase: 7
updated: 2026-12-07
evidence: crates/lectern-storage/src/lib.rs
---

# Storage

## 1. Layout

```text
/srv/lectern/
├── db/
│   └── lectern.sqlite          # + -wal, -shm while running
├── published/                  # immutable content once published
├── staging/                    # uploads in progress (Phase 7)
├── quarantine/                 # uploaded, not yet validated (Phase 7)
├── covers/
├── thumbnails/
├── temporary/                  # worker scratch space, safe to delete on boot
├── manifests/                  # volume registry and restore manifests
└── web/                        # compiled frontend assets (LECTERN_STATIC_DIR)
```

The database lives beside the content, not inside a content directory: `PRAGMA
wal_checkpoint` and backups treat it as one artefact.

## 2. Filesystem rules

- Local filesystem only. No NFS, SMB, FUSE or network block device for the database or the
  content (`C-2`). WAL relies on shared memory and POSIX locking semantics that network
  filesystems emulate badly or not at all.
- `/srv/lectern/db` and `/srv/lectern/temporary` are the only writable paths for the
  service account; the systemd unit enforces that with `ReadWritePaths` and
  `ProtectSystem=strict`.
- One filesystem, one volume, until a second disk exists. Expansion is a registry change,
  not an API change (`O-3`).

## 3. Volume registry

A volume is a named root that holds content files:

| Volume | Root | State |
| --- | --- | --- |
| `primary` | `/srv/lectern/published` | active |

`files.volume` on each row names the root; `files.storage_key` names the file inside it.
The public URL is derived from the book id, never from either value, so moving content to
a new disk is a database update plus a copy — clients see nothing.

When a second disk arrives: add a row per volume in the registry, copy content, update
`files.volume`, and verify checksums. No schema change, no route change.

## 4. Storage keys and checksums

- Keys are **generated**, never user-supplied filenames. `StorageKey` (`lectern-core`)
  accepts 1–128 characters from `[A-Za-z0-9._-]`, rejects a leading dot, and therefore
  cannot represent `..`, an absolute path, or a separator (`S-4`). It is validated at
  construction and covered by a traversal test.
- Every file row carries a SHA-256 checksum and a byte count. The worker records the
  checksum when the upload is staged; publication requires the validated state, so a
  file cannot be published from an unverified byte stream (`S-11`).
- Current generated shape: `bk_{book_id:016x}` for uploads, derived from the row id at
  insert time. Seeded rows use `bk_{id:08}`. Neither is client-supplied, and both satisfy
  the `StorageKey` alphabet.

## 5. Capacity plan against the 500 GB budget (`C-1`)

| Allocation | Size | Rationale |
| --- | --- | --- |
| OS and application | 40 GB | Debian, Rust toolchain not installed in production, binaries are small |
| Database and metadata | 30 GB | 10,000 books with authors, categories, audit history and WAL headroom |
| Content | 290 GB | ~1,450 average 200 MB books; ~5,800 at 50 MB. Distinctly below the 10,000-book target at the large end, which is a documented capacity limit, not a bug |
| Staging + quarantine | 30 GB | One concurrent 200 MB upload with room for a second, plus covers and temp |
| Reserve | 110 GB | WAL growth, backups' working copy, filesystem and SQLite free-space headroom |

The honest reading of that table: `C-6`'s upper bound (10,000 books) cannot be met by
290 GB of content at 200 MB average. The plan therefore treats 10,000 books as a metadata
scale target and a smaller published set as the storage reality, until expansion (`O-3`)
adds capacity. This is recorded here rather than discovered at 90 % full.

## 6. Backups

Not implemented yet (Phase 9, `O-2`). The constraints are already fixed:

- SQLite online backup or a checkpoint + file copy; never a copy of a live WAL without the
  main file.
- Content backup with checksum verification on restore.
- A second virtual disk on the same physical drive is **not** a backup.
- Restore is not "done" until it has been performed on a clean VM and timed.
