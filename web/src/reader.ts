import {
  getDocument,
  GlobalWorkerOptions,
  type PDFDocumentProxy,
  type PDFPageProxy,
} from "pdfjs";
import { byId, setStatus } from "./api.js";

GlobalWorkerOptions.workerSrc = "/vendor/pdf.worker.mjs";

const TWO_PAGE_BREAKPOINT = 900;
const PAGE_GAP = 16;
const MAX_SCALE = 1.4;

let pdf: PDFDocumentProxy | null = null;
let pageNumber = 1;
let renderInProgress = false;
let renderAgain = false;
let resizeTimer: number | undefined;

function bookId(): number | null {
  const raw = new URLSearchParams(window.location.search).get("id");
  if (!raw) return null;
  const value = Number.parseInt(raw, 10);
  return Number.isFinite(value) && value > 0 ? value : null;
}

function backLink(id: number | null): void {
  const link = document.getElementById("back");
  if (link instanceof HTMLAnchorElement && id !== null) link.href = `/book.html?id=${id}`;
}

function twoPageView(): boolean {
  return window.matchMedia(`(min-width: ${TWO_PAGE_BREAKPOINT}px)`).matches;
}

function visiblePages(): number[] {
  if (!pdf) return [];
  const pages = [pageNumber];
  if (twoPageView() && pageNumber < pdf.numPages) pages.push(pageNumber + 1);
  return pages;
}

function pageStep(): number {
  return twoPageView() ? 2 : 1;
}

function showError(error: unknown): void {
  setStatus(error instanceof Error ? error.message : "document unavailable");
}

async function drawPage(
  page: PDFPageProxy,
  canvas: HTMLCanvasElement,
  scale: number,
): Promise<void> {
  const context = canvas.getContext("2d");
  if (!context) throw new Error("canvas 2d context unavailable");

  const viewport = page.getViewport({ scale });
  const ratio = window.devicePixelRatio || 1;
  canvas.hidden = false;
  canvas.width = Math.floor(viewport.width * ratio);
  canvas.height = Math.floor(viewport.height * ratio);
  canvas.style.width = `${Math.floor(viewport.width)}px`;
  canvas.style.height = `${Math.floor(viewport.height)}px`;
  context.setTransform(ratio, 0, 0, ratio, 0, 0);

  await page.render({ canvasContext: context, viewport }).promise;
}

async function renderPage(): Promise<void> {
  if (!pdf) return;

  const pages = visiblePages();
  const firstPage = pages[0];
  if (firstPage === undefined) return;

  const document = pdf;
  const loaded = await Promise.all(pages.map((number) => document.getPage(number)));
  const container = byId<HTMLDivElement>("reader-pages");
  const available = Math.max(
    320,
    (container.clientWidth || window.innerWidth - 64) - (pages.length - 1) * PAGE_GAP,
  );
  const baseWidths = loaded.map((page) => page.getViewport({ scale: 1 }).width);
  const totalWidth = baseWidths.reduce((total, width) => total + width, 0);
  const scale = Math.max(0.2, Math.min(MAX_SCALE, available / totalWidth));

  const firstCanvas = byId<HTMLCanvasElement>("page");
  const secondCanvas = byId<HTMLCanvasElement>("page2");
  const canvases = [firstCanvas, secondCanvas];

  if (pages.length === 1) secondCanvas.hidden = true;

  for (const [index, page] of loaded.entries()) {
    const canvas = canvases[index];
    if (!canvas) continue;
    await drawPage(page, canvas, scale);
  }

  firstCanvas.setAttribute("aria-label", `Document page ${firstPage}`);
  if (pages.length > 1) {
    secondCanvas.setAttribute("aria-label", `Document page ${firstPage + 1}`);
  }

  const lastPage = pages[pages.length - 1] ?? firstPage;
  byId<HTMLSpanElement>("page-number").textContent =
    firstPage === lastPage ? String(firstPage) : `${firstPage}–${lastPage}`;

  const step = pageStep();
  byId<HTMLButtonElement>("prev").disabled = pageNumber <= 1;
  byId<HTMLButtonElement>("next").disabled =
    pageNumber >= document.numPages || pageNumber + step > document.numPages;
}

async function requestRender(): Promise<void> {
  if (renderInProgress) {
    renderAgain = true;
    return;
  }

  renderInProgress = true;
  try {
    do {
      renderAgain = false;
      await renderPage();
    } while (renderAgain);
  } catch (error) {
    showError(error);
  } finally {
    renderInProgress = false;
  }
}

async function main(): Promise<void> {
  const id = bookId();
  if (id === null) {
    setStatus("This document does not exist.");
    return;
  }
  backLink(id);
  try {
    setStatus("Loading document…");
    pdf = (await getDocument({ url: `/api/files/${id}` }).promise) as PDFDocumentProxy;
    setStatus("");
    byId<HTMLSpanElement>("page-count").textContent = String(pdf.numPages);
    await requestRender();
  } catch (error) {
    showError(error);
  }
}

byId<HTMLButtonElement>("prev").addEventListener("click", () => {
  if (!pdf || pageNumber <= 1) return;
  pageNumber = Math.max(1, pageNumber - pageStep());
  void requestRender();
});
byId<HTMLButtonElement>("next").addEventListener("click", () => {
  if (!pdf) return;
  const nextPage = pageNumber + pageStep();
  if (nextPage > pdf.numPages) return;
  pageNumber = nextPage;
  void requestRender();
});
window.addEventListener("keydown", (event) => {
  if (event.key === "ArrowLeft") byId<HTMLButtonElement>("prev").click();
  if (event.key === "ArrowRight") byId<HTMLButtonElement>("next").click();
});
window.addEventListener("resize", () => {
  if (resizeTimer !== undefined) window.clearTimeout(resizeTimer);
  resizeTimer = window.setTimeout(() => {
    if (pdf) void requestRender();
  }, 150);
});

void main();
