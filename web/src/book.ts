import { byId, fetchJson, readerUrl, setStatus, type BookDetail } from "./api.js";

function render(detail: BookDetail): void {
  document.title = `${detail.title} — Lectern`;
  const article = byId<HTMLDivElement>("book");
  const authors = detail.authors.map((author) => author.name).join(", ");
  const categories = detail.categories.map((category) => category.name).join(" · ");
  const meta = [authors, categories, detail.language, detail.page_count ? `${detail.page_count} pages` : null]
    .filter((part): part is string => Boolean(part))
    .join(" — ");

  const heading = document.createElement("h1");
  heading.textContent = detail.title;

  const subtitle = document.createElement("p");
  subtitle.className = "subtitle";
  subtitle.textContent = detail.subtitle ?? "";

  const metaLine = document.createElement("p");
  metaLine.className = "meta";
  metaLine.textContent = meta;

  const description = document.createElement("p");
  description.className = "description";
  description.textContent = detail.description ?? "";

  const read = document.createElement("a");
  read.className = "button";
  read.href = readerUrl(detail.id);
  read.textContent = "Read";

  article.replaceChildren(heading, subtitle, metaLine, description, read);
  setStatus("");
}

async function main(): Promise<void> {
  const id = new URLSearchParams(window.location.search).get("id");
  const numeric = id ? Number.parseInt(id, 10) : Number.NaN;
  if (!Number.isFinite(numeric) || numeric <= 0) {
    setStatus("This book does not exist.");
    return;
  }
  try {
    render(await fetchJson<BookDetail>(`/api/books/${numeric}`));
  } catch (error) {
    setStatus(error instanceof Error ? error.message : "book unavailable");
  }
}

void main();
