// @vitest-environment happy-dom
import { StrictMode, act, useState } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { TimelineDock } from "./TimelineDock";
import type { PipelineConfig, SourceInfo } from "../types";

(globalThis as unknown as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let container: HTMLDivElement;
let root: Root;

beforeEach(() => {
  container = document.createElement("div");
  document.body.appendChild(container);
  root = createRoot(container);
});

afterEach(() => {
  act(() => {
    root.unmount();
  });
  container.remove();
});

const MOCK_SOURCE: SourceInfo = {
  sourceId: 1,
  name: "test.png",
  width: 800,
  height: 600,
  originalDataUrl: "",
  isVideo: false,
  frameCount: 1,
  fps: 24,
  truncated: false,
  audioTrack: null,
};

function makeConfig(overrides?: Partial<PipelineConfig>): PipelineConfig {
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
    effectStack: [
      { id: "fx_bypassed", enabled: false, mix: 0.5, params: { kind: "epsilon_glow", threshold: 0.6, radius: 10, intensity: 0.8, softKnee: 0.1, tint: null } },
      { id: "fx_a", enabled: true, mix: 1, params: { kind: "chromatic_aberration", offsetX: 2, offsetY: 0, radial: 0.2, mix: 0.5 } },
      { id: "fx_b", enabled: true, mix: 1, params: { kind: "scanline_melt", amount: 0.2, wavelength: 20, speed: 1, scanGlow: 0.5, chromaSplit: 2, stepFrames: 2 } },
    ],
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
      fps: 25,
      totalFrames: 48,
      trimStart: 0,
      trimEnd: 47,
      loopMode: "normal",
      loopBlendFrames: 16,
      tracks: [
        {
          param: "brightness",
          keyframes: [
            { frame: 0, value: 0.2, easing: "linear" },
            { frame: 9, value: 0.5, easing: "linear" },
            { frame: 22, value: -0.1, easing: "linear" },
          ],
        },
        {
          param: "scale",
          keyframes: [
            { frame: 5, value: 3, easing: "linear" },
            { frame: 20, value: 6, easing: "linear" },
          ],
        },
        {
          param: "fx_mix",
          targetFxId: "fx_bypassed",
          keyframes: [
            { frame: 0, value: 0.25, easing: "linear" },
            { frame: 24, value: 0.75, easing: "linear" },
          ],
        },
      ],
      modulators: [],
    },
    ...overrides,
  };
}

function Harness({ initial, onSnapshot }: { initial: PipelineConfig; onSnapshot: (c: PipelineConfig) => void }) {
  const [cfg, setCfg] = useState(initial);
  const [frame, setFrame] = useState(0);
  onSnapshot(cfg);
  return (
    <TimelineDock
      source={MOCK_SOURCE}
      audioTrack={null}
      config={cfg}
      currentFrame={frame}
      isPlaying={false}
      isAnimExporting={false}
      lastAnimExport={null}
      onSeekFrame={setFrame}
      onTogglePlay={() => {}}
      onChangeConfig={setCfg}
      onOpenAnimExport={() => {}}
      onQuickReExportAnim={() => {}}
      onImportAudio={() => {}}
      onClearAudio={() => {}}
    />
  );
}

describe("TimelineDock interactions & non-destructive edits", () => {
  it("displays non-preset FPS (25 fps) and commits dropdown options only on Enter, cancelling on Escape", () => {
    let latest = makeConfig();
    act(() => {
      root.render(<Harness initial={latest} onSnapshot={(c) => { latest = c; }} />);
    });

    const fpsBtn = container.querySelector('button[title="Playback & export FPS"]') as HTMLButtonElement;
    expect(fpsBtn.textContent).toContain("25 fps");

    // Open FPS dropdown, ArrowDown to next option (30 fps), then press Escape -> stays 25 fps
    act(() => {
      fpsBtn.focus();
      fpsBtn.click();
    });
    const anchor = fpsBtn.closest(".tl-dd-anchor") as HTMLElement;
    act(() => {
      anchor.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true, cancelable: true }));
    });
    expect(latest.timeline.fps).toBe(25);
    act(() => {
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    });
    expect(latest.timeline.fps).toBe(25);

    // Re-open, ArrowDown once (25 -> 30 fps), press Enter -> commits 30 fps
    act(() => {
      fpsBtn.click();
    });
    act(() => {
      anchor.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true, cancelable: true }));
    });
    act(() => {
      anchor.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    });
    expect(latest.timeline.fps).toBe(30);
    expect(fpsBtn.textContent).toContain("30 fps");
  });

  it("preserves hand-authored brightness and scale keys when toggling Dither In on and off", () => {
    let latest = makeConfig();
    act(() => {
      root.render(<Harness initial={latest} onSnapshot={(c) => { latest = c; }} />);
    });

    const ditherInBtn = Array.from(container.querySelectorAll("button")).find(
      (b) => b.textContent?.trim() === "Dither In"
    ) as HTMLButtonElement;
    expect(ditherInBtn).toBeDefined();

    // Enable Dither In -> user keys at 9, 22 (brightness) and 5, 20 (scale) remain
    act(() => {
      ditherInBtn.click();
    });
    const bOn = latest.timeline.tracks.find((t) => t.param === "brightness")!;
    const sOn = latest.timeline.tracks.find((t) => t.param === "scale")!;
    expect(bOn.keyframes.map((k) => k.frame)).toEqual([0, 9, 12, 22]);
    expect(sOn.keyframes.map((k) => k.frame)).toEqual([0, 5, 12, 20]);

    // Toggle Dither In OFF -> original [0, 9, 22] and [5, 20] are fully restored!
    act(() => {
      ditherInBtn.click();
    });
    const bOff = latest.timeline.tracks.find((t) => t.param === "brightness")!;
    const sOff = latest.timeline.tracks.find((t) => t.param === "scale")!;
    expect(bOff.keyframes.map((k) => k.frame)).toEqual([0, 9, 22]);
    expect(bOff.keyframes[0].value).toBeCloseTo(0.2);
    expect(sOff.keyframes.map((k) => k.frame)).toEqual([5, 20]);
  });

  it("Crossfade FX preserves fx_mix tracks on bypassed layers", () => {
    let latest = makeConfig();
    act(() => {
      root.render(<Harness initial={latest} onSnapshot={(c) => { latest = c; }} />);
    });

    const xfadeBtn = Array.from(container.querySelectorAll("button")).find(
      (b) => b.textContent?.trim() === "Crossfade FX"
    ) as HTMLButtonElement;
    expect(xfadeBtn).toBeDefined();

    act(() => {
      xfadeBtn.click();
    });
    const bypassedTrack = latest.timeline.tracks.find(
      (t) => t.param === "fx_mix" && t.targetFxId === "fx_bypassed"
    );
    expect(bypassedTrack).toBeDefined();
    expect(bypassedTrack!.keyframes.map((k) => k.frame)).toEqual([0, 24]);
  });

  it("Dither In/Out survives root StrictMode, remount fade duration, project switch, legacy fade removal, shortening, clear-all, and trim 0-1", () => {
    let latest = makeConfig();
    let setExternalCfg!: (c: PipelineConfig) => void;
    let setVisible!: (v: boolean) => void;

    function StrictRemountHarness() {
      const [cfg, setCfg] = useState(latest);
      const [show, setShow] = useState(true);
      const [frame, setFrame] = useState(0);
      latest = cfg;
      setExternalCfg = setCfg;
      setVisible = setShow;
      return show ? (
        <TimelineDock
          source={MOCK_SOURCE}
          audioTrack={null}
          config={cfg}
          currentFrame={frame}
          isPlaying={false}
          isAnimExporting={false}
          lastAnimExport={null}
          onSeekFrame={setFrame}
          onTogglePlay={() => {}}
          onChangeConfig={setCfg}
          onOpenAnimExport={() => {}}
          onQuickReExportAnim={() => {}}
          onImportAudio={() => {}}
          onClearAudio={() => {}}
        />
      ) : null;
    }

    // Wrap the STATE OWNER itself inside <StrictMode> so React double-invokes setCfg updaters
    act(() => {
      root.render(
        <StrictMode>
          <StrictRemountHarness />
        </StrictMode>
      );
    });

    const getBtn = (label: string) =>
      Array.from(container.querySelectorAll("button")).find((b) => b.textContent?.trim() === label) as HTMLButtonElement;

    // 1. Enable Dither In under root StrictMode, change fade to 6f, hide/reopen timeline -> stays Fade 6f, toggle off restores exact keys!
    act(() => {
      getBtn("Dither In").click();
    });
    const fadeBtn = container.querySelector('button[title="Dither In / Out transition duration"]') as HTMLButtonElement;
    act(() => {
      fadeBtn.click();
    });
    const fade6Opt = Array.from(container.querySelectorAll('.tl-dd-item')).find((b) => b.textContent === "Fade 6f") as HTMLButtonElement;
    act(() => {
      fade6Opt.click();
    });
    expect(latest.timeline.ditherFade?.fadeFrames).toBe(6);

    act(() => {
      setVisible(false);
    });
    act(() => {
      setVisible(true);
    });
    const fadeBtnAfter = container.querySelector('button[title="Dither In / Out transition duration"]') as HTMLButtonElement;
    expect(fadeBtnAfter.textContent).toContain("Fade 6f");

    act(() => {
      getBtn("Dither In").click();
    });
    const bRestored = latest.timeline.tracks.find((t) => t.param === "brightness")!;
    expect(bRestored.keyframes.map((k) => k.frame)).toEqual([0, 9, 22]);
    expect(bRestored.keyframes[0].value).toBeCloseTo(0.2);

    // 2. Enable Dither In on Project A, switch to Project B (brightness 0.77 @ f0), toggle Dither In on/off -> Project B keeps 0.77!
    act(() => {
      getBtn("Dither In").click();
    });
    const projB = makeConfig({
      timeline: {
        ...makeConfig().timeline,
        tracks: [{ param: "brightness", keyframes: [{ frame: 0, value: 0.77, easing: "linear" }] }],
      },
    });
    act(() => {
      setExternalCfg(projB);
    });
    act(() => {
      getBtn("Dither In").click();
    });
    act(() => {
      getBtn("Dither In").click();
    });
    const bProjB = latest.timeline.tracks.find((t) => t.param === "brightness")!;
    expect(bProjB.keyframes[0].value).toBeCloseTo(0.77);

    // 3. Clear all keyframe tracks clears ditherFade so subsequent fade on/off never resurrects deleted keys
    act(() => {
      getBtn("Dither In").click();
    });
    const clearAllBtn = container.querySelector('button[title="Clear all keyframe tracks"]') as HTMLButtonElement;
    act(() => {
      clearAllBtn.click();
    });
    expect(latest.timeline.ditherFade).toBeNull();
    act(() => {
      getBtn("Dither In").click();
    });
    act(() => {
      getBtn("Dither In").click();
    });
    expect(latest.timeline.tracks.find((t) => t.param === "brightness")).toBeUndefined();

    // 4. Legacy fade without ditherFade metadata can be toggled OFF cleanly
    const legacyFade = makeConfig({
      timeline: {
        ...makeConfig().timeline,
        ditherFade: undefined,
        tracks: [
          {
            param: "brightness",
            keyframes: [
              { frame: 0, value: -0.78, easing: "ease_in_out" },
              { frame: 12, value: 0.1, easing: "ease_in_out" },
            ],
          },
          {
            param: "scale",
            keyframes: [
              { frame: 0, value: 6, easing: "ease_in_out" },
              { frame: 12, value: 2, easing: "ease_in_out" },
            ],
          },
        ],
      },
    });
    act(() => {
      setExternalCfg(legacyFade);
    });
    expect(getBtn("Dither In").className).toContain("btn-active");
    act(() => {
      getBtn("Dither In").click();
    });
    expect(getBtn("Dither In").className).not.toContain("btn-active");
    expect(latest.timeline.tracks.find((t) => t.param === "brightness")).toBeUndefined();

    // 5. Shortening 48 -> 24 after Dither Out with authored key at f47 clamps authored key to f23 cleanly (no f47 resurrection, no dark key left)
    const shortenCase = makeConfig({
      timeline: {
        ...makeConfig().timeline,
        totalFrames: 48,
        trimStart: 0,
        trimEnd: 47,
        tracks: [{ param: "brightness", keyframes: [{ frame: 47, value: 0.4, easing: "linear" }] }],
      },
    });
    act(() => {
      setExternalCfg(shortenCase);
    });
    act(() => {
      getBtn("Dither Out").click();
    });
    const lenBtn = container.querySelector('button[title="Still-image animation length"]') as HTMLButtonElement;
    act(() => {
      lenBtn.click();
    });
    const opt24 = Array.from(container.querySelectorAll('.tl-dd-item')).find((b) => b.textContent === "24 frames") as HTMLButtonElement;
    act(() => {
      opt24.click();
    });
    act(() => {
      getBtn("Dither Out").click();
    });
    expect(latest.timeline.tracks.find((t) => t.param === "brightness")?.keyframes).toEqual([
      { frame: 23, value: 0.4, easing: "linear" },
    ]);

    // 6. On trim 0-1, Dither In and Dither Out stay mutually exclusive and never emit negative frames
    const tinyTrim = makeConfig({
      timeline: {
        ...makeConfig().timeline,
        trimStart: 0,
        trimEnd: 1,
        tracks: [],
      },
    });
    act(() => {
      setExternalCfg(tinyTrim);
    });
    act(() => {
      getBtn("Dither In").click();
    });
    act(() => {
      getBtn("Dither Out").click();
    });
    expect(getBtn("Dither In").className).not.toContain("btn-active");
    expect(getBtn("Dither Out").className).toContain("btn-active");
    for (const tr of latest.timeline.tracks) {
      for (const kf of tr.keyframes) {
        expect(kf.frame).toBeGreaterThanOrEqual(0);
      }
    }
  });

  it("displays fractional FPS (23.976) accurately and confirming active length preserves trim", () => {
    let latest = makeConfig({
      timeline: {
        ...makeConfig().timeline,
        fps: 23.976,
        totalFrames: 48,
        trimStart: 7,
        trimEnd: 31,
      },
    });
    act(() => {
      root.render(<Harness initial={latest} onSnapshot={(c) => { latest = c; }} />);
    });

    const fpsBtn = container.querySelector('button[title="Playback & export FPS"]') as HTMLButtonElement;
    expect(fpsBtn.textContent).toContain("23.976 fps");

    const lenBtn = container.querySelector('button[title="Still-image animation length"]') as HTMLButtonElement;
    const anchor = lenBtn.closest(".tl-dd-anchor") as HTMLElement;
    act(() => {
      lenBtn.focus();
      lenBtn.click();
    });
    act(() => {
      anchor.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    });
    expect(latest.timeline.trimStart).toBe(7);
    expect(latest.timeline.trimEnd).toBe(31);
  });

  it("preserves authored f23 keys on 48->24 shorten with Dither Out, infers fadeFrames, and removes legacy fade without touching interior or unrelated scale keys", () => {
    let latest = makeConfig({
      timeline: {
        ...makeConfig().timeline,
        totalFrames: 48,
        trimStart: 0,
        trimEnd: 47,
        tracks: [
          { param: "brightness", keyframes: [{ frame: 23, value: 0.62, easing: "linear" }] },
          { param: "scale", keyframes: [{ frame: 23, value: 4, easing: "linear" }] },
        ],
      },
    });
    let setExternalCfg!: (c: PipelineConfig) => void;

    function EdgeHarness() {
      const [cfg, setCfg] = useState(latest);
      const [frame, setFrame] = useState(0);
      latest = cfg;
      setExternalCfg = setCfg;
      return (
        <TimelineDock
          source={MOCK_SOURCE}
          audioTrack={null}
          config={cfg}
          currentFrame={frame}
          isPlaying={false}
          isAnimExporting={false}
          lastAnimExport={null}
          onSeekFrame={setFrame}
          onTogglePlay={() => {}}
          onChangeConfig={setCfg}
          onOpenAnimExport={() => {}}
          onQuickReExportAnim={() => {}}
          onImportAudio={() => {}}
          onClearAudio={() => {}}
        />
      );
    }

    act(() => {
      root.render(
        <StrictMode>
          <EdgeHarness />
        </StrictMode>
      );
    });

    const getBtn = (label: string) =>
      Array.from(container.querySelectorAll("button")).find((b) => b.textContent?.trim() === label) as HTMLButtonElement;

    // 1. Dither Out + shorten 48->24 + toggle Out off -> preserves authored f23 keys (0.62 & 4)
    act(() => {
      getBtn("Dither Out").click();
    });
    const lenBtn = container.querySelector('button[title="Still-image animation length"]') as HTMLButtonElement;
    act(() => {
      lenBtn.click();
    });
    const opt24 = Array.from(container.querySelectorAll('.tl-dd-item')).find((b) => b.textContent === "24 frames") as HTMLButtonElement;
    act(() => {
      opt24.click();
    });
    act(() => {
      getBtn("Dither Out").click();
    });
    expect(latest.timeline.tracks.find((t) => t.param === "brightness")?.keyframes).toEqual([
      { frame: 23, value: 0.62, easing: "linear" },
    ]);
    expect(latest.timeline.tracks.find((t) => t.param === "scale")?.keyframes).toEqual([
      { frame: 23, value: 4, easing: "linear" },
    ]);

    // 2. Older ditherFade metadata without fadeFrames infers Fade 6f
    const olderFade = makeConfig({
      timeline: {
        ...makeConfig().timeline,
        ditherFade: {
          inEnabled: true,
          outEnabled: false,
          brightnessFrames: [0, 6],
          scaleFrames: [0, 6],
          replacedBrightness: [],
          replacedScale: [],
        },
        tracks: [
          {
            param: "brightness",
            keyframes: [
              { frame: 0, value: -0.78, easing: "ease_in_out" },
              { frame: 6, value: 0.1, easing: "ease_in_out" },
            ],
          },
        ],
      },
    });
    act(() => {
      setExternalCfg(olderFade);
    });
    const fadeDurBtn = container.querySelector('button[title="Dither In / Out transition duration"]') as HTMLButtonElement;
    expect(fadeDurBtn.textContent).toContain("Fade 6f");

    // 3. Brightness-only legacy fade with authored interior brightness f4 & unrelated scale f5, f20
    const legacyMixed = makeConfig({
      timeline: {
        ...makeConfig().timeline,
        ditherFade: undefined,
        tracks: [
          {
            param: "brightness",
            keyframes: [
              { frame: 0, value: -0.78, easing: "ease_in_out" },
              { frame: 4, value: 0.45, easing: "linear" },
              { frame: 12, value: 0.1, easing: "ease_in_out" },
            ],
          },
          {
            param: "scale",
            keyframes: [
              { frame: 5, value: 3, easing: "linear" },
              { frame: 20, value: 6, easing: "linear" },
            ],
          },
        ],
      },
    });
    act(() => {
      setExternalCfg(legacyMixed);
    });
    act(() => {
      getBtn("Dither In").click();
    });
    expect(latest.timeline.tracks.find((t) => t.param === "brightness")?.keyframes).toEqual([
      { frame: 4, value: 0.45, easing: "linear" },
    ]);
    expect(latest.timeline.tracks.find((t) => t.param === "scale")?.keyframes).toEqual([
      { frame: 5, value: 3, easing: "linear" },
      { frame: 20, value: 6, easing: "linear" },
    ]);
  });

  it("handles Round 5 Dither edge cases: clamps f30 authored keys on shorten, never recreates removed Brightness, preserves near-base/unrelated legacy keys, and strips baseScale=11 legacy scale", () => {
    let latest = makeConfig({
      timeline: {
        ...makeConfig().timeline,
        totalFrames: 48,
        trimStart: 0,
        trimEnd: 47,
        tracks: [
          { param: "brightness", keyframes: [{ frame: 30, value: 0.62, easing: "linear" }] },
          { param: "scale", keyframes: [{ frame: 30, value: 4, easing: "linear" }] },
        ],
      },
    });
    let setExternalCfg!: (c: PipelineConfig) => void;

    function Round5Harness() {
      const [cfg, setCfg] = useState(latest);
      const [frame, setFrame] = useState(0);
      latest = cfg;
      setExternalCfg = setCfg;
      return (
        <TimelineDock
          source={MOCK_SOURCE}
          audioTrack={null}
          config={cfg}
          currentFrame={frame}
          isPlaying={false}
          isAnimExporting={false}
          lastAnimExport={null}
          onSeekFrame={setFrame}
          onTogglePlay={() => {}}
          onChangeConfig={setCfg}
          onOpenAnimExport={() => {}}
          onQuickReExportAnim={() => {}}
          onImportAudio={() => {}}
          onClearAudio={() => {}}
        />
      );
    }

    act(() => {
      root.render(
        <StrictMode>
          <Round5Harness />
        </StrictMode>
      );
    });

    const getBtn = (label: string) =>
      Array.from(container.querySelectorAll("button")).find((b) => b.textContent?.trim() === label) as HTMLButtonElement;

    // 1. With Dither In active and authored values 0.62 & 4 at f30, shorten 48->24 and toggle In off -> both preserved at f23
    act(() => {
      getBtn("Dither In").click();
    });
    const lenBtn = container.querySelector('button[title="Still-image animation length"]') as HTMLButtonElement;
    act(() => {
      lenBtn.click();
    });
    const opt24 = Array.from(container.querySelectorAll(".tl-dd-item")).find(
      (b) => b.textContent === "24 frames"
    ) as HTMLButtonElement;
    act(() => {
      opt24.click();
    });
    act(() => {
      getBtn("Dither In").click();
    });
    expect(latest.timeline.tracks.find((t) => t.param === "brightness")?.keyframes).toEqual([
      { frame: 23, value: 0.62, easing: "linear" },
    ]);
    expect(latest.timeline.tracks.find((t) => t.param === "scale")?.keyframes).toEqual([
      { frame: 23, value: 4, easing: "linear" },
    ]);

    // 2. Enable Dither In on 48f, remove Brightness track, shorten 48->24 -> Brightness stays removed
    const fresh48 = makeConfig({
      timeline: {
        ...makeConfig().timeline,
        totalFrames: 48,
        trimStart: 0,
        trimEnd: 47,
        tracks: [],
      },
    });
    act(() => {
      setExternalCfg(fresh48);
    });
    act(() => {
      getBtn("Dither In").click();
    });
    const removeBBtn = container.querySelector('button[title="Remove Brightness track"]') as HTMLButtonElement;
    expect(removeBBtn).toBeDefined();
    act(() => {
      removeBBtn.click();
    });
    expect(latest.timeline.tracks.find((t) => t.param === "brightness")).toBeUndefined();
    act(() => {
      lenBtn.click();
    });
    const opt24Again = Array.from(container.querySelectorAll(".tl-dd-item")).find(
      (b) => b.textContent === "24 frames"
    ) as HTMLButtonElement;
    act(() => {
      opt24Again.click();
    });
    expect(latest.timeline.tracks.find((t) => t.param === "brightness")).toBeUndefined();
    expect(latest.timeline.tracks.find((t) => t.param === "scale")).toBeDefined();

    // 3. Legacy fade with near-base linear authored keys (0.11 @ f4, 2 @ f6) preserves authored keys and deletes ease_in_out holds at f12
    const legacyNearBase = makeConfig({
      timeline: {
        ...makeConfig().timeline,
        ditherFade: undefined,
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
              { frame: 0, value: 6, easing: "ease_in_out" },
              { frame: 6, value: 2, easing: "linear" },
              { frame: 12, value: 2, easing: "ease_in_out" },
            ],
          },
        ],
      },
    });
    act(() => {
      setExternalCfg(legacyNearBase);
    });
    act(() => {
      getBtn("Dither In").click();
    });
    expect(latest.timeline.tracks.find((t) => t.param === "brightness")?.keyframes).toEqual([
      { frame: 4, value: 0.11, easing: "linear" },
    ]);
    expect(latest.timeline.tracks.find((t) => t.param === "scale")?.keyframes).toEqual([
      { frame: 6, value: 2, easing: "linear" },
    ]);

    // 4. Brightness-only legacy fade preserves unrelated linear scale key 5 @ f0 (no matching hold pair)
    const legacyBrightnessOnly = makeConfig({
      timeline: {
        ...makeConfig().timeline,
        ditherFade: undefined,
        tracks: [
          {
            param: "brightness",
            keyframes: [
              { frame: 0, value: -0.78, easing: "ease_in_out" },
              { frame: 12, value: 0.1, easing: "ease_in_out" },
            ],
          },
          {
            param: "scale",
            keyframes: [{ frame: 0, value: 5, easing: "linear" }],
          },
        ],
      },
    });
    act(() => {
      setExternalCfg(legacyBrightnessOnly);
    });
    act(() => {
      getBtn("Dither In").click();
    });
    expect(latest.timeline.tracks.find((t) => t.param === "brightness")).toBeUndefined();
    expect(latest.timeline.tracks.find((t) => t.param === "scale")?.keyframes).toEqual([
      { frame: 0, value: 5, easing: "linear" },
    ]);

    // 5. Legacy scale fade at baseScale=11 (12 -> 11) is cleanly removed when toggling In off
    const legacyScale11 = makeConfig({
      algorithm: { ...makeConfig().algorithm, scale: 11 },
      timeline: {
        ...makeConfig().timeline,
        ditherFade: undefined,
        tracks: [
          {
            param: "brightness",
            keyframes: [
              { frame: 0, value: -0.78, easing: "ease_in_out" },
              { frame: 12, value: 0.1, easing: "ease_in_out" },
            ],
          },
          {
            param: "scale",
            keyframes: [
              { frame: 0, value: 12, easing: "ease_in_out" },
              { frame: 12, value: 11, easing: "ease_in_out" },
            ],
          },
        ],
      },
    });
    act(() => {
      setExternalCfg(legacyScale11);
    });
    act(() => {
      getBtn("Dither In").click();
    });
    expect(latest.timeline.tracks.find((t) => t.param === "brightness")).toBeUndefined();
    expect(latest.timeline.tracks.find((t) => t.param === "scale")).toBeUndefined();
  });

  it("handles Round 6 Dither edge cases: legacy Out shorten, legacy ease_in_out authored hold & independent scale, inspector key move ownership, 1-frame disabled controls, Out cycle after removing Brightness, and baseScale 12/16 + linear track", () => {
    let latest = makeConfig({
      timeline: {
        ...makeConfig().timeline,
        totalFrames: 48,
        trimStart: 0,
        trimEnd: 47,
        ditherFade: undefined,
        tracks: [
          {
            param: "brightness",
            keyframes: [
              { frame: 23, value: 0.62, easing: "linear" },
              { frame: 35, value: 0.1, easing: "ease_in_out" },
              { frame: 47, value: -0.78, easing: "ease_in_out" },
            ],
          },
          {
            param: "scale",
            keyframes: [
              { frame: 23, value: 4, easing: "linear" },
              { frame: 35, value: 2, easing: "ease_in_out" },
              { frame: 47, value: 6, easing: "ease_in_out" },
            ],
          },
        ],
      },
    });
    let setExternalCfg!: (c: PipelineConfig) => void;

    function Round6Harness() {
      const [cfg, setCfg] = useState(latest);
      const [frame, setFrame] = useState(0);
      latest = cfg;
      setExternalCfg = setCfg;
      return (
        <TimelineDock
          source={MOCK_SOURCE}
          audioTrack={null}
          config={cfg}
          currentFrame={frame}
          isPlaying={false}
          isAnimExporting={false}
          lastAnimExport={null}
          onSeekFrame={setFrame}
          onTogglePlay={() => {}}
          onChangeConfig={setCfg}
          onOpenAnimExport={() => {}}
          onQuickReExportAnim={() => {}}
          onImportAudio={() => {}}
          onClearAudio={() => {}}
        />
      );
    }

    act(() => {
      root.render(
        <StrictMode>
          <Round6Harness />
        </StrictMode>
      );
    });

    const getBtn = (label: string) =>
      Array.from(container.querySelectorAll("button")).find((b) => b.textContent?.trim() === label) as HTMLButtonElement;

    // 1. Shortening a legacy Dither Out (48->24) keeps Out active and preserves authored 0.62 & 4 at f23
    expect(getBtn("Dither Out").className).toContain("btn-active");
    const lenBtn = container.querySelector('button[title="Still-image animation length"]') as HTMLButtonElement;
    act(() => {
      lenBtn.click();
    });
    const opt24 = Array.from(container.querySelectorAll(".tl-dd-item")).find(
      (b) => b.textContent === "24 frames"
    ) as HTMLButtonElement;
    act(() => {
      opt24.click();
    });
    expect(getBtn("Dither Out").className).toContain("btn-active");
    act(() => {
      getBtn("Dither Out").click();
    });
    expect(latest.timeline.tracks.find((t) => t.param === "brightness")?.keyframes).toEqual([
      { frame: 23, value: 0.62, easing: "linear" },
    ]);
    expect(latest.timeline.tracks.find((t) => t.param === "scale")?.keyframes).toEqual([
      { frame: 23, value: 4, easing: "linear" },
    ]);

    // 2. Legacy scale authored ease_in_out hold at f6 is preserved when generated hold is at f12
    act(() => {
      setExternalCfg(
        makeConfig({
          timeline: {
            ...makeConfig().timeline,
            ditherFade: undefined,
            tracks: [
              {
                param: "brightness",
                keyframes: [
                  { frame: 0, value: -0.78, easing: "ease_in_out" },
                  { frame: 12, value: 0.1, easing: "ease_in_out" },
                ],
              },
              {
                param: "scale",
                keyframes: [
                  { frame: 0, value: 6, easing: "ease_in_out" },
                  { frame: 6, value: 2, easing: "ease_in_out" },
                  { frame: 12, value: 2, easing: "ease_in_out" },
                ],
              },
            ],
          },
        })
      );
    });
    act(() => {
      getBtn("Dither In").click();
    });
    expect(latest.timeline.tracks.find((t) => t.param === "brightness")).toBeUndefined();
    expect(latest.timeline.tracks.find((t) => t.param === "scale")?.keyframes).toEqual([
      { frame: 6, value: 2, easing: "ease_in_out" },
    ]);

    // 3. Brightness-only 12f legacy fade leaves independent ease_in_out scale (6 @ f0 -> 2 @ f20) untouched
    act(() => {
      setExternalCfg(
        makeConfig({
          timeline: {
            ...makeConfig().timeline,
            ditherFade: undefined,
            tracks: [
              {
                param: "brightness",
                keyframes: [
                  { frame: 0, value: -0.78, easing: "ease_in_out" },
                  { frame: 12, value: 0.1, easing: "ease_in_out" },
                ],
              },
              {
                param: "scale",
                keyframes: [
                  { frame: 0, value: 6, easing: "ease_in_out" },
                  { frame: 20, value: 2, easing: "ease_in_out" },
                ],
              },
            ],
          },
        })
      );
    });
    act(() => {
      getBtn("Dither In").click();
    });
    expect(latest.timeline.tracks.find((t) => t.param === "brightness")).toBeUndefined();
    expect(latest.timeline.tracks.find((t) => t.param === "scale")?.keyframes).toEqual([
      { frame: 0, value: 6, easing: "ease_in_out" },
      { frame: 20, value: 2, easing: "ease_in_out" },
    ]);

    // 4. Moving generated hold 12->13 and authored key 11->12 via inspector keeps ownership synced
    act(() => {
      setExternalCfg(
        makeConfig({
          timeline: {
            ...makeConfig().timeline,
            tracks: [
              { param: "brightness", keyframes: [{ frame: 11, value: 0.62, easing: "linear" }] },
            ],
          },
        })
      );
    });
    act(() => {
      getBtn("Dither In").click();
    });
    // Enable In selects generated hold at frame 12 -> nudge right (+1 frame) to 13
    const nudgeRight = () =>
      Array.from(container.querySelectorAll("button.tl-kfi-nudge")).find(
        (b) => b.textContent?.trim() === "+"
      ) as HTMLButtonElement;
    act(() => {
      nudgeRight().click();
    });
    expect(latest.timeline.ditherFade?.brightnessFrames).toEqual([0, 13]);
    // Select authored key at frame 11 (1-based display F12 in title) and nudge to 12
    const authoredDiamond = Array.from(container.querySelectorAll("button.tl-kf-node")).find(
      (b) => b.getAttribute("title")?.includes("Brightness") && b.getAttribute("title")?.includes("@ F12")
    ) as HTMLButtonElement;
    expect(authoredDiamond).toBeDefined();
    act(() => {
      authoredDiamond.click();
    });
    act(() => {
      nudgeRight().click();
    });
    act(() => {
      getBtn("Dither In").click();
    });
    expect(latest.timeline.tracks.find((t) => t.param === "brightness")?.keyframes).toEqual([
      { frame: 12, value: 0.62, easing: "linear" },
    ]);

    // 5. Removed Brightness stays removed across Out toggle ON -> OFF cycle
    act(() => {
      setExternalCfg(
        makeConfig({
          timeline: { ...makeConfig().timeline, tracks: [] },
        })
      );
    });
    act(() => {
      getBtn("Dither In").click();
    });
    const removeBBtn = container.querySelector('button[title="Remove Brightness track"]') as HTMLButtonElement;
    act(() => {
      removeBBtn.click();
    });
    act(() => {
      getBtn("Dither Out").click();
    });
    expect(latest.timeline.tracks.find((t) => t.param === "brightness")).toBeUndefined();
    act(() => {
      getBtn("Dither Out").click();
    });
    expect(latest.timeline.tracks.find((t) => t.param === "brightness")).toBeUndefined();
    expect(latest.timeline.tracks.find((t) => t.param === "scale")?.keyframes.map((k) => k.frame)).toEqual([0, 12]);

    // 6. Legacy scale removal works at baseScale=16 (12->16) and baseScale=12 (12->12), and linear -0.65->0.45 is NOT flagged active
    for (const bs of [12, 16]) {
      act(() => {
        setExternalCfg(
          makeConfig({
            algorithm: { ...makeConfig().algorithm, scale: bs },
            timeline: {
              ...makeConfig().timeline,
              ditherFade: undefined,
              tracks: [
                {
                  param: "brightness",
                  keyframes: [
                    { frame: 0, value: -0.78, easing: "ease_in_out" },
                    { frame: 12, value: 0.1, easing: "ease_in_out" },
                  ],
                },
                {
                  param: "scale",
                  keyframes: [
                    { frame: 0, value: 12, easing: "ease_in_out" },
                    { frame: 12, value: bs, easing: "ease_in_out" },
                  ],
                },
              ],
            },
          })
        );
      });
      act(() => {
        getBtn("Dither In").click();
      });
      expect(latest.timeline.tracks.find((t) => t.param === "brightness")).toBeUndefined();
      expect(latest.timeline.tracks.find((t) => t.param === "scale")).toBeUndefined();
    }

    act(() => {
      setExternalCfg(
        makeConfig({
          timeline: {
            ...makeConfig().timeline,
            ditherFade: undefined,
            tracks: [
              {
                param: "brightness",
                keyframes: [
                  { frame: 0, value: -0.65, easing: "linear" },
                  { frame: 20, value: 0.45, easing: "linear" },
                ],
              },
            ],
          },
        })
      );
    });
    expect(getBtn("Dither In").className).not.toContain("btn-active");

    // 7. 1-frame clip disables Dither In / Out buttons and never writes frame-1 keys
    act(() => {
      setExternalCfg(
        makeConfig({
          timeline: {
            ...makeConfig().timeline,
            totalFrames: 1,
            trimStart: 0,
            trimEnd: 0,
            tracks: [],
          },
        })
      );
    });
    expect(getBtn("Dither In").disabled).toBe(true);
    expect(getBtn("Dither Out").disabled).toBe(true);
  });

  it("handles Round 7 edge cases: inspector value/easing edits release fade ownership, legacy near-base 0.101 @ f6 & authored -0.65 -> 0.1 survive, 1-frame +Brightness writes only f0, and 2-frame ruler aligns F2 at 100%", () => {
    let latest = makeConfig({
      timeline: {
        ...makeConfig().timeline,
        tracks: [],
      },
    });
    let setExternalCfg!: (c: PipelineConfig) => void;

    function Round7Harness() {
      const [cfg, setCfg] = useState(latest);
      const [frame, setFrame] = useState(0);
      latest = cfg;
      setExternalCfg = setCfg;
      return (
        <TimelineDock
          source={MOCK_SOURCE}
          audioTrack={null}
          config={cfg}
          currentFrame={frame}
          isPlaying={false}
          isAnimExporting={false}
          lastAnimExport={null}
          onSeekFrame={setFrame}
          onTogglePlay={() => {}}
          onChangeConfig={setCfg}
          onOpenAnimExport={() => {}}
          onQuickReExportAnim={() => {}}
          onImportAudio={() => {}}
          onClearAudio={() => {}}
        />
      );
    }

    act(() => {
      root.render(
        <StrictMode>
          <Round7Harness />
        </StrictMode>
      );
    });

    const getBtn = (label: string) =>
      Array.from(container.querySelectorAll("button")).find((b) => b.textContent?.trim() === label) as HTMLButtonElement;

    // 1. Inspector value edit & easing edit on generated hold release fade ownership
    act(() => {
      getBtn("Dither In").click();
    });
    const valInput = container.querySelector('.tl-kfi-slider input[type="range"]') as HTMLInputElement;
    expect(valInput).toBeTruthy();
    const nativeSetter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
    act(() => {
      nativeSetter.call(valInput, "0.62");
      valInput.dispatchEvent(new Event("input", { bubbles: true }));
      valInput.dispatchEvent(new Event("change", { bubbles: true }));
    });
    expect(latest.timeline.ditherFade?.brightnessFrames).toEqual([0]);
    act(() => {
      getBtn("Dither In").click();
    });
    expect(latest.timeline.tracks.find((t) => t.param === "brightness")?.keyframes).toEqual([
      { frame: 12, value: 0.62, easing: "ease_in_out" },
    ]);

    // Easing edit on generated hold also releases ownership
    act(() => {
      setExternalCfg(makeConfig({ timeline: { ...makeConfig().timeline, tracks: [] } }));
    });
    act(() => {
      getBtn("Dither In").click();
    });
    const linearBtn = Array.from(container.querySelectorAll("button.tl-kfi-ease")).find(
      (b) => b.textContent?.trim() === "Linear"
    ) as HTMLButtonElement;
    act(() => {
      linearBtn.click();
    });
    act(() => {
      getBtn("Dither In").click();
    });
    expect(latest.timeline.tracks.find((t) => t.param === "brightness")?.keyframes).toEqual([
      { frame: 12, value: 0.1, easing: "linear" },
    ]);

    // 2. Legacy authored ease_in_out Brightness 0.101 & Scale 2 @ f6 survive toggling 12f In off
    act(() => {
      setExternalCfg(
        makeConfig({
          timeline: {
            ...makeConfig().timeline,
            ditherFade: undefined,
            tracks: [
              {
                param: "brightness",
                keyframes: [
                  { frame: 0, value: -0.78, easing: "ease_in_out" },
                  { frame: 6, value: 0.101, easing: "ease_in_out" },
                  { frame: 12, value: 0.1, easing: "ease_in_out" },
                ],
              },
              {
                param: "scale",
                keyframes: [
                  { frame: 0, value: 6, easing: "ease_in_out" },
                  { frame: 6, value: 2, easing: "ease_in_out" },
                  { frame: 12, value: 2, easing: "ease_in_out" },
                ],
              },
            ],
          },
        })
      );
    });
    act(() => {
      getBtn("Dither In").click();
    });
    expect(latest.timeline.tracks.find((t) => t.param === "brightness")?.keyframes).toEqual([
      { frame: 6, value: 0.101, easing: "ease_in_out" },
    ]);
    expect(latest.timeline.tracks.find((t) => t.param === "scale")?.keyframes).toEqual([
      { frame: 6, value: 2, easing: "ease_in_out" },
    ]);

    // 3. Fully authored ease_in_out brightness [-0.65 @ f0, 0.1 @ f20] is NOT flagged as legacy fade
    act(() => {
      setExternalCfg(
        makeConfig({
          timeline: {
            ...makeConfig().timeline,
            ditherFade: undefined,
            tracks: [
              {
                param: "brightness",
                keyframes: [
                  { frame: 0, value: -0.65, easing: "ease_in_out" },
                  { frame: 20, value: 0.1, easing: "ease_in_out" },
                ],
              },
            ],
          },
        })
      );
    });
    expect(getBtn("Dither In").className).not.toContain("btn-active");

    // 4. 1-frame +Brightness writes only [0], no duplicate frame-1 keys
    act(() => {
      setExternalCfg(
        makeConfig({
          timeline: {
            ...makeConfig().timeline,
            totalFrames: 1,
            trimStart: 0,
            trimEnd: 0,
            tracks: [],
          },
        })
      );
    });
    const quickAddB = getBtn("+ Brightness");
    expect(quickAddB).toBeDefined();
    act(() => {
      quickAddB.click();
    });
    expect(latest.timeline.tracks.find((t) => t.param === "brightness")?.keyframes.map((k) => k.frame)).toEqual([0]);

    // 5. 2-frame ruler places F1 at 0% and F2 at 100%
    act(() => {
      setExternalCfg(
        makeConfig({
          timeline: {
            ...makeConfig().timeline,
            totalFrames: 2,
            trimStart: 0,
            trimEnd: 1,
            tracks: [],
          },
        })
      );
    });
    const ticks = Array.from(container.querySelectorAll(".tl-ruler-tick")) as HTMLElement[];
    expect(ticks.map((el) => [el.textContent?.trim(), el.style.left])).toEqual([
      ["F1", "0%"],
      ["F2", "100%"],
    ]);
  });

  it("handles Round 8 legacy edge cases: +Brightness at -0.78 base stays inactive, symmetric 6f legacy fade preserves authored f12 keys & displays Fade 6f, and authored -0.777 -> 0.1 stays inactive", () => {
    let latest = makeConfig({
      preAdjust: { ...makeConfig().preAdjust, brightness: -0.78 },
      timeline: {
        ...makeConfig().timeline,
        ditherFade: undefined,
        tracks: [],
      },
    });
    let setExternalCfg!: (c: PipelineConfig) => void;

    function Round8Harness() {
      const [cfg, setCfg] = useState(latest);
      const [frame, setFrame] = useState(0);
      latest = cfg;
      setExternalCfg = setCfg;
      return (
        <TimelineDock
          source={MOCK_SOURCE}
          audioTrack={null}
          config={cfg}
          currentFrame={frame}
          isPlaying={false}
          isAnimExporting={false}
          lastAnimExport={null}
          onSeekFrame={setFrame}
          onTogglePlay={() => {}}
          onChangeConfig={setCfg}
          onOpenAnimExport={() => {}}
          onQuickReExportAnim={() => {}}
          onImportAudio={() => {}}
          onClearAudio={() => {}}
        />
      );
    }

    act(() => {
      root.render(
        <StrictMode>
          <Round8Harness />
        </StrictMode>
      );
    });

    const getBtn = (label: string) =>
      Array.from(container.querySelectorAll("button")).find((b) => b.textContent?.trim() === label) as HTMLButtonElement;

    // 1. Quick-add + Brightness at base Brightness -0.78 does NOT activate Dither In or Out
    act(() => {
      getBtn("+ Brightness").click();
    });
    expect(getBtn("Dither In").className).not.toContain("btn-active");
    expect(getBtn("Dither Out").className).not.toContain("btn-active");
    expect(latest.timeline.tracks.find((t) => t.param === "brightness")?.keyframes.map((k) => k.frame)).toEqual([
      0, 24, 47,
    ]);

    // 2. Genuine 6f legacy In+Out ([0, 6, 41, 47]) with authored f12 keys shows Fade 6f and preserves f12 on both tracks
    act(() => {
      setExternalCfg(
        makeConfig({
          timeline: {
            ...makeConfig().timeline,
            ditherFade: undefined,
            tracks: [
              {
                param: "brightness",
                keyframes: [
                  { frame: 0, value: -0.78, easing: "ease_in_out" },
                  { frame: 6, value: 0.1, easing: "ease_in_out" },
                  { frame: 12, value: 0.1, easing: "ease_in_out" },
                  { frame: 41, value: 0.1, easing: "ease_in_out" },
                  { frame: 47, value: -0.78, easing: "ease_in_out" },
                ],
              },
              {
                param: "scale",
                keyframes: [
                  { frame: 0, value: 6, easing: "ease_in_out" },
                  { frame: 6, value: 2, easing: "ease_in_out" },
                  { frame: 12, value: 2, easing: "ease_in_out" },
                  { frame: 41, value: 2, easing: "ease_in_out" },
                  { frame: 47, value: 6, easing: "ease_in_out" },
                ],
              },
            ],
          },
        })
      );
    });
    const fadeDurBtn = container.querySelector('button[title="Dither In / Out transition duration"]') as HTMLButtonElement;
    expect(fadeDurBtn.textContent).toContain("Fade 6f");
    act(() => {
      getBtn("Dither Out").click();
    });
    act(() => {
      getBtn("Dither In").click();
    });
    expect(latest.timeline.tracks.find((t) => t.param === "brightness")?.keyframes).toEqual([
      { frame: 12, value: 0.1, easing: "ease_in_out" },
    ]);
    expect(latest.timeline.tracks.find((t) => t.param === "scale")?.keyframes).toEqual([
      { frame: 12, value: 2, easing: "ease_in_out" },
    ]);

    // 3. Authored near-edge brightness [-0.777 @ f0, 0.1 @ f20] stays inactive
    act(() => {
      setExternalCfg(
        makeConfig({
          timeline: {
            ...makeConfig().timeline,
            ditherFade: undefined,
            tracks: [
              {
                param: "brightness",
                keyframes: [
                  { frame: 0, value: -0.777, easing: "ease_in_out" },
                  { frame: 20, value: 0.1, easing: "ease_in_out" },
                ],
              },
            ],
          },
        })
      );
    });
    expect(getBtn("Dither In").className).not.toContain("btn-active");

    // 4. Round 9 edge cases: -0.77995 @ f0, offset f1->f13, and half-span f0->f23 all stay inactive
    for (const kfs of [
      [
        { frame: 0, value: -0.77995, easing: "ease_in_out" as const },
        { frame: 12, value: 0.1, easing: "ease_in_out" as const },
      ],
      [
        { frame: 1, value: -0.78, easing: "ease_in_out" as const },
        { frame: 13, value: 0.1, easing: "ease_in_out" as const },
      ],
      [
        { frame: 0, value: -0.78, easing: "ease_in_out" as const },
        { frame: 23, value: 0.1, easing: "ease_in_out" as const },
      ],
    ]) {
      act(() => {
        setExternalCfg(
          makeConfig({
            timeline: {
              ...makeConfig().timeline,
              ditherFade: undefined,
              tracks: [{ param: "brightness", keyframes: kfs }],
            },
          })
        );
      });
      expect(getBtn("Dither In").className).not.toContain("btn-active");
    }

    // 5. Full-length legacy Dither In at base Brightness -0.78 & Scale 2 reopens as active Fade Full and toggles off cleanly
    act(() => {
      setExternalCfg(
        makeConfig({
          preAdjust: { ...makeConfig().preAdjust, brightness: -0.78 },
          algorithm: { ...makeConfig().algorithm, scale: 2 },
          timeline: {
            ...makeConfig().timeline,
            ditherFade: undefined,
            tracks: [
              {
                param: "brightness",
                keyframes: [
                  { frame: 0, value: -0.78, easing: "ease_in_out" },
                  { frame: 47, value: -0.78, easing: "ease_in_out" },
                ],
              },
              {
                param: "scale",
                keyframes: [
                  { frame: 0, value: 6, easing: "ease_in_out" },
                  { frame: 47, value: 2, easing: "ease_in_out" },
                ],
              },
            ],
          },
        })
      );
    });
    expect(getBtn("Dither In").className).toContain("btn-active");
    expect(getBtn("Dither Out").className).not.toContain("btn-active");
    const fadeFullBtn = container.querySelector('button[title="Dither In / Out transition duration"]') as HTMLButtonElement;
    expect(fadeFullBtn.textContent).toContain("Fade Full");
    act(() => {
      getBtn("Dither In").click();
    });
    expect(latest.timeline.tracks.find((t) => t.param === "brightness")).toBeUndefined();
    expect(latest.timeline.tracks.find((t) => t.param === "scale")).toBeUndefined();

    // 6. Round 10 edge case: 49-frame (f0-f48) legacy Fade 36f In + authored -0.78 @ f48 shows In active / Out INACTIVE and preserves f48
    act(() => {
      setExternalCfg(
        makeConfig({
          preAdjust: { ...makeConfig().preAdjust, brightness: 0.1 },
          algorithm: { ...makeConfig().algorithm, scale: 2 },
          timeline: {
            ...makeConfig().timeline,
            totalFrames: 49,
            trimStart: 0,
            trimEnd: 48,
            ditherFade: undefined,
            tracks: [
              {
                param: "brightness",
                keyframes: [
                  { frame: 0, value: -0.78, easing: "ease_in_out" },
                  { frame: 36, value: 0.1, easing: "ease_in_out" },
                  { frame: 48, value: -0.78, easing: "ease_in_out" },
                ],
              },
              {
                param: "scale",
                keyframes: [
                  { frame: 0, value: 6, easing: "ease_in_out" },
                  { frame: 36, value: 2, easing: "ease_in_out" },
                ],
              },
            ],
          },
        })
      );
    });
    expect(getBtn("Dither In").className).toContain("btn-active");
    expect(getBtn("Dither Out").className).not.toContain("btn-active");
    const fade36Btn = container.querySelector('button[title="Dither In / Out transition duration"]') as HTMLButtonElement;
    expect(fade36Btn.textContent).toContain("Fade 36f");
    act(() => {
      getBtn("Dither In").click();
    });
    expect(latest.timeline.tracks.find((t) => t.param === "brightness")?.keyframes).toEqual([
      { frame: 48, value: -0.78, easing: "ease_in_out" },
    ]);
    expect(latest.timeline.tracks.find((t) => t.param === "scale")).toBeUndefined();

    // 7. Round 11 edge cases: single-sided 24f In + authored f48, mirrored 24f Out + authored f0, and 36f In + authored f12 & f48
    // 7a. 24f In + authored f48
    act(() => {
      setExternalCfg(
        makeConfig({
          preAdjust: { ...makeConfig().preAdjust, brightness: 0.1 },
          algorithm: { ...makeConfig().algorithm, scale: 2 },
          timeline: {
            ...makeConfig().timeline,
            totalFrames: 49,
            trimStart: 0,
            trimEnd: 48,
            ditherFade: undefined,
            tracks: [
              {
                param: "brightness",
                keyframes: [
                  { frame: 0, value: -0.78, easing: "ease_in_out" },
                  { frame: 24, value: 0.1, easing: "ease_in_out" },
                  { frame: 48, value: -0.78, easing: "ease_in_out" },
                ],
              },
              {
                param: "scale",
                keyframes: [
                  { frame: 0, value: 6, easing: "ease_in_out" },
                  { frame: 24, value: 2, easing: "ease_in_out" },
                ],
              },
            ],
          },
        })
      );
    });
    expect(getBtn("Dither In").className).toContain("btn-active");
    expect(getBtn("Dither Out").className).not.toContain("btn-active");
    act(() => {
      getBtn("Dither In").click();
    });
    expect(latest.timeline.tracks.find((t) => t.param === "brightness")?.keyframes).toEqual([
      { frame: 48, value: -0.78, easing: "ease_in_out" },
    ]);

    // 7b. Mirrored 24f Out + authored f0
    act(() => {
      setExternalCfg(
        makeConfig({
          preAdjust: { ...makeConfig().preAdjust, brightness: 0.1 },
          algorithm: { ...makeConfig().algorithm, scale: 2 },
          timeline: {
            ...makeConfig().timeline,
            totalFrames: 49,
            trimStart: 0,
            trimEnd: 48,
            ditherFade: undefined,
            tracks: [
              {
                param: "brightness",
                keyframes: [
                  { frame: 0, value: -0.78, easing: "ease_in_out" },
                  { frame: 24, value: 0.1, easing: "ease_in_out" },
                  { frame: 48, value: -0.78, easing: "ease_in_out" },
                ],
              },
              {
                param: "scale",
                keyframes: [
                  { frame: 24, value: 2, easing: "ease_in_out" },
                  { frame: 48, value: 6, easing: "ease_in_out" },
                ],
              },
            ],
          },
        })
      );
    });
    expect(getBtn("Dither In").className).not.toContain("btn-active");
    expect(getBtn("Dither Out").className).toContain("btn-active");
    act(() => {
      getBtn("Dither Out").click();
    });
    expect(latest.timeline.tracks.find((t) => t.param === "brightness")?.keyframes).toEqual([
      { frame: 0, value: -0.78, easing: "ease_in_out" },
    ]);

    // 7c. 36f In + authored 0.1 @ f12 + authored -0.78 @ f48
    act(() => {
      setExternalCfg(
        makeConfig({
          preAdjust: { ...makeConfig().preAdjust, brightness: 0.1 },
          algorithm: { ...makeConfig().algorithm, scale: 2 },
          timeline: {
            ...makeConfig().timeline,
            totalFrames: 49,
            trimStart: 0,
            trimEnd: 48,
            ditherFade: undefined,
            tracks: [
              {
                param: "brightness",
                keyframes: [
                  { frame: 0, value: -0.78, easing: "ease_in_out" },
                  { frame: 12, value: 0.1, easing: "ease_in_out" },
                  { frame: 36, value: 0.1, easing: "ease_in_out" },
                  { frame: 48, value: -0.78, easing: "ease_in_out" },
                ],
              },
              {
                param: "scale",
                keyframes: [
                  { frame: 0, value: 6, easing: "ease_in_out" },
                  { frame: 36, value: 2, easing: "ease_in_out" },
                ],
              },
            ],
          },
        })
      );
    });
    expect(getBtn("Dither In").className).toContain("btn-active");
    expect(getBtn("Dither Out").className).not.toContain("btn-active");
    const fade36Again = container.querySelector('button[title="Dither In / Out transition duration"]') as HTMLButtonElement;
    expect(fade36Again.textContent).toContain("Fade 36f");
    act(() => {
      getBtn("Dither In").click();
    });
    expect(latest.timeline.tracks.find((t) => t.param === "brightness")?.keyframes).toEqual([
      { frame: 12, value: 0.1, easing: "ease_in_out" },
      { frame: 48, value: -0.78, easing: "ease_in_out" },
    ]);
    // Saved & reopened with explicit ditherFade: null must stay inactive and never trigger Out
    expect(latest.timeline.ditherFade).toBeNull();
    const reopened = JSON.parse(JSON.stringify(latest)) as PipelineConfig;
    act(() => {
      setExternalCfg(reopened);
    });
    expect(getBtn("Dither In").className).not.toContain("btn-active");
    expect(getBtn("Dither Out").className).not.toContain("btn-active");
  });
});
