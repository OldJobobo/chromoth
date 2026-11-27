export interface ViewportTransform {
  zoom: number;
  panX: number;
  panY: number;
}

export interface Size2D {
  width: number;
  height: number;
}

export const MIN_ZOOM = 0.1;
export const MAX_ZOOM = 24;

export function clampZoom(zoom: number): number {
  return Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, zoom));
}

/**
 * Computes a centered fit transform with padding around the image.
 */
export function computeFitTransform(
  viewport: Size2D,
  image: Size2D,
  padding = 48
): ViewportTransform {
  if (
    viewport.width <= 0 ||
    viewport.height <= 0 ||
    image.width <= 0 ||
    image.height <= 0
  ) {
    return { zoom: 1, panX: 0, panY: 0 };
  }
  const availW = Math.max(32, viewport.width - padding * 2);
  const availH = Math.max(32, viewport.height - padding * 2);
  const fitZoom = clampZoom(Math.min(availW / image.width, availH / image.height, 1.5));
  return {
    zoom: fitZoom,
    panX: 0,
    panY: 0,
  };
}

/**
 * Zooms around a cursor position expressed relative to the viewport center.
 */
export function zoomAroundCenterOffset(
  current: ViewportTransform,
  nextZoomRaw: number,
  cursorOffsetX: number,
  cursorOffsetY: number
): ViewportTransform {
  const nextZoom = clampZoom(nextZoomRaw);
  const ratio = nextZoom / current.zoom;
  return {
    zoom: nextZoom,
    panX: cursorOffsetX - (cursorOffsetX - current.panX) * ratio,
    panY: cursorOffsetY - (cursorOffsetY - current.panY) * ratio,
  };
}

/**
 * Clamps a split-comparison wipe position in `[0.02, 0.98]`.
 */
export function computeSplitRatio(
  clientX: number,
  imageLeft: number,
  imageWidth: number
): number {
  if (imageWidth <= 0) return 0.5;
  const raw = (clientX - imageLeft) / imageWidth;
  return Math.min(0.98, Math.max(0.02, raw));
}
