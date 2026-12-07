---
status: active
phase: 6
updated: 2026-12-07
evidence: crates/lectern-api/src/files.rs
---

# PDF delivery

One route: `GET /api/files/{id}`. It serves published bytes with range support, a checksum
validator and a bounded stream. Nothing else can reach a file.

## 1. Resolution

```text
book id -> files row (state = 'published') -> volume + storage_key -> published/{key}
```

- The lookup is `published_file(book_id)`: a row in `quarantined` or `validated` returns
  `None`, and the handler answers `404`. Existence is not confirmed with `403` (`P-9`).
- `storage_key` is a generated value (`bk_{book_id:016x}` for uploads) validated by the
  `StorageKey` type. The request supplies only a numeric id; no path fragment from a client
  ever reaches the filesystem (`S-4`).
- `volume` is resolved through `Storage::volume_dir`; an unknown volume is an error, not a
  fallback path. Today only `primary` exists (`docs/storage.md`).
- The file is opened after the database lookup and is never held across it.

## 2. Validators and caching

| Header | Value | Why |
| --- | --- | --- |
| `ETag` | `"<sha256>"` from the validated file row | Content is immutable; the checksum is the identity |
| `If-None-Match` | exact match → `304` with no body | Saves the transfer for repeat readers |
| `Cache-Control` | `public, max-age=31536000, immutable` | Published bytes never change in place |
| `Accept-Ranges` | `bytes` | PDF.js and browsers rely on it |

`Last-Modified` is deliberately absent: a filesystem mtime is a second, weaker validator
that can disagree with the checksum after a restore.

## 3. Range rules

Exactly one range is supported. The parser lives in `crates/lectern-api/src/range.rs` and
is tested without a socket.

| Header | Result |
| --- | --- |
| absent | `200`, full file, `Content-Length: len` |
| `bytes=0-9` | `206`, `Content-Range: bytes 0-9/len` |
| `bytes=50-` | `206`, from 50 to EOF |
| `bytes=-10` | `206`, last 10 bytes (clamped when the file is shorter) |
| `bytes=10-9999` on a 100-byte file | `206`, end clamped to 99 |
| `bytes=100-` on a 100-byte file | `416`, `Content-Range: bytes */100` |
| `bytes=0-1,4-5` | `416` (multi-range unsupported) |
| malformed (`bits=`, `bytes=a-b`, `9-4`) | `416` |

Multi-range is rejected rather than answered with `multipart/byteranges`: PDF.js requests
one range at a time, and a multipart encoder is more code and more edge cases for no
reader. This is a documented limitation, not an oversight.

`Content-Length` on a `206` is the range length, never the file length.

## 4. Streaming and limits

- The body is an `async_stream` that reads **64 KiB at a time** and yields `Bytes`. No
  path reads a document whole (`N-9`, and `L006` makes a whole-file read a lint error).
- The transfer permit (`LECTERN_MAX_TRANSFERS`) is acquired in the handler and **moved into
  the stream**. A slow or stalled client therefore keeps its slot until the body is dropped;
  an aborted connection drops the stream and releases it.
- A request with no permit gets `503` + `Retry-After: 1` rather than waiting in a queue
  (`S-8`).
- Reads are served from the filesystem, not from a database transaction; no SQLite read
  transaction is open while bytes stream (`S-13`).

## 5. Error behaviour

| Condition | Status |
| --- | --- |
| Unknown id, non-positive id, unpublished or quarantined file | `404` |
| File row published but bytes missing on disk | `404` (logged at the handler boundary) |
| Range outside the file | `416` + `Content-Range: bytes */len` |
| No transfer permit | `503` + `Retry-After` |
| Read error mid-stream | stream ends; the connection is closed by the server |

## 6. Measured?

No. There is no benchmark record for first-byte latency, throughput, RSS at 1/10/50
concurrent 200 MB transfers, or the `sendfile` comparison required by `P6-T6`/`P6-T7`.
The design avoids buffering and bounds concurrency by construction, but **no number in this
document is measured**, and `docs/gates/phase-6.md` records the gate as not closed.

## 7. Checksum policy

- The worker records SHA-256 at validation (`crates/lectern-worker`).
- Publication requires that validated row, so an unpublished, unchecked byte stream cannot
  be served (`S-11`).
- Delivery uses the recorded checksum as the `ETag`; it does **not** re-hash on read. A
  silent bit-rot would be served with a valid-looking `ETag`. Re-verification is Phase 9
  work (`S-10`), listed in `docs/security.md`.
