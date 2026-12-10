import { describe, expect, it } from "vitest";
import type { PrintMarksConfig } from "../types";
import {
  buildPrintMarksSvgGeometry,
  computePrintSheetLayout,
  isPrintMarksActive,
} from "./printMarksLayout";

describe("printMarksLayout", () => {
  it("computes exact bleed, slug, tonboSep, and total sheet dimensions for 3mm @ 300 DPI", () => {
    const marks: PrintMarksConfig = {
      cropMarks: "japanese_tonbo",
      bleedMm: 3,
      dpi: 300,
      registrationMarks: true,
      showTrimBox: false,
    };

    const layout = computePrintSheetLayout(960, 680, marks);
    expect(layout.bleedPx).toBe(35);
    expect(layout.slugPx).toBe(118);
    expect(layout.tonboSep).toBe(35);
    expect(layout.totalW).toBe(960 + 2 * (35 + 118));
    expect(layout.totalH).toBe(680 + 2 * (35 + 118));
    expect(layout.trimX0).toBe(153);
    expect(layout.trimY0).toBe(153);
    expect(layout.bleedX0).toBe(118);
    expect(layout.bleedY0).toBe(118);
    expect(layout.bleedW).toBe(960 + 70);
    expect(layout.bleedH).toBe(680 + 70);
  });

  it("uses fallback tonboSep >= 6 when bleedMm is 0", () => {
    const marks: PrintMarksConfig = {
      cropMarks: "japanese_tonbo",
      bleedMm: 0,
      dpi: 300,
      registrationMarks: true,
      showTrimBox: false,
    };

    const layout = computePrintSheetLayout(960, 680, marks);
    expect(layout.bleedPx).toBe(0);
    expect(layout.tonboSep).toBeGreaterThanOrEqual(6);
    expect(layout.tonboSep).toBe(24);
  });

  it("generates 4 registration circles for standard and 0 circles + 4 reg/crop paths for japanese_tonbo", () => {
    const standardMarks: PrintMarksConfig = {
      cropMarks: "standard",
      bleedMm: 3,
      dpi: 300,
      registrationMarks: true,
      showTrimBox: false,
    };
    const standardLayout = computePrintSheetLayout(960, 680, standardMarks);
    const standardGeo = buildPrintMarksSvgGeometry(standardLayout, standardMarks);

    expect(standardGeo.cropPaths).toHaveLength(1);
    expect(standardGeo.registrationCircles).toHaveLength(4);
    expect(standardGeo.registrationPaths).toHaveLength(4);

    const tonboMarks: PrintMarksConfig = {
      ...standardMarks,
      cropMarks: "japanese_tonbo",
    };
    const tonboLayout = computePrintSheetLayout(960, 680, tonboMarks);
    const tonboGeo = buildPrintMarksSvgGeometry(tonboLayout, tonboMarks);

    expect(tonboGeo.registrationCircles).toHaveLength(0);
    expect(tonboGeo.registrationPaths).toHaveLength(4);
    expect(tonboGeo.cropPaths).toHaveLength(4);
  });

  it("selects dark markColor on light paper and light markColor on dark paper", () => {
    const lightMarks: PrintMarksConfig = {
      cropMarks: "standard",
      bleedMm: 3,
      dpi: 300,
      registrationMarks: false,
      showTrimBox: false,
      paperColor: [255, 255, 255],
    };
    const layout = computePrintSheetLayout(400, 300, lightMarks);
    const lightGeo = buildPrintMarksSvgGeometry(layout, lightMarks);
    expect(lightGeo.markColor).toBe("#121216");
    expect(lightGeo.paperColor).toBe("#ffffff");

    const darkMarks: PrintMarksConfig = {
      ...lightMarks,
      paperColor: [18, 20, 24],
    };
    const darkGeo = buildPrintMarksSvgGeometry(layout, darkMarks);
    expect(darkGeo.markColor).toBe("#EEEEF2");
    expect(darkGeo.paperColor).toBe("#121418");
  });

  it("populates trimBox only when showTrimBox is true", () => {
    const base: PrintMarksConfig = {
      cropMarks: "none",
      bleedMm: 0,
      dpi: 300,
      registrationMarks: false,
      showTrimBox: false,
    };
    expect(isPrintMarksActive(base)).toBe(false);

    const hiddenLayout = computePrintSheetLayout(960, 680, base);
    expect(buildPrintMarksSvgGeometry(hiddenLayout, base).trimBox).toBeNull();

    const shown: PrintMarksConfig = { ...base, showTrimBox: true };
    expect(isPrintMarksActive(shown)).toBe(true);

    const shownLayout = computePrintSheetLayout(960, 680, shown);
    expect(shownLayout.slugPx).toBe(16);
    expect(buildPrintMarksSvgGeometry(shownLayout, shown).trimBox).toEqual({
      x: shownLayout.trimX0,
      y: shownLayout.trimY0,
      width: 960,
      height: 680,
    });
  });
});
