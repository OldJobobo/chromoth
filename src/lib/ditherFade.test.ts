import { describe, expect, it } from "vitest";
import {
  applyDitherFadesToUserTracks,
  detectDitherFadeFlags,
  resizeTimelineTracksWithFades,
  stripDitherFadesFromConfig,
} from "./ditherFade";
import type { PipelineConfig } from "../types";

function makeBaseConfig(overrides?: Partial<PipelineConfig>): PipelineConfig {
  return {
    version: 2,
    mode: "dither",
    preAdjust: { brightness: 0.1, contrast: 0, gamma: 1, saturation: 0, invert: false },
    algorithm: {
      id: "atkinson",
      scale: 2,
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
      neoGlow: {
        enabled: false,
        color: [120, 255, 130],
        direction: 90,
        speed: 1,
        length: 0.25,
        brightness: 1.5,
        baseVisibility: 0.35,
      },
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
    compositor: {
      blend: "normal",
      opacity: 1,
      mask: "none",
      maskThreshold: 0.45,
      maskSoftness: 0.18,
      invertMask: false,
    },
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
      tracks: [],
      modulators: [],
    },
    ...overrides,
  };
}

describe("ditherFade helpers", () => {
  it("rebuilds active In+Out fade cleanly onto a 2-frame import (clearing outEnabled and fitting [0, 1])", () => {
    const base = makeBaseConfig();
    const withBoth = applyDitherFadesToUserTracks(base, [], [], [], true, true, 12);
    const prev: PipelineConfig = {
      ...base,
      timeline: {
        ...base.timeline,
        tracks: withBoth.tracks,
        ditherFade: withBoth.ditherFade,
      },
    };
    expect(prev.timeline.tracks.find((t) => t.param === "brightness")?.keyframes.map((k) => k.frame)).toEqual([
      0, 12, 35, 47,
    ]);

    // Simulate importing a 2-frame video (nextEnd = 1)
    const resized = resizeTimelineTracksWithFades(prev, 1);
    expect(resized.ditherFade?.inEnabled).toBe(true);
    expect(resized.ditherFade?.outEnabled).toBe(false);
    expect(resized.tracks.find((t) => t.param === "brightness")?.keyframes).toEqual([
      { frame: 0, value: -0.78, easing: "ease_in_out" },
      { frame: 1, value: 0.1, easing: "ease_in_out" },
    ]);
    expect(resized.tracks.find((t) => t.param === "scale")?.keyframes).toEqual([
      { frame: 0, value: 6, easing: "ease_in_out" },
      { frame: 1, value: 2, easing: "ease_in_out" },
    ]);

    const flags = detectDitherFadeFlags({
      ...prev,
      timeline: {
        ...prev.timeline,
        totalFrames: 2,
        trimStart: 0,
        trimEnd: 1,
        tracks: resized.tracks,
        ditherFade: resized.ditherFade,
      },
    });
    expect(flags).toEqual({ hasDitherIn: true, hasDitherOut: false });
  });

  it("disables fades cleanly on a 1-frame import without emitting out-of-range keys", () => {
    const base = makeBaseConfig();
    const withIn = applyDitherFadesToUserTracks(
      base,
      [],
      [{ frame: 30, value: 0.55, easing: "linear" }],
      [],
      true,
      false,
      12
    );
    const prev: PipelineConfig = {
      ...base,
      timeline: {
        ...base.timeline,
        tracks: withIn.tracks,
        ditherFade: withIn.ditherFade,
      },
    };

    const resized = resizeTimelineTracksWithFades(prev, 0);
    expect(resized.ditherFade).toBeNull();
    expect(resized.tracks.find((t) => t.param === "brightness")?.keyframes).toEqual([
      { frame: 0, value: 0.55, easing: "linear" },
    ]);
    expect(resized.tracks.find((t) => t.param === "scale")).toBeUndefined();
  });

  it("strips legacy scale fade at baseScale=11 (12 -> 11) cleanly while preserving linear authored keys", () => {
    const cfg = makeBaseConfig({
      algorithm: { ...makeBaseConfig().algorithm, scale: 11 },
      timeline: {
        ...makeBaseConfig().timeline,
        tracks: [
          {
            param: "brightness",
            keyframes: [
              { frame: 0, value: -0.78, easing: "ease_in_out" },
              { frame: 4, value: 0.11, easing: "linear" },
              { frame: 12, value: 0.1, easing: "ease_in_out" },
            ],
          },
          {
            param: "scale",
            keyframes: [
              { frame: 0, value: 12, easing: "ease_in_out" },
              { frame: 6, value: 11, easing: "linear" },
              { frame: 12, value: 11, easing: "ease_in_out" },
            ],
          },
        ],
      },
    });

    const stripped = stripDitherFadesFromConfig(cfg, true, false);
    expect(stripped.baseBrightnessKfs).toEqual([{ frame: 4, value: 0.11, easing: "linear" }]);
    expect(stripped.baseScaleKfs).toEqual([{ frame: 6, value: 11, easing: "linear" }]);
  });

  it("handles legacy short-video import (2-frame and 1-frame) without clamping stale fade keys onto frame 0/1", () => {
    const legacyBoth = makeBaseConfig({
      timeline: {
        ...makeBaseConfig().timeline,
        ditherFade: undefined,
        tracks: [
          {
            param: "brightness",
            keyframes: [
              { frame: 0, value: -0.78, easing: "ease_in_out" },
              { frame: 12, value: 0.1, easing: "ease_in_out" },
              { frame: 35, value: 0.1, easing: "ease_in_out" },
              { frame: 47, value: -0.78, easing: "ease_in_out" },
            ],
          },
          {
            param: "scale",
            keyframes: [
              { frame: 0, value: 6, easing: "ease_in_out" },
              { frame: 12, value: 2, easing: "ease_in_out" },
              { frame: 35, value: 2, easing: "ease_in_out" },
              { frame: 47, value: 6, easing: "ease_in_out" },
            ],
          },
        ],
      },
    });

    const twoFrame = resizeTimelineTracksWithFades(legacyBoth, 1);
    expect(twoFrame.ditherFade?.inEnabled).toBe(true);
    expect(twoFrame.ditherFade?.outEnabled).toBe(false);
    expect(twoFrame.tracks.find((t) => t.param === "brightness")?.keyframes).toEqual([
      { frame: 0, value: -0.78, easing: "ease_in_out" },
      { frame: 1, value: 0.1, easing: "ease_in_out" },
    ]);
    expect(twoFrame.tracks.find((t) => t.param === "scale")?.keyframes).toEqual([
      { frame: 0, value: 6, easing: "ease_in_out" },
      { frame: 1, value: 2, easing: "ease_in_out" },
    ]);

    const oneFrame = resizeTimelineTracksWithFades(legacyBoth, 0);
    expect(oneFrame.ditherFade).toBeNull();
    expect(oneFrame.tracks).toEqual([]);
  });

  it("refuses to emit fade keys on a 1-frame clip (span < 1)", () => {
    const oneFrameCfg = makeBaseConfig({
      timeline: {
        ...makeBaseConfig().timeline,
        totalFrames: 1,
        trimStart: 0,
        trimEnd: 0,
        tracks: [],
      },
    });
    const res = applyDitherFadesToUserTracks(oneFrameCfg, [], [], [], true, false, 12);
    expect(res.ditherFade).toBeNull();
    expect(res.tracks).toEqual([]);
  });

  it("handles legacy short-video import at dark base brightness (-0.6) cleanly", () => {
    const darkLegacy = makeBaseConfig({
      preAdjust: { ...makeBaseConfig().preAdjust, brightness: -0.6 },
      timeline: {
        ...makeBaseConfig().timeline,
        ditherFade: undefined,
        tracks: [
          {
            param: "brightness",
            keyframes: [
              { frame: 0, value: -0.78, easing: "ease_in_out" },
              { frame: 12, value: -0.6, easing: "ease_in_out" },
              { frame: 35, value: -0.6, easing: "ease_in_out" },
              { frame: 47, value: -0.78, easing: "ease_in_out" },
            ],
          },
          {
            param: "scale",
            keyframes: [
              { frame: 0, value: 6, easing: "ease_in_out" },
              { frame: 12, value: 2, easing: "ease_in_out" },
              { frame: 35, value: 2, easing: "ease_in_out" },
              { frame: 47, value: 6, easing: "ease_in_out" },
            ],
          },
        ],
      },
    });

    const twoFrame = resizeTimelineTracksWithFades(darkLegacy, 1);
    expect(twoFrame.ditherFade?.inEnabled).toBe(true);
    expect(twoFrame.ditherFade?.outEnabled).toBe(false);
    expect(twoFrame.tracks.find((t) => t.param === "brightness")?.keyframes).toEqual([
      { frame: 0, value: -0.78, easing: "ease_in_out" },
      { frame: 1, value: -0.6, easing: "ease_in_out" },
    ]);
    expect(twoFrame.tracks.find((t) => t.param === "scale")?.keyframes).toEqual([
      { frame: 0, value: 6, easing: "ease_in_out" },
      { frame: 1, value: 2, easing: "ease_in_out" },
    ]);

    const oneFrame = resizeTimelineTracksWithFades(darkLegacy, 0);
    expect(oneFrame.ditherFade).toBeNull();
    expect(oneFrame.tracks).toEqual([]);
  });
});
