import { bookUrl, byId, fetchJson, setStatus, type BookSummary, type Page } from "./api.js";

const PAGE_SIZE = 20;

/** Cursor history, so "previous" works without server-side session state. */
const history: (string | null)[] = [null];
let position = 0;
let query = "";

function buildUrl(cursor: string | null): string {
  const params = new URLSearchParams({ limit: String(PAGE_SIZE) });
  if (cursor) params.set("cursor", cursor);
  if (query) return `/api/search?${params.toString()}&q=${encodeURIComponent(query)}`;
  return `/api/catalogue?${params.toString()}`;
}

function renderBook(book: BookSummary): HTMLLIElement {
  const item = document.createElement("li");
  const link = document.createElement("a");
  link.href = bookUrl(book.id);
  link.textContent = book.title;
  item.append(link);
  return item;
}

async function load(cursor: string | null): Promise<void> {
  const list = byId<HTMLOListElement>("books");
  const prev = byId<HTMLButtonElement>("prev");
  const next = byId<HTMLButtonElement>("next");
  prev.disabled = position <= 0;
  next.disabled = true;
  setStatus("Loading…");
  try {
    const page = await fetchJson<Page<BookSummary>>(buildUrl(cursor));
    list.replaceChildren(...page.items.map(renderBook));
    if (page.items.length === 0) {
      setStatus(query ? `No titles match “${query}”.` : "No published books yet.");
    } else {
      const noun = page.items.length === 1 ? "book" : "books";
      setStatus(`${page.items.length} ${noun}${query ? ` matching “${query}”` : ""}`);
    }
    if (page.next_cursor) {
      next.disabled = false;
      next.dataset["cursor"] = page.next_cursor;
    } else {
      delete next.dataset["cursor"];
    }
  } catch (error) {
    list.replaceChildren();
    setStatus(error instanceof Error ? error.message : "catalogue unavailable");
  }
}

function go(cursor: string | null): void {
  position += 1;
  history[position] = cursor;
  history.length = position + 1;
  void load(cursor);
}

function back(): void {
  if (position === 0) return;
  position -= 1;
  void load(history[position] ?? null);
}

const form = byId<HTMLFormElement>("search-form");
form.addEventListener("submit", (event) => {
  event.preventDefault();
  const input = byId<HTMLInputElement>("q");
  query = input.value.trim();
  position = 0;
  history.length = 0;
  history[0] = null;
  void load(null);
});

byId<HTMLButtonElement>("next").addEventListener("click", (event) => {
  const cursor = (event.currentTarget as HTMLButtonElement).dataset["cursor"] ?? null;
  if (cursor) go(cursor);
});
byId<HTMLButtonElement>("prev").addEventListener("click", back);

const params = new URLSearchParams(window.location.search);
query = params.get("q")?.trim() ?? "";
if (query) byId<HTMLInputElement>("q").value = query;
void load(null);
