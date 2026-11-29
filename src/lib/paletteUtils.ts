import type {
  ColorConfig,
  Palette,
  QuantizeMode,
  RampBehavior,
  RgbTriple,
  RisoDrum,
  RisoPaperStock,
} from "../types";

export function rgbToHex([r, g, b]: RgbTriple): string {
  const toHex = (n: number) =>
    Math.max(0, Math.min(255, Math.round(n)))
      .toString(16)
      .padStart(2, "0");
  return `#${toHex(r)}${toHex(g)}${toHex(b)}`;
}

export function hexToRgb(input: string): RgbTriple | null {
  const clean = input.trim().replace(/^#/, "");
  if (/^[0-9a-fA-F]{6}$/.test(clean)) {
    return [
      parseInt(clean.slice(0, 2), 16),
      parseInt(clean.slice(2, 4), 16),
      parseInt(clean.slice(4, 6), 16),
    ];
  }
  if (/^[0-9a-fA-F]{3}$/.test(clean)) {
    return [
      parseInt(clean[0], 16) * 17,
      parseInt(clean[1], 16) * 17,
      parseInt(clean[2], 16) * 17,
    ];
  }
  return null;
}

export function rgbLuminance([r, g, b]: RgbTriple): number {
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

export function sortSwatchesByLuminance(colors: RgbTriple[]): RgbTriple[] {
  return [...colors].sort((a, b) => rgbLuminance(a) - rgbLuminance(b));
}

export function moveSwatch(
  colors: RgbTriple[],
  fromIdx: number,
  toIdx: number
): RgbTriple[] {
  if (
    fromIdx < 0 ||
    fromIdx >= colors.length ||
    toIdx < 0 ||
    toIdx >= colors.length ||
    fromIdx === toIdx
  ) {
    return colors;
  }
  const next = [...colors];
  const [item] = next.splice(fromIdx, 1);
  next.splice(toIdx, 0, item);
  return next;
}

export function collectPaletteCategories(palettes: Palette[]): string[] {
  const seen = new Set<string>();
  const cats: string[] = [];
  for (const p of palettes) {
    if (!seen.has(p.category)) {
      seen.add(p.category);
      cats.push(p.category);
    }
  }
  return cats;
}

export function filterPalettes(
  palettes: Palette[],
  category: string,
  query: string
): Palette[] {
  const q = query.trim().toLowerCase();
  return palettes.filter((p) => {
    if (category === "__user__" && p.builtin) return false;
    if (category !== "All" && category !== "__user__" && p.category !== category) {
      return false;
    }
    if (!q) return true;
    return (
      p.name.toLowerCase().includes(q) || p.category.toLowerCase().includes(q)
    );
  });
}

function risoPaperStockU8(
  stock: RisoPaperStock,
  custom: RgbTriple | null
): RgbTriple {
  return stock === "warm_cream"
    ? [245, 239, 224]
    : stock === "newsprint"
    ? [227, 221, 206]
    : stock === "pure_white"
    ? [250, 250, 248]
    : stock === "kraft"
    ? [204, 176, 136]
    : stock === "obsidian"
    ? [0, 0, 0]
    : custom ?? [245, 239, 224];
}

/**
 * Exact 1:1 port of `chromoth_core::palette::PaletteSampler::from_config_with_palettes` + `build_ramp`.
 * Uses identical integer rational interpolation so Rust and TS agree bit-for-bit across all depths.
 */
export function buildColorRamp(
  baseColors: RgbTriple[],
  depth: number,
  mode: QuantizeMode,
  rampBehavior: RampBehavior,
  reverseRamp: boolean
): RgbTriple[] {
  if (baseColors.length === 0) {
    return [];
  }

  const base = reverseRamp ? [...baseColors].reverse() : [...baseColors];
  const clampedDepth = Math.max(2, Math.min(32, Math.trunc(depth)));

  if (base.length === 1) {
    return Array.from({ length: clampedDepth }, () => base[0]);
  }

  if (mode === "luminance_ramp") {
    if (clampedDepth === base.length) {
      return base;
    }
    if (rampBehavior === "cycle_mismatch") {
      return Array.from({ length: clampedDepth }, (_, i) => base[i % base.length]);
    }
    const maxSrc = base.length - 1;
    const maxDst = Math.max(1, clampedDepth - 1);
    return Array.from({ length: clampedDepth }, (_, i) => {
      const num = i * maxSrc;
      const lo = Math.floor(num / maxDst);
      const rem = num % maxDst;
      const hi = Math.min(maxSrc, lo + 1);
      const inv = maxDst - rem;
      const mix = (a: number, b: number) =>
        Math.floor(((a * inv + b * rem) * 2 + maxDst) / (2 * maxDst));
      return [
        mix(base[lo][0], base[hi][0]),
        mix(base[lo][1], base[hi][1]),
        mix(base[lo][2], base[hi][2]),
      ];
    });
  }

  // nearest_oklab | nearest_rgb
  if (clampedDepth >= base.length) {
    if (base.length === 2 && clampedDepth > 2) {
      return buildColorRamp(base, clampedDepth, "luminance_ramp", "interpolate", false);
    }
    return base;
  }

  const maxSrc = base.length - 1;
  const maxDst = Math.max(1, clampedDepth - 1);
  return Array.from({ length: clampedDepth }, (_, i) => {
    const idx = Math.min(
      maxSrc,
      Math.floor((i * maxSrc * 2 + maxDst) / (2 * maxDst))
    );
    return base[idx];
  });
}

/**
 * Resolves the exact active palette color ramp matching Rust `PaletteSampler::from_config_with_palettes`.
 */
export function resolveActiveColorRamp(
  colorConfig: Pick<
    ColorConfig,
    "paletteId" | "customColors" | "depth" | "mode" | "rampBehavior" | "reverseRamp"
  >,
  palettes: Palette[]
): RgbTriple[] {
  const baseColors: RgbTriple[] =
    colorConfig.customColors !== null
      ? colorConfig.customColors
      : palettes.find((p) => p.id === colorConfig.paletteId)?.colors ?? [
          [0, 0, 0],
          [255, 255, 255],
        ];

  return buildColorRamp(
    baseColors,
    colorConfig.depth,
    colorConfig.mode,
    colorConfig.rampBehavior ?? "interpolate",
    Boolean(colorConfig.reverseRamp)
  );
}

/**
 * Mirrors `chromoth_core::resolve_riso_drums` + `PaletteSampler` 1:1 so UI drum swatches,
 * explicit per-drum palette slots, auto-muted surplus drums, and unlinking match Rust exactly.
 */
export function resolveRisoDrumsFromPalette(
  drums: RisoDrum[],
  colorConfig: Pick<
    ColorConfig,
    "paletteId" | "customColors" | "depth" | "mode" | "rampBehavior" | "reverseRamp"
  >,
  palettes: Palette[],
  paperStock: RisoPaperStock,
  customPaper: RgbTriple | null,
  syncPalette: boolean
): RisoDrum[] {
  if (!syncPalette) {
    return drums;
  }

  const ramp = resolveActiveColorRamp(colorConfig, palettes);
  if (ramp.length === 0) {
    return drums;
  }

  const sameRgb = (a: RgbTriple, b: RgbTriple) =>
    a[0] === b[0] && a[1] === b[1] && a[2] === b[2];

  // Exact integer squared RGB distance against active paper stock (mirrors Rust `resolve_riso_drums` 1:1)
  const PAPER_CONTRAST_THRESHOLD2 = 1275;
  const paperU8 = risoPaperStockU8(paperStock, customPaper);
  const paperDist2 = (c: RgbTriple): number => {
    const dr = c[0] - paperU8[0];
    const dg = c[1] - paperU8[1];
    const db = c[2] - paperU8[2];
    return dr * dr + dg * dg + db * db;
  };

  // Collect distinct colors explicitly pinned by the first 4 enabled drums
  const pinnedColors: RgbTriple[] = [];
  let autoCount = 0;
  let seenEnabled = 0;
  for (const d of drums) {
    if (!d.enabled || seenEnabled >= 4) continue;
    seenEnabled += 1;
    const slot = d.paletteSlot;
    if (typeof slot === "number" && slot >= 0 && slot < ramp.length) {
      const c = ramp[slot];
      if (!pinnedColors.some((k) => sameRgb(k, c))) {
        pinnedColors.push(c);
      }
    } else {
      autoCount += 1;
    }
  }

  const indexedRamp: Array<[number, RgbTriple]> = ramp.map((c, i) => [i, c]);
  const filtered = indexedRamp.filter(([, c]) => paperDist2(c) >= PAPER_CONTRAST_THRESHOLD2);
  const rawCandidates = filtered.length > 0 ? filtered : indexedRamp;

  // Deduplicate exact RGB values while preserving palette order & excluding pinned colors
  const candidates: Array<[number, RgbTriple]> = [];
  for (const [idx, c] of rawCandidates) {
    if (
      !pinnedColors.some((k) => sameRgb(k, c)) &&
      !candidates.some(([, k]) => sameRgb(k, c))
    ) {
      candidates.push([idx, c]);
    }
  }

  const autoAssignCount = Math.min(autoCount, candidates.length);
  let enabledIdx = 0;
  let autoIdx = 0;
  const assignedPinnedColors: RgbTriple[] = [];

  return drums.map((d) => {
    if (!d.enabled) {
      return d;
    }
    if (enabledIdx >= 4) {
      return { ...d, enabled: false };
    }
    enabledIdx += 1;

    // Honor explicit user swatch selection first (muting duplicate RGB pins)
    const pinnedSlot = d.paletteSlot;
    if (typeof pinnedSlot === "number" && pinnedSlot >= 0 && pinnedSlot < ramp.length) {
      const color = ramp[pinnedSlot];
      if (assignedPinnedColors.some((k) => sameRgb(k, color))) {
        return {
          ...d,
          enabled: false,
          inkId: `palette_slot_${pinnedSlot}`,
          name: `Swatch ${pinnedSlot + 1} (${rgbToHex(color).toUpperCase()})`,
          color,
        };
      }
      assignedPinnedColors.push(color);
      return {
        ...d,
        inkId: `palette_slot_${pinnedSlot}`,
        name: `Swatch ${pinnedSlot + 1} (${rgbToHex(color).toUpperCase()})`,
        color,
      };
    }

    if (autoIdx >= autoAssignCount) {
      autoIdx += 1;
      return { ...d, enabled: false };
    }

    let pickI = 0;
    if (candidates.length <= 1) {
      pickI = 0;
    } else if (autoAssignCount <= 1) {
      let bestDist = -1;
      for (let i = 0; i < candidates.length; i++) {
        const dist = paperDist2(candidates[i][1]);
        if (dist > bestDist) {
          bestDist = dist;
          pickI = i;
        }
      }
    } else {
      const num =
        autoIdx * (candidates.length - 1) + Math.floor((autoAssignCount - 1) / 2);
      pickI = Math.min(candidates.length - 1, Math.floor(num / (autoAssignCount - 1)));
    }
    const [slot, color] = candidates[pickI];
    autoIdx += 1;
    return {
      ...d,
      inkId: `palette_slot_${slot}`,
      name: `Swatch ${slot + 1} (${rgbToHex(color).toUpperCase()})`,
      color,
    };
  });
}

export interface ResolvedPlotterColors {
  bgColor: RgbTriple | null;
  monoInk: RgbTriple;
  penColors: RgbTriple[];
}

/**
 * Exact client-side mirror of Rust `chromoth_core::plotter::resolve_plotter_colors`
 * so the Plotter UI shows the live resolved paper & pen inks matching renders and SVG exports.
 */
export function resolvePlotterColorsFromPalette(
  plotter: {
    invertTone: boolean;
    syncPalette?: boolean;
    paletteBg?: boolean;
    inkPaletteSlot?: number | null;
    inkColor: RgbTriple;
    bgColor: RgbTriple | null;
  },
  ramp: RgbTriple[]
): ResolvedPlotterColors {
  const synced = plotter.syncPalette !== false;
  if (!synced || ramp.length === 0) {
    return {
      bgColor: plotter.bgColor,
      monoInk: plotter.inkColor,
      penColors: [],
    };
  }

  const PAPER_CONTRAST_THRESHOLD2 = 1275;
  const dist2 = (a: RgbTriple, b: RgbTriple): number => {
    const dr = a[0] - b[0];
    const dg = a[1] - b[1];
    const db = a[2] - b[2];
    return dr * dr + dg * dg + db * db;
  };
  const lumaI32 = (c: RgbTriple): number => 2126 * c[0] + 7152 * c[1] + 722 * c[2];
  const sameRgb = (a: RgbTriple, b: RgbTriple): boolean =>
    a[0] === b[0] && a[1] === b[1] && a[2] === b[2];

  let bgColor: RgbTriple | null = plotter.bgColor;
  if (plotter.paletteBg) {
    let chosen = ramp[0];
    let bestLuma = lumaI32(chosen);
    for (let i = 1; i < ramp.length; i++) {
      const l = lumaI32(ramp[i]);
      const better = plotter.invertTone ? l < bestLuma : l > bestLuma;
      if (better) {
        bestLuma = l;
        chosen = ramp[i];
      }
    }
    bgColor = chosen;
  }

  const uniqueColors: RgbTriple[] = [];
  for (const c of ramp) {
    if (!uniqueColors.some((k) => sameRgb(k, c))) {
      uniqueColors.push(c);
    }
  }

  let penColors: RgbTriple[];
  if (bgColor) {
    const bg = bgColor;
    const contrasting = uniqueColors.filter((c) => dist2(c, bg) >= PAPER_CONTRAST_THRESHOLD2);
    if (contrasting.length > 0) {
      penColors = contrasting;
    } else {
      let best = uniqueColors[0];
      let bestD2 = dist2(best, bg);
      for (let i = 1; i < uniqueColors.length; i++) {
        const d2 = dist2(uniqueColors[i], bg);
        if (d2 > bestD2) {
          bestD2 = d2;
          best = uniqueColors[i];
        }
      }
      penColors = [best];
    }
  } else {
    penColors = uniqueColors;
  }

  const slot = plotter.inkPaletteSlot;
  let monoInk: RgbTriple;
  if (typeof slot === "number" && slot >= 0 && slot < ramp.length) {
    monoInk = ramp[slot];
  } else {
    const refBg: RgbTriple = bgColor ?? (plotter.invertTone ? [0, 0, 0] : [255, 255, 255]);
    let best = penColors[0];
    let bestD2 = dist2(best, refBg);
    for (let i = 1; i < penColors.length; i++) {
      const d2 = dist2(penColors[i], refBg);
      if (d2 > bestD2) {
        bestD2 = d2;
        best = penColors[i];
      }
    }
    monoInk = best;
  }

  return {
    bgColor,
    monoInk,
    penColors,
  };
}
