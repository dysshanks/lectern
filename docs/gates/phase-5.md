---
status: proposed
phase: 5
updated: 2026-12-07
evidence: scripts/build-web.sh
---

# Phase 5 gate

## Conditions

| # | Condition | Evidence | Result |
| --- | --- | --- | --- |
| 1 | Static pages, semantic markup, minimal CSS, no SPA runtime | `web/{index,book,reader}.html`, `web/styles.css` | pass |
| 2 | Catalogue listing with keyset previous/next | `web/src/catalogue.ts` | pass by code; no browser run |
| 3 | Search with empty and error states | `catalogue.ts` (`No titles match`, error branch) | pass by code |
| 4 | Book detail with authors, categories, language, page count | `web/src/book.ts` | pass by code |
| 5 | Author and category pages in the UI | API only | **not met** |
| 6 | Collections UI | tables exist, no route | **not met** |
| 7 | Accessibility: labels, live regions, keyboard reader controls | markup + `reader.ts` | partial; no audit |
| 8 | Works with JavaScript disabled | pages render from `fetch` | **not met** |
| 9 | TypeScript build produces the dist assets | `bash scripts/build-web.sh` → `web/dist/*.js` | pass |
| 10 | Cache-busted assets | names are fixed, no content hash | **not met** |
| 11 | All journeys against real seeded data in a browser | — | **not run** |

Gate 5 as written is **not closed**: conditions 8 and 11 fail or are unverified, and 5/6
are absent. Recorded here rather than waived.

## Requirements closed

| ID | Status | Evidence |
| --- | --- | --- |
| P-3 | met (API), reader path present | `book.ts`, `/api/books/{id}` |
| P-4 | partial | reader page + `/api/files/{id}`; no browser run |

## Deviations from the plan

- **No server-rendered fallback.** The plan required pages to work without JavaScript.
  They do not: the catalogue, detail and reader all build their DOM from API responses.
  A no-JS first page needs server rendering, which is a larger change than Phase 5 implied.
- **No content-hashed asset names.** `ServeDir` serves `/dist/*.js` under fixed names, so
  long-lived immutable caching is not safe for the JS. `web/dist/` is generated at deploy
  time and is not committed.
- **Author/category/collection pages are API-only.** The endpoints exist and are tested;
  the UI pages do not.
- **PDF.js is vendored, not installed.** 658 KB + 2.2 MB of static files, loaded via an
  import map. Version 4.10.38.
- **Reader renders one page at a time**, not a continuous scroll. Simpler, bounded memory,
  and the navigation contract is explicit.

## Known gaps carried forward

| Gap | Owning task |
| --- | --- |
| No-JS catalogue | not planned |
| Asset hashing and caching | not planned |
| Author/category/collection UI | Phase 8 |
| Automated a11y audit and browser run | Phase 9 |
| Reader progress for very large files (`P6-T5`) | Phase 8 |

## Acceptance

- Proposed by: agent, 2026-12-07
- Accepted by: —
