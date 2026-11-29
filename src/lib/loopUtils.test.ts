import { describe, expect, it } from "vitest";
import { clampAndDedupeKeyframes, snapConfigToSeamlessLoop } from "./loopUtils";
import type { PipelineConfig } from "../types";

function makeBaseConfig(): PipelineConfig {
  return {
    version: 2,
    mode: "dither",
    preAdjust: { brightness: 0, contrast: 0, gamma: 1, saturation: 0, invert: false },
    algorithm: {
      id: "atkinson",
      scale: 1,
      cellSize: 4,
      angle: 45,
      threshold: 0,
      diffusionStrength: 1,
      patternSpread: 0.85,
      glitchAmount: 0.5,
      glitchFrequency: 2,
      serpentine: true,
    },
    ascii: {
      charsetId: "classic_standard",
      customChars: "",
      cellSize: 10,
      charOffset: 0,
      depth: 10,
      bgColor: [10, 11, 14],
      singleColor: null,
      neoGlow: { enabled: false, color: [120, 255, 130], direction: 90, speed: 1, length: 0.25, brightness: 1.5, baseVisibility: 0.35 },
    },
    shapeShifter: {
      cellSize: 12,
      distribution: "grid",
      jitter: 0.35,
      warpAmount: 0.35,
      warpFrequency: 2,
      lumaScale: false,
      edgeRotate: false,
      bgColor: [10, 11, 14],
      bands: [],
      customShapes: [],
    },
    riso: {
      paperStock: "warm_cream",
      customPaper: null,
      separation: "auto_spot",
      cellSize: 5,
      overprint: 0.88,
      paperGrain: 0.35,
      misregDrift: 0,
      stepFrames: 2,
      syncPalette: true,
      drums: [],
    },
    plotter: {
      algorithm: "line_raster",
      spacing: 7,
      minStroke: 0.6,
      maxStroke: 3.4,
      angle: 0,
      curvature: 0.45,
      threshold: 0.08,
      iterations: 4,
      drawProgress: 1,
      inkColor: [22, 22, 26],
      bgColor: [246, 242, 232],
      useSourceColor: false,
      invertTone: false,
    },
    color: {
      paletteId: "acid_thermal",
      customColors: null,
      depth: 5,
      mode: "nearest_oklab",
      rampBehavior: "interpolate",
      reverseRamp: false,
      preserveAlpha: true,
    },
    effectStack: [],
    compositor: { blend: "normal", opacity: 1, mask: "none", maskThreshold: 0.45, maskSoftness: 0.18, invertMask: false },
    generator: {
      enabled: false,
      kind: "kinetic_type",
      layout: "wave",
      text: "CHROMOTH",
      subtext: "",
      scale: 1,
      distortion: 0.45,
      angle: 12,
      speed: 1,
      seed: 42,
      colorA: [244, 244, 240],
      colorB: [208, 255, 68],
      bgColor: [0, 0, 0],
    },
    temporal: { enabled: false, pattern: "blue_noise_shift", amount: 0.25, speed: 1, seed: 42 },
    timeline: {
      fps: 24,
      totalFrames: 48,
      trimStart: 0,
      trimEnd: 47,
      loopMode: "normal",
      loopBlendFrames: 16,
      tracks: [
        {
          param: "brightness",
          keyframes: [
            { frame: 0, value: 0, easing: "linear" },
            { frame: 47, value: 0.2, easing: "linear" },
            { frame: 70, value: 0.5, easing: "linear" },
            { frame: 95, value: 0.8, easing: "linear" },
          ],
        },
      ],
      modulators: [],
    },
  };
}

describe("loopUtils keyframe deduplication", () => {
  it("clamps out-of-range keys and guarantees unique frames", () => {
    const { keyframes, changed } = clampAndDedupeKeyframes(
      [
        { frame: 0, value: 0, easing: "linear" },
        { frame: 47, value: 0.2, easing: "linear" },
        { frame: 70, value: 0.5, easing: "linear" },
        { frame: 95, value: 0.8, easing: "linear" },
      ],
      47
    );
    expect(changed).toBe(true);
    expect(keyframes.map((k) => k.frame)).toEqual([0, 47]);
    expect(keyframes[1].value).toBe(0.8);
  });

  it("snapConfigToSeamlessLoop never leaves duplicate frames after clamping shortened timelines", () => {
    const cfg = makeBaseConfig();
    const { config } = snapConfigToSeamlessLoop(cfg);
    const kfs = config.timeline.tracks[0].keyframes;
    const uniqueFrames = new Set(kfs.map((k) => k.frame));
    expect(uniqueFrames.size).toBe(kfs.length);
    expect(kfs[0].value).toBeCloseTo(kfs[kfs.length - 1].value);
  });
});
