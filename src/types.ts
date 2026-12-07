export type AlgorithmCategory =
  | "error_diffusion"
  | "ordered"
  | "pattern"
  | "glitch"
  | "special"
  | "hardware";

export type AlgorithmId =
  // Error Diffusion (15)
  | "floyd_steinberg"
  | "false_floyd_steinberg"
  | "atkinson"
  | "jarvis_judice_ninke"
  | "stucki"
  | "burkes"
  | "sierra3"
  | "sierra_two_row"
  | "sierra_lite"
  | "stevenson_arce"
  | "shiau_fan4"
  | "shiau_fan5"
  | "fan"
  | "riemersma"
  | "variable_diffusion"
  // Ordered (5)
  | "bayer2x2"
  | "bayer4x4"
  | "bayer8x8"
  | "bayer16x16"
  | "beehive"
  // Pattern (8)
  | "crosshatch"
  | "diagonal_hatch"
  | "horizontal_lines"
  | "vertical_lines"
  | "halftone_dots"
  | "diamond_grid"
  | "stipple"
  | "blue_noise"
  // Glitch (17)
  | "uniform_modulation_x"
  | "uniform_modulation_y"
  | "modulation_lines"
  | "wave_dither"
  | "error_overflow"
  | "directional_bleed_x"
  | "directional_bleed_y"
  | "scanline_drift"
  | "row_sort_dither"
  | "channel_desync"
  | "threshold_wrap"
  | "bit_crush_diffusion"
  | "block_corrupt"
  | "signal_interference"
  | "feedback_echo"
  | "pixel_tear"
  | "bitplane_xor"
  // Special & Halftone (18)
  | "cmyk_halftone"
  | "mono_halftone_circle"
  | "halftone_ellipse"
  | "halftone_line_screen"
  | "halftone_square"
  | "concentric_rings"
  | "spiral_halftone"
  | "contour_edge_dither"
  | "crt_phosphor_mask"
  | "crt_shadow_mask"
  | "woodcut_engraving"
  | "mezzotint_grain"
  | "riso_duotone"
  | "voronoi_mosaic"
  | "reaction_stripes"
  | "optical_moire"
  | "lissajous_weave"
  | "xerox_grain"
  // Vintage Hardware (4)
  | "zx_spectrum_clash"
  | "c64_multicolor"
  | "game_boy_dmg"
  | "apple2_artifact";

export type QuantizeMode = "luminance_ramp" | "nearest_oklab" | "nearest_rgb";
export type RampBehavior = "interpolate" | "cycle_mismatch";
export type PaletteExtractionMethod =
  | "oklab_k_means"
  | "median_cut"
  | "retro_contrast";
export type PaletteFileFormat = "json" | "hex" | "gpl";

export type RgbTriple = [number, number, number];

export interface PreAdjustConfig {
  brightness: number;
  contrast: number;
  gamma: number;
  saturation: number;
  invert: boolean;
}

export interface AlgorithmConfig {
  id: AlgorithmId;
  scale: number;
  cellSize: number;
  threshold: number;
  diffusionStrength: number;
  serpentine: boolean;
  patternSpread: number;
  glitchAmount: number;
  glitchFrequency: number;
  angle: number;
}

export interface ColorConfig {
  paletteId: string;
  customColors: RgbTriple[] | null;
  depth: number;
  mode: QuantizeMode;
  rampBehavior: RampBehavior;
  reverseRamp: boolean;
  preserveAlpha: boolean;
}

export type TintBlendMode = "colorize" | "multiply" | "screen" | "overlay";

export type DisplacementMode =
  | "fluted_glass"
  | "liquid"
  | "ripple"
  | "kaleidoscope";

export type ThermalPalette =
  | "flir_iron"
  | "infrared"
  | "acid_chrome"
  | "solarize"
  | "cobalt_heat";

export type GeneratorKind =
  | "kinetic_type"
  | "mesh_gradient"
  | "simplex_noise"
  | "optical_moire"
  | "combed_marbling"
  | "contour_strata"
  | "lichtenberg";

export type LichtenbergStyle = "plasma_arc" | "wood_burn" | "ink_crack";
export type LichtenbergLayout = "radial" | "bipolar" | "cascade";

export type KineticTypeLayout =
  | "wave"
  | "ribbon"
  | "repeat_grid"
  | "swiss_poster";

export type StrataLayout = "damascus" | "agate_cavity";

export type GraphiteBrushMode = "graphite" | "dry_brush";
export type PaperFoldLayout = "none" | "half" | "quarter" | "trifold";
export type PrintWearMode = "water_stain" | "water_rings" | "char_front" | "fingerprint";
export type LenticularMode = "lenticular" | "fresnel" | "fluted_glass";

export type ScanAxis = "horizontal" | "vertical";

export type ScanColorMode = "source" | "phosphor_cyan" | "palette_ramp";

export type SignalFaultMode =
  | "degauss"
  | "switch_on"
  | "vertical_hold_roll"
  | "horizontal_hold_slip"
  | "rf_ghost"
  | "colour_lock_bands"
  | "picture_wall";
export type DiffractionMode = "grating" | "polarizer_stress";
export type RisoPaperTexture = "classic" | "cellulose";

export type PixelSortAxis = "horizontal" | "vertical" | "diagonal" | "radial";
export type PixelSortKey = "luminance" | "hue" | "saturation" | "red";
export type SlitScanMode =
  | "linear_x"
  | "linear_y"
  | "radial"
  | "sine_wave"
  | "luminance";

export type LfoWaveform =
  | "sine"
  | "triangle"
  | "saw"
  | "square"
  | "random_step"
  | "perlin";

export type LfoSync =
  | "loop_cycles"
  | "free_hz"
  | "quarter"
  | "half"
  | "bar1"
  | "bar2";

export type AudioBand = "bass" | "mid" | "treble" | "rms";

export type ModulatorSource =
  | {
      kind: "lfo";
      waveform: LfoWaveform;
      sync: LfoSync;
      rate: number;
      bpm: number;
      phase: number;
    }
  | {
      kind: "audio";
      band: AudioBand;
      gain: number;
      smooth: number;
    };

export type EffectModParam = "primary" | "secondary" | "scale" | "angle" | "speed" | "mix";

export type ModulatorTarget =
  | { kind: "param"; param: AnimatableParam }
  | { kind: "effect_param"; layerIndex: number; param: EffectModParam };

export interface Modulator {
  id: string;
  enabled: boolean;
  source: ModulatorSource;
  target: ModulatorTarget;
  depth: number;
  bias: number;
}

export interface AudioFrameEnvelope {
  bass: number;
  mid: number;
  treble: number;
  rms: number;
}

export interface AudioTrackInfo {
  name: string;
  frameCount: number;
  envelopes: AudioFrameEnvelope[];
  audioRevision?: number;
}

export type HudDetectMode =
  | "luminance"
  | "dark_blobs"
  | "edges"
  | "color"
  | "motion"
  | "text_lines"
  | "faces"
  | "objects";

export type HudProfile =
  | "cv_blob"
  | "face_id"
  | "location_id"
  | "tactical"
  | "ocr_scan";

export type HudBoxStyle =
  | "brackets"
  | "full_box"
  | "circle"
  | "diamond"
  | "crosshair"
  | "leader";

export type HudFillMode = "none" | "tint" | "scanlines" | "pixelate";

export type FilmStockLook =
  | "kodak2383"
  | "cinestill800_t"
  | "fuji_eterna"
  | "bleach_bypass"
  | "technicolor2_strip"
  | "tri_x400"
  | "none";

export type FilmGateFormat =
  | "none"
  | "scope239"
  | "flat185"
  | "academy43"
  | "super16_sprockets"
  | "film35_sprockets";

export type AnamorphicFlareTint = "cobalt_blue" | "warm_amber" | "natural";

export type NoirAtmosphereMode =
  | "venetian_blinds"
  | "searchlight"
  | "light_pillars"
  | "rain_lens"
  | "light_leak";

export type HeatFractureMode =
  | "schlieren_haze"
  | "shattered_glass"
  | "kintsugi_gold";

export type DisplayOpticsMode =
  | "fiber_optic"
  | "trinitron_grille"
  | "oled_pentile"
  | "e_ink_stipple"
  | "dichroic_glass";

export type DarkroomProcess =
  | "cyanotype"
  | "lith_print"
  | "gum_bichromate"
  | "sepia_tone"
  | "selenium_tone";

export type MotionBlurMode = "linear" | "radial_zoom" | "radial_spin";

export interface LoadedCubeLut {
  name: string;
  size: number;
  cube: string;
}

export interface CameraConfig {
  enabled: boolean;
  zoom: number;
  zoomDelta: number;
  panX: number;
  panY: number;
  panDeltaX: number;
  panDeltaY: number;
  rotation: number;
  handheld: number;
  speed: number;
  seamlessLoop: boolean;
}

export type CvModelId = "yunet" | "nanodet";

export interface CvModelInfo {
  id: CvModelId;
  name: string;
  task: string;
  license: string;
  filename: string;
  path: string;
  installed: boolean;
  verified?: boolean;
  status?: "ready" | "missing" | "invalid" | string;
  sizeBytes: number;
  expectedBytes: number;
}

export type EffectParams =
  | {
      kind: "epsilon_glow";
      threshold: number;
      intensity: number;
      radius: number;
      softKnee: number;
      tint: RgbTriple | null;
    }
  | {
      kind: "chromatic_aberration";
      offsetX: number;
      offsetY: number;
      radial: number;
      mix: number;
    }
  | {
      kind: "jpeg_glitch";
      amount: number;
      corrupt: number;
      chromaBleed: number;
    }
  | {
      kind: "blur";
      radius: number;
      mix: number;
    }
  | {
      kind: "sharpen";
      amount: number;
      radius: number;
    }
  | {
      kind: "tint";
      color: RgbTriple;
      opacity: number;
      blend: TintBlendMode;
    }
  | {
      kind: "lick";
      strength: number;
      length: number;
      angle: number;
    }
  | {
      kind: "stress_relief";
      strength: number;
      scale: number;
      grain: number;
    }
  | {
      kind: "pixel_disintegrate";
      amount: number;
      distance: number;
      angle: number;
      turbulence: number;
      threshold: number;
      speed: number;
      stepFrames: number;
    }
  | {
      kind: "corona_pulse";
      intensity: number;
      radius: number;
      threshold: number;
      rings: number;
      speed: number;
      tint: RgbTriple | null;
    }
  | {
      kind: "scanline_melt";
      amount: number;
      wavelength: number;
      speed: number;
      scanGlow: number;
      chromaSplit: number;
      stepFrames: number;
    }
  | {
      kind: "echo_trail";
      amount: number;
      distance: number;
      angle: number;
      taps: number;
      speed: number;
      chromaShift: number;
    }
  | {
      kind: "ascii_overlay";
      charsetId: string;
      cellSize: number;
      opacity: number;
      minLum: number;
      maxLum: number;
      speed: number;
      tint: RgbTriple | null;
    }
  | {
      kind: "ink_bleed";
      strength: number;
      spread: number;
      roughness: number;
      threshold: number;
      pooling: number;
      boil: number;
      stepFrames: number;
    }
  | {
      kind: "copyscan";
      contrast: number;
      tonerNoise: number;
      streaks: number;
      vignette: number;
      speckle: number;
      flicker: number;
      stepFrames: number;
    }
  | {
      kind: "ntsc_vhs";
      chromaBleed: number;
      lumaRing: number;
      dotCrawl: number;
      tapeJitter: number;
      headSwitch: number;
      snow: number;
      crtCurve: number;
      stepFrames: number;
      carrierComets?: number;
    }
  | {
      kind: "blob_track";
      threshold: number;
      minArea: number;
      maxBlobs: number;
      showBoxes: boolean;
      showLabels: boolean;
      connectLines: boolean;
      color: RgbTriple;
      opacity: number;
      detectMode?: HudDetectMode;
      hudProfile?: HudProfile;
      boxStyle?: HudBoxStyle;
      fillMode?: HudFillMode;
      useRawSource?: boolean;
      targetColor?: RgbTriple;
      customLabels?: string;
      geoLat?: number;
      geoLon?: number;
      accentColor?: RgbTriple | null;
    }
  | {
      kind: "displacement";
      mode: DisplacementMode;
      strength: number;
      scale: number;
      angle: number;
      speed: number;
      refractChroma: number;
    }
  | {
      kind: "thermal";
      palette: ThermalPalette;
      shift: number;
      contrast: number;
      contours: number;
      mix: number;
      preserveBlack: boolean;
    }
  | {
      kind: "low_poly";
      cellSize: number;
      jitter: number;
      edgeWeight: number;
      wireframe: number;
      wireColor: RgbTriple | null;
      mix: number;
    }
  | {
      kind: "pixel_sort";
      axis: PixelSortAxis;
      sortBy: PixelSortKey;
      lowThreshold: number;
      highThreshold: number;
      reverse: boolean;
      spanBreak: number;
      driftSpeed: number;
      mix: number;
    }
  | {
      kind: "slit_scan";
      mode: SlitScanMode;
      timeDepth: number;
      frequency: number;
      speed: number;
      mix: number;
    }
  | {
      kind: "datamosh";
      amount: number;
      blockSize: number;
      decay: number;
      refreshInterval: number;
      chromaSmear: number;
    }
  | {
      kind: "feedback_loop";
      decay: number;
      zoom: number;
      rotation: number;
      hueDrift: number;
      blend: CompositorBlend;
    }
  | {
      kind: "letterpress";
      impression: number;
      meniscus: number;
      paperTooth: number;
      dryHalo: number;
      lightAngle: number;
    }
  | {
      kind: "pigment_pool";
      edgeGather: number;
      bloomAmount: number;
      granulation: number;
      scale: number;
      seed: number;
    }
  | {
      kind: "graphite_dry_brush";
      mode: GraphiteBrushMode;
      toothScale: number;
      pressure: number;
      angle: number;
      bristleSkip: number;
    }
  | {
      kind: "paper_fold_edge";
      foldLayout: PaperFoldLayout;
      creaseDepth: number;
      deckleEdge: number;
      fiberSpread: number;
      lightAngle: number;
    }
  | {
      kind: "scuff_scratches";
      density: number;
      depth: number;
      angle: number;
      curvature: number;
      burrSheen: number;
      seed: number;
    }
  | {
      kind: "print_wear";
      mode: PrintWearMode;
      amount: number;
      scale: number;
      warmth: number;
      seed: number;
    }
  | {
      kind: "lenticular";
      mode: LenticularMode;
      pitch: number;
      refraction: number;
      angle: number;
      sheen: number;
    }
  | {
      kind: "diffraction";
      mode: DiffractionMode;
      pitch: number;
      intensity: number;
      angle: number;
      phase: number;
      speed: number;
    }
  | {
      kind: "calcite_split";
      separation: number;
      angle: number;
      balance: number;
      dispersion: number;
    }
  | {
      kind: "film_stock";
      stock: FilmStockLook;
      halation: number;
      grain: number;
      gateWeave: number;
      gate: FilmGateFormat;
      shadowTint?: RgbTriple | null;
      highlightTint?: RgbTriple | null;
      splitBalance?: number;
      lutName?: string | null;
      lutCube?: string | null;
    }
  | {
      kind: "anamorphic_lens";
      flareIntensity: number;
      flareThreshold: number;
      flareTint: AnamorphicFlareTint;
      proMist: number;
      tiltShift: number;
      focusY: number;
      irisOpen: number;
    }
  | {
      kind: "noir_atmosphere";
      mode: NoirAtmosphereMode;
      intensity: number;
      scale: number;
      angle: number;
      warmth: number;
      speed: number;
      seed: number;
    }
  | {
      kind: "heat_fracture";
      mode: HeatFractureMode;
      amount: number;
      scale: number;
      speed: number;
      seed: number;
    }
  | {
      kind: "display_optics";
      mode: DisplayOpticsMode;
      pitch: number;
      intensity: number;
      angle: number;
    }
  | {
      kind: "water_caustics";
      intensity: number;
      scale: number;
      chromatic: number;
      speed: number;
      seed: number;
    }
  | {
      kind: "liquid_chrome";
      amount: number;
      scale: number;
      specular: number;
      tint?: [number, number, number] | null;
      speed: number;
      seed: number;
    }
  | {
      kind: "topographic_isolines";
      levels: number;
      lineWidth: number;
      elevationWarp: number;
      color?: [number, number, number] | null;
      speed: number;
      mix: number;
    }
  | {
      kind: "domain_warped_smoke";
      density: number;
      scale: number;
      turbulence: number;
      tint?: [number, number, number] | null;
      speed: number;
      seed: number;
    }
  | {
      kind: "crumpled_paper";
      depth: number;
      scale: number;
      lightAngle: number;
      sheen: number;
      seed: number;
    }
  | {
      kind: "dithered_posterize";
      levels: number;
      ditherStrength: number;
      contourBias: number;
      mix: number;
    }
  | {
      kind: "scan_processor";
      axis: ScanAxis;
      lines: number;
      elevation: number;
      tiltX: number;
      tiltY: number;
      lineWidth: number;
      beamGlow: number;
      occlusion: number;
      colorMode: ScanColorMode;
      bgDim: number;
    }
  | {
      kind: "crt_monitor";
      bulge: number;
      tiltX: number;
      tiltY: number;
      screenSize: number;
      phosphor: number;
      colourFringe: number;
      scanlineCount: number;
      rollBar: number;
      rollSpeed: number;
    }
  | {
      kind: "analog_studio_chain";
      tubeLight: number;
      tubeLag: number;
      delayOutline: number;
      colourizer: number;
      syncPalette: boolean;
      tapeCopies: number;
      carrierComets: number;
      tubeLines: number;
      refilmExposure: number;
      lensAperture: number;
    }
  | {
      kind: "signal_faults";
      mode: SignalFaultMode;
      amount: number;
      scale: number;
      angle: number;
      speed: number;
      seed: number;
    }
  | {
      kind: "engine_layer";
      engine: RenderMode;
      source: EngineTrackSource;
      blend: CompositorBlend;
      mask: CompositorMask;
      maskThreshold: number;
      invertMask: boolean;
      settings?: EngineLayerSettings | null;
    }
  | {
      kind: "darkroom_print";
      process: DarkroomProcess;
      exposure: number;
      contrast: number;
      chemistry: number;
      paperTooth: number;
      warmth: number;
      seed: number;
    }
  | {
      kind: "vignette";
      amount: number;
      midpoint: number;
      roundness: number;
      feather: number;
      color?: RgbTriple | null;
    }
  | {
      kind: "lens_distortion";
      strength: number;
      fisheye: number;
      zoom: number;
      chromatic: number;
    }
  | {
      kind: "motion_blur";
      mode: MotionBlurMode;
      amount: number;
      angle: number;
      centerX: number;
      centerY: number;
      samples: number;
    }
  | {
      kind: "selective_color";
      targetColor: RgbTriple;
      tolerance: number;
      softness: number;
      desaturateBg: number;
      boostTarget: number;
      invert: boolean;
    }
  | {
      kind: "oil_slick";
      thickness: number;
      swirl: number;
      scale: number;
      iridescence: number;
      edgeFlow: number;
      wetContrast: number;
      speed: number;
      seed: number;
    }
  | {
      kind: "lichtenberg";
      style: LichtenbergStyle;
      layout: LichtenbergLayout;
      branching: number;
      thickness: number;
      growth: number;
      imageGuide: number;
      glow: number;
      speed: number;
      color?: RgbTriple | null;
      seed: number;
    };

export interface EngineLayerSettings {
  algorithm?: AlgorithmConfig;
  direct?: DirectConfig;
  analogSynth?: AnalogSynthConfig;
  cmykPress?: CmykPressConfig;
  mosaic?: MosaicConfig;
  ascii?: AsciiConfig;
  shapeShifter?: ShapeShifterConfig;
  riso?: RisoConfig;
  plotter?: PlotterConfig;
}

export type EngineTrackSource = "original" | "chain";

export type EffectKind = EffectParams["kind"];

export interface EffectLayer {
  id: string;
  enabled: boolean;
  /** Universal wet/dry blend for this FX layer (0.0 = dry, 1.0 = full wet). */
  mix?: number;
  params: EffectParams;
}

export type TemporalPattern =
  | "blue_noise_shift"
  | "bayer_phase_offset"
  | "crt_scanline_roll"
  | "interlaced_flicker"
  | "analog_film_grain"
  | "simplex_drift"
  | "wave_interference"
  | "checker_strobe"
  | "seeded_jitter";

export interface TemporalConfig {
  enabled: boolean;
  pattern: TemporalPattern;
  amount: number;
  speed: number;
  seed: number;
}

export type AnimatableParam =
  | "brightness"
  | "contrast"
  | "threshold"
  | "scale"
  | "depth"
  | "glitch_amount"
  | "angle"
  | "char_offset"
  | "draw_progress"
  | "compositor_opacity"
  | "fx_mix"
  | "camera_zoom";

export type Easing = "linear" | "ease_in" | "ease_out" | "ease_in_out" | "step";

export interface Keyframe {
  frame: number;
  value: number;
  easing: Easing;
}

export interface KeyframeTrack {
  param: AnimatableParam;
  /** When param === "fx_mix", targets the matching EffectLayer.id. */
  targetFxId?: string | null;
  keyframes: Keyframe[];
}

export type LoopMode = "normal" | "seamless_crossfade" | "ping_pong";

export interface DitherFadeState {
  inEnabled: boolean;
  outEnabled: boolean;
  fadeFrames?: number;
  brightnessFrames: number[];
  scaleFrames: number[];
  replacedBrightness: Keyframe[];
  replacedScale: Keyframe[];
}

export interface TimelineConfig {
  fps: number;
  totalFrames: number;
  trimStart: number;
  trimEnd: number;
  tracks: KeyframeTrack[];
  modulators?: Modulator[];
  loopMode?: LoopMode;
  loopBlendFrames?: number;
  ditherFade?: DitherFadeState | null;
}

export type RenderMode =
  | "dither"
  | "direct"
  | "analog_synth"
  | "cmyk_press"
  | "mosaic"
  | "ascii"
  | "shape_shifter"
  | "risograph"
  | "plotter";

export interface DirectConfig {
  exposure: number;
  saturation: number;
  warmth: number;
  paletteGrade: number;
  preserveLuma: boolean;
}

export type AnalogSynthMode = "rutt_etra" | "paik_abe" | "studio_chain" | "oscillator";

export interface AnalogSynthConfig {
  mode: AnalogSynthMode;
  scanAxis: ScanAxis;
  scanLines: number;
  elevation: number;
  tiltX: number;
  tiltY: number;
  beamGlow: number;
  colorMode: ScanColorMode;
  colourizer: number;
  delayOutline: number;
  tubeDrive: number;
  oscMix: number;
  oscFreq: number;
  syncPalette: boolean;
}

export type CmykScreenMode = "rosette" | "stochastic" | "engraving" | "cross_engrave";

export interface CmykPressConfig {
  screen: CmykScreenMode;
  lpi: number;
  dotGain: number;
  misregistration: number;
  keyBlack: number;
  paperStock: RisoPaperStock;
  paperGrain: number;
  angleOffset: number;
  syncPalette: boolean;
}

export type MosaicStyle = "voronoi" | "delaunay" | "stained_glass" | "isometric";

export interface MosaicConfig {
  style: MosaicStyle;
  cellSize: number;
  jitter: number;
  edgeAdapt: number;
  groutWidth: number;
  groutColor: RgbTriple;
  bevel: number;
  syncPalette: boolean;
  seed: number;
}

export interface RisoInkSpec {
  id: string;
  name: string;
  color: RgbTriple;
}

export type RisoPaperStock =
  | "warm_cream"
  | "newsprint"
  | "pure_white"
  | "kraft"
  | "obsidian"
  | "custom";

export type RisoScreenMode = "stochastic_grain" | "halftone_dot" | "halftone_line";

export type RisoSeparationMode = "auto_spot" | "luminance_bands" | "channel_rgb";

export interface RisoDrum {
  id: string;
  inkId: string;
  name: string;
  color: RgbTriple;
  enabled: boolean;
  density: number;
  angle: number;
  offsetX: number;
  offsetY: number;
  screen: RisoScreenMode;
  paletteSlot?: number | null;
}

export interface RisoConfig {
  paperStock: RisoPaperStock;
  customPaper: RgbTriple | null;
  paperGrain: number;
  paperTexture?: RisoPaperTexture;
  cellSize: number;
  overprint: number;
  separation: RisoSeparationMode;
  misregDrift: number;
  stepFrames: number;
  syncPalette?: boolean;
  drums: RisoDrum[];
}

export type CompositorBlend =
  | "normal"
  | "multiply"
  | "screen"
  | "overlay"
  | "difference"
  | "exclusion";

export type CompositorMask = "none" | "highlights" | "shadows" | "edges";

export interface CompositorConfig {
  blend: CompositorBlend;
  opacity: number;
  mask: CompositorMask;
  maskThreshold: number;
  maskSoftness: number;
  invertMask: boolean;
}

export interface AsciiCharset {
  id: string;
  name: string;
  category: string;
  chars: string;
}

export interface NeoGlowConfig {
  enabled: boolean;
  direction: number;
  length: number;
  brightness: number;
  baseVisibility: number;
  speed: number;
  color: RgbTriple | null;
}

export interface AsciiConfig {
  charsetId: string;
  customChars: string;
  cellSize: number;
  depth: number;
  charOffset: number;
  singleColor: RgbTriple | null;
  bgColor: RgbTriple | null;
  neoGlow: NeoGlowConfig;
}

export type BuiltinShape =
  | "dot"
  | "ring"
  | "square"
  | "hollow_square"
  | "diamond"
  | "triangle_up"
  | "triangle_down"
  | "cross"
  | "plus"
  | "star4"
  | "star5"
  | "hexagon"
  | "slash"
  | "backslash"
  | "heart"
  | "skull";

export type ShapeDistribution =
  | "grid"
  | "hex"
  | "jittered"
  | "wave"
  | "twist"
  | "radial"
  | "polar"
  | "perlin_flow";

export interface CustomShape {
  id: string;
  name: string;
  size: number;
  mask: number[];
}

export interface ShapeBand {
  id: string;
  minLum: number;
  maxLum: number;
  shape: BuiltinShape;
  customShapeId: string | null;
  size: number;
  rotation: number;
  weight: number;
  color: RgbTriple | null;
}

export interface ShapeShifterConfig {
  cellSize: number;
  distribution: ShapeDistribution;
  jitter: number;
  bgColor: RgbTriple | null;
  bands: ShapeBand[];
  customShapes: CustomShape[];
  warpAmount: number;
  warpFrequency: number;
  lumaScale: boolean;
  edgeRotate: boolean;
}

export type PlotterAlgorithm =
  | "line_raster"
  | "flow_field"
  | "voronoi_stipple"
  | "squiggle_spiral"
  | "scan_lines";

export interface PlotterConfig {
  algorithm: PlotterAlgorithm;
  spacing: number;
  minStroke: number;
  maxStroke: number;
  angle: number;
  curvature: number;
  iterations: number;
  threshold: number;
  invertTone: boolean;
  useSourceColor: boolean;
  /** When true (default), Plotter pens (and optional palette paper) follow the active Palette Bank live. */
  syncPalette?: boolean;
  /** When true alongside syncPalette, derives paper background from the active Palette Bank's dark/light extreme. */
  paletteBg?: boolean;
  /** Optional explicit swatch index into the active Palette Bank for mono-pen mode when syncPalette is enabled. */
  inkPaletteSlot?: number | null;
  inkColor: RgbTriple;
  bgColor: RgbTriple | null;
  drawProgress: number;
}

export interface GeneratorConfig {
  enabled: boolean;
  kind: GeneratorKind;
  layout: KineticTypeLayout;
  strataLayout?: StrataLayout;
  lichtenbergLayout?: LichtenbergLayout;
  text: string;
  subtext: string;
  scale: number;
  speed: number;
  distortion: number;
  angle: number;
  colorA: RgbTriple;
  colorB: RgbTriple;
  bgColor: RgbTriple;
  seed: number;
}

export interface PipelineConfig {
  version: number;
  mode: RenderMode;
  preAdjust: PreAdjustConfig;
  algorithm: AlgorithmConfig;
  color: ColorConfig;
  effectStack: EffectLayer[];
  temporal: TemporalConfig;
  timeline: TimelineConfig;
  ascii: AsciiConfig;
  shapeShifter: ShapeShifterConfig;
  riso: RisoConfig;
  plotter: PlotterConfig;
  direct?: DirectConfig;
  analogSynth?: AnalogSynthConfig;
  cmykPress?: CmykPressConfig;
  mosaic?: MosaicConfig;
  generator: GeneratorConfig;
  compositor: CompositorConfig;
  camera?: CameraConfig;
}

export interface AlgorithmDescriptor {
  id: AlgorithmId;
  name: string;
  category: AlgorithmCategory;
  description: string;
  supportsCellSize: boolean;
  supportsSerpentine: boolean;
  supportsDiffusionStrength: boolean;
  supportsPatternSpread: boolean;
  supportsGlitchAmount: boolean;
  supportsGlitchFrequency: boolean;
  supportsAngle: boolean;
}

export interface Palette {
  id: string;
  name: string;
  category: string;
  colors: RgbTriple[];
  builtin: boolean;
}

export interface Preset {
  id: string;
  name: string;
  category: string;
  description: string;
  config: PipelineConfig;
  builtin: boolean;
}

export interface EngineMetadata {
  algorithms: AlgorithmDescriptor[];
  asciiCharsets: AsciiCharset[];
  risoInks: RisoInkSpec[];
  palettes: Palette[];
  presets: Preset[];
  defaultConfig: PipelineConfig;
  controlSocket: string;
}

export interface AgentSyncPayload {
  action: string;
  source: SourceInfo | null;
  config: PipelineConfig;
  currentFrame: number;
  splitCompare: boolean;
  showTimeline: boolean;
  palettes: Palette[];
  presets: Preset[];
}

export interface SourceInfo {
  sourceId: number;
  name: string;
  width: number;
  height: number;
  originalDataUrl: string;
  isVideo: boolean;
  frameCount: number;
  fps: number;
  truncated: boolean;
  audioTrack?: AudioTrackInfo | null;
}

export type AnimationExportFormat = "mp4" | "webm" | "gif" | "png_sequence";

export type HwEncodeMode = "auto" | "off";

export type ComputeBackend = "auto" | "gpu" | "cpu";

export type PreviewQualityTier = "fast" | "light" | "hd";

export interface GpuBackendInfo {
  compiledWithGpu: boolean;
  activePreference: ComputeBackend;
  available: boolean;
  name: string;
  backend: string;
  deviceType: string;
  driver: string;
  driverInfo: string;
  maxTextureDimension2d: number;
  error?: string | null;
}

export interface SampleFootageDescriptor {
  id: string;
  name: string;
  shortLabel: string;
  description: string;
  animated: boolean;
  frameCount: number;
}

export interface HwVideoProbe {
  codec: string;
  label: string;
  hardwareAvailable: boolean;
}

export interface AnimationExportResponse {
  path: string;
  bytesWritten: number;
  framesExported: number;
  width: number;
  height: number;
}

export interface AnimationExportProgress {
  phase: "rendering" | "encoding";
  completed: number;
  total: number;
  percent: number;
  path: string;
  format: AnimationExportFormat;
}

export interface LastAnimExport {
  format: AnimationExportFormat;
  fps: number;
  path: string;
}

export type SvgExportMode =
  | { mode: "black_embroidery"; threshold: number; invert: boolean }
  | { mode: "color_layers" }
  | { mode: "riso_plates"; registrationMarks: boolean }
  | { mode: "plotter_strokes" }
  | { mode: "mosaic_polygons" };

export interface SvgExportResponse {
  path: string;
  bytesWritten: number;
  layerCount: number;
  contourCount: number;
}

export interface OpenProjectResponse {
  source: SourceInfo;
  config: PipelineConfig;
  palettes: Palette[];
}

export type BatchResizeMode =
  | { mode: "keep_original" }
  | { mode: "normalize_max_dim"; max_dim: number };

export type BatchOutputFormat =
  | { format: "png" }
  | { format: "jpg"; quality: number }
  | { format: "webp" }
  | { format: "svg_black" }
  | { format: "svg_color" }
  | { format: "svg_riso_plates" }
  | { format: "svg_plotter" }
  | { format: "svg_mosaic" }
  | { format: "ascii_txt" };

export interface BatchReport {
  processed: number;
  failed: number;
  totalBytes: number;
  errors: string[];
}

export interface RenderPreviewResponse {
  sourceId: number;
  generation: number;
  stale: boolean;
  dataUrl: string;
  rgba?: Uint8ClampedArray | null;
  width: number;
  height: number;
  gridWidth: number;
  gridHeight: number;
  renderMs: number;
  isApproximateFeedback?: boolean;
  originalDataUrl?: string | null;
  originalRgba?: Uint8ClampedArray | null;
  originalWidth?: number;
  originalHeight?: number;
}

export type ExportFormat =
  | { format: "png" }
  | { format: "jpg"; quality: number }
  | { format: "webp" };

export interface ExportResponse {
  path: string;
  bytesWritten: number;
  width: number;
  height: number;
}

export interface ClipboardCopyResponse {
  width: number;
  height: number;
}

export interface SavePaletteResponse {
  saved: Palette;
  palettes: Palette[];
}

export interface SavePresetResponse {
  saved: Preset;
  presets: Preset[];
}

export interface ImportPalettesResponse {
  imported: Palette[];
  skipped: string[];
  palettes: Palette[];
}

export interface ExtractPaletteResponse {
  colors: RgbTriple[];
  sourceLabel: string;
}
