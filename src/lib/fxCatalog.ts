import type { EffectKind } from "../types";

export type FxCategory =
  | "all"
  | "print"
  | "optics"
  | "cinema"
  | "color"
  | "time"
  | "anim"
  | "glitch";

export type FxGroupCategory = Exclude<FxCategory, "all">;

export interface FxCatalogItem {
  kind: EffectKind;
  label: string;
  shortLabel: string;
  title: string;
  category: FxGroupCategory;
  groupBadge: string;
  keywords: string[];
}

export const FX_CATEGORIES: { id: FxCategory; label: string }[] = [
  { id: "all", label: "ALL" },
  { id: "print", label: "PRINT" },
  { id: "optics", label: "OPTICS" },
  { id: "cinema", label: "CINEMA" },
  { id: "color", label: "COLOR" },
  { id: "time", label: "TIME" },
  { id: "anim", label: "ANIM" },
  { id: "glitch", label: "GLITCH" },
];

const FX_CATALOG_BY_KIND: Record<EffectKind, Omit<FxCatalogItem, "kind">> = {
  engine_layer: {
    label: "Engine Mix Track (Layer Any Engine)",
    shortLabel: "ENGINE",
    title: "MIX · ENGINE TRACK",
    category: "cinema",
    groupBadge: "MIX",
    keywords: [
      "engine",
      "layer",
      "mix",
      "composite",
      "blend",
      "mask",
      "track",
      "parallel",
      "serial",
      "render",
    ],
  },
  scan_processor: {
    label: "Scan Processor (Rutt-Etra 3D)",
    shortLabel: "RUTT-ETRA",
    title: "FX · SCAN PROCESSOR",
    category: "glitch",
    groupBadge: "SYNTH",
    keywords: [
      "rutt etra",
      "sandin",
      "scan",
      "oscilloscope",
      "analog",
      "synthesizer",
      "beam",
      "3d",
      "deflection",
      "phosphor",
    ],
  },
  crt_monitor: {
    label: "CRT Monitor (Filmed Tube)",
    shortLabel: "CRT TUBE",
    title: "FX · CRT MONITOR",
    category: "glitch",
    groupBadge: "SYNTH",
    keywords: [
      "crt",
      "monitor",
      "tube",
      "phosphor",
      "scanline",
      "bezel",
      "broadcast",
      "pvm",
      "curvature",
      "misconvergence",
    ],
  },
  analog_studio_chain: {
    label: "Analog Studio Chain (Vidicon/VHS)",
    shortLabel: "VIDICON",
    title: "FX · ANALOG CHAIN",
    category: "cinema",
    groupBadge: "SYNTH",
    keywords: [
      "vidicon",
      "vhs",
      "colourizer",
      "broadcast",
      "analog",
      "tape",
      "paik",
      "abe",
      "studio",
      "refilm",
    ],
  },
  signal_faults: {
    label: "Signal Faults (Degauss/Sync/Wall)",
    shortLabel: "FAULTS",
    title: "FX · SIGNAL FAULTS",
    category: "glitch",
    groupBadge: "SYNTH",
    keywords: [
      "degauss",
      "sync",
      "v-hold",
      "h-slip",
      "ghost",
      "rf",
      "ntsc",
      "cctv",
      "fault",
      "crt",
    ],
  },
  water_caustics: {
    label: "Water Caustics",
    shortLabel: "CAUSTICS",
    title: "FX · WATER CAUSTICS",
    category: "optics",
    groupBadge: "SURFACE",
    keywords: [
      "caustics",
      "water",
      "refraction",
      "voronoi",
      "sunlight",
      "ripple",
      "dispersion",
      "underwater",
    ],
  },
  liquid_chrome: {
    label: "Liquid Chrome",
    shortLabel: "CHROME",
    title: "FX · LIQUID CHROME",
    category: "color",
    groupBadge: "SURFACE",
    keywords: [
      "chrome",
      "mercury",
      "metal",
      "liquid",
      "specular",
      "reflection",
      "molten",
      "softbox",
    ],
  },
  topographic_isolines: {
    label: "Topographic Isolines",
    shortLabel: "ISOLINES",
    title: "FX · TOPO ISOLINES",
    category: "print",
    groupBadge: "SURFACE",
    keywords: [
      "topographic",
      "contour",
      "isolines",
      "elevation",
      "map",
      "terrain",
      "lines",
    ],
  },
  domain_warped_smoke: {
    label: "Domain-Warped Smoke",
    shortLabel: "SMOKE",
    title: "FX · WARPED SMOKE",
    category: "color",
    groupBadge: "SURFACE",
    keywords: [
      "smoke",
      "vapor",
      "fog",
      "fbm",
      "turbulence",
      "plume",
      "atmosphere",
      "haze",
    ],
  },
  crumpled_paper: {
    label: "Crumpled Paper",
    shortLabel: "CRUMPLE",
    title: "FX · CRUMPLED PAPER",
    category: "print",
    groupBadge: "SURFACE",
    keywords: [
      "paper",
      "crumple",
      "crease",
      "fold",
      "wrinkle",
      "texture",
      "faceted",
      "relief",
    ],
  },
  dithered_posterize: {
    label: "Dithered Posterize",
    shortLabel: "POSTERIZE",
    title: "FX · POSTERIZE",
    category: "print",
    groupBadge: "SURFACE",
    keywords: [
      "posterize",
      "dither",
      "bayer",
      "quantize",
      "banding",
      "contour",
      "levels",
      "halftone",
    ],
  },
  pixel_sort: {
    label: "Pixel Sort (Masked)",
    shortLabel: "PX SORT",
    title: "FX · PIXEL SORT",
    category: "time",
    groupBadge: "TIME",
    keywords: ["sort", "streak", "threshold", "luminance", "smear", "glitch"],
  },
  slit_scan: {
    label: "Slit-Scan (Temporal)",
    shortLabel: "SLIT-SCAN",
    title: "FX · SLIT-SCAN",
    category: "time",
    groupBadge: "TIME",
    keywords: ["time", "warp", "wave", "strip", "delay", "scan"],
  },
  datamosh: {
    label: "Datamosh (Optical Flow)",
    shortLabel: "DATAMOSH",
    title: "FX · DATAMOSH",
    category: "time",
    groupBadge: "TIME",
    keywords: ["mosh", "iframe", "compression", "block", "motion", "glitch"],
  },
  feedback_loop: {
    label: "Feedback Loop (Tunnel)",
    shortLabel: "FEEDBACK",
    title: "FX · FEEDBACK LOOP",
    category: "time",
    groupBadge: "TIME",
    keywords: ["echo", "recursive", "trail", "tunnel", "zoom", "video"],
  },
  blob_track: {
    label: "Blob Track (CV HUD)",
    shortLabel: "BLOB HUD",
    title: "FX · BLOB TRACK HUD",
    category: "anim",
    groupBadge: "HUD",
    keywords: ["yolo", "face", "ocr", "hud", "tracking", "reticle", "boxes", "cv", "detection"],
  },
  displacement: {
    label: "Displacement (Glass/Warp)",
    shortLabel: "DISPLACE",
    title: "FX · DISPLACEMENT",
    category: "optics",
    groupBadge: "OPTICS",
    keywords: ["fluted", "glass", "liquid", "ripple", "kaleidoscope", "refraction", "warp"],
  },
  oil_slick: {
    label: "Oil Slick (Thin-Film)",
    shortLabel: "OIL SLICK",
    title: "FX · OIL SLICK",
    category: "optics",
    groupBadge: "OPTICS",
    keywords: ["iridescent", "soap", "rainbow", "hydrocarbon", "thin-film", "interference", "slick", "oil"],
  },
  lichtenberg: {
    label: "Lichtenberg (Lightning / Burn)",
    shortLabel: "LICHTEN",
    title: "FX · LICHTENBERG",
    category: "optics",
    groupBadge: "FX",
    keywords: ["lightning", "bolt", "electricity", "wood burn", "pyrography", "fracture", "plasma", "arc"],
  },
  thermal: {
    label: "Thermal / FLIR",
    shortLabel: "THERMAL",
    title: "FX · THERMAL / FLIR",
    category: "color",
    groupBadge: "COLOR",
    keywords: ["infrared", "heat", "flir", "false color", "solarize", "gradient map"],
  },
  low_poly: {
    label: "Low Poly (Crystal)",
    shortLabel: "LOW POLY",
    title: "FX · LOW POLY",
    category: "optics",
    groupBadge: "VECTOR",
    keywords: ["delaunay", "triangles", "faceted", "mesh", "wireframe", "crystal", "voronoi"],
  },
  ntsc_vhs: {
    label: "NTSC / VHS Signal",
    shortLabel: "NTSC/VHS",
    title: "FX · NTSC / VHS",
    category: "glitch",
    groupBadge: "ANALOG",
    keywords: ["vhs", "crt", "analog", "tape", "scanline", "tracking", "retro", "composite"],
  },
  letterpress: {
    label: "Letterpress (Deboss)",
    shortLabel: "PRESS",
    title: "FX · LETTERPRESS",
    category: "print",
    groupBadge: "PRINT",
    keywords: ["emboss", "deboss", "relief", "ink", "meniscus", "paper", "printmaking"],
  },
  pigment_pool: {
    label: "Pigment Pool (Watercolor)",
    shortLabel: "PIGMENT",
    title: "FX · PIGMENT POOL",
    category: "print",
    groupBadge: "PRINT",
    keywords: ["watercolor", "wash", "bloom", "granulation", "ink", "paint"],
  },
  graphite_dry_brush: {
    label: "Graphite / Dry Brush",
    shortLabel: "GRAPHITE",
    title: "FX · GRAPHITE / BRUSH",
    category: "print",
    groupBadge: "PRINT",
    keywords: ["pencil", "sketch", "charcoal", "tooth", "bristle", "drawing"],
  },
  paper_fold_edge: {
    label: "Paper Fold & Deckle",
    shortLabel: "FOLD/EDGE",
    title: "FX · FOLD & DECKLE",
    category: "print",
    groupBadge: "PRINT",
    keywords: ["crease", "origami", "trifold", "deckle", "torn", "fiber", "paper"],
  },
  darkroom_print: {
    label: "Darkroom Print (Cyano/Lith/Gum)",
    shortLabel: "DARKROOM",
    title: "FX · DARKROOM PRINT",
    category: "print",
    groupBadge: "PRINT",
    keywords: ["cyanotype", "lith", "sepia", "selenium", "gum", "bichromate", "silver", "analog"],
  },
  ink_bleed: {
    label: "Ink Bleed (Trash Press)",
    shortLabel: "INK BLEED",
    title: "FX · INK BLEED",
    category: "print",
    groupBadge: "PRINT",
    keywords: ["risograph", "zine", "spread", "bleed", "press", "punk", "halftone"],
  },
  copyscan: {
    label: "Copyscan (Photocopy)",
    shortLabel: "COPYSCAN",
    title: "FX · COPYSCAN",
    category: "print",
    groupBadge: "PRINT",
    keywords: ["xerox", "photocopy", "scanner", "toner", "zine", "streaks", "noise"],
  },
  scuff_scratches: {
    label: "Scuff Scratches",
    shortLabel: "SCUFF",
    title: "FX · SCUFF SCRATCHES",
    category: "print",
    groupBadge: "WEAR",
    keywords: ["dust", "scratch", "distress", "grunge", "wear", "abrasion"],
  },
  print_wear: {
    label: "Print Wear (Stain/Char/FP)",
    shortLabel: "WEAR",
    title: "FX · PRINT WEAR",
    category: "print",
    groupBadge: "WEAR",
    keywords: ["water stain", "coffee ring", "burn", "char", "fingerprint", "vintage", "damage"],
  },
  lenticular: {
    label: "Lenticular / Fresnel",
    shortLabel: "LENS",
    title: "FX · LENTICULAR / FRESNEL",
    category: "optics",
    groupBadge: "OPTICS",
    keywords: ["ridge", "plastic", "fresnel", "prism", "refraction", "holographic"],
  },
  diffraction: {
    label: "Diffraction / Polarizer",
    shortLabel: "DIFFRACT",
    title: "FX · DIFFRACTION",
    category: "optics",
    groupBadge: "OPTICS",
    keywords: ["grating", "rainbow", "spectral", "polarizer", "stress", "birefringence"],
  },
  calcite_split: {
    label: "Calcite Double-Image",
    shortLabel: "CALCITE",
    title: "FX · CALCITE PRISM",
    category: "optics",
    groupBadge: "OPTICS",
    keywords: ["birefringence", "prism", "double", "ghost", "crystal", "split"],
  },
  vignette: {
    label: "Vignette",
    shortLabel: "VIGNETTE",
    title: "FX · VIGNETTE",
    category: "optics",
    groupBadge: "OPTICS",
    keywords: ["border", "fade", "falloff", "dark", "frame", "lens"],
  },
  lens_distortion: {
    label: "Lens / Fisheye Distortion",
    shortLabel: "LENS DIST",
    title: "FX · LENS DISTORTION",
    category: "optics",
    groupBadge: "OPTICS",
    keywords: ["fisheye", "barrel", "pincushion", "wide", "warp", "optic"],
  },
  film_stock: {
    label: "Film Stock & 3D LUT",
    shortLabel: "FILM",
    title: "FX · FILM STOCK & LUT",
    category: "cinema",
    groupBadge: "CINEMA",
    keywords: ["lut", "cube", "kodak", "cinestill", "fuji", "halation", "grain", "sprockets", "35mm"],
  },
  anamorphic_lens: {
    label: "Anamorphic & Iris",
    shortLabel: "ANAMORPH",
    title: "FX · ANAMORPHIC LENS",
    category: "cinema",
    groupBadge: "CINEMA",
    keywords: ["flare", "streak", "bokeh", "tilt shift", "promist", "cinema", "scope"],
  },
  noir_atmosphere: {
    label: "Noir & Rain Atmosphere",
    shortLabel: "NOIR",
    title: "FX · NOIR ATMOSPHERE",
    category: "cinema",
    groupBadge: "CINEMA",
    keywords: ["venetian blinds", "rain", "searchlight", "light leak", "shadow", "mood", "fog"],
  },
  heat_fracture: {
    label: "Heat Mirage / Fracture",
    shortLabel: "HEAT/FX",
    title: "FX · HEAT / FRACTURE",
    category: "cinema",
    groupBadge: "CINEMA",
    keywords: ["kintsugi", "shattered", "glass", "schlieren", "mirage", "crack", "gold"],
  },
  display_optics: {
    label: "Display & Dichroic Optics",
    shortLabel: "DISPLAY",
    title: "FX · DISPLAY OPTICS",
    category: "optics",
    groupBadge: "OPTICS",
    keywords: ["oled", "trinitron", "e-ink", "fiber optic", "dichroic", "subpixel", "screen"],
  },
  pixel_disintegrate: {
    label: "Pixel Disintegrate",
    shortLabel: "DISINTEGRATE",
    title: "FX · PIXEL DISINTEGRATE",
    category: "anim",
    groupBadge: "ANIM",
    keywords: ["scatter", "dissolve", "particles", "drift", "shatter", "sand"],
  },
  corona_pulse: {
    label: "Corona Pulse",
    shortLabel: "CORONA",
    title: "FX · CORONA PULSE",
    category: "anim",
    groupBadge: "ANIM",
    keywords: ["aura", "halo", "rings", "bloom", "pulse", "neon", "glow"],
  },
  scanline_melt: {
    label: "Scanline Melt",
    shortLabel: "MELT",
    title: "FX · SCANLINE MELT",
    category: "anim",
    groupBadge: "ANIM",
    keywords: ["drip", "sine", "wave", "crt", "melt", "chroma"],
  },
  echo_trail: {
    label: "Echo Trail",
    shortLabel: "ECHO",
    title: "FX · ECHO TRAIL",
    category: "anim",
    groupBadge: "ANIM",
    keywords: ["ghost", "afterimage", "streak", "motion", "smear", "trail"],
  },
  ascii_overlay: {
    label: "ASCII Overlay",
    shortLabel: "ASCII FX",
    title: "FX · ASCII OVERLAY",
    category: "anim",
    groupBadge: "ANIM",
    keywords: ["text", "characters", "braille", "runes", "matrix", "terminal", "glyph"],
  },
  epsilon_glow: {
    label: "Epsilon Glow",
    shortLabel: "GLOW",
    title: "FX · EPSILON GLOW",
    category: "optics",
    groupBadge: "OPTICS",
    keywords: ["bloom", "highlight", "neon", "soft", "glow", "halation"],
  },
  chromatic_aberration: {
    label: "Chromatic Aberration",
    shortLabel: "CHROMA",
    title: "FX · CHROMATIC ABERR.",
    category: "optics",
    groupBadge: "OPTICS",
    keywords: ["rgb", "split", "fringe", "prism", "color shift", "aberration"],
  },
  jpeg_glitch: {
    label: "JPEG Glitch",
    shortLabel: "JPEG",
    title: "FX · JPEG GLITCH",
    category: "glitch",
    groupBadge: "GLITCH",
    keywords: ["dct", "artifact", "compression", "corrupt", "macroblock", "glitch"],
  },
  lick: {
    label: "Lick (Wet Smear)",
    shortLabel: "LICK",
    title: "FX · LICK SMEAR",
    category: "print",
    groupBadge: "MEDIA",
    keywords: ["smudge", "wet", "smear", "drag", "ink", "paint"],
  },
  stress_relief: {
    label: "Stress Relief",
    shortLabel: "STRESS",
    title: "FX · STRESS RELIEF",
    category: "print",
    groupBadge: "MEDIA",
    keywords: ["crumple", "texture", "grain", "wrinkle", "relief"],
  },
  tint: {
    label: "Tint / Wash",
    shortLabel: "TINT",
    title: "FX · TINT WASH",
    category: "color",
    groupBadge: "COLOR",
    keywords: ["colorize", "duotone", "multiply", "screen", "overlay", "wash"],
  },
  selective_color: {
    label: "Selective Color Isolation",
    shortLabel: "SEL COLOR",
    title: "FX · SELECTIVE COLOR",
    category: "color",
    groupBadge: "COLOR",
    keywords: ["spot color", "keying", "isolate", "desaturate", "sin city", "chroma"],
  },
  blur: {
    label: "Blur",
    shortLabel: "BLUR",
    title: "FX · BLUR",
    category: "optics",
    groupBadge: "FILTER",
    keywords: ["gaussian", "soften", "smooth", "defocus", "out of focus"],
  },
  motion_blur: {
    label: "Motion / Radial Blur",
    shortLabel: "MOT BLUR",
    title: "FX · MOTION BLUR",
    category: "optics",
    groupBadge: "FILTER",
    keywords: ["radial", "zoom", "spin", "directional", "speed", "streak"],
  },
  sharpen: {
    label: "Sharpen",
    shortLabel: "SHARP",
    title: "FX · SHARPEN",
    category: "optics",
    groupBadge: "FILTER",
    keywords: ["crisp", "unsharp", "detail", "edge", "clarity"],
  },
};

const CATALOG_ORDER: EffectKind[] = [
  "engine_layer",
  "scan_processor",
  "crt_monitor",
  "analog_studio_chain",
  "signal_faults",
  "water_caustics",
  "liquid_chrome",
  "topographic_isolines",
  "domain_warped_smoke",
  "crumpled_paper",
  "dithered_posterize",
  "pixel_sort",
  "slit_scan",
  "datamosh",
  "feedback_loop",
  "blob_track",
  "displacement",
  "oil_slick",
  "lichtenberg",
  "thermal",
  "low_poly",
  "ntsc_vhs",
  "letterpress",
  "pigment_pool",
  "graphite_dry_brush",
  "paper_fold_edge",
  "darkroom_print",
  "ink_bleed",
  "copyscan",
  "scuff_scratches",
  "print_wear",
  "lenticular",
  "diffraction",
  "calcite_split",
  "vignette",
  "lens_distortion",
  "film_stock",
  "anamorphic_lens",
  "noir_atmosphere",
  "heat_fracture",
  "display_optics",
  "pixel_disintegrate",
  "corona_pulse",
  "scanline_melt",
  "echo_trail",
  "ascii_overlay",
  "epsilon_glow",
  "chromatic_aberration",
  "jpeg_glitch",
  "lick",
  "stress_relief",
  "tint",
  "selective_color",
  "blur",
  "motion_blur",
  "sharpen",
];

export const FX_CATALOG: FxCatalogItem[] = CATALOG_ORDER.map((kind) => ({
  kind,
  ...FX_CATALOG_BY_KIND[kind],
}));

const FX_META_MAP: Record<EffectKind, FxCatalogItem> = FX_CATALOG.reduce(
  (acc, item) => {
    acc[item.kind] = item;
    return acc;
  },
  {} as Record<EffectKind, FxCatalogItem>
);

export function getFxMeta(kind: EffectKind): FxCatalogItem {
  return FX_META_MAP[kind];
}

export function getFxShortLabel(kind: EffectKind): string {
  return FX_META_MAP[kind]?.shortLabel ?? kind.toUpperCase();
}

export function getFxTitle(kind: EffectKind): string {
  return FX_META_MAP[kind]?.title ?? `FX · ${kind.toUpperCase()}`;
}

function escapeRegExp(value: string): string {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function scoreFxMatch(
  item: FxCatalogItem,
  tokens: string[],
  normalizedQuery: string
): number | null {
  const labelLower = item.label.toLowerCase();
  const shortLower = item.shortLabel.toLowerCase();
  const kindLower = item.kind.toLowerCase();
  const groupLower = item.groupBadge.toLowerCase();
  const keywordsLower = item.keywords.map((k) => k.toLowerCase());
  const haystack = [
    labelLower,
    shortLower,
    groupLower,
    kindLower,
    ...keywordsLower,
  ].join(" ");

  for (const token of tokens) {
    if (!haystack.includes(token)) {
      return null;
    }
  }

  let score = 0;

  if (
    labelLower === normalizedQuery ||
    shortLower === normalizedQuery ||
    kindLower === normalizedQuery
  ) {
    score += 1000;
  } else if (labelLower.startsWith(normalizedQuery)) {
    score += 600;
  } else if (
    shortLower.startsWith(normalizedQuery) ||
    kindLower.startsWith(normalizedQuery)
  ) {
    score += 450;
  }

  for (const token of tokens) {
    const boundaryRe = new RegExp(`(?:^|[\\s(/\\-_])${escapeRegExp(token)}`);
    if (labelLower.startsWith(token)) {
      score += 220;
    } else if (boundaryRe.test(labelLower)) {
      score += 150;
    } else if (labelLower.includes(token)) {
      score += 60;
    }

    if (shortLower.startsWith(token) || kindLower.startsWith(token)) {
      score += 100;
    } else if (shortLower.includes(token) || kindLower.includes(token)) {
      score += 45;
    }

    if (keywordsLower.some((kw) => kw === token)) {
      score += 90;
    } else if (keywordsLower.some((kw) => kw.startsWith(token))) {
      score += 65;
    } else if (keywordsLower.some((kw) => kw.includes(token))) {
      score += 30;
    }

    if (groupLower === token) {
      score += 50;
    } else if (groupLower.includes(token)) {
      score += 20;
    }
  }

  return score;
}

function searchWithin(
  pool: FxCatalogItem[],
  tokens: string[],
  normalizedQuery: string
): FxCatalogItem[] {
  return pool
    .map((item, idx) => ({
      item,
      idx,
      score: scoreFxMatch(item, tokens, normalizedQuery),
    }))
    .filter(
      (entry): entry is { item: FxCatalogItem; idx: number; score: number } =>
        entry.score !== null
    )
    .sort((a, b) => b.score - a.score || a.idx - b.idx)
    .map((entry) => entry.item);
}

export function filterFxCatalog(
  query: string,
  category: FxCategory
): { items: FxCatalogItem[]; usedAllCategoryFallback: boolean } {
  const normalizedQuery = query.trim().toLowerCase();
  const tokens = normalizedQuery.split(/\s+/).filter(Boolean);

  if (tokens.length === 0) {
    const items =
      category === "all"
        ? FX_CATALOG
        : FX_CATALOG.filter((item) => item.category === category);
    return { items, usedAllCategoryFallback: false };
  }

  const scopedPool =
    category === "all"
      ? FX_CATALOG
      : FX_CATALOG.filter((item) => item.category === category);
  const scopedMatches = searchWithin(scopedPool, tokens, normalizedQuery);

  if (scopedMatches.length === 0 && category !== "all") {
    const fallbackMatches = searchWithin(FX_CATALOG, tokens, normalizedQuery);
    return {
      items: fallbackMatches,
      usedAllCategoryFallback: fallbackMatches.length > 0,
    };
  }

  return { items: scopedMatches, usedAllCategoryFallback: false };
}

const RECENT_FX_STORAGE_KEY = "chromoth.recentFxKinds";
const MAX_RECENT_FX = 3;

function isValidEffectKind(value: unknown): value is EffectKind {
  return (
    typeof value === "string" &&
    Object.prototype.hasOwnProperty.call(FX_META_MAP, value)
  );
}

export function readRecentFxKinds(): EffectKind[] {
  try {
    if (typeof window === "undefined" || !window.localStorage) {
      return [];
    }
    const raw = window.localStorage.getItem(RECENT_FX_STORAGE_KEY);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    const seen = new Set<EffectKind>();
    const valid: EffectKind[] = [];
    for (const item of parsed) {
      if (isValidEffectKind(item) && !seen.has(item)) {
        seen.add(item);
        valid.push(item);
        if (valid.length >= MAX_RECENT_FX) break;
      }
    }
    return valid;
  } catch {
    return [];
  }
}

export function recordRecentFxKind(kind: EffectKind): EffectKind[] {
  const current = readRecentFxKinds();
  const next = [kind, ...current.filter((k) => k !== kind)].slice(
    0,
    MAX_RECENT_FX
  );
  try {
    if (typeof window !== "undefined" && window.localStorage) {
      window.localStorage.setItem(RECENT_FX_STORAGE_KEY, JSON.stringify(next));
    }
  } catch {
    // Ignore storage quota / privacy mode errors
  }
  return next;
}
