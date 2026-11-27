import { describe, expect, it } from "vitest";
import { computeLfoCycles, easeT, sampleTrackValue } from "../components/TimelineDock";
import { effectiveLoopFrameCount, snapConfigToSeamlessLoop } from "./loopUtils";
import type { Keyframe, PipelineConfig } from "../types";

describe("timeline interpolation parity with Rust core", () => {
  it("uses cubic smoothstep for ease_in_out matching temporal.rs", () => {
    expect(easeT(0, "ease_in_out")).toBe(0);
    expect(easeT(0.25, "ease_in_out")).toBeCloseTo(0.15625, 6);
    expect(easeT(0.5, "ease_in_out")).toBeCloseTo(0.5, 6);
    expect(easeT(0.75, "ease_in_out")).toBeCloseTo(0.84375, 6);
    expect(easeT(1, "ease_in_out")).toBe(1);
  });

  it("evaluates exact interior Step keyframes at their own value", () => {
    const kfs: Keyframe[] = [
      { frame: 0, value: 0, easing: "step" },
      { frame: 10, value: 1, easing: "step" },
      { frame: 20, value: 0.25, easing: "step" },
    ];
    expect(sampleTrackValue(kfs, 0)).toBe(0);
    expect(sampleTrackValue(kfs, 9)).toBe(0);
    expect(sampleTrackValue(kfs, 10)).toBe(1);
    expect(sampleTrackValue(kfs, 19)).toBe(1);
    expect(sampleTrackValue(kfs, 20)).toBe(0.25);
  });

  it("computes musical LFO beat-sync cycle multipliers matching modulators.rs", () => {
    // At 120 BPM (2 beats/sec), 1 second (frame 24 at 24fps):
    // quarter = 2.0, half = 1.0, bar1 = 0.5, bar2 = 0.25 (8x slower than quarter!)
    expect(computeLfoCycles("quarter", 1, 120, 24, 48, 24)).toBeCloseTo(2.0, 6);
    expect(computeLfoCycles("half", 1, 120, 24, 48, 24)).toBeCloseTo(1.0, 6);
    expect(computeLfoCycles("bar1", 1, 120, 24, 48, 24)).toBeCloseTo(0.5, 6);
    expect(computeLfoCycles("bar2", 1, 120, 24, 48, 24)).toBeCloseTo(0.25, 6);
    expect(computeLfoCycles("loop_cycles", 2, 120, 24, 48, 24)).toBeCloseTo(1.0, 6);
  });

  it("computes Ping-Pong and Crossfade loop frame counts and snaps configs cleanly", () => {
    expect(effectiveLoopFrameCount(0, 47, "normal", 16, false)).toBe(48);
    expect(effectiveLoopFrameCount(0, 47, "ping_pong", 16, false)).toBe(94);
    expect(effectiveLoopFrameCount(0, 47, "seamless_crossfade", 16, false)).toBe(48);
    expect(effectiveLoopFrameCount(0, 47, "seamless_crossfade", 16, true)).toBe(32);

    const cfg = {
      mode: "dither",
      riso: { stepFrames: 2 },
      generator: { enabled: false, speed: 1.3 },
      temporal: { enabled: true, speed: 1.7 },
      effectStack: [
        {
          id: "fx1",
          enabled: true,
          mix: 1,
          params: { kind: "corona_pulse", intensity: 1, radius: 20, threshold: 0.5, rings: 3, speed: 1.4, tint: null },
        },
      ],
      timeline: {
        fps: 24,
        totalFrames: 48,
        trimStart: 0,
        trimEnd: 47,
        tracks: [
          {
            param: "brightness",
            keyframes: [
              { frame: 0, value: -0.2, easing: "linear" },
              { frame: 47, value: 0.3, easing: "linear" },
            ],
          },
        ],
        modulators: [
          {
            id: "m1",
            enabled: true,
            source: { kind: "lfo", waveform: "sine", sync: "free_hz", rate: 1.6, bpm: 120, phase: 0 },
            target: { kind: "param", param: "contrast" },
            depth: 0.4,
            bias: 0,
          },
        ],
      },
    } as unknown as PipelineConfig;

    const { config: snapped, changes } = snapConfigToSeamlessLoop(cfg);
    expect(changes).toBeGreaterThanOrEqual(4);
    expect(snapped.temporal.speed).toBe(2);
    expect(snapped.timeline.tracks[0].keyframes[snapped.timeline.tracks[0].keyframes.length - 1].value).toBe(-0.2);
    expect(snapped.timeline.modulators?.[0].source.kind === "lfo" && snapped.timeline.modulators[0].source.sync).toBe("loop_cycles");
  });
});
