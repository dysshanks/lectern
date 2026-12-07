import { getDocument, GlobalWorkerOptions, type PDFDocumentProxy } from "pdfjs";
import { byId, setStatus } from "./api.js";

GlobalWorkerOptions.workerSrc = "/vendor/pdf.worker.mjs";

let pdf: PDFDocumentProxy | null = null;
let pageNumber = 1;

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

async function renderPage(): Promise<void> {
  if (!pdf) return;
  const page = await pdf.getPage(pageNumber);
  const canvas = byId<HTMLCanvasElement>("page");
  const context = canvas.getContext("2d");
  if (!context) throw new Error("canvas 2d context unavailable");

  const viewport = page.getViewport({ scale: 1.4 });
  const ratio = window.devicePixelRatio || 1;
  canvas.width = Math.floor(viewport.width * ratio);
  canvas.height = Math.floor(viewport.height * ratio);
  canvas.style.width = `${Math.floor(viewport.width)}px`;
  canvas.style.height = `${Math.floor(viewport.height)}px`;
  context.setTransform(ratio, 0, 0, ratio, 0, 0);

  await page.render({ canvasContext: context, viewport }).promise;
  byId<HTMLSpanElement>("page-number").textContent = String(pageNumber);
  byId<HTMLButtonElement>("prev").disabled = pageNumber <= 1;
  byId<HTMLButtonElement>("next").disabled = pageNumber >= pdf.numPages;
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
    await renderPage();
  } catch (error) {
    setStatus(error instanceof Error ? error.message : "document unavailable");
  }
}

byId<HTMLButtonElement>("prev").addEventListener("click", () => {
  if (pageNumber > 1) {
    pageNumber -= 1;
    void renderPage();
  }
});
byId<HTMLButtonElement>("next").addEventListener("click", () => {
  if (pdf && pageNumber < pdf.numPages) {
    pageNumber += 1;
    void renderPage();
  }
});
window.addEventListener("keydown", (event) => {
  if (event.key === "ArrowLeft") byId<HTMLButtonElement>("prev").click();
  if (event.key === "ArrowRight") byId<HTMLButtonElement>("next").click();
});

void main();
