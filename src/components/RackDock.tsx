import { memo, useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowLeft,
  ArrowRight,
  ChevronDown,
  ChevronUp,
  Dices,
  FileText,
  Link2,
  Pause,
  Play,
  Plus,
  RotateCcw,
  Shuffle,
  Sliders,
  Unlink,
  Upload,
  X,
} from "lucide-react";
import type {
  AlgorithmCategory,
  AlgorithmDescriptor,
  AnalogSynthConfig,
  AnalogSynthMode,
  AnamorphicFlareTint,
  AsciiCharset,
  BuiltinShape,
  CameraConfig,
  CmykPressConfig,
  CmykScreenMode,
  CompositorBlend,
  CompositorMask,
  CvModelId,
  CvModelInfo,
  DarkroomProcess,
  DiffractionMode,
  DirectConfig,
  DisplacementMode,
  DisplayOpticsMode,
  EffectKind,
  EffectLayer,
  EffectParams,
  EngineLayerSettings,
  FilmGateFormat,
  FilmStockLook,
  GeneratorKind,
  GraphiteBrushMode,
  HeatFractureMode,
  HudBoxStyle,
  HudDetectMode,
  HudFillMode,
  HudProfile,
  KineticTypeLayout,
  LenticularMode,
  MosaicConfig,
  MosaicStyle,
  MotionBlurMode,
  LichtenbergLayout,
  LichtenbergStyle,
  NoirAtmosphereMode,
  Palette,
  PaperFoldLayout,
  PipelineConfig,
  PixelSortAxis,
  PixelSortKey,
  PlotterAlgorithm,
  PrintWearMode,
  QuantizeMode,
  RenderMode,
  RisoInkSpec,
  RisoPaperStock,
  RisoPaperTexture,
  RisoScreenMode,
  RisoSeparationMode,
  ScanAxis,
  ScanColorMode,
  ShapeDistribution,
  SignalFaultMode,
  SlitScanMode,
  StrataLayout,
  TemporalPattern,
  ThermalPalette,
  TintBlendMode,
} from "../types";
import {
  collectPaletteCategories,
  filterPalettes,
  hexToRgb,
  resolveActiveColorRamp,
  resolvePlotterColorsFromPalette,
  resolveRisoDrumsFromPalette,
  rgbToHex,
} from "../lib/paletteUtils";
import { getFxTitle } from "../lib/fxCatalog";
import { isImeComposing, useDismissablePopover } from "../lib/useDismissableLayer";
import { FxSearchMenu } from "./FxSearchMenu";
import type { PaletteStudioTab } from "./PaletteStudioModal";
import { getEffectLinerNote } from "../lib/effectNotes";
import { RotaryKnob } from "./RotaryKnob";

export interface RackDockProps {
  layout: "side" | "bottom";
  algorithms: AlgorithmDescriptor[];
  asciiCharsets: AsciiCharset[];
  risoInks: RisoInkSpec[];
  palettes: Palette[];
  config: PipelineConfig;
  activeModule: string;
  focusSeq?: number;
  currentFrame: number;
  getCurrentFrame?: () => number;
  isPlaying: boolean;
  showTimeline: boolean;
  onFocusModule: (key: string) => void;
  onChangeConfig: (updater: (prev: PipelineConfig) => PipelineConfig) => void;
  onResetPreAdjust: () => void;
  onRandomizeAlgorithm: () => void;
  onShuffleSliders: () => void;
  onOpenPaletteStudio: (tab: PaletteStudioTab, palette?: Palette) => void;
  onImportPalette: () => void;
  onExportAsciiTxt: () => void;
  onImportCustomShape: () => void;
  onAddEffect: (kind: EffectKind) => void;
  onAddEngineLayer?: (engine: RenderMode) => void;
  onTogglePlay: () => void;
  onToggleTimeline: () => void;
  onLoadCubeLut?: () => Promise<{ name: string; cube: string } | null>;
  cvModels?: CvModelInfo[];
  installingCvModel?: CvModelId | null;
  onInstallCvModel?: (model: CvModelId) => void;
}

const CATEGORIES: { id: AlgorithmCategory; label: string }[] = [
  { id: "error_diffusion", label: "DIFF" },
  { id: "ordered", label: "ORD" },
  { id: "pattern", label: "PAT" },
  { id: "glitch", label: "GLT" },
  { id: "special", label: "SPC" },
  { id: "hardware", label: "HW" },
];

const QUANTIZE_MODES: { id: QuantizeMode; label: string }[] = [
  { id: "luminance_ramp", label: "RAMP" },
  { id: "nearest_oklab", label: "OKLAB" },
  { id: "nearest_rgb", label: "RGB" },
];

const TEMPORAL_PATTERNS: { id: TemporalPattern; label: string }[] = [
  { id: "blue_noise_shift", label: "1. Blue-Noise Shift" },
  { id: "bayer_phase_offset", label: "2. Bayer Phase" },
  { id: "crt_scanline_roll", label: "3. CRT Scanline Roll" },
  { id: "interlaced_flicker", label: "4. Interlaced Flicker" },
  { id: "analog_film_grain", label: "5. Analog Film Grain" },
  { id: "simplex_drift", label: "6. Simplex Drift" },
  { id: "wave_interference", label: "7. Wave Interference" },
  { id: "checker_strobe", label: "8. Checker Strobe" },
  { id: "seeded_jitter", label: "9. Stepped Jitter" },
];

const RISO_STOCKS: { id: RisoPaperStock; label: string }[] = [
  { id: "warm_cream", label: "CREAM" },
  { id: "newsprint", label: "NEWS" },
  { id: "pure_white", label: "WHITE" },
  { id: "kraft", label: "KRAFT" },
  { id: "obsidian", label: "BLACK" },
];

const RISO_SEPS: { id: RisoSeparationMode; label: string }[] = [
  { id: "auto_spot", label: "SPOT" },
  { id: "luminance_bands", label: "BANDS" },
  { id: "channel_rgb", label: "CMYK" },
];

const COMP_BLENDS: { id: CompositorBlend; label: string }[] = [
  { id: "normal", label: "NORM" },
  { id: "multiply", label: "MULT" },
  { id: "screen", label: "SCRN" },
  { id: "overlay", label: "OVRL" },
  { id: "difference", label: "DIFF" },
  { id: "exclusion", label: "EXCL" },
];

const COMP_MASKS: { id: CompositorMask; label: string }[] = [
  { id: "none", label: "ALL" },
  { id: "highlights", label: "HI" },
  { id: "shadows", label: "SHAD" },
  { id: "edges", label: "EDGE" },
];

const BLEND_MODES: TintBlendMode[] = ["colorize", "multiply", "screen", "overlay"];

const BUILTIN_SHAPES: BuiltinShape[] = [
  "dot",
  "ring",
  "square",
  "hollow_square",
  "diamond",
  "triangle_up",
  "triangle_down",
  "cross",
  "plus",
  "star4",
  "star5",
  "hexagon",
  "slash",
  "backslash",
  "heart",
  "skull",
];

function engineLayerTitle(engine: RenderMode): string {
  switch (engine) {
    case "direct":
      return "ENGINE · DIRECT";
    case "dither":
      return "ENGINE · DITHER";
    case "analog_synth":
      return "ENGINE · ANALOG SYNTH";
    case "cmyk_press":
      return "ENGINE · CMYK PRESS";
    case "mosaic":
      return "ENGINE · MOSAIC";
    case "ascii":
      return "ENGINE · ASCII";
    case "shape_shifter":
      return "ENGINE · SHAPE SHIFTER";
    case "risograph":
      return "ENGINE · RISOGRAPH";
    case "plotter":
      return "ENGINE · PLOTTER";
  }
}


const DEFAULT_DIRECT_CFG: DirectConfig = {
  exposure: 0,
  saturation: 1,
  warmth: 0,
  paletteGrade: 0,
  preserveLuma: true,
};

const DEFAULT_ANALOG_SYNTH_CFG: AnalogSynthConfig = {
  mode: "rutt_etra",
  scanAxis: "horizontal",
  scanLines: 104,
  elevation: 0.9,
  tiltX: -10,
  tiltY: 16,
  beamGlow: 1.05,
  colorMode: "phosphor_cyan",
  colourizer: 0.78,
  delayOutline: 0.48,
  tubeDrive: 1.45,
  oscMix: 0.35,
  oscFreq: 6,
  syncPalette: true,
};

const DEFAULT_CMYK_PRESS_CFG: CmykPressConfig = {
  screen: "rosette",
  lpi: 52,
  dotGain: 0.28,
  misregistration: 1.4,
  keyBlack: 0.75,
  paperStock: "warm_cream",
  paperGrain: 0.28,
  angleOffset: 0,
  syncPalette: false,
};

const DEFAULT_MOSAIC_CFG: MosaicConfig = {
  style: "voronoi",
  cellSize: 28,
  jitter: 0.72,
  edgeAdapt: 0.55,
  groutWidth: 1.6,
  groutColor: [14, 15, 19],
  bevel: 0.38,
  syncPalette: false,
  seed: 42,
};

function RackDockImpl({
  layout,
  algorithms,
  asciiCharsets,
  risoInks,
  palettes,
  config,
  activeModule,
  focusSeq = 0,
  currentFrame,
  getCurrentFrame,
  isPlaying,
  showTimeline,
  onFocusModule,
  onChangeConfig,
  onResetPreAdjust,
  onRandomizeAlgorithm,
  onShuffleSliders,
  onOpenPaletteStudio,
  onImportPalette,
  onExportAsciiTxt,
  onImportCustomShape,
  onAddEffect,
  onAddEngineLayer,
  onTogglePlay,
  onToggleTimeline,
  onLoadCubeLut,
  cvModels = [],
  installingCvModel = null,
  onInstallCvModel,
}: RackDockProps) {
  const [openPopover, setOpenPopover] = useState<
    null | "algo" | "ascii" | "shapes" | "riso" | "palette" | "temporal" | "add_fx"
  >(null);
  const [algoCat, setAlgoCat] = useState<AlgorithmCategory>("ordered");
  const [algoQuery, setAlgoQuery] = useState("");
  const [asciiQuery, setAsciiQuery] = useState("");
  const [palCat, setPalCat] = useState("All");
  const [palQuery, setPalQuery] = useState("");
  const [openNotes, setOpenNotes] = useState<Record<string, boolean>>({});

  const dockRef = useRef<HTMLDivElement | null>(null);
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const swGridRef = useRef<HTMLDivElement | null>(null);
  const palWheelAccRef = useRef(0);
  const modRefs = useRef<Record<string, HTMLDivElement | null>>({});

  // Sync category tab when algorithm changes externally (preset or agentic command)
  const activeAlgo = useMemo(
    () => algorithms.find((a) => a.id === config.algorithm.id) ?? algorithms[0],
    [algorithms, config.algorithm.id]
  );

  useEffect(() => {
    if (activeAlgo) {
      setAlgoCat(activeAlgo.category);
    }
  }, [activeAlgo]);

  // Smoothly scroll focused module into view ONLY when explicitly jumped to from SignalChainBar / +FX
  // (never when clicking directly inside a rack module, which would jerk controls under the cursor)
  useEffect(() => {
    if (!focusSeq) return;
    const el = modRefs.current[activeModule];
    if (el) {
      el.scrollIntoView({ behavior: "smooth", inline: "nearest", block: "nearest" });
    }
  }, [focusSeq]); // eslint-disable-line react-hooks/exhaustive-deps

  const activePopoverTriggerRef = useRef<HTMLElement | null>(null);

  useEffect(() => {
    if (!openPopover) {
      activePopoverTriggerRef.current = null;
      return;
    }
    const trigger = dockRef.current?.querySelector<HTMLElement>(
      `[data-rk-popover-trigger="${openPopover}"], [data-rk-popover="${openPopover}"] > button, [data-rk-popover="${openPopover}"] button`
    );
    activePopoverTriggerRef.current = trigger ?? null;
  }, [openPopover]);

  // Close active popover on Escape, focus-out, or outside click (capture-phase, scoped to the active popover anchor)
  useDismissablePopover({
    open: openPopover !== null,
    onClose: () => setOpenPopover(null),
    isInside: (target) =>
      Boolean(
        openPopover &&
          target instanceof Element &&
          target.closest(`[data-rk-popover="${openPopover}"]`)
      ),
    returnFocusRef: activePopoverTriggerRef,
  });

  // Reset search queries cleanly whenever popovers close so next open shows full catalog
  useEffect(() => {
    if (openPopover !== "algo" && algoQuery) setAlgoQuery("");
    if (openPopover !== "ascii" && asciiQuery) setAsciiQuery("");
    if (openPopover !== "palette" && palQuery) setPalQuery("");
  }, [openPopover, algoQuery, asciiQuery, palQuery]);

  const filteredAlgos = useMemo(() => {
    const q = algoQuery.trim().toLowerCase();
    return algorithms.filter((a) =>
      q
        ? a.name.toLowerCase().includes(q) || a.description.toLowerCase().includes(q)
        : a.category === algoCat
    );
  }, [algorithms, algoCat, algoQuery]);

  const filteredCharsets = useMemo(() => {
    const q = asciiQuery.trim().toLowerCase();
    if (!q) return asciiCharsets;
    return asciiCharsets.filter(
      (c) =>
        c.name.toLowerCase().includes(q) || c.category.toLowerCase().includes(q)
    );
  }, [asciiCharsets, asciiQuery]);

  const paletteCategories = useMemo(
    () => collectPaletteCategories(palettes),
    [palettes]
  );
  const filteredPalettes = useMemo(
    () => filterPalettes(palettes, palCat, palQuery),
    [palettes, palCat, palQuery]
  );
  const activePalette = useMemo(
    () => palettes.find((p) => p.id === config.color.paletteId) ?? palettes[0],
    [palettes, config.color.paletteId]
  );
  const displayColors = config.color.customColors ?? activePalette?.colors ?? [];
  const palettesRef = useRef(palettes);
  palettesRef.current = palettes;

  const resolveDrumsFor = (cfg: PipelineConfig) =>
    resolveRisoDrumsFromPalette(
      cfg.riso?.drums ?? [],
      cfg.color,
      palettesRef.current,
      cfg.riso?.paperStock ?? "warm_cream",
      cfg.riso?.customPaper ?? null,
      Boolean(cfg.riso?.syncPalette)
    );

  const risoSynced = Boolean(config.riso?.syncPalette);
  const activePaletteRamp = useMemo(
    () => resolveActiveColorRamp(config.color, palettes),
    [config.color, palettes]
  );
  const resolvedRisoDrums = useMemo(
    () =>
      resolveRisoDrumsFromPalette(
        config.riso?.drums ?? [],
        config.color,
        palettes,
        config.riso?.paperStock ?? "warm_cream",
        config.riso?.customPaper ?? null,
        risoSynced
      ),
    [
      config.riso?.drums,
      config.riso?.paperStock,
      config.riso?.customPaper,
      config.color,
      palettes,
      risoSynced,
    ]
  );

  const hasPinnedRisoSlots = Boolean(
    risoSynced &&
      config.riso?.drums?.some(
        (d) =>
          typeof d.paletteSlot === "number" &&
          d.paletteSlot >= 0 &&
          d.paletteSlot < activePaletteRamp.length
      )
  );

  const assignDrumPaletteSlot = (drumId: string, slotIdx: number) => {
    onChangeConfig((p) => {
      const ramp = resolveActiveColorRamp(p.color, palettesRef.current);
      const color = ramp[slotIdx];
      if (!color) return p;
      const label = `Swatch ${slotIdx + 1} (${rgbToHex(color).toUpperCase()})`;
      if (p.riso.syncPalette) {
        const targetDrum = p.riso.drums.find((d) => d.id === drumId);
        const prevSlot = targetDrum?.paletteSlot ?? null;
        return {
          ...p,
          riso: {
            ...p.riso,
            drums: p.riso.drums.map((d) => {
              if (d.id === drumId) {
                return { ...d, enabled: true, paletteSlot: slotIdx };
              }
              // If another drum already pinned this exact slot/RGB, swap or hand back to auto
              if (
                typeof d.paletteSlot === "number" &&
                d.paletteSlot >= 0 &&
                d.paletteSlot < ramp.length &&
                (d.paletteSlot === slotIdx ||
                  (ramp[d.paletteSlot][0] === color[0] &&
                    ramp[d.paletteSlot][1] === color[1] &&
                    ramp[d.paletteSlot][2] === color[2]))
              ) {
                return { ...d, paletteSlot: prevSlot };
              }
              return d;
            }),
          },
        };
      }
      return {
        ...p,
        riso: {
          ...p.riso,
          drums: p.riso.drums.map((d) =>
            d.id === drumId
              ? {
                  ...d,
                  enabled: true,
                  inkId: "custom",
                  name: label,
                  color,
                  paletteSlot: null,
                }
              : d
          ),
        },
      };
    });
  };

  const toggleRisoPaletteSync = () => {
    onChangeConfig((p) => {
      const nextSync = !p.riso.syncPalette;
      if (!nextSync) {
        // Snapshot the live palette-synced colors into the drums while preserving armed state & pins
        const resolved = resolveDrumsFor(p);
        const snap = resolved.map((d, idx) => ({
          ...d,
          enabled: p.riso.drums[idx]?.enabled ?? d.enabled,
          inkId: d.inkId.startsWith("palette_") ? "custom" : d.inkId,
          paletteSlot: p.riso.drums[idx]?.paletteSlot ?? null,
        }));
        return {
          ...p,
          riso: { ...p.riso, syncPalette: false, drums: snap },
        };
      }
      return {
        ...p,
        riso: { ...p.riso, syncPalette: true },
      };
    });
  };

  const plotterSynced = config.plotter?.syncPalette !== false;
  const resolvedPlotter = useMemo(
    () =>
      config.plotter
        ? resolvePlotterColorsFromPalette(config.plotter, activePaletteRamp)
        : { bgColor: null, monoInk: [22, 22, 26] as [number, number, number], penColors: [] },
    [config.plotter, activePaletteRamp]
  );

  const togglePlotterPaletteSync = () => {
    onChangeConfig((p) => {
      const currentlySynced = p.plotter.syncPalette !== false;
      if (currentlySynced) {
        // Snapshot resolved palette pen & paper into manual fields so unlinking never causes a color jump
        const ramp = resolveActiveColorRamp(p.color, palettes);
        const resolved = resolvePlotterColorsFromPalette(p.plotter, ramp);
        return {
          ...p,
          plotter: {
            ...p.plotter,
            syncPalette: false,
            paletteBg: false,
            inkPaletteSlot: null,
            inkColor: resolved.monoInk,
            bgColor: resolved.bgColor,
          },
        };
      }
      return {
        ...p,
        plotter: {
          ...p.plotter,
          syncPalette: true,
        },
      };
    });
  };

  const palWheelStateRef = useRef({
    filteredPalettes,
    paletteId: config.color.paletteId,
    onChangeConfig,
  });
  palWheelStateRef.current = {
    filteredPalettes,
    paletteId: config.color.paletteId,
    onChangeConfig,
  };

  // Native non-passive wheel listener on palette swatch grid with detent accumulation
  // so trackpads and high-res wheels step smoothly 1 palette per notch without over-spinning
  useEffect(() => {
    const el = swGridRef.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      const { filteredPalettes: list, paletteId, onChangeConfig: update } =
        palWheelStateRef.current;
      if (list.length === 0) return;
      e.preventDefault();
      e.stopPropagation();
      const mult = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? 240 : 1;
      const dy = e.deltaY * mult;
      // Reset accumulator on direction reversal for crisp responsiveness
      if (
        (palWheelAccRef.current > 0 && dy < 0) ||
        (palWheelAccRef.current < 0 && dy > 0)
      ) {
        palWheelAccRef.current = 0;
      }
      palWheelAccRef.current += dy;
      const THRESHOLD = 28;
      if (Math.abs(palWheelAccRef.current) < THRESHOLD) return;
      const dir = palWheelAccRef.current > 0 ? 1 : -1;
      palWheelAccRef.current = 0;
      const cur = list.findIndex((p) => p.id === paletteId);
      const next = list[((cur < 0 ? 0 : cur) + dir + list.length) % list.length];
      update((prev) => ({
        ...prev,
        color: {
          ...prev.color,
          paletteId: next.id,
          customColors: null,
          depth: Math.max(2, Math.min(32, next.colors.length)),
        },
        riso: {
          ...prev.riso,
          drums: prev.riso.drums.map((d) => ({ ...d, paletteSlot: null })),
        },
        plotter: {
          ...prev.plotter,
          inkPaletteSlot: null,
        },
      }));
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, []);

  const updateFxLayer = (
    id: string,
    updater: (layer: EffectLayer) => EffectLayer
  ) => {
    onChangeConfig((prev) => ({
      ...prev,
      effectStack: prev.effectStack.map((l) => (l.id === id ? updater(l) : l)),
    }));
  };

  const moveFxLayer = (idx: number, dir: -1 | 1) => {
    onChangeConfig((prev) => {
      const target = idx + dir;
      if (target < 0 || target >= prev.effectStack.length) return prev;
      const next = [...prev.effectStack];
      const [item] = next.splice(idx, 1);
      next.splice(target, 0, item);
      // Remap FX modulator layerIndex references so reordering never retargets LFOs
      const nextMods = prev.timeline.modulators?.map((m) => {
        if (m.target.kind !== "effect_param") return m;
        const li = m.target.layerIndex;
        const remapped = li === idx ? target : li === target ? idx : li;
        return remapped === li
          ? m
          : { ...m, target: { ...m.target, layerIndex: remapped } };
      });
      return {
        ...prev,
        effectStack: next,
        timeline: nextMods
          ? { ...prev.timeline, modulators: nextMods }
          : prev.timeline,
      };
    });
  };

  const removeFxLayer = (id: string) => {
    onChangeConfig((prev) => {
      const removedIdx = prev.effectStack.findIndex((l) => l.id === id);
      const nextStack = prev.effectStack.filter((l) => l.id !== id);
      const nextTracks = prev.timeline.tracks.filter(
        (t) => !(t.param === "fx_mix" && t.targetFxId === id)
      );
      const nextMods =
        removedIdx < 0
          ? prev.timeline.modulators
          : prev.timeline.modulators
              ?.filter(
                (m) =>
                  !(m.target.kind === "effect_param" && m.target.layerIndex === removedIdx)
              )
              .map((m) => {
                if (
                  m.target.kind === "effect_param" &&
                  m.target.layerIndex > removedIdx
                ) {
                  return {
                    ...m,
                    target: { ...m.target, layerIndex: m.target.layerIndex - 1 },
                  };
                }
                return m;
              });
      return {
        ...prev,
        effectStack: nextStack,
        timeline: {
          ...prev.timeline,
          tracks: nextTracks,
          ...(nextMods !== undefined ? { modulators: nextMods } : {}),
        },
      };
    });
  };

  const activeCharset = asciiCharsets.find((c) => c.id === config.ascii.charsetId);

  // Native non-passive horizontal wheel scroll for bottom rack layout
  useEffect(() => {
    const el = scrollRef.current;
    if (!el || layout !== "bottom") return;
    const onWheel = (e: WheelEvent) => {
      const target = e.target as HTMLElement | null;
      // Allow inner scrolling inside popovers and never steal wheel from dials, swatches, or inputs
      if (
        target?.closest(
          ".rk-up-popover, .rk-knob, .rk-sw-grid, input, select, textarea"
        )
      ) {
        return;
      }
      // If a module body has vertical overflow (fallback on small displays), let it scroll vertically first
      const modBody = target?.closest(".rk-mod-body") as HTMLElement | null;
      if (modBody && modBody.scrollHeight > modBody.clientHeight + 2) {
        const atTop = modBody.scrollTop <= 0 && e.deltaY < 0;
        const atBottom =
          modBody.scrollTop + modBody.clientHeight >= modBody.scrollHeight - 1 &&
          e.deltaY > 0;
        if (!atTop && !atBottom) {
          return;
        }
      }
      const mult = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? 240 : 1;
      const dx = e.deltaX * mult;
      const dy = e.deltaY * mult;
      if (Math.abs(dy) > Math.abs(dx)) {
        e.preventDefault();
        el.scrollLeft += dy;
      }
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, [layout]);

  return (
    <section
      className={`rack-dock-shell ${layout === "side" ? "is-side" : "is-bottom"}`}
      ref={dockRef}
    >
      <div
        className="rack-scroll"
        ref={scrollRef}
      >
        {/* ═══ MODULE 00: LIVE GENERATOR (only shown when enabled — toggle via MEDIA/GEN in top bar) ═══ */}
        {config.generator?.enabled && (
        <div
          ref={(el) => {
            modRefs.current["source"] = el;
          }}
          className={`rk-mod rk-mod-source is-acid-top ${activeModule === "source" ? "is-focused" : ""}`}
          onClick={() => onFocusModule("source")}
        >
          <div className="rk-mod-hdr">
            <span className="rk-mod-title">
              <span className="rk-num">00</span>
              LIVE GENERATOR
            </span>
            <button
              className="rk-chip-btn is-on"
              onClick={(e) => {
                e.stopPropagation();
                onChangeConfig((p) => ({
                  ...p,
                  generator: { ...p.generator, enabled: false },
                }));
              }}
              title="Disable Live Generator and return to imported media"
            >
              GEN ON
            </button>
          </div>

          <div className="rk-mod-body">
              <div className="rk-seg-pair">
                <div className="rk-seg-row rk-gen-kind-grid">
                  {(
                    [
                      { id: "kinetic_type", label: "TYPE" },
                      { id: "mesh_gradient", label: "MESH" },
                      { id: "simplex_noise", label: "NOISE" },
                      { id: "optical_moire", label: "MOIRE" },
                      { id: "combed_marbling", label: "MARBLE" },
                      { id: "contour_strata", label: "STRATA" },
                      { id: "lichtenberg", label: "BOLT" },
                    ] as { id: GeneratorKind; label: string }[]
                  ).map((k) => (
                    <button
                      key={k.id}
                      className={`rk-seg-btn ${config.generator.kind === k.id ? "is-acid" : ""}`}
                      onClick={() =>
                        onChangeConfig((p) => ({
                          ...p,
                          generator: { ...p.generator, kind: k.id },
                        }))
                      }
                    >
                      {k.label}
                    </button>
                  ))}
                </div>

                {config.generator.kind === "contour_strata" && (
                  <>
                    <span className="rk-seg-sep" />
                    <div className="rk-seg-row">
                      {(
                        [
                          { id: "damascus", label: "DAMASCUS" },
                          { id: "agate_cavity", label: "AGATE" },
                        ] as { id: StrataLayout; label: string }[]
                      ).map((sl) => (
                        <button
                          key={sl.id}
                          className={`rk-seg-btn ${
                            (config.generator.strataLayout ?? "damascus") === sl.id ? "is-acid" : ""
                          }`}
                          onClick={() =>
                            onChangeConfig((p) => ({
                              ...p,
                              generator: { ...p.generator, strataLayout: sl.id },
                            }))
                          }
                        >
                          {sl.label}
                        </button>
                      ))}
                    </div>
                  </>
                )}

                {config.generator.kind === "lichtenberg" && (
                  <>
                    <span className="rk-seg-sep" />
                    <div className="rk-seg-row">
                      {(
                        [
                          { id: "radial", label: "RADIAL" },
                          { id: "bipolar", label: "BIPOLAR" },
                          { id: "cascade", label: "CASCADE" },
                        ] as { id: LichtenbergLayout; label: string }[]
                      ).map((ll) => (
                        <button
                          key={ll.id}
                          className={`rk-seg-btn ${
                            (config.generator.lichtenbergLayout ?? "radial") === ll.id ? "is-acid" : ""
                          }`}
                          onClick={() =>
                            onChangeConfig((p) => ({
                              ...p,
                              generator: { ...p.generator, lichtenbergLayout: ll.id },
                            }))
                          }
                        >
                          {ll.label}
                        </button>
                      ))}
                    </div>
                  </>
                )}

                {config.generator.kind === "kinetic_type" && (
                  <>
                    <span className="rk-seg-sep" />
                    <div className="rk-seg-row">
                      {(
                        [
                          { id: "wave", label: "WAVE" },
                          { id: "ribbon", label: "RIBBON" },
                          { id: "repeat_grid", label: "GRID" },
                          { id: "swiss_poster", label: "SWISS" },
                        ] as { id: KineticTypeLayout; label: string }[]
                      ).map((l) => (
                        <button
                          key={l.id}
                          className={`rk-seg-btn ${
                            config.generator.layout === l.id ? "is-acid" : ""
                          }`}
                          onClick={() =>
                            onChangeConfig((p) => ({
                              ...p,
                              generator: { ...p.generator, layout: l.id },
                            }))
                          }
                        >
                          {l.label}
                        </button>
                      ))}
                    </div>
                  </>
                )}
              </div>

              {config.generator.kind === "kinetic_type" && (
                <div className="rk-input-pair">
                  <input
                    type="text"
                    className="rk-search-input"
                    placeholder="Headline text…"
                    value={config.generator.text}
                    onChange={(e) =>
                      onChangeConfig((p) => ({
                        ...p,
                        generator: { ...p.generator, text: e.target.value },
                      }))
                    }
                  />
                  {config.generator.layout === "swiss_poster" && (
                    <input
                      type="text"
                      className="rk-search-input"
                      placeholder="Poster subtext…"
                      value={config.generator.subtext}
                      onChange={(e) =>
                        onChangeConfig((p) => ({
                          ...p,
                          generator: { ...p.generator, subtext: e.target.value },
                        }))
                      }
                    />
                  )}
                </div>
              )}

              <div className="rk-knob-row">
                <RotaryKnob
                  label="SCALE"
                  value={config.generator.scale}
                  min={0.3}
                  max={2.5}
                  step={0.05}
                  defaultValue={1}
                  size={42}
                  display={`${config.generator.scale.toFixed(2)}×`}
                  onChange={(scale) =>
                    onChangeConfig((p) => ({
                      ...p,
                      generator: { ...p.generator, scale },
                    }))
                  }
                />
                <RotaryKnob
                  label="DIST"
                  value={config.generator.distortion}
                  min={0}
                  max={1}
                  step={0.02}
                  defaultValue={0.45}
                  size={42}
                  display={`${Math.round(config.generator.distortion * 100)}%`}
                  onChange={(distortion) =>
                    onChangeConfig((p) => ({
                      ...p,
                      generator: { ...p.generator, distortion },
                    }))
                  }
                />
                <RotaryKnob
                  label="SPEED"
                  value={config.generator.speed}
                  min={0}
                  max={4}
                  step={0.25}
                  defaultValue={1}
                  size={42}
                  display={`${config.generator.speed.toFixed(1)}×`}
                  onChange={(speed) =>
                    onChangeConfig((p) => ({
                      ...p,
                      generator: { ...p.generator, speed },
                    }))
                  }
                />
                <RotaryKnob
                  label="ANGLE"
                  value={config.generator.angle}
                  min={0}
                  max={360}
                  step={2}
                  defaultValue={12}
                  size={42}
                  display={`${Math.round(config.generator.angle)}°`}
                  onChange={(angle) =>
                    onChangeConfig((p) => ({
                      ...p,
                      generator: { ...p.generator, angle },
                    }))
                  }
                />
              </div>

              <div className="rk-seg-row">
                <label className="rk-inline-color" title="Primary color">
                  <span>A</span>
                  <input
                    type="color"
                    className="rk-color-well"
                    value={rgbToHex(config.generator.colorA)}
                    onChange={(e) => {
                      const rgb = hexToRgb(e.target.value);
                      if (rgb) {
                        onChangeConfig((p) => ({
                          ...p,
                          generator: { ...p.generator, colorA: rgb },
                        }));
                      }
                    }}
                  />
                </label>
                <label className="rk-inline-color" title="Accent color">
                  <span>B</span>
                  <input
                    type="color"
                    className="rk-color-well"
                    value={rgbToHex(config.generator.colorB)}
                    onChange={(e) => {
                      const rgb = hexToRgb(e.target.value);
                      if (rgb) {
                        onChangeConfig((p) => ({
                          ...p,
                          generator: { ...p.generator, colorB: rgb },
                        }));
                      }
                    }}
                  />
                </label>
                <label className="rk-inline-color" title="Canvas background">
                  <span>BG</span>
                  <input
                    type="color"
                    className="rk-color-well"
                    value={rgbToHex(config.generator.bgColor)}
                    onChange={(e) => {
                      const rgb = hexToRgb(e.target.value);
                      if (rgb) {
                        onChangeConfig((p) => ({
                          ...p,
                          generator: { ...p.generator, bgColor: rgb },
                        }));
                      }
                    }}
                  />
                </label>
              </div>
            </div>
        </div>
        )}

        {/* ═══ MODULE 00B: CAMERA MOTION (when enabled) ═══ */}
        {config.camera?.enabled && (() => {
          const cam: CameraConfig = config.camera;
          const patchCam = (patch: Partial<CameraConfig>) =>
            onChangeConfig((p) => ({
              ...p,
              camera: {
                enabled: true,
                zoom: 1.0,
                zoomDelta: 0.16,
                panX: 0.0,
                panY: 0.0,
                panDeltaX: 0.06,
                panDeltaY: 0.0,
                rotation: 0.0,
                handheld: 0.25,
                speed: 1.0,
                seamlessLoop: true,
                ...(p.camera ?? {}),
                ...patch,
              },
            }));
          return (
            <div
              ref={(el) => {
                modRefs.current["camera"] = el;
              }}
              className={`rk-mod rk-mod-tone ${activeModule === "camera" ? "is-focused" : ""}`}
              onClick={() => onFocusModule("camera")}
            >
              <div className="rk-mod-hdr">
                <span className="rk-mod-title">
                  <span className="rk-num">00B</span>CAMERA
                </span>
                <div className="rk-mod-tools">
                  <button
                    className={`rk-chip-btn ${cam.seamlessLoop ? "is-on" : ""}`}
                    onClick={(e) => {
                      e.stopPropagation();
                      patchCam({ seamlessLoop: !cam.seamlessLoop });
                    }}
                    title="Oscillate smoothly back to start for seamless loops"
                  >
                    LOOP
                  </button>
                  <button
                    className="rk-icon-btn"
                    onClick={(e) => {
                      e.stopPropagation();
                      patchCam({ enabled: false });
                    }}
                    title="Disable Camera Motion"
                  >
                    <X size={11} />
                  </button>
                </div>
              </div>

              <div className="rk-mod-body">
                <div className="rk-knob-row">
                  <RotaryKnob
                    accent="acid"
                    label="ZOOM"
                    value={cam.zoom}
                    min={0.5}
                    max={3.0}
                    step={0.02}
                    defaultValue={1.0}
                    size={40}
                    display={`${cam.zoom.toFixed(2)}×`}
                    onChange={(zoom) => patchCam({ zoom })}
                  />
                  <RotaryKnob
                    accent="acid"
                    label="Z-SWP"
                    value={cam.zoomDelta}
                    min={-0.6}
                    max={0.8}
                    step={0.02}
                    defaultValue={0.16}
                    size={40}
                    display={`${cam.zoomDelta >= 0 ? "+" : ""}${cam.zoomDelta.toFixed(2)}`}
                    onChange={(zoomDelta) => patchCam({ zoomDelta })}
                  />
                  <RotaryKnob
                    accent="acid"
                    label="PAN X"
                    value={cam.panDeltaX}
                    min={-0.5}
                    max={0.5}
                    step={0.01}
                    defaultValue={0.06}
                    size={40}
                    display={`${Math.round(cam.panDeltaX * 100)}%`}
                    onChange={(panDeltaX) => patchCam({ panDeltaX })}
                  />
                  <RotaryKnob
                    accent="acid"
                    label="PAN Y"
                    value={cam.panDeltaY}
                    min={-0.5}
                    max={0.5}
                    step={0.01}
                    defaultValue={0.0}
                    size={40}
                    display={`${Math.round(cam.panDeltaY * 100)}%`}
                    onChange={(panDeltaY) => patchCam({ panDeltaY })}
                  />
                </div>
                <div className="rk-knob-row">
                  <RotaryKnob
                    accent="acid"
                    label="ROLL"
                    value={cam.rotation}
                    min={-45}
                    max={45}
                    step={0.5}
                    defaultValue={0}
                    size={40}
                    display={`${cam.rotation >= 0 ? "+" : ""}${cam.rotation.toFixed(1)}°`}
                    onChange={(rotation) => patchCam({ rotation })}
                  />
                  <RotaryKnob
                    accent="acid"
                    label="DRIFT"
                    value={cam.handheld}
                    min={0}
                    max={1}
                    step={0.02}
                    defaultValue={0.25}
                    size={40}
                    display={`${Math.round(cam.handheld * 100)}%`}
                    onChange={(handheld) => patchCam({ handheld })}
                  />
                  <RotaryKnob
                    accent="acid"
                    label="SPEED"
                    value={cam.speed}
                    min={0}
                    max={4}
                    step={0.25}
                    defaultValue={1.0}
                    size={40}
                    display={`${cam.speed.toFixed(2)}×`}
                    onChange={(speed) => patchCam({ speed })}
                  />
                  <RotaryKnob
                    accent="acid"
                    label="OFF X"
                    value={cam.panX}
                    min={-0.5}
                    max={0.5}
                    step={0.01}
                    defaultValue={0}
                    size={40}
                    display={`${Math.round(cam.panX * 100)}%`}
                    onChange={(panX) => patchCam({ panX })}
                  />
                </div>
              </div>
            </div>
          );
        })()}

        {/* ═══ MODULE 01: PRE-TONE ═══ */}
        <div
          ref={(el) => {
            modRefs.current["tone"] = el;
          }}
          className={`rk-mod rk-mod-tone ${activeModule === "tone" ? "is-focused" : ""}`}
          onClick={() => onFocusModule("tone")}
        >
          <div className="rk-mod-hdr">
            <span className="rk-mod-title">
              <span className="rk-num">01</span>PRE-TONE
            </span>
            <div className="rk-mod-tools">
              <button
                className={`rk-chip-btn ${config.camera?.enabled ? "is-on" : ""}`}
                onClick={(e) => {
                  e.stopPropagation();
                  onChangeConfig((p) => {
                    const base: CameraConfig = p.camera ?? {
                      enabled: false,
                      zoom: 1.0,
                      zoomDelta: 0.16,
                      panX: 0.0,
                      panY: 0.0,
                      panDeltaX: 0.06,
                      panDeltaY: 0.0,
                      rotation: 0.0,
                      handheld: 0.25,
                      speed: 1.0,
                      seamlessLoop: true,
                    };
                    return {
                      ...p,
                      camera: { ...base, enabled: !base.enabled },
                    };
                  });
                }}
                title="Toggle Cinema Camera Motion (pan, zoom, roll, handheld drift)"
              >
                CAM
              </button>
              <button
                className={`rk-chip-btn ${config.preAdjust.invert ? "is-on" : ""}`}
                onClick={(e) => {
                  e.stopPropagation();
                  onChangeConfig((p) => ({
                    ...p,
                    preAdjust: { ...p.preAdjust, invert: !p.preAdjust.invert },
                  }));
                }}
                title="Invert luminance"
              >
                INV
              </button>
              <button
                className="rk-icon-btn"
                onClick={(e) => {
                  e.stopPropagation();
                  onResetPreAdjust();
                }}
                title="Reset Pre-Tone"
              >
                <RotateCcw size={11} />
              </button>
            </div>
          </div>

          <div className="rk-mod-body rk-tone-grid">
            <RotaryKnob
              label="BRIGHT"
              value={config.preAdjust.brightness}
              min={-1}
              max={1}
              step={0.02}
              defaultValue={0}
              size={42}
              display={`${config.preAdjust.brightness >= 0 ? "+" : ""}${config.preAdjust.brightness.toFixed(2)}`}
              onChange={(brightness) =>
                onChangeConfig((p) => ({
                  ...p,
                  preAdjust: { ...p.preAdjust, brightness },
                }))
              }
            />
            <RotaryKnob
              label="CONTR"
              value={config.preAdjust.contrast}
              min={-1}
              max={1}
              step={0.02}
              defaultValue={0}
              size={42}
              display={`${config.preAdjust.contrast >= 0 ? "+" : ""}${config.preAdjust.contrast.toFixed(2)}`}
              onChange={(contrast) =>
                onChangeConfig((p) => ({
                  ...p,
                  preAdjust: { ...p.preAdjust, contrast },
                }))
              }
            />
            <RotaryKnob
              label="GAMMA"
              value={config.preAdjust.gamma}
              min={0.2}
              max={3}
              step={0.02}
              defaultValue={1}
              size={42}
              display={config.preAdjust.gamma.toFixed(2)}
              onChange={(gamma) =>
                onChangeConfig((p) => ({
                  ...p,
                  preAdjust: { ...p.preAdjust, gamma },
                }))
              }
            />
            <RotaryKnob
              label="SAT"
              value={config.preAdjust.saturation}
              min={-1}
              max={1}
              step={0.02}
              defaultValue={0}
              size={42}
              display={`${config.preAdjust.saturation >= 0 ? "+" : ""}${config.preAdjust.saturation.toFixed(2)}`}
              onChange={(saturation) =>
                onChangeConfig((p) => ({
                  ...p,
                  preAdjust: { ...p.preAdjust, saturation },
                }))
              }
            />
          </div>
        </div>

        {/* ═══ MODULE 02: ENGINE (DITHER / ASCII / SHAPE SHIFTER) ═══ */}
        <div
          ref={(el) => {
            modRefs.current["engine"] = el;
          }}
          className={`rk-mod rk-mod-engine is-acid-top ${
            activeModule === "engine" ? "is-focused" : ""
          }`}
          onClick={() => onFocusModule("engine")}
        >
          <div className="rk-mod-hdr rk-mod-hdr-engine">
            <span className="rk-mod-title">
              <span className="rk-num">02</span>
              {config.mode === "direct"
                ? "DIRECT ENGINE"
                : config.mode === "analog_synth"
                ? "ANALOG SYNTH"
                : config.mode === "cmyk_press"
                ? "CMYK PRESS"
                : config.mode === "mosaic"
                ? "MOSAIC ENGINE"
                : config.mode === "dither"
                ? "DITHER ENGINE"
                : config.mode === "ascii"
                ? "ASCII ENGINE"
                : config.mode === "risograph"
                ? "RISOGRAPH PRESS"
                : config.mode === "plotter"
                ? "PEN PLOTTER"
                : "SHAPE SHIFTER"}
            </span>
            <div className="rk-mode-mini is-wrap">
              {(
                [
                  { id: "direct", label: "DIR", title: "Direct 24-bit continuous passthrough (60-120 FPS)" },
                  { id: "dither", label: "DIT", title: "67-algorithm Dither Engine" },
                  { id: "analog_synth", label: "SYN", title: "Analog Video Synth (Rutt-Etra / Paik-Abe / Vidicon / Osc)" },
                  { id: "cmyk_press", label: "CMYK", title: "Offset CMYK Rosette & Copperplate Engraving Press" },
                  { id: "mosaic", label: "MOS", title: "Geometric Mosaic (Voronoi / Delaunay / Stained Glass / Iso 3D)" },
                  { id: "ascii", label: "ASC", title: "ASCII Character Engine" },
                  { id: "shape_shifter", label: "SHP", title: "Shape Shifter Raster" },
                  { id: "risograph", label: "RISO", title: "Risograph Spot-Ink Press" },
                  { id: "plotter", label: "PLOT", title: "AxiDraw Pen Plotter Engine" },
                ] as { id: RenderMode; label: string; title: string }[]
              ).map((m) => (
                <button
                  key={m.id}
                  title={m.title}
                  className={`rk-chip-btn ${config.mode === m.id ? "is-on" : ""}`}
                  onClick={(e) => {
                    e.stopPropagation();
                    onChangeConfig((p) => ({ ...p, mode: m.id }));
                  }}
                >
                  {m.label}
                </button>
              ))}
              {onAddEngineLayer && (
                <button
                  type="button"
                  title="Stack & mix another Engine Track on top (with Blend Mode, Mask & keyframeable Mix)"
                  className="rk-chip-btn is-acid-dashed"
                  onClick={(e) => {
                    e.stopPropagation();
                    const nextEng: RenderMode =
                      config.mode === "analog_synth"
                        ? "plotter"
                        : config.mode === "dither"
                        ? "analog_synth"
                        : "dither";
                    onAddEngineLayer(nextEng);
                  }}
                >
                  +MIX
                </button>
              )}
            </div>
          </div>

          {config.mode === "direct" && (() => {
            const d = { ...DEFAULT_DIRECT_CFG, ...(config.direct ?? {}) };
            const setDirect = (patch: Partial<DirectConfig>) =>
              onChangeConfig((p) => ({
                ...p,
                direct: { ...DEFAULT_DIRECT_CFG, ...(p.direct ?? {}), ...patch },
              }));
            return (
              <div className="rk-mod-body">
                <div className="rk-note-box" style={{ margin: "0 0 6px" }}>
                  Continuous 24-bit passthrough — zero forced dithering. Unlocks full-color 60+ FPS Cinema Lab, Analog Synth &amp; Surface Shaders.
                </div>
                <div className="rk-knob-row">
                  <RotaryKnob
                    label="EXPOS"
                    value={d.exposure}
                    min={-1.5}
                    max={1.5}
                    step={0.05}
                    defaultValue={0}
                    size={44}
                    display={`${d.exposure >= 0 ? "+" : ""}${d.exposure.toFixed(2)}`}
                    onChange={(exposure) => setDirect({ exposure })}
                  />
                  <RotaryKnob
                    label="SAT"
                    value={d.saturation}
                    min={0}
                    max={2}
                    step={0.02}
                    defaultValue={1}
                    size={44}
                    display={`${Math.round(d.saturation * 100)}%`}
                    onChange={(saturation) => setDirect({ saturation })}
                  />
                  <RotaryKnob
                    label="WARM"
                    value={d.warmth}
                    min={-1}
                    max={1}
                    step={0.02}
                    defaultValue={0}
                    size={44}
                    display={`${d.warmth >= 0 ? "+" : ""}${Math.round(d.warmth * 100)}`}
                    onChange={(warmth) => setDirect({ warmth })}
                  />
                  <RotaryKnob
                    label="GRADE"
                    value={d.paletteGrade}
                    min={0}
                    max={1}
                    step={0.02}
                    defaultValue={0}
                    size={44}
                    display={`${Math.round(d.paletteGrade * 100)}%`}
                    onChange={(paletteGrade) => setDirect({ paletteGrade })}
                  />
                </div>
                <div className="rk-seg-row" style={{ marginTop: 6 }}>
                  <button
                    className={`rk-seg-btn ${d.preserveLuma ? "is-acid" : ""}`}
                    onClick={() => setDirect({ preserveLuma: !d.preserveLuma })}
                    title="Preserve original micro-contrast when applying smooth Palette Bank color grade"
                  >
                    {d.preserveLuma ? "KEEP LUMA: ON" : "KEEP LUMA: OFF"}
                  </button>
                </div>
              </div>
            );
          })()}

          {config.mode === "analog_synth" && (() => {
            const s = { ...DEFAULT_ANALOG_SYNTH_CFG, ...(config.analogSynth ?? {}) };
            const setSynth = (patch: Partial<AnalogSynthConfig>) =>
              onChangeConfig((p) => ({
                ...p,
                analogSynth: { ...DEFAULT_ANALOG_SYNTH_CFG, ...(p.analogSynth ?? {}), ...patch },
              }));
            const modes: { id: AnalogSynthMode; label: string }[] = [
              { id: "rutt_etra", label: "RUTT-ETRA" },
              { id: "paik_abe", label: "PAIK/ABE" },
              { id: "studio_chain", label: "STUDIO" },
              { id: "oscillator", label: "OSC WAVE" },
            ];
            const colorModes: { id: ScanColorMode; label: string }[] = [
              { id: "phosphor_cyan", label: "CYAN" },
              { id: "source", label: "SRC" },
              { id: "palette_ramp", label: "PAL" },
            ];
            return (
              <div className="rk-mod-body">
                <div className="rk-seg-row">
                  {modes.map((m) => (
                    <button
                      key={m.id}
                      className={`rk-seg-btn ${s.mode === m.id ? "is-acid" : ""}`}
                      onClick={() => setSynth({ mode: m.id })}
                    >
                      {m.label}
                    </button>
                  ))}
                </div>
                {(s.mode === "rutt_etra" || s.mode === "oscillator") && (
                  <>
                    <div className="rk-seg-row is-wrap" style={{ marginTop: 4 }}>
                      <button
                        className={`rk-seg-btn ${s.scanAxis === "horizontal" ? "is-acid" : ""}`}
                        onClick={() => setSynth({ scanAxis: "horizontal" })}
                      >
                        H-SCAN
                      </button>
                      <button
                        className={`rk-seg-btn ${s.scanAxis === "vertical" ? "is-acid" : ""}`}
                        onClick={() => setSynth({ scanAxis: "vertical" })}
                      >
                        V-SCAN
                      </button>
                      {colorModes.map((cm) => (
                        <button
                          key={cm.id}
                          className={`rk-seg-btn ${s.colorMode === cm.id ? "is-coral" : ""}`}
                          onClick={() => setSynth({ colorMode: cm.id })}
                        >
                          {cm.label}
                        </button>
                      ))}
                    </div>
                    <div className="rk-knob-row">
                      <RotaryKnob label="LINES" value={s.scanLines} min={24} max={240} step={4} defaultValue={104} size={42} display={`${Math.round(s.scanLines)}`} onChange={(scanLines) => setSynth({ scanLines: Math.round(scanLines) })} />
                      <RotaryKnob label="ELEV" value={s.elevation} min={0} max={2} step={0.05} defaultValue={0.9} size={42} display={`${s.elevation.toFixed(2)}`} onChange={(elevation) => setSynth({ elevation })} />
                      <RotaryKnob label="YAW" value={s.tiltX} min={-45} max={45} step={1} defaultValue={-10} size={42} display={`${Math.round(s.tiltX)}°`} onChange={(tiltX) => setSynth({ tiltX })} />
                      <RotaryKnob label="PITCH" value={s.tiltY} min={-45} max={45} step={1} defaultValue={16} size={42} display={`${Math.round(s.tiltY)}°`} onChange={(tiltY) => setSynth({ tiltY })} />
                      <RotaryKnob label="GLOW" value={s.beamGlow} min={0} max={2} step={0.05} defaultValue={1.05} size={42} display={`${Math.round(s.beamGlow * 100)}%`} onChange={(beamGlow) => setSynth({ beamGlow })} />
                    </div>
                  </>
                )}
                {(s.mode === "paik_abe" || s.mode === "studio_chain") && (
                  <div className="rk-knob-row" style={{ marginTop: 4 }}>
                    <RotaryKnob label="DRIVE" value={s.tubeDrive} min={0.2} max={3} step={0.05} defaultValue={1.45} size={42} display={`${s.tubeDrive.toFixed(2)}`} onChange={(tubeDrive) => setSynth({ tubeDrive })} />
                    <RotaryKnob label="COLOUR" value={s.colourizer} min={0} max={1} step={0.02} defaultValue={0.78} size={42} display={`${Math.round(s.colourizer * 100)}%`} onChange={(colourizer) => setSynth({ colourizer })} />
                    <RotaryKnob label="EDGE" value={s.delayOutline} min={0} max={1} step={0.02} defaultValue={0.48} size={42} display={`${Math.round(s.delayOutline * 100)}%`} onChange={(delayOutline) => setSynth({ delayOutline })} />
                    <RotaryKnob label="LINES" value={s.scanLines} min={80} max={360} step={10} defaultValue={110} size={42} display={`${Math.round(s.scanLines)}`} onChange={(scanLines) => setSynth({ scanLines: Math.round(scanLines) })} />
                  </div>
                )}
                <div className="rk-knob-row" style={{ marginTop: 2 }}>
                  <RotaryKnob label="OSC" value={s.oscMix} min={0} max={1} step={0.02} defaultValue={0.35} size={40} display={`${Math.round(s.oscMix * 100)}%`} onChange={(oscMix) => setSynth({ oscMix })} />
                  <RotaryKnob label="FREQ" value={s.oscFreq} min={1} max={24} step={0.5} defaultValue={6} size={40} display={`${s.oscFreq.toFixed(1)}`} onChange={(oscFreq) => setSynth({ oscFreq })} />
                  <button
                    className={`rk-seg-btn ${s.syncPalette ? "is-acid" : ""}`}
                    style={{ alignSelf: "center", height: 24 }}
                    onClick={() => setSynth({ syncPalette: !s.syncPalette })}
                  >
                    {s.syncPalette ? "PAL SYNC: ON" : "PAL SYNC: OFF"}
                  </button>
                </div>
              </div>
            );
          })()}

          {config.mode === "cmyk_press" && (() => {
            const c = { ...DEFAULT_CMYK_PRESS_CFG, ...(config.cmykPress ?? {}) };
            const setCmyk = (patch: Partial<CmykPressConfig>) =>
              onChangeConfig((p) => ({
                ...p,
                cmykPress: { ...DEFAULT_CMYK_PRESS_CFG, ...(p.cmykPress ?? {}), ...patch },
              }));
            const screens: { id: CmykScreenMode; label: string }[] = [
              { id: "rosette", label: "ROSETTE" },
              { id: "stochastic", label: "STOCH" },
              { id: "engraving", label: "ENGRAVE" },
              { id: "cross_engrave", label: "CROSS" },
            ];
            const stocks: { id: RisoPaperStock; label: string }[] = [
              { id: "warm_cream", label: "CREAM" },
              { id: "pure_white", label: "WHITE" },
              { id: "newsprint", label: "NEWS" },
              { id: "kraft", label: "KRAFT" },
              { id: "obsidian", label: "OBSID" },
            ];
            return (
              <div className="rk-mod-body">
                <div className="rk-seg-row">
                  {screens.map((sc) => (
                    <button
                      key={sc.id}
                      className={`rk-seg-btn ${c.screen === sc.id ? "is-acid" : ""}`}
                      onClick={() => setCmyk({ screen: sc.id })}
                    >
                      {sc.label}
                    </button>
                  ))}
                </div>
                <div className="rk-seg-row is-wrap" style={{ marginTop: 4 }}>
                  {stocks.map((st) => (
                    <button
                      key={st.id}
                      className={`rk-seg-btn ${c.paperStock === st.id ? "is-coral" : ""}`}
                      onClick={() => setCmyk({ paperStock: st.id })}
                    >
                      {st.label}
                    </button>
                  ))}
                  <button
                    className={`rk-seg-btn ${c.syncPalette ? "is-acid" : ""}`}
                    onClick={() => setCmyk({ syncPalette: !c.syncPalette })}
                    title="Use Module 03 Palette Bank inks instead of standard process CMYK"
                  >
                    {c.syncPalette ? "PAL INKS" : "CMYK"}
                  </button>
                </div>
                <div className="rk-knob-row">
                  <RotaryKnob label="LPI" value={c.lpi} min={16} max={140} step={2} defaultValue={52} size={42} display={`${Math.round(c.lpi)}`} onChange={(lpi) => setCmyk({ lpi })} />
                  <RotaryKnob label="GAIN" value={c.dotGain} min={0} max={1} step={0.02} defaultValue={0.28} size={42} display={`${Math.round(c.dotGain * 100)}%`} onChange={(dotGain) => setCmyk({ dotGain })} />
                  <RotaryKnob label="MISREG" value={c.misregistration} min={0} max={10} step={0.2} defaultValue={1.4} size={42} display={`${c.misregistration.toFixed(1)}px`} onChange={(misregistration) => setCmyk({ misregistration })} />
                  <RotaryKnob label="KEY K" value={c.keyBlack} min={0} max={1} step={0.02} defaultValue={0.75} size={42} display={`${Math.round(c.keyBlack * 100)}%`} onChange={(keyBlack) => setCmyk({ keyBlack })} />
                  <RotaryKnob label="GRAIN" value={c.paperGrain} min={0} max={1} step={0.02} defaultValue={0.28} size={42} display={`${Math.round(c.paperGrain * 100)}%`} onChange={(paperGrain) => setCmyk({ paperGrain })} />
                  <RotaryKnob label="ANGLE" value={c.angleOffset} min={-45} max={45} step={1} defaultValue={0} size={42} display={`${Math.round(c.angleOffset)}°`} onChange={(angleOffset) => setCmyk({ angleOffset })} />
                </div>
              </div>
            );
          })()}

          {config.mode === "mosaic" && (() => {
            const m = { ...DEFAULT_MOSAIC_CFG, ...(config.mosaic ?? {}) };
            const setMosaic = (patch: Partial<MosaicConfig>) =>
              onChangeConfig((p) => ({
                ...p,
                mosaic: { ...DEFAULT_MOSAIC_CFG, ...(p.mosaic ?? {}), ...patch },
              }));
            const styles: { id: MosaicStyle; label: string }[] = [
              { id: "voronoi", label: "VORONOI" },
              { id: "delaunay", label: "DELAUNAY" },
              { id: "stained_glass", label: "STAINED" },
              { id: "isometric", label: "ISO 3D" },
            ];
            return (
              <div className="rk-mod-body">
                <div className="rk-seg-row is-wrap">
                  {styles.map((st) => (
                    <button
                      key={st.id}
                      className={`rk-seg-btn ${m.style === st.id ? "is-acid" : ""}`}
                      onClick={() => setMosaic({ style: st.id })}
                    >
                      {st.label}
                    </button>
                  ))}
                  <button
                    className={`rk-seg-btn ${m.syncPalette ? "is-coral" : ""}`}
                    onClick={() => setMosaic({ syncPalette: !m.syncPalette })}
                    title="Quantize tile colors to active Palette Bank"
                  >
                    {m.syncPalette ? "PAL" : "RGB"}
                  </button>
                </div>
                <div className="rk-knob-row">
                  <RotaryKnob label="CELL" value={m.cellSize} min={8} max={96} step={2} defaultValue={28} size={42} display={`${Math.round(m.cellSize)}px`} onChange={(cellSize) => setMosaic({ cellSize })} />
                  <RotaryKnob label="JITTER" value={m.jitter} min={0} max={1} step={0.02} defaultValue={0.72} size={42} display={`${Math.round(m.jitter * 100)}%`} onChange={(jitter) => setMosaic({ jitter })} />
                  <RotaryKnob label="EDGES" value={m.edgeAdapt} min={0} max={1} step={0.02} defaultValue={0.55} size={42} display={`${Math.round(m.edgeAdapt * 100)}%`} onChange={(edgeAdapt) => setMosaic({ edgeAdapt })} />
                  <RotaryKnob label="GROUT" value={m.groutWidth} min={0} max={6} step={0.2} defaultValue={1.6} size={42} display={`${m.groutWidth.toFixed(1)}px`} onChange={(groutWidth) => setMosaic({ groutWidth })} />
                  <RotaryKnob label="BEVEL" value={m.bevel} min={0} max={1} step={0.02} defaultValue={0.38} size={42} display={`${Math.round(m.bevel * 100)}%`} onChange={(bevel) => setMosaic({ bevel })} />
                  <RotaryKnob label="SEED" value={m.seed} min={1} max={999} step={1} defaultValue={42} size={42} display={`${Math.round(m.seed)}`} onChange={(seed) => setMosaic({ seed: Math.round(seed) })} />
                </div>
              </div>
            );
          })()}

          {config.mode === "dither" && (
            <div className="rk-mod-body">
              <div className="rk-pop-anchor" data-rk-popover="algo">
                <button
                  className="rk-select-btn"
                  aria-expanded={openPopover === "algo"}
                  aria-haspopup="listbox"
                  onClick={(e) => {
                    e.stopPropagation();
                    setOpenPopover((v) => (v === "algo" ? null : "algo"));
                  }}
                >
                  <span className="rk-select-text">
                    {activeAlgo
                      ? `${activeAlgo.category.replace("_", " ").toUpperCase()} · ${activeAlgo.name.toUpperCase()}`
                      : config.algorithm.id}
                  </span>
                  <ChevronUp size={12} className="acid-text" />
                </button>

                {openPopover === "algo" && (
                  <div className="rk-up-popover rk-algo-popover">
                    <div className="rk-pop-hdr">
                      <input
                        className="rk-pop-search"
                        type="text"
                        placeholder={`Search ${algorithms.length} algorithms…`}
                        value={algoQuery}
                        autoFocus
                        onChange={(e) => setAlgoQuery(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.key === "Enter" && !isImeComposing(e) && filteredAlgos.length > 0) {
                            e.preventDefault();
                            onChangeConfig((p) => ({
                              ...p,
                              algorithm: { ...p.algorithm, id: filteredAlgos[0].id },
                            }));
                            setOpenPopover(null);
                          }
                        }}
                      />
                      <div className="rk-cat-bar">
                        {CATEGORIES.map((c) => (
                          <button
                            key={c.id}
                            className={`rk-chip-btn ${
                              !algoQuery && algoCat === c.id ? "is-on" : ""
                            }`}
                            onClick={() => {
                              setAlgoQuery("");
                              setAlgoCat(c.id);
                            }}
                          >
                            {c.label}
                          </button>
                        ))}
                      </div>
                    </div>
                    <div className="rk-pop-grid">
                      {filteredAlgos.length === 0 ? (
                        <div className="rk-pop-empty">
                          <span>No algorithms match &ldquo;{algoQuery.trim()}&rdquo;.</span>
                          <button
                            type="button"
                            className="rk-chip-btn"
                            onClick={() => setAlgoQuery("")}
                          >
                            CLEAR
                          </button>
                        </div>
                      ) : (
                        filteredAlgos.map((a) => (
                          <button
                            key={a.id}
                            className={`rk-pop-option ${
                              a.id === config.algorithm.id ? "is-selected" : ""
                            }`}
                            onClick={() => {
                              onChangeConfig((p) => ({
                                ...p,
                                algorithm: { ...p.algorithm, id: a.id },
                              }));
                              setOpenPopover(null);
                            }}
                            title={a.description}
                          >
                            {a.name}
                          </button>
                        ))
                      )}
                    </div>
                  </div>
                )}
              </div>

              <div className="rk-knob-row">
                <RotaryKnob
                  label="SCALE"
                  value={config.algorithm.scale}
                  min={1}
                  max={24}
                  step={1}
                  defaultValue={1}
                  size={48}
                  display={`${config.algorithm.scale}×`}
                  onChange={(scale) =>
                    onChangeConfig((p) => ({
                      ...p,
                      algorithm: { ...p.algorithm, scale: Math.round(scale) },
                    }))
                  }
                />
                <RotaryKnob
                  label="THRESH"
                  value={config.algorithm.threshold}
                  min={-0.5}
                  max={0.5}
                  step={0.01}
                  defaultValue={0}
                  size={48}
                  display={config.algorithm.threshold.toFixed(2)}
                  onChange={(threshold) =>
                    onChangeConfig((p) => ({
                      ...p,
                      algorithm: { ...p.algorithm, threshold },
                    }))
                  }
                />
                {activeAlgo?.category === "error_diffusion" ? (
                  <RotaryKnob
                    label="DIFFUSE"
                    value={config.algorithm.diffusionStrength}
                    min={0.1}
                    max={2}
                    step={0.05}
                    defaultValue={1}
                    size={48}
                    display={`${Math.round(config.algorithm.diffusionStrength * 100)}%`}
                    onChange={(diffusionStrength) =>
                      onChangeConfig((p) => ({
                        ...p,
                        algorithm: { ...p.algorithm, diffusionStrength },
                      }))
                    }
                  />
                ) : activeAlgo?.category === "glitch" ? (
                  <>
                    <RotaryKnob
                      label="GLITCH"
                      value={config.algorithm.glitchAmount}
                      min={0}
                      max={1}
                      step={0.02}
                      defaultValue={0.5}
                      size={48}
                      display={`${Math.round(config.algorithm.glitchAmount * 100)}%`}
                      onChange={(glitchAmount) =>
                        onChangeConfig((p) => ({
                          ...p,
                          algorithm: { ...p.algorithm, glitchAmount },
                        }))
                      }
                    />
                    <RotaryKnob
                      label="FREQ"
                      value={config.algorithm.glitchFrequency}
                      min={0.5}
                      max={8}
                      step={0.1}
                      defaultValue={2}
                      size={48}
                      display={config.algorithm.glitchFrequency.toFixed(1)}
                      onChange={(glitchFrequency) =>
                        onChangeConfig((p) => ({
                          ...p,
                          algorithm: { ...p.algorithm, glitchFrequency },
                        }))
                      }
                    />
                  </>
                ) : activeAlgo?.supportsCellSize ? (
                  <>
                    <RotaryKnob
                      label="CELL"
                      value={config.algorithm.cellSize}
                      min={1}
                      max={28}
                      step={0.5}
                      defaultValue={8}
                      size={48}
                      display={`${config.algorithm.cellSize.toFixed(1)}`}
                      onChange={(cellSize) =>
                        onChangeConfig((p) => ({
                          ...p,
                          algorithm: { ...p.algorithm, cellSize },
                        }))
                      }
                    />
                    {activeAlgo.supportsAngle && (
                      <RotaryKnob
                        label="ANGLE"
                        value={config.algorithm.angle}
                        min={0}
                        max={180}
                        step={1}
                        defaultValue={45}
                        size={48}
                        display={`${Math.round(config.algorithm.angle)}°`}
                        onChange={(angle) =>
                          onChangeConfig((p) => ({
                            ...p,
                            algorithm: { ...p.algorithm, angle },
                          }))
                        }
                      />
                    )}
                  </>
                ) : (
                  <RotaryKnob
                    label="SPREAD"
                    value={config.algorithm.patternSpread}
                    min={0.1}
                    max={1.5}
                    step={0.05}
                    defaultValue={0.85}
                    size={48}
                    display={`${Math.round(config.algorithm.patternSpread * 100)}%`}
                    onChange={(patternSpread) =>
                      onChangeConfig((p) => ({
                        ...p,
                        algorithm: { ...p.algorithm, patternSpread },
                      }))
                    }
                  />
                )}
              </div>

              <div className="rk-seg-row">
                <button
                  className={`rk-seg-btn ${config.algorithm.serpentine ? "is-acid" : ""}`}
                  onClick={() =>
                    onChangeConfig((p) => ({
                      ...p,
                      algorithm: {
                        ...p.algorithm,
                        serpentine: !p.algorithm.serpentine,
                      },
                    }))
                  }
                >
                  SERP {config.algorithm.serpentine ? "ON" : "OFF"}
                </button>
                <button className="rk-seg-btn" onClick={onRandomizeAlgorithm}>
                  <Dices size={10} /> RAND
                </button>
                <button className="rk-seg-btn" onClick={onShuffleSliders}>
                  <Shuffle size={10} /> SHUFFLE
                </button>
              </div>
            </div>
          )}

          {config.mode === "ascii" && (
            <div className="rk-mod-body">
              <div className="rk-pop-anchor" data-rk-popover="ascii">
                <button
                  className="rk-select-btn"
                  aria-expanded={openPopover === "ascii"}
                  aria-haspopup="listbox"
                  onClick={(e) => {
                    e.stopPropagation();
                    setOpenPopover((v) => (v === "ascii" ? null : "ascii"));
                  }}
                >
                  <span className="rk-select-text">
                    {activeCharset?.name.toUpperCase() ?? config.ascii.charsetId}
                  </span>
                  <ChevronUp size={12} className="acid-text" />
                </button>

                {openPopover === "ascii" && (
                  <div className="rk-up-popover rk-algo-popover">
                    <div className="rk-pop-hdr">
                      <input
                        className="rk-pop-search"
                        type="text"
                        placeholder={`Search ${asciiCharsets.length} ASCII charsets…`}
                        value={asciiQuery}
                        autoFocus
                        onChange={(e) => setAsciiQuery(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.key === "Enter" && !isImeComposing(e) && filteredCharsets.length > 0) {
                            e.preventDefault();
                            onChangeConfig((p) => ({
                              ...p,
                              ascii: { ...p.ascii, charsetId: filteredCharsets[0].id },
                            }));
                            setOpenPopover(null);
                          }
                        }}
                      />
                    </div>
                    <div className="rk-pop-grid">
                      {filteredCharsets.length === 0 ? (
                        <div className="rk-pop-empty">
                          <span>No charsets match &ldquo;{asciiQuery.trim()}&rdquo;.</span>
                          <button
                            type="button"
                            className="rk-chip-btn"
                            onClick={() => setAsciiQuery("")}
                          >
                            CLEAR
                          </button>
                        </div>
                      ) : (
                        filteredCharsets.map((cs) => (
                          <button
                            key={cs.id}
                            className={`rk-pop-option ${
                              cs.id === config.ascii.charsetId ? "is-selected" : ""
                            }`}
                            onClick={() => {
                              onChangeConfig((p) => ({
                                ...p,
                                ascii: { ...p.ascii, charsetId: cs.id },
                              }));
                              setOpenPopover(null);
                            }}
                          >
                            {cs.name}
                          </button>
                        ))
                      )}
                    </div>
                  </div>
                )}
              </div>

              <div className="rk-knob-row">
                <RotaryKnob
                  label="CELL"
                  value={config.ascii.cellSize}
                  min={4}
                  max={32}
                  step={1}
                  defaultValue={8}
                  size={48}
                  display={`${config.ascii.cellSize}px`}
                  onChange={(cellSize) =>
                    onChangeConfig((p) => ({
                      ...p,
                      ascii: { ...p.ascii, cellSize: Math.round(cellSize) },
                    }))
                  }
                />
                <RotaryKnob
                  label="DEPTH"
                  value={config.ascii.depth}
                  min={2}
                  max={32}
                  step={1}
                  defaultValue={10}
                  size={48}
                  display={`${config.ascii.depth}`}
                  onChange={(depth) =>
                    onChangeConfig((p) => ({
                      ...p,
                      ascii: { ...p.ascii, depth: Math.round(depth) },
                    }))
                  }
                />
                <RotaryKnob
                  label="OFFSET"
                  value={config.ascii.charOffset}
                  min={-1}
                  max={1}
                  step={0.02}
                  defaultValue={0}
                  size={48}
                  display={config.ascii.charOffset.toFixed(2)}
                  onChange={(charOffset) =>
                    onChangeConfig((p) => ({
                      ...p,
                      ascii: { ...p.ascii, charOffset },
                    }))
                  }
                />
              </div>

              <div className="rk-seg-row">
                <button
                  className={`rk-seg-btn ${config.ascii.neoGlow.enabled ? "is-acid" : ""}`}
                  onClick={() =>
                    onChangeConfig((p) => ({
                      ...p,
                      ascii: {
                        ...p.ascii,
                        neoGlow: {
                          ...p.ascii.neoGlow,
                          enabled: !p.ascii.neoGlow.enabled,
                        },
                      },
                    }))
                  }
                >
                  NEO GLOW {config.ascii.neoGlow.enabled ? "ON" : "OFF"}
                </button>
                <button className="rk-seg-btn" onClick={onExportAsciiTxt}>
                  <FileText size={10} /> .TXT
                </button>
              </div>
            </div>
          )}

          {config.mode === "shape_shifter" && (
            <div className="rk-mod-body">
              <div className="rk-seg-pair">
                <div className="rk-seg-row">
                  {(
                    [
                      { id: "grid", label: "GRID" },
                      { id: "hex", label: "HEX" },
                      { id: "jittered", label: "JIT" },
                      { id: "wave", label: "WAVE" },
                    ] as { id: ShapeDistribution; label: string }[]
                  ).map((d) => (
                    <button
                      key={d.id}
                      className={`rk-seg-btn ${
                        config.shapeShifter.distribution === d.id ? "is-acid" : ""
                      }`}
                      onClick={() =>
                        onChangeConfig((p) => ({
                          ...p,
                          shapeShifter: { ...p.shapeShifter, distribution: d.id },
                        }))
                      }
                    >
                      {d.label}
                    </button>
                  ))}
                </div>
                <span className="rk-seg-sep" />
                <div className="rk-seg-row">
                  {(
                    [
                      { id: "twist", label: "TWIST" },
                      { id: "radial", label: "RAD" },
                      { id: "polar", label: "POLAR" },
                      { id: "perlin_flow", label: "FLOW" },
                    ] as { id: ShapeDistribution; label: string }[]
                  ).map((d) => (
                    <button
                      key={d.id}
                      className={`rk-seg-btn ${
                        config.shapeShifter.distribution === d.id ? "is-acid" : ""
                      }`}
                      onClick={() =>
                        onChangeConfig((p) => ({
                          ...p,
                          shapeShifter: { ...p.shapeShifter, distribution: d.id },
                        }))
                      }
                    >
                      {d.label}
                    </button>
                  ))}
                </div>
              </div>

              <div className="rk-knob-row">
                <RotaryKnob
                  label="CELL"
                  value={config.shapeShifter.cellSize}
                  min={4}
                  max={40}
                  step={1}
                  defaultValue={12}
                  size={44}
                  display={`${config.shapeShifter.cellSize}px`}
                  onChange={(cellSize) =>
                    onChangeConfig((p) => ({
                      ...p,
                      shapeShifter: {
                        ...p.shapeShifter,
                        cellSize: Math.round(cellSize),
                      },
                    }))
                  }
                />
                <RotaryKnob
                  label="WARP"
                  value={config.shapeShifter.warpAmount ?? 0.35}
                  min={0}
                  max={1}
                  step={0.02}
                  defaultValue={0.35}
                  size={44}
                  display={`${Math.round((config.shapeShifter.warpAmount ?? 0.35) * 100)}%`}
                  onChange={(warpAmount) =>
                    onChangeConfig((p) => ({
                      ...p,
                      shapeShifter: { ...p.shapeShifter, warpAmount },
                    }))
                  }
                />
                <RotaryKnob
                  label="FREQ"
                  value={config.shapeShifter.warpFrequency ?? 2.0}
                  min={0.2}
                  max={8}
                  step={0.1}
                  defaultValue={2}
                  size={44}
                  display={(config.shapeShifter.warpFrequency ?? 2.0).toFixed(1)}
                  onChange={(warpFrequency) =>
                    onChangeConfig((p) => ({
                      ...p,
                      shapeShifter: { ...p.shapeShifter, warpFrequency },
                    }))
                  }
                />
                <RotaryKnob
                  label="JITTER"
                  value={config.shapeShifter.jitter}
                  min={0}
                  max={1}
                  step={0.02}
                  defaultValue={0.35}
                  size={44}
                  display={`${Math.round(config.shapeShifter.jitter * 100)}%`}
                  onChange={(jitter) =>
                    onChangeConfig((p) => ({
                      ...p,
                      shapeShifter: { ...p.shapeShifter, jitter },
                    }))
                  }
                />
              </div>

              <div className="rk-seg-pair">
                <div className="rk-seg-row">
                  <button
                    className={`rk-seg-btn ${config.shapeShifter.lumaScale ? "is-acid" : ""}`}
                    title="Scale each shape continuously by luminance (Vectoraster halftone)"
                    onClick={() =>
                      onChangeConfig((p) => ({
                        ...p,
                        shapeShifter: {
                          ...p.shapeShifter,
                          lumaScale: !p.shapeShifter.lumaScale,
                        },
                      }))
                    }
                  >
                    LUMA SZ {config.shapeShifter.lumaScale ? "ON" : "OFF"}
                  </button>
                  <button
                    className={`rk-seg-btn ${config.shapeShifter.edgeRotate ? "is-acid" : ""}`}
                    title="Rotate shapes along local Sobel contour tangents"
                    onClick={() =>
                      onChangeConfig((p) => ({
                        ...p,
                        shapeShifter: {
                          ...p.shapeShifter,
                          edgeRotate: !p.shapeShifter.edgeRotate,
                        },
                      }))
                    }
                  >
                    EDGE ROT {config.shapeShifter.edgeRotate ? "ON" : "OFF"}
                  </button>
                </div>

                <span className="rk-seg-sep" />

                <div className="rk-pop-anchor" data-rk-popover="shapes">
                  <div className="rk-seg-row">
                    <button
                      className={`rk-seg-btn ${openPopover === "shapes" ? "is-acid" : ""}`}
                      aria-expanded={openPopover === "shapes"}
                      onClick={(e) => {
                        e.stopPropagation();
                        setOpenPopover((v) => (v === "shapes" ? null : "shapes"));
                      }}
                    >
                      <Sliders size={10} /> BANDS ({config.shapeShifter.bands.length})
                    </button>
                    <button className="rk-seg-btn" onClick={onImportCustomShape}>
                      <Upload size={10} /> MASK
                    </button>
                  </div>

                  {openPopover === "shapes" && (
                    <div className="rk-up-popover rk-bands-popover">
                      <div className="pb-pop-title">LUMINANCE SHAPE BANDS</div>
                      {config.shapeShifter.bands.map((band, bi) => (
                        <div key={band.id} className="rk-band-row">
                          <span className="rk-band-idx">B{bi + 1}</span>
                          <select
                            className="rk-mini-sel"
                            value={band.shape}
                            onChange={(e) =>
                              onChangeConfig((p) => ({
                                ...p,
                                shapeShifter: {
                                  ...p.shapeShifter,
                                  bands: p.shapeShifter.bands.map((b) =>
                                    b.id === band.id
                                      ? { ...b, shape: e.target.value as BuiltinShape }
                                      : b
                                  ),
                                },
                              }))
                            }
                          >
                            {BUILTIN_SHAPES.map((s) => (
                              <option key={s} value={s}>
                                {s}
                              </option>
                            ))}
                          </select>
                          <input
                            type="range"
                            min={0.15}
                            max={1.2}
                            step={0.05}
                            value={band.size}
                            onChange={(e) =>
                              onChangeConfig((p) => ({
                                ...p,
                                shapeShifter: {
                                  ...p.shapeShifter,
                                  bands: p.shapeShifter.bands.map((b) =>
                                    b.id === band.id
                                      ? { ...b, size: parseFloat(e.target.value) }
                                      : b
                                  ),
                                },
                              }))
                            }
                          />
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              </div>
            </div>
          )}

          {config.mode === "risograph" && (
            <div className="rk-mod-body">
              <div className="rk-seg-pair">
                <div className="rk-seg-row">
                  {RISO_SEPS.map((sep) => (
                    <button
                      key={sep.id}
                      className={`rk-seg-btn ${config.riso.separation === sep.id ? "is-acid" : ""}`}
                      onClick={() =>
                        onChangeConfig((p) => ({
                          ...p,
                          riso: { ...p.riso, separation: sep.id },
                        }))
                      }
                      title={`Separation: ${sep.label}`}
                    >
                      {sep.label}
                    </button>
                  ))}
                </div>
                <span className="rk-seg-sep" />
                <div className="rk-seg-row">
                  {RISO_STOCKS.map((st) => (
                    <button
                      key={st.id}
                      className={`rk-seg-btn ${config.riso.paperStock === st.id ? "is-acid" : ""}`}
                      onClick={() =>
                        onChangeConfig((p) => ({
                          ...p,
                          riso: { ...p.riso, paperStock: st.id },
                        }))
                      }
                      title={`Paper Stock: ${st.label}`}
                    >
                      {st.label}
                    </button>
                  ))}
                </div>
              </div>

              <div className="rk-knob-row">
                <RotaryKnob
                  label="CELL"
                  value={config.riso.cellSize}
                  min={2}
                  max={18}
                  step={0.5}
                  defaultValue={5}
                  size={44}
                  display={`${config.riso.cellSize.toFixed(1)}`}
                  onChange={(cellSize) =>
                    onChangeConfig((p) => ({
                      ...p,
                      riso: { ...p.riso, cellSize },
                    }))
                  }
                />
                <RotaryKnob
                  label="OVRPRNT"
                  value={config.riso.overprint}
                  min={0}
                  max={1}
                  step={0.02}
                  defaultValue={0.88}
                  size={44}
                  display={`${Math.round(config.riso.overprint * 100)}%`}
                  onChange={(overprint) =>
                    onChangeConfig((p) => ({
                      ...p,
                      riso: { ...p.riso, overprint },
                    }))
                  }
                />
                <RotaryKnob
                  label="GRAIN"
                  value={config.riso.paperGrain}
                  min={0}
                  max={1}
                  step={0.02}
                  defaultValue={0.35}
                  size={44}
                  display={`${Math.round(config.riso.paperGrain * 100)}%`}
                  onChange={(paperGrain) =>
                    onChangeConfig((p) => ({
                      ...p,
                      riso: { ...p.riso, paperGrain },
                    }))
                  }
                />
                <RotaryKnob
                  label="DRIFT"
                  value={config.riso.misregDrift ?? 0}
                  min={0}
                  max={10}
                  step={0.5}
                  defaultValue={0}
                  size={44}
                  display={`${(config.riso.misregDrift ?? 0).toFixed(1)}px`}
                  onChange={(misregDrift) =>
                    onChangeConfig((p) => ({
                      ...p,
                      riso: { ...p.riso, misregDrift },
                    }))
                  }
                />
              </div>

              <div className="rk-seg-pair">
                <div className="rk-seg-row">
                  {[1, 2, 3].map((step) => (
                    <button
                      key={step}
                      className={`rk-seg-btn ${
                        (config.riso.stepFrames ?? 2) === step ? "is-acid" : ""
                      }`}
                      onClick={() =>
                        onChangeConfig((p) => ({
                          ...p,
                          riso: { ...p.riso, stepFrames: step },
                        }))
                      }
                    >
                      {step === 1 ? "SMOOTH" : step === 2 ? "ON 2s" : "ON 3s"}
                    </button>
                  ))}
                </div>

                <span className="rk-seg-sep" />

                <div className="rk-seg-row">
                  {(
                    [
                      { id: "classic", label: "CLASSIC" },
                      { id: "cellulose", label: "PULP" },
                    ] as { id: RisoPaperTexture; label: string }[]
                  ).map((pt) => (
                    <button
                      key={pt.id}
                      className={`rk-seg-btn ${
                        (config.riso.paperTexture ?? "classic") === pt.id ? "is-acid" : ""
                      }`}
                      title={
                        pt.id === "cellulose"
                          ? "3-sheet matted cellulose fibers with raised-fiber ink breakthrough"
                          : "Classic Chromoth paper grain"
                      }
                      onClick={() =>
                        onChangeConfig((p) => ({
                          ...p,
                          riso: { ...p.riso, paperTexture: pt.id },
                        }))
                      }
                    >
                      {pt.label}
                    </button>
                  ))}
                </div>

                <span className="rk-seg-sep" />

                <div className="rk-seg-row">
                  <button
                    className={`rk-seg-btn ${risoSynced ? "is-acid" : ""}`}
                    title={
                      risoSynced
                        ? "Riso drums live-synced to Palette Bank (click to unlink for custom spot inks)"
                        : "Link Riso drum colors to active Palette Bank"
                    }
                    onClick={toggleRisoPaletteSync}
                  >
                    {risoSynced ? <Link2 size={10} /> : <Unlink size={10} />} PAL
                  </button>
                  <div className="rk-pop-anchor" data-rk-popover="riso" style={{ display: "inline-flex" }}>
                    <button
                      data-rk-popover-trigger="riso"
                      className={`rk-seg-btn ${openPopover === "riso" ? "is-acid" : ""}`}
                      aria-expanded={openPopover === "riso"}
                      aria-haspopup="dialog"
                      onClick={(e) => {
                        e.stopPropagation();
                        setOpenPopover((v) => (v === "riso" ? null : "riso"));
                      }}
                    >
                      <span className="rk-drum-dots" aria-hidden="true">
                        {resolvedRisoDrums
                          .filter((d) => d.enabled)
                          .slice(0, 4)
                          .map((d) => (
                            <span
                              key={d.id}
                              className="rk-drum-dot"
                              style={{ background: rgbToHex(d.color) }}
                            />
                          ))}
                      </span>
                      DRUMS ({resolvedRisoDrums.filter((d) => d.enabled).length}/
                      {config.riso.drums.length})
                    </button>

                {openPopover === "riso" && (
                  <div className="rk-up-popover rk-riso-popover">
                    <div className="pb-pop-title" style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 6 }}>
                      <span>SPOT-INK DRUMS (1–4)</span>
                      <div style={{ display: "flex", alignItems: "center", gap: 4 }}>
                        {hasPinnedRisoSlots && (
                          <button
                            className="rk-chip-btn"
                            title="Reset all drums to automatic palette spread"
                            onClick={() =>
                              onChangeConfig((p) => ({
                                ...p,
                                riso: {
                                  ...p.riso,
                                  drums: p.riso.drums.map((d) => ({
                                    ...d,
                                    paletteSlot: null,
                                  })),
                                },
                              }))
                            }
                          >
                            AUTO
                          </button>
                        )}
                        <button
                          className={`rk-chip-btn ${risoSynced ? "is-on" : ""}`}
                          title={
                            risoSynced
                              ? "Drums pull colors live from Palette Bank — click any palette swatch below to assign it, or unlink for custom spot inks"
                              : "Sync drum inks live from the active Palette Bank"
                          }
                          onClick={toggleRisoPaletteSync}
                        >
                          {risoSynced ? "PAL SYNC ON" : "SYNC PALETTE"}
                        </button>
                        {config.riso.drums.length < 4 && (
                          <button
                            className="rk-chip-btn is-on"
                            onClick={() => {
                              const nextInk =
                                risoInks[config.riso.drums.length % Math.max(1, risoInks.length)] ?? {
                                  id: "black",
                                  name: "Black",
                                  color: [24, 24, 28] as [number, number, number],
                                };
                              onChangeConfig((p) => ({
                                ...p,
                                riso: {
                                  ...p.riso,
                                  drums: [
                                    ...p.riso.drums,
                                    {
                                      id: `drum_${Date.now().toString(36)}`,
                                      inkId: nextInk.id,
                                      name: nextInk.name,
                                      color: nextInk.color,
                                      enabled: true,
                                      density: 1.0,
                                      angle: (p.riso.drums.length * 30 + 15) % 180,
                                      offsetX: 0,
                                      offsetY: 0,
                                      screen: "stochastic_grain",
                                    },
                                  ],
                                },
                              }));
                            }}
                          >
                            + DRUM
                          </button>
                        )}
                      </div>
                    </div>

                    {resolvedRisoDrums.map((drum, di) => {
                      const rawDrum = config.riso.drums[di];
                      const rawEnabled = rawDrum?.enabled ?? drum.enabled;
                      const autoMuted = risoSynced && rawEnabled && !drum.enabled;
                      const activeSlot = drum.inkId.startsWith("palette_slot_")
                        ? parseInt(drum.inkId.slice("palette_slot_".length), 10)
                        : -1;
                      const isPinned =
                        risoSynced &&
                        typeof rawDrum?.paletteSlot === "number" &&
                        rawDrum.paletteSlot >= 0 &&
                        rawDrum.paletteSlot < activePaletteRamp.length;
                      const knownInk =
                        drum.inkId === "custom" ||
                        (drum.inkId.startsWith("palette_slot_") &&
                          activeSlot >= 0 &&
                          activeSlot < activePaletteRamp.length) ||
                        risoInks.some((ink) => ink.id === drum.inkId);
                      const matchedPalette = palettes.find(
                        (p) => p.id === config.color.paletteId
                      );
                      const optgroupLabel = config.color.customColors
                        ? "Loaded Palette: Custom"
                        : matchedPalette
                        ? `Loaded Palette: ${matchedPalette.name}`
                        : "Loaded Palette: Fallback B/W";
                      return (
                      <div
                        key={drum.id}
                        className={`rk-drum-card ${drum.enabled ? "" : "is-disabled"}`}
                        title={
                          autoMuted
                            ? "Auto-muted while Palette Sync is on — click any swatch below to assign a palette color to this drum"
                            : undefined
                        }
                      >
                        <div className="rk-drum-top">
                          <button
                            className={`rk-chip-btn ${rawEnabled ? "is-on" : ""}`}
                            title={
                              autoMuted
                                ? "Drum is armed but auto-muted (not enough distinct contrasting inks). Click a swatch below to pin a color, or click D# to disarm."
                                : rawEnabled
                                ? "Disable drum"
                                : "Enable drum"
                            }
                            onClick={() =>
                              onChangeConfig((p) => ({
                                ...p,
                                riso: {
                                  ...p.riso,
                                  drums: p.riso.drums.map((d) =>
                                    d.id === drum.id ? { ...d, enabled: !d.enabled } : d
                                  ),
                                },
                              }))
                            }
                          >
                            D{di + 1}
                          </button>
                          {autoMuted && (
                            <span className="rk-drum-muted-tag" title="Auto-muted: palette has fewer contrasting inks than armed drums">
                              MUTED
                            </span>
                          )}

                          <input
                            type="color"
                            className="rk-color-well"
                            value={rgbToHex(drum.color)}
                            title={
                              risoSynced
                                ? "Pick a custom arbitrary color (unlinks Palette Sync); or click any loaded palette swatch below to stay synced"
                                : "Spot ink color"
                            }
                            onChange={(e) => {
                              const rgb = hexToRgb(e.target.value);
                              if (!rgb) return;
                              onChangeConfig((p) => {
                                const baseDrums = p.riso.syncPalette
                                  ? resolveDrumsFor(p)
                                  : p.riso.drums;
                                return {
                                  ...p,
                                  riso: {
                                    ...p.riso,
                                    syncPalette: false,
                                    drums: baseDrums.map((d, idx) =>
                                      d.id === drum.id
                                        ? {
                                            ...d,
                                            enabled: true,
                                            inkId: "custom",
                                            name: "Custom Ink",
                                            color: rgb,
                                            paletteSlot: null,
                                          }
                                        : {
                                            ...d,
                                            enabled: p.riso.drums[idx]?.enabled ?? d.enabled,
                                            inkId: d.inkId.startsWith("palette_")
                                              ? "custom"
                                              : d.inkId,
                                            paletteSlot: p.riso.drums[idx]?.paletteSlot ?? null,
                                          }
                                    ),
                                  },
                                };
                              });
                            }}
                          />

                          <select
                            className="rk-mini-sel"
                            value={drum.inkId}
                            onChange={(e) => {
                              const val = e.target.value;
                              if (val.startsWith("palette_slot_")) {
                                const idx = parseInt(val.slice("palette_slot_".length), 10);
                                if (!Number.isNaN(idx)) {
                                  assignDrumPaletteSlot(drum.id, idx);
                                }
                                return;
                              }
                              const spec = risoInks.find((i) => i.id === val);
                              if (!spec) return;
                              onChangeConfig((p) => {
                                const baseDrums = p.riso.syncPalette
                                  ? resolveDrumsFor(p)
                                  : p.riso.drums;
                                return {
                                  ...p,
                                  riso: {
                                    ...p.riso,
                                    syncPalette: false,
                                    drums: baseDrums.map((d, idx) =>
                                      d.id === drum.id
                                        ? {
                                            ...d,
                                            enabled: true,
                                            inkId: spec.id,
                                            name: spec.name,
                                            color: spec.color,
                                            paletteSlot: null,
                                          }
                                        : {
                                            ...d,
                                            enabled: p.riso.drums[idx]?.enabled ?? d.enabled,
                                            inkId: d.inkId.startsWith("palette_")
                                              ? "custom"
                                              : d.inkId,
                                            paletteSlot: p.riso.drums[idx]?.paletteSlot ?? null,
                                          }
                                    ),
                                  },
                                };
                              });
                            }}
                          >
                            {!knownInk && (
                              <option value={drum.inkId}>{drum.name || drum.inkId}</option>
                            )}
                            {activePaletteRamp.length > 0 && (
                              <optgroup label={optgroupLabel}>
                                {activePaletteRamp.map((rgb, si) => (
                                  <option key={`ps_${si}`} value={`palette_slot_${si}`}>
                                    Swatch {si + 1} ({rgbToHex(rgb).toUpperCase()})
                                  </option>
                                ))}
                              </optgroup>
                            )}
                            <optgroup label="Riso Spot Inks">
                              {risoInks.map((ink) => (
                                <option key={ink.id} value={ink.id}>
                                  {ink.name}
                                </option>
                              ))}
                              {drum.inkId === "custom" && (
                                <option value="custom">{drum.name || "Custom Ink"}</option>
                              )}
                            </optgroup>
                          </select>

                          <select
                            className="rk-mini-sel"
                            style={{ maxWidth: 74 }}
                            value={drum.screen}
                            onChange={(e) =>
                              onChangeConfig((p) => ({
                                ...p,
                                riso: {
                                  ...p.riso,
                                  drums: p.riso.drums.map((d) =>
                                    d.id === drum.id
                                      ? { ...d, screen: e.target.value as RisoScreenMode }
                                      : d
                                  ),
                                },
                              }))
                            }
                          >
                            <option value="stochastic_grain">Grain</option>
                            <option value="halftone_dot">Dots</option>
                            <option value="halftone_line">Lines</option>
                          </select>

                          {config.riso.drums.length > 1 && (
                            <button
                              className="rk-icon-btn"
                              title="Remove drum"
                              onClick={() =>
                                onChangeConfig((p) => ({
                                  ...p,
                                  riso: {
                                    ...p.riso,
                                    drums: p.riso.drums.filter((d) => d.id !== drum.id),
                                  },
                                }))
                              }
                            >
                              <X size={10} />
                            </button>
                          )}
                        </div>

                        {activePaletteRamp.length > 0 && (
                          <div className="rk-drum-pal-strip">
                            {activePaletteRamp.map((rgb, si) => {
                              const selected = risoSynced
                                ? drum.enabled && activeSlot === si
                                : drum.color[0] === rgb[0] &&
                                  drum.color[1] === rgb[1] &&
                                  drum.color[2] === rgb[2];
                              return (
                                <button
                                  key={si}
                                  type="button"
                                  aria-label={`Assign Swatch ${si + 1} (${rgbToHex(rgb).toUpperCase()}) to Drum ${di + 1}${selected && isPinned ? " (pinned)" : ""}`}
                                  aria-pressed={selected}
                                  className={`rk-drum-swatch ${selected ? "is-selected" : ""} ${
                                    selected && isPinned ? "is-pinned" : ""
                                  }`}
                                  style={{ background: rgbToHex(rgb) }}
                                  title={`Swatch #${si + 1} (${rgbToHex(rgb).toUpperCase()})${
                                    selected && isPinned ? " · PINNED" : ""
                                  } — click to assign to D${di + 1}`}
                                  onClick={() => assignDrumPaletteSlot(drum.id, si)}
                                />
                              );
                            })}
                          </div>
                        )}

                        <div className="rk-drum-sliders">
                          <label>
                            <span>DEN {Math.round(drum.density * 100)}%</span>
                            <input
                              type="range"
                              min={0.1}
                              max={1.5}
                              step={0.05}
                              value={drum.density}
                              onChange={(e) => {
                                const density = parseFloat(e.target.value);
                                onChangeConfig((p) => ({
                                  ...p,
                                  riso: {
                                    ...p.riso,
                                    drums: p.riso.drums.map((d) =>
                                      d.id === drum.id ? { ...d, density } : d
                                    ),
                                  },
                                }));
                              }}
                            />
                          </label>
                          <label>
                            <span>ANG {Math.round(drum.angle)}°</span>
                            <input
                              type="range"
                              min={0}
                              max={180}
                              step={5}
                              value={drum.angle}
                              onChange={(e) => {
                                const angle = parseFloat(e.target.value);
                                onChangeConfig((p) => ({
                                  ...p,
                                  riso: {
                                    ...p.riso,
                                    drums: p.riso.drums.map((d) =>
                                      d.id === drum.id ? { ...d, angle } : d
                                    ),
                                  },
                                }));
                              }}
                            />
                          </label>
                          <label>
                            <span>X {drum.offsetX >= 0 ? "+" : ""}{drum.offsetX.toFixed(1)}</span>
                            <input
                              type="range"
                              min={-16}
                              max={16}
                              step={0.5}
                              value={drum.offsetX}
                              onChange={(e) => {
                                const offsetX = parseFloat(e.target.value);
                                onChangeConfig((p) => ({
                                  ...p,
                                  riso: {
                                    ...p.riso,
                                    drums: p.riso.drums.map((d) =>
                                      d.id === drum.id ? { ...d, offsetX } : d
                                    ),
                                  },
                                }));
                              }}
                            />
                          </label>
                          <label>
                            <span>Y {drum.offsetY >= 0 ? "+" : ""}{drum.offsetY.toFixed(1)}</span>
                            <input
                              type="range"
                              min={-16}
                              max={16}
                              step={0.5}
                              value={drum.offsetY}
                              onChange={(e) => {
                                const offsetY = parseFloat(e.target.value);
                                onChangeConfig((p) => ({
                                  ...p,
                                  riso: {
                                    ...p.riso,
                                    drums: p.riso.drums.map((d) =>
                                      d.id === drum.id ? { ...d, offsetY } : d
                                    ),
                                  },
                                }));
                              }}
                            />
                          </label>
                        </div>
                      </div>
                      );
                    })}
                  </div>
                )}
                  </div>
                  <button
                    className="rk-seg-btn"
                    title="Randomize subtle physical drum misregistration"
                    onClick={() =>
                      onChangeConfig((p) => ({
                        ...p,
                        riso: {
                          ...p.riso,
                          drums: p.riso.drums.map((d) => ({
                            ...d,
                            offsetX: Math.round((Math.random() * 8 - 4) * 2) / 2,
                            offsetY: Math.round((Math.random() * 8 - 4) * 2) / 2,
                          })),
                        },
                      }))
                    }
                  >
                    <Dices size={10} /> MISREG
                  </button>
                </div>
              </div>
            </div>
          )}

          {config.mode === "plotter" && config.plotter && (
            <div className="rk-mod-body">
              <div className="rk-seg-row">
                {(
                  [
                    { id: "line_raster", label: "LINES" },
                    { id: "flow_field", label: "FLOW" },
                    { id: "voronoi_stipple", label: "STIPPLE" },
                    { id: "squiggle_spiral", label: "SPIRAL" },
                    { id: "scan_lines", label: "SCAN" },
                  ] as { id: PlotterAlgorithm; label: string }[]
                ).map((alg) => (
                  <button
                    key={alg.id}
                    className={`rk-seg-btn ${
                      config.plotter.algorithm === alg.id ? "is-acid" : ""
                    }`}
                    onClick={() =>
                      onChangeConfig((p) => ({
                        ...p,
                        plotter: { ...p.plotter, algorithm: alg.id },
                      }))
                    }
                  >
                    {alg.label}
                  </button>
                ))}
              </div>

              <div className="rk-knob-row rk-plotter-knobs">
                <RotaryKnob
                  label="SPACE"
                  value={config.plotter.spacing}
                  min={3}
                  max={28}
                  step={0.5}
                  defaultValue={7}
                  size={44}
                  display={`${config.plotter.spacing.toFixed(1)}px`}
                  onChange={(spacing) =>
                    onChangeConfig((p) => ({
                      ...p,
                      plotter: { ...p.plotter, spacing },
                    }))
                  }
                />
                <RotaryKnob
                  label="MIN W"
                  value={config.plotter.minStroke}
                  min={0.2}
                  max={4}
                  step={0.1}
                  defaultValue={0.6}
                  size={44}
                  display={`${config.plotter.minStroke.toFixed(1)}`}
                  onChange={(minStroke) =>
                    onChangeConfig((p) => ({
                      ...p,
                      plotter: { ...p.plotter, minStroke },
                    }))
                  }
                />
                <RotaryKnob
                  label="MAX W"
                  value={config.plotter.maxStroke}
                  min={0.5}
                  max={10}
                  step={0.2}
                  defaultValue={3.4}
                  size={44}
                  display={`${config.plotter.maxStroke.toFixed(1)}`}
                  onChange={(maxStroke) =>
                    onChangeConfig((p) => ({
                      ...p,
                      plotter: { ...p.plotter, maxStroke },
                    }))
                  }
                />
                <RotaryKnob
                  label="CURVE"
                  value={config.plotter.curvature}
                  min={0}
                  max={1}
                  step={0.02}
                  defaultValue={0.45}
                  size={44}
                  display={`${Math.round(config.plotter.curvature * 100)}%`}
                  onChange={(curvature) =>
                    onChangeConfig((p) => ({
                      ...p,
                      plotter: { ...p.plotter, curvature },
                    }))
                  }
                />
                <RotaryKnob
                  label="ANGLE"
                  value={config.plotter.angle}
                  min={0}
                  max={180}
                  step={1}
                  defaultValue={0}
                  size={44}
                  display={`${Math.round(config.plotter.angle)}°`}
                  onChange={(angle) =>
                    onChangeConfig((p) => ({
                      ...p,
                      plotter: { ...p.plotter, angle },
                    }))
                  }
                />
                <RotaryKnob
                  label="ITER"
                  value={config.plotter.iterations}
                  min={1}
                  max={12}
                  step={1}
                  defaultValue={4}
                  size={44}
                  display={`${Math.round(config.plotter.iterations)}`}
                  onChange={(iterations) =>
                    onChangeConfig((p) => ({
                      ...p,
                      plotter: { ...p.plotter, iterations: Math.round(iterations) },
                    }))
                  }
                />
                <RotaryKnob
                  label="CUTOFF"
                  value={config.plotter.threshold}
                  min={0}
                  max={0.85}
                  step={0.02}
                  defaultValue={0.08}
                  size={44}
                  display={`${Math.round(config.plotter.threshold * 100)}%`}
                  onChange={(threshold) =>
                    onChangeConfig((p) => ({
                      ...p,
                      plotter: { ...p.plotter, threshold },
                    }))
                  }
                />
                <RotaryKnob
                  accent="coral"
                  label="DRAW"
                  value={config.plotter.drawProgress}
                  min={0}
                  max={1}
                  step={0.02}
                  defaultValue={1}
                  size={44}
                  display={`${Math.round(config.plotter.drawProgress * 100)}%`}
                  onChange={(drawProgress) =>
                    onChangeConfig((p) => ({
                      ...p,
                      plotter: { ...p.plotter, drawProgress },
                    }))
                  }
                />
              </div>

              <div className="rk-seg-pair">
                <div className="rk-seg-row">
                  <button
                    className={`rk-seg-btn ${config.plotter.invertTone ? "is-acid" : ""}`}
                    title="Invert tone: trace bright highlights on dark paper instead of dark shadows on light paper"
                    onClick={() =>
                      onChangeConfig((p) => {
                        const nextInvert = !p.plotter.invertTone;
                        return {
                          ...p,
                          plotter: {
                            ...p.plotter,
                            invertTone: nextInvert,
                            inkPaletteSlot: null,
                            bgColor: p.plotter.paletteBg
                              ? p.plotter.bgColor
                              : nextInvert
                              ? [0, 0, 0]
                              : [246, 242, 232],
                            inkColor: nextInvert ? [242, 206, 120] : [22, 22, 26],
                          },
                        };
                      })
                    }
                  >
                    {config.plotter.invertTone ? "LIGHT ON DARK" : "DARK ON PAPER"}
                  </button>
                  <button
                    className={`rk-seg-btn ${config.plotter.useSourceColor ? "is-acid" : ""}`}
                    title={
                      plotterSynced
                        ? "Toggle multi-pen Palette Bank colors vs single pen from Palette Bank"
                        : "Sample raw source RGB per stroke vs single manual pen ink"
                    }
                    onClick={() =>
                      onChangeConfig((p) => ({
                        ...p,
                        plotter: {
                          ...p.plotter,
                          useSourceColor: !p.plotter.useSourceColor,
                        },
                      }))
                    }
                  >
                    {config.plotter.useSourceColor
                      ? plotterSynced
                        ? "PAL PENS"
                        : "SRC COLOR"
                      : "MONO PEN"}
                  </button>
                </div>

                <span className="rk-seg-sep" />

                <div className="rk-seg-row">
                  {!config.plotter.useSourceColor && (
                    <label
                      className="rk-inline-color"
                      title={
                        plotterSynced
                          ? "Pick a custom hex ink (unlinks Palette Sync); or click a palette swatch below to stay synced"
                          : "Manual pen ink color"
                      }
                    >
                      <span>INK</span>
                      <input
                        type="color"
                        className="rk-color-well"
                        value={rgbToHex(resolvedPlotter.monoInk)}
                        onChange={(e) => {
                          const rgb = hexToRgb(e.target.value);
                          if (rgb) {
                            onChangeConfig((p) => ({
                              ...p,
                              plotter: {
                                ...p.plotter,
                                syncPalette: false,
                                paletteBg: false,
                                inkPaletteSlot: null,
                                inkColor: rgb,
                                bgColor: resolvedPlotter.bgColor,
                              },
                            }));
                          }
                        }}
                      />
                    </label>
                  )}
                  <button
                    className={`rk-seg-btn ${
                      plotterSynced && config.plotter.paletteBg ? "is-acid" : ""
                    }`}
                    title="Drive paper background live from the active Palette Bank's dark/light extreme"
                    onClick={() =>
                      onChangeConfig((p) => ({
                        ...p,
                        plotter: {
                          ...p.plotter,
                          syncPalette: true,
                          paletteBg: true,
                        },
                      }))
                    }
                  >
                    PAL
                  </button>
                  <button
                    className={`rk-seg-btn ${
                      !(plotterSynced && config.plotter.paletteBg) &&
                      config.plotter.bgColor &&
                      config.plotter.bgColor[0] === 0 &&
                      config.plotter.bgColor[1] === 0 &&
                      config.plotter.bgColor[2] === 0
                        ? "is-acid"
                        : ""
                    }`}
                    onClick={() =>
                      onChangeConfig((p) => ({
                        ...p,
                        plotter: { ...p.plotter, paletteBg: false, bgColor: [0, 0, 0] },
                      }))
                    }
                  >
                    BLACK
                  </button>
                  <button
                    className={`rk-seg-btn ${
                      !(plotterSynced && config.plotter.paletteBg) &&
                      config.plotter.bgColor &&
                      config.plotter.bgColor[0] > 200
                        ? "is-acid"
                        : ""
                    }`}
                    onClick={() =>
                      onChangeConfig((p) => ({
                        ...p,
                        plotter: { ...p.plotter, paletteBg: false, bgColor: [246, 242, 232] },
                      }))
                    }
                  >
                    CREAM
                  </button>
                  <button
                    className={`rk-seg-btn ${
                      !(plotterSynced && config.plotter.paletteBg) && !config.plotter.bgColor
                        ? "is-acid"
                        : ""
                    }`}
                    onClick={() =>
                      onChangeConfig((p) => ({
                        ...p,
                        plotter: { ...p.plotter, paletteBg: false, bgColor: null },
                      }))
                    }
                  >
                    CLEAR
                  </button>
                </div>
              </div>

              {plotterSynced && !config.plotter.useSourceColor && activePaletteRamp.length > 0 && (
                <div className="rk-seg-row" style={{ gap: 4, alignItems: "center", flexWrap: "wrap" }}>
                  <button
                    className={`rk-chip-btn ${
                      config.plotter.inkPaletteSlot == null ? "is-on" : ""
                    }`}
                    title="Auto-select highest-contrast pen ink from the active Palette Bank"
                    onClick={() =>
                      onChangeConfig((p) => ({
                        ...p,
                        plotter: { ...p.plotter, inkPaletteSlot: null },
                      }))
                    }
                  >
                    AUTO
                  </button>
                  {activePaletteRamp.slice(0, 12).map((rgb, si) => {
                    const isPinned = config.plotter.inkPaletteSlot === si;
                    return (
                      <button
                        key={`plot_sw_${si}`}
                        type="button"
                        className={`rk-drum-dot ${isPinned ? "is-selected" : ""}`}
                        style={{
                          width: 14,
                          height: 14,
                          background: rgbToHex(rgb),
                          border: isPinned
                            ? "2px solid var(--acid)"
                            : "1px solid rgba(255,255,255,0.22)",
                          cursor: "pointer",
                          padding: 0,
                        }}
                        title={`Pin Palette Swatch ${si + 1} (${rgbToHex(rgb).toUpperCase()}) as mono pen`}
                        onClick={() =>
                          onChangeConfig((p) => ({
                            ...p,
                            plotter: {
                              ...p.plotter,
                              syncPalette: true,
                              inkPaletteSlot: si,
                            },
                          }))
                        }
                      />
                    );
                  })}
                </div>
              )}
            </div>
          )}
        </div>

        {/* ═══ MODULE 03: PALETTE BANK ═══ */}
        <div
          ref={(el) => {
            modRefs.current["palette"] = el;
          }}
          className={`rk-mod rk-mod-palette ${
            activeModule === "palette" ? "is-focused" : ""
          }`}
          onClick={() => onFocusModule("palette")}
        >
          <div className="rk-mod-hdr">
            <span className="rk-mod-title">
              <span className="rk-num">03</span>PALETTE BANK
            </span>
            <div style={{ display: "flex", alignItems: "center", gap: 5 }}>
              {config.mode === "risograph" && (
                <button
                  className={`rk-chip-btn ${risoSynced ? "is-on" : ""}`}
                  onClick={(e) => {
                    e.stopPropagation();
                    toggleRisoPaletteSync();
                  }}
                  title={
                    risoSynced
                      ? "Palette Bank is live-driving Risograph drum inks (click to unlink)"
                      : "Click to link Palette Bank colors to Risograph drums"
                  }
                >
                  {risoSynced ? "→ RISO" : "RISO OFF"}
                </button>
              )}
              {config.mode === "plotter" && (
                <button
                  className={`rk-chip-btn ${plotterSynced ? "is-on" : ""}`}
                  onClick={(e) => {
                    e.stopPropagation();
                    togglePlotterPaletteSync();
                  }}
                  title={
                    plotterSynced
                      ? "Palette Bank is live-driving Plotter pen colors (click to unlink for manual ink/source color)"
                      : "Click to link Palette Bank colors to Plotter pens"
                  }
                >
                  {plotterSynced ? "→ PLOT" : "PLOT OFF"}
                </button>
              )}
              <span className="rk-mod-meta">{config.color.depth}C</span>
            </div>
          </div>

          <div className="rk-mod-body">
            <div className="rk-pop-anchor" data-rk-popover="palette">
              <button
                className="rk-select-btn"
                aria-expanded={openPopover === "palette"}
                aria-haspopup="listbox"
                onClick={(e) => {
                  e.stopPropagation();
                  setOpenPopover((v) => (v === "palette" ? null : "palette"));
                }}
              >
                <span className="rk-select-text">
                  {(config.color.customColors
                    ? "CUSTOM EXTRACTED"
                    : activePalette?.name ?? config.color.paletteId
                  ).toUpperCase()}
                </span>
                <ChevronUp size={12} className="acid-text" />
              </button>

              {openPopover === "palette" && (
                <div className="rk-up-popover rk-pal-popover">
                  <div className="rk-pop-hdr">
                    <input
                      className="rk-pop-search"
                      type="text"
                      placeholder="Search palettes (incl. colors.toml / Base16)…"
                      value={palQuery}
                      autoFocus
                      onChange={(e) => setPalQuery(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter" && !isImeComposing(e) && filteredPalettes.length > 0) {
                          e.preventDefault();
                          const pal = filteredPalettes[0];
                          onChangeConfig((p) => ({
                            ...p,
                            color: {
                              ...p.color,
                              paletteId: pal.id,
                              customColors: null,
                              depth: Math.max(2, Math.min(32, pal.colors.length)),
                            },
                            riso: {
                              ...p.riso,
                              drums: p.riso.drums.map((d) => ({ ...d, paletteSlot: null })),
                            },
                            plotter: {
                              ...p.plotter,
                              inkPaletteSlot: null,
                            },
                          }));
                          setOpenPopover(null);
                        }
                      }}
                    />
                    <div className="rk-cat-bar">
                      <button
                        className={`rk-chip-btn ${palCat === "All" ? "is-on" : ""}`}
                        onClick={() => setPalCat("All")}
                      >
                        ALL
                      </button>
                      {paletteCategories.map((cat) => (
                        <button
                          key={cat}
                          className={`rk-chip-btn ${palCat === cat ? "is-on" : ""}`}
                          onClick={() => setPalCat(cat)}
                        >
                          {cat.slice(0, 8).toUpperCase()}
                        </button>
                      ))}
                    </div>
                  </div>
                  <div className="rk-pal-pop-list">
                    {filteredPalettes.length === 0 ? (
                      <div className="rk-pop-empty">
                        <span>
                          No palettes match{palQuery.trim() ? ` "${palQuery.trim()}"` : ""}
                          {palCat !== "All" ? ` in ${palCat}` : ""}.
                        </span>
                        {(palQuery.trim() || palCat !== "All") && (
                          <button
                            type="button"
                            className="rk-chip-btn"
                            onClick={() => {
                              setPalQuery("");
                              setPalCat("All");
                            }}
                          >
                            CLEAR
                          </button>
                        )}
                      </div>
                    ) : (
                      filteredPalettes.map((pal) => (
                        <button
                          key={pal.id}
                          className={`rk-pal-pop-item ${
                            pal.id === config.color.paletteId && !config.color.customColors
                              ? "is-selected"
                              : ""
                          }`}
                          onClick={() => {
                            onChangeConfig((p) => ({
                              ...p,
                              color: {
                                ...p.color,
                                paletteId: pal.id,
                                customColors: null,
                                depth: Math.max(2, Math.min(32, pal.colors.length)),
                              },
                              riso: {
                                ...p.riso,
                                drums: p.riso.drums.map((d) => ({ ...d, paletteSlot: null })),
                              },
                              plotter: {
                                ...p.plotter,
                                inkPaletteSlot: null,
                              },
                            }));
                            setOpenPopover(null);
                          }}
                        >
                          <span>{pal.name}</span>
                          <div className="rk-mini-swatches">
                            {pal.colors.slice(0, 8).map((rgb, i) => (
                              <span
                                key={i}
                                style={{ background: rgbToHex(rgb) }}
                              />
                            ))}
                          </div>
                        </button>
                      ))
                    )}
                  </div>
                </div>
              )}
            </div>

            <div className="rk-pal-mid">
              <div
                ref={swGridRef}
                className="rk-sw-grid"
                title="Scroll wheel over swatches to cycle palettes live"
              >
                {displayColors.slice(0, 8).map((rgb, i) => (
                  <div
                    key={i}
                    className="rk-sw-cell"
                    style={{ background: rgbToHex(rgb) }}
                  />
                ))}
              </div>
              <RotaryKnob
                label="DEPTH"
                value={config.color.depth}
                min={2}
                max={32}
                step={1}
                defaultValue={Math.max(2, displayColors.length)}
                size={40}
                display={`${config.color.depth}`}
                onChange={(depth) =>
                  onChangeConfig((p) => ({
                    ...p,
                    color: { ...p.color, depth: Math.round(depth) },
                  }))
                }
              />
            </div>

            <div className="rk-seg-row">
              {QUANTIZE_MODES.map((qm) => (
                <button
                  key={qm.id}
                  className={`rk-seg-btn ${config.color.mode === qm.id ? "is-acid" : ""}`}
                  onClick={() =>
                    onChangeConfig((p) => ({
                      ...p,
                      color: { ...p.color, mode: qm.id },
                    }))
                  }
                >
                  {qm.label}
                </button>
              ))}
              <button
                className={`rk-seg-btn ${config.color.reverseRamp ? "is-acid" : ""}`}
                onClick={() =>
                  onChangeConfig((p) => ({
                    ...p,
                    color: { ...p.color, reverseRamp: !p.color.reverseRamp },
                    riso: {
                      ...p.riso,
                      drums: p.riso.drums.map((d) => ({ ...d, paletteSlot: null })),
                    },
                    plotter: {
                      ...p.plotter,
                      inkPaletteSlot: null,
                    },
                  }))
                }
                title="Reverse luminance ramp"
              >
                REV
              </button>
            </div>

            <div className="rk-seg-row">
              <button
                className="rk-seg-btn"
                onClick={onImportPalette}
                title="Import Omarchy colors.toml, Base16, Base24, HEX, GPL, JSON, or ZIP"
              >
                TOML
              </button>
              <button
                className="rk-seg-btn"
                onClick={() => onOpenPaletteStudio("editor", activePalette)}
              >
                STUDIO
              </button>
              <button
                className="rk-seg-btn"
                onClick={() => onOpenPaletteStudio("extract")}
              >
                EXTRACT
              </button>
            </div>
          </div>
        </div>

        {/* ═══ MODULES 04+: DYNAMIC POST-FX & ENGINE TRACK STACK ═══ */}
        {config.effectStack.map((layer, idx) => {
          const isEngineLayer = layer.params.kind === "engine_layer";
          return (
          <div
            key={layer.id}
            ref={(el) => {
              modRefs.current[layer.id] = el;
            }}
            className={`rk-mod ${
              isEngineLayer
                ? `rk-mod-engine-layer ${activeModule === layer.id ? "is-focused-acid" : ""}`
                : `rk-mod-fx is-coral-top ${activeModule === layer.id ? "is-focused-coral" : ""}`
            } ${layer.enabled ? "" : "is-bypassed"}`}
            onClick={() => onFocusModule(layer.id)}
          >
            <div className="rk-mod-hdr">
              <span className="rk-mod-title">
                <button
                  className="rk-led-toggle"
                  onClick={(e) => {
                    e.stopPropagation();
                    updateFxLayer(layer.id, (l) => ({
                      ...l,
                      enabled: !l.enabled,
                    }));
                  }}
                  title={layer.enabled ? "Bypass layer" : "Enable layer"}
                >
                  <span
                    className={`rk-led ${
                      layer.enabled ? (isEngineLayer ? "is-acid" : "is-coral") : ""
                    }`}
                  />
                </button>
                <span className="rk-num">{String(idx + 4).padStart(2, "0")}</span>
                {layer.params.kind === "engine_layer"
                  ? engineLayerTitle(layer.params.engine)
                  : getFxTitle(layer.params.kind)}
              </span>

              <div className="rk-mod-tools">
                {getEffectLinerNote(layer.params.kind) && (
                  <button
                    type="button"
                    className={`rk-icon-btn ${openNotes[layer.id] ? "is-acid" : ""}`}
                    onClick={(e) => {
                      e.stopPropagation();
                      setOpenNotes((prev) => ({ ...prev, [layer.id]: !prev[layer.id] }));
                    }}
                    title="Toggle physical-craft liner notes"
                  >
                    <span className="rk-note-q">?</span>
                  </button>
                )}
                <button
                  className="rk-icon-btn"
                  disabled={idx === 0}
                  onClick={(e) => {
                    e.stopPropagation();
                    moveFxLayer(idx, -1);
                  }}
                  title="Move earlier in signal chain"
                >
                  <ArrowLeft size={10} />
                </button>
                <button
                  className="rk-icon-btn"
                  disabled={idx === config.effectStack.length - 1}
                  onClick={(e) => {
                    e.stopPropagation();
                    moveFxLayer(idx, 1);
                  }}
                  title="Move later in signal chain"
                >
                  <ArrowRight size={10} />
                </button>
                <button
                  className="rk-icon-btn"
                  onClick={(e) => {
                    e.stopPropagation();
                    removeFxLayer(layer.id);
                  }}
                  title="Remove FX module"
                >
                  <X size={11} />
                </button>
              </div>
            </div>

            {openNotes[layer.id] && getEffectLinerNote(layer.params.kind) && (
              <div
                className="rk-note-box"
                onClick={(e) => e.stopPropagation()}
              >
                {getEffectLinerNote(layer.params.kind)}
              </div>
            )}

            <div className="rk-fx-mix-bar" onClick={(e) => e.stopPropagation()}>
              <span className="rk-fx-mix-lbl">MIX</span>
              <input
                type="range"
                className={`rk-fx-mix-slider ${isEngineLayer ? "is-acid-slider" : ""}`}
                min={0}
                max={1}
                step={0.01}
                value={layer.mix ?? 1}
                onChange={(e) => {
                  const mix = parseFloat(e.target.value);
                  updateFxLayer(layer.id, (l) => ({ ...l, mix }));
                }}
                title="Universal Wet/Dry Mix for this FX layer (keyframeable on timeline)"
              />
              <span className="rk-fx-mix-val">
                {Math.round((layer.mix ?? 1) * 100)}%
              </span>
              <button
                type="button"
                className={`rk-fx-kf-btn ${
                  config.timeline.tracks.some(
                    (t) => t.param === "fx_mix" && t.targetFxId === layer.id
                  )
                    ? "is-on"
                    : ""
                }`}
                onClick={(e) => {
                  e.stopPropagation();
                  const mixVal = layer.mix ?? 1;
                  const maxF = Math.max(1, config.timeline.totalFrames - 1);
                  const kfFrame = Math.max(
                    0,
                    currentFrame >= 0 ? currentFrame : (getCurrentFrame?.() ?? 0)
                  );
                  onChangeConfig((prev) => {
                    const tracks = [...prev.timeline.tracks];
                    const existingIdx = tracks.findIndex(
                      (t) => t.param === "fx_mix" && t.targetFxId === layer.id
                    );
                    if (existingIdx >= 0) {
                      const filtered = tracks[existingIdx].keyframes.filter(
                        (k) => k.frame !== kfFrame
                      );
                      tracks[existingIdx] = {
                        ...tracks[existingIdx],
                        keyframes: [
                          ...filtered,
                          { frame: kfFrame, value: mixVal, easing: "ease_in_out" as const },
                        ].sort((a, b) => a.frame - b.frame),
                      };
                    } else {
                      const mid =
                        kfFrame > 2 && kfFrame < maxF - 2
                          ? kfFrame
                          : Math.round(maxF / 2);
                      tracks.push({
                        param: "fx_mix",
                        targetFxId: layer.id,
                        keyframes: [
                          { frame: 0, value: 0, easing: "ease_in_out" as const },
                          { frame: mid, value: Math.max(0.25, mixVal), easing: "ease_in_out" as const },
                          { frame: maxF, value: 0, easing: "ease_in_out" as const },
                        ],
                      });
                    }
                    return { ...prev, timeline: { ...prev.timeline, tracks } };
                  });
                  if (!showTimeline) onToggleTimeline();
                }}
                title="Keyframe this FX layer's Wet/Dry Mix on the timeline"
              >
                ◆
              </button>
            </div>

            <div className="rk-mod-body">
              <FxRackModuleBody
                params={layer.params}
                baseConfig={config}
                algorithms={algorithms}
                asciiCharsets={asciiCharsets}
                onChange={(nextParams) =>
                  updateFxLayer(layer.id, (l) => ({ ...l, params: nextParams }))
                }
                onLoadCubeLut={onLoadCubeLut}
                cvModels={cvModels}
                installingCvModel={installingCvModel}
                onInstallCvModel={onInstallCvModel}
              />
            </div>
          </div>
          );
        })}

        {/* ═══ OUTPUT COMPOSITOR & MASK MODULE ═══ */}
        <div
          ref={(el) => {
            modRefs.current["compositor"] = el;
          }}
          className={`rk-mod rk-mod-comp ${
            activeModule === "compositor" ? "is-focused" : ""
          }`}
          onClick={() => onFocusModule("compositor")}
        >
          <div className="rk-mod-hdr">
            <span className="rk-mod-title">
              <span
                className={`rk-led ${
                  config.compositor.blend !== "normal" ||
                  config.compositor.opacity < 0.99 ||
                  config.compositor.mask !== "none"
                    ? "is-acid"
                    : ""
                }`}
              />
              OUTPUT MIX
            </span>
            <div className="rk-mod-tools">
              {config.compositor.mask !== "none" && (
                <button
                  className={`rk-chip-btn ${config.compositor.invertMask ? "is-on" : ""}`}
                  onClick={(e) => {
                    e.stopPropagation();
                    onChangeConfig((p) => ({
                      ...p,
                      compositor: {
                        ...p.compositor,
                        invertMask: !p.compositor.invertMask,
                      },
                    }));
                  }}
                  title="Invert compositor mask"
                >
                  INV
                </button>
              )}
              <button
                className="rk-icon-btn"
                title="Reset Output Mix"
                onClick={(e) => {
                  e.stopPropagation();
                  onChangeConfig((p) => ({
                    ...p,
                    compositor: {
                      blend: "normal",
                      opacity: 1,
                      mask: "none",
                      maskThreshold: 0.45,
                      maskSoftness: 0.18,
                      invertMask: false,
                    },
                  }));
                }}
              >
                <RotateCcw size={11} />
              </button>
            </div>
          </div>

          <div className="rk-mod-body">
            <div className="rk-seg-row">
              {COMP_BLENDS.map((bm) => (
                <button
                  key={bm.id}
                  className={`rk-seg-btn ${config.compositor.blend === bm.id ? "is-acid" : ""}`}
                  onClick={() =>
                    onChangeConfig((p) => ({
                      ...p,
                      compositor: { ...p.compositor, blend: bm.id },
                    }))
                  }
                >
                  {bm.label}
                </button>
              ))}
            </div>

            <div className="rk-seg-row">
              {COMP_MASKS.map((mk) => (
                <button
                  key={mk.id}
                  className={`rk-seg-btn ${config.compositor.mask === mk.id ? "is-acid" : ""}`}
                  onClick={() =>
                    onChangeConfig((p) => ({
                      ...p,
                      compositor: { ...p.compositor, mask: mk.id },
                    }))
                  }
                >
                  {mk.label}
                </button>
              ))}
            </div>

            <div className="rk-knob-row">
              <RotaryKnob
                label="MIX"
                value={config.compositor.opacity}
                min={0}
                max={1}
                step={0.02}
                defaultValue={1}
                size={44}
                display={`${Math.round(config.compositor.opacity * 100)}%`}
                onChange={(opacity) =>
                  onChangeConfig((p) => ({
                    ...p,
                    compositor: { ...p.compositor, opacity },
                  }))
                }
              />
              {config.compositor.mask !== "none" && (
                <>
                  <RotaryKnob
                    label="THRESH"
                    value={config.compositor.maskThreshold}
                    min={0.05}
                    max={0.95}
                    step={0.02}
                    defaultValue={0.45}
                    size={44}
                    display={`${Math.round(config.compositor.maskThreshold * 100)}%`}
                    onChange={(maskThreshold) =>
                      onChangeConfig((p) => ({
                        ...p,
                        compositor: { ...p.compositor, maskThreshold },
                      }))
                    }
                  />
                  <RotaryKnob
                    label="SOFT"
                    value={config.compositor.maskSoftness}
                    min={0.02}
                    max={0.6}
                    step={0.02}
                    defaultValue={0.18}
                    size={44}
                    display={`${Math.round(config.compositor.maskSoftness * 100)}%`}
                    onChange={(maskSoftness) =>
                      onChangeConfig((p) => ({
                        ...p,
                        compositor: { ...p.compositor, maskSoftness },
                      }))
                    }
                  />
                </>
              )}
            </div>
          </div>
        </div>

        {/* ═══ TEMPORAL CLOCK & TRANSPORT MODULE ═══ */}
        <div
          ref={(el) => {
            modRefs.current["temporal"] = el;
          }}
          className={`rk-mod rk-mod-temporal ${
            activeModule === "temporal" ? "is-focused" : ""
          }`}
          onClick={() => onFocusModule("temporal")}
        >
          <div className="rk-mod-hdr">
            <span className="rk-mod-title">
              <button
                className="rk-led-toggle"
                onClick={(e) => {
                  e.stopPropagation();
                  onChangeConfig((p) => ({
                    ...p,
                    temporal: { ...p.temporal, enabled: !p.temporal.enabled },
                  }));
                }}
                title="Toggle Temporal Variation"
              >
                <span
                  className={`rk-led ${config.temporal.enabled ? "is-acid" : ""}`}
                />
              </button>
              TEMPORAL CLOCK
            </span>
            <span className="rk-mod-meta">
              {currentFrame < 0
                ? `LIVE/${config.timeline.totalFrames}`
                : `F${String(currentFrame + 1).padStart(2, "0")}/${config.timeline.totalFrames}`}
            </span>
          </div>

          <div className="rk-mod-body">
            <div className="rk-pop-anchor" data-rk-popover="temporal">
              <button
                className="rk-select-btn"
                aria-expanded={openPopover === "temporal"}
                aria-haspopup="listbox"
                onClick={(e) => {
                  e.stopPropagation();
                  setOpenPopover((v) => (v === "temporal" ? null : "temporal"));
                }}
              >
                <span className="rk-select-text">
                  {(
                    TEMPORAL_PATTERNS.find((tp) => tp.id === config.temporal.pattern)
                      ?.label ?? config.temporal.pattern
                  ).toUpperCase()}
                </span>
                <ChevronUp size={12} className="acid-text" />
              </button>

              {openPopover === "temporal" && (
                <div className="rk-up-popover rk-temporal-popover">
                  <div className="pb-pop-title">TEMPORAL VARIATION PATTERNS</div>
                  {TEMPORAL_PATTERNS.map((tp) => (
                    <button
                      key={tp.id}
                      className={`rk-pop-option ${
                        tp.id === config.temporal.pattern ? "is-selected" : ""
                      }`}
                      onClick={() => {
                        onChangeConfig((p) => ({
                          ...p,
                          temporal: {
                            ...p.temporal,
                            enabled: true,
                            pattern: tp.id,
                          },
                        }));
                        setOpenPopover(null);
                      }}
                    >
                      {tp.label}
                    </button>
                  ))}
                </div>
              )}
            </div>

            <div className="rk-knob-row">
              <RotaryKnob
                label="BOIL"
                value={config.temporal.amount}
                min={0}
                max={1}
                step={0.02}
                defaultValue={0.2}
                size={46}
                display={`${Math.round(config.temporal.amount * 100)}%`}
                onChange={(amount) =>
                  onChangeConfig((p) => ({
                    ...p,
                    temporal: { ...p.temporal, enabled: true, amount },
                  }))
                }
              />
              <RotaryKnob
                label="RATE"
                value={config.temporal.speed}
                min={0.1}
                max={4}
                step={0.1}
                defaultValue={1}
                size={46}
                display={`${config.temporal.speed.toFixed(1)}×`}
                onChange={(speed) =>
                  onChangeConfig((p) => ({
                    ...p,
                    temporal: { ...p.temporal, enabled: true, speed },
                  }))
                }
              />
            </div>

            <div className="rk-seg-row">
              <button
                className={`rk-seg-btn ${isPlaying ? "is-acid" : ""}`}
                onClick={onTogglePlay}
              >
                {isPlaying ? <Pause size={10} /> : <Play size={10} />}
                {isPlaying ? "PAUSE" : "PLAY"}
              </button>
              <button
                className={`rk-seg-btn ${showTimeline ? "is-acid" : ""}`}
                onClick={onToggleTimeline}
                title="Expand/collapse multi-track Keyframe Timeline (T)"
              >
                TRACKS {showTimeline ? <ChevronDown size={10} /> : <ChevronUp size={10} />}
              </button>
            </div>
          </div>
        </div>

        {/* ═══ + ADD FX MODULE SLOT ═══ */}
        <div className="rk-pop-anchor rk-add-anchor" data-rk-popover="add_fx">
          <button
            className="rk-add-slot"
            aria-expanded={openPopover === "add_fx"}
            aria-haspopup="menu"
            onClick={(e) => {
              e.stopPropagation();
              setOpenPopover((v) => (v === "add_fx" ? null : "add_fx"));
            }}
          >
            <span className="rk-add-circle">
              <Plus size={16} />
            </span>
            <span>ADD FX <br />MODULE</span>
          </button>

          {openPopover === "add_fx" && (
            <div className="rk-up-popover rk-addfx-popover" role="menu">
              <FxSearchMenu
                title="ADD POST-FX MODULE"
                onSelect={(kind, keepOpen) => {
                  onAddEffect(kind);
                  if (!keepOpen) setOpenPopover(null);
                }}
              />
            </div>
          )}
        </div>
      </div>
    </section>
  );
}

export const RackDock = memo(RackDockImpl, (prev, next) =>
  prev.layout === next.layout &&
  prev.algorithms === next.algorithms &&
  prev.asciiCharsets === next.asciiCharsets &&
  prev.risoInks === next.risoInks &&
  prev.palettes === next.palettes &&
  prev.config === next.config &&
  prev.activeModule === next.activeModule &&
  prev.focusSeq === next.focusSeq &&
  prev.currentFrame === next.currentFrame &&
  prev.isPlaying === next.isPlaying &&
  prev.showTimeline === next.showTimeline &&
  prev.cvModels === next.cvModels &&
  prev.installingCvModel === next.installingCvModel
);

function FxRackModuleBody({
  params,
  baseConfig,
  algorithms = [],
  asciiCharsets = [],
  onChange,
  onLoadCubeLut,
  cvModels = [],
  installingCvModel = null,
  onInstallCvModel,
}: {
  params: EffectParams;
  baseConfig: PipelineConfig;
  algorithms?: AlgorithmDescriptor[];
  asciiCharsets?: AsciiCharset[];
  onChange: (next: EffectParams) => void;
  onLoadCubeLut?: () => Promise<{ name: string; cube: string } | null>;
  cvModels?: CvModelInfo[];
  installingCvModel?: CvModelId | null;
  onInstallCvModel?: (model: CvModelId) => void;
}) {
  switch (params.kind) {
    case "pixel_disintegrate":
      return (
        <>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="AMOUNT"
              value={params.amount}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.65}
              size={46}
              display={`${Math.round(params.amount * 100)}%`}
              onChange={(amount) => onChange({ ...params, amount })}
            />
            <RotaryKnob
              accent="coral"
              label="DIST"
              value={params.distance}
              min={2}
              max={80}
              step={1}
              defaultValue={26}
              size={46}
              display={`${Math.round(params.distance)}b`}
              onChange={(distance) => onChange({ ...params, distance })}
            />
            <RotaryKnob
              accent="coral"
              label="ANGLE"
              value={params.angle}
              min={0}
              max={360}
              step={5}
              defaultValue={270}
              size={46}
              display={`${Math.round(params.angle)}°`}
              onChange={(angle) => onChange({ ...params, angle })}
            />
            <RotaryKnob
              accent="coral"
              label="SWIRL"
              value={params.turbulence}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.45}
              size={46}
              display={`${Math.round(params.turbulence * 100)}%`}
              onChange={(turbulence) => onChange({ ...params, turbulence })}
            />
            <RotaryKnob
              accent="coral"
              label="THRESH"
              value={params.threshold}
              min={0}
              max={0.9}
              step={0.02}
              defaultValue={0.12}
              size={46}
              display={`${Math.round(params.threshold * 100)}%`}
              onChange={(threshold) => onChange({ ...params, threshold })}
            />
            <RotaryKnob
              accent="coral"
              label="SPEED"
              value={params.speed}
              min={0}
              max={4}
              step={0.25}
              defaultValue={1}
              size={46}
              display={`${params.speed.toFixed(1)}×`}
              onChange={(speed) => onChange({ ...params, speed })}
            />
          </div>
          <div className="rk-seg-row">
            {[1, 2, 3].map((step) => (
              <button
                key={step}
                className={`rk-seg-btn ${
                  params.stepFrames === step ? "is-coral" : ""
                }`}
                onClick={() => onChange({ ...params, stepFrames: step })}
              >
                {step === 1 ? "SMOOTH" : step === 2 ? "ON 2s (12FPS)" : "ON 3s"}
              </button>
            ))}
          </div>
        </>
      );

    case "epsilon_glow":
      return (
        <>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="THRESH"
              value={params.threshold}
              min={0}
              max={1}
              step={0.01}
              defaultValue={0.72}
              size={48}
              display={`${Math.round(params.threshold * 100)}`}
              onChange={(threshold) => onChange({ ...params, threshold })}
            />
            <RotaryKnob
              accent="coral"
              label="INTENS"
              value={params.intensity}
              min={0}
              max={3}
              step={0.05}
              defaultValue={1.35}
              size={48}
              display={params.intensity.toFixed(2)}
              onChange={(intensity) => onChange({ ...params, intensity })}
            />
            <RotaryKnob
              accent="coral"
              label="RADIUS"
              value={params.radius}
              min={1}
              max={64}
              step={1}
              defaultValue={18}
              size={48}
              display={`${Math.round(params.radius)}px`}
              onChange={(radius) => onChange({ ...params, radius })}
            />
            <RotaryKnob
              accent="coral"
              label="KNEE"
              value={params.softKnee}
              min={0}
              max={0.5}
              step={0.01}
              defaultValue={0.08}
              size={48}
              display={params.softKnee.toFixed(2)}
              onChange={(softKnee) => onChange({ ...params, softKnee })}
            />
          </div>
          <div className="rk-seg-row">
            <button
              className={`rk-seg-btn ${params.tint ? "is-coral" : ""}`}
              onClick={() =>
                onChange({ ...params, tint: params.tint ? null : [255, 196, 110] })
              }
            >
              TINT: {params.tint ? rgbToHex(params.tint).toUpperCase() : "AUTO"}
            </button>
            {params.tint && (
              <input
                type="color"
                className="rk-color-well"
                value={rgbToHex(params.tint)}
                onChange={(e) => onChange({ ...params, tint: hexToRgb(e.target.value) })}
              />
            )}
          </div>
        </>
      );

    case "chromatic_aberration":
      return (
        <div className="rk-knob-row">
          <RotaryKnob
            accent="coral"
            label="SHIFT X"
            value={params.offsetX}
            min={-20}
            max={20}
            step={0.5}
            defaultValue={3}
            size={48}
            display={`${params.offsetX.toFixed(1)}px`}
            onChange={(offsetX) => onChange({ ...params, offsetX })}
          />
          <RotaryKnob
            accent="coral"
            label="SHIFT Y"
            value={params.offsetY}
            min={-20}
            max={20}
            step={0.5}
            defaultValue={0}
            size={48}
            display={`${params.offsetY.toFixed(1)}px`}
            onChange={(offsetY) => onChange({ ...params, offsetY })}
          />
          <RotaryKnob
            accent="coral"
            label="RADIAL"
            value={params.radial}
            min={0}
            max={1}
            step={0.02}
            defaultValue={0.2}
            size={48}
            display={`${Math.round(params.radial * 100)}%`}
            onChange={(radial) => onChange({ ...params, radial })}
          />
          <RotaryKnob
            accent="coral"
            label="MIX"
            value={params.mix}
            min={0}
            max={1}
            step={0.02}
            defaultValue={0.85}
            size={48}
            display={`${Math.round(params.mix * 100)}%`}
            onChange={(mix) => onChange({ ...params, mix })}
          />
        </div>
      );

    case "jpeg_glitch":
      return (
        <div className="rk-knob-row">
          <RotaryKnob
            accent="coral"
            label="AMOUNT"
            value={params.amount}
            min={0}
            max={1}
            step={0.02}
            defaultValue={0.55}
            size={48}
            display={`${Math.round(params.amount * 100)}%`}
            onChange={(amount) => onChange({ ...params, amount })}
          />
          <RotaryKnob
            accent="coral"
            label="CORRUPT"
            value={params.corrupt}
            min={0}
            max={1}
            step={0.02}
            defaultValue={0.25}
            size={48}
            display={`${Math.round(params.corrupt * 100)}%`}
            onChange={(corrupt) => onChange({ ...params, corrupt })}
          />
          <RotaryKnob
            accent="coral"
            label="CHROMA"
            value={params.chromaBleed}
            min={0}
            max={1}
            step={0.02}
            defaultValue={0.65}
            size={48}
            display={`${Math.round(params.chromaBleed * 100)}%`}
            onChange={(chromaBleed) => onChange({ ...params, chromaBleed })}
          />
        </div>
      );

    case "blur":
      return (
        <div className="rk-knob-row">
          <RotaryKnob
            accent="coral"
            label="RADIUS"
            value={params.radius}
            min={0.5}
            max={32}
            step={0.5}
            defaultValue={3}
            size={50}
            display={`${params.radius.toFixed(1)}px`}
            onChange={(radius) => onChange({ ...params, radius })}
          />
          <RotaryKnob
            accent="coral"
            label="MIX"
            value={params.mix}
            min={0}
            max={1}
            step={0.02}
            defaultValue={0.6}
            size={50}
            display={`${Math.round(params.mix * 100)}%`}
            onChange={(mix) => onChange({ ...params, mix })}
          />
        </div>
      );

    case "sharpen":
      return (
        <div className="rk-knob-row">
          <RotaryKnob
            accent="coral"
            label="AMOUNT"
            value={params.amount}
            min={0}
            max={3}
            step={0.05}
            defaultValue={1}
            size={50}
            display={params.amount.toFixed(2)}
            onChange={(amount) => onChange({ ...params, amount })}
          />
          <RotaryKnob
            accent="coral"
            label="RADIUS"
            value={params.radius}
            min={0.5}
            max={8}
            step={0.5}
            defaultValue={1.5}
            size={50}
            display={`${params.radius.toFixed(1)}px`}
            onChange={(radius) => onChange({ ...params, radius })}
          />
        </div>
      );

    case "tint":
      return (
        <>
          <div className="rk-knob-row">
            <input
              type="color"
              className="rk-color-well rk-color-lg"
              value={rgbToHex(params.color)}
              onChange={(e) => {
                const rgb = hexToRgb(e.target.value);
                if (rgb) onChange({ ...params, color: rgb });
              }}
            />
            <RotaryKnob
              accent="coral"
              label="OPACITY"
              value={params.opacity}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.35}
              size={48}
              display={`${Math.round(params.opacity * 100)}%`}
              onChange={(opacity) => onChange({ ...params, opacity })}
            />
          </div>
          <div className="rk-seg-row">
            {BLEND_MODES.map((bm) => (
              <button
                key={bm}
                className={`rk-seg-btn ${params.blend === bm ? "is-coral" : ""}`}
                onClick={() => onChange({ ...params, blend: bm })}
              >
                {bm.slice(0, 4).toUpperCase()}
              </button>
            ))}
          </div>
        </>
      );

    case "lick":
      return (
        <div className="rk-knob-row">
          <RotaryKnob
            accent="coral"
            label="STRENGTH"
            value={params.strength}
            min={0}
            max={1}
            step={0.02}
            defaultValue={0.5}
            size={48}
            display={`${Math.round(params.strength * 100)}%`}
            onChange={(strength) => onChange({ ...params, strength })}
          />
          <RotaryKnob
            accent="coral"
            label="LENGTH"
            value={params.length}
            min={2}
            max={40}
            step={1}
            defaultValue={12}
            size={48}
            display={`${Math.round(params.length)}px`}
            onChange={(length) => onChange({ ...params, length })}
          />
          <RotaryKnob
            accent="coral"
            label="ANGLE"
            value={params.angle}
            min={0}
            max={180}
            step={1}
            defaultValue={30}
            size={48}
            display={`${Math.round(params.angle)}°`}
            onChange={(angle) => onChange({ ...params, angle })}
          />
        </div>
      );

    case "stress_relief":
      return (
        <div className="rk-knob-row">
          <RotaryKnob
            accent="coral"
            label="DISTRESS"
            value={params.strength}
            min={0}
            max={1}
            step={0.02}
            defaultValue={0.45}
            size={48}
            display={`${Math.round(params.strength * 100)}%`}
            onChange={(strength) => onChange({ ...params, strength })}
          />
          <RotaryKnob
            accent="coral"
            label="SCALE"
            value={params.scale}
            min={1}
            max={20}
            step={0.5}
            defaultValue={5}
            size={48}
            display={params.scale.toFixed(1)}
            onChange={(scale) => onChange({ ...params, scale })}
          />
          <RotaryKnob
            accent="coral"
            label="GRAIN"
            value={params.grain}
            min={0}
            max={1}
            step={0.02}
            defaultValue={0.35}
            size={48}
            display={`${Math.round(params.grain * 100)}%`}
            onChange={(grain) => onChange({ ...params, grain })}
          />
        </div>
      );

    case "corona_pulse":
      return (
        <>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="INTENS"
              value={params.intensity}
              min={0}
              max={2.5}
              step={0.05}
              defaultValue={1.15}
              size={46}
              display={params.intensity.toFixed(2)}
              onChange={(intensity) => onChange({ ...params, intensity })}
            />
            <RotaryKnob
              accent="coral"
              label="RADIUS"
              value={params.radius}
              min={4}
              max={72}
              step={1}
              defaultValue={28}
              size={46}
              display={`${Math.round(params.radius)}px`}
              onChange={(radius) => onChange({ ...params, radius })}
            />
            <RotaryKnob
              accent="coral"
              label="THRESH"
              value={params.threshold}
              min={0.05}
              max={0.95}
              step={0.02}
              defaultValue={0.58}
              size={46}
              display={`${Math.round(params.threshold * 100)}%`}
              onChange={(threshold) => onChange({ ...params, threshold })}
            />
            <RotaryKnob
              accent="coral"
              label="RINGS"
              value={params.rings}
              min={1}
              max={8}
              step={0.5}
              defaultValue={3}
              size={46}
              display={`${params.rings.toFixed(1)}`}
              onChange={(rings) => onChange({ ...params, rings })}
            />
            <RotaryKnob
              accent="coral"
              label="SPEED"
              value={params.speed}
              min={0.25}
              max={4}
              step={0.25}
              defaultValue={1}
              size={46}
              display={`${params.speed.toFixed(1)}×`}
              onChange={(speed) => onChange({ ...params, speed })}
            />
          </div>
          <div className="rk-seg-row">
            <button
              className={`rk-seg-btn ${params.tint ? "is-coral" : ""}`}
              onClick={() =>
                onChange({ ...params, tint: params.tint ? null : [255, 162, 68] })
              }
            >
              AURA: {params.tint ? rgbToHex(params.tint).toUpperCase() : "AUTO"}
            </button>
            {params.tint && (
              <input
                type="color"
                className="rk-color-well"
                value={rgbToHex(params.tint)}
                onChange={(e) => {
                  const rgb = hexToRgb(e.target.value);
                  if (rgb) onChange({ ...params, tint: rgb });
                }}
              />
            )}
          </div>
        </>
      );

    case "scanline_melt":
      return (
        <>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="MELT"
              value={params.amount}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.42}
              size={46}
              display={`${Math.round(params.amount * 100)}%`}
              onChange={(amount) => onChange({ ...params, amount })}
            />
            <RotaryKnob
              accent="coral"
              label="WAVE"
              value={params.wavelength}
              min={4}
              max={64}
              step={1}
              defaultValue={18}
              size={46}
              display={`${Math.round(params.wavelength)}b`}
              onChange={(wavelength) => onChange({ ...params, wavelength })}
            />
            <RotaryKnob
              accent="coral"
              label="BAR"
              value={params.scanGlow}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.35}
              size={46}
              display={`${Math.round(params.scanGlow * 100)}%`}
              onChange={(scanGlow) => onChange({ ...params, scanGlow })}
            />
            <RotaryKnob
              accent="coral"
              label="RGB"
              value={params.chromaSplit}
              min={0}
              max={12}
              step={0.5}
              defaultValue={3}
              size={46}
              display={`${params.chromaSplit.toFixed(1)}px`}
              onChange={(chromaSplit) => onChange({ ...params, chromaSplit })}
            />
            <RotaryKnob
              accent="coral"
              label="SPEED"
              value={params.speed}
              min={0.25}
              max={4}
              step={0.25}
              defaultValue={1}
              size={46}
              display={`${params.speed.toFixed(1)}×`}
              onChange={(speed) => onChange({ ...params, speed })}
            />
          </div>
          <div className="rk-seg-row">
            {[1, 2, 3].map((step) => (
              <button
                key={step}
                className={`rk-seg-btn ${
                  params.stepFrames === step ? "is-coral" : ""
                }`}
                onClick={() => onChange({ ...params, stepFrames: step })}
              >
                {step === 1 ? "SMOOTH" : step === 2 ? "ON 2s" : "ON 3s"}
              </button>
            ))}
          </div>
        </>
      );

    case "echo_trail":
      return (
        <div className="rk-knob-row">
          <RotaryKnob
            accent="coral"
            label="AMOUNT"
            value={params.amount}
            min={0}
            max={1}
            step={0.02}
            defaultValue={0.58}
            size={46}
            display={`${Math.round(params.amount * 100)}%`}
            onChange={(amount) => onChange({ ...params, amount })}
          />
          <RotaryKnob
            accent="coral"
            label="DIST"
            value={params.distance}
            min={4}
            max={96}
            step={1}
            defaultValue={32}
            size={46}
            display={`${Math.round(params.distance)}px`}
            onChange={(distance) => onChange({ ...params, distance })}
          />
          <RotaryKnob
            accent="coral"
            label="ANGLE"
            value={params.angle}
            min={0}
            max={360}
            step={5}
            defaultValue={270}
            size={46}
            display={`${Math.round(params.angle)}°`}
            onChange={(angle) => onChange({ ...params, angle })}
          />
          <RotaryKnob
            accent="coral"
            label="TAPS"
            value={params.taps}
            min={2}
            max={8}
            step={1}
            defaultValue={5}
            size={46}
            display={`${params.taps}`}
            onChange={(taps) => onChange({ ...params, taps: Math.round(taps) })}
          />
          <RotaryKnob
            accent="coral"
            label="SHIFT"
            value={params.chromaShift}
            min={0}
            max={1}
            step={0.02}
            defaultValue={0.65}
            size={46}
            display={`${Math.round(params.chromaShift * 100)}%`}
            onChange={(chromaShift) => onChange({ ...params, chromaShift })}
          />
          <RotaryKnob
            accent="coral"
            label="SPEED"
            value={params.speed}
            min={0.25}
            max={4}
            step={0.25}
            defaultValue={1}
            size={46}
            display={`${params.speed.toFixed(1)}×`}
            onChange={(speed) => onChange({ ...params, speed })}
          />
        </div>
      );

    case "ink_bleed":
      return (
        <>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="BLEED"
              value={params.strength}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.62}
              size={44}
              display={`${Math.round(params.strength * 100)}%`}
              onChange={(strength) => onChange({ ...params, strength })}
            />
            <RotaryKnob
              accent="coral"
              label="SPREAD"
              value={params.spread}
              min={1}
              max={12}
              step={0.5}
              defaultValue={4.5}
              size={44}
              display={`${params.spread.toFixed(1)}px`}
              onChange={(spread) => onChange({ ...params, spread })}
            />
            <RotaryKnob
              accent="coral"
              label="ROUGH"
              value={params.roughness}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.55}
              size={44}
              display={`${Math.round(params.roughness * 100)}%`}
              onChange={(roughness) => onChange({ ...params, roughness })}
            />
            <RotaryKnob
              accent="coral"
              label="THRESH"
              value={params.threshold}
              min={0.1}
              max={0.9}
              step={0.02}
              defaultValue={0.48}
              size={44}
              display={`${Math.round(params.threshold * 100)}%`}
              onChange={(threshold) => onChange({ ...params, threshold })}
            />
            <RotaryKnob
              accent="coral"
              label="POOL"
              value={params.pooling}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.5}
              size={44}
              display={`${Math.round(params.pooling * 100)}%`}
              onChange={(pooling) => onChange({ ...params, pooling })}
            />
            <RotaryKnob
              accent="coral"
              label="BOIL"
              value={params.boil ?? 0}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.45}
              size={44}
              display={`${Math.round((params.boil ?? 0) * 100)}%`}
              onChange={(boil) => onChange({ ...params, boil })}
            />
          </div>
          <div className="rk-seg-row">
            {[1, 2, 3].map((step) => (
              <button
                key={step}
                className={`rk-seg-btn ${
                  (params.stepFrames ?? 2) === step ? "is-coral" : ""
                }`}
                onClick={() => onChange({ ...params, stepFrames: step })}
              >
                {step === 1 ? "SMOOTH" : step === 2 ? "ON 2s" : "ON 3s"}
              </button>
            ))}
          </div>
        </>
      );

    case "copyscan":
      return (
        <>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="CRUSH"
              value={params.contrast}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.68}
              size={44}
              display={`${Math.round(params.contrast * 100)}%`}
              onChange={(contrast) => onChange({ ...params, contrast })}
            />
            <RotaryKnob
              accent="coral"
              label="TONER"
              value={params.tonerNoise}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.45}
              size={44}
              display={`${Math.round(params.tonerNoise * 100)}%`}
              onChange={(tonerNoise) => onChange({ ...params, tonerNoise })}
            />
            <RotaryKnob
              accent="coral"
              label="STREAK"
              value={params.streaks}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.35}
              size={44}
              display={`${Math.round(params.streaks * 100)}%`}
              onChange={(streaks) => onChange({ ...params, streaks })}
            />
            <RotaryKnob
              accent="coral"
              label="VIGN"
              value={params.vignette}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.4}
              size={44}
              display={`${Math.round(params.vignette * 100)}%`}
              onChange={(vignette) => onChange({ ...params, vignette })}
            />
            <RotaryKnob
              accent="coral"
              label="DUST"
              value={params.speckle}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.32}
              size={44}
              display={`${Math.round(params.speckle * 100)}%`}
              onChange={(speckle) => onChange({ ...params, speckle })}
            />
            <RotaryKnob
              accent="coral"
              label="FLICKR"
              value={params.flicker ?? 0}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.45}
              size={44}
              display={`${Math.round((params.flicker ?? 0) * 100)}%`}
              onChange={(flicker) => onChange({ ...params, flicker })}
            />
          </div>
          <div className="rk-seg-row">
            {[1, 2, 3].map((step) => (
              <button
                key={step}
                className={`rk-seg-btn ${
                  (params.stepFrames ?? 2) === step ? "is-coral" : ""
                }`}
                onClick={() => onChange({ ...params, stepFrames: step })}
              >
                {step === 1 ? "SMOOTH" : step === 2 ? "ON 2s" : "ON 3s"}
              </button>
            ))}
          </div>
        </>
      );

    case "ntsc_vhs": {
      const ntscPresets: {
        label: string;
        title: string;
        vals: Omit<Extract<EffectParams, { kind: "ntsc_vhs" }>, "kind">;
      }[] = [
        {
          label: "VHS",
          title: "Consumer VHS",
          vals: {
            chromaBleed: 0.62,
            lumaRing: 0.34,
            dotCrawl: 0.28,
            tapeJitter: 0.36,
            headSwitch: 0.52,
            snow: 0.24,
            crtCurve: 0.18,
            stepFrames: 1,
          },
        },
        {
          label: "BCAST",
          title: "Late-Night Broadcast",
          vals: {
            chromaBleed: 0.44,
            lumaRing: 0.56,
            dotCrawl: 0.58,
            tapeJitter: 0.14,
            headSwitch: 0.12,
            snow: 0.18,
            crtCurve: 0.34,
            stepFrames: 1,
          },
        },
        {
          label: "TEAR",
          title: "Broken Tracking",
          vals: {
            chromaBleed: 0.82,
            lumaRing: 0.48,
            dotCrawl: 0.45,
            tapeJitter: 0.85,
            headSwitch: 0.92,
            snow: 0.58,
            crtCurve: 0.26,
            stepFrames: 2,
          },
        },
        {
          label: "CRT",
          title: "Trinitron CRT",
          vals: {
            chromaBleed: 0.26,
            lumaRing: 0.32,
            dotCrawl: 0.22,
            tapeJitter: 0.04,
            headSwitch: 0.0,
            snow: 0.0,
            crtCurve: 0.72,
            stepFrames: 1,
          },
        },
      ];
      return (
        <>
          <div className="rk-seg-row">
            {ntscPresets.map((p) => (
              <button
                key={p.label}
                className="rk-seg-btn"
                title={p.title}
                onClick={() => onChange({ kind: "ntsc_vhs", ...p.vals })}
              >
                {p.label}
              </button>
            ))}
          </div>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="CHROMA"
              value={params.chromaBleed}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.55}
              size={44}
              display={`${Math.round(params.chromaBleed * 100)}%`}
              onChange={(chromaBleed) => onChange({ ...params, chromaBleed })}
            />
            <RotaryKnob
              accent="coral"
              label="RING"
              value={params.lumaRing}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.38}
              size={44}
              display={`${Math.round(params.lumaRing * 100)}%`}
              onChange={(lumaRing) => onChange({ ...params, lumaRing })}
            />
            <RotaryKnob
              accent="coral"
              label="CRAWL"
              value={params.dotCrawl}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.35}
              size={44}
              display={`${Math.round(params.dotCrawl * 100)}%`}
              onChange={(dotCrawl) => onChange({ ...params, dotCrawl })}
            />
            <RotaryKnob
              accent="coral"
              label="JITTER"
              value={params.tapeJitter}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.3}
              size={44}
              display={`${Math.round(params.tapeJitter * 100)}%`}
              onChange={(tapeJitter) => onChange({ ...params, tapeJitter })}
            />
            <RotaryKnob
              accent="coral"
              label="HEAD"
              value={params.headSwitch}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.42}
              size={44}
              display={`${Math.round(params.headSwitch * 100)}%`}
              onChange={(headSwitch) => onChange({ ...params, headSwitch })}
            />
            <RotaryKnob
              accent="coral"
              label="SNOW"
              value={params.snow}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.22}
              size={44}
              display={`${Math.round(params.snow * 100)}%`}
              onChange={(snow) => onChange({ ...params, snow })}
            />
            <RotaryKnob
              accent="coral"
              label="CRT"
              value={params.crtCurve}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.25}
              size={44}
              display={`${Math.round(params.crtCurve * 100)}%`}
              onChange={(crtCurve) => onChange({ ...params, crtCurve })}
            />
            <RotaryKnob
              accent="coral"
              label="COMETS"
              value={params.carrierComets ?? 0}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0}
              size={44}
              display={`${Math.round((params.carrierComets ?? 0) * 100)}%`}
              onChange={(carrierComets) => onChange({ ...params, carrierComets })}
            />
          </div>
          <div className="rk-seg-row">
            {[1, 2, 3].map((step) => (
              <button
                key={step}
                className={`rk-seg-btn ${
                  (params.stepFrames ?? 1) === step ? "is-coral" : ""
                }`}
                onClick={() => onChange({ ...params, stepFrames: step })}
              >
                {step === 1 ? "SMOOTH" : step === 2 ? "ON 2s" : "ON 3s"}
              </button>
            ))}
          </div>
        </>
      );
    }

    case "blob_track": {
      const detectMode: HudDetectMode = params.detectMode ?? "luminance";
      const hudProfile: HudProfile = params.hudProfile ?? "cv_blob";
      const boxStyle: HudBoxStyle = params.boxStyle ?? "brackets";
      const fillMode: HudFillMode = params.fillMode ?? "none";
      const useRawSource = Boolean(params.useRawSource);
      const targetColor = params.targetColor ?? ([255, 72, 96] as [number, number, number]);
      const customLabels = params.customLabels ?? "";
      const geoLat = params.geoLat ?? 35.6762;
      const geoLon = params.geoLon ?? 139.6503;
      const accentColor = params.accentColor ?? null;

      const activeModelId: CvModelId | null =
        detectMode === "faces"
          ? "yunet"
          : detectMode === "objects"
          ? "nanodet"
          : null;
      const activeModel = activeModelId
        ? cvModels.find((m) => m.id === activeModelId) ?? null
        : null;

      const applyProfile = (profile: HudProfile) => {
        if (profile === "face_id") {
          onChange({
            ...params,
            hudProfile: "face_id",
            detectMode: "faces",
            useRawSource: true,
            boxStyle: "brackets",
            fillMode: fillMode === "none" ? "scanlines" : fillMode,
            connectLines: false,
          });
        } else if (profile === "location_id") {
          onChange({
            ...params,
            hudProfile: "location_id",
            detectMode: detectMode === "luminance" ? "edges" : detectMode,
            useRawSource: true,
            boxStyle: "leader",
            connectLines: true,
          });
        } else if (profile === "tactical") {
          onChange({
            ...params,
            hudProfile: "tactical",
            detectMode: "objects",
            useRawSource: true,
            boxStyle: "brackets",
            connectLines: true,
          });
        } else if (profile === "ocr_scan") {
          onChange({
            ...params,
            hudProfile: "ocr_scan",
            detectMode: "text_lines",
            useRawSource: true,
            boxStyle: "full_box",
            fillMode: fillMode === "none" ? "tint" : fillMode,
            connectLines: false,
          });
        } else {
          onChange({
            ...params,
            hudProfile: "cv_blob",
            boxStyle: "brackets",
          });
        }
      };

      return (
        <>
          <div className="rk-seg-row" title="HUD Identity Profile">
            {(
              [
                { id: "cv_blob", label: "CV BLOB" },
                { id: "face_id", label: "FACE ID" },
                { id: "location_id", label: "GEO LOC" },
                { id: "tactical", label: "TACTICAL" },
                { id: "ocr_scan", label: "OCR" },
              ] as { id: HudProfile; label: string }[]
            ).map((pr) => (
              <button
                key={pr.id}
                className={`rk-seg-btn ${hudProfile === pr.id ? "is-acid" : ""}`}
                onClick={() => applyProfile(pr.id)}
              >
                {pr.label}
              </button>
            ))}
          </div>

          <div className="rk-seg-row" style={{ flexWrap: "wrap" }} title="Target Detection Mode">
            {(
              [
                { id: "luminance", label: "LUMA" },
                { id: "dark_blobs", label: "DARK" },
                { id: "edges", label: "EDGES" },
                { id: "color", label: "COLOR" },
                { id: "motion", label: "MOTION" },
                { id: "text_lines", label: "TEXT" },
                { id: "faces", label: "FACES" },
                { id: "objects", label: "OBJECTS" },
              ] as { id: HudDetectMode; label: string }[]
            ).map((dm) => (
              <button
                key={dm.id}
                className={`rk-seg-btn ${detectMode === dm.id ? "is-coral" : ""}`}
                onClick={() =>
                  onChange({
                    ...params,
                    detectMode: dm.id,
                    useRawSource:
                      dm.id === "faces" ||
                      dm.id === "objects" ||
                      dm.id === "text_lines" ||
                      dm.id === "motion"
                        ? true
                        : useRawSource,
                  })
                }
              >
                {dm.label}
              </button>
            ))}
          </div>

          {activeModelId && (
            <div
              className="rk-seg-row"
              style={{ alignItems: "center", justifyContent: "space-between", gap: 6 }}
            >
              <span
                className={`rk-chip-btn ${activeModel?.installed ? "is-on" : ""}`}
                style={{ cursor: "default" }}
                title={
                  activeModel?.installed
                    ? `Verified local ONNX model active: ${activeModel.path}`
                    : activeModel?.status === "invalid"
                    ? `Model file failed SHA-256 verification (${activeModel.path}); click REPAIR to re-download`
                    : "Using fast pure-Rust fallback; install optional ONNX model for neural accuracy"
                }
              >
                {activeModel?.installed
                  ? activeModelId === "yunet"
                    ? "AI: YUNET 5PT"
                    : "AI: NANODET 80"
                  : activeModel?.status === "invalid"
                  ? "INVALID MODEL"
                  : "FALLBACK CV"}
              </span>
              {!activeModel?.installed && onInstallCvModel && (
                <button
                  className="rk-chip-btn is-on"
                  disabled={installingCvModel !== null}
                  onClick={() => onInstallCvModel(activeModelId)}
                  title="Download & SHA-256 verify open-source OpenCV Zoo ONNX model into local data directory"
                >
                  {installingCvModel === activeModelId
                    ? "DOWNLOADING…"
                    : activeModel?.status === "invalid"
                    ? "REPAIR MODEL"
                    : activeModelId === "yunet"
                    ? "GET YUNET (228KB)"
                    : "GET NANODET (3.6MB)"}
                </button>
              )}
            </div>
          )}

          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label={detectMode === "faces" || detectMode === "objects" ? "CONF" : "THRESH"}
              value={params.threshold}
              min={0.1}
              max={0.95}
              step={0.02}
              defaultValue={0.42}
              size={44}
              display={`${Math.round(params.threshold * 100)}%`}
              onChange={(threshold) => onChange({ ...params, threshold })}
            />
            <RotaryKnob
              accent="coral"
              label="MIN A"
              value={params.minArea}
              min={0.001}
              max={0.08}
              step={0.001}
              defaultValue={0.004}
              size={44}
              display={`${(params.minArea * 100).toFixed(1)}%`}
              onChange={(minArea) => onChange({ ...params, minArea })}
            />
            <RotaryKnob
              accent="coral"
              label="MAX"
              value={params.maxBlobs}
              min={1}
              max={32}
              step={1}
              defaultValue={12}
              size={44}
              display={`${params.maxBlobs}`}
              onChange={(maxBlobs) => onChange({ ...params, maxBlobs: Math.round(maxBlobs) })}
            />
            <RotaryKnob
              accent="coral"
              label="OPAC"
              value={params.opacity}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.92}
              size={44}
              display={`${Math.round(params.opacity * 100)}%`}
              onChange={(opacity) => onChange({ ...params, opacity })}
            />
          </div>

          <div className="rk-seg-row" style={{ flexWrap: "wrap" }} title="Reticle & Box Style">
            {(
              [
                { id: "brackets", label: "BRK" },
                { id: "full_box", label: "BOX" },
                { id: "circle", label: "RING" },
                { id: "diamond", label: "DIAM" },
                { id: "crosshair", label: "CROSS" },
                { id: "leader", label: "LEADER" },
              ] as { id: HudBoxStyle; label: string }[]
            ).map((bs) => (
              <button
                key={bs.id}
                className={`rk-seg-btn ${boxStyle === bs.id ? "is-coral" : ""}`}
                onClick={() => onChange({ ...params, boxStyle: bs.id })}
              >
                {bs.label}
              </button>
            ))}
          </div>

          <div className="rk-seg-row" title="Interior Box Effect & Source Tap">
            {(
              [
                { id: "none", label: "CLEAR" },
                { id: "tint", label: "TINT" },
                { id: "scanlines", label: "SCAN" },
                { id: "pixelate", label: "CENSOR" },
              ] as { id: HudFillMode; label: string }[]
            ).map((fm) => (
              <button
                key={fm.id}
                className={`rk-seg-btn ${fillMode === fm.id ? "is-coral" : ""}`}
                onClick={() => onChange({ ...params, fillMode: fm.id })}
              >
                {fm.label}
              </button>
            ))}
            {(() => {
              const lockedRaw =
                detectMode === "faces" ||
                detectMode === "objects" ||
                detectMode === "motion";
              return (
                <button
                  className={`rk-seg-btn ${lockedRaw || useRawSource ? "is-acid" : ""}`}
                  disabled={lockedRaw}
                  title={
                    lockedRaw
                      ? "Faces, Objects, and Motion always analyze pre-dither raw frames"
                      : "RAW SRC detects on pre-dither original pixels; FX SRC tracks post-dither blobs"
                  }
                  onClick={() => {
                    if (!lockedRaw) {
                      onChange({ ...params, useRawSource: !useRawSource });
                    }
                  }}
                >
                  {lockedRaw ? "RAW (LOCK)" : useRawSource ? "RAW SRC" : "FX SRC"}
                </button>
              );
            })()}
          </div>

          <div className="rk-seg-row" style={{ alignItems: "center", gap: 4 }}>
            <button
              className={`rk-seg-btn ${params.showBoxes ? "is-coral" : ""}`}
              onClick={() => onChange({ ...params, showBoxes: !params.showBoxes })}
            >
              BOXES
            </button>
            <button
              className={`rk-seg-btn ${params.showLabels ? "is-coral" : ""}`}
              onClick={() => onChange({ ...params, showLabels: !params.showLabels })}
            >
              LABELS
            </button>
            <button
              className={`rk-seg-btn ${params.connectLines ? "is-coral" : ""}`}
              onClick={() => onChange({ ...params, connectLines: !params.connectLines })}
            >
              NET
            </button>
            <label className="rk-inline-color" title="Primary HUD color">
              <span>HUD</span>
              <input
                type="color"
                className="rk-color-well"
                value={rgbToHex(params.color)}
                onChange={(e) => {
                  const rgb = hexToRgb(e.target.value);
                  if (rgb) onChange({ ...params, color: rgb });
                }}
              />
            </label>
            <label className="rk-inline-color" title="Accent color (primary target, 5pt landmarks, scanbar)">
              <span>ACC</span>
              <input
                type="color"
                className="rk-color-well"
                value={rgbToHex(accentColor ?? [255, 72, 96])}
                onChange={(e) => {
                  const rgb = hexToRgb(e.target.value);
                  if (rgb) onChange({ ...params, accentColor: rgb });
                }}
              />
            </label>
            {accentColor && (
              <button
                className="rk-chip-btn"
                title="Clear custom accent color"
                onClick={() => onChange({ ...params, accentColor: null })}
              >
                ×
              </button>
            )}
          </div>

          {detectMode === "color" && (
            <div className="rk-seg-row" style={{ alignItems: "center", gap: 6 }}>
              <label className="rk-inline-color" title="Target color hue to track">
                <span>TRACK COLOR</span>
                <input
                  type="color"
                  className="rk-color-well"
                  value={rgbToHex(targetColor)}
                  onChange={(e) => {
                    const rgb = hexToRgb(e.target.value);
                    if (rgb) onChange({ ...params, targetColor: rgb });
                  }}
                />
              </label>
            </div>
          )}

          {hudProfile === "location_id" && (
            <div className="rk-seg-row" style={{ alignItems: "center", gap: 4 }}>
              <label className="rk-inline-color" style={{ flex: 1 }}>
                <span>LAT</span>
                <input
                  type="number"
                  step="0.01"
                  className="rk-pop-search"
                  style={{ width: 72, padding: "2px 4px", fontSize: 10 }}
                  value={geoLat}
                  onChange={(e) => {
                    const v = parseFloat(e.target.value);
                    if (Number.isFinite(v)) {
                      onChange({ ...params, geoLat: Math.max(-90, Math.min(90, v)) });
                    }
                  }}
                />
              </label>
              <label className="rk-inline-color" style={{ flex: 1 }}>
                <span>LON</span>
                <input
                  type="number"
                  step="0.01"
                  className="rk-pop-search"
                  style={{ width: 76, padding: "2px 4px", fontSize: 10 }}
                  value={geoLon}
                  onChange={(e) => {
                    const v = parseFloat(e.target.value);
                    if (Number.isFinite(v)) {
                      onChange({ ...params, geoLon: Math.max(-180, Math.min(180, v)) });
                    }
                  }}
                />
              </label>
            </div>
          )}

          <div className="rk-seg-row">
            <input
              type="text"
              className="rk-pop-search"
              style={{ width: "100%", padding: "3px 6px", fontSize: 10 }}
              placeholder="Custom tags (comma-sep): SHIBUYA, VIP, GATE-04…"
              value={customLabels}
              onChange={(e) => onChange({ ...params, customLabels: e.target.value })}
            />
          </div>
        </>
      );
    }

    case "displacement":
      return (
        <>
          <div className="rk-seg-row">
            {(
              [
                { id: "fluted_glass", label: "FLUTED" },
                { id: "liquid", label: "LIQUID" },
                { id: "ripple", label: "RIPPLE" },
                { id: "kaleidoscope", label: "KALEID" },
              ] as { id: DisplacementMode; label: string }[]
            ).map((m) => (
              <button
                key={m.id}
                className={`rk-seg-btn ${params.mode === m.id ? "is-coral" : ""}`}
                onClick={() => onChange({ ...params, mode: m.id })}
              >
                {m.label}
              </button>
            ))}
          </div>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="STR"
              value={params.strength}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.55}
              size={44}
              display={`${Math.round(params.strength * 100)}%`}
              onChange={(strength) => onChange({ ...params, strength })}
            />
            <RotaryKnob
              accent="coral"
              label="SCALE"
              value={params.scale}
              min={4}
              max={96}
              step={1}
              defaultValue={24}
              size={44}
              display={`${Math.round(params.scale)}px`}
              onChange={(scale) => onChange({ ...params, scale })}
            />
            <RotaryKnob
              accent="coral"
              label="ANGLE"
              value={params.angle}
              min={0}
              max={180}
              step={1}
              defaultValue={0}
              size={44}
              display={`${Math.round(params.angle)}°`}
              onChange={(angle) => onChange({ ...params, angle })}
            />
            <RotaryKnob
              accent="coral"
              label="PRISM"
              value={params.refractChroma}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.45}
              size={44}
              display={`${Math.round(params.refractChroma * 100)}%`}
              onChange={(refractChroma) => onChange({ ...params, refractChroma })}
            />
            <RotaryKnob
              accent="coral"
              label="SPEED"
              value={params.speed}
              min={0}
              max={4}
              step={0.25}
              defaultValue={1}
              size={44}
              display={`${params.speed.toFixed(1)}×`}
              onChange={(speed) => onChange({ ...params, speed })}
            />
          </div>
        </>
      );

    case "thermal":
      return (
        <>
          <div className="rk-seg-row">
            {(
              [
                { id: "flir_iron", label: "FLIR" },
                { id: "infrared", label: "IR" },
                { id: "acid_chrome", label: "ACID" },
                { id: "solarize", label: "SOLAR" },
                { id: "cobalt_heat", label: "COBALT" },
              ] as { id: ThermalPalette; label: string }[]
            ).map((p) => (
              <button
                key={p.id}
                className={`rk-seg-btn ${params.palette === p.id ? "is-coral" : ""}`}
                onClick={() => onChange({ ...params, palette: p.id })}
              >
                {p.label}
              </button>
            ))}
          </div>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="SHIFT"
              value={params.shift}
              min={-1}
              max={1}
              step={0.02}
              defaultValue={0}
              size={44}
              display={`${params.shift >= 0 ? "+" : ""}${params.shift.toFixed(2)}`}
              onChange={(shift) => onChange({ ...params, shift })}
            />
            <RotaryKnob
              accent="coral"
              label="CONTR"
              value={params.contrast}
              min={0.4}
              max={2.5}
              step={0.05}
              defaultValue={1.15}
              size={44}
              display={params.contrast.toFixed(2)}
              onChange={(contrast) => onChange({ ...params, contrast })}
            />
            <RotaryKnob
              accent="coral"
              label="LINES"
              value={params.contours}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.35}
              size={44}
              display={`${Math.round(params.contours * 100)}%`}
              onChange={(contours) => onChange({ ...params, contours })}
            />
            <RotaryKnob
              accent="coral"
              label="MIX"
              value={params.mix}
              min={0}
              max={1}
              step={0.02}
              defaultValue={1}
              size={44}
              display={`${Math.round(params.mix * 100)}%`}
              onChange={(mix) => onChange({ ...params, mix })}
            />
          </div>
          <div className="rk-seg-row">
            <button
              className={`rk-seg-btn ${params.preserveBlack ? "is-coral" : ""}`}
              onClick={() => onChange({ ...params, preserveBlack: !params.preserveBlack })}
            >
              KEEP BLACK VOID: {params.preserveBlack ? "ON" : "OFF"}
            </button>
          </div>
        </>
      );

    case "low_poly":
      return (
        <>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="CELL"
              value={params.cellSize}
              min={8}
              max={80}
              step={1}
              defaultValue={26}
              size={44}
              display={`${Math.round(params.cellSize)}px`}
              onChange={(cellSize) => onChange({ ...params, cellSize })}
            />
            <RotaryKnob
              accent="coral"
              label="JITTER"
              value={params.jitter}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.85}
              size={44}
              display={`${Math.round(params.jitter * 100)}%`}
              onChange={(jitter) => onChange({ ...params, jitter })}
            />
            <RotaryKnob
              accent="coral"
              label="SNAP"
              value={params.edgeWeight}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.65}
              size={44}
              display={`${Math.round(params.edgeWeight * 100)}%`}
              onChange={(edgeWeight) => onChange({ ...params, edgeWeight })}
            />
            <RotaryKnob
              accent="coral"
              label="WIRE"
              value={params.wireframe}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.35}
              size={44}
              display={`${Math.round(params.wireframe * 100)}%`}
              onChange={(wireframe) => onChange({ ...params, wireframe })}
            />
            <RotaryKnob
              accent="coral"
              label="MIX"
              value={params.mix}
              min={0}
              max={1}
              step={0.02}
              defaultValue={1}
              size={44}
              display={`${Math.round(params.mix * 100)}%`}
              onChange={(mix) => onChange({ ...params, mix })}
            />
          </div>
          <div className="rk-seg-row">
            <button
              className={`rk-seg-btn ${params.wireColor ? "is-coral" : ""}`}
              onClick={() =>
                onChange({ ...params, wireColor: params.wireColor ? null : [208, 255, 68] })
              }
            >
              WIRE: {params.wireColor ? rgbToHex(params.wireColor).toUpperCase() : "AUTO"}
            </button>
            {params.wireColor && (
              <input
                type="color"
                className="rk-color-well"
                value={rgbToHex(params.wireColor)}
                onChange={(e) => {
                  const rgb = hexToRgb(e.target.value);
                  if (rgb) onChange({ ...params, wireColor: rgb });
                }}
              />
            )}
          </div>
        </>
      );

    case "pixel_sort":
      return (
        <>
          <div className="rk-seg-pair">
            <div className="rk-seg-row">
              {(
                [
                  { id: "horizontal", label: "HORZ" },
                  { id: "vertical", label: "VERT" },
                  { id: "diagonal", label: "DIAG" },
                  { id: "radial", label: "RAD" },
                ] as { id: PixelSortAxis; label: string }[]
              ).map((a) => (
                <button
                  key={a.id}
                  className={`rk-seg-btn ${params.axis === a.id ? "is-coral" : ""}`}
                  onClick={() => onChange({ ...params, axis: a.id })}
                >
                  {a.label}
                </button>
              ))}
            </div>
            <span className="rk-seg-sep" />
            <div className="rk-seg-row">
              {(
                [
                  { id: "luminance", label: "LUMA" },
                  { id: "hue", label: "HUE" },
                  { id: "saturation", label: "SAT" },
                  { id: "red", label: "RED" },
                ] as { id: PixelSortKey; label: string }[]
              ).map((k) => (
                <button
                  key={k.id}
                  className={`rk-seg-btn ${params.sortBy === k.id ? "is-coral" : ""}`}
                  onClick={() => onChange({ ...params, sortBy: k.id })}
                >
                  {k.label}
                </button>
              ))}
            </div>
          </div>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="LOW"
              value={params.lowThreshold}
              min={0}
              max={0.94}
              step={0.02}
              defaultValue={0.22}
              size={44}
              display={`${Math.round(params.lowThreshold * 100)}%`}
              onChange={(lowThreshold) => onChange({ ...params, lowThreshold })}
            />
            <RotaryKnob
              accent="coral"
              label="HIGH"
              value={params.highThreshold}
              min={0.05}
              max={1}
              step={0.02}
              defaultValue={0.82}
              size={44}
              display={`${Math.round(params.highThreshold * 100)}%`}
              onChange={(highThreshold) => onChange({ ...params, highThreshold })}
            />
            <RotaryKnob
              accent="coral"
              label="BREAK"
              value={params.spanBreak}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.2}
              size={44}
              display={`${Math.round(params.spanBreak * 100)}%`}
              onChange={(spanBreak) => onChange({ ...params, spanBreak })}
            />
            <RotaryKnob
              accent="coral"
              label="DRIFT"
              value={params.driftSpeed}
              min={0}
              max={4}
              step={0.25}
              defaultValue={1}
              size={44}
              display={`${params.driftSpeed.toFixed(1)}×`}
              onChange={(driftSpeed) => onChange({ ...params, driftSpeed })}
            />
            <RotaryKnob
              accent="coral"
              label="MIX"
              value={params.mix}
              min={0}
              max={1}
              step={0.02}
              defaultValue={1}
              size={44}
              display={`${Math.round(params.mix * 100)}%`}
              onChange={(mix) => onChange({ ...params, mix })}
            />
          </div>
          <div className="rk-seg-row">
            <button
              className={`rk-seg-btn ${params.reverse ? "is-coral" : ""}`}
              onClick={() => onChange({ ...params, reverse: !params.reverse })}
            >
              REVERSE SORT: {params.reverse ? "ON" : "OFF"}
            </button>
          </div>
        </>
      );

    case "slit_scan":
      return (
        <>
          <div className="rk-seg-row">
            {(
              [
                { id: "linear_x", label: "LIN X" },
                { id: "linear_y", label: "LIN Y" },
                { id: "radial", label: "RAD" },
                { id: "sine_wave", label: "WAVE" },
                { id: "luminance", label: "LUMA" },
              ] as { id: SlitScanMode; label: string }[]
            ).map((m) => (
              <button
                key={m.id}
                className={`rk-seg-btn ${params.mode === m.id ? "is-coral" : ""}`}
                onClick={() => onChange({ ...params, mode: m.id })}
              >
                {m.label}
              </button>
            ))}
          </div>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="DEPTH"
              value={params.timeDepth}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.72}
              size={44}
              display={`${Math.round(params.timeDepth * 100)}%`}
              onChange={(timeDepth) => onChange({ ...params, timeDepth })}
            />
            <RotaryKnob
              accent="coral"
              label="FREQ"
              value={params.frequency}
              min={0.5}
              max={8}
              step={0.1}
              defaultValue={2}
              size={44}
              display={params.frequency.toFixed(1)}
              onChange={(frequency) => onChange({ ...params, frequency })}
            />
            <RotaryKnob
              accent="coral"
              label="SPEED"
              value={params.speed}
              min={0}
              max={4}
              step={0.25}
              defaultValue={1}
              size={44}
              display={`${params.speed.toFixed(1)}×`}
              onChange={(speed) => onChange({ ...params, speed })}
            />
            <RotaryKnob
              accent="coral"
              label="MIX"
              value={params.mix}
              min={0}
              max={1}
              step={0.02}
              defaultValue={1}
              size={44}
              display={`${Math.round(params.mix * 100)}%`}
              onChange={(mix) => onChange({ ...params, mix })}
            />
          </div>
        </>
      );

    case "datamosh":
      return (
        <div className="rk-knob-row">
          <RotaryKnob
            accent="coral"
            label="MOSH"
            value={params.amount}
            min={0}
            max={1}
            step={0.02}
            defaultValue={0.65}
            size={44}
            display={`${Math.round(params.amount * 100)}%`}
            onChange={(amount) => onChange({ ...params, amount })}
          />
          <RotaryKnob
            accent="coral"
            label="BLOCK"
            value={params.blockSize}
            min={8}
            max={32}
            step={2}
            defaultValue={16}
            size={44}
            display={`${params.blockSize}px`}
            onChange={(blockSize) => onChange({ ...params, blockSize: Math.round(blockSize) })}
          />
          <RotaryKnob
            accent="coral"
            label="DECAY"
            value={params.decay}
            min={0}
            max={0.98}
            step={0.02}
            defaultValue={0.82}
            size={44}
            display={`${Math.round(params.decay * 100)}%`}
            onChange={(decay) => onChange({ ...params, decay })}
          />
          <RotaryKnob
            accent="coral"
            label="KEYFR"
            value={params.refreshInterval}
            min={0}
            max={64}
            step={2}
            defaultValue={24}
            size={44}
            display={params.refreshInterval === 0 ? "HOLD" : `${params.refreshInterval}f`}
            onChange={(refreshInterval) =>
              onChange({ ...params, refreshInterval: Math.round(refreshInterval) })
            }
          />
          <RotaryKnob
            accent="coral"
            label="CHROMA"
            value={params.chromaSmear}
            min={0}
            max={1}
            step={0.02}
            defaultValue={0.45}
            size={44}
            display={`${Math.round(params.chromaSmear * 100)}%`}
            onChange={(chromaSmear) => onChange({ ...params, chromaSmear })}
          />
        </div>
      );

    case "feedback_loop":
      return (
        <>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="DECAY"
              value={params.decay}
              min={0}
              max={0.96}
              step={0.02}
              defaultValue={0.76}
              size={44}
              display={`${Math.round(params.decay * 100)}%`}
              onChange={(decay) => onChange({ ...params, decay })}
            />
            <RotaryKnob
              accent="coral"
              label="ZOOM"
              value={params.zoom}
              min={-0.12}
              max={0.12}
              step={0.005}
              defaultValue={0.035}
              size={44}
              display={`${(params.zoom * 100).toFixed(1)}%`}
              onChange={(zoom) => onChange({ ...params, zoom })}
            />
            <RotaryKnob
              accent="coral"
              label="SPIN"
              value={params.rotation}
              min={-15}
              max={15}
              step={0.5}
              defaultValue={2.5}
              size={44}
              display={`${params.rotation.toFixed(1)}°`}
              onChange={(rotation) => onChange({ ...params, rotation })}
            />
            <RotaryKnob
              accent="coral"
              label="HUE"
              value={params.hueDrift}
              min={-1}
              max={1}
              step={0.04}
              defaultValue={0.28}
              size={44}
              display={`${params.hueDrift >= 0 ? "+" : ""}${params.hueDrift.toFixed(2)}`}
              onChange={(hueDrift) => onChange({ ...params, hueDrift })}
            />
          </div>
          <div className="rk-seg-row">
            {COMP_BLENDS.map((b) => (
              <button
                key={b.id}
                className={`rk-seg-btn ${params.blend === b.id ? "is-coral" : ""}`}
                onClick={() => onChange({ ...params, blend: b.id })}
              >
                {b.label}
              </button>
            ))}
          </div>
        </>
      );

    case "letterpress":
      return (
        <div className="rk-knob-row">
          <RotaryKnob
            accent="coral"
            label="BITE"
            value={params.impression}
            min={0}
            max={1}
            step={0.02}
            defaultValue={0.65}
            size={44}
            display={`${Math.round(params.impression * 100)}%`}
            onChange={(impression) => onChange({ ...params, impression })}
          />
          <RotaryKnob
            accent="coral"
            label="SQUEEZE"
            value={params.meniscus}
            min={0}
            max={1}
            step={0.02}
            defaultValue={0.58}
            size={44}
            display={`${Math.round(params.meniscus * 100)}%`}
            onChange={(meniscus) => onChange({ ...params, meniscus })}
          />
          <RotaryKnob
            accent="coral"
            label="TOOTH"
            value={params.paperTooth}
            min={0}
            max={1}
            step={0.02}
            defaultValue={0.48}
            size={44}
            display={`${Math.round(params.paperTooth * 100)}%`}
            onChange={(paperTooth) => onChange({ ...params, paperTooth })}
          />
          <RotaryKnob
            accent="coral"
            label="HALO"
            value={params.dryHalo}
            min={0}
            max={1}
            step={0.02}
            defaultValue={0.42}
            size={44}
            display={`${Math.round(params.dryHalo * 100)}%`}
            onChange={(dryHalo) => onChange({ ...params, dryHalo })}
          />
          <RotaryKnob
            accent="coral"
            label="LIGHT"
            value={params.lightAngle}
            min={0}
            max={360}
            step={5}
            defaultValue={315}
            size={44}
            display={`${Math.round(params.lightAngle)}°`}
            onChange={(lightAngle) => onChange({ ...params, lightAngle })}
          />
        </div>
      );

    case "pigment_pool":
      return (
        <div className="rk-knob-row">
          <RotaryKnob
            accent="coral"
            label="RIM"
            value={params.edgeGather}
            min={0}
            max={1}
            step={0.02}
            defaultValue={0.62}
            size={44}
            display={`${Math.round(params.edgeGather * 100)}%`}
            onChange={(edgeGather) => onChange({ ...params, edgeGather })}
          />
          <RotaryKnob
            accent="coral"
            label="BLOOM"
            value={params.bloomAmount}
            min={0}
            max={1}
            step={0.02}
            defaultValue={0.42}
            size={44}
            display={`${Math.round(params.bloomAmount * 100)}%`}
            onChange={(bloomAmount) => onChange({ ...params, bloomAmount })}
          />
          <RotaryKnob
            accent="coral"
            label="GRAN"
            value={params.granulation}
            min={0}
            max={1}
            step={0.02}
            defaultValue={0.48}
            size={44}
            display={`${Math.round(params.granulation * 100)}%`}
            onChange={(granulation) => onChange({ ...params, granulation })}
          />
          <RotaryKnob
            accent="coral"
            label="SCALE"
            value={params.scale}
            min={0.3}
            max={3}
            step={0.05}
            defaultValue={1.0}
            size={44}
            display={`${params.scale.toFixed(2)}x`}
            onChange={(scale) => onChange({ ...params, scale })}
          />
          <RotaryKnob
            accent="coral"
            label="SEED"
            value={params.seed}
            min={0}
            max={255}
            step={1}
            defaultValue={42}
            size={44}
            display={`${Math.round(params.seed)}`}
            onChange={(seed) => onChange({ ...params, seed: Math.round(seed) })}
          />
        </div>
      );

    case "graphite_dry_brush":
      return (
        <>
          <div className="rk-seg-row">
            {(
              [
                { id: "graphite", label: "GRAPHITE" },
                { id: "dry_brush", label: "DRY BRUSH" },
              ] as { id: GraphiteBrushMode; label: string }[]
            ).map((m) => (
              <button
                key={m.id}
                className={`rk-seg-btn ${params.mode === m.id ? "is-coral" : ""}`}
                onClick={() => onChange({ ...params, mode: m.id })}
              >
                {m.label}
              </button>
            ))}
          </div>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="PRESS"
              value={params.pressure}
              min={0.1}
              max={1}
              step={0.02}
              defaultValue={0.68}
              size={44}
              display={`${Math.round(params.pressure * 100)}%`}
              onChange={(pressure) => onChange({ ...params, pressure })}
            />
            <RotaryKnob
              accent="coral"
              label="SKIP"
              value={params.bristleSkip}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.52}
              size={44}
              display={`${Math.round(params.bristleSkip * 100)}%`}
              onChange={(bristleSkip) => onChange({ ...params, bristleSkip })}
            />
            <RotaryKnob
              accent="coral"
              label="TOOTH"
              value={params.toothScale}
              min={0.3}
              max={3}
              step={0.05}
              defaultValue={1.0}
              size={44}
              display={`${params.toothScale.toFixed(2)}x`}
              onChange={(toothScale) => onChange({ ...params, toothScale })}
            />
            <RotaryKnob
              accent="coral"
              label="ANGLE"
              value={params.angle}
              min={0}
              max={180}
              step={2}
              defaultValue={32}
              size={44}
              display={`${Math.round(params.angle)}°`}
              onChange={(angle) => onChange({ ...params, angle })}
            />
          </div>
        </>
      );

    case "paper_fold_edge":
      return (
        <>
          <div className="rk-seg-row">
            {(
              [
                { id: "none", label: "FLAT" },
                { id: "half", label: "HALF" },
                { id: "quarter", label: "QUARTER" },
                { id: "trifold", label: "TRIFOLD" },
              ] as { id: PaperFoldLayout; label: string }[]
            ).map((fl) => (
              <button
                key={fl.id}
                className={`rk-seg-btn ${params.foldLayout === fl.id ? "is-coral" : ""}`}
                onClick={() => onChange({ ...params, foldLayout: fl.id })}
              >
                {fl.label}
              </button>
            ))}
          </div>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="CREASE"
              value={params.creaseDepth}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.62}
              size={44}
              display={`${Math.round(params.creaseDepth * 100)}%`}
              onChange={(creaseDepth) => onChange({ ...params, creaseDepth })}
            />
            <RotaryKnob
              accent="coral"
              label="DECKLE"
              value={params.deckleEdge}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.5}
              size={44}
              display={`${Math.round(params.deckleEdge * 100)}%`}
              onChange={(deckleEdge) => onChange({ ...params, deckleEdge })}
            />
            <RotaryKnob
              accent="coral"
              label="FIBERS"
              value={params.fiberSpread}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.55}
              size={44}
              display={`${Math.round(params.fiberSpread * 100)}%`}
              onChange={(fiberSpread) => onChange({ ...params, fiberSpread })}
            />
            <RotaryKnob
              accent="coral"
              label="LIGHT"
              value={params.lightAngle}
              min={0}
              max={360}
              step={5}
              defaultValue={320}
              size={44}
              display={`${Math.round(params.lightAngle)}°`}
              onChange={(lightAngle) => onChange({ ...params, lightAngle })}
            />
          </div>
        </>
      );

    case "scuff_scratches":
      return (
        <div className="rk-knob-row">
          <RotaryKnob
            accent="coral"
            label="DENS"
            value={params.density}
            min={0}
            max={1}
            step={0.02}
            defaultValue={0.55}
            size={44}
            display={`${Math.round(params.density * 100)}%`}
            onChange={(density) => onChange({ ...params, density })}
          />
          <RotaryKnob
            accent="coral"
            label="DEPTH"
            value={params.depth}
            min={0}
            max={1}
            step={0.02}
            defaultValue={0.58}
            size={44}
            display={`${Math.round(params.depth * 100)}%`}
            onChange={(depth) => onChange({ ...params, depth })}
          />
          <RotaryKnob
            accent="coral"
            label="BURR"
            value={params.burrSheen}
            min={0}
            max={1}
            step={0.02}
            defaultValue={0.62}
            size={44}
            display={`${Math.round(params.burrSheen * 100)}%`}
            onChange={(burrSheen) => onChange({ ...params, burrSheen })}
          />
          <RotaryKnob
            accent="coral"
            label="CURVE"
            value={params.curvature}
            min={0}
            max={1}
            step={0.02}
            defaultValue={0.42}
            size={44}
            display={`${Math.round(params.curvature * 100)}%`}
            onChange={(curvature) => onChange({ ...params, curvature })}
          />
          <RotaryKnob
            accent="coral"
            label="ANGLE"
            value={params.angle}
            min={0}
            max={180}
            step={2}
            defaultValue={18}
            size={44}
            display={`${Math.round(params.angle)}°`}
            onChange={(angle) => onChange({ ...params, angle })}
          />
        </div>
      );

    case "print_wear":
      return (
        <>
          <div className="rk-seg-row">
            {(
              [
                { id: "water_stain", label: "STAIN" },
                { id: "water_rings", label: "RINGS" },
                { id: "char_front", label: "CHAR" },
                { id: "fingerprint", label: "PRINT" },
              ] as { id: PrintWearMode; label: string }[]
            ).map((wm) => (
              <button
                key={wm.id}
                className={`rk-seg-btn ${params.mode === wm.id ? "is-coral" : ""}`}
                onClick={() => onChange({ ...params, mode: wm.id })}
              >
                {wm.label}
              </button>
            ))}
          </div>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label={params.mode === "char_front" ? "BURN" : "AMT"}
              value={params.amount}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.52}
              size={44}
              display={`${Math.round(params.amount * 100)}%`}
              onChange={(amount) => onChange({ ...params, amount })}
            />
            <RotaryKnob
              accent="coral"
              label="SCALE"
              value={params.scale}
              min={0.3}
              max={3}
              step={0.05}
              defaultValue={1.0}
              size={44}
              display={`${params.scale.toFixed(2)}x`}
              onChange={(scale) => onChange({ ...params, scale })}
            />
            <RotaryKnob
              accent="coral"
              label={params.mode === "char_front" ? "EMBER" : "WARM"}
              value={params.warmth}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.65}
              size={44}
              display={`${Math.round(params.warmth * 100)}%`}
              onChange={(warmth) => onChange({ ...params, warmth })}
            />
            <RotaryKnob
              accent="coral"
              label="SEED"
              value={params.seed}
              min={0}
              max={255}
              step={1}
              defaultValue={42}
              size={44}
              display={`${Math.round(params.seed)}`}
              onChange={(seed) => onChange({ ...params, seed: Math.round(seed) })}
            />
          </div>
        </>
      );

    case "lenticular":
      return (
        <>
          <div className="rk-seg-row">
            {(
              [
                { id: "lenticular", label: "LENTICULAR" },
                { id: "fresnel", label: "FRESNEL" },
                { id: "fluted_glass", label: "FLUTED" },
              ] as { id: LenticularMode; label: string }[]
            ).map((lm) => (
              <button
                key={lm.id}
                className={`rk-seg-btn ${params.mode === lm.id ? "is-coral" : ""}`}
                onClick={() => onChange({ ...params, mode: lm.id })}
              >
                {lm.label}
              </button>
            ))}
          </div>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="PITCH"
              value={params.pitch}
              min={6}
              max={64}
              step={1}
              defaultValue={18}
              size={44}
              display={`${Math.round(params.pitch)}px`}
              onChange={(pitch) => onChange({ ...params, pitch })}
            />
            <RotaryKnob
              accent="coral"
              label="REFR"
              value={params.refraction}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.58}
              size={44}
              display={`${Math.round(params.refraction * 100)}%`}
              onChange={(refraction) => onChange({ ...params, refraction })}
            />
            <RotaryKnob
              accent="coral"
              label="SHEEN"
              value={params.sheen}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.52}
              size={44}
              display={`${Math.round(params.sheen * 100)}%`}
              onChange={(sheen) => onChange({ ...params, sheen })}
            />
            {params.mode === "lenticular" && (
              <RotaryKnob
                accent="coral"
                label="ANGLE"
                value={params.angle}
                min={0}
                max={180}
                step={2}
                defaultValue={0}
                size={44}
                display={`${Math.round(params.angle)}°`}
                onChange={(angle) => onChange({ ...params, angle })}
              />
            )}
          </div>
        </>
      );

    case "diffraction":
      return (
        <>
          <div className="rk-seg-row">
            {(
              [
                { id: "grating", label: "GRATING" },
                { id: "polarizer_stress", label: "POLARIZER" },
              ] as { id: DiffractionMode; label: string }[]
            ).map((dm) => (
              <button
                key={dm.id}
                className={`rk-seg-btn ${params.mode === dm.id ? "is-coral" : ""}`}
                onClick={() => onChange({ ...params, mode: dm.id })}
              >
                {dm.label}
              </button>
            ))}
          </div>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="INTENS"
              value={params.intensity}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.68}
              size={44}
              display={`${Math.round(params.intensity * 100)}%`}
              onChange={(intensity) => onChange({ ...params, intensity })}
            />
            <RotaryKnob
              accent="coral"
              label="PITCH"
              value={params.pitch}
              min={0.3}
              max={3}
              step={0.05}
              defaultValue={1.15}
              size={44}
              display={`${params.pitch.toFixed(2)}x`}
              onChange={(pitch) => onChange({ ...params, pitch })}
            />
            <RotaryKnob
              accent="coral"
              label="ANGLE"
              value={params.angle}
              min={0}
              max={180}
              step={2}
              defaultValue={22}
              size={44}
              display={`${Math.round(params.angle)}°`}
              onChange={(angle) => onChange({ ...params, angle })}
            />
            <RotaryKnob
              accent="coral"
              label="PHASE"
              value={params.phase}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0}
              size={44}
              display={`${Math.round(params.phase * 100)}%`}
              onChange={(phase) => onChange({ ...params, phase })}
            />
            <RotaryKnob
              accent="coral"
              label="SPEED"
              value={params.speed}
              min={0}
              max={4}
              step={0.25}
              defaultValue={1}
              size={44}
              display={`${params.speed.toFixed(2)}x`}
              onChange={(speed) => onChange({ ...params, speed })}
            />
          </div>
        </>
      );

    case "calcite_split":
      return (
        <div className="rk-knob-row">
          <RotaryKnob
            accent="coral"
            label="SPLIT"
            value={params.separation}
            min={0}
            max={48}
            step={0.5}
            defaultValue={14}
            size={44}
            display={`${params.separation.toFixed(1)}px`}
            onChange={(separation) => onChange({ ...params, separation })}
          />
          <RotaryKnob
            accent="coral"
            label="ANGLE"
            value={params.angle}
            min={0}
            max={360}
            step={2}
            defaultValue={28}
            size={44}
            display={`${Math.round(params.angle)}°`}
            onChange={(angle) => onChange({ ...params, angle })}
          />
          <RotaryKnob
            accent="coral"
            label="BAL"
            value={params.balance}
            min={0}
            max={1}
            step={0.02}
            defaultValue={0.48}
            size={44}
            display={`${Math.round(params.balance * 100)}%`}
            onChange={(balance) => onChange({ ...params, balance })}
          />
          <RotaryKnob
            accent="coral"
            label="PRISM"
            value={params.dispersion}
            min={0}
            max={1}
            step={0.02}
            defaultValue={0.55}
            size={44}
            display={`${Math.round(params.dispersion * 100)}%`}
            onChange={(dispersion) => onChange({ ...params, dispersion })}
          />
        </div>
      );

    case "film_stock": {
      const stockLooks: { id: FilmStockLook; label: string }[] = [
        { id: "kodak2383", label: "2383" },
        { id: "cinestill800_t", label: "800T" },
        { id: "fuji_eterna", label: "ETERNA" },
        { id: "bleach_bypass", label: "BLEACH" },
        { id: "technicolor2_strip", label: "2-STRP" },
        { id: "tri_x400", label: "TRI-X" },
        { id: "none", label: "RAW" },
      ];
      const gateFormats: { id: FilmGateFormat; label: string }[] = [
        { id: "none", label: "OFF" },
        { id: "scope239", label: "2.39" },
        { id: "flat185", label: "1.85" },
        { id: "academy43", label: "4:3" },
        { id: "super16_sprockets", label: "S16" },
        { id: "film35_sprockets", label: "35MM" },
      ];
      const splitBalance = params.splitBalance ?? 0;
      const shadowTint = params.shadowTint ?? [18, 52, 76];
      const highlightTint = params.highlightTint ?? [255, 214, 162];
      return (
        <>
          <div className="rk-seg-row">
            {stockLooks.map((st) => (
              <button
                key={st.id}
                className={`rk-seg-btn ${params.stock === st.id ? "is-coral" : ""}`}
                onClick={() => onChange({ ...params, stock: st.id })}
              >
                {st.label}
              </button>
            ))}
          </div>
          <div className="rk-seg-row">
            {gateFormats.map((gt) => (
              <button
                key={gt.id}
                className={`rk-seg-btn ${params.gate === gt.id ? "is-coral" : ""}`}
                onClick={() => onChange({ ...params, gate: gt.id })}
              >
                {gt.label}
              </button>
            ))}
          </div>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="HALAT"
              value={params.halation}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.42}
              size={42}
              display={`${Math.round(params.halation * 100)}%`}
              onChange={(halation) => onChange({ ...params, halation })}
            />
            <RotaryKnob
              accent="coral"
              label="GRAIN"
              value={params.grain}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.34}
              size={42}
              display={`${Math.round(params.grain * 100)}%`}
              onChange={(grain) => onChange({ ...params, grain })}
            />
            <RotaryKnob
              accent="coral"
              label="WEAVE"
              value={params.gateWeave}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.2}
              size={42}
              display={`${Math.round(params.gateWeave * 100)}%`}
              onChange={(gateWeave) => onChange({ ...params, gateWeave })}
            />
            <RotaryKnob
              accent="coral"
              label="SPLIT"
              value={splitBalance}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0}
              size={42}
              display={`${Math.round(splitBalance * 100)}%`}
              onChange={(nextSplit) =>
                onChange({
                  ...params,
                  splitBalance: nextSplit,
                  shadowTint: params.shadowTint ?? shadowTint,
                  highlightTint: params.highlightTint ?? highlightTint,
                })
              }
            />
          </div>
          <div className="rk-seg-row">
            <label className="rk-inline-color" title="Split-tone shadows">
              <span>SHAD</span>
              <input
                type="color"
                className="rk-color-well"
                value={rgbToHex(shadowTint)}
                onChange={(e) => {
                  const rgb = hexToRgb(e.target.value);
                  if (rgb) {
                    onChange({
                      ...params,
                      shadowTint: rgb,
                      splitBalance: splitBalance > 0.01 ? splitBalance : 0.35,
                    });
                  }
                }}
              />
            </label>
            <label className="rk-inline-color" title="Split-tone highlights">
              <span>HIGH</span>
              <input
                type="color"
                className="rk-color-well"
                value={rgbToHex(highlightTint)}
                onChange={(e) => {
                  const rgb = hexToRgb(e.target.value);
                  if (rgb) {
                    onChange({
                      ...params,
                      highlightTint: rgb,
                      splitBalance: splitBalance > 0.01 ? splitBalance : 0.35,
                    });
                  }
                }}
              />
            </label>
            {onLoadCubeLut && (
              <button
                className={`rk-chip-btn ${params.lutCube ? "is-on" : ""}`}
                onClick={() => {
                  void onLoadCubeLut().then((res) => {
                    if (res) {
                      onChange({
                        ...params,
                        lutName: res.name,
                        lutCube: res.cube,
                      });
                    }
                  });
                }}
                title="Import external .cube 3D LUT file"
              >
                <Upload size={10} /> {params.lutName ? params.lutName.slice(0, 10) : ".CUBE"}
              </button>
            )}
            {params.lutCube && (
              <button
                className="rk-icon-btn"
                onClick={() =>
                  onChange({ ...params, lutName: null, lutCube: null })
                }
                title="Clear loaded .cube 3D LUT"
              >
                <X size={10} />
              </button>
            )}
          </div>
        </>
      );
    }

    case "anamorphic_lens": {
      const flareTints: { id: AnamorphicFlareTint; label: string }[] = [
        { id: "cobalt_blue", label: "COBALT" },
        { id: "warm_amber", label: "AMBER" },
        { id: "natural", label: "NAT" },
      ];
      return (
        <>
          <div className="rk-seg-row">
            {flareTints.map((ft) => (
              <button
                key={ft.id}
                className={`rk-seg-btn ${params.flareTint === ft.id ? "is-coral" : ""}`}
                onClick={() => onChange({ ...params, flareTint: ft.id })}
              >
                {ft.label}
              </button>
            ))}
          </div>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="FLARE"
              value={params.flareIntensity}
              min={0}
              max={1.5}
              step={0.02}
              defaultValue={0.62}
              size={42}
              display={`${Math.round(params.flareIntensity * 100)}%`}
              onChange={(flareIntensity) => onChange({ ...params, flareIntensity })}
            />
            <RotaryKnob
              accent="coral"
              label="THRESH"
              value={params.flareThreshold}
              min={0.2}
              max={0.98}
              step={0.02}
              defaultValue={0.7}
              size={42}
              display={`${Math.round(params.flareThreshold * 100)}%`}
              onChange={(flareThreshold) => onChange({ ...params, flareThreshold })}
            />
            <RotaryKnob
              accent="coral"
              label="MIST"
              value={params.proMist}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.35}
              size={42}
              display={`${Math.round(params.proMist * 100)}%`}
              onChange={(proMist) => onChange({ ...params, proMist })}
            />
          </div>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="TILT"
              value={params.tiltShift}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.25}
              size={42}
              display={`${Math.round(params.tiltShift * 100)}%`}
              onChange={(tiltShift) => onChange({ ...params, tiltShift })}
            />
            <RotaryKnob
              accent="coral"
              label="FOCUS"
              value={params.focusY}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.5}
              size={42}
              display={`${Math.round(params.focusY * 100)}%`}
              onChange={(focusY) => onChange({ ...params, focusY })}
            />
            <RotaryKnob
              accent="coral"
              label="IRIS"
              value={params.irisOpen}
              min={0}
              max={1}
              step={0.02}
              defaultValue={1.0}
              size={42}
              display={`${Math.round(params.irisOpen * 100)}%`}
              onChange={(irisOpen) => onChange({ ...params, irisOpen })}
            />
          </div>
        </>
      );
    }

    case "noir_atmosphere": {
      const noirModes: { id: NoirAtmosphereMode; label: string }[] = [
        { id: "venetian_blinds", label: "BLINDS" },
        { id: "searchlight", label: "BEAM" },
        { id: "light_pillars", label: "PILLAR" },
        { id: "rain_lens", label: "RAIN" },
        { id: "light_leak", label: "LEAK" },
      ];
      return (
        <>
          <div className="rk-seg-row">
            {noirModes.map((nm) => (
              <button
                key={nm.id}
                className={`rk-seg-btn ${params.mode === nm.id ? "is-coral" : ""}`}
                onClick={() => onChange({ ...params, mode: nm.id })}
              >
                {nm.label}
              </button>
            ))}
          </div>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="AMT"
              value={params.intensity}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.65}
              size={42}
              display={`${Math.round(params.intensity * 100)}%`}
              onChange={(intensity) => onChange({ ...params, intensity })}
            />
            <RotaryKnob
              accent="coral"
              label="SCALE"
              value={params.scale}
              min={0.3}
              max={3.0}
              step={0.05}
              defaultValue={1.0}
              size={42}
              display={`${params.scale.toFixed(2)}×`}
              onChange={(scale) => onChange({ ...params, scale })}
            />
            <RotaryKnob
              accent="coral"
              label="ANGLE"
              value={params.angle}
              min={0}
              max={180}
              step={2}
              defaultValue={18}
              size={42}
              display={`${Math.round(params.angle)}°`}
              onChange={(angle) => onChange({ ...params, angle })}
            />
          </div>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="WARM"
              value={params.warmth}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.42}
              size={42}
              display={`${Math.round(params.warmth * 100)}%`}
              onChange={(warmth) => onChange({ ...params, warmth })}
            />
            <RotaryKnob
              accent="coral"
              label="SPEED"
              value={params.speed}
              min={0}
              max={4}
              step={0.25}
              defaultValue={1.0}
              size={42}
              display={`${params.speed.toFixed(2)}×`}
              onChange={(speed) => onChange({ ...params, speed })}
            />
            <RotaryKnob
              accent="coral"
              label="SEED"
              value={params.seed}
              min={1}
              max={999}
              step={1}
              defaultValue={42}
              size={42}
              display={`#${Math.round(params.seed)}`}
              onChange={(seed) => onChange({ ...params, seed: Math.round(seed) })}
            />
          </div>
        </>
      );
    }

    case "heat_fracture": {
      const heatModes: { id: HeatFractureMode; label: string }[] = [
        { id: "schlieren_haze", label: "MIRAGE" },
        { id: "shattered_glass", label: "GLASS" },
        { id: "kintsugi_gold", label: "KINTSUGI" },
      ];
      return (
        <>
          <div className="rk-seg-row">
            {heatModes.map((hm) => (
              <button
                key={hm.id}
                className={`rk-seg-btn ${params.mode === hm.id ? "is-coral" : ""}`}
                onClick={() => onChange({ ...params, mode: hm.id })}
              >
                {hm.label}
              </button>
            ))}
          </div>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="AMT"
              value={params.amount}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.55}
              size={42}
              display={`${Math.round(params.amount * 100)}%`}
              onChange={(amount) => onChange({ ...params, amount })}
            />
            <RotaryKnob
              accent="coral"
              label="SCALE"
              value={params.scale}
              min={0.3}
              max={3.0}
              step={0.05}
              defaultValue={1.0}
              size={42}
              display={`${params.scale.toFixed(2)}×`}
              onChange={(scale) => onChange({ ...params, scale })}
            />
            <RotaryKnob
              accent="coral"
              label="SPEED"
              value={params.speed}
              min={0}
              max={4}
              step={0.25}
              defaultValue={1.0}
              size={42}
              display={`${params.speed.toFixed(2)}×`}
              onChange={(speed) => onChange({ ...params, speed })}
            />
            <RotaryKnob
              accent="coral"
              label="SEED"
              value={params.seed}
              min={1}
              max={999}
              step={1}
              defaultValue={42}
              size={42}
              display={`#${Math.round(params.seed)}`}
              onChange={(seed) => onChange({ ...params, seed: Math.round(seed) })}
            />
          </div>
        </>
      );
    }

    case "display_optics": {
      const displayModes: { id: DisplayOpticsMode; label: string }[] = [
        { id: "fiber_optic", label: "FIBER" },
        { id: "trinitron_grille", label: "TRINI" },
        { id: "oled_pentile", label: "OLED" },
        { id: "e_ink_stipple", label: "E-INK" },
        { id: "dichroic_glass", label: "DICHRO" },
      ];
      return (
        <>
          <div className="rk-seg-row">
            {displayModes.map((dm) => (
              <button
                key={dm.id}
                className={`rk-seg-btn ${params.mode === dm.id ? "is-coral" : ""}`}
                onClick={() => onChange({ ...params, mode: dm.id })}
              >
                {dm.label}
              </button>
            ))}
          </div>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="PITCH"
              value={params.pitch}
              min={4}
              max={32}
              step={0.5}
              defaultValue={11}
              size={44}
              display={`${params.pitch.toFixed(1)}px`}
              onChange={(pitch) => onChange({ ...params, pitch })}
            />
            <RotaryKnob
              accent="coral"
              label="AMT"
              value={params.intensity}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.72}
              size={44}
              display={`${Math.round(params.intensity * 100)}%`}
              onChange={(intensity) => onChange({ ...params, intensity })}
            />
            <RotaryKnob
              accent="coral"
              label="ANGLE"
              value={params.angle}
              min={0}
              max={180}
              step={2}
              defaultValue={24}
              size={44}
              display={`${Math.round(params.angle)}°`}
              onChange={(angle) => onChange({ ...params, angle })}
            />
          </div>
        </>
      );
    }

    case "water_caustics":
      return (
        <div className="rk-knob-row">
          <RotaryKnob accent="coral" label="AMT" value={params.intensity} min={0} max={1} step={0.02} defaultValue={0.68} size={44} display={`${Math.round(params.intensity * 100)}%`} onChange={(intensity) => onChange({ ...params, intensity })} />
          <RotaryKnob accent="coral" label="SCALE" value={params.scale} min={0.3} max={3} step={0.05} defaultValue={1} size={44} display={`${params.scale.toFixed(2)}×`} onChange={(scale) => onChange({ ...params, scale })} />
          <RotaryKnob accent="coral" label="PRISM" value={params.chromatic} min={0} max={1} step={0.02} defaultValue={0.45} size={44} display={`${Math.round(params.chromatic * 100)}%`} onChange={(chromatic) => onChange({ ...params, chromatic })} />
          <RotaryKnob accent="coral" label="SPEED" value={params.speed} min={0} max={4} step={0.25} defaultValue={1} size={44} display={`${params.speed.toFixed(1)}×`} onChange={(speed) => onChange({ ...params, speed })} />
        </div>
      );

    case "liquid_chrome":
      return (
        <div className="rk-knob-row">
          <RotaryKnob accent="coral" label="AMT" value={params.amount} min={0} max={1} step={0.02} defaultValue={0.72} size={44} display={`${Math.round(params.amount * 100)}%`} onChange={(amount) => onChange({ ...params, amount })} />
          <RotaryKnob accent="coral" label="SCALE" value={params.scale} min={0.3} max={3} step={0.05} defaultValue={1} size={44} display={`${params.scale.toFixed(2)}×`} onChange={(scale) => onChange({ ...params, scale })} />
          <RotaryKnob accent="coral" label="SPEC" value={params.specular} min={0} max={1.5} step={0.05} defaultValue={0.85} size={44} display={`${Math.round(params.specular * 100)}%`} onChange={(specular) => onChange({ ...params, specular })} />
          <RotaryKnob accent="coral" label="SPEED" value={params.speed} min={0} max={4} step={0.25} defaultValue={1} size={44} display={`${params.speed.toFixed(1)}×`} onChange={(speed) => onChange({ ...params, speed })} />
        </div>
      );

    case "topographic_isolines":
      return (
        <div className="rk-knob-row">
          <RotaryKnob accent="coral" label="BANDS" value={params.levels} min={4} max={32} step={1} defaultValue={12} size={44} display={`${Math.round(params.levels)}`} onChange={(levels) => onChange({ ...params, levels: Math.round(levels) })} />
          <RotaryKnob accent="coral" label="WIDTH" value={params.lineWidth} min={0.4} max={3.5} step={0.05} defaultValue={1.25} size={44} display={`${params.lineWidth.toFixed(2)}`} onChange={(lineWidth) => onChange({ ...params, lineWidth })} />
          <RotaryKnob accent="coral" label="WARP" value={params.elevationWarp} min={0} max={1} step={0.02} defaultValue={0.35} size={44} display={`${Math.round(params.elevationWarp * 100)}%`} onChange={(elevationWarp) => onChange({ ...params, elevationWarp })} />
          <RotaryKnob accent="coral" label="SPEED" value={params.speed} min={0} max={4} step={0.25} defaultValue={1} size={44} display={`${params.speed.toFixed(1)}×`} onChange={(speed) => onChange({ ...params, speed })} />
        </div>
      );

    case "domain_warped_smoke":
      return (
        <div className="rk-knob-row">
          <RotaryKnob accent="coral" label="DENS" value={params.density} min={0} max={1} step={0.02} defaultValue={0.55} size={44} display={`${Math.round(params.density * 100)}%`} onChange={(density) => onChange({ ...params, density })} />
          <RotaryKnob accent="coral" label="SCALE" value={params.scale} min={0.3} max={3} step={0.05} defaultValue={1} size={44} display={`${params.scale.toFixed(2)}×`} onChange={(scale) => onChange({ ...params, scale })} />
          <RotaryKnob accent="coral" label="SWIRL" value={params.turbulence} min={0} max={1} step={0.02} defaultValue={0.55} size={44} display={`${Math.round(params.turbulence * 100)}%`} onChange={(turbulence) => onChange({ ...params, turbulence })} />
          <RotaryKnob accent="coral" label="SPEED" value={params.speed} min={0} max={4} step={0.25} defaultValue={1} size={44} display={`${params.speed.toFixed(1)}×`} onChange={(speed) => onChange({ ...params, speed })} />
        </div>
      );

    case "crumpled_paper":
      return (
        <div className="rk-knob-row">
          <RotaryKnob accent="coral" label="DEPTH" value={params.depth} min={0} max={1} step={0.02} defaultValue={0.62} size={44} display={`${Math.round(params.depth * 100)}%`} onChange={(depth) => onChange({ ...params, depth })} />
          <RotaryKnob accent="coral" label="SCALE" value={params.scale} min={0.3} max={3} step={0.05} defaultValue={1} size={44} display={`${params.scale.toFixed(2)}×`} onChange={(scale) => onChange({ ...params, scale })} />
          <RotaryKnob accent="coral" label="LIGHT" value={params.lightAngle} min={0} max={360} step={5} defaultValue={315} size={44} display={`${Math.round(params.lightAngle)}°`} onChange={(lightAngle) => onChange({ ...params, lightAngle })} />
          <RotaryKnob accent="coral" label="SHEEN" value={params.sheen} min={0} max={1} step={0.02} defaultValue={0.45} size={44} display={`${Math.round(params.sheen * 100)}%`} onChange={(sheen) => onChange({ ...params, sheen })} />
        </div>
      );

    case "dithered_posterize":
      return (
        <div className="rk-knob-row">
          <RotaryKnob accent="coral" label="LEVELS" value={params.levels} min={2} max={16} step={1} defaultValue={6} size={44} display={`${Math.round(params.levels)}`} onChange={(levels) => onChange({ ...params, levels: Math.round(levels) })} />
          <RotaryKnob accent="coral" label="DITHER" value={params.ditherStrength} min={0} max={1} step={0.02} defaultValue={0.65} size={44} display={`${Math.round(params.ditherStrength * 100)}%`} onChange={(ditherStrength) => onChange({ ...params, ditherStrength })} />
          <RotaryKnob accent="coral" label="EDGE" value={params.contourBias} min={0} max={1} step={0.02} defaultValue={0.25} size={44} display={`${Math.round(params.contourBias * 100)}%`} onChange={(contourBias) => onChange({ ...params, contourBias })} />
          <RotaryKnob accent="coral" label="MIX" value={params.mix} min={0} max={1} step={0.02} defaultValue={1} size={44} display={`${Math.round(params.mix * 100)}%`} onChange={(mix) => onChange({ ...params, mix })} />
        </div>
      );

    case "scan_processor":
      return (
        <>
          <div className="rk-seg-row">
            {(
              [
                { id: "horizontal", label: "HORIZ" },
                { id: "vertical", label: "VERT" },
              ] as { id: ScanAxis; label: string }[]
            ).map((a) => (
              <button key={a.id} className={`rk-seg-btn ${params.axis === a.id ? "is-coral" : ""}`} onClick={() => onChange({ ...params, axis: a.id })}>
                {a.label}
              </button>
            ))}
            {(
              [
                { id: "phosphor_cyan", label: "CYAN" },
                { id: "source", label: "SRC" },
                { id: "palette_ramp", label: "PAL" },
              ] as { id: ScanColorMode; label: string }[]
            ).map((cm) => (
              <button key={cm.id} className={`rk-seg-btn ${params.colorMode === cm.id ? "is-coral" : ""}`} onClick={() => onChange({ ...params, colorMode: cm.id })}>
                {cm.label}
              </button>
            ))}
          </div>
          <div className="rk-knob-row">
            <RotaryKnob accent="coral" label="LINES" value={params.lines} min={24} max={240} step={4} defaultValue={96} size={42} display={`${Math.round(params.lines)}`} onChange={(lines) => onChange({ ...params, lines: Math.round(lines) })} />
            <RotaryKnob accent="coral" label="ELEV" value={params.elevation} min={0} max={2} step={0.04} defaultValue={0.78} size={42} display={`${params.elevation.toFixed(2)}`} onChange={(elevation) => onChange({ ...params, elevation })} />
            <RotaryKnob accent="coral" label="TILT X" value={params.tiltX} min={-45} max={45} step={1} defaultValue={0} size={42} display={`${Math.round(params.tiltX)}°`} onChange={(tiltX) => onChange({ ...params, tiltX })} />
            <RotaryKnob accent="coral" label="TILT Y" value={params.tiltY} min={-45} max={45} step={1} defaultValue={14} size={42} display={`${Math.round(params.tiltY)}°`} onChange={(tiltY) => onChange({ ...params, tiltY })} />
          </div>
          <div className="rk-knob-row">
            <RotaryKnob accent="coral" label="WIDTH" value={params.lineWidth} min={0.5} max={4} step={0.05} defaultValue={1.35} size={42} display={`${params.lineWidth.toFixed(1)}`} onChange={(lineWidth) => onChange({ ...params, lineWidth })} />
            <RotaryKnob accent="coral" label="GLOW" value={params.beamGlow} min={0} max={2} step={0.05} defaultValue={0.9} size={42} display={`${Math.round(params.beamGlow * 100)}%`} onChange={(beamGlow) => onChange({ ...params, beamGlow })} />
            <RotaryKnob accent="coral" label="OCCL" value={params.occlusion} min={0} max={1} step={0.02} defaultValue={0.75} size={42} display={`${Math.round(params.occlusion * 100)}%`} onChange={(occlusion) => onChange({ ...params, occlusion })} />
            <RotaryKnob accent="coral" label="BG" value={params.bgDim} min={0} max={1} step={0.02} defaultValue={0.05} size={42} display={`${Math.round(params.bgDim * 100)}%`} onChange={(bgDim) => onChange({ ...params, bgDim })} />
          </div>
        </>
      );

    case "crt_monitor":
      return (
        <>
          <div className="rk-knob-row">
            <RotaryKnob accent="coral" label="BULGE" value={params.bulge} min={0} max={1} step={0.02} defaultValue={0.28} size={42} display={`${Math.round(params.bulge * 100)}%`} onChange={(bulge) => onChange({ ...params, bulge })} />
            <RotaryKnob accent="coral" label="TILT X" value={params.tiltX} min={-25} max={25} step={1} defaultValue={0} size={42} display={`${Math.round(params.tiltX)}°`} onChange={(tiltX) => onChange({ ...params, tiltX })} />
            <RotaryKnob accent="coral" label="TILT Y" value={params.tiltY} min={-25} max={25} step={1} defaultValue={0} size={42} display={`${Math.round(params.tiltY)}°`} onChange={(tiltY) => onChange({ ...params, tiltY })} />
            <RotaryKnob accent="coral" label="SIZE" value={params.screenSize} min={0.65} max={1} step={0.01} defaultValue={0.94} size={42} display={`${Math.round(params.screenSize * 100)}%`} onChange={(screenSize) => onChange({ ...params, screenSize })} />
          </div>
          <div className="rk-knob-row">
            <RotaryKnob accent="coral" label="PHOSPH" value={params.phosphor} min={0} max={1} step={0.02} defaultValue={0.58} size={42} display={`${Math.round(params.phosphor * 100)}%`} onChange={(phosphor) => onChange({ ...params, phosphor })} />
            <RotaryKnob accent="coral" label="FRINGE" value={params.colourFringe} min={0} max={1} step={0.02} defaultValue={0.35} size={42} display={`${Math.round(params.colourFringe * 100)}%`} onChange={(colourFringe) => onChange({ ...params, colourFringe })} />
            <RotaryKnob accent="coral" label="LINES" value={params.scanlineCount} min={110} max={540} step={10} defaultValue={270} size={42} display={`${Math.round(params.scanlineCount)}`} onChange={(scanlineCount) => onChange({ ...params, scanlineCount: Math.round(scanlineCount) })} />
            <RotaryKnob accent="coral" label="HUM" value={params.rollBar} min={0} max={1} step={0.02} defaultValue={0.3} size={42} display={`${Math.round(params.rollBar * 100)}%`} onChange={(rollBar) => onChange({ ...params, rollBar })} />
          </div>
        </>
      );

    case "analog_studio_chain":
      return (
        <>
          <div className="rk-seg-row">
            <button
              className={`rk-seg-btn ${params.syncPalette ? "is-coral" : ""}`}
              onClick={() => onChange({ ...params, syncPalette: !params.syncPalette })}
            >
              {params.syncPalette ? "SYNC PALETTE: ON" : "STUDIO BROADCAST TONES"}
            </button>
          </div>
          <div className="rk-knob-row">
            <RotaryKnob accent="coral" label="TUBE LT" value={params.tubeLight} min={0.2} max={3} step={0.05} defaultValue={1.5} size={42} display={`${params.tubeLight.toFixed(1)}×`} onChange={(tubeLight) => onChange({ ...params, tubeLight })} />
            <RotaryKnob accent="coral" label="LAG" value={params.tubeLag} min={0} max={0.95} step={0.02} defaultValue={0.62} size={42} display={`${Math.round(params.tubeLag * 100)}%`} onChange={(tubeLag) => onChange({ ...params, tubeLag })} />
            <RotaryKnob accent="coral" label="EDGE" value={params.delayOutline} min={0} max={1} step={0.02} defaultValue={0.45} size={42} display={`${Math.round(params.delayOutline * 100)}%`} onChange={(delayOutline) => onChange({ ...params, delayOutline })} />
            <RotaryKnob accent="coral" label="COLOUR" value={params.colourizer} min={0} max={1} step={0.02} defaultValue={0.75} size={42} display={`${Math.round(params.colourizer * 100)}%`} onChange={(colourizer) => onChange({ ...params, colourizer })} />
          </div>
          <div className="rk-knob-row">
            <RotaryKnob accent="coral" label="COPIES" value={params.tapeCopies} min={0} max={8} step={1} defaultValue={4} size={42} display={`${Math.round(params.tapeCopies)}x`} onChange={(tapeCopies) => onChange({ ...params, tapeCopies: Math.round(tapeCopies) })} />
            <RotaryKnob accent="coral" label="COMETS" value={params.carrierComets} min={0} max={1} step={0.02} defaultValue={0.65} size={42} display={`${Math.round(params.carrierComets * 100)}%`} onChange={(carrierComets) => onChange({ ...params, carrierComets })} />
            <RotaryKnob accent="coral" label="LINES" value={params.tubeLines} min={80} max={360} step={10} defaultValue={110} size={42} display={`${Math.round(params.tubeLines)}`} onChange={(tubeLines) => onChange({ ...params, tubeLines: Math.round(tubeLines) })} />
            <RotaryKnob accent="coral" label="EXPOS" value={params.refilmExposure} min={1} max={24} step={0.5} defaultValue={6} size={42} display={`${params.refilmExposure.toFixed(1)}`} onChange={(refilmExposure) => onChange({ ...params, refilmExposure })} />
            <RotaryKnob accent="coral" label="BOKEH" value={params.lensAperture} min={0} max={1} step={0.02} defaultValue={0.35} size={42} display={`${Math.round(params.lensAperture * 100)}%`} onChange={(lensAperture) => onChange({ ...params, lensAperture })} />
          </div>
        </>
      );

    case "signal_faults": {
      const faultModes: { id: SignalFaultMode; label: string }[] = [
        { id: "degauss", label: "DEGAUSS" },
        { id: "switch_on", label: "SWITCH" },
        { id: "vertical_hold_roll", label: "V-HOLD" },
        { id: "horizontal_hold_slip", label: "H-SLIP" },
        { id: "rf_ghost", label: "GHOST" },
        { id: "colour_lock_bands", label: "BANDS" },
        { id: "picture_wall", label: "WALL" },
      ];
      return (
        <>
          <div className="rk-seg-row is-wrap">
            {faultModes.map((fm) => (
              <button key={fm.id} className={`rk-seg-btn ${params.mode === fm.id ? "is-coral" : ""}`} onClick={() => onChange({ ...params, mode: fm.id })}>
                {fm.label}
              </button>
            ))}
          </div>
          <div className="rk-knob-row">
            <RotaryKnob accent="coral" label="AMT" value={params.amount} min={0} max={1} step={0.02} defaultValue={0.65} size={42} display={`${Math.round(params.amount * 100)}%`} onChange={(amount) => onChange({ ...params, amount })} />
            <RotaryKnob accent="coral" label="SCALE" value={params.scale} min={0.1} max={4} step={0.05} defaultValue={1} size={42} display={`${params.scale.toFixed(2)}×`} onChange={(scale) => onChange({ ...params, scale })} />
            <RotaryKnob accent="coral" label="ANGLE" value={params.angle} min={-180} max={180} step={5} defaultValue={0} size={42} display={`${Math.round(params.angle)}°`} onChange={(angle) => onChange({ ...params, angle })} />
            <RotaryKnob accent="coral" label="SPEED" value={params.speed} min={0} max={4} step={0.25} defaultValue={1} size={42} display={`${params.speed.toFixed(1)}×`} onChange={(speed) => onChange({ ...params, speed })} />
          </div>
        </>
      );
    }

    case "oil_slick": {
      return (
        <>
          <div className="rk-seg-row">
            <button
              className="rk-seg-btn"
              onClick={() =>
                onChange({ ...params, seed: (Math.round(params.seed) % 999) + 1 })
              }
              title="Cycle procedural flow seed"
            >
              <Dices size={10} />
              SEED #{Math.round(params.seed)}
            </button>
          </div>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="THK"
              value={params.thickness}
              min={0.2}
              max={3.0}
              step={0.05}
              defaultValue={1.0}
              size={42}
              display={`${params.thickness.toFixed(2)}`}
              onChange={(thickness) => onChange({ ...params, thickness })}
            />
            <RotaryKnob
              accent="coral"
              label="SWIRL"
              value={params.swirl}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.65}
              size={42}
              display={`${Math.round(params.swirl * 100)}%`}
              onChange={(swirl) => onChange({ ...params, swirl })}
            />
            <RotaryKnob
              accent="coral"
              label="SCALE"
              value={params.scale}
              min={0.3}
              max={3.0}
              step={0.05}
              defaultValue={1.0}
              size={42}
              display={`${params.scale.toFixed(2)}×`}
              onChange={(scale) => onChange({ ...params, scale })}
            />
            <RotaryKnob
              accent="coral"
              label="IRID"
              value={params.iridescence}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.85}
              size={42}
              display={`${Math.round(params.iridescence * 100)}%`}
              onChange={(iridescence) => onChange({ ...params, iridescence })}
            />
            <RotaryKnob
              accent="coral"
              label="EDGE"
              value={params.edgeFlow}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.55}
              size={42}
              display={`${Math.round(params.edgeFlow * 100)}%`}
              onChange={(edgeFlow) => onChange({ ...params, edgeFlow })}
            />
            <RotaryKnob
              accent="coral"
              label="WET"
              value={params.wetContrast}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.45}
              size={42}
              display={`${Math.round(params.wetContrast * 100)}%`}
              onChange={(wetContrast) => onChange({ ...params, wetContrast })}
            />
            <RotaryKnob
              accent="coral"
              label="SPD"
              value={params.speed}
              min={0}
              max={4}
              step={0.25}
              defaultValue={1.0}
              size={42}
              display={`${params.speed.toFixed(2)}×`}
              onChange={(speed) => onChange({ ...params, speed })}
            />
          </div>
        </>
      );
    }

    case "engine_layer":
      return (
        <EngineLayerCardBody
          params={params}
          baseConfig={baseConfig}
          algorithms={algorithms}
          asciiCharsets={asciiCharsets}
          onChange={onChange}
        />
      );

    case "ascii_overlay": {
      const quickCharsets: { id: string; label: string }[] = [
        { id: "classic_code", label: "CODE" },
        { id: "braille_8", label: "BRAIL" },
        { id: "num_hex", label: "HEX" },
        { id: "script_runes", label: "RUNES" },
        { id: "geo_stars", label: "STARS" },
        { id: "shade_blocks", label: "SHADE" },
      ];
      return (
        <>
          <div className="rk-seg-row">
            {quickCharsets.map((cs) => (
              <button
                key={cs.id}
                className={`rk-seg-btn ${params.charsetId === cs.id ? "is-coral" : ""}`}
                onClick={() => onChange({ ...params, charsetId: cs.id })}
              >
                {cs.label}
              </button>
            ))}
          </div>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="CELL"
              value={params.cellSize}
              min={6}
              max={32}
              step={1}
              defaultValue={12}
              size={44}
              display={`${params.cellSize}px`}
              onChange={(cellSize) => onChange({ ...params, cellSize: Math.round(cellSize) })}
            />
            <RotaryKnob
              accent="coral"
              label="OPAC"
              value={params.opacity}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.85}
              size={44}
              display={`${Math.round(params.opacity * 100)}%`}
              onChange={(opacity) => onChange({ ...params, opacity })}
            />
            <RotaryKnob
              accent="coral"
              label="MIN L"
              value={params.minLum}
              min={0}
              max={0.9}
              step={0.02}
              defaultValue={0.08}
              size={44}
              display={`${Math.round(params.minLum * 100)}%`}
              onChange={(minLum) => onChange({ ...params, minLum })}
            />
            <RotaryKnob
              accent="coral"
              label="MAX L"
              value={params.maxLum}
              min={0.1}
              max={1}
              step={0.02}
              defaultValue={0.96}
              size={44}
              display={`${Math.round(params.maxLum * 100)}%`}
              onChange={(maxLum) => onChange({ ...params, maxLum })}
            />
            <RotaryKnob
              accent="coral"
              label="SPEED"
              value={params.speed}
              min={0}
              max={4}
              step={0.25}
              defaultValue={1}
              size={44}
              display={`${params.speed.toFixed(1)}×`}
              onChange={(speed) => onChange({ ...params, speed })}
            />
          </div>
          <div className="rk-seg-row">
            <button
              className={`rk-seg-btn ${params.tint ? "is-coral" : ""}`}
              onClick={() =>
                onChange({ ...params, tint: params.tint ? null : [120, 255, 165] })
              }
            >
              INK: {params.tint ? rgbToHex(params.tint).toUpperCase() : "INHERIT"}
            </button>
            {params.tint && (
              <input
                type="color"
                className="rk-color-well"
                value={rgbToHex(params.tint)}
                onChange={(e) => {
                  const rgb = hexToRgb(e.target.value);
                  if (rgb) onChange({ ...params, tint: rgb });
                }}
              />
            )}
          </div>
        </>
      );
    }

    case "darkroom_print": {
      const processes: { id: DarkroomProcess; label: string }[] = [
        { id: "cyanotype", label: "CYANO" },
        { id: "lith_print", label: "LITH" },
        { id: "gum_bichromate", label: "GUM" },
        { id: "sepia_tone", label: "SEPIA" },
        { id: "selenium_tone", label: "SELEN" },
      ];
      return (
        <>
          <div className="rk-seg-row">
            {processes.map((dp) => (
              <button
                key={dp.id}
                className={`rk-seg-btn ${params.process === dp.id ? "is-coral" : ""}`}
                onClick={() => onChange({ ...params, process: dp.id })}
              >
                {dp.label}
              </button>
            ))}
          </div>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="EXP"
              value={params.exposure}
              min={-1}
              max={1}
              step={0.02}
              defaultValue={0}
              size={42}
              display={`${params.exposure >= 0 ? "+" : ""}${params.exposure.toFixed(2)}`}
              onChange={(exposure) => onChange({ ...params, exposure })}
            />
            <RotaryKnob
              accent="coral"
              label="CONT"
              value={params.contrast}
              min={-0.5}
              max={1}
              step={0.02}
              defaultValue={0.25}
              size={42}
              display={`${params.contrast >= 0 ? "+" : ""}${Math.round(params.contrast * 100)}%`}
              onChange={(contrast) => onChange({ ...params, contrast })}
            />
            <RotaryKnob
              accent="coral"
              label="CHEM"
              value={params.chemistry}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.55}
              size={42}
              display={`${Math.round(params.chemistry * 100)}%`}
              onChange={(chemistry) => onChange({ ...params, chemistry })}
            />
          </div>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="TOOTH"
              value={params.paperTooth}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.45}
              size={42}
              display={`${Math.round(params.paperTooth * 100)}%`}
              onChange={(paperTooth) => onChange({ ...params, paperTooth })}
            />
            <RotaryKnob
              accent="coral"
              label="WARM"
              value={params.warmth}
              min={-1}
              max={1}
              step={0.02}
              defaultValue={0}
              size={42}
              display={`${params.warmth >= 0 ? "+" : ""}${Math.round(params.warmth * 100)}%`}
              onChange={(warmth) => onChange({ ...params, warmth })}
            />
            <RotaryKnob
              accent="coral"
              label="SEED"
              value={params.seed}
              min={1}
              max={999}
              step={1}
              defaultValue={42}
              size={42}
              display={`#${Math.round(params.seed)}`}
              onChange={(seed) => onChange({ ...params, seed: Math.round(seed) })}
            />
          </div>
        </>
      );
    }

    case "vignette": {
      return (
        <>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="AMT"
              value={params.amount}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.55}
              size={44}
              display={`${Math.round(params.amount * 100)}%`}
              onChange={(amount) => onChange({ ...params, amount })}
            />
            <RotaryKnob
              accent="coral"
              label="MID"
              value={params.midpoint}
              min={0.1}
              max={0.95}
              step={0.01}
              defaultValue={0.52}
              size={44}
              display={`${Math.round(params.midpoint * 100)}%`}
              onChange={(midpoint) => onChange({ ...params, midpoint })}
            />
            <RotaryKnob
              accent="coral"
              label="RND"
              value={params.roundness}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.35}
              size={44}
              display={`${Math.round(params.roundness * 100)}%`}
              onChange={(roundness) => onChange({ ...params, roundness })}
            />
            <RotaryKnob
              accent="coral"
              label="FTHR"
              value={params.feather}
              min={0.05}
              max={1}
              step={0.02}
              defaultValue={0.45}
              size={44}
              display={`${Math.round(params.feather * 100)}%`}
              onChange={(feather) => onChange({ ...params, feather })}
            />
          </div>
          <div className="rk-seg-row">
            <button
              className={`rk-seg-btn ${!params.color ? "is-coral" : ""}`}
              onClick={() => onChange({ ...params, color: null })}
            >
              BLACK
            </button>
            <button
              className={`rk-seg-btn ${params.color ? "is-coral" : ""}`}
              onClick={() =>
                onChange({ ...params, color: params.color ?? [24, 16, 36] })
              }
            >
              TINT
            </button>
            {params.color && (
              <input
                type="color"
                className="rk-color-well"
                value={rgbToHex(params.color)}
                onChange={(e) => {
                  const rgb = hexToRgb(e.target.value);
                  if (rgb) onChange({ ...params, color: rgb });
                }}
              />
            )}
          </div>
        </>
      );
    }

    case "lens_distortion": {
      return (
        <div className="rk-knob-row">
          <RotaryKnob
            accent="coral"
            label="DIST"
            value={params.strength}
            min={-1}
            max={1}
            step={0.02}
            defaultValue={-0.35}
            size={44}
            display={`${params.strength >= 0 ? "+" : ""}${Math.round(params.strength * 100)}%`}
            onChange={(strength) => onChange({ ...params, strength })}
          />
          <RotaryKnob
            accent="coral"
            label="FISH"
            value={params.fisheye}
            min={0}
            max={1}
            step={0.02}
            defaultValue={0.2}
            size={44}
            display={`${Math.round(params.fisheye * 100)}%`}
            onChange={(fisheye) => onChange({ ...params, fisheye })}
          />
          <RotaryKnob
            accent="coral"
            label="ZOOM"
            value={params.zoom}
            min={0.5}
            max={2}
            step={0.02}
            defaultValue={1.0}
            size={44}
            display={`${params.zoom.toFixed(2)}×`}
            onChange={(zoom) => onChange({ ...params, zoom })}
          />
          <RotaryKnob
            accent="coral"
            label="CA"
            value={params.chromatic}
            min={0}
            max={1}
            step={0.02}
            defaultValue={0.25}
            size={44}
            display={`${Math.round(params.chromatic * 100)}%`}
            onChange={(chromatic) => onChange({ ...params, chromatic })}
          />
        </div>
      );
    }

    case "motion_blur": {
      const blurModes: { id: MotionBlurMode; label: string }[] = [
        { id: "linear", label: "LINEAR" },
        { id: "radial_zoom", label: "ZOOM" },
        { id: "radial_spin", label: "SPIN" },
      ];
      return (
        <>
          <div className="rk-seg-row">
            {blurModes.map((bm) => (
              <button
                key={bm.id}
                className={`rk-seg-btn ${params.mode === bm.id ? "is-coral" : ""}`}
                onClick={() => onChange({ ...params, mode: bm.id })}
              >
                {bm.label}
              </button>
            ))}
          </div>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="AMT"
              value={params.amount}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.45}
              size={42}
              display={`${Math.round(params.amount * 100)}%`}
              onChange={(amount) => onChange({ ...params, amount })}
            />
            <RotaryKnob
              accent="coral"
              label="ANG"
              value={params.angle}
              min={0}
              max={360}
              step={2}
              defaultValue={0}
              size={42}
              display={`${Math.round(params.angle)}°`}
              onChange={(angle) => onChange({ ...params, angle })}
            />
            <RotaryKnob
              accent="coral"
              label="CX"
              value={params.centerX}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.5}
              size={42}
              display={`${Math.round(params.centerX * 100)}%`}
              onChange={(centerX) => onChange({ ...params, centerX })}
            />
            <RotaryKnob
              accent="coral"
              label="CY"
              value={params.centerY}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.5}
              size={42}
              display={`${Math.round(params.centerY * 100)}%`}
              onChange={(centerY) => onChange({ ...params, centerY })}
            />
            <RotaryKnob
              accent="coral"
              label="TAPS"
              value={params.samples}
              min={4}
              max={32}
              step={1}
              defaultValue={14}
              size={42}
              display={`${Math.round(params.samples)}`}
              onChange={(samples) => onChange({ ...params, samples: Math.round(samples) })}
            />
          </div>
        </>
      );
    }

    case "selective_color": {
      return (
        <>
          <div className="rk-seg-row">
            <label className="rk-inline-color" title="Target color to isolate">
              <span>TARGET</span>
              <input
                type="color"
                className="rk-color-well"
                value={rgbToHex(params.targetColor)}
                onChange={(e) => {
                  const rgb = hexToRgb(e.target.value);
                  if (rgb) onChange({ ...params, targetColor: rgb });
                }}
              />
            </label>
            <button
              className={`rk-seg-btn ${params.invert ? "is-coral" : ""}`}
              onClick={() => onChange({ ...params, invert: !params.invert })}
            >
              INVERT
            </button>
          </div>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="TOL"
              value={params.tolerance}
              min={0.03}
              max={0.8}
              step={0.01}
              defaultValue={0.32}
              size={44}
              display={`${Math.round(params.tolerance * 100)}%`}
              onChange={(tolerance) => onChange({ ...params, tolerance })}
            />
            <RotaryKnob
              accent="coral"
              label="SOFT"
              value={params.softness}
              min={0.02}
              max={0.6}
              step={0.01}
              defaultValue={0.18}
              size={44}
              display={`${Math.round(params.softness * 100)}%`}
              onChange={(softness) => onChange({ ...params, softness })}
            />
            <RotaryKnob
              accent="coral"
              label="DESAT"
              value={params.desaturateBg}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.92}
              size={44}
              display={`${Math.round(params.desaturateBg * 100)}%`}
              onChange={(desaturateBg) => onChange({ ...params, desaturateBg })}
            />
            <RotaryKnob
              accent="coral"
              label="BOOST"
              value={params.boostTarget}
              min={-0.5}
              max={1}
              step={0.02}
              defaultValue={0.22}
              size={44}
              display={`${params.boostTarget >= 0 ? "+" : ""}${Math.round(params.boostTarget * 100)}%`}
              onChange={(boostTarget) => onChange({ ...params, boostTarget })}
            />
          </div>
        </>
      );
    }

    case "lichtenberg": {
      const styles: { id: LichtenbergStyle; label: string }[] = [
        { id: "plasma_arc", label: "PLASMA" },
        { id: "wood_burn", label: "BURN" },
        { id: "ink_crack", label: "INK" },
      ];
      const layouts: { id: LichtenbergLayout; label: string }[] = [
        { id: "radial", label: "RADIAL" },
        { id: "bipolar", label: "BIPOLAR" },
        { id: "cascade", label: "CASCADE" },
      ];
      return (
        <>
          <div className="rk-seg-row">
            {styles.map((st) => (
              <button
                key={st.id}
                className={`rk-seg-btn ${params.style === st.id ? "is-coral" : ""}`}
                onClick={() => onChange({ ...params, style: st.id })}
              >
                {st.label}
              </button>
            ))}
          </div>
          <div className="rk-seg-row">
            {layouts.map((ly) => (
              <button
                key={ly.id}
                className={`rk-seg-btn ${params.layout === ly.id ? "is-coral" : ""}`}
                onClick={() => onChange({ ...params, layout: ly.id })}
              >
                {ly.label}
              </button>
            ))}
          </div>
          <div className="rk-seg-row">
            <label className="rk-inline-color" title="Optional arc/burn color override">
              <span>COLOR</span>
              <input
                type="color"
                className="rk-color-well"
                value={rgbToHex(params.color ?? [140, 210, 255])}
                onChange={(e) => {
                  const rgb = hexToRgb(e.target.value);
                  if (rgb) onChange({ ...params, color: rgb });
                }}
              />
            </label>
            {params.color && (
              <button
                className="rk-seg-btn"
                onClick={() => onChange({ ...params, color: null })}
                title="Clear custom arc color"
              >
                CLEAR
              </button>
            )}
            <button
              className="rk-seg-btn"
              onClick={() =>
                onChange({ ...params, seed: (Math.round(params.seed) % 999) + 1 })
              }
              title="Cycle discharge seed"
            >
              <Dices size={10} />
              #{Math.round(params.seed)}
            </button>
          </div>
          <div className="rk-knob-row">
            <RotaryKnob
              accent="coral"
              label="BRANCH"
              value={params.branching}
              min={0.1}
              max={1.0}
              step={0.02}
              defaultValue={0.65}
              size={42}
              display={`${Math.round(params.branching * 100)}%`}
              onChange={(branching) => onChange({ ...params, branching })}
            />
            <RotaryKnob
              accent="coral"
              label="WIDTH"
              value={params.thickness}
              min={0.5}
              max={6.0}
              step={0.1}
              defaultValue={1.8}
              size={42}
              display={`${params.thickness.toFixed(1)}px`}
              onChange={(thickness) => onChange({ ...params, thickness })}
            />
            <RotaryKnob
              accent="coral"
              label="GROWTH"
              value={params.growth}
              min={0.05}
              max={1.0}
              step={0.02}
              defaultValue={1.0}
              size={42}
              display={`${Math.round(params.growth * 100)}%`}
              onChange={(growth) => onChange({ ...params, growth })}
            />
            <RotaryKnob
              accent="coral"
              label="GUIDE"
              value={params.imageGuide}
              min={0}
              max={1}
              step={0.02}
              defaultValue={0.55}
              size={42}
              display={`${Math.round(params.imageGuide * 100)}%`}
              onChange={(imageGuide) => onChange({ ...params, imageGuide })}
            />
            <RotaryKnob
              accent="coral"
              label="GLOW"
              value={params.glow}
              min={0}
              max={1.5}
              step={0.02}
              defaultValue={0.85}
              size={42}
              display={`${Math.round(params.glow * 100)}%`}
              onChange={(glow) => onChange({ ...params, glow })}
            />
            <RotaryKnob
              accent="coral"
              label="SPD"
              value={params.speed}
              min={0}
              max={4}
              step={0.25}
              defaultValue={1.0}
              size={42}
              display={`${params.speed.toFixed(2)}×`}
              onChange={(speed) => onChange({ ...params, speed })}
            />
          </div>
        </>
      );
    }

  }
}

type EngineLayerParams = Extract<EffectParams, { kind: "engine_layer" }>;

function EngineLayerCardBody({
  params,
  baseConfig,
  algorithms,
  asciiCharsets,
  onChange,
}: {
  params: EngineLayerParams;
  baseConfig: PipelineConfig;
  algorithms: AlgorithmDescriptor[];
  asciiCharsets: AsciiCharset[];
  onChange: (next: EffectParams) => void;
}) {
  const [tab, setTab] = useState<"controls" | "blend">("controls");

  const patchSettings = (patch: Partial<EngineLayerSettings>) => {
    onChange({
      ...params,
      settings: { ...(params.settings ?? {}), ...patch },
    });
  };

  const blendLabel =
    params.blend === "normal"
      ? "NORM"
      : params.blend === "screen"
      ? "SCRN"
      : params.blend === "multiply"
      ? "MULT"
      : params.blend === "overlay"
      ? "OVER"
      : params.blend === "difference"
      ? "DIFF"
      : "EXCL";

  const srcShort = params.source === "original" ? "ORIG" : "CHAIN";

  return (
    <>
      <div className="rk-eng-tabs" role="tablist">
        <button
          type="button"
          role="tab"
          aria-selected={tab === "controls"}
          className={`rk-eng-tab ${tab === "controls" ? "is-active" : ""}`}
          onClick={() => setTab("controls")}
        >
          ENGINE CONTROLS
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={tab === "blend"}
          className={`rk-eng-tab ${tab === "blend" ? "is-active" : ""}`}
          onClick={() => setTab("blend")}
        >
          BLEND · {blendLabel} · {srcShort}
        </button>
      </div>

      {tab === "blend" ? (
        <>
          <div className="rk-seg-row is-wrap">
            {(
              [
                { id: "direct", label: "DIR" },
                { id: "dither", label: "DIT" },
                { id: "analog_synth", label: "SYN" },
                { id: "cmyk_press", label: "CMYK" },
                { id: "mosaic", label: "MOS" },
                { id: "ascii", label: "ASC" },
                { id: "shape_shifter", label: "SHP" },
                { id: "risograph", label: "RISO" },
                { id: "plotter", label: "PLOT" },
              ] as { id: RenderMode; label: string }[]
            ).map((eng) => (
              <button
                key={eng.id}
                className={`rk-seg-btn ${params.engine === eng.id ? "is-acid" : ""}`}
                onClick={() => onChange({ ...params, engine: eng.id })}
              >
                {eng.label}
              </button>
            ))}
          </div>
          <div className="rk-seg-row" style={{ marginTop: 4 }}>
            <button
              className={`rk-seg-btn ${params.source === "original" ? "is-acid" : ""}`}
              title="Parallel track: process the clean original image/video and composite over the chain"
              onClick={() => onChange({ ...params, source: "original" })}
            >
              ORIG (PARALLEL)
            </button>
            <button
              className={`rk-seg-btn ${params.source === "chain" ? "is-acid" : ""}`}
              title="Serial pass: process the output of the layers before this one"
              onClick={() => onChange({ ...params, source: "chain" })}
            >
              CHAIN (SERIAL)
            </button>
          </div>
          <div className="rk-seg-row is-wrap" style={{ marginTop: 4 }}>
            {(
              [
                { id: "normal", label: "NORM" },
                { id: "screen", label: "SCRN" },
                { id: "multiply", label: "MULT" },
                { id: "overlay", label: "OVER" },
                { id: "difference", label: "DIFF" },
                { id: "exclusion", label: "EXCL" },
              ] as { id: CompositorBlend; label: string }[]
            ).map((bl) => (
              <button
                key={bl.id}
                className={`rk-seg-btn ${params.blend === bl.id ? "is-coral" : ""}`}
                onClick={() => onChange({ ...params, blend: bl.id })}
              >
                {bl.label}
              </button>
            ))}
          </div>
          <div className="rk-seg-row" style={{ marginTop: 4 }}>
            {(
              [
                { id: "none", label: "ALL" },
                { id: "highlights", label: "HI" },
                { id: "shadows", label: "SHAD" },
                { id: "edges", label: "EDGE" },
              ] as { id: CompositorMask; label: string }[]
            ).map((mk) => (
              <button
                key={mk.id}
                className={`rk-seg-btn ${params.mask === mk.id ? "is-acid" : ""}`}
                onClick={() => onChange({ ...params, mask: mk.id })}
              >
                {mk.label}
              </button>
            ))}
            {params.mask !== "none" && (
              <button
                className={`rk-seg-btn ${params.invertMask ? "is-coral" : ""}`}
                onClick={() => onChange({ ...params, invertMask: !params.invertMask })}
              >
                INV
              </button>
            )}
          </div>
          {params.mask !== "none" && (
            <div className="rk-knob-row" style={{ marginTop: 4 }}>
              <RotaryKnob
                label="THRESH"
                value={params.maskThreshold}
                min={0}
                max={1}
                step={0.02}
                defaultValue={0.45}
                size={40}
                display={`${Math.round(params.maskThreshold * 100)}%`}
                onChange={(maskThreshold) => onChange({ ...params, maskThreshold })}
              />
            </div>
          )}
        </>
      ) : (
        <>
          {params.engine === "direct" && (() => {
            const d: DirectConfig = {
              ...DEFAULT_DIRECT_CFG,
              ...(baseConfig.direct ?? {}),
              ...(params.settings?.direct ?? {}),
            };
            const setD = (p: Partial<DirectConfig>) => patchSettings({ direct: { ...d, ...p } });
            return (
              <>
                <div className="rk-knob-row">
                  <RotaryKnob label="EXPOS" value={d.exposure} min={-1.5} max={1.5} step={0.05} defaultValue={0} size={42} display={`${d.exposure >= 0 ? "+" : ""}${d.exposure.toFixed(2)}`} onChange={(exposure) => setD({ exposure })} />
                  <RotaryKnob label="SAT" value={d.saturation} min={0} max={2} step={0.02} defaultValue={1} size={42} display={`${Math.round(d.saturation * 100)}%`} onChange={(saturation) => setD({ saturation })} />
                  <RotaryKnob label="WARM" value={d.warmth} min={-1} max={1} step={0.02} defaultValue={0} size={42} display={`${d.warmth >= 0 ? "+" : ""}${Math.round(d.warmth * 100)}`} onChange={(warmth) => setD({ warmth })} />
                  <RotaryKnob label="GRADE" value={d.paletteGrade} min={0} max={1} step={0.02} defaultValue={0} size={42} display={`${Math.round(d.paletteGrade * 100)}%`} onChange={(paletteGrade) => setD({ paletteGrade })} />
                </div>
                <div className="rk-seg-row" style={{ marginTop: 4 }}>
                  <button className={`rk-seg-btn ${d.preserveLuma ? "is-acid" : ""}`} onClick={() => setD({ preserveLuma: !d.preserveLuma })}>
                    {d.preserveLuma ? "KEEP LUMA: ON" : "KEEP LUMA: OFF"}
                  </button>
                </div>
              </>
            );
          })()}

          {params.engine === "analog_synth" && (() => {
            const s: AnalogSynthConfig = {
              ...DEFAULT_ANALOG_SYNTH_CFG,
              ...(baseConfig.analogSynth ?? {}),
              ...(params.settings?.analogSynth ?? {}),
            };
            const setS = (p: Partial<AnalogSynthConfig>) =>
              patchSettings({ analogSynth: { ...s, ...p } });
            return (
              <>
                <div className="rk-seg-row">
                  {(
                    [
                      { id: "rutt_etra", label: "RUTT-ETRA" },
                      { id: "paik_abe", label: "PAIK/ABE" },
                      { id: "studio_chain", label: "STUDIO" },
                      { id: "oscillator", label: "OSC" },
                    ] as { id: AnalogSynthMode; label: string }[]
                  ).map((m) => (
                    <button key={m.id} className={`rk-seg-btn ${s.mode === m.id ? "is-acid" : ""}`} onClick={() => setS({ mode: m.id })}>
                      {m.label}
                    </button>
                  ))}
                </div>
                {(s.mode === "rutt_etra" || s.mode === "oscillator") ? (
                  <>
                    <div className="rk-seg-row is-wrap" style={{ marginTop: 4 }}>
                      <button className={`rk-seg-btn ${s.scanAxis === "horizontal" ? "is-acid" : ""}`} onClick={() => setS({ scanAxis: "horizontal" })}>H-SCAN</button>
                      <button className={`rk-seg-btn ${s.scanAxis === "vertical" ? "is-acid" : ""}`} onClick={() => setS({ scanAxis: "vertical" })}>V-SCAN</button>
                      <button className={`rk-seg-btn ${s.colorMode === "phosphor_cyan" ? "is-coral" : ""}`} onClick={() => setS({ colorMode: "phosphor_cyan" })}>CYAN</button>
                      <button className={`rk-seg-btn ${s.colorMode === "source" ? "is-coral" : ""}`} onClick={() => setS({ colorMode: "source" })}>SRC</button>
                      <button className={`rk-seg-btn ${s.colorMode === "palette_ramp" ? "is-coral" : ""}`} onClick={() => setS({ colorMode: "palette_ramp" })}>PAL</button>
                    </div>
                    <div className="rk-knob-row">
                      <RotaryKnob label="LINES" value={s.scanLines} min={24} max={240} step={4} defaultValue={104} size={40} display={`${Math.round(s.scanLines)}`} onChange={(scanLines) => setS({ scanLines: Math.round(scanLines) })} />
                      <RotaryKnob label="ELEV" value={s.elevation} min={0} max={2} step={0.05} defaultValue={0.9} size={40} display={`${s.elevation.toFixed(2)}`} onChange={(elevation) => setS({ elevation })} />
                      <RotaryKnob label="YAW" value={s.tiltX} min={-45} max={45} step={1} defaultValue={-10} size={40} display={`${Math.round(s.tiltX)}°`} onChange={(tiltX) => setS({ tiltX })} />
                      <RotaryKnob label="PITCH" value={s.tiltY} min={-45} max={45} step={1} defaultValue={16} size={40} display={`${Math.round(s.tiltY)}°`} onChange={(tiltY) => setS({ tiltY })} />
                      <RotaryKnob label="GLOW" value={s.beamGlow} min={0} max={2} step={0.05} defaultValue={1.05} size={40} display={`${Math.round(s.beamGlow * 100)}%`} onChange={(beamGlow) => setS({ beamGlow })} />
                    </div>
                  </>
                ) : (
                  <div className="rk-knob-row" style={{ marginTop: 4 }}>
                    <RotaryKnob label="DRIVE" value={s.tubeDrive} min={0.2} max={3} step={0.05} defaultValue={1.45} size={40} display={`${s.tubeDrive.toFixed(2)}`} onChange={(tubeDrive) => setS({ tubeDrive })} />
                    <RotaryKnob label="COLOUR" value={s.colourizer} min={0} max={1} step={0.02} defaultValue={0.78} size={40} display={`${Math.round(s.colourizer * 100)}%`} onChange={(colourizer) => setS({ colourizer })} />
                    <RotaryKnob label="EDGE" value={s.delayOutline} min={0} max={1} step={0.02} defaultValue={0.48} size={40} display={`${Math.round(s.delayOutline * 100)}%`} onChange={(delayOutline) => setS({ delayOutline })} />
                    <RotaryKnob label="LINES" value={s.scanLines} min={80} max={360} step={10} defaultValue={110} size={40} display={`${Math.round(s.scanLines)}`} onChange={(scanLines) => setS({ scanLines: Math.round(scanLines) })} />
                  </div>
                )}
                <div className="rk-knob-row">
                  <RotaryKnob label="OSC" value={s.oscMix} min={0} max={1} step={0.02} defaultValue={0.35} size={38} display={`${Math.round(s.oscMix * 100)}%`} onChange={(oscMix) => setS({ oscMix })} />
                  <RotaryKnob label="FREQ" value={s.oscFreq} min={1} max={24} step={0.5} defaultValue={6} size={38} display={`${s.oscFreq.toFixed(1)}`} onChange={(oscFreq) => setS({ oscFreq })} />
                  <button className={`rk-seg-btn ${s.syncPalette ? "is-acid" : ""}`} style={{ alignSelf: "center", height: 22 }} onClick={() => setS({ syncPalette: !s.syncPalette })}>
                    {s.syncPalette ? "PAL: ON" : "PAL: OFF"}
                  </button>
                </div>
              </>
            );
          })()}

          {params.engine === "cmyk_press" && (() => {
            const c: CmykPressConfig = {
              ...DEFAULT_CMYK_PRESS_CFG,
              ...(baseConfig.cmykPress ?? {}),
              ...(params.settings?.cmykPress ?? {}),
            };
            const setC = (p: Partial<CmykPressConfig>) =>
              patchSettings({ cmykPress: { ...c, ...p } });
            return (
              <>
                <div className="rk-seg-row">
                  {(
                    [
                      { id: "rosette", label: "ROSETTE" },
                      { id: "stochastic", label: "STOCH" },
                      { id: "engraving", label: "ENGRAVE" },
                      { id: "cross_engrave", label: "CROSS" },
                    ] as { id: CmykScreenMode; label: string }[]
                  ).map((sc) => (
                    <button key={sc.id} className={`rk-seg-btn ${c.screen === sc.id ? "is-acid" : ""}`} onClick={() => setC({ screen: sc.id })}>
                      {sc.label}
                    </button>
                  ))}
                </div>
                <div className="rk-seg-row is-wrap" style={{ marginTop: 4 }}>
                  {(
                    [
                      { id: "warm_cream", label: "CREAM" },
                      { id: "pure_white", label: "WHITE" },
                      { id: "newsprint", label: "NEWS" },
                      { id: "kraft", label: "KRAFT" },
                      { id: "obsidian", label: "OBSID" },
                    ] as { id: RisoPaperStock; label: string }[]
                  ).map((st) => (
                    <button key={st.id} className={`rk-seg-btn ${c.paperStock === st.id ? "is-coral" : ""}`} onClick={() => setC({ paperStock: st.id })}>
                      {st.label}
                    </button>
                  ))}
                  <button className={`rk-seg-btn ${c.syncPalette ? "is-acid" : ""}`} onClick={() => setC({ syncPalette: !c.syncPalette })}>
                    {c.syncPalette ? "PAL" : "CMYK"}
                  </button>
                </div>
                <div className="rk-knob-row">
                  <RotaryKnob label="LPI" value={c.lpi} min={16} max={140} step={2} defaultValue={52} size={40} display={`${Math.round(c.lpi)}`} onChange={(lpi) => setC({ lpi })} />
                  <RotaryKnob label="GAIN" value={c.dotGain} min={0} max={1} step={0.02} defaultValue={0.28} size={40} display={`${Math.round(c.dotGain * 100)}%`} onChange={(dotGain) => setC({ dotGain })} />
                  <RotaryKnob label="MISREG" value={c.misregistration} min={0} max={10} step={0.2} defaultValue={1.4} size={40} display={`${c.misregistration.toFixed(1)}`} onChange={(misregistration) => setC({ misregistration })} />
                  <RotaryKnob label="KEY K" value={c.keyBlack} min={0} max={1} step={0.02} defaultValue={0.75} size={40} display={`${Math.round(c.keyBlack * 100)}%`} onChange={(keyBlack) => setC({ keyBlack })} />
                  <RotaryKnob label="GRAIN" value={c.paperGrain} min={0} max={1} step={0.02} defaultValue={0.28} size={40} display={`${Math.round(c.paperGrain * 100)}%`} onChange={(paperGrain) => setC({ paperGrain })} />
                  <RotaryKnob label="ANGLE" value={c.angleOffset} min={-45} max={45} step={1} defaultValue={0} size={40} display={`${Math.round(c.angleOffset)}°`} onChange={(angleOffset) => setC({ angleOffset })} />
                </div>
              </>
            );
          })()}

          {params.engine === "mosaic" && (() => {
            const m: MosaicConfig = {
              ...DEFAULT_MOSAIC_CFG,
              ...(baseConfig.mosaic ?? {}),
              ...(params.settings?.mosaic ?? {}),
            };
            const setM = (p: Partial<MosaicConfig>) =>
              patchSettings({ mosaic: { ...m, ...p } });
            return (
              <>
                <div className="rk-seg-row is-wrap">
                  {(
                    [
                      { id: "voronoi", label: "VORONOI" },
                      { id: "delaunay", label: "DELAUNAY" },
                      { id: "stained_glass", label: "STAINED" },
                      { id: "isometric", label: "ISO 3D" },
                    ] as { id: MosaicStyle; label: string }[]
                  ).map((st) => (
                    <button key={st.id} className={`rk-seg-btn ${m.style === st.id ? "is-acid" : ""}`} onClick={() => setM({ style: st.id })}>
                      {st.label}
                    </button>
                  ))}
                  <button className={`rk-seg-btn ${m.syncPalette ? "is-coral" : ""}`} onClick={() => setM({ syncPalette: !m.syncPalette })}>
                    {m.syncPalette ? "PAL" : "RGB"}
                  </button>
                </div>
                <div className="rk-knob-row">
                  <RotaryKnob label="CELL" value={m.cellSize} min={8} max={96} step={2} defaultValue={28} size={40} display={`${Math.round(m.cellSize)}px`} onChange={(cellSize) => setM({ cellSize })} />
                  <RotaryKnob label="JITTER" value={m.jitter} min={0} max={1} step={0.02} defaultValue={0.72} size={40} display={`${Math.round(m.jitter * 100)}%`} onChange={(jitter) => setM({ jitter })} />
                  <RotaryKnob label="EDGES" value={m.edgeAdapt} min={0} max={1} step={0.02} defaultValue={0.55} size={40} display={`${Math.round(m.edgeAdapt * 100)}%`} onChange={(edgeAdapt) => setM({ edgeAdapt })} />
                  <RotaryKnob label="GROUT" value={m.groutWidth} min={0} max={6} step={0.2} defaultValue={1.6} size={40} display={`${m.groutWidth.toFixed(1)}`} onChange={(groutWidth) => setM({ groutWidth })} />
                  <RotaryKnob label="BEVEL" value={m.bevel} min={0} max={1} step={0.02} defaultValue={0.38} size={40} display={`${Math.round(m.bevel * 100)}%`} onChange={(bevel) => setM({ bevel })} />
                </div>
              </>
            );
          })()}

          {params.engine === "dither" && (() => {
            const a = { ...baseConfig.algorithm, ...(params.settings?.algorithm ?? {}) };
            const setA = (p: Partial<typeof a>) => patchSettings({ algorithm: { ...a, ...p } });
            return (
              <>
                <select
                  className="rk-native-select"
                  value={a.id}
                  onChange={(e) => setA({ id: e.target.value as typeof a.id })}
                >
                  {algorithms.map((alg) => (
                    <option key={alg.id} value={alg.id}>
                      {alg.category.replace("_", " ").toUpperCase()} · {alg.name}
                    </option>
                  ))}
                </select>
                <div className="rk-knob-row">
                  <RotaryKnob label="SCALE" value={a.scale} min={1} max={16} step={1} defaultValue={1} size={40} display={`${a.scale}×`} onChange={(scale) => setA({ scale: Math.round(scale) })} />
                  <RotaryKnob label="DIFF" value={a.diffusionStrength} min={0} max={1.5} step={0.05} defaultValue={1} size={40} display={`${Math.round(a.diffusionStrength * 100)}%`} onChange={(diffusionStrength) => setA({ diffusionStrength })} />
                  <RotaryKnob label="SPREAD" value={a.patternSpread} min={0} max={1.5} step={0.05} defaultValue={1} size={40} display={`${Math.round(a.patternSpread * 100)}%`} onChange={(patternSpread) => setA({ patternSpread })} />
                  <button className={`rk-seg-btn ${a.serpentine ? "is-acid" : ""}`} style={{ alignSelf: "center", height: 22 }} onClick={() => setA({ serpentine: !a.serpentine })}>
                    SERP
                  </button>
                </div>
              </>
            );
          })()}

          {params.engine === "plotter" && (() => {
            const pl = { ...baseConfig.plotter, ...(params.settings?.plotter ?? {}) };
            const setPl = (p: Partial<typeof pl>) => patchSettings({ plotter: { ...pl, ...p } });
            return (
              <>
                <div className="rk-seg-row is-wrap">
                  {(
                    [
                      { id: "line_raster", label: "LINES" },
                      { id: "flow_field", label: "FLOW" },
                      { id: "voronoi_stipple", label: "STIP" },
                      { id: "squiggle_spiral", label: "SPIRAL" },
                      { id: "scan_lines", label: "SCAN" },
                    ] as { id: PlotterAlgorithm; label: string }[]
                  ).map((al) => (
                    <button key={al.id} className={`rk-seg-btn ${pl.algorithm === al.id ? "is-acid" : ""}`} onClick={() => setPl({ algorithm: al.id })}>
                      {al.label}
                    </button>
                  ))}
                </div>
                <div className="rk-knob-row" style={{ marginTop: 4 }}>
                  <RotaryKnob label="SPACE" value={pl.spacing} min={3} max={28} step={0.5} defaultValue={8} size={40} display={`${pl.spacing.toFixed(1)}`} onChange={(spacing) => setPl({ spacing })} />
                  <RotaryKnob label="MAX W" value={pl.maxStroke} min={0.4} max={5} step={0.1} defaultValue={2} size={40} display={`${pl.maxStroke.toFixed(1)}`} onChange={(maxStroke) => setPl({ maxStroke })} />
                  <RotaryKnob label="CURVE" value={pl.curvature} min={0} max={1.5} step={0.05} defaultValue={0.75} size={40} display={`${Math.round(pl.curvature * 100)}%`} onChange={(curvature) => setPl({ curvature })} />
                  <button className={`rk-seg-btn ${pl.invertTone ? "is-acid" : ""}`} style={{ alignSelf: "center", height: 22 }} onClick={() => setPl({ invertTone: !pl.invertTone })}>INV</button>
                  <button className={`rk-seg-btn ${pl.syncPalette ? "is-coral" : ""}`} style={{ alignSelf: "center", height: 22 }} onClick={() => setPl({ syncPalette: !pl.syncPalette })}>PAL</button>
                </div>
              </>
            );
          })()}

          {params.engine === "risograph" && (() => {
            const ri = { ...baseConfig.riso, ...(params.settings?.riso ?? {}) };
            const setRi = (p: Partial<typeof ri>) => patchSettings({ riso: { ...ri, ...p } });
            return (
              <>
                <div className="rk-seg-row">
                  {RISO_SEPS.map((sp) => (
                    <button key={sp.id} className={`rk-seg-btn ${ri.separation === sp.id ? "is-acid" : ""}`} onClick={() => setRi({ separation: sp.id })}>
                      {sp.label}
                    </button>
                  ))}
                  <button className={`rk-seg-btn ${ri.syncPalette ? "is-coral" : ""}`} onClick={() => setRi({ syncPalette: !ri.syncPalette })}>
                    PAL
                  </button>
                </div>
                <div className="rk-knob-row" style={{ marginTop: 4 }}>
                  <RotaryKnob label="GRAIN" value={ri.paperGrain} min={0} max={1} step={0.02} defaultValue={0.5} size={40} display={`${Math.round(ri.paperGrain * 100)}%`} onChange={(paperGrain) => setRi({ paperGrain })} />
                  <RotaryKnob label="CELL" value={ri.cellSize} min={2} max={16} step={1} defaultValue={5} size={40} display={`${Math.round(ri.cellSize)}px`} onChange={(cellSize) => setRi({ cellSize: Math.round(cellSize) })} />
                  <RotaryKnob label="DRIFT" value={ri.misregDrift} min={0} max={10} step={0.5} defaultValue={1.5} size={40} display={`${ri.misregDrift.toFixed(1)}`} onChange={(misregDrift) => setRi({ misregDrift })} />
                </div>
              </>
            );
          })()}

          {params.engine === "ascii" && (() => {
            const asc = { ...baseConfig.ascii, ...(params.settings?.ascii ?? {}) };
            const setAsc = (p: Partial<typeof asc>) => patchSettings({ ascii: { ...asc, ...p } });
            return (
              <>
                <select
                  className="rk-native-select"
                  value={asc.charsetId}
                  onChange={(e) => setAsc({ charsetId: e.target.value })}
                >
                  {asciiCharsets.map((cs) => (
                    <option key={cs.id} value={cs.id}>
                      {cs.category.toUpperCase()} · {cs.name}
                    </option>
                  ))}
                </select>
                <div className="rk-knob-row">
                  <RotaryKnob label="CELL" value={asc.cellSize} min={6} max={32} step={1} defaultValue={12} size={40} display={`${asc.cellSize}px`} onChange={(cellSize) => setAsc({ cellSize: Math.round(cellSize) })} />
                  <RotaryKnob label="DEPTH" value={asc.depth} min={2} max={16} step={1} defaultValue={8} size={40} display={`${Math.round(asc.depth)}`} onChange={(depth) => setAsc({ depth: Math.round(depth) })} />
                  <RotaryKnob label="SHIFT" value={asc.charOffset} min={-8} max={8} step={1} defaultValue={0} size={40} display={`${Math.round(asc.charOffset)}`} onChange={(charOffset) => setAsc({ charOffset: Math.round(charOffset) })} />
                </div>
              </>
            );
          })()}

          {params.engine === "shape_shifter" && (() => {
            const sh = { ...baseConfig.shapeShifter, ...(params.settings?.shapeShifter ?? {}) };
            const setSh = (p: Partial<typeof sh>) => patchSettings({ shapeShifter: { ...sh, ...p } });
            return (
              <>
                <div className="rk-seg-row is-wrap">
                  {(["grid", "hex", "radial", "wave", "twist", "perlin_flow"] as ShapeDistribution[]).map((dist) => (
                    <button key={dist} className={`rk-seg-btn ${sh.distribution === dist ? "is-acid" : ""}`} onClick={() => setSh({ distribution: dist })}>
                      {dist.replace("perlin_", "").toUpperCase()}
                    </button>
                  ))}
                </div>
                <div className="rk-knob-row" style={{ marginTop: 4 }}>
                  <RotaryKnob label="CELL" value={sh.cellSize} min={6} max={48} step={1} defaultValue={16} size={40} display={`${Math.round(sh.cellSize)}px`} onChange={(cellSize) => setSh({ cellSize: Math.round(cellSize) })} />
                  <RotaryKnob label="JITTER" value={sh.jitter} min={0} max={1} step={0.02} defaultValue={0.2} size={40} display={`${Math.round(sh.jitter * 100)}%`} onChange={(jitter) => setSh({ jitter })} />
                  <RotaryKnob label="WARP" value={sh.warpAmount} min={0} max={2} step={0.05} defaultValue={0.4} size={40} display={`${Math.round(sh.warpAmount * 100)}%`} onChange={(warpAmount) => setSh({ warpAmount })} />
                  <button className={`rk-seg-btn ${sh.lumaScale ? "is-acid" : ""}`} style={{ alignSelf: "center", height: 22 }} onClick={() => setSh({ lumaScale: !sh.lumaScale })}>LUMA</button>
                </div>
              </>
            );
          })()}
        </>
      )}
    </>
  );
}
