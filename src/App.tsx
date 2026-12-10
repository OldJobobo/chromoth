import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { AnimationExportModal } from "./components/AnimationExportModal";
import { BatchModal } from "./components/BatchModal";
import { ExportModal } from "./components/ExportModal";
import {
  PaletteStudioModal,
  type PaletteStudioTab,
} from "./components/PaletteStudioModal";
import { PerformancePopover } from "./components/PerformancePopover";
import { PresetsModal } from "./components/PresetsModal";
import { RackDock } from "./components/RackDock";
import { SignalChainBar } from "./components/SignalChainBar";
import { TimelineDock } from "./components/TimelineDock";
import { Viewport } from "./components/Viewport";
import { effectiveLoopBlend, snapConfigToSeamlessLoop } from "./lib/loopUtils";
import { resizeTimelineTracksWithFades } from "./lib/ditherFade";
import {
  cancelAnimationExport,
  clearAudioTrack,
  clearGpuVramPools,
  clearStartupFile,
  copyRenderedToClipboard,
  deleteUserPalette,
  deleteUserPreset,
  exportAnimation,
  exportAsciiTxtWithDialog,
  exportRenderedImage,
  exportSvgWithDialog,
  getCvModelsStatus,
  getGpuBackendInfo,
  getHwVideoProbe,
  getMetadata,
  getStartupFile,
  importCustomShapeDialog,
  installCvModel,
  listSampleFootage,
  loadGeneratorCanvas,
  loadImageBytes,
  loadImagePath,
  loadSampleFootage,
  loadVideoPath,
  openAudioDialog,
  openImageDialog,
  openImportCubeLutDialog,
  openImportPaletteDialog,
  openImportPresetDialog,
  openProjectPath,
  openProjectWithDialog,
  openVideoDialog,
  pasteClipboardImage,
  pickAnimationExportPath,
  pickExportPath,
  renderPreview,
  saveProjectWithDialog,
  saveUserPalette,
  saveUserPreset,
  pinCurrentSource,
  restorePinnedSource,
  setComputeBackendPref,
  syncPlayhead,
  syncUiState,
} from "./lib/tauriBridge";
import type {
  AgentSyncPayload,
  AlgorithmDescriptor,
  AnimationExportFormat,
  AnimationExportProgress,
  AsciiCharset,
  AudioTrackInfo,
  CvModelId,
  CvModelInfo,
  EffectKind,
  EffectParams,
  ExportFormat,
  GpuBackendInfo,
  HwVideoProbe,
  LastAnimExport,
  Palette,
  PipelineConfig,
  Preset,
  PreviewQualityTier,
  RenderPreviewResponse,
  RgbTriple,
  RisoInkSpec,
  SampleFootageDescriptor,
  SourceInfo,
  SvgExportMode,
} from "./types";

function createDefaultEffectParams(kind: EffectKind): EffectParams {
  switch (kind) {
    case "pixel_disintegrate":
      return {
        kind: "pixel_disintegrate",
        amount: 0.65,
        distance: 26,
        angle: 270,
        turbulence: 0.45,
        threshold: 0.12,
        speed: 1.0,
        stepFrames: 2,
      };
    case "corona_pulse":
      return {
        kind: "corona_pulse",
        intensity: 1.15,
        radius: 28,
        threshold: 0.58,
        rings: 3,
        speed: 1.0,
        tint: [255, 162, 68],
      };
    case "scanline_melt":
      return {
        kind: "scanline_melt",
        amount: 0.42,
        wavelength: 18,
        speed: 1.0,
        scanGlow: 0.35,
        chromaSplit: 3,
        stepFrames: 2,
      };
    case "echo_trail":
      return {
        kind: "echo_trail",
        amount: 0.58,
        distance: 32,
        angle: 270,
        taps: 5,
        speed: 1.0,
        chromaShift: 0.65,
      };
    case "ascii_overlay":
      return {
        kind: "ascii_overlay",
        charsetId: "classic_code",
        cellSize: 12,
        opacity: 0.85,
        minLum: 0.08,
        maxLum: 0.96,
        speed: 1.0,
        tint: null,
      };
    case "epsilon_glow":
      return {
        kind: "epsilon_glow",
        threshold: 0.72,
        intensity: 1.35,
        radius: 18,
        softKnee: 0.08,
        tint: null,
      };
    case "chromatic_aberration":
      return {
        kind: "chromatic_aberration",
        offsetX: 3,
        offsetY: 0,
        radial: 0.2,
        mix: 0.85,
      };
    case "jpeg_glitch":
      return {
        kind: "jpeg_glitch",
        amount: 0.55,
        corrupt: 0.25,
        chromaBleed: 0.65,
      };
    case "blur":
      return { kind: "blur", radius: 3, mix: 0.6 };
    case "sharpen":
      return { kind: "sharpen", amount: 1.0, radius: 1.5 };
    case "tint":
      return {
        kind: "tint",
        color: [200, 255, 61],
        opacity: 0.35,
        blend: "overlay",
      };
    case "lick":
      return { kind: "lick", strength: 0.5, length: 12, angle: 30 };
    case "stress_relief":
      return { kind: "stress_relief", strength: 0.45, scale: 5, grain: 0.35 };
    case "ink_bleed":
      return {
        kind: "ink_bleed",
        strength: 0.62,
        spread: 4.5,
        roughness: 0.55,
        threshold: 0.48,
        pooling: 0.5,
        boil: 0.45,
        stepFrames: 2,
      };
    case "copyscan":
      return {
        kind: "copyscan",
        contrast: 0.68,
        tonerNoise: 0.45,
        streaks: 0.35,
        vignette: 0.4,
        speckle: 0.32,
        flicker: 0.45,
        stepFrames: 2,
      };
    case "ntsc_vhs":
      return {
        kind: "ntsc_vhs",
        chromaBleed: 0.55,
        lumaRing: 0.38,
        dotCrawl: 0.35,
        tapeJitter: 0.3,
        headSwitch: 0.42,
        snow: 0.22,
        crtCurve: 0.25,
        stepFrames: 1,
      };
    case "blob_track":
      return {
        kind: "blob_track",
        threshold: 0.42,
        minArea: 0.004,
        maxBlobs: 12,
        showBoxes: true,
        showLabels: true,
        connectLines: true,
        color: [208, 255, 68],
        opacity: 0.92,
        detectMode: "luminance",
        hudProfile: "cv_blob",
        boxStyle: "brackets",
        fillMode: "none",
        useRawSource: false,
        targetColor: [255, 72, 96],
        customLabels: "",
        geoLat: 35.6762,
        geoLon: 139.6503,
        accentColor: null,
      };
    case "displacement":
      return {
        kind: "displacement",
        mode: "fluted_glass",
        strength: 0.55,
        scale: 24,
        angle: 0,
        speed: 1.0,
        refractChroma: 0.45,
      };
    case "thermal":
      return {
        kind: "thermal",
        palette: "flir_iron",
        shift: 0,
        contrast: 1.15,
        contours: 0.35,
        mix: 1.0,
        preserveBlack: true,
      };
    case "low_poly":
      return {
        kind: "low_poly",
        cellSize: 26,
        jitter: 0.85,
        edgeWeight: 0.65,
        wireframe: 0.35,
        wireColor: null,
        mix: 1.0,
      };
    case "pixel_sort":
      return {
        kind: "pixel_sort",
        axis: "horizontal",
        sortBy: "luminance",
        lowThreshold: 0.22,
        highThreshold: 0.82,
        reverse: false,
        spanBreak: 0.2,
        driftSpeed: 1.0,
        mix: 1.0,
      };
    case "slit_scan":
      return {
        kind: "slit_scan",
        mode: "sine_wave",
        timeDepth: 0.72,
        frequency: 2.0,
        speed: 1.0,
        mix: 1.0,
      };
    case "datamosh":
      return {
        kind: "datamosh",
        amount: 0.65,
        blockSize: 16,
        decay: 0.82,
        refreshInterval: 24,
        chromaSmear: 0.45,
      };
    case "feedback_loop":
      return {
        kind: "feedback_loop",
        decay: 0.76,
        zoom: 0.035,
        rotation: 2.5,
        hueDrift: 0.28,
        blend: "screen",
      };
    case "letterpress":
      return {
        kind: "letterpress",
        impression: 0.65,
        meniscus: 0.58,
        paperTooth: 0.48,
        dryHalo: 0.42,
        lightAngle: 315,
      };
    case "pigment_pool":
      return {
        kind: "pigment_pool",
        edgeGather: 0.62,
        bloomAmount: 0.42,
        granulation: 0.48,
        scale: 1.0,
        seed: 42,
      };
    case "graphite_dry_brush":
      return {
        kind: "graphite_dry_brush",
        mode: "graphite",
        toothScale: 1.0,
        pressure: 0.68,
        angle: 32,
        bristleSkip: 0.52,
      };
    case "paper_fold_edge":
      return {
        kind: "paper_fold_edge",
        foldLayout: "half",
        creaseDepth: 0.62,
        deckleEdge: 0.5,
        fiberSpread: 0.55,
        lightAngle: 320,
      };
    case "scuff_scratches":
      return {
        kind: "scuff_scratches",
        density: 0.55,
        depth: 0.58,
        angle: 18,
        curvature: 0.42,
        burrSheen: 0.62,
        seed: 42,
      };
    case "print_wear":
      return {
        kind: "print_wear",
        mode: "water_stain",
        amount: 0.52,
        scale: 1.0,
        warmth: 0.65,
        seed: 42,
      };
    case "lenticular":
      return {
        kind: "lenticular",
        mode: "lenticular",
        pitch: 18,
        refraction: 0.58,
        angle: 0,
        sheen: 0.52,
      };
    case "diffraction":
      return {
        kind: "diffraction",
        mode: "grating",
        pitch: 1.15,
        intensity: 0.68,
        angle: 22,
        phase: 0,
        speed: 1.0,
      };
    case "calcite_split":
      return {
        kind: "calcite_split",
        separation: 14,
        angle: 28,
        balance: 0.48,
        dispersion: 0.55,
      };
    case "film_stock":
      return {
        kind: "film_stock",
        stock: "kodak2383",
        halation: 0.42,
        grain: 0.34,
        gateWeave: 0.2,
        gate: "scope239",
        shadowTint: null,
        highlightTint: null,
        splitBalance: 0.0,
        lutName: null,
        lutCube: null,
      };
    case "anamorphic_lens":
      return {
        kind: "anamorphic_lens",
        flareIntensity: 0.62,
        flareThreshold: 0.7,
        flareTint: "cobalt_blue",
        proMist: 0.35,
        tiltShift: 0.25,
        focusY: 0.5,
        irisOpen: 1.0,
      };
    case "noir_atmosphere":
      return {
        kind: "noir_atmosphere",
        mode: "venetian_blinds",
        intensity: 0.65,
        scale: 1.0,
        angle: 18,
        warmth: 0.42,
        speed: 1.0,
        seed: 42,
      };
    case "heat_fracture":
      return {
        kind: "heat_fracture",
        mode: "schlieren_haze",
        amount: 0.55,
        scale: 1.0,
        speed: 1.0,
        seed: 42,
      };
    case "display_optics":
      return {
        kind: "display_optics",
        mode: "fiber_optic",
        pitch: 11,
        intensity: 0.72,
        angle: 24,
      };
    case "water_caustics":
      return {
        kind: "water_caustics",
        intensity: 0.68,
        scale: 1.0,
        chromatic: 0.45,
        speed: 1.0,
        seed: 42,
      };
    case "liquid_chrome":
      return {
        kind: "liquid_chrome",
        amount: 0.72,
        scale: 1.0,
        specular: 0.85,
        tint: null,
        speed: 1.0,
        seed: 42,
      };
    case "topographic_isolines":
      return {
        kind: "topographic_isolines",
        levels: 12,
        lineWidth: 1.25,
        elevationWarp: 0.35,
        color: null,
        speed: 1.0,
        mix: 0.85,
      };
    case "domain_warped_smoke":
      return {
        kind: "domain_warped_smoke",
        density: 0.55,
        scale: 1.0,
        turbulence: 0.55,
        tint: null,
        speed: 1.0,
        seed: 42,
      };
    case "crumpled_paper":
      return {
        kind: "crumpled_paper",
        depth: 0.62,
        scale: 1.0,
        lightAngle: 315,
        sheen: 0.45,
        seed: 42,
      };
    case "dithered_posterize":
      return {
        kind: "dithered_posterize",
        levels: 6,
        ditherStrength: 0.65,
        contourBias: 0.25,
        mix: 1.0,
      };
    case "scan_processor":
      return {
        kind: "scan_processor",
        axis: "horizontal",
        lines: 96,
        elevation: 0.78,
        tiltX: 0,
        tiltY: 14,
        lineWidth: 1.35,
        beamGlow: 0.9,
        occlusion: 0.75,
        colorMode: "phosphor_cyan",
        bgDim: 0.05,
      };
    case "crt_monitor":
      return {
        kind: "crt_monitor",
        bulge: 0.28,
        tiltX: 0,
        tiltY: 0,
        screenSize: 0.94,
        phosphor: 0.58,
        colourFringe: 0.35,
        scanlineCount: 270,
        rollBar: 0.3,
        rollSpeed: 1.0,
      };
    case "analog_studio_chain":
      return {
        kind: "analog_studio_chain",
        tubeLight: 1.5,
        tubeLag: 0.62,
        delayOutline: 0.45,
        colourizer: 0.75,
        syncPalette: true,
        tapeCopies: 4,
        carrierComets: 0.65,
        tubeLines: 110,
        refilmExposure: 6.0,
        lensAperture: 0.35,
      };
    case "signal_faults":
      return {
        kind: "signal_faults",
        mode: "degauss",
        amount: 0.65,
        scale: 1.0,
        angle: 0,
        speed: 1.0,
        seed: 42,
      };
    case "engine_layer":
      return {
        kind: "engine_layer",
        engine: "analog_synth",
        source: "original",
        blend: "screen",
        mask: "none",
        maskThreshold: 0.45,
        invertMask: false,
      };
    case "darkroom_print":
      return {
        kind: "darkroom_print",
        process: "cyanotype",
        exposure: 0.0,
        contrast: 0.25,
        chemistry: 0.55,
        paperTooth: 0.45,
        warmth: 0.0,
        seed: 42,
      };
    case "vignette":
      return {
        kind: "vignette",
        amount: 0.55,
        midpoint: 0.52,
        roundness: 0.35,
        feather: 0.45,
        color: null,
      };
    case "lens_distortion":
      return {
        kind: "lens_distortion",
        strength: -0.35,
        fisheye: 0.2,
        zoom: 1.0,
        chromatic: 0.25,
      };
    case "motion_blur":
      return {
        kind: "motion_blur",
        mode: "linear",
        amount: 0.45,
        angle: 0,
        centerX: 0.5,
        centerY: 0.5,
        samples: 14,
      };
    case "selective_color":
      return {
        kind: "selective_color",
        targetColor: [235, 58, 72],
        tolerance: 0.32,
        softness: 0.18,
        desaturateBg: 0.92,
        boostTarget: 0.22,
        invert: false,
      };
    case "oil_slick":
      return {
        kind: "oil_slick",
        thickness: 1.0,
        swirl: 0.65,
        scale: 1.0,
        iridescence: 0.85,
        edgeFlow: 0.55,
        wetContrast: 0.45,
        speed: 1.0,
        seed: 42,
      };
    case "lichtenberg":
      return {
        kind: "lichtenberg",
        style: "plasma_arc",
        layout: "radial",
        branching: 0.65,
        thickness: 1.8,
        growth: 1.0,
        imageGuide: 0.55,
        glow: 0.85,
        speed: 1.0,
        color: null,
        seed: 42,
      };
  }
}

const FALLBACK_CONFIG: PipelineConfig = {
  version: 2,
  mode: "dither",
  preAdjust: {
    brightness: 0,
    contrast: 0,
    gamma: 1,
    saturation: 0,
    invert: false,
  },
  algorithm: {
    id: "floyd_steinberg",
    scale: 1,
    cellSize: 4,
    threshold: 0,
    diffusionStrength: 1,
    serpentine: true,
    patternSpread: 0.85,
    glitchAmount: 0.55,
    glitchFrequency: 2.0,
    angle: 45,
  },
  color: {
    paletteId: "monochrome_1bit",
    customColors: null,
    depth: 2,
    mode: "luminance_ramp",
    rampBehavior: "interpolate",
    reverseRamp: false,
    preserveAlpha: true,
  },
  effectStack: [],
  temporal: {
    enabled: false,
    pattern: "blue_noise_shift",
    amount: 0.25,
    speed: 1.0,
    seed: 42,
  },
  timeline: {
    fps: 24,
    totalFrames: 48,
    trimStart: 0,
    trimEnd: 47,
    tracks: [],
  },
  ascii: {
    charsetId: "classic_standard",
    customChars: "",
    cellSize: 10,
    depth: 10,
    charOffset: 0,
    singleColor: null,
    bgColor: [10, 11, 14],
    neoGlow: {
      enabled: false,
      direction: 90,
      length: 0.25,
      brightness: 1.5,
      baseVisibility: 0.35,
      speed: 1.0,
      color: [120, 255, 130],
    },
  },
  shapeShifter: {
    cellSize: 12,
    distribution: "grid",
    jitter: 0.35,
    bgColor: [10, 11, 14],
    warpAmount: 0.35,
    warpFrequency: 2.0,
    lumaScale: false,
    edgeRotate: false,
    bands: [
      { id: "band_1", minLum: 0, maxLum: 0.33, shape: "dot", customShapeId: null, size: 0.45, rotation: 0, weight: 1, color: null },
      { id: "band_2", minLum: 0.33, maxLum: 0.67, shape: "diamond", customShapeId: null, size: 0.8, rotation: 0, weight: 1, color: null },
      { id: "band_3", minLum: 0.67, maxLum: 1, shape: "square", customShapeId: null, size: 0.95, rotation: 0, weight: 1, color: null },
    ],
    customShapes: [],
  },
  plotter: {
    algorithm: "line_raster",
    spacing: 7.0,
    minStroke: 0.6,
    maxStroke: 3.4,
    angle: 0,
    curvature: 0.45,
    iterations: 4,
    threshold: 0.08,
    invertTone: false,
    useSourceColor: true,
    syncPalette: true,
    paletteBg: true,
    inkPaletteSlot: null,
    inkColor: [22, 22, 26],
    bgColor: [246, 242, 232],
    drawProgress: 1.0,
  },
  generator: {
    enabled: false,
    kind: "kinetic_type",
    layout: "wave",
    lichtenbergLayout: "radial",
    text: "CHROMOTH",
    subtext: "SIGNAL LAB 04",
    scale: 1.0,
    speed: 1.0,
    distortion: 0.45,
    angle: 12,
    colorA: [244, 244, 240],
    colorB: [208, 255, 68],
    bgColor: [0, 0, 0],
    seed: 42,
  },
  riso: {
    paperStock: "warm_cream",
    customPaper: null,
    paperGrain: 0.35,
    cellSize: 5.0,
    overprint: 0.88,
    separation: "auto_spot",
    misregDrift: 0.0,
    stepFrames: 2,
    syncPalette: true,
    drums: [
      {
        id: "drum_1",
        inkId: "fluorescent_pink",
        name: "Fluorescent Pink",
        color: [255, 72, 176],
        enabled: true,
        density: 1.05,
        angle: 15,
        offsetX: 1.5,
        offsetY: -1.0,
        screen: "stochastic_grain",
      },
      {
        id: "drum_2",
        inkId: "federal_blue",
        name: "Federal Blue",
        color: [61, 85, 136],
        enabled: true,
        density: 1.05,
        angle: 75,
        offsetX: -1.5,
        offsetY: 1.0,
        screen: "stochastic_grain",
      },
      {
        id: "drum_3",
        inkId: "sunflower",
        name: "Sunflower",
        color: [255, 181, 17],
        enabled: true,
        density: 0.95,
        angle: 45,
        offsetX: 0.5,
        offsetY: 1.5,
        screen: "stochastic_grain",
      },
    ],
  },
  compositor: {
    blend: "normal",
    opacity: 1.0,
    mask: "none",
    maskThreshold: 0.45,
    maskSoftness: 0.18,
    invertMask: false,
  },
  camera: {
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
  },
};

export function App() {
  const [algorithms, setAlgorithms] = useState<AlgorithmDescriptor[]>([]);
  const [asciiCharsets, setAsciiCharsets] = useState<AsciiCharset[]>([]);
  const [risoInks, setRisoInks] = useState<RisoInkSpec[]>([]);
  const [palettes, setPalettes] = useState<Palette[]>([]);
  const [presets, setPresets] = useState<Preset[]>([]);
  const [config, setConfig] = useState<PipelineConfig>(FALLBACK_CONFIG);
  const [source, setSource] = useState<SourceInfo | null>(null);
  const [preview, setPreview] = useState<RenderPreviewResponse | null>(null);

  const [isRendering, setIsRendering] = useState(false);
  const [splitCompare, setSplitCompare] = useState(false);
  const [showExport, setShowExport] = useState(false);
  const [showAnimExport, setShowAnimExport] = useState(false);
  const [showBatch, setShowBatch] = useState(false);
  const [showPresets, setShowPresets] = useState(false);
  const [showTimeline, setShowTimeline] = useState(false);
  const [showRack, setShowRack] = useState(true);
  const [rackLayout, setRackLayout] = useState<"side" | "bottom">(() => {
    try {
      const saved = window.localStorage.getItem("chromoth.rackLayout");
      return saved === "side" ? "side" : "bottom";
    } catch {
      return "bottom";
    }
  });
  const [activeModule, setActiveModule] = useState<string>("engine");
  const [focusSeq, setFocusSeq] = useState(0);
  const [currentFrame, setCurrentFrame] = useState(0);
  const [isPlaying, setIsPlaying] = useState(false);
  const [cachedFrames, setCachedFrames] = useState<Set<number>>(() => new Set());
  const [audioTrack, setAudioTrack] = useState<AudioTrackInfo | null>(null);
  const [controlSocket, setControlSocket] = useState("");
  const [agentAction, setAgentAction] = useState<string | null>(null);
  const [paletteStudio, setPaletteStudio] = useState<{
    tab: PaletteStudioTab;
    palette: Palette;
  } | null>(null);
  const [busyAction, setBusyAction] = useState<string | null>(null);
  const [isStillExporting, setIsStillExporting] = useState(false);
  const exportModalSessionRef = useRef(0);
  const [isAnimExporting, setIsAnimExporting] = useState(false);
  const [animExportProgress, setAnimExportProgress] =
    useState<AnimationExportProgress | null>(null);
  const [lastAnimExport, setLastAnimExport] = useState<LastAnimExport | null>(() => {
    try {
      const raw = window.localStorage.getItem("chromoth.lastAnimExport");
      if (!raw) return null;
      const parsed = JSON.parse(raw) as LastAnimExport;
      if (parsed?.path && parsed?.format) return parsed;
    } catch {}
    return null;
  });
  const [toast, setToast] = useState<{ text: string; isError?: boolean } | null>(null);
  const [isNativeDragOver, setIsNativeDragOver] = useState(false);
  const [previewTier, setPreviewTier] = useState<PreviewQualityTier>("light");
  const [gpuInfo, setGpuInfo] = useState<GpuBackendInfo | null>(null);
  const [hwVideoProbe, setHwVideoProbe] = useState<HwVideoProbe | null>(null);
  const [perfPopoverOpen, setPerfPopoverOpen] = useState(false);
  const [sampleFootage, setSampleFootage] = useState<SampleFootageDescriptor[]>([]);
  const [activeFootageId, setActiveFootageId] = useState<string | null>("chiaroscuro_bust");
  const [loadingFootageId, setLoadingFootageId] = useState<string | null>(null);
  const [pinnedMediaLabel, setPinnedMediaLabel] = useState<string | null>(null);
  const [cvModels, setCvModels] = useState<CvModelInfo[]>([]);
  const [installingCvModel, setInstallingCvModel] = useState<CvModelId | null>(null);
  const [cvModelRev, setCvModelRev] = useState(0);

  const previewTierDim = (tier: PreviewQualityTier): number =>
    tier === "fast" ? 640 : tier === "light" ? 960 : 1600;
  const MAX_CACHE_FRAMES = 240;
  const MAX_CACHE_BYTES = 768 * 1024 * 1024;
  const previewByteSize = (p: RenderPreviewResponse): number =>
    (p.rgba?.byteLength ?? p.dataUrl.length) +
    (p.originalRgba?.byteLength ?? (p.originalDataUrl?.length ?? 0));

  const configCacheKey = useMemo(() => JSON.stringify(config), [config]);
  const activePaletteSig = useMemo(() => {
    const active = palettes.find((p) => p.id === config.color.paletteId);
    return active ? JSON.stringify(active.colors) : "";
  }, [palettes, config.color.paletteId]);
  const wantVideoSplitOrig = Boolean(splitCompare && source?.isVideo);
  const backendPrefKey = gpuInfo?.activePreference ?? "auto";
  const cacheSignature = `${source?.sourceId ?? 0}:${audioTrack?.audioRevision ?? 0}:${audioTrack?.name ?? ""}:${wantVideoSplitOrig ? 1 : 0}:${previewTier}:${backendPrefKey}:${cvModelRev}:${activePaletteSig}:${configCacheKey}`;

  const generationRef = useRef(0);
  const activeSourceIdRef = useRef(0);
  const activeSourceDimRef = useRef(0);
  const inFlightRef = useRef(false);
  const inFlightJobRef = useRef<{
    frameIndex: number;
    sig: string;
    tier: PreviewQualityTier;
    includeOriginal: boolean;
  } | null>(null);
  const isPlayingRef = useRef(isPlaying);
  isPlayingRef.current = isPlaying;
  const currentFrameRef = useRef(currentFrame);
  currentFrameRef.current = currentFrame;
  const getCurrentFrame = useCallback(() => currentFrameRef.current, []);
  const cacheUiCounterRef = useRef(0);
  const playbackNextFrameRef = useRef<((frame: number) => number) | null>(null);

  const frameCacheRef = useRef<{
    sig: string;
    frames: Map<number, RenderPreviewResponse>;
    totalBytes: number;
  }>({ sig: "", frames: new Map(), totalBytes: 0 });

  const pendingRenderRef = useRef<{
    sourceId: number;
    config: PipelineConfig;
    frameIndex: number;
    sig: string;
    playing: boolean;
    tier: PreviewQualityTier;
    includeOriginal: boolean;
    isPrefetch?: boolean;
  } | null>(null);

  const notify = useCallback((text: string, isError = false) => {
    setToast({ text, isError });
  }, []);

  useEffect(() => {
    if (!toast) return;
    const t = window.setTimeout(() => setToast(null), 3200);
    return () => window.clearTimeout(t);
  }, [toast]);

  // Invalidate RAM preview cache whenever source, audio track, or pipeline config changes
  useEffect(() => {
    if (frameCacheRef.current.sig !== cacheSignature) {
      frameCacheRef.current = { sig: cacheSignature, frames: new Map(), totalBytes: 0 };
      cacheUiCounterRef.current = 0;
      setCachedFrames((prev) => (prev.size === 0 ? prev : new Set()));
    }
  }, [cacheSignature]);

  useEffect(() => {
    if (!isPlaying && source) {
      void syncPlayhead(source.sourceId, currentFrameRef.current).catch(() => {});
      if (frameCacheRef.current.frames.size > 0) {
        setCachedFrames(new Set(frameCacheRef.current.frames.keys()));
      }
    }
  }, [isPlaying, source]);

  const flushRender = useCallback(
    async (
      sourceId: number,
      cfg: PipelineConfig,
      frameIndex: number,
      sig: string,
      playing: boolean,
      tier: PreviewQualityTier,
      includeOriginal: boolean,
      isPrefetch = false
    ) => {
      const desiredMaxDim = previewTierDim(tier);
      const targetDim = Math.min(
        activeSourceDimRef.current || desiredMaxDim,
        desiredMaxDim
      );

      const isFrameCachedAtTarget = (fIdx: number): RenderPreviewResponse | null => {
        if (frameCacheRef.current.sig !== sig) return null;
        const cached = frameCacheRef.current.frames.get(fIdx);
        if (!cached) return null;
        if (includeOriginal && !cached.originalDataUrl && !cached.originalRgba) return null;
        const cachedDim = Math.max(cached.width, cached.height);
        if ((playing && tier !== "hd") || cachedDim >= targetDim - 2) {
          return cached;
        }
        return null;
      };

      const makePrefetchJob = (
        fromJob: {
          sourceId: number;
          config: PipelineConfig;
          frameIndex: number;
          sig: string;
          playing: boolean;
          tier: PreviewQualityTier;
          includeOriginal: boolean;
        }
      ) => {
        if (!isPlayingRef.current || !playbackNextFrameRef.current) return null;
        const nextF = playbackNextFrameRef.current(fromJob.frameIndex);
        if (nextF === fromJob.frameIndex) return null;
        if (frameCacheRef.current.sig === fromJob.sig) {
          const hit = frameCacheRef.current.frames.get(nextF);
          if (hit && (!fromJob.includeOriginal || hit.originalDataUrl || hit.originalRgba)) {
            const hitDim = Math.max(hit.width, hit.height);
            const maxDim = previewTierDim(fromJob.tier);
            const tDim = Math.min(activeSourceDimRef.current || maxDim, maxDim);
            if ((fromJob.playing && fromJob.tier !== "hd") || hitDim >= tDim - 2) {
              return null;
            }
          }
        }
        return {
          sourceId: fromJob.sourceId,
          config: fromJob.config,
          frameIndex: nextF,
          sig: fromJob.sig,
          playing: true,
          tier: fromJob.tier,
          includeOriginal: fromJob.includeOriginal,
          isPrefetch: true,
        };
      };

      const cachedHit = isFrameCachedAtTarget(frameIndex);
      if (cachedHit) {
        if (!isPrefetch) {
          generationRef.current += 1;
          pendingRenderRef.current = null;
          setPreview(cachedHit);
          if (!playing) {
            void syncPlayhead(sourceId, frameIndex).catch(() => {});
          }
          if (playing && !inFlightRef.current) {
            const pf = makePrefetchJob({
              sourceId,
              config: cfg,
              frameIndex,
              sig,
              playing,
              tier,
              includeOriginal,
            });
            if (pf) {
              void flushRender(
                pf.sourceId,
                pf.config,
                pf.frameIndex,
                pf.sig,
                true,
                pf.tier,
                pf.includeOriginal,
                true
              );
            }
          }
        }
        return;
      }

      if (inFlightRef.current) {
        const curJob = inFlightJobRef.current;
        if (
          !isPrefetch &&
          curJob &&
          curJob.frameIndex === frameIndex &&
          curJob.sig === sig &&
          curJob.tier === tier &&
          curJob.includeOriginal === includeOriginal
        ) {
          pendingRenderRef.current = null;
          return;
        }
        if (isPrefetch && pendingRenderRef.current && !pendingRenderRef.current.isPrefetch) {
          return;
        }
        pendingRenderRef.current = {
          sourceId,
          config: cfg,
          frameIndex,
          sig,
          playing,
          tier,
          includeOriginal,
          isPrefetch,
        };
        return;
      }

      inFlightRef.current = true;
      if (!playing && !isPrefetch) {
        setIsRendering(true);
      }

      type RenderJob = {
        sourceId: number;
        config: PipelineConfig;
        frameIndex: number;
        sig: string;
        playing: boolean;
        tier: PreviewQualityTier;
        includeOriginal: boolean;
        isPrefetch?: boolean;
      };

      let current: RenderJob | null = {
        sourceId,
        config: cfg,
        frameIndex,
        sig,
        playing,
        tier,
        includeOriginal,
        isPrefetch,
      };

      try {
        while (current) {
          const job: RenderJob = current;
          pendingRenderRef.current = null;
          inFlightJobRef.current = {
            frameIndex: job.frameIndex,
            sig: job.sig,
            tier: job.tier,
            includeOriginal: job.includeOriginal,
          };

          const maxPreviewDim = previewTierDim(job.tier);
          const jobTargetDim = Math.min(
            activeSourceDimRef.current || maxPreviewDim,
            maxPreviewDim
          );

          if (frameCacheRef.current.sig === job.sig) {
            const cached = frameCacheRef.current.frames.get(job.frameIndex);
            if (cached && (!job.includeOriginal || cached.originalDataUrl || cached.originalRgba)) {
              const cachedDim = Math.max(cached.width, cached.height);
              if ((job.playing && job.tier !== "hd") || cachedDim >= jobTargetDim - 2) {
                if (!job.isPrefetch || currentFrameRef.current === job.frameIndex) {
                  setPreview(cached);
                }
                if (!job.playing && !job.isPrefetch) {
                  void syncPlayhead(job.sourceId, job.frameIndex).catch(() => {});
                }
                current = pendingRenderRef.current ?? (job.isPrefetch ? null : makePrefetchJob(job));
                continue;
              }
            }
          }

          const gen = ++generationRef.current;

          try {
            const res = await renderPreview({
              sourceId: job.sourceId,
              generation: gen,
              config: job.config,
              frameIndex: job.frameIndex,
              maxPreviewDim,
              includeOriginal: job.includeOriginal,
            });

            if (!res.stale && res.sourceId === activeSourceIdRef.current) {
              if (frameCacheRef.current.sig === job.sig && !res.isApproximateFeedback) {
                const cache = frameCacheRef.current;
                const frames = cache.frames;
                const existing = frames.get(job.frameIndex);
                const existingDim = existing ? Math.max(existing.width, existing.height) : 0;
                const nextDim = Math.max(res.width, res.height);
                if (!existing || nextDim >= existingDim) {
                  const newBytes = previewByteSize(res);
                  const oldBytes = existing ? previewByteSize(existing) : 0;
                  cache.totalBytes = Math.max(0, cache.totalBytes - oldBytes) + newBytes;
                  while (
                    frames.size > 0 &&
                    ((!existing && frames.size >= MAX_CACHE_FRAMES) ||
                      cache.totalBytes > MAX_CACHE_BYTES)
                  ) {
                    const oldest = frames.keys().next().value;
                    if (oldest === undefined || oldest === job.frameIndex) break;
                    const evicted = frames.get(oldest);
                    frames.delete(oldest);
                    if (evicted) {
                      cache.totalBytes = Math.max(0, cache.totalBytes - previewByteSize(evicted));
                    }
                  }
                  frames.set(job.frameIndex, res);
                  cacheUiCounterRef.current += 1;
                  if (!isPlayingRef.current || cacheUiCounterRef.current % 4 === 0) {
                    setCachedFrames(new Set(frames.keys()));
                  }
                }
              }

              if (
                (!job.isPrefetch && res.generation === generationRef.current) ||
                (job.isPrefetch &&
                  frameCacheRef.current.sig === job.sig &&
                  currentFrameRef.current === job.frameIndex)
              ) {
                setPreview(res);
              }
            }
          } catch (err) {
            if (!job.isPrefetch) {
              notify(`Render failed: ${String(err)}`, true);
            }
          }

          current = pendingRenderRef.current ?? (job.isPrefetch ? null : makePrefetchJob(job));
        }
      } finally {
        inFlightRef.current = false;
        inFlightJobRef.current = null;
        setIsRendering(false);
      }
    },
    [notify]
  );

  const applySource = useCallback(
    (
      info: SourceInfo,
      opts?: {
        keepGenerator?: boolean;
        sampleId?: string | null;
        isUserMedia?: boolean;
        autoPlay?: boolean;
      }
    ) => {
      activeSourceIdRef.current = info.sourceId;
      activeSourceDimRef.current = Math.max(info.width, info.height);
      generationRef.current = 0;
      pendingRenderRef.current = null;
      frameCacheRef.current = { sig: "", frames: new Map(), totalBytes: 0 };
      setCachedFrames(new Set());
      setIsPlaying(Boolean(opts?.autoPlay));
      setCurrentFrame(0);
      setAudioTrack(info.audioTrack ?? null);
      setSource(info);
      setPreview(null);
      if (opts?.sampleId !== undefined) {
        setActiveFootageId(opts.sampleId);
      } else {
        setActiveFootageId(null);
        if (opts?.isUserMedia !== false) {
          setPinnedMediaLabel(info.name);
        }
      }
      if (info.isVideo) {
        setShowTimeline(true);
      }
      setConfig((prev) => {
        const shouldDisableGen = !opts?.keepGenerator && Boolean(prev.generator?.enabled);
        if (!info.isVideo && !shouldDisableGen) return prev;
        return {
          ...prev,
          ...(shouldDisableGen
            ? { generator: { ...prev.generator, enabled: false } }
            : {}),
          ...(info.isVideo
            ? (() => {
                const nextEnd = Math.max(0, info.frameCount - 1);
                const resized = resizeTimelineTracksWithFades(prev, nextEnd);
                return {
                  timeline: {
                    ...prev.timeline,
                    fps: Number(info.fps.toFixed(3)),
                    totalFrames: info.frameCount,
                    trimStart: 0,
                    trimEnd: nextEnd,
                    tracks: resized.tracks,
                    ...(resized.ditherFade !== undefined
                      ? { ditherFade: resized.ditherFade }
                      : {}),
                  },
                };
              })()
            : {}),
        };
      });
    },
    []
  );

  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const [meta, startupPath, models, gpu, hwVid, footage] = await Promise.all([
          getMetadata(),
          getStartupFile().catch(() => null),
          getCvModelsStatus().catch(() => [] as CvModelInfo[]),
          getGpuBackendInfo().catch(() => null),
          getHwVideoProbe().catch(() => null),
          listSampleFootage().catch(() => [] as SampleFootageDescriptor[]),
        ]);
        if (cancelled) return;
        setAlgorithms(meta.algorithms);
        setAsciiCharsets(meta.asciiCharsets);
        setRisoInks(meta.risoInks ?? []);
        setCvModels(models);
        if (gpu) setGpuInfo(gpu);
        if (hwVid) setHwVideoProbe(hwVid);
        setSampleFootage(footage);
        setPalettes(meta.palettes);
        setPresets(meta.presets);
        setControlSocket(meta.controlSocket);
        setConfig(meta.defaultConfig);

        if (startupPath) {
          void clearStartupFile().catch(() => {});
          const lower = startupPath.toLowerCase();
          try {
            if (lower.endsWith(".chromoth") || lower.endsWith(".dproj")) {
              const res = await openProjectPath(startupPath);
              if (cancelled) return;
              setPalettes(res.palettes);
              setConfig(res.config);
              applySource(res.source, { keepGenerator: true });
              notify(`Opened project "${res.source.name}"`);
              return;
            }
            const isVid = /\.(mp4|mov|webm|mkv|avi|gif)$/i.test(lower);
            let info: SourceInfo;
            if (isVid) {
              try {
                info = await loadVideoPath(startupPath, false);
              } catch {
                info = await loadImagePath(startupPath);
              }
            } else {
              info = await loadImagePath(startupPath);
            }
            if (cancelled) return;
            applySource(info);
            notify(`Loaded ${info.name} (${info.width}×${info.height})`);
            return;
          } catch (openErr) {
            if (!cancelled) {
              notify(`Startup file open failed: ${String(openErr)}`, true);
            }
          }
        }

        const sample = await loadSampleFootage("chiaroscuro_bust");
        if (cancelled) return;
        applySource(sample, { sampleId: "chiaroscuro_bust", isUserMedia: false });
      } catch (err) {
        if (!cancelled) {
          notify(`Engine init error: ${String(err)}`, true);
        }
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [applySource, notify]);

  useEffect(() => {
    if (!source) return;
    void flushRender(
      source.sourceId,
      config,
      currentFrame,
      cacheSignature,
      isPlaying,
      previewTier,
      wantVideoSplitOrig
    );
  }, [
    source,
    config,
    currentFrame,
    cacheSignature,
    isPlaying,
    previewTier,
    wantVideoSplitOrig,
    flushRender,
  ]);

  // Keep backend UI flags mirrored for `chromoth live state`
  useEffect(() => {
    void syncUiState(splitCompare, showTimeline).catch(() => {});
  }, [splitCompare, showTimeline]);

  // Listen for Live Desktop Control mutations from `chromoth live ...` / external agents
  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    let clearTimer: number | undefined;
    void listen<AgentSyncPayload>("chromoth://agent-sync", (event) => {
      if (disposed) return;
      const p = event.payload;
      setPalettes(p.palettes);
      setPresets(p.presets);
      setConfig(p.config);
      setSplitCompare(p.splitCompare);
      setShowTimeline(p.showTimeline);
      if (p.source) {
        applySource(p.source, {
          keepGenerator: true,
          isUserMedia: p.action !== "load_sample",
        });
      }
      setCurrentFrame(p.currentFrame);
      setAgentAction(p.action);
      if (clearTimer) window.clearTimeout(clearTimer);
      clearTimer = window.setTimeout(() => setAgentAction(null), 2600);
    }).then((fn) => {
      if (disposed) {
        fn();
      } else {
        unlisten = fn;
      }
    });
    return () => {
      disposed = true;
      if (clearTimer) window.clearTimeout(clearTimer);
      unlisten?.();
    };
  }, [applySource]);

  // Listen for non-blocking background animation export progress events
  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void listen<AnimationExportProgress>("chromoth://export-progress", (event) => {
      if (disposed) return;
      setAnimExportProgress(event.payload);
    }).then((fn) => {
      if (disposed) {
        fn();
      } else {
        unlisten = fn;
      }
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  // Clock-paced rAF playback loop with RAM preview caching + Ping-Pong & Seamless Crossfade support:
  // - Pass 1 (warming cache): waits for in-flight backend frame before stepping so frames never drop
  //   and sequential FeedbackLoop/Datamosh chains stay unbroken.
  // - Pass 2+ (RAM cached): advances straight from frameCacheRef at locked wall-clock FPS.
  const playDirRef = useRef<1 | -1>(1);
  useEffect(() => {
    if (!isPlaying || !source) return;
    const fps = Math.max(1, config.timeline.fps);
    const frameInterval = 1000 / fps;
    const trimStart = Math.max(0, config.timeline.trimStart);
    const rawTrimEnd = Math.max(trimStart, config.timeline.trimEnd);
    const loopMode = config.timeline.loopMode ?? "normal";
    const videoOverlap =
      loopMode === "seamless_crossfade" && source.isVideo
        ? effectiveLoopBlend(
            rawTrimEnd - trimStart + 1,
            config.timeline.loopBlendFrames ?? 16,
            true
          )
        : 0;
    const trimEnd = Math.max(trimStart, rawTrimEnd - videoOverlap);
    const span = Math.max(1, trimEnd - trimStart + 1);
    playDirRef.current = 1;

    const stepFrame = (cur: number, steps: number): number => {
      if (span <= 1) return trimStart;
      if (loopMode === "ping_pong") {
        let f = Math.max(trimStart, Math.min(trimEnd, cur));
        let dir = playDirRef.current;
        for (let s = 0; s < steps; s++) {
          if (f + dir > trimEnd) {
            dir = -1;
          } else if (f + dir < trimStart) {
            dir = 1;
          }
          f += dir;
        }
        playDirRef.current = dir;
        return f;
      }
      const offset = Math.max(0, cur - trimStart);
      return trimStart + ((offset + steps) % span);
    };

    const peekNextFrame = (cur: number): number => {
      if (span <= 1) return trimStart;
      if (loopMode === "ping_pong") {
        let dir = playDirRef.current;
        if (cur + dir > trimEnd) dir = -1;
        else if (cur + dir < trimStart) dir = 1;
        return Math.max(trimStart, Math.min(trimEnd, cur + dir));
      }
      return cur >= trimEnd ? trimStart : cur + 1;
    };
    playbackNextFrameRef.current = peekNextFrame;

    let rafId = 0;
    let lastTick = performance.now();
    let accum = 0;

    const tick = (now: number) => {
      const dt = Math.min(100, Math.max(0, now - lastTick));
      lastTick = now;

      const cur = currentFrameRef.current;
      const previewNext = peekNextFrame(cur);
      const nextCached =
        frameCacheRef.current.sig === cacheSignature &&
        frameCacheRef.current.frames.has(previewNext);
      const waitingOnDifferentFrame =
        inFlightRef.current && inFlightJobRef.current?.frameIndex !== previewNext;

      if (waitingOnDifferentFrame && !nextCached) {
        accum = Math.min(accum + dt, frameInterval);
      } else {
        accum += dt;
        if (accum >= frameInterval) {
          const steps = nextCached ? Math.min(4, Math.floor(accum / frameInterval)) : 1;
          accum = nextCached
            ? accum % frameInterval
            : Math.min(accum - frameInterval, frameInterval * 0.5);
          const target = stepFrame(cur, steps);
          currentFrameRef.current = target;
          setCurrentFrame(target);
        }
      }

      rafId = window.requestAnimationFrame(tick);
    };

    rafId = window.requestAnimationFrame(tick);
    return () => {
      playbackNextFrameRef.current = null;
      window.cancelAnimationFrame(rafId);
    };
  }, [
    isPlaying,
    source,
    cacheSignature,
    config.timeline.fps,
    config.timeline.trimStart,
    config.timeline.trimEnd,
    config.timeline.loopMode,
    config.timeline.loopBlendFrames,
  ]);

  const handleOpenVideo = useCallback(async () => {
    setBusyAction("video");
    try {
      const info = await openVideoDialog(false);
      if (info) {
        applySource(info);
        const truncNote = info.truncated ? " (capped to 240f preview)" : "";
        notify(
          `Loaded video ${info.name}: ${info.frameCount}f @ ${Math.round(info.fps)}fps${truncNote}`
        );
      }
    } catch (err) {
      notify(`Video import failed: ${String(err)}`, true);
    } finally {
      setBusyAction(null);
    }
  }, [applySource, notify]);

  const handleExportAnimation = useCallback(
    async (
      format: AnimationExportFormat,
      fps: number,
      startFrame: number,
      endFrame: number,
      directPath?: string,
      hwEncode: "auto" | "off" = "auto"
    ) => {
      if (!source || isAnimExporting) return;
      const stem =
        source.name.replace(/\.[^.]+$/, "").replace(/\s+/g, "-").toLowerCase() ||
        "chromoth";
      const lastDir = lastAnimExport?.path
        ? lastAnimExport.path.replace(/[\\/][^\\/]+$/, "")
        : null;
      const path =
        directPath ?? (await pickAnimationExportPath(stem, format, lastDir));
      if (!path) return;

      // Close modal immediately so background rendering never traps the UI
      setShowAnimExport(false);
      setIsAnimExporting(true);
      setAnimExportProgress({
        phase: "rendering",
        completed: 0,
        total: Math.max(1, endFrame - startFrame + 1),
        percent: 0,
        path,
        format,
      });

      try {
        const res = await exportAnimation({
          sourceId: source.sourceId,
          path,
          config,
          format,
          fps,
          startFrame,
          endFrame,
          hwEncode,
        });
        const remembered: LastAnimExport = { format, fps, path: res.path };
        setLastAnimExport(remembered);
        try {
          window.localStorage.setItem(
            "chromoth.lastAnimExport",
            JSON.stringify(remembered)
          );
        } catch {}
        const mb = (res.bytesWritten / (1024 * 1024)).toFixed(2);
        const fileLabel = res.path.split(/[\\/]/).pop() ?? res.path;
        notify(`Exported ${fileLabel} (${res.framesExported}f · ${mb} MB)`);
      } catch (err) {
        const msg = String(err);
        if (msg.toLowerCase().includes("cancel")) {
          notify("Animation export cancelled");
        } else {
          notify(`Animation export failed: ${msg}`, true);
        }
      } finally {
        setIsAnimExporting(false);
        setAnimExportProgress(null);
      }
    },
    [source, config, isAnimExporting, lastAnimExport, notify]
  );

  const handleQuickReExportAnim = useCallback(() => {
    if (!source || !lastAnimExport) {
      setShowAnimExport(true);
      return;
    }
    const rawFps = config.timeline.fps || lastAnimExport.fps || 24;
    const fps = Number(rawFps.toFixed(3));
    void handleExportAnimation(
      lastAnimExport.format,
      fps,
      config.timeline.trimStart,
      config.timeline.trimEnd,
      lastAnimExport.path
    );
  }, [source, lastAnimExport, config.timeline, handleExportAnimation]);

  const handleOpenFile = useCallback(async () => {
    try {
      const info = await openImageDialog();
      if (info) {
        applySource(info);
        notify(`Loaded ${info.name} (${info.width}×${info.height})`);
      }
    } catch (err) {
      notify(`Open failed: ${String(err)}`, true);
    }
  }, [applySource, notify]);

  const handleDropFile = useCallback(
    async (file: File) => {
      try {
        const buf = new Uint8Array(await file.arrayBuffer());
        const info = await loadImageBytes(buf, file.name);
        setConfig((prev) =>
          prev.generator?.enabled
            ? { ...prev, generator: { ...prev.generator, enabled: false } }
            : prev
        );
        applySource(info);
        notify(`Loaded ${info.name} (${info.width}×${info.height})`);
      } catch (err) {
        notify(`Import failed: ${String(err)}`, true);
      }
    },
    [applySource, notify]
  );

  const handleDropPath = useCallback(
    async (rawPath: string) => {
      const path = rawPath.trim();
      if (!path) return;
      const lower = path.toLowerCase();
      try {
        if (lower.endsWith(".chromoth") || lower.endsWith(".dproj")) {
          const res = await openProjectPath(path);
          setPalettes(res.palettes);
          setConfig(res.config);
          applySource(res.source, { keepGenerator: true });
          notify(`Opened project "${res.source.name}"`);
          return;
        }
        const isVideoExt = /\.(mp4|mov|webm|mkv|avi)$/.test(lower);
        const isGif = lower.endsWith(".gif");
        if (isVideoExt || isGif) {
          setBusyAction("open_video");
          try {
            const info = await loadVideoPath(path, false);
            setConfig((prev) =>
              prev.generator?.enabled
                ? { ...prev, generator: { ...prev.generator, enabled: false } }
                : prev
            );
            applySource(info);
            notify(
              `Loaded ${info.name} (${info.frameCount}f @ ${Math.round(info.fps)}fps)`
            );
            return;
          } catch (videoErr) {
            if (!isGif) throw videoErr;
          } finally {
            setBusyAction(null);
          }
        }
        const info = await loadImagePath(path);
        setConfig((prev) =>
          prev.generator?.enabled
            ? { ...prev, generator: { ...prev.generator, enabled: false } }
            : prev
        );
        applySource(info);
        notify(`Loaded ${info.name} (${info.width}×${info.height})`);
      } catch (err) {
        notify(`Drop import failed: ${String(err)}`, true);
      }
    },
    [applySource, notify]
  );

  // Native Tauri v2 OS file drag-and-drop (reliable on Linux/Wayland, macOS, and Windows)
  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void getCurrentWebview()
      .onDragDropEvent((event) => {
        if (disposed) return;
        const payload = event.payload;
        if (payload.type === "enter" || payload.type === "over") {
          setIsNativeDragOver(true);
        } else if (payload.type === "leave") {
          setIsNativeDragOver(false);
        } else if (payload.type === "drop") {
          setIsNativeDragOver(false);
          const first = payload.paths?.[0];
          if (first) {
            void handleDropPath(first);
          }
        }
      })
      .then((fn) => {
        if (disposed) {
          fn();
        } else {
          unlisten = fn;
        }
      })
      .catch(() => {});
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [handleDropPath]);

  const handlePasteClipboard = useCallback(async () => {
    try {
      const info = await pasteClipboardImage();
      applySource(info);
      notify(`Pasted image (${info.width}×${info.height})`);
    } catch (err) {
      notify(String(err), true);
    }
  }, [applySource, notify]);

  const handleLoadSample = useCallback(async () => {
    try {
      const info = await loadSampleFootage("chiaroscuro_bust");
      applySource(info, { sampleId: "chiaroscuro_bust", isUserMedia: false });
      setConfig((prev) => ({
        ...prev,
        generator: { ...prev.generator, enabled: false },
      }));
      notify("Loaded Chiaroscuro Marble Bust");
    } catch (err) {
      notify(String(err), true);
    }
  }, [applySource, notify]);

  const handleNewGeneratorCanvas = useCallback(async () => {
    try {
      const info = await loadGeneratorCanvas(1024, 1024);
      applySource(info, { keepGenerator: true, isUserMedia: false });
      setConfig((prev) => ({
        ...prev,
        generator: { ...prev.generator, enabled: true },
      }));
      setShowRack(true);
      setActiveModule("source");
      setFocusSeq((s) => s + 1);
      notify("Created Live Generator Canvas (1024×1024)");
    } catch (err) {
      notify(String(err), true);
    }
  }, [applySource, notify]);

  const handleImportAudio = useCallback(async () => {
    const reqSourceId = activeSourceIdRef.current;
    try {
      const info = await openAudioDialog(
        config.timeline.fps || 24,
        Math.max(48, config.timeline.totalFrames),
        reqSourceId || undefined
      );
      if (info && activeSourceIdRef.current === reqSourceId) {
        setAudioTrack(info);
        notify(`Loaded audio "${info.name}" (${info.frameCount} envelope frames)`);
      }
    } catch (err) {
      notify(`Audio import failed: ${String(err)}`, true);
    }
  }, [config.timeline.fps, config.timeline.totalFrames, notify]);

  const handleClearAudio = useCallback(async () => {
    try {
      await clearAudioTrack();
      setAudioTrack(null);
      notify("Cleared audio reactivity track");
    } catch (err) {
      notify(String(err), true);
    }
  }, [notify]);

  const handleCopyClipboard = useCallback(async () => {
    if (!source) return;
    setBusyAction("copy");
    try {
      const res = await copyRenderedToClipboard(source.sourceId, config, currentFrameRef.current);
      notify(`Copied full-res ${res.width}×${res.height} to clipboard`);
    } catch (err) {
      notify(`Clipboard copy failed: ${String(err)}`, true);
    } finally {
      setBusyAction(null);
    }
  }, [source, config, notify]);

  const openExportStudio = useCallback(() => {
    exportModalSessionRef.current += 1;
    setPerfPopoverOpen(false);
    setShowExport(true);
  }, []);

  const exportInFlightRef = useRef(false);

  const handleExport = useCallback(
    async (format: ExportFormat, upscaleFactor: number, closeModalOnSuccess = true) => {
      if (!source || exportInFlightRef.current) return;
      const modalSession = exportModalSessionRef.current;
      exportInFlightRef.current = true;
      setIsStillExporting(true);
      try {
        const stem = source.name.replace(/\.[^.]+$/, "").replace(/\s+/g, "-").toLowerCase();
        const path = await pickExportPath(stem || "chromoth", format);
        if (!path) return;
        const res = await exportRenderedImage({
          sourceId: source.sourceId,
          path,
          config,
          format,
          upscaleFactor,
          frameIndex: currentFrameRef.current,
        });
        if (closeModalOnSuccess && exportModalSessionRef.current === modalSession) {
          setShowExport(false);
        }
        const kb = (res.bytesWritten / 1024).toFixed(1);
        notify(`Saved ${res.width}×${res.height} (${kb} KB)`);
      } catch (err) {
        notify(`Export failed: ${String(err)}`, true);
      } finally {
        exportInFlightRef.current = false;
        setIsStillExporting(false);
      }
    },
    [source, config, notify]
  );

  const handleExportSvg = useCallback(
    async (mode: SvgExportMode, closeModalOnSuccess = true) => {
      if (!source || exportInFlightRef.current) return;
      const modalSession = exportModalSessionRef.current;
      exportInFlightRef.current = true;
      const stem =
        source.name.replace(/\.[^.]+$/, "").replace(/\s+/g, "-").toLowerCase() ||
        "chromoth";
      setIsStillExporting(true);
      try {
        const res = await exportSvgWithDialog({
          sourceId: source.sourceId,
          stem,
          config,
          mode,
          frameIndex: currentFrameRef.current,
        });
        if (!res) return;
        if (closeModalOnSuccess && exportModalSessionRef.current === modalSession) {
          setShowExport(false);
        }
        const kb = (res.bytesWritten / 1024).toFixed(1);
        notify(
          `Saved SVG (${res.layerCount} layer(s), ${res.contourCount} contours, ${kb} KB)`
        );
      } catch (err) {
        notify(`SVG export failed: ${String(err)}`, true);
      } finally {
        exportInFlightRef.current = false;
        setIsStillExporting(false);
      }
    },
    [source, config, notify]
  );

  const handleSaveProject = useCallback(async () => {
    if (!source) return;
    const hasMultiFrameVideo = Boolean(source.isVideo && source.frameCount > 1);
    const hasAudio = Boolean(audioTrack);
    try {
      if (hasMultiFrameVideo || hasAudio) {
        const omitted: string[] = [];
        if (hasMultiFrameVideo) omitted.push(`${source.frameCount} video frames`);
        if (hasAudio) omitted.push(`imported audio reactivity ("${audioTrack!.name}")`);
        // Tauri's dialog plugin overrides window.confirm to return a Promise<boolean> on Linux
        const ok = await Promise.resolve(
          window.confirm(
            `Project bundles (.chromoth) currently save only a single still-frame PNG and pipeline config (${omitted.join(" and ")} will not be embedded). Continue saving project?`
          )
        );
        if (!ok) return;
      }
      const stem =
        source.name.replace(/\.[^.]+$/, "").replace(/\s+/g, "-").toLowerCase() ||
        "chromoth";
      const res = await saveProjectWithDialog(source.sourceId, stem, config);
      if (res) {
        const kb = (res.bytesWritten / 1024).toFixed(1);
        notify(
          hasMultiFrameVideo
            ? `Saved still-frame project (frame 1, ${kb} KB)`
            : hasAudio
            ? `Saved project without embedded audio (${kb} KB)`
            : `Saved project (${kb} KB)`
        );
      }
    } catch (err) {
      notify(`Project save failed: ${String(err)}`, true);
    }
  }, [source, audioTrack, config, notify]);

  const handleOpenProject = useCallback(async () => {
    try {
      const res = await openProjectWithDialog();
      if (!res) return;
      setPalettes(res.palettes);
      setConfig(res.config);
      applySource(res.source, { keepGenerator: true });
      notify(`Opened project "${res.source.name}"`);
    } catch (err) {
      notify(`Project open failed: ${String(err)}`, true);
    }
  }, [applySource, notify]);

  const paletteStudioBackupRef = useRef<{
    customColors: RgbTriple[] | null;
    depth: number;
  } | null>(null);

  const handleOpenPaletteStudio = useCallback(
    (tab: PaletteStudioTab, pal?: Palette) => {
      const basePal =
        pal ??
        palettes.find((p) => p.id === config.color.paletteId) ??
        palettes[0];
      if (!basePal) return;
      const initialPal: Palette =
        tab === "editor" && config.color.customColors && config.color.customColors.length > 0
          ? {
              id: "",
              name: `${basePal.name} (Custom)`,
              category: "User",
              colors: config.color.customColors,
              builtin: false,
            }
          : basePal;
      paletteStudioBackupRef.current = {
        customColors: config.color.customColors,
        depth: config.color.depth,
      };
      setPaletteStudio({ tab, palette: initialPal });
    },
    [palettes, config.color.paletteId, config.color.customColors, config.color.depth]
  );

  const handleLivePreviewColors = useCallback((colors: RgbTriple[] | null) => {
    setConfig((prev) => {
      if (colors === null) {
        const backup = paletteStudioBackupRef.current;
        if (backup) {
          return {
            ...prev,
            color: {
              ...prev.color,
              customColors: backup.customColors,
              depth: backup.depth,
            },
          };
        }
        return {
          ...prev,
          color: { ...prev.color, customColors: null },
        };
      }
      return {
        ...prev,
        color: {
          ...prev.color,
          customColors: colors,
          depth: Math.max(2, Math.min(32, colors.length)),
        },
      };
    });
  }, []);

  const handleSavePalette = useCallback(
    async (palette: Palette) => {
      try {
        const res = await saveUserPalette(palette);
        paletteStudioBackupRef.current = null;
        setPalettes(res.palettes);
        setConfig((prev) => ({
          ...prev,
          color: {
            ...prev.color,
            paletteId: res.saved.id,
            customColors: null,
            depth: Math.max(2, Math.min(32, res.saved.colors.length)),
          },
        }));
        notify(`Saved palette "${res.saved.name}"`);
      } catch (err) {
        notify(`Save failed: ${String(err)}`, true);
        throw err;
      }
    },
    [notify]
  );

  const handleDeletePalette = useCallback(
    async (paletteId: string) => {
      try {
        const updated = await deleteUserPalette(paletteId);
        setPalettes(updated);
        setConfig((prev) => {
          if (prev.color.paletteId !== paletteId) return prev;
          const next = updated[0];
          return {
            ...prev,
            color: {
              ...prev.color,
              paletteId: next?.id ?? "monochrome_1bit",
              customColors: null,
              depth: next ? Math.max(2, Math.min(32, next.colors.length)) : 2,
            },
          };
        });
        notify("Deleted user palette");
      } catch (err) {
        notify(`Delete failed: ${String(err)}`, true);
      }
    },
    [notify]
  );

  const handleImportPalette = useCallback(async () => {
    try {
      const res = await openImportPaletteDialog();
      if (!res) return;
      setPalettes(res.palettes);
      if (res.imported.length > 0) {
        const first = res.imported[0];
        setConfig((prev) => ({
          ...prev,
          color: {
            ...prev.color,
            paletteId: first.id,
            customColors: null,
            depth: Math.max(2, Math.min(32, first.colors.length)),
          },
        }));
      }
      const skipNote =
        res.skipped.length > 0 ? ` (${res.skipped.length} skipped)` : "";
      notify(`Imported ${res.imported.length} palette(s)${skipNote}`);
    } catch (err) {
      notify(`Import failed: ${String(err)}`, true);
    }
  }, [notify]);

  const handleApplyPreset = useCallback(
    (preset: Preset) => {
      setConfig({
        ...preset.config,
        color: { ...preset.config.color },
      });
      notify(`Applied preset "${preset.name}"`);
    },
    [notify]
  );

  const handleSavePreset = useCallback(
    async (preset: Preset) => {
      try {
        const res = await saveUserPreset(preset);
        setPresets(res.presets);
        notify(`Saved preset "${res.saved.name}"`);
      } catch (err) {
        notify(`Preset save failed: ${String(err)}`, true);
        throw err;
      }
    },
    [notify]
  );

  const handleDeletePreset = useCallback(
    async (presetId: string) => {
      try {
        const updated = await deleteUserPreset(presetId);
        setPresets(updated);
        notify("Deleted user preset");
      } catch (err) {
        notify(`Preset delete failed: ${String(err)}`, true);
      }
    },
    [notify]
  );

  const handleImportPreset = useCallback(async () => {
    try {
      const res = await openImportPresetDialog();
      if (!res) return;
      setPresets(res.presets);
      setConfig({
        ...res.saved.config,
        color: { ...res.saved.config.color },
      });
      notify(`Imported & applied preset "${res.saved.name}"`);
    } catch (err) {
      notify(`Preset import failed: ${String(err)}`, true);
    }
  }, [notify]);

  const handleExportAsciiTxt = useCallback(async (): Promise<boolean> => {
    if (!source || exportInFlightRef.current) return false;
    exportInFlightRef.current = true;
    const stem =
      source.name.replace(/\.[^.]+$/, "").replace(/\s+/g, "-").toLowerCase() || "chromoth";
    setIsStillExporting(true);
    try {
      const res = await exportAsciiTxtWithDialog(source.sourceId, stem, config, currentFrameRef.current);
      if (res) {
        notify(`Saved ASCII .TXT (${(res.bytesWritten / 1024).toFixed(1)} KB)`);
        return true;
      }
      return false;
    } catch (err) {
      notify(`TXT export failed: ${String(err)}`, true);
      return false;
    } finally {
      exportInFlightRef.current = false;
      setIsStillExporting(false);
    }
  }, [source, config, notify]);

  const handleImportCustomShape = useCallback(async () => {
    try {
      const shape = await importCustomShapeDialog();
      if (!shape) return;
      setConfig((prev) => ({
        ...prev,
        shapeShifter: {
          ...prev.shapeShifter,
          customShapes: [...prev.shapeShifter.customShapes, shape],
        },
      }));
      notify(`Imported custom shape "${shape.name}"`);
    } catch (err) {
      notify(`Shape import failed: ${String(err)}`, true);
    }
  }, [notify]);

  const handleRandomizeAlgorithm = useCallback(() => {
    if (algorithms.length === 0) return;
    const pick = algorithms[Math.floor(Math.random() * algorithms.length)];
    const randomScale = [1, 2, 3, 4, 6][Math.floor(Math.random() * 5)];
    setConfig((prev) => ({
      ...prev,
      algorithm: {
        ...prev.algorithm,
        id: pick.id,
        scale: randomScale,
      },
    }));
  }, [algorithms]);

  const handleShuffleSliders = useCallback(() => {
    const rand = (min: number, max: number, step: number) => {
      const steps = Math.floor((max - min) / step);
      return Number((min + Math.floor(Math.random() * (steps + 1)) * step).toFixed(2));
    };
    setConfig((prev) => ({
      ...prev,
      preAdjust: {
        ...prev.preAdjust,
        brightness: rand(-0.26, 0.26, 0.02),
        contrast: rand(-0.1, 0.55, 0.02),
        gamma: rand(0.7, 1.45, 0.05),
      },
      algorithm: {
        ...prev.algorithm,
        scale: Math.round(rand(1, 6, 1)),
        cellSize: rand(2, 10, 0.5),
        threshold: rand(-0.2, 0.2, 0.02),
        diffusionStrength: rand(0.6, 1.45, 0.05),
        patternSpread: rand(0.55, 1.0, 0.05),
      },
    }));
  }, []);

  useEffect(() => {
    const anyModalOpen =
      showExport || showAnimExport || showBatch || showPresets || paletteStudio !== null;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.repeat) return;
      const target = e.target as HTMLElement | null;
      if (
        target instanceof HTMLInputElement ||
        target instanceof HTMLTextAreaElement ||
        target instanceof HTMLSelectElement ||
        target?.isContentEditable
      ) {
        return;
      }
      if (anyModalOpen) {
        return;
      }
      const mod = e.ctrlKey || e.metaKey;
      if (mod && e.key.toLowerCase() === "o") {
        e.preventDefault();
        void handleOpenFile();
      } else if (mod && e.key.toLowerCase() === "v") {
        e.preventDefault();
        void handlePasteClipboard();
      } else if (mod && e.key.toLowerCase() === "c") {
        // Never hijack normal text copying when the user has a text selection
        if (window.getSelection()?.toString()) return;
        e.preventDefault();
        void handleCopyClipboard();
      } else if (mod && e.shiftKey && e.key.toLowerCase() === "e") {
        e.preventDefault();
        if (source) setShowAnimExport(true);
      } else if (mod && e.key.toLowerCase() === "e") {
        e.preventDefault();
        if (source) openExportStudio();
      } else if (
        document.querySelector(".pb-popover, .rk-up-popover, .tl-dd-menu, .tl-add-menu")
      ) {
        return;
      } else if (!mod && e.key.toLowerCase() === "b") {
        setSplitCompare((v) => !v);
      } else if (!mod && e.key.toLowerCase() === "p") {
        setShowPresets((v) => !v);
      } else if (!mod && e.key.toLowerCase() === "t") {
        setShowTimeline((v) => !v);
      } else if (!mod && !e.shiftKey && e.key.toLowerCase() === "r") {
        setShowRack((v) => !v);
      } else if (
        !mod &&
        e.code === "Space" &&
        !(target instanceof HTMLButtonElement)
      ) {
        e.preventDefault();
        setIsPlaying((v) => !v);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    handleOpenFile,
    handlePasteClipboard,
    handleCopyClipboard,
    openExportStudio,
    source,
    showExport,
    showAnimExport,
    showBatch,
    showPresets,
    paletteStudio,
  ]);

  const handleAddEffect = useCallback((kind: EffectKind) => {
    const id = `fx_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 6)}`;
    setConfig((prev) => ({
      ...prev,
      effectStack: [
        ...prev.effectStack,
        { id, enabled: true, mix: 1.0, params: createDefaultEffectParams(kind) },
      ],
    }));
    setShowRack(true);
    setActiveModule(id);
    setFocusSeq((s) => s + 1);
  }, []);

  const handleAddEngineLayer = useCallback((engine: import("./types").RenderMode) => {
    const id = `eng_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 6)}`;
    const defaultBlend =
      engine === "analog_synth" || engine === "ascii"
        ? "screen"
        : engine === "cmyk_press" || engine === "risograph"
        ? "multiply"
        : "overlay";
    setConfig((prev) => ({
      ...prev,
      effectStack: [
        ...prev.effectStack,
        {
          id,
          enabled: true,
          mix: 0.75,
          params: {
            kind: "engine_layer",
            engine,
            source: "original",
            blend: defaultBlend,
            mask: "none",
            maskThreshold: 0.45,
            invertMask: false,
          },
        },
      ],
    }));
    setShowRack(true);
    setActiveModule(id);
    setFocusSeq((s) => s + 1);
  }, []);

  const handleToggleEffectEnabled = useCallback((id: string) => {
    setConfig((prev) => ({
      ...prev,
      effectStack: prev.effectStack.map((l) =>
        l.id === id ? { ...l, enabled: !l.enabled } : l
      ),
    }));
  }, []);

  const handleFocusModule = useCallback((moduleKey: string) => {
    setShowRack(true);
    setActiveModule(moduleKey);
    setFocusSeq((s) => s + 1);
  }, []);

  const handleSelectModule = useCallback((moduleKey: string) => {
    setActiveModule(moduleKey);
  }, []);

  const handleToggleGenerator = useCallback(() => {
    setConfig((prev) => ({
      ...prev,
      generator: { ...prev.generator, enabled: true },
    }));
    setShowRack(true);
    setActiveModule("source");
    setFocusSeq((s) => s + 1);
  }, []);

  const handleSeekFrame = useCallback((f: number) => {
    setIsPlaying(false);
    setCurrentFrame(f);
  }, []);

  const hasUserPalettes = palettes.some((p) => !p.builtin);

  return (
    <div className="app-shell rack-shell">
      <SignalChainBar
        source={source}
        config={config}
        algorithms={algorithms}
        palettes={palettes}
        activeModule={activeModule}
        agentAction={agentAction}
        controlSocket={controlSocket}
        busyAction={isAnimExporting ? "anim_export" : isStillExporting ? "export" : busyAction}
        lastAnimExport={lastAnimExport}
        animExportProgress={animExportProgress}
        onFocusModule={handleFocusModule}
        onToggleGenerator={handleToggleGenerator}
        onToggleEffectEnabled={handleToggleEffectEnabled}
        onAddEffect={handleAddEffect}
        onAddEngineLayer={handleAddEngineLayer}
        onOpenFile={() => void handleOpenFile()}
        onOpenVideo={() => void handleOpenVideo()}
        onOpenProject={() => void handleOpenProject()}
        onSaveProject={() => void handleSaveProject()}
        onOpenBatch={() => setShowBatch(true)}
        onPasteClipboard={() => void handlePasteClipboard()}
        onCopyClipboard={() => void handleCopyClipboard()}
        onLoadSample={() => void handleLoadSample()}
        onNewGeneratorCanvas={() => void handleNewGeneratorCanvas()}
        onOpenPresets={() => setShowPresets(true)}
        onOpenExport={openExportStudio}
        onQuickExportPng={() => void handleExport({ format: "png" }, 1, false)}
        onQuickExportSvg={(mode) => void handleExportSvg(mode, false)}
        onExportAsciiTxt={() => void handleExportAsciiTxt()}
        onOpenAnimExport={() => setShowAnimExport(true)}
        onQuickReExportAnim={handleQuickReExportAnim}
        onCopyAgentInfo={async () => {
          if (!controlSocket) {
            notify("Control socket unavailable", true);
            return;
          }
          if (navigator.clipboard?.writeText) {
            try {
              await navigator.clipboard.writeText(controlSocket);
              notify(`Control socket copied: ${controlSocket}`);
              return;
            } catch {
              // Fall through to selectable path display below
            }
          }
          notify(`Copy failed — control socket: ${controlSocket}`, true);
        }}
      />

      <div className={`rack-stage-wrap ${rackLayout === "side" ? "is-side" : "is-bottom"}`}>
        <div className="rack-canvas-col">
          <Viewport
            source={source}
            preview={preview}
            isRendering={isRendering}
            splitCompare={splitCompare}
            previewTier={previewTier}
            gpuInfo={gpuInfo}
            sampleFootage={sampleFootage}
            activeFootageId={activeFootageId}
            loadingFootageId={loadingFootageId}
            pinnedMediaLabel={pinnedMediaLabel}
            showRack={showRack}
            rackLayout={rackLayout}
            showTimeline={showTimeline}
            isPlaying={isPlaying}
            currentFrame={currentFrame}
            totalFrames={config.timeline.totalFrames}
            externalDragOver={isNativeDragOver}
            onToggleSplit={() => setSplitCompare((v) => !v)}
            onChangePreviewTier={(tier) => setPreviewTier(tier)}
            onTogglePerfPopover={() => setPerfPopoverOpen((v) => !v)}
            onSelectSampleFootage={(id) => {
              if (loadingFootageId) return;
              setLoadingFootageId(id);
              void (async () => {
                try {
                  const info = await loadSampleFootage(id);
                  applySource(info, {
                    sampleId: id,
                    isUserMedia: false,
                    autoPlay: info.isVideo,
                  });
                  notify(`Loaded sample: ${info.name}${info.isVideo ? " (48f loop)" : ""}`);
                } catch (err) {
                  notify(`Sample load failed: ${String(err)}`, true);
                } finally {
                  setLoadingFootageId(null);
                }
              })();
            }}
            onPinCurrentMedia={() => {
              if (!source) return;
              void (async () => {
                try {
                  const label = await pinCurrentSource();
                  setPinnedMediaLabel(label);
                  notify(`Pinned "${label}" for lossless 1-click A/B swap`);
                } catch (err) {
                  notify(`Pin failed: ${String(err)}`, true);
                }
              })();
            }}
            onRestorePinnedMedia={() => {
              if (!pinnedMediaLabel || loadingFootageId) return;
              setLoadingFootageId("__pinned__");
              void (async () => {
                try {
                  const info = await restorePinnedSource();
                  applySource(info, { sampleId: null, isUserMedia: true });
                  notify(`Restored your media: ${info.name}`);
                } catch (err) {
                  notify(`Restore failed: ${String(err)}`, true);
                } finally {
                  setLoadingFootageId(null);
                }
              })();
            }}
            onToggleRack={() => setShowRack((v) => !v)}
            onToggleRackLayout={() =>
              setRackLayout((l) => {
                const next = l === "side" ? "bottom" : "side";
                try {
                  window.localStorage.setItem("chromoth.rackLayout", next);
                } catch {}
                return next;
              })
            }
            onToggleTimeline={() => setShowTimeline((v) => !v)}
            onTogglePlay={() => setIsPlaying((v) => !v)}
            onDropFile={(f) => void handleDropFile(f)}
            onDropPath={(p) => void handleDropPath(p)}
          />

          {showTimeline && (
            <TimelineDock
              source={source}
              config={config}
              currentFrame={currentFrame}
              isPlaying={isPlaying}
              isAnimExporting={isAnimExporting}
              lastAnimExport={lastAnimExport}
              audioTrack={audioTrack}
              cachedFrames={cachedFrames}
              onSeekFrame={handleSeekFrame}
              onTogglePlay={() => setIsPlaying((v) => !v)}
              onChangeConfig={setConfig}
              onSnapLoop={() => {
                const { config: nextCfg, changes } = snapConfigToSeamlessLoop(config);
                setConfig(nextCfg);
                notify(
                  changes > 0
                    ? `Snapped ${changes} parameter${changes === 1 ? "" : "s"} into a seamless loop`
                    : "Timeline, LFOs & FX speeds are already loop-locked"
                );
              }}
              onOpenAnimExport={() => setShowAnimExport(true)}
              onQuickReExportAnim={handleQuickReExportAnim}
              onImportAudio={() => void handleImportAudio()}
              onClearAudio={() => void handleClearAudio()}
            />
          )}
        </div>

        {showRack && (
          <RackDock
            layout={rackLayout}
            algorithms={algorithms}
            asciiCharsets={asciiCharsets}
            risoInks={risoInks}
            palettes={palettes}
            config={config}
            activeModule={activeModule}
            focusSeq={focusSeq}
            currentFrame={isPlaying ? -1 : currentFrame}
            getCurrentFrame={getCurrentFrame}
            isPlaying={isPlaying}
            showTimeline={showTimeline}
            onFocusModule={handleSelectModule}
            onChangeConfig={setConfig}
            onResetPreAdjust={() =>
              setConfig((prev) => ({
                ...prev,
                preAdjust: { ...FALLBACK_CONFIG.preAdjust },
              }))
            }
            onRandomizeAlgorithm={handleRandomizeAlgorithm}
            onShuffleSliders={handleShuffleSliders}
            onOpenPaletteStudio={handleOpenPaletteStudio}
            onImportPalette={() => void handleImportPalette()}
            onExportAsciiTxt={() => handleExportAsciiTxt()}
            onImportCustomShape={() => void handleImportCustomShape()}
            onAddEffect={handleAddEffect}
            onAddEngineLayer={handleAddEngineLayer}
            onTogglePlay={() => setIsPlaying((v) => !v)}
            onToggleTimeline={() => setShowTimeline((v) => !v)}
            onLoadCubeLut={async () => {
              try {
                const loaded = await openImportCubeLutDialog();
                if (!loaded) return null;
                notify(`Loaded ${loaded.size}³ 3D LUT: ${loaded.name}`);
                return { name: loaded.name, cube: loaded.cube };
              } catch (err) {
                notify(`LUT import failed: ${String(err)}`, true);
                return null;
              }
            }}
            cvModels={cvModels}
            installingCvModel={installingCvModel}
            onInstallCvModel={async (model) => {
              if (installingCvModel) return;
              setInstallingCvModel(model);
              try {
                const info = await installCvModel(model);
                const updated = await getCvModelsStatus().catch(() => []);
                if (updated.length > 0) setCvModels(updated);
                setCvModelRev((r) => r + 1);
                notify(`Installed ${info.name} (SHA-256 verified)`);
              } catch (err) {
                notify(`Model download failed: ${String(err)}`, true);
              } finally {
                setInstallingCvModel(null);
              }
            }}
          />
        )}
      </div>

      {showExport && source && (
        <ExportModal
          source={source}
          isExporting={isStillExporting}
          onClose={() => setShowExport(false)}
          onSwitchToVideo={() => {
            setShowExport(false);
            setShowAnimExport(true);
          }}
          onExportRaster={(f, u) => void handleExport(f, u)}
          onExportSvg={(m) => void handleExportSvg(m)}
          onExportAsciiTxt={() => handleExportAsciiTxt()}
        />
      )}

      {showBatch && (
        <BatchModal
          config={config}
          onNotify={notify}
          onClose={() => setShowBatch(false)}
        />
      )}

      {paletteStudio && (
        <PaletteStudioModal
          initialTab={paletteStudio.tab}
          initialPalette={paletteStudio.palette}
          source={source}
          hasUserPalettes={hasUserPalettes}
          onLivePreviewColors={handleLivePreviewColors}
          onSavePalette={handleSavePalette}
          onDeletePalette={handleDeletePalette}
          onImportPalette={handleImportPalette}
          onNotify={notify}
          onClose={() => setPaletteStudio(null)}
        />
      )}

      {showAnimExport && source && (
        <AnimationExportModal
          source={source}
          config={config}
          isExporting={isAnimExporting}
          lastExport={lastAnimExport}
          onClose={() => setShowAnimExport(false)}
          onSwitchToStill={() => {
            setShowAnimExport(false);
            openExportStudio();
          }}
          onChangeLoopSettings={(loopMode, loopBlendFrames) =>
            setConfig((prev) => ({
              ...prev,
              timeline: { ...prev.timeline, loopMode, loopBlendFrames },
            }))
          }
          onExport={(f, fps, s, e, directPath, hwEnc) =>
            void handleExportAnimation(f, fps, s, e, directPath, hwEnc)
          }
        />
      )}

      {isAnimExporting && animExportProgress && (
        <div className="export-hud-card" role="status" aria-live="polite">
          <div className="export-hud-top">
            <span className="export-hud-dot" />
            <span className="export-hud-title">
              {animExportProgress.phase === "encoding"
                ? `ENCODING ${animExportProgress.format === "png_sequence" ? "PNG SEQ" : animExportProgress.format.toUpperCase()}…`
                : `RENDERING · ${animExportProgress.completed} / ${animExportProgress.total} (${Math.round(animExportProgress.percent)}%)`}
            </span>
            <button
              type="button"
              className="export-hud-cancel"
              onClick={() => void cancelAnimationExport()}
              disabled={animExportProgress.phase === "encoding"}
              title="Cancel background render"
            >
              Cancel
            </button>
          </div>
          <div className="export-hud-bar">
            <div
              className={`export-hud-fill ${
                animExportProgress.phase === "encoding" ? "is-encoding" : ""
              }`}
              style={{ width: `${Math.min(100, Math.max(2, animExportProgress.percent))}%` }}
            />
          </div>
          <div className="export-hud-file" title={animExportProgress.path}>
            {animExportProgress.path.split(/[\\/]/).pop() ?? animExportProgress.path}
          </div>
        </div>
      )}

      {perfPopoverOpen &&
        !showExport &&
        !showBatch &&
        !showAnimExport &&
        !showPresets &&
        !paletteStudio && (
        <PerformancePopover
          gpuInfo={gpuInfo}
          hwVideoProbe={hwVideoProbe}
          previewTier={previewTier}
          renderMs={preview?.renderMs ?? null}
          onChangeBackend={(backend) => {
            void (async () => {
              try {
                const updated = await setComputeBackendPref(backend);
                setGpuInfo(updated);
                notify(`Compute backend set to ${backend.toUpperCase()}`);
              } catch (err) {
                notify(`Backend switch failed: ${String(err)}`, true);
              }
            })();
          }}
          onChangePreviewTier={(tier) => setPreviewTier(tier)}
          onClearVram={() => {
            void (async () => {
              try {
                await clearGpuVramPools();
                notify("Cleared GPU VRAM texture & temporal history pools");
              } catch (err) {
                notify(`Clear VRAM failed: ${String(err)}`, true);
              }
            })();
          }}
          onClose={() => setPerfPopoverOpen(false)}
        />
      )}

      {showPresets && (
        <PresetsModal
          presets={presets}
          currentConfig={config}
          onApplyPreset={handleApplyPreset}
          onSavePreset={handleSavePreset}
          onDeletePreset={handleDeletePreset}
          onImportPreset={handleImportPreset}
          onNotify={notify}
          onClose={() => setShowPresets(false)}
        />
      )}

      {toast && (
        <div
          className={`toast ${toast.isError ? "error" : ""}`}
          role={toast.isError ? "alert" : "status"}
          aria-live={toast.isError ? "assertive" : "polite"}
        >
          {toast.text}
        </div>
      )}
    </div>
  );
}

export default App;
