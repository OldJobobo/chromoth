import { describe, expect, it } from "vitest";
import {
  applyKnobDragDelta,
  clampKnobValue,
  snapKnobStep,
} from "../components/RotaryKnob";

describe("RotaryKnob drag and snapping math", () => {
  it("snaps cleanly without floating-point noise and respects bounds", () => {
    expect(snapKnobStep(0.30000000000004, 0, 1, 0.02)).toBe(0.3);
    expect(snapKnobStep(1.5, 0, 1, 0.05)).toBe(1);
    expect(snapKnobStep(-2.5, -1, 1, 0.02)).toBe(-1);
    expect(snapKnobStep(14.6, 2, 32, 1)).toBe(15);
  });

  it("supports smooth incremental drag with zero jump when toggling Shift fine mode", () => {
    // Drag 80px up (half sweep at normal sensitivity 160 -> +0.5)
    const mid = applyKnobDragDelta(0, 0, 80, 0, 1, false);
    expect(mid).toBeCloseTo(0.5, 4);

    // Engage Shift mid-drag and move 60px more -> adds +0.1 instead of snapping backwards
    const fine = applyKnobDragDelta(mid, 0, 60, 0, 1, true);
    expect(fine).toBeCloseTo(0.6, 4);
  });

  it("clamps immediately at bounds so reversing direction has zero dead-zone", () => {
    const pinnedMax = applyKnobDragDelta(0.95, 0, 200, 0, 1, false);
    expect(pinnedMax).toBe(1);

    // Dragging down 16px immediately moves down from 1.0 by 0.1
    const reversed = applyKnobDragDelta(pinnedMax, 0, -16, 0, 1, false);
    expect(reversed).toBeCloseTo(0.9, 4);
    expect(clampKnobValue(reversed, 0, 1)).toBeCloseTo(0.9, 4);
  });
});
