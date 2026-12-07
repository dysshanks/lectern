---
status: active
phase: 5
updated: 2026-12-07
evidence: scripts/build-web.sh
---

# Frontend

Three static pages, one stylesheet, four TypeScript modules. No framework, no SPA runtime,
no client-side router. Every page is served by the same `ServeDir` fallback as any other
static file.

| Page | Module | Purpose |
| --- | --- | --- |
| `web/index.html` | `catalogue.ts` | Listing, title search, previous/next cursors |
| `web/book.html` | `book.ts` | Detail: title, authors, categories, language, pages, description, read link |
| `web/reader.html` | `reader.ts` | PDF.js responsive one/two-page canvas reader with page controls and arrow keys |

`web/src/api.ts` holds the fetch helper, the shared types and the small DOM helpers.
Nothing else is shared, which is the point: each page can be read in one sitting.

## 1. Build

```bash
bash scripts/build-web.sh     # node tools/.tooling/tsc5/package/bin/tsc -p web/tsconfig.json
```

TypeScript 5.7.2 is unpacked from a pinned tarball into `tools/.tooling/`, so the build
needs no `npm install`, no lockfile resolution and no network. Output goes to `web/dist/`
and is **not** committed (`.gitignore`) — a deploy must run the build.

Assets keep their names (`/dist/catalogue.js`); there is no content hash and therefore no
long-lived immutable caching for JS. That is honest rather than clever: ServeDir is
configured without a cache-busting manifest, and adding one is a separate change with its
own test.

## 2. Data flow

The pages read the same public API the tests exercise:

```text
index.html  -> /api/catalogue | /api/search   (limit=20, cursor)
book.html   -> /api/books/{id}
reader.html -> /api/files/{id}               (PDF.js range requests)
```

The catalogue keeps its cursor history in memory (`history[] + position`) so "previous"
works without server-side state. Reloading resets to page one; that is a deliberate
trade for having no session store.

Pagination is keyset, so the buttons never send an offset. A page is never empty when a
`next_cursor` exists, because the API fetches `limit + 1` and only emits a cursor when the
extra row exists.

## 3. JavaScript is required (known gap)

All three pages render their content from `fetch`. With JavaScript disabled the user sees
the header, the status line and an empty list — **not** the catalogue. The Phase 5 gate
condition "works with JS disabled" is therefore **not met**, and
`docs/gates/phase-5.md` records it that way.

Making it true means server-rendering the listing (or shipping a pre-rendered first page).
That is a real architectural change, not a styling fix, and it has not been made.

## 4. Accessibility

Implemented:

- Semantic landmarks (`header`, `main`, `nav`), one `h1` per page.
- A visually hidden label for the search field; `role="search"` on the form.
- Status messages use `role="status"` and `aria-live="polite"`; loading, empty and error
  states are announced rather than only painted.
- Reader controls are real `<button>` elements with `disabled` reflecting the page bounds;
  left/right arrow keys trigger the same buttons.
- The canvas carries `role="img"` and an `aria-label`; page position is text, not an image.

Not verified: contrast ratios, screen-reader traversal order, focus visibility on every
browser. No automated a11y audit (axe/pa11y) has been run, and no manual pass is recorded.
Those are Phase 9 QA items.

## 5. PDF.js

`web/vendor/pdf.mjs` (658 KB) and `pdf.worker.mjs` (2.2 MB) are vendored at version 4.10.38
and loaded through an import map (`"pdfjs" -> "/vendor/pdf.mjs"`). The worker is configured
with an absolute path, so the module still resolves when the reader is opened from a
subpath.

Vendoring instead of a CDN is deliberate: the public surface must not depend on a third
party at read time, and a version bump is a reviewable diff. The files are large; they are
static, served once per client and cached by the browser.

The reader requests the document through `/api/files/{id}` and lets PDF.js issue range
requests. It never fetches the whole file into a JavaScript `ArrayBuffer` first — that
would defeat the server-side streaming budget (`N-9`).

At viewports of 900 px or wider the reader shows two facing pages and advances by spreads;
below that it shows one page. The spread is fit to the available width with a 1.4× cap, and
resizing re-renders at the new size. Renders are serialized, so a resize or rapid page
change cannot paint an older page over a newer one.

## 6. Not done

| Item | Owner |
| --- | --- |
| Server-rendered first page / no-JS catalogue | not planned |
| Content-hashed assets and immutable caching for JS/CSS | not planned |
| Author and category pages in the UI (API exists) | Phase 8 |
| Collections UI (tables exist, no route) | open |
| Cover and thumbnail display (`P-12`) | Phase 9 |
| Automated accessibility audit | Phase 9 |
| Browser end-to-end run | not run |
