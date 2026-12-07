declare module "pdfjs" {
  export const GlobalWorkerOptions: { workerSrc: string };

  export interface RenderTask {
    promise: Promise<void>;
  }

  export interface PDFPageProxy {
    getViewport(parameters: { scale: number }): { width: number; height: number };
    render(parameters: {
      canvasContext: CanvasRenderingContext2D;
      viewport: unknown;
    }): RenderTask;
  }

  export interface PDFDocumentProxy {
    numPages: number;
    getPage(pageNumber: number): Promise<PDFPageProxy>;
  }

  export function getDocument(source: string | { url: string }): {
    promise: Promise<PDFDocumentProxy>;
  };
}
