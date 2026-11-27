import { describe, expect, it } from "vitest";
import {
  clampZoom,
  computeFitTransform,
  computeSplitRatio,
  MAX_ZOOM,
  MIN_ZOOM,
  zoomAroundCenterOffset,
} from "./viewportGeometry";

describe("viewportGeometry", () => {
  it("clamps zoom within optical bounds", () => {
    expect(clampZoom(0.001)).toBe(MIN_ZOOM);
    expect(clampZoom(100)).toBe(MAX_ZOOM);
    expect(clampZoom(2.5)).toBe(2.5);
  });

  it("fits large images cleanly inside viewport with padding", () => {
    const tf = computeFitTransform(
      { width: 1000, height: 800 },
      { width: 2000, height: 1000 },
      50
    );
    expect(tf.panX).toBe(0);
    expect(tf.panY).toBe(0);
    expect(tf.zoom).toBeCloseTo(900 / 2000, 5);
  });

  it("preserves image point under cursor when zooming", () => {
    const start = { zoom: 1, panX: 20, panY: -10 };
    const cx = 120;
    const cy = 60;
    // Image-space coordinate under cursor before zoom
    const imgXBefore = (cx - start.panX) / start.zoom;
    const imgYBefore = (cy - start.panY) / start.zoom;

    const next = zoomAroundCenterOffset(start, 2.5, cx, cy);
    const imgXAfter = (cx - next.panX) / next.zoom;
    const imgYAfter = (cy - next.panY) / next.zoom;

    expect(imgXAfter).toBeCloseTo(imgXBefore, 5);
    expect(imgYAfter).toBeCloseTo(imgYBefore, 5);
  });

  it("clamps split wipe ratio cleanly", () => {
    expect(computeSplitRatio(100, 100, 500)).toBe(0.02);
    expect(computeSplitRatio(350, 100, 500)).toBeCloseTo(0.5, 5);
    expect(computeSplitRatio(900, 100, 500)).toBe(0.98);
  });
});
