export interface BookSummary {
  id: number;
  title: string;
  sort_title: string;
}

export interface Page<T> {
  items: T[];
  next_cursor: string | null;
}

export interface AuthorRef {
  id: number;
  name: string;
}

export interface CategoryRef {
  id: number;
  slug: string;
  name: string;
}

export interface BookDetail {
  id: number;
  title: string;
  sort_title: string;
  subtitle: string | null;
  description: string | null;
  language: string | null;
  page_count: number | null;
  cover_key: string | null;
  published_at: string | null;
  authors: AuthorRef[];
  categories: CategoryRef[];
}

/** Fetch JSON or throw a readable error; the API always returns JSON error bodies. */
export async function fetchJson<T>(url: string): Promise<T> {
  const response = await fetch(url, { headers: { accept: "application/json" } });
  if (!response.ok) {
    let detail = `${response.status} ${response.statusText}`;
    try {
      const body = (await response.json()) as { error?: { message?: string } };
      if (body.error?.message) detail = body.error.message;
    } catch {
      // Non-JSON error body: keep the status line.
    }
    throw new Error(detail);
  }
  return (await response.json()) as T;
}

export function byId<T extends HTMLElement>(id: string): T {
  const node = document.getElementById(id);
  if (!node) throw new Error(`missing element #${id}`);
  return node as T;
}

export function bookUrl(id: number): string {
  return `/book.html?id=${encodeURIComponent(String(id))}`;
}

export function readerUrl(id: number): string {
  return `/reader.html?id=${encodeURIComponent(String(id))}`;
}

export function setStatus(message: string): void {
  const node = document.getElementById("status");
  if (node) node.textContent = message;
}
