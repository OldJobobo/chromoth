import { describe, expect, it } from "vitest";
import type { ColorConfig, Palette, RisoDrum } from "../types";
import {
  buildColorRamp,
  filterPalettes,
  hexToRgb,
  moveSwatch,
  resolvePlotterColorsFromPalette,
  resolveRisoDrumsFromPalette,
  rgbToHex,
  sortSwatchesByLuminance,
} from "./paletteUtils";

function makeDrum(id: string, color: [number, number, number], enabled = true): RisoDrum {
  return {
    id,
    inkId: "fluorescent_pink",
    name: "Fluorescent Pink",
    color,
    enabled,
    density: 1,
    angle: 15,
    offsetX: 1,
    offsetY: 0,
    screen: "stochastic_grain",
  };
}

function makeColor(overrides: Partial<ColorConfig> = {}): ColorConfig {
  return {
    paletteId: "monochrome_1bit",
    customColors: null,
    depth: 2,
    mode: "luminance_ramp",
    rampBehavior: "interpolate",
    preserveAlpha: true,
    reverseRamp: false,
    ...overrides,
  };
}

describe("paletteUtils", () => {
  it("round-trips rgb and hex colors including shorthand", () => {
    expect(rgbToHex([200, 255, 61])).toBe("#c8ff3d");
    expect(hexToRgb("#c8ff3d")).toEqual([200, 255, 61]);
    expect(hexToRgb("f0a")).toEqual([255, 0, 170]);
    expect(hexToRgb("not-a-color")).toBeNull();
  });

  it("sorts swatches dark-to-light by luminance", () => {
    const sorted = sortSwatchesByLuminance([
      [255, 255, 255],
      [10, 12, 16],
      [200, 80, 40],
    ]);
    expect(sorted[0]).toEqual([10, 12, 16]);
    expect(sorted[2]).toEqual([255, 255, 255]);
  });

  it("reorders swatches safely within bounds", () => {
    const base: [number, number, number][] = [
      [1, 1, 1],
      [2, 2, 2],
      [3, 3, 3],
    ];
    expect(moveSwatch(base, 0, 2)).toEqual([
      [2, 2, 2],
      [3, 3, 3],
      [1, 1, 1],
    ]);
    expect(moveSwatch(base, 0, 99)).toBe(base);
  });

  it("filters user vs category and search terms", () => {
    const list: Palette[] = [
      { id: "u1", name: "My Acid", category: "User", colors: [[0, 0, 0], [255, 255, 255]], builtin: false },
      { id: "b1", name: "Riso Ink", category: "Print", colors: [[0, 0, 0], [255, 0, 0]], builtin: true },
    ];
    expect(filterPalettes(list, "__user__", "").map((p) => p.id)).toEqual(["u1"]);
    expect(filterPalettes(list, "Print", "").map((p) => p.id)).toEqual(["b1"]);
    expect(filterPalettes(list, "All", "acid").map((p) => p.id)).toEqual(["u1"]);
  });

  it("matches Rust PaletteSampler build_ramp across modes, behaviors, and reverse order", () => {
    // 2-color NearestOklab with depth > 2 interpolates smoothly
    const interp2 = buildColorRamp(
      [[0, 0, 0], [100, 200, 250]],
      3,
      "nearest_oklab",
      "interpolate",
      false
    );
    expect(interp2).toEqual([
      [0, 0, 0],
      [50, 100, 125],
      [100, 200, 250],
    ]);

    // Reverse happens BEFORE cycle_mismatch sampling (exact match to Rust PaletteSampler)
    const cyc = buildColorRamp(
      [[250, 200, 30], [10, 12, 14], [220, 40, 120], [30, 190, 240]],
      5,
      "luminance_ramp",
      "cycle_mismatch",
      true
    );
    expect(cyc).toEqual([
      [30, 190, 240],
      [220, 40, 120],
      [10, 12, 14],
      [250, 200, 30],
      [30, 190, 240],
    ]);
  });

  it("matches Rust resolve_riso_drums parity fixture including unsorted ramps, disabled drums, and dedup", () => {
    // Exact parity fixture matching Rust `riso_palette_ramp_and_drum_resolution_parity_fixture`
    const drums = [
      makeDrum("d1", [255, 72, 176], true),
      makeDrum("d2", [61, 85, 136], false), // disabled middle drum
      makeDrum("d3", [255, 181, 17], true),
    ];
    const colorCfg = makeColor({
      customColors: [
        [250, 200, 30], // bright gold (intentionally unsorted!)
        [10, 12, 14],   // near Obsidian paper -> skipped
        [220, 40, 120], // magenta
        [30, 190, 240], // cyan
      ],
      depth: 5,
      mode: "luminance_ramp",
      rampBehavior: "interpolate",
      reverseRamp: true,
    });

    const synced = resolveRisoDrumsFromPalette(
      drums,
      colorCfg,
      [],
      "obsidian",
      null,
      true
    );
    expect(synced[0].enabled).toBe(true);
    expect(synced[1].enabled).toBe(false);
    expect(synced[2].enabled).toBe(true);
    expect(synced[0].color).toEqual([30, 190, 240]);
    expect(synced[2].color).toEqual([250, 200, 30]);
    expect(synced[0].name).toBe("Swatch 1 (#1EBEF0)");
    expect(synced[2].name).toBe("Swatch 5 (#FAC81E)");

    // Explicit per-drum paletteSlot pins any chosen palette color while unpinned drums take remaining distinct inks
    const pinnedDrums = [
      { ...makeDrum("d1", [255, 72, 176], true), paletteSlot: 3 },
      { ...makeDrum("d2", [61, 85, 136], true), paletteSlot: 1 },
      makeDrum("d3", [255, 181, 17], true),
    ];
    const fourColorCfg = makeColor({
      customColors: [
        [0, 0, 0],
        [20, 220, 120],
        [40, 140, 255],
        [255, 210, 40],
      ],
      depth: 4,
    });
    const pinnedResolved = resolveRisoDrumsFromPalette(
      pinnedDrums,
      fourColorCfg,
      [],
      "obsidian",
      null,
      true
    );
    expect(pinnedResolved[0].color).toEqual([255, 210, 40]);
    expect(pinnedResolved[0].inkId).toBe("palette_slot_3");
    expect(pinnedResolved[1].color).toEqual([20, 220, 120]);
    expect(pinnedResolved[2].color).toEqual([40, 140, 255]);

    // Exact integer rational interpolation parity (3 -> 0 across depth 7 matches Rust bit-for-bit)
    expect(
      buildColorRamp([[3, 0, 0], [0, 0, 0]], 7, "luminance_ramp", "interpolate", false)
    ).toEqual([
      [3, 0, 0],
      [3, 0, 0],
      [2, 0, 0],
      [2, 0, 0],
      [1, 0, 0],
      [1, 0, 0],
      [0, 0, 0],
    ]);

    // Equal-contrast tie on Obsidian with 1 auto drum deterministically picks FIRST candidate (red)
    const tieResolved = resolveRisoDrumsFromPalette(
      [makeDrum("d1", [10, 10, 10], true)],
      makeColor({ customColors: [[255, 0, 0], [0, 255, 0], [0, 0, 255]], depth: 3 }),
      [],
      "obsidian",
      null,
      true
    );
    expect(tieResolved[0].color).toEqual([255, 0, 0]);

    // Duplicate pinned RGBs are muted & 5th+ overflow drums cannot bypass palette sync
    const fiveDrums = [
      { ...makeDrum("d1", [1, 1, 1], true), paletteSlot: 1 },
      { ...makeDrum("d2", [2, 2, 2], true), paletteSlot: 1 },
      makeDrum("d3", [3, 3, 3], true),
      makeDrum("d4", [4, 4, 4], true),
      makeDrum("d5", [255, 0, 255], true),
    ];
    const dupResolved = resolveRisoDrumsFromPalette(
      fiveDrums,
      fourColorCfg,
      [],
      "obsidian",
      null,
      true
    );
    expect(dupResolved[0].enabled).toBe(true);
    expect(dupResolved[1].enabled).toBe(false);
    expect(dupResolved[2].enabled).toBe(true);
    expect(dupResolved[3].enabled).toBe(true);
    expect(dupResolved[4].enabled).toBe(false);

    // Default monochrome_1bit on warm_cream deduplicates to 1 black drum (disabling surplus D2/D3)
    const threeEnabled = [
      makeDrum("d1", [255, 72, 176], true),
      makeDrum("d2", [61, 85, 136], true),
      makeDrum("d3", [255, 181, 17], true),
    ];
    const monoPal: Palette = {
      id: "monochrome_1bit",
      name: "1-Bit",
      category: "Mono",
      colors: [[10, 11, 14], [245, 245, 242]],
      builtin: true,
    };
    const monoResolved = resolveRisoDrumsFromPalette(
      threeEnabled,
      makeColor({ paletteId: "monochrome_1bit", depth: 2 }),
      [monoPal],
      "warm_cream",
      null,
      true
    );
    expect(monoResolved.filter((d) => d.enabled).length).toBe(1);
    expect(monoResolved[0].color).toEqual([10, 11, 14]);
    expect(monoResolved[1].enabled).toBe(false);
    expect(monoResolved[2].enabled).toBe(false);

    // Missing palette ID falls back to [[0,0,0],[255,255,255]] like Rust (not palettes[0])
    const missingResolved = resolveRisoDrumsFromPalette(
      [makeDrum("d1", [1, 2, 3], true)],
      makeColor({ paletteId: "nonexistent_id", depth: 2 }),
      [
        {
          id: "other",
          name: "Other",
          category: "Test",
          colors: [[255, 0, 0], [0, 255, 0]],
          builtin: true,
        },
      ],
      "warm_cream",
      null,
      true
    );
    expect(missingResolved[0].color).toEqual([0, 0, 0]);

    // Unlinked returns original drums unchanged
    const unlinked = resolveRisoDrumsFromPalette(
      drums,
      colorCfg,
      [],
      "obsidian",
      null,
      false
    );
    expect(unlinked[0].color).toEqual([255, 72, 176]);
  });

  it("preserves stipple screen mode and per-drum cellSize overrides across synced and unlinked modes", () => {
    const drums: RisoDrum[] = [
      {
        ...makeDrum("d1", [255, 72, 176], true),
        screen: "stipple",
        cellSize: 11.5,
      },
      {
        ...makeDrum("d2", [61, 85, 136], true),
        screen: "halftone_dot",
        cellSize: null,
      },
      {
        ...makeDrum("d3", [255, 181, 17], true),
        screen: "stipple",
        cellSize: 7.5,
        paletteSlot: 2,
      },
      {
        ...makeDrum("d4", [20, 220, 120], true),
        screen: "halftone_line",
        cellSize: null,
        paletteSlot: 0,
      },
    ];

    const colorCfg = makeColor({
      customColors: [
        [250, 200, 30],
        [220, 40, 120],
        [30, 190, 240],
        [80, 230, 140],
      ],
      depth: 4,
    });

    const synced = resolveRisoDrumsFromPalette(
      drums,
      colorCfg,
      [],
      "warm_cream",
      null,
      true
    );
    expect(synced[0].screen).toBe("stipple");
    expect(synced[0].cellSize).toBe(11.5);
    expect(synced[1].screen).toBe("halftone_dot");
    expect(synced[1].cellSize).toBeNull();
    expect(synced[2].screen).toBe("stipple");
    expect(synced[2].cellSize).toBe(7.5);
    expect(synced[2].inkId).toBe("palette_slot_2");
    expect(synced[3].screen).toBe("halftone_line");
    expect(synced[3].cellSize).toBeNull();
    expect(synced[3].inkId).toBe("palette_slot_0");

    const unlinked = resolveRisoDrumsFromPalette(
      drums,
      colorCfg,
      [],
      "warm_cream",
      null,
      false
    );
    expect(unlinked[0].screen).toBe("stipple");
    expect(unlinked[0].cellSize).toBe(11.5);
    expect(unlinked[1].screen).toBe("halftone_dot");
    expect(unlinked[1].cellSize).toBeNull();
    expect(unlinked[2].screen).toBe("stipple");
    expect(unlinked[2].cellSize).toBe(7.5);
    expect(unlinked[3].screen).toBe("halftone_line");
    expect(unlinked[3].cellSize).toBeNull();
  });

  it("resolves Plotter paper, contrasting pens, mono pin, and unlink overrides identically to Rust", () => {
    const ramp: [number, number, number][] = [
      [12, 16, 28],
      [255, 64, 160],
      [40, 220, 255],
      [248, 240, 210],
    ];

    // Palette paper + light-on-dark chooses darkest swatch as bg and excludes it from pens
    const darkPal = resolvePlotterColorsFromPalette(
      {
        invertTone: true,
        syncPalette: true,
        paletteBg: true,
        inkPaletteSlot: null,
        inkColor: [1, 2, 3],
        bgColor: [246, 242, 232],
      },
      ramp
    );
    expect(darkPal.bgColor).toEqual([12, 16, 28]);
    expect(darkPal.penColors).toEqual([
      [255, 64, 160],
      [40, 220, 255],
      [248, 240, 210],
    ]);
    expect(darkPal.monoInk).toEqual([248, 240, 210]);

    // Palette paper + dark-on-paper chooses lightest swatch as bg and highest-contrast dark ink
    const lightPal = resolvePlotterColorsFromPalette(
      {
        invertTone: false,
        syncPalette: true,
        paletteBg: true,
        inkPaletteSlot: null,
        inkColor: [1, 2, 3],
        bgColor: [0, 0, 0],
      },
      ramp
    );
    expect(lightPal.bgColor).toEqual([248, 240, 210]);
    expect(lightPal.monoInk).toEqual([12, 16, 28]);

    // Explicit mono swatch pin honors exact slot
    const pinned = resolvePlotterColorsFromPalette(
      {
        invertTone: true,
        syncPalette: true,
        paletteBg: false,
        inkPaletteSlot: 1,
        inkColor: [1, 2, 3],
        bgColor: [0, 0, 0],
      },
      ramp
    );
    expect(pinned.bgColor).toEqual([0, 0, 0]);
    expect(pinned.monoInk).toEqual([255, 64, 160]);

    // Unlinked honors manual inkColor and bgColor overrides
    const unlinked = resolvePlotterColorsFromPalette(
      {
        invertTone: false,
        syncPalette: false,
        paletteBg: true,
        inkPaletteSlot: 1,
        inkColor: [18, 180, 90],
        bgColor: [246, 242, 232],
      },
      ramp
    );
    expect(unlinked.bgColor).toEqual([246, 242, 232]);
    expect(unlinked.monoInk).toEqual([18, 180, 90]);
    expect(unlinked.penColors).toEqual([]);
  });
});
