use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DitherError {
    #[error("Invalid image dimensions: {0}x{1}")]
    InvalidDimensions(u32, u32),
    #[error("Image buffer size mismatch: expected {expected}, got {actual}")]
    BufferSizeMismatch { expected: usize, actual: usize },
    #[error("Failed to decode image: {0}")]
    DecodeError(String),
    #[error("Failed to encode image: {0}")]
    EncodeError(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Empty palette")]
    EmptyPalette,
    #[error("Invalid palette format: {0}")]
    PaletteParseError(String),
    #[error("Invalid preset format: {0}")]
    PresetParseError(String),
}

#[derive(Debug, Clone)]
pub struct ImageFrame {
    pub width: u32,
    pub height: u32,
    /// Interleaved RGBA8 pixels (`width * height * 4` bytes).
    pub rgba: Vec<u8>,
}

impl ImageFrame {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, DitherError> {
        if width == 0 || height == 0 {
            return Err(DitherError::InvalidDimensions(width, height));
        }
        let expected = (width as usize) * (height as usize) * 4;
        if rgba.len() != expected {
            return Err(DitherError::BufferSizeMismatch {
                expected,
                actual: rgba.len(),
            });
        }
        Ok(Self {
            width,
            height,
            rgba,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlgorithmCategory {
    ErrorDiffusion,
    Ordered,
    Pattern,
    Glitch,
    Special,
    Hardware,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlgorithmId {
    // --- Error Diffusion (15) ---
    FloydSteinberg,
    FalseFloydSteinberg,
    Atkinson,
    JarvisJudiceNinke,
    Stucki,
    Burkes,
    Sierra3,
    SierraTwoRow,
    SierraLite,
    StevensonArce,
    ShiauFan4,
    ShiauFan5,
    Fan,
    Riemersma,
    VariableDiffusion,

    // --- Ordered Dithering (5) ---
    Bayer2x2,
    Bayer4x4,
    Bayer8x8,
    Bayer16x16,
    Beehive,

    // --- Pattern Dithering (8) ---
    Crosshatch,
    DiagonalHatch,
    HorizontalLines,
    VerticalLines,
    HalftoneDots,
    DiamondGrid,
    Stipple,
    BlueNoise,

    // --- Glitch Dithering (17) ---
    UniformModulationX,
    UniformModulationY,
    ModulationLines,
    WaveDither,
    ErrorOverflow,
    DirectionalBleedX,
    DirectionalBleedY,
    ScanlineDrift,
    RowSortDither,
    ChannelDesync,
    ThresholdWrap,
    BitCrushDiffusion,
    BlockCorrupt,
    SignalInterference,
    FeedbackEcho,
    PixelTear,
    BitplaneXor,

    // --- Special & Halftone (18) ---
    CmykHalftone,
    MonoHalftoneCircle,
    HalftoneEllipse,
    HalftoneLineScreen,
    HalftoneSquare,
    ConcentricRings,
    SpiralHalftone,
    ContourEdgeDither,
    CrtPhosphorMask,
    CrtShadowMask,
    WoodcutEngraving,
    MezzotintGrain,
    RisoDuotone,
    VoronoiMosaic,
    ReactionStripes,
    OpticalMoire,
    LissajousWeave,
    XeroxGrain,

    // --- Vintage Hardware (4) ---
    ZxSpectrumClash,
    C64Multicolor,
    GameBoyDmg,
    Apple2Artifact,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreAdjustConfig {
    /// -1.0 to 1.0 (default 0.0)
    pub brightness: f32,
    /// -1.0 to 1.0 (default 0.0)
    pub contrast: f32,
    /// 0.2 to 3.0 (default 1.0)
    pub gamma: f32,
    /// -1.0 to 1.0 (default 0.0; -1.0 is grayscale)
    pub saturation: f32,
    pub invert: bool,
}

impl Default for PreAdjustConfig {
    fn default() -> Self {
        Self {
            brightness: 0.0,
            contrast: 0.0,
            gamma: 1.0,
            saturation: 0.0,
            invert: false,
        }
    }
}

fn default_glitch_amount() -> f32 {
    0.55
}
fn default_glitch_frequency() -> f32 {
    2.0
}
fn default_angle() -> f32 {
    45.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlgorithmConfig {
    pub id: AlgorithmId,
    /// Virtual pixel grid scale (1..=32). Output stays crisp at full resolution.
    pub scale: u32,
    /// Decoupled cell size for grid/ordered/pattern/halftone algorithms (1.0..=32.0).
    pub cell_size: f32,
    /// Threshold / bias shift (-0.5..=0.5).
    pub threshold: f32,
    /// Error diffusion multiplier (0.0..=2.0; 1.0 is canonical, >1.0 pushes creative contrast/glitch).
    pub diffusion_strength: f32,
    /// Serpentine alternating scanline direction for error diffusion.
    pub serpentine: bool,
    /// Ordered/pattern threshold amplitude (0.0..=1.0).
    pub pattern_spread: f32,
    /// Glitch/special modulation intensity (0.0..=1.0).
    #[serde(default = "default_glitch_amount")]
    pub glitch_amount: f32,
    /// Wave / carrier / spiral / modulation frequency (0.1..=12.0).
    #[serde(default = "default_glitch_frequency")]
    pub glitch_frequency: f32,
    /// Screen / wave rotation angle in degrees (0.0..=180.0).
    #[serde(default = "default_angle")]
    pub angle: f32,
}

impl Default for AlgorithmConfig {
    fn default() -> Self {
        Self {
            id: AlgorithmId::FloydSteinberg,
            scale: 1,
            cell_size: 4.0,
            threshold: 0.0,
            diffusion_strength: 1.0,
            serpentine: true,
            pattern_spread: 0.85,
            glitch_amount: default_glitch_amount(),
            glitch_frequency: default_glitch_frequency(),
            angle: default_angle(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuantizeMode {
    /// Dither Boy style: maps pixel luminance across the palette ramp with configurable depth (2..=32).
    LuminanceRamp,
    /// Perceptual nearest-color matching in OKLab space.
    NearestOklab,
    /// Direct Euclidean RGB nearest-color matching.
    NearestRgb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RampBehavior {
    /// Smoothly interpolates intermediate tones when depth != palette size.
    #[default]
    Interpolate,
    /// Cycles palette swatches modulo length when depth != palette size (retro color-glitch mismatch).
    CycleMismatch,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColorConfig {
    pub palette_id: String,
    pub custom_colors: Option<Vec<[u8; 3]>>,
    /// Number of quantization levels / ramp depth (2..=32).
    pub depth: u32,
    pub mode: QuantizeMode,
    #[serde(default)]
    pub ramp_behavior: RampBehavior,
    #[serde(default)]
    pub reverse_ramp: bool,
    pub preserve_alpha: bool,
}

impl Default for ColorConfig {
    fn default() -> Self {
        Self {
            palette_id: "monochrome_1bit".to_string(),
            custom_colors: None,
            depth: 2,
            mode: QuantizeMode::LuminanceRamp,
            ramp_behavior: RampBehavior::Interpolate,
            reverse_ramp: false,
            preserve_alpha: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TintBlendMode {
    #[default]
    Colorize,
    Multiply,
    Screen,
    Overlay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HudDetectMode {
    #[default]
    Luminance,
    DarkBlobs,
    Edges,
    Color,
    Motion,
    TextLines,
    Faces,
    Objects,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HudProfile {
    #[default]
    CvBlob,
    FaceId,
    LocationId,
    Tactical,
    OcrScan,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HudBoxStyle {
    #[default]
    Brackets,
    FullBox,
    Circle,
    Diamond,
    Crosshair,
    Leader,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HudFillMode {
    #[default]
    None,
    Tint,
    Scanlines,
    Pixelate,
}

fn default_hud_target_color() -> [u8; 3] {
    [255, 72, 96]
}

fn default_geo_lat() -> f32 {
    35.6762
}

fn default_geo_lon() -> f32 {
    139.6503
}

fn default_step_frames() -> u32 {
    2
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisplacementMode {
    #[default]
    FlutedGlass,
    Liquid,
    Ripple,
    Kaleidoscope,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThermalPalette {
    #[default]
    FlirIron,
    Infrared,
    AcidChrome,
    Solarize,
    CobaltHeat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PixelSortAxis {
    #[default]
    Horizontal,
    Vertical,
    Diagonal,
    Radial,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PixelSortKey {
    #[default]
    Luminance,
    Hue,
    Saturation,
    Red,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlitScanMode {
    #[default]
    LinearX,
    LinearY,
    Radial,
    SineWave,
    Luminance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GraphiteBrushMode {
    #[default]
    Graphite,
    DryBrush,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaperFoldLayout {
    None,
    #[default]
    Half,
    Quarter,
    Trifold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrintWearMode {
    #[default]
    WaterStain,
    WaterRings,
    CharFront,
    Fingerprint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LenticularMode {
    #[default]
    Lenticular,
    Fresnel,
    FlutedGlass,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffractionMode {
    #[default]
    Grating,
    PolarizerStress,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilmStockLook {
    #[default]
    Kodak2383,
    Cinestill800T,
    FujiEterna,
    BleachBypass,
    Technicolor2Strip,
    TriX400,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilmGateFormat {
    #[default]
    None,
    Scope239,
    Flat185,
    Academy43,
    Super16Sprockets,
    Film35Sprockets,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnamorphicFlareTint {
    #[default]
    CobaltBlue,
    WarmAmber,
    Natural,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoirAtmosphereMode {
    #[default]
    VenetianBlinds,
    Searchlight,
    LightPillars,
    RainLens,
    LightLeak,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeatFractureMode {
    #[default]
    SchlierenHaze,
    ShatteredGlass,
    KintsugiGold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisplayOpticsMode {
    #[default]
    FiberOptic,
    TrinitronGrille,
    OledPentile,
    EInkStipple,
    DichroicGlass,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScanAxis {
    #[default]
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LichtenbergStyle {
    #[default]
    PlasmaArc,
    WoodBurn,
    InkCrack,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DarkroomProcess {
    #[default]
    Cyanotype,
    LithPrint,
    GumBichromate,
    SepiaTone,
    SeleniumTone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScanColorMode {
    #[default]
    Source,
    PhosphorCyan,
    PaletteRamp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignalFaultMode {
    #[default]
    Degauss,
    SwitchOn,
    VerticalHoldRoll,
    HorizontalHoldSlip,
    RfGhost,
    ColourLockBands,
    PictureWall,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotionBlurMode {
    #[default]
    Linear,
    RadialZoom,
    RadialSpin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LichtenbergLayout {
    #[default]
    Radial,
    Bipolar,
    Cascade,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EffectParams {
    #[serde(rename_all = "camelCase")]
    EpsilonGlow {
        /// Luminance isolation threshold (0.0..=1.0; displayed as 0..100).
        threshold: f32,
        /// Bloom gain (0.0..=3.0).
        intensity: f32,
        /// Blur spread in pixels (1.0..=64.0).
        radius: f32,
        /// Soft transition knee around threshold (0.0..=0.5).
        soft_knee: f32,
        /// Optional RGB tint override (None = natural hue glow).
        tint: Option<[u8; 3]>,
    },
    #[serde(rename_all = "camelCase")]
    ChromaticAberration {
        offset_x: f32,
        offset_y: f32,
        radial: f32,
        mix: f32,
    },
    #[serde(rename_all = "camelCase")]
    JpegGlitch {
        /// Compression / quantization brutality (0.0..=1.0).
        amount: f32,
        /// Block displacement corruption (0.0..=1.0).
        corrupt: f32,
        /// Chroma subsampling smear (0.0..=1.0).
        chroma_bleed: f32,
    },
    #[serde(rename_all = "camelCase")]
    Blur {
        radius: f32,
        mix: f32,
    },
    #[serde(rename_all = "camelCase")]
    Sharpen {
        amount: f32,
        radius: f32,
    },
    #[serde(rename_all = "camelCase")]
    Tint {
        color: [u8; 3],
        opacity: f32,
        blend: TintBlendMode,
    },
    /// Mixed Media (v6.6.6): Painterly wet-brush directional smear driven by dither contrast.
    #[serde(rename_all = "camelCase")]
    Lick {
        strength: f32,
        length: f32,
        angle: f32,
    },
    /// Mixed Media (v6.6.6): Organic paper/canvas distress, edge wobble, and print-wear grain.
    #[serde(rename_all = "camelCase")]
    StressRelief {
        strength: f32,
        scale: f32,
        grain: f32,
    },
    /// Animated directional pixel-block disintegration & rising ember/ash scatter.
    #[serde(rename_all = "camelCase")]
    PixelDisintegrate {
        /// Emission & edge-erosion intensity (0.0..=1.0).
        amount: f32,
        /// Maximum drift travel distance in dither blocks (2.0..=80.0).
        distance: f32,
        /// Drift angle in degrees (270 = rising upward, 0 = right, 90 = down, 180 = left).
        angle: f32,
        /// Lateral turbulence & swirl scatter (0.0..=1.0).
        turbulence: f32,
        /// Luminance floor above which pixels detach into sparks (0.0..=1.0).
        threshold: f32,
        /// Drift speed multiplier (0.0..=4.0; integers loop seamlessly over 48 frames at step=2).
        speed: f32,
        /// Stepped frame cadence (1 = smooth, 2 = on-2s 12fps boil, 3 = on-3s).
        step_frames: u32,
    },
    /// Animated concentric energy aura & harmonic pulse waves radiating off bright rims.
    #[serde(rename_all = "camelCase")]
    CoronaPulse {
        /// Pulse glow intensity (0.0..=2.5).
        intensity: f32,
        /// Radial reach in pixels (4.0..=72.0).
        radius: f32,
        /// Luminance threshold isolating emitting rims/cores (0.05..=0.95).
        threshold: f32,
        /// Harmonic ring frequency (1.0..=8.0).
        rings: f32,
        /// Pulse cycle speed (0.25..=4.0; integers loop seamlessly over 48 frames).
        speed: f32,
        /// Optional RGB energy tint override (None = natural hue).
        tint: Option<[u8; 3]>,
    },
    /// Animated block-snapped CRT signal-wave melt, rolling phosphor scanbar & RGB tear.
    #[serde(rename_all = "camelCase")]
    ScanlineMelt {
        /// Horizontal wave displacement strength (0.0..=1.0).
        amount: f32,
        /// Wave spatial period in dither blocks (4.0..=64.0).
        wavelength: f32,
        /// Wave scroll speed (0.25..=4.0; integers loop seamlessly over 48 frames).
        speed: f32,
        /// Rolling phosphor scanbar intensity (0.0..=1.0).
        scan_glow: f32,
        /// Animated RGB channel split on displaced scanlines (0.0..=12.0 px).
        chroma_split: f32,
        /// Stepped frame cadence (1 = smooth, 2 = on-2s, 3 = on-3s).
        step_frames: u32,
    },
    /// Animated drifting multi-tap spectral ghost echoes trailing bright contours.
    #[serde(rename_all = "camelCase")]
    EchoTrail {
        /// Echo visibility / blend strength (0.0..=1.0).
        amount: f32,
        /// Max echo offset distance in pixels (4.0..=96.0).
        distance: f32,
        /// Trail direction in degrees (270 = upward, 0 = right, etc.).
        angle: f32,
        /// Number of ghost taps (2..=8).
        taps: u32,
        /// Oscillation / drift cycle speed (0.25..=4.0; integers loop seamlessly over 48 frames).
        speed: f32,
        /// Spectral color shift across taps (0.0..=1.0).
        chroma_shift: f32,
    },
    /// Animated stackable ASCII / Unicode glyph matrix overlay with luminance gating & sweep wave.
    #[serde(rename_all = "camelCase")]
    AsciiOverlay {
        /// Built-in charset id (e.g. "classic_standard", "braille_8", "num_hex", "classic_code", "geo_stars").
        charset_id: String,
        /// Glyph cell size in pixels (6..=32).
        cell_size: u32,
        /// Blend strength over the underlying dither (0.0..=1.0).
        opacity: f32,
        /// Minimum luminance required to draw glyphs (keeps dark black void clean).
        min_lum: f32,
        /// Maximum luminance ceiling (allows isolating midtones or highlights).
        max_lum: f32,
        /// Animated glyph cycle & luminance sweep speed (0.0..=4.0; integers loop over 48 frames).
        speed: f32,
        /// Optional RGB glyph tint override (None = inherit underlying pixel color).
        tint: Option<[u8; 3]>,
    },
    /// Tactile print ink-bleed / letterpress edge pooling (Trash Machine style).
    #[serde(rename_all = "camelCase")]
    InkBleed {
        /// Overall ink bleed & distress intensity (0.0..=1.0).
        strength: f32,
        /// Ink spread & corner-pooling radius in pixels (1.0..=12.0).
        spread: f32,
        /// Organic ink-edge wobble & fiber roughness (0.0..=1.0).
        roughness: f32,
        /// Ink luminance threshold (0.1..=0.9).
        threshold: f32,
        /// Dark ink pooling boost at dense strokes (0.0..=1.0).
        pooling: f32,
        /// Animated hand-printed ink edge boil across frames (0.0..=1.0).
        #[serde(default)]
        boil: f32,
        /// Stepped frame cadence (1 = smooth, 2 = on-2s 12fps boil, 3 = on-3s).
        #[serde(default = "default_step_frames")]
        step_frames: u32,
    },
    /// Photocopier / Xerox degradation with crushed toner contrast, roller streaks, and dust.
    #[serde(rename_all = "camelCase")]
    Copyscan {
        /// Photocopy tonal crush intensity (0.0..=1.0).
        contrast: f32,
        /// Dry toner grain & stipple breakup (0.0..=1.0).
        toner_noise: f32,
        /// Vertical drum roller streaking (0.0..=1.0).
        streaks: f32,
        /// Scanner bed edge vignette shadow (0.0..=1.0).
        vignette: f32,
        /// Random dust & white toner dropout flecks (0.0..=1.0).
        speckle: f32,
        /// Animated photocopy exposure, dust & roller flicker across frames (0.0..=1.0).
        #[serde(default)]
        flicker: f32,
        /// Stepped frame cadence (1 = smooth, 2 = on-2s 12fps zine boil, 3 = on-3s).
        #[serde(default = "default_step_frames")]
        step_frames: u32,
    },
    /// Authentic analog NTSC composite / VHS tape signal degradation & optional curved CRT glass.
    #[serde(rename_all = "camelCase")]
    NtscVhs {
        /// Horizontal YIQ I/Q chroma low-pass smear & bleed (0.0..=1.0).
        chroma_bleed: f32,
        /// Composite luminance ringing / overshoot on high-contrast edges (0.0..=1.0).
        luma_ring: f32,
        /// Animated 3.58MHz subcarrier dot crawl along color transitions (0.0..=1.0).
        dot_crawl: f32,
        /// Horizontal VHS line-sync jitter & tracking wobble (0.0..=1.0).
        tape_jitter: f32,
        /// Classic bottom-edge VHS head-switching tear & noise bar (0.0..=1.0).
        head_switch: f32,
        /// Analog tape dropouts & composite snow (0.0..=1.0).
        snow: f32,
        /// Curved CRT barrel warp, phosphor scanlines & corner vignette (0.0..=1.0).
        crt_curve: f32,
        /// Stepped frame cadence (1 = smooth, 2 = on-2s, 3 = on-3s).
        #[serde(default = "default_step_frames")]
        step_frames: u32,
        #[serde(default)]
        carrier_comets: f32,
    },
    /// Brutalist & tactical computer-vision HUD: multi-mode detection (luminance, edges, color,
    /// motion, text lines, YuNet faces + landmarks, NanoDet 80-class objects), customizable HUD
    /// profiles (CV Blob, Face ID, Location ID, Tactical, OCR Scan), box styles, and interior fills.
    #[serde(rename_all = "camelCase")]
    BlobTrack {
        /// Detection threshold / confidence floor (0.05..=0.95).
        threshold: f32,
        /// Minimum blob area ratio (0.001..=0.12).
        min_area: f32,
        /// Maximum tracked targets (1..=32).
        max_blobs: u32,
        /// Draw target reticles / bounding boxes & crosshairs.
        #[serde(default = "default_true")]
        show_boxes: bool,
        /// Draw crisp pixel-font telemetry readouts.
        #[serde(default = "default_true")]
        show_labels: bool,
        /// Draw k-nearest-neighbor constellation lines between target centroids.
        #[serde(default = "default_true")]
        connect_lines: bool,
        /// Primary HUD overlay RGB color.
        color: [u8; 3],
        /// HUD blend opacity (0.0..=1.0).
        opacity: f32,
        /// Target detection backend (luminance, dark_blobs, edges, color, motion, text_lines, faces, objects).
        #[serde(default)]
        detect_mode: HudDetectMode,
        /// Visual HUD telemetry profile (cv_blob, face_id, location_id, tactical, ocr_scan).
        #[serde(default)]
        hud_profile: HudProfile,
        /// Target bounding / reticle geometry style.
        #[serde(default)]
        box_style: HudBoxStyle,
        /// Optional interior box effect (none, tint, scanlines, pixelate censor).
        #[serde(default)]
        fill_mode: HudFillMode,
        /// Run detection on the pre-dither raw source frame while compositing HUD after effects.
        #[serde(default)]
        use_raw_source: bool,
        /// Target RGB color used when `detect_mode == Color`.
        #[serde(default = "default_hud_target_color")]
        target_color: [u8; 3],
        /// Optional comma-separated custom labels assigned across tracked targets.
        #[serde(default)]
        custom_labels: String,
        /// Base latitude used for `LocationId` GPS telemetry.
        #[serde(default = "default_geo_lat")]
        geo_lat: f32,
        /// Base longitude used for `LocationId` GPS telemetry.
        #[serde(default = "default_geo_lon")]
        geo_lon: f32,
        /// Optional secondary accent RGB for primary target lock, landmarks, and scanbars.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        accent_color: Option<[u8; 3]>,
    },
    /// Optical glass & procedural coordinate displacement (Fluted Glass, Liquid, Ripple, Kaleidoscope).
    #[serde(rename_all = "camelCase")]
    Displacement {
        #[serde(default)]
        mode: DisplacementMode,
        /// Refraction / warp strength (0.0..=1.0).
        strength: f32,
        /// Feature scale / prism flute pitch / kaleidoscope sectors (4.0..=96.0).
        scale: f32,
        /// Orientation angle in degrees (0.0..=180.0).
        angle: f32,
        /// Smooth looping animation speed across timeline (0.0..=4.0).
        speed: f32,
        /// Chromatic prism dispersion across refracted edges (0.0..=1.0).
        refract_chroma: f32,
    },
    /// False-color FLIR / Infrared / Acid Chrome / Solarize thermal mapping with optional isotherm contours.
    #[serde(rename_all = "camelCase")]
    Thermal {
        #[serde(default)]
        palette: ThermalPalette,
        /// Temperature phase/offset shift (-1.0..=1.0).
        shift: f32,
        /// Thermal contrast curve (0.4..=2.5).
        contrast: f32,
        /// Topographic isotherm contour band strength (0.0..=1.0).
        contours: f32,
        /// Effect blend mix (0.0..=1.0).
        mix: f32,
        /// Preserve pure #000000 black voids without thermal lift.
        #[serde(default = "default_true")]
        preserve_black: bool,
    },
    /// Feature-snapped Voronoi crystal / low-poly triangulation facets with optional wireframe mesh.
    #[serde(rename_all = "camelCase")]
    LowPoly {
        /// Average crystal facet size in pixels (8.0..=80.0).
        cell_size: f32,
        /// Vertex organic jitter (0.0..=1.0).
        jitter: f32,
        /// Sobel edge attraction snapping crystal seams to subject contours (0.0..=1.0).
        edge_weight: f32,
        /// Facet wireframe edge opacity (0.0..=1.0).
        wireframe: f32,
        /// Optional wireframe RGB color (None = subtle darker/lighter facet seam).
        wire_color: Option<[u8; 3]>,
        /// Blend mix over underlying frame (0.0..=1.0).
        mix: f32,
    },
    /// Masked threshold pixel sorting along Horizontal, Vertical, Diagonal, or Radial axes.
    #[serde(rename_all = "camelCase")]
    PixelSort {
        #[serde(default)]
        axis: PixelSortAxis,
        #[serde(default)]
        sort_by: PixelSortKey,
        /// Lower luminance mask gate (0.0..=0.95; pixels below stay untouched).
        low_threshold: f32,
        /// Upper luminance mask gate (0.05..=1.0; pixels above stay untouched).
        high_threshold: f32,
        /// Reverse sort direction.
        #[serde(default)]
        reverse: bool,
        /// Random span break density for organic segmented streaks (0.0..=1.0).
        span_break: f32,
        /// Smooth animated threshold window drift speed across timeline (0.0..=4.0).
        drift_speed: f32,
        /// Blend mix over original pixels (0.0..=1.0).
        mix: f32,
    },
    /// Multi-frame temporal Slit-Scan time-sculpting across decoded video frames (with still fallback).
    #[serde(rename_all = "camelCase")]
    SlitScan {
        #[serde(default)]
        mode: SlitScanMode,
        /// Temporal slice depth across available video history (0.0..=1.0).
        time_depth: f32,
        /// Spatial wave / ring frequency (0.5..=8.0).
        frequency: f32,
        /// Animation phase speed across timeline (0.0..=4.0).
        speed: f32,
        /// Blend mix (0.0..=1.0).
        mix: f32,
    },
    /// Block-matching optical-flow Datamosh advecting & smearing frozen pixels across frames.
    #[serde(rename_all = "camelCase")]
    Datamosh {
        /// Motion vector advection & smear strength (0.0..=1.0).
        amount: f32,
        /// Macroblock search size in pixels (8..=32).
        block_size: u32,
        /// Persistence of moshed pixels across frames (0.0..=0.98).
        decay: f32,
        /// Periodic keyframe refresh interval in frames (0 = never reset).
        refresh_interval: u32,
        /// Extra chromatic macroblock bleed (0.0..=1.0).
        chroma_smear: f32,
    },
    /// Recursive optical video Feedback Loop blending previous rendered frame with zoom, rotation & hue drift.
    #[serde(rename_all = "camelCase")]
    FeedbackLoop {
        /// Feedback trail persistence (0.0..=0.96).
        decay: f32,
        /// Per-frame zoom factor (-0.12..=0.12; positive zooms inward).
        zoom: f32,
        /// Per-frame rotation in degrees (-15.0..=15.0).
        rotation: f32,
        /// Per-frame hue rotation drift (-1.0..=1.0).
        hue_drift: f32,
        #[serde(default)]
        blend: CompositorBlend,
    },
    /// Physical letterpress impression: deboss shadow/highlight relief, edge ink-squeeze meniscus,
    /// pressed cellulose fiber tooth, and bright dry-halo surround around heavy ink.
    #[serde(rename_all = "camelCase")]
    Letterpress {
        /// Deboss bite depth & normal relief shading (0.0..=1.0).
        impression: f32,
        /// Dark meniscus ink-squeeze buildup along ink boundaries (0.0..=1.0).
        meniscus: f32,
        /// Cellulose paper tooth relief & raised-fiber ink-miss breakthrough (0.0..=1.0).
        paper_tooth: f32,
        /// Subtle dry-pressed highlight halo bordering debossed edges (0.0..=1.0).
        dry_halo: f32,
        /// Raking directional light azimuth in degrees (0.0..=360.0).
        light_angle: f32,
    },
    /// Watercolor pigment drying-edge pooling, backrun blooms, and valley granulation on cotton paper.
    #[serde(rename_all = "camelCase")]
    PigmentPool {
        /// Capillary drying-edge pigment rim gathering (0.0..=1.0).
        edge_gather: f32,
        /// Organic wet-into-wet cauliflower backrun bloom intensity (0.0..=1.0).
        bloom_amount: f32,
        /// Fine pigment settling into cold-press paper valleys (0.0..=1.0).
        granulation: f32,
        /// Feature scale of paper tooth and drying rims (0.3..=3.0).
        scale: f32,
        /// Deterministic seed for wash and bloom lobes.
        seed: u32,
    },
    /// Tactile graphite pencil catching on paper tooth peaks or directional dry-brush bristle skips.
    #[serde(rename_all = "camelCase")]
    GraphiteDryBrush {
        #[serde(default)]
        mode: GraphiteBrushMode,
        /// Paper tooth / bristle spatial frequency scale (0.3..=3.0).
        tooth_scale: f32,
        /// Pencil pressure or brush load filling paper valleys (0.1..=1.0).
        pressure: f32,
        /// Stroke / hatch direction angle in degrees (0.0..=180.0).
        angle: f32,
        /// Bristle separation / skip contrast (0.0..=1.0).
        bristle_skip: f32,
    },
    /// Physical zine / poster fold creases with directional light shading and torn cotton deckle border.
    #[serde(rename_all = "camelCase")]
    PaperFoldEdge {
        #[serde(default)]
        fold_layout: PaperFoldLayout,
        /// Fold crease relief depth, shadow/highlight & ink-cracking wear (0.0..=1.0).
        crease_depth: f32,
        /// Torn deckle paper border intrusion (0.0..=1.0).
        deckle_edge: f32,
        /// Feathered cotton cellulose fibril spread along torn margin (0.0..=1.0).
        fiber_spread: f32,
        /// Raking light direction in degrees (0.0..=360.0).
        light_angle: f32,
    },
    /// Directional abrasive scuff tracks with dark gouged trenches and bright specular plough burrs.
    #[serde(rename_all = "camelCase")]
    ScuffScratches {
        /// Scratch swipe & track density (0.0..=1.0).
        density: f32,
        /// Gouge trench contrast & depth (0.0..=1.0).
        depth: f32,
        /// Primary scuff swipe direction in degrees (0.0..=180.0).
        angle: f32,
        /// Swipe arc curvature & cross-cut scatter (0.0..=1.0).
        curvature: f32,
        /// Specular highlight along raised plough lips (0.0..=1.0).
        burr_sheen: f32,
        /// Deterministic scratch layout seed.
        seed: u32,
    },
    /// Physical print/object wear overlays: capillary water stains, hard-water rings, charring front, or greasy fingerprints.
    #[serde(rename_all = "camelCase")]
    PrintWear {
        #[serde(default)]
        mode: PrintWearMode,
        /// Wear coverage / burn front progression (0.0..=1.0).
        amount: f32,
        /// Stain / cell / fingerprint scale (0.3..=3.0).
        scale: f32,
        /// Ochre warmth / ember glow / oil sheen intensity (0.0..=1.0).
        warmth: f32,
        /// Deterministic wear placement seed.
        seed: u32,
    },
    /// Refractive ribbed lenticular view-selector sheet or concentric Fresnel groove lens.
    #[serde(rename_all = "camelCase")]
    Lenticular {
        #[serde(default)]
        mode: LenticularMode,
        /// Lens flute / groove pitch in canonical pixels (6.0..=64.0).
        pitch: f32,
        /// Cylindrical or radial optical refraction displacement (0.0..=1.0).
        refraction: f32,
        /// Lenticular rib orientation in degrees (0.0..=180.0).
        angle: f32,
        /// Clear extruded PMMA specular ridge highlight & seam sheen (0.0..=1.0).
        sheen: f32,
    },
    /// Spectral ruled diffraction grating rainbow sheen or crossed-polarizer photoelastic stress fringes.
    #[serde(rename_all = "camelCase")]
    Diffraction {
        #[serde(default)]
        mode: DiffractionMode,
        /// Grating ruling density / stress fringe frequency (0.3..=3.0).
        pitch: f32,
        /// Spectral dispersion or birefringent fringe blend intensity (0.0..=1.0).
        intensity: f32,
        /// Grating ruling or polarizer orientation in degrees (0.0..=180.0).
        angle: f32,
        /// Static spectral / retardation phase offset (0.0..=1.0).
        phase: f32,
        /// Seamless timeline loop animation speed (0.0..=4.0).
        speed: f32,
    },
    /// Calcite crystal double-imaging: ordinary + extraordinary birefringent walk-off rays with cleavage glints.
    #[serde(rename_all = "camelCase")]
    CalciteSplit {
        /// Extraordinary ray walk-off separation in canonical pixels (0.0..=48.0).
        separation: f32,
        /// Optical axis orientation in degrees (0.0..=360.0).
        angle: f32,
        /// Relative weight of extraordinary vs ordinary image (0.0..=1.0).
        balance: f32,
        /// Sub-channel chromatic prism dispersion & crystal cleavage glint (0.0..=1.0).
        dispersion: f32,
    },
    /// 35mm / 16mm motion-picture film stock: print emulation, `.cube` 3D LUTs, red-orange halation,
    /// luminance-weighted silver-halide grain, gate weave, split-toning, and cinema aspect gates/sprockets.
    #[serde(rename_all = "camelCase")]
    FilmStock {
        #[serde(default)]
        stock: FilmStockLook,
        /// Red-orange film-base highlight halation glow (0.0..=1.0).
        halation: f32,
        /// Luminance-weighted silver-halide film grain clumping (0.0..=1.0).
        grain: f32,
        /// Sub-pixel projector gate weave & micro exposure flicker (0.0..=1.0).
        gate_weave: f32,
        #[serde(default)]
        gate: FilmGateFormat,
        /// Optional split-tone shadow RGB tint.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shadow_tint: Option<[u8; 3]>,
        /// Optional split-tone highlight RGB tint.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlight_tint: Option<[u8; 3]>,
        /// Split-toning blend strength (0.0..=1.0).
        #[serde(default)]
        split_balance: f32,
        /// Display name of imported `.cube` 3D LUT (optional).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lut_name: Option<String>,
        /// Embedded `.cube` 3D LUT contents for self-contained projects & CLI renders (optional).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lut_cube: Option<String>,
    },
    /// Anamorphic cinema lens: thresholded horizontal streak flares, Black Pro-Mist frosted highlight
    /// diffusion, tilt-shift selective focus plane, and animatable 9-blade mechanical iris wipe.
    #[serde(rename_all = "camelCase")]
    AnamorphicLens {
        /// Horizontal anamorphic streak flare intensity (0.0..=1.5).
        flare_intensity: f32,
        /// Luminance floor for anamorphic flare streaks (0.2..=0.98).
        flare_threshold: f32,
        #[serde(default)]
        flare_tint: AnamorphicFlareTint,
        /// Black Pro-Mist highlight bloom diffusion (0.0..=1.0).
        pro_mist: f32,
        /// Tilt-shift selective focus blur outside focal plane (0.0..=1.0).
        tilt_shift: f32,
        /// Normalized vertical focal plane position (0.0..=1.0).
        focus_y: f32,
        /// 9-blade mechanical aperture opening (0.0 = closed iris wipe, 1.0 = wide open).
        iris_open: f32,
    },
    /// Cinematic lighting & atmosphere: Film Noir Venetian blind gobos, volumetric sweeping searchlight,
    /// ice-crystal light pillars, rain-on-lens droplets with clean trails, and animated analog light leaks.
    #[serde(rename_all = "camelCase")]
    NoirAtmosphere {
        #[serde(default)]
        mode: NoirAtmosphereMode,
        /// Effect visibility / atmospheric density (0.0..=1.0).
        intensity: f32,
        /// Slat / beam / raindrop / leak spatial scale (0.3..=3.0).
        scale: f32,
        /// Projection or lighting azimuth angle in degrees (0.0..=180.0).
        angle: f32,
        /// Color temperature warmth (0.0 = cool steel/moonlight, 1.0 = warm tungsten/amber).
        warmth: f32,
        /// Seamless timeline loop animation speed (0.0..=4.0).
        speed: f32,
        /// Deterministic atmospheric layout seed.
        seed: u32,
    },
    /// Convective Schlieren heat-haze mirage, shattered laminated lens spiderweb glass, or molten Kintsugi gold seams.
    #[serde(rename_all = "camelCase")]
    HeatFracture {
        #[serde(default)]
        mode: HeatFractureMode,
        /// Distortion / fracture severity / gold seam width (0.0..=1.0).
        amount: f32,
        /// Plume / crack cell scale (0.3..=3.0).
        scale: f32,
        /// Seamless buoyant plume animation speed for Schlieren haze (0.0..=4.0).
        speed: f32,
        /// Deterministic fracture impact / plume seed.
        seed: u32,
    },
    /// Macro optical & electronic display surfaces: coherent fiber-optic faceplate bundle, Trinitron
    /// aperture grille, OLED PenTile subpixels, E-Ink microcapsules, and kiln-fused dichroic glass.
    #[serde(rename_all = "camelCase")]
    DisplayOptics {
        #[serde(default)]
        mode: DisplayOpticsMode,
        /// Fiber / phosphor / subpixel pitch in canonical pixels (4.0..=32.0).
        pitch: f32,
        /// Optical structure / dichroic color-shift intensity (0.0..=1.0).
        intensity: f32,
        /// Optical orientation / dichroic viewing angle in degrees (0.0..=180.0).
        angle: f32,
    },
    #[serde(rename_all = "camelCase")]
    WaterCaustics {
        intensity: f32,
        scale: f32,
        chromatic: f32,
        speed: f32,
        seed: u32,
    },
    #[serde(rename_all = "camelCase")]
    LiquidChrome {
        amount: f32,
        scale: f32,
        specular: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tint: Option<[u8; 3]>,
        speed: f32,
        seed: u32,
    },
    #[serde(rename_all = "camelCase")]
    TopographicIsolines {
        levels: u32,
        line_width: f32,
        elevation_warp: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<[u8; 3]>,
        speed: f32,
        mix: f32,
    },
    #[serde(rename_all = "camelCase")]
    DomainWarpedSmoke {
        density: f32,
        scale: f32,
        turbulence: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tint: Option<[u8; 3]>,
        speed: f32,
        seed: u32,
    },
    #[serde(rename_all = "camelCase")]
    CrumpledPaper {
        depth: f32,
        scale: f32,
        light_angle: f32,
        sheen: f32,
        seed: u32,
    },
    #[serde(rename_all = "camelCase")]
    DitheredPosterize {
        levels: u32,
        dither_strength: f32,
        contour_bias: f32,
        mix: f32,
    },
    #[serde(rename_all = "camelCase")]
    ScanProcessor {
        #[serde(default)]
        axis: ScanAxis,
        lines: u32,
        elevation: f32,
        tilt_x: f32,
        tilt_y: f32,
        line_width: f32,
        beam_glow: f32,
        occlusion: f32,
        #[serde(default)]
        color_mode: ScanColorMode,
        #[serde(default)]
        bg_dim: f32,
    },
    #[serde(rename_all = "camelCase")]
    CrtMonitor {
        bulge: f32,
        tilt_x: f32,
        tilt_y: f32,
        screen_size: f32,
        phosphor: f32,
        colour_fringe: f32,
        scanline_count: u32,
        roll_bar: f32,
        roll_speed: f32,
    },
    #[serde(rename_all = "camelCase")]
    AnalogStudioChain {
        tube_light: f32,
        tube_lag: f32,
        delay_outline: f32,
        colourizer: f32,
        #[serde(default = "default_true")]
        sync_palette: bool,
        tape_copies: u32,
        carrier_comets: f32,
        tube_lines: u32,
        refilm_exposure: f32,
        lens_aperture: f32,
    },
    #[serde(rename_all = "camelCase")]
    SignalFaults {
        #[serde(default)]
        mode: SignalFaultMode,
        amount: f32,
        scale: f32,
        angle: f32,
        speed: f32,
        seed: u32,
    },
    #[serde(rename_all = "camelCase")]
    EngineLayer {
        #[serde(default)]
        engine: RenderMode,
        #[serde(default)]
        source: EngineTrackSource,
        #[serde(default)]
        blend: CompositorBlend,
        #[serde(default)]
        mask: CompositorMask,
        #[serde(default = "default_engine_mask_threshold")]
        mask_threshold: f32,
        #[serde(default)]
        invert_mask: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        settings: Option<Box<EngineLayerSettings>>,
    },
    /// Alternative darkroom & historical photographic printing processes:
    /// Cyanotype, Lith Print, Gum Bichromate, Sepia Tone, and Selenium Tone.
    #[serde(rename_all = "camelCase")]
    DarkroomPrint {
        #[serde(default)]
        process: DarkroomProcess,
        /// Exposure offset (-1.0..=1.0).
        exposure: f32,
        /// Process contrast & characteristic curve steepness (-0.5..=1.0).
        contrast: f32,
        /// Chemistry strength / infectious bloom / split-toning balance (0.0..=1.0).
        chemistry: f32,
        /// Sensitizer brush texture & cotton paper tooth breakthrough (0.0..=1.0).
        paper_tooth: f32,
        /// Color temperature / chemical hue shift (-1.0..=1.0).
        warmth: f32,
        /// Deterministic sensitizer brush layout seed.
        seed: u32,
    },
    /// Standalone optical edge vignette with configurable midpoint, roundness, feather, and tint color.
    #[serde(rename_all = "camelCase")]
    Vignette {
        /// Vignette falloff intensity (0.0..=1.0).
        amount: f32,
        /// Radial midpoint (0.1..=0.95).
        midpoint: f32,
        /// Frame-ellipse (0.0) to pure circle (1.0) geometry blend.
        roundness: f32,
        /// Falloff softness around midpoint (0.05..=1.0).
        feather: f32,
        /// Optional vignette RGB tint color (None = pure black optical falloff).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<[u8; 3]>,
    },
    /// Optical Brown-Conrady barrel/pincushion & equidistant fisheye distortion with lateral chromatic dispersion.
    #[serde(rename_all = "camelCase")]
    LensDistortion {
        /// Radial distortion (-1.0 = barrel bulge, 0.0 = neutral, +1.0 = pincushion).
        strength: f32,
        /// Equidistant hemispherical fisheye projection blend (0.0..=1.0).
        fisheye: f32,
        /// Optical framing zoom factor (0.5..=2.0).
        zoom: f32,
        /// Lateral R/B chromatic dispersion along radial edges (0.0..=1.0).
        chromatic: f32,
    },
    /// Directional linear, radial zoom, or rotational spin motion blur.
    #[serde(rename_all = "camelCase")]
    MotionBlur {
        #[serde(default)]
        mode: MotionBlurMode,
        /// Blur travel intensity (0.0..=1.0).
        amount: f32,
        /// Linear motion angle in degrees (0.0..=360.0).
        angle: f32,
        /// Normalized radial focal center X (0.0..=1.0).
        center_x: f32,
        /// Normalized radial focal center Y (0.0..=1.0).
        center_y: f32,
        /// Number of centered integration taps (4..=32).
        samples: u32,
    },
    /// HSV hue-targeted color splash / selective color isolation or inversion.
    #[serde(rename_all = "camelCase")]
    SelectiveColor {
        /// Target RGB hue/color to isolate.
        target_color: [u8; 3],
        /// Hue/chroma match radius (0.03..=0.8).
        tolerance: f32,
        /// Transition feather softness (0.02..=0.6).
        softness: f32,
        /// Background desaturation strength (0.0..=1.0).
        desaturate_bg: f32,
        /// Selected color saturation / vibrance boost (-0.5..=1.0).
        boost_target: f32,
        /// Invert selection (keep background colored and desaturate target color).
        #[serde(default)]
        invert: bool,
    },
    /// Swirling thin-film hydrocarbon / soap-bubble Newton optical interference coating.
    #[serde(rename_all = "camelCase")]
    OilSlick {
        /// Optical film thickness multiplier in nanometers (0.2..=3.0).
        thickness: f32,
        /// Curl/fBm fluid swirl advection intensity (0.0..=1.0).
        swirl: f32,
        /// Spatial vortex scale (0.3..=3.0).
        scale: f32,
        /// Iridescent multi-order spectral blend strength (0.0..=1.0).
        iridescence: f32,
        /// Coupling from image contours & luminance into film thickness variation (0.0..=1.0).
        edge_flow: f32,
        /// Wet asphalt dark-substrate gloss contrast (0.0..=1.0).
        wet_contrast: f32,
        /// Seamless loop advection speed (0.0..=4.0).
        speed: f32,
        /// Deterministic fluid swirl seed.
        seed: u32,
    },
    /// High-voltage dielectric breakdown Lichtenberg figures (plasma arc, pyrography burn, or crisp ink veins).
    #[serde(rename_all = "camelCase")]
    Lichtenberg {
        #[serde(default)]
        style: LichtenbergStyle,
        #[serde(default)]
        layout: LichtenbergLayout,
        /// Dendritic bifurcation richness & twig count (0.1..=1.0).
        branching: f32,
        /// Primary leader trunk width in canonical pixels (0.5..=6.0).
        thickness: f32,
        /// Progressive strike expansion from electrode root to twigs (0.05..=1.0).
        growth: f32,
        /// Image edge & highlight attraction guidance (0.0..=1.0).
        image_guide: f32,
        /// Corona bloom or scorch halo spread (0.0..=1.5).
        glow: f32,
        /// Seamless discharge pulse animation speed (0.0..=4.0).
        speed: f32,
        /// Optional RGB discharge/scorch/ink tint override.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<[u8; 3]>,
        /// Deterministic discharge tree seed.
        seed: u32,
    },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineLayerSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub algorithm: Option<AlgorithmConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direct: Option<DirectConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub analog_synth: Option<AnalogSynthConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cmyk_press: Option<CmykPressConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mosaic: Option<MosaicConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ascii: Option<AsciiConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape_shifter: Option<ShapeShifterConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub riso: Option<RisoConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plotter: Option<PlotterConfig>,
}

fn default_engine_mask_threshold() -> f32 {
    0.45
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineTrackSource {
    #[default]
    Original,
    Chain,
}

fn default_layer_mix() -> f32 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectLayer {
    pub id: String,
    pub enabled: bool,
    /// Universal wet/dry blend for this FX layer (0.0 = dry/bypassed, 1.0 = full wet).
    #[serde(default = "default_layer_mix")]
    pub mix: f32,
    pub params: EffectParams,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TemporalPattern {
    #[default]
    BlueNoiseShift,
    BayerPhaseOffset,
    CrtScanlineRoll,
    InterlacedFlicker,
    AnalogFilmGrain,
    SimplexDrift,
    WaveInterference,
    CheckerStrobe,
    SeededJitter,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemporalConfig {
    pub enabled: bool,
    pub pattern: TemporalPattern,
    /// Modulation strength (0.0..=1.0).
    pub amount: f32,
    /// Animation speed multiplier (0.1..=4.0).
    pub speed: f32,
    pub seed: u32,
}

impl Default for TemporalConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            pattern: TemporalPattern::BlueNoiseShift,
            amount: 0.25,
            speed: 1.0,
            seed: 42,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimatableParam {
    Brightness,
    Contrast,
    Threshold,
    Scale,
    Depth,
    GlitchAmount,
    Angle,
    CharOffset,
    DrawProgress,
    CompositorOpacity,
    FxMix,
    CameraZoom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Easing {
    Linear,
    EaseIn,
    EaseOut,
    #[default]
    EaseInOut,
    Step,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Keyframe {
    pub frame: u32,
    pub value: f32,
    #[serde(default)]
    pub easing: Easing,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyframeTrack {
    pub param: AnimatableParam,
    /// When `param == AnimatableParam::FxMix`, targets the matching `EffectLayer.id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_fx_id: Option<String>,
    pub keyframes: Vec<Keyframe>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LfoWaveform {
    #[default]
    Sine,
    Triangle,
    Saw,
    Square,
    RandomStep,
    Perlin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LfoSync {
    #[default]
    LoopCycles,
    FreeHz,
    Quarter,
    Half,
    Bar1,
    Bar2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioBand {
    #[default]
    Bass,
    Mid,
    Treble,
    Rms,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ModulatorSource {
    #[serde(rename_all = "camelCase")]
    Lfo {
        #[serde(default)]
        waveform: LfoWaveform,
        #[serde(default)]
        sync: LfoSync,
        /// Cycles per loop (LoopCycles) or Hz (FreeHz).
        rate: f32,
        /// Tempo in BPM for musical sync divisions (40..=240).
        bpm: f32,
        /// Phase offset in normalized cycles (0.0..=1.0).
        phase: f32,
    },
    #[serde(rename_all = "camelCase")]
    Audio {
        #[serde(default)]
        band: AudioBand,
        /// Input envelope gain multiplier (0.2..=4.0).
        gain: f32,
        /// Temporal smoothing factor (0.0..=0.92).
        smooth: f32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectModParam {
    #[default]
    Primary,
    Secondary,
    Scale,
    Angle,
    Speed,
    Mix,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ModulatorTarget {
    #[serde(rename_all = "camelCase")]
    Param { param: AnimatableParam },
    #[serde(rename_all = "camelCase")]
    EffectParam {
        layer_index: usize,
        #[serde(default)]
        param: EffectModParam,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Modulator {
    pub id: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub source: ModulatorSource,
    pub target: ModulatorTarget,
    /// Modulation depth (-1.0..=1.0).
    pub depth: f32,
    /// Center offset bias (-0.5..=0.5).
    #[serde(default)]
    pub bias: f32,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioFrameEnvelope {
    pub bass: f32,
    pub mid: f32,
    pub treble: f32,
    pub rms: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoopMode {
    #[default]
    Normal,
    SeamlessCrossfade,
    PingPong,
}

fn default_loop_blend_frames() -> u32 {
    16
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DitherFadeState {
    #[serde(default)]
    pub in_enabled: bool,
    #[serde(default)]
    pub out_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fade_frames: Option<i32>,
    #[serde(default)]
    pub brightness_frames: Vec<u32>,
    #[serde(default)]
    pub scale_frames: Vec<u32>,
    #[serde(default)]
    pub replaced_brightness: Vec<Keyframe>,
    #[serde(default)]
    pub replaced_scale: Vec<Keyframe>,
}

fn deserialize_optional_nullable<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineConfig {
    pub fps: f32,
    pub total_frames: u32,
    pub trim_start: u32,
    pub trim_end: u32,
    #[serde(default)]
    pub tracks: Vec<KeyframeTrack>,
    #[serde(default)]
    pub modulators: Vec<Modulator>,
    #[serde(default)]
    pub loop_mode: LoopMode,
    #[serde(default = "default_loop_blend_frames")]
    pub loop_blend_frames: u32,
    /// `None` = omitted in legacy projects (pre-ownership metadata);
    /// `Some(None)` = explicit JSON `null` (current project, fades explicitly off);
    /// `Some(Some(state))` = active fade ownership metadata.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_optional_nullable"
    )]
    pub dither_fade: Option<Option<DitherFadeState>>,
}

impl Default for TimelineConfig {
    fn default() -> Self {
        Self {
            fps: 24.0,
            total_frames: 48,
            trim_start: 0,
            trim_end: 47,
            tracks: Vec::new(),
            modulators: Vec::new(),
            loop_mode: LoopMode::Normal,
            loop_blend_frames: default_loop_blend_frames(),
            dither_fade: Some(None),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RenderMode {
    #[default]
    Dither,
    Direct,
    AnalogSynth,
    CmykPress,
    Mosaic,
    Ascii,
    ShapeShifter,
    Risograph,
    Plotter,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectConfig {
    #[serde(default)]
    pub exposure: f32,
    #[serde(default = "default_one")]
    pub saturation: f32,
    #[serde(default)]
    pub warmth: f32,
    #[serde(default)]
    pub palette_grade: f32,
    #[serde(default = "default_true")]
    pub preserve_luma: bool,
}

impl Default for DirectConfig {
    fn default() -> Self {
        Self {
            exposure: 0.0,
            saturation: 1.0,
            warmth: 0.0,
            palette_grade: 0.0,
            preserve_luma: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnalogSynthMode {
    #[default]
    RuttEtra,
    PaikAbe,
    StudioChain,
    Oscillator,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalogSynthConfig {
    #[serde(default)]
    pub mode: AnalogSynthMode,
    #[serde(default)]
    pub scan_axis: ScanAxis,
    #[serde(default = "default_synth_scan_lines")]
    pub scan_lines: u32,
    #[serde(default = "default_synth_elevation")]
    pub elevation: f32,
    #[serde(default = "default_synth_tilt_x")]
    pub tilt_x: f32,
    #[serde(default = "default_synth_tilt_y")]
    pub tilt_y: f32,
    #[serde(default = "default_synth_beam_glow")]
    pub beam_glow: f32,
    #[serde(default)]
    pub color_mode: ScanColorMode,
    #[serde(default = "default_synth_colourizer")]
    pub colourizer: f32,
    #[serde(default = "default_synth_delay")]
    pub delay_outline: f32,
    #[serde(default = "default_synth_drive")]
    pub tube_drive: f32,
    #[serde(default = "default_synth_osc_mix")]
    pub osc_mix: f32,
    #[serde(default = "default_synth_osc_freq")]
    pub osc_freq: f32,
    #[serde(default = "default_true")]
    pub sync_palette: bool,
}

fn default_one() -> f32 { 1.0 }
fn default_synth_beam_glow() -> f32 { 1.05 }
fn default_synth_scan_lines() -> u32 { 104 }
fn default_synth_elevation() -> f32 { 0.90 }
fn default_synth_tilt_x() -> f32 { -10.0 }
fn default_synth_tilt_y() -> f32 { 16.0 }
fn default_synth_colourizer() -> f32 { 0.78 }
fn default_synth_delay() -> f32 { 0.48 }
fn default_synth_drive() -> f32 { 1.45 }
fn default_synth_osc_mix() -> f32 { 0.35 }
fn default_synth_osc_freq() -> f32 { 6.0 }

impl Default for AnalogSynthConfig {
    fn default() -> Self {
        Self {
            mode: AnalogSynthMode::RuttEtra,
            scan_axis: ScanAxis::Horizontal,
            scan_lines: 104,
            elevation: 0.90,
            tilt_x: -10.0,
            tilt_y: 16.0,
            beam_glow: 1.05,
            color_mode: ScanColorMode::PhosphorCyan,
            colourizer: 0.78,
            delay_outline: 0.48,
            tube_drive: 1.45,
            osc_mix: 0.35,
            osc_freq: 6.0,
            sync_palette: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CmykScreenMode {
    #[default]
    Rosette,
    Stochastic,
    Engraving,
    CrossEngrave,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CmykPressConfig {
    #[serde(default)]
    pub screen: CmykScreenMode,
    #[serde(default = "default_cmyk_lpi")]
    pub lpi: f32,
    #[serde(default = "default_cmyk_dot_gain")]
    pub dot_gain: f32,
    #[serde(default = "default_cmyk_misreg")]
    pub misregistration: f32,
    #[serde(default = "default_cmyk_key")]
    pub key_black: f32,
    #[serde(default)]
    pub paper_stock: RisoPaperStock,
    #[serde(default = "default_cmyk_grain")]
    pub paper_grain: f32,
    #[serde(default)]
    pub angle_offset: f32,
    #[serde(default)]
    pub sync_palette: bool,
}

fn default_cmyk_lpi() -> f32 { 52.0 }
fn default_cmyk_dot_gain() -> f32 { 0.28 }
fn default_cmyk_misreg() -> f32 { 1.4 }
fn default_cmyk_key() -> f32 { 0.75 }
fn default_cmyk_grain() -> f32 { 0.28 }

impl Default for CmykPressConfig {
    fn default() -> Self {
        Self {
            screen: CmykScreenMode::Rosette,
            lpi: 52.0,
            dot_gain: 0.28,
            misregistration: 1.4,
            key_black: 0.75,
            paper_stock: RisoPaperStock::WarmCream,
            paper_grain: 0.28,
            angle_offset: 0.0,
            sync_palette: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MosaicStyle {
    #[default]
    Voronoi,
    Delaunay,
    StainedGlass,
    Isometric,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MosaicConfig {
    #[serde(default)]
    pub style: MosaicStyle,
    #[serde(default = "default_mosaic_cell")]
    pub cell_size: f32,
    #[serde(default = "default_mosaic_jitter")]
    pub jitter: f32,
    #[serde(default = "default_mosaic_edge")]
    pub edge_adapt: f32,
    #[serde(default = "default_mosaic_grout")]
    pub grout_width: f32,
    #[serde(default = "default_mosaic_grout_color")]
    pub grout_color: [u8; 3],
    #[serde(default = "default_mosaic_bevel")]
    pub bevel: f32,
    #[serde(default)]
    pub sync_palette: bool,
    #[serde(default = "default_mosaic_seed")]
    pub seed: u32,
}

fn default_mosaic_cell() -> f32 { 28.0 }
fn default_mosaic_jitter() -> f32 { 0.72 }
fn default_mosaic_edge() -> f32 { 0.55 }
fn default_mosaic_grout() -> f32 { 1.6 }
fn default_mosaic_grout_color() -> [u8; 3] { [14, 15, 19] }
fn default_mosaic_bevel() -> f32 { 0.38 }
fn default_mosaic_seed() -> u32 { 42 }

impl Default for MosaicConfig {
    fn default() -> Self {
        Self {
            style: MosaicStyle::Voronoi,
            cell_size: 28.0,
            jitter: 0.72,
            edge_adapt: 0.55,
            grout_width: 1.6,
            grout_color: [14, 15, 19],
            bevel: 0.38,
            sync_palette: false,
            seed: 42,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NeoGlowConfig {
    pub enabled: bool,
    /// Sweep direction in degrees (0..=360).
    pub direction: f32,
    /// Highlight band width (0.05..=0.8).
    pub length: f32,
    /// Peak brightness boost (0.0..=2.5).
    pub brightness: f32,
    /// Visibility of unlit characters (0.0..=1.0).
    pub base_visibility: f32,
    /// Sweep speed multiplier.
    pub speed: f32,
    /// Optional custom glow color (None = palette highlight).
    pub color: Option<[u8; 3]>,
}

impl Default for NeoGlowConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            direction: 90.0,
            length: 0.25,
            brightness: 1.5,
            base_visibility: 0.35,
            speed: 1.0,
            color: Some([120, 255, 130]),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AsciiConfig {
    pub charset_id: String,
    /// Optional custom character injection string (overrides charset when non-empty).
    pub custom_chars: String,
    /// Glyph cell size in pixels (6..=32).
    pub cell_size: u32,
    /// Character ramp depth (2..=32).
    pub depth: u32,
    /// Luminance-to-glyph shift (-1.0..=1.0, animatable).
    pub char_offset: f32,
    /// None = palette-mapped characters; Some(rgb) = single-color characters.
    pub single_color: Option<[u8; 3]>,
    /// None = transparent background; Some(rgb) = solid background color.
    pub bg_color: Option<[u8; 3]>,
    #[serde(default)]
    pub neo_glow: NeoGlowConfig,
}

impl Default for AsciiConfig {
    fn default() -> Self {
        Self {
            charset_id: "classic_standard".into(),
            custom_chars: String::new(),
            cell_size: 10,
            depth: 10,
            char_offset: 0.0,
            single_color: None,
            bg_color: Some([10, 11, 14]),
            neo_glow: NeoGlowConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuiltinShape {
    #[default]
    Dot,
    Ring,
    Square,
    HollowSquare,
    Diamond,
    TriangleUp,
    TriangleDown,
    Cross,
    Plus,
    Star4,
    Star5,
    Hexagon,
    Slash,
    Backslash,
    Heart,
    Skull,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShapeDistribution {
    #[default]
    Grid,
    Hex,
    Jittered,
    Wave,
    Twist,
    Radial,
    Polar,
    PerlinFlow,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomShape {
    pub id: String,
    pub name: String,
    pub size: u32,
    /// Row-major `size * size` grayscale mask (`0..=255`).
    pub mask: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShapeBand {
    pub id: String,
    pub min_lum: f32,
    pub max_lum: f32,
    pub shape: BuiltinShape,
    /// Optional ID referencing `ShapeShifterConfig.custom_shapes`.
    pub custom_shape_id: Option<String>,
    /// Per-band shape scale (0.15..=2.0).
    pub size: f32,
    /// Per-band orientation in degrees (0..=360).
    pub rotation: f32,
    /// Visual & coverage weighting (0.2..=2.0).
    pub weight: f32,
    /// Optional explicit color override (None = sample from active palette).
    pub color: Option<[u8; 3]>,
}

fn default_warp_amount() -> f32 {
    0.35
}
fn default_warp_frequency() -> f32 {
    2.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShapeShifterConfig {
    pub cell_size: u32,
    pub distribution: ShapeDistribution,
    pub jitter: f32,
    pub bg_color: Option<[u8; 3]>,
    pub bands: Vec<ShapeBand>,
    #[serde(default)]
    pub custom_shapes: Vec<CustomShape>,
    /// Coordinate warp amplitude for Wave / Twist / Radial / Polar / PerlinFlow grids (0.0..=1.0).
    #[serde(default = "default_warp_amount")]
    pub warp_amount: f32,
    /// Coordinate warp spatial frequency (0.2..=8.0).
    #[serde(default = "default_warp_frequency")]
    pub warp_frequency: f32,
    /// Continuous luminance-to-scale interpolation for smooth Vectoraster halftone sizing.
    #[serde(default)]
    pub luma_scale: bool,
    /// Rotate each shape along the local Sobel image contour tangent.
    #[serde(default)]
    pub edge_rotate: bool,
}

impl Default for ShapeShifterConfig {
    fn default() -> Self {
        Self {
            cell_size: 12,
            distribution: ShapeDistribution::Grid,
            jitter: 0.35,
            bg_color: Some([10, 11, 14]),
            warp_amount: default_warp_amount(),
            warp_frequency: default_warp_frequency(),
            luma_scale: false,
            edge_rotate: false,
            bands: vec![
                ShapeBand {
                    id: "band_1".into(),
                    min_lum: 0.0,
                    max_lum: 0.22,
                    shape: BuiltinShape::Dot,
                    custom_shape_id: None,
                    size: 0.35,
                    rotation: 0.0,
                    weight: 1.0,
                    color: None,
                },
                ShapeBand {
                    id: "band_2".into(),
                    min_lum: 0.22,
                    max_lum: 0.45,
                    shape: BuiltinShape::Cross,
                    custom_shape_id: None,
                    size: 0.72,
                    rotation: 0.0,
                    weight: 1.0,
                    color: None,
                },
                ShapeBand {
                    id: "band_3".into(),
                    min_lum: 0.45,
                    max_lum: 0.68,
                    shape: BuiltinShape::Diamond,
                    custom_shape_id: None,
                    size: 0.85,
                    rotation: 0.0,
                    weight: 1.0,
                    color: None,
                },
                ShapeBand {
                    id: "band_4".into(),
                    min_lum: 0.68,
                    max_lum: 0.86,
                    shape: BuiltinShape::Star4,
                    custom_shape_id: None,
                    size: 0.95,
                    rotation: 0.0,
                    weight: 1.0,
                    color: None,
                },
                ShapeBand {
                    id: "band_5".into(),
                    min_lum: 0.86,
                    max_lum: 1.0,
                    shape: BuiltinShape::Square,
                    custom_shape_id: None,
                    size: 1.0,
                    rotation: 0.0,
                    weight: 1.0,
                    color: None,
                },
            ],
            custom_shapes: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RisoPaperStock {
    #[default]
    WarmCream,
    Newsprint,
    PureWhite,
    Kraft,
    Obsidian,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RisoScreenMode {
    #[default]
    StochasticGrain,
    HalftoneDot,
    HalftoneLine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RisoPaperTexture {
    #[default]
    Classic,
    Cellulose,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RisoSeparationMode {
    #[default]
    AutoSpot,
    LuminanceBands,
    ChannelRgb,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RisoDrum {
    pub id: String,
    pub ink_id: String,
    pub name: String,
    pub color: [u8; 3],
    pub enabled: bool,
    /// Ink coverage gain (0.0..=1.5).
    pub density: f32,
    /// Screen angle in degrees (0.0..=180.0).
    pub angle: f32,
    /// Physical drum misregistration X offset in pixels (-24.0..=24.0).
    pub offset_x: f32,
    /// Physical drum misregistration Y offset in pixels (-24.0..=24.0).
    pub offset_y: f32,
    #[serde(default)]
    pub screen: RisoScreenMode,
    /// Optional explicit index into the active palette ramp when `sync_palette` is enabled.
    /// `None` lets the engine automatically pick a distinct paper-contrasting swatch.
    #[serde(default)]
    pub palette_slot: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RisoConfig {
    #[serde(default)]
    pub paper_stock: RisoPaperStock,
    #[serde(default)]
    pub custom_paper: Option<[u8; 3]>,
    /// Physical uncoated paper fiber texture intensity (0.0..=1.0).
    pub paper_grain: f32,
    /// Paper fiber synthesis model (`classic` default preserves v0.2.0 renders; `cellulose` uses 3-sheet matted pulp fibers).
    #[serde(default)]
    pub paper_texture: RisoPaperTexture,
    /// Halftone screen cell / grain coarseness (2.0..=24.0).
    pub cell_size: f32,
    /// Multiply overprint translucency (0.0 = opaque knockout, 1.0 = full soy-ink multiply).
    pub overprint: f32,
    #[serde(default)]
    pub separation: RisoSeparationMode,
    /// Animated per-frame sheet-feed drum misregistration jitter in pixels (0.0..=12.0).
    #[serde(default)]
    pub misreg_drift: f32,
    /// Stepped frame cadence for print boil & drum drift (1 = smooth, 2 = on-2s, 3 = on-3s).
    #[serde(default = "default_step_frames")]
    pub step_frames: u32,
    /// When true, drum ink colors automatically sync from the active Palette Bank colors.
    /// Defaults to `false` when deserializing legacy project files so saved spot inks stay exact.
    #[serde(default)]
    pub sync_palette: bool,
    pub drums: Vec<RisoDrum>,
}

impl Default for RisoConfig {
    fn default() -> Self {
        Self {
            paper_stock: RisoPaperStock::WarmCream,
            custom_paper: None,
            paper_grain: 0.35,
            paper_texture: RisoPaperTexture::Classic,
            cell_size: 5.0,
            overprint: 0.88,
            separation: RisoSeparationMode::AutoSpot,
            misreg_drift: 0.0,
            step_frames: 2,
            sync_palette: true,
            drums: vec![
                RisoDrum {
                    id: "drum_1".into(),
                    ink_id: "fluorescent_pink".into(),
                    name: "Fluorescent Pink".into(),
                    color: [255, 72, 176],
                    enabled: true,
                    density: 1.05,
                    angle: 15.0,
                    offset_x: 1.5,
                    offset_y: -1.0,
                    screen: RisoScreenMode::StochasticGrain,
                    palette_slot: None,
                },
                RisoDrum {
                    id: "drum_2".into(),
                    ink_id: "federal_blue".into(),
                    name: "Federal Blue".into(),
                    color: [61, 85, 136],
                    enabled: true,
                    density: 1.05,
                    angle: 75.0,
                    offset_x: -1.5,
                    offset_y: 1.0,
                    screen: RisoScreenMode::StochasticGrain,
                    palette_slot: None,
                },
                RisoDrum {
                    id: "drum_3".into(),
                    ink_id: "sunflower".into(),
                    name: "Sunflower".into(),
                    color: [255, 181, 17],
                    enabled: true,
                    density: 0.95,
                    angle: 45.0,
                    offset_x: 0.5,
                    offset_y: 1.5,
                    screen: RisoScreenMode::StochasticGrain,
                    palette_slot: None,
                },
            ],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompositorBlend {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Difference,
    Exclusion,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompositorMask {
    #[default]
    None,
    Highlights,
    Shadows,
    Edges,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompositorConfig {
    #[serde(default)]
    pub blend: CompositorBlend,
    /// Effect output opacity blended over source (0.0..=1.0; default 1.0).
    pub opacity: f32,
    #[serde(default)]
    pub mask: CompositorMask,
    /// Threshold for Highlights / Shadows / Edges mask (0.0..=1.0).
    pub mask_threshold: f32,
    /// Smooth transition feather around threshold (0.02..=0.6).
    pub mask_softness: f32,
    #[serde(default)]
    pub invert_mask: bool,
}

impl Default for CompositorConfig {
    fn default() -> Self {
        Self {
            blend: CompositorBlend::Normal,
            opacity: 1.0,
            mask: CompositorMask::None,
            mask_threshold: 0.45,
            mask_softness: 0.18,
            invert_mask: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlotterAlgorithm {
    #[default]
    LineRaster,
    FlowField,
    VoronoiStipple,
    SquiggleSpiral,
    ScanLines,
}

fn default_draw_progress() -> f32 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlotterConfig {
    #[serde(default)]
    pub algorithm: PlotterAlgorithm,
    /// Line spacing, stipple pitch, or spiral turn pitch in pixels (3.0..=32.0).
    pub spacing: f32,
    /// Minimum pen stroke width in pixels (0.2..=4.0).
    pub min_stroke: f32,
    /// Maximum pen stroke width in pixels (0.5..=12.0).
    pub max_stroke: f32,
    /// Raster line orientation angle in degrees (0.0..=180.0).
    pub angle: f32,
    /// Wave modulation / streamline curl / squiggle amplitude (0.0..=1.0).
    pub curvature: f32,
    /// Lloyd relaxation passes (Stipple) or streamline length factor (FlowField) (1..=12).
    pub iterations: u32,
    /// Tone cutoff floor below which no pen marks are emitted (0.0..=0.9).
    pub threshold: f32,
    /// false = darkness drives ink (classic paper); true = brightness drives ink (neon/gold on black).
    #[serde(default)]
    pub invert_tone: bool,
    /// Multi-pen mode: sample pen color per stroke/dot (snapped to the active Palette Bank when
    /// `sync_palette` is true, or quantized from raw source RGB when unlinked).
    #[serde(default)]
    pub use_source_color: bool,
    /// When true (default), Plotter pen colors (and optional palette paper) follow the active Palette Bank live.
    #[serde(default = "default_true")]
    pub sync_palette: bool,
    /// When true alongside `sync_palette`, derives paper background from the active Palette Bank's dark/light extreme.
    #[serde(default)]
    pub palette_bg: bool,
    /// Optional explicit swatch index into the active Palette Bank for mono-pen mode when `sync_palette` is enabled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ink_palette_slot: Option<usize>,
    /// Primary pen ink RGB color (used when `sync_palette` is false or palette ramp is unavailable).
    pub ink_color: [u8; 3],
    /// Paper / canvas background RGB (None = transparent; overridden by palette paper when `sync_palette && palette_bg`).
    pub bg_color: Option<[u8; 3]>,
    /// Progressive pen-plotter draw-on reveal (0.0..=1.0; animatable).
    #[serde(default = "default_draw_progress")]
    pub draw_progress: f32,
}

impl Default for PlotterConfig {
    fn default() -> Self {
        Self {
            algorithm: PlotterAlgorithm::LineRaster,
            spacing: 7.0,
            min_stroke: 0.6,
            max_stroke: 3.4,
            angle: 0.0,
            curvature: 0.45,
            iterations: 4,
            threshold: 0.08,
            invert_tone: false,
            use_source_color: false,
            sync_palette: true,
            palette_bg: false,
            ink_palette_slot: None,
            ink_color: [22, 22, 26],
            bg_color: Some([246, 242, 232]),
            draw_progress: 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GeneratorKind {
    #[default]
    KineticType,
    MeshGradient,
    SimplexNoise,
    OpticalMoire,
    CombedMarbling,
    ContourStrata,
    Lichtenberg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrataLayout {
    #[default]
    Damascus,
    AgateCavity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KineticTypeLayout {
    #[default]
    Wave,
    Ribbon,
    RepeatGrid,
    SwissPoster,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneratorConfig {
    /// When true, replaces the input media with the live procedural/kinetic-type canvas.
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub kind: GeneratorKind,
    #[serde(default)]
    pub layout: KineticTypeLayout,
    /// Layout mode when `kind == GeneratorKind::ContourStrata` (`damascus` vs `agate_cavity`).
    #[serde(default)]
    pub strata_layout: StrataLayout,
    /// Electrode geometry when `kind == GeneratorKind::Lichtenberg` (`radial`, `bipolar`, `cascade`).
    #[serde(default)]
    pub lichtenberg_layout: LichtenbergLayout,
    /// Primary headline text for Kinetic Type mode.
    pub text: String,
    /// Optional secondary line / poster caption.
    #[serde(default)]
    pub subtext: String,
    /// Feature scale / type size multiplier (0.25..=3.0).
    pub scale: f32,
    /// Animation speed cycles per loop (0.0..=4.0).
    pub speed: f32,
    /// Distortion / warp / complexity intensity (0.0..=1.0).
    pub distortion: f32,
    /// Rotation / gradient / wave angle in degrees (0.0..=360.0).
    pub angle: f32,
    /// Primary foreground / highlight RGB color.
    pub color_a: [u8; 3],
    /// Secondary accent RGB color.
    pub color_b: [u8; 3],
    /// Canvas background RGB color.
    pub bg_color: [u8; 3],
    pub seed: u32,
}

impl Default for GeneratorConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            kind: GeneratorKind::KineticType,
            layout: KineticTypeLayout::Wave,
            strata_layout: StrataLayout::Damascus,
            lichtenberg_layout: LichtenbergLayout::Radial,
            text: "CHROMOTH".into(),
            subtext: "SIGNAL LAB 04".into(),
            scale: 1.0,
            speed: 1.0,
            distortion: 0.45,
            angle: 12.0,
            color_a: [244, 244, 240],
            color_b: [208, 255, 68],
            bg_color: [0, 0, 0],
            seed: 42,
        }
    }
}

fn default_camera_zoom() -> f32 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CameraConfig {
    /// When true, applies cinema camera zoom, pan, rotation, and handheld drift to the input frame.
    #[serde(default)]
    pub enabled: bool,
    /// Base optical zoom factor (0.5..=3.0; 1.0 = neutral).
    #[serde(default = "default_camera_zoom")]
    pub zoom: f32,
    /// Animated zoom delta across the loop (-0.6..=0.8).
    #[serde(default)]
    pub zoom_delta: f32,
    /// Base horizontal pan offset (-0.5..=0.5 normalized width).
    #[serde(default)]
    pub pan_x: f32,
    /// Base vertical pan offset (-0.5..=0.5 normalized height).
    #[serde(default)]
    pub pan_y: f32,
    /// Animated horizontal pan sweep across the loop (-0.5..=0.5).
    #[serde(default)]
    pub pan_delta_x: f32,
    /// Animated vertical pan sweep across the loop (-0.5..=0.5).
    #[serde(default)]
    pub pan_delta_y: f32,
    /// Static camera roll rotation in degrees (-45.0..=45.0).
    #[serde(default)]
    pub rotation: f32,
    /// Organic handheld micro-drift & breathing amplitude (0.0..=1.0).
    #[serde(default)]
    pub handheld: f32,
    /// Animation speed cycles per loop (0.0..=4.0).
    #[serde(default = "default_camera_zoom")]
    pub speed: f32,
    /// When true, pan/zoom oscillate smoothly back to start so loops close seamlessly.
    #[serde(default = "default_true")]
    pub seamless_loop: bool,
}

impl Default for CameraConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            zoom: 1.0,
            zoom_delta: 0.16,
            pan_x: 0.0,
            pan_y: 0.0,
            pan_delta_x: 0.06,
            pan_delta_y: 0.0,
            rotation: 0.0,
            handheld: 0.25,
            speed: 1.0,
            seamless_loop: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PipelineConfig {
    pub version: u32,
    #[serde(default)]
    pub mode: RenderMode,
    pub pre_adjust: PreAdjustConfig,
    pub algorithm: AlgorithmConfig,
    pub color: ColorConfig,
    #[serde(default)]
    pub effect_stack: Vec<EffectLayer>,
    #[serde(default)]
    pub temporal: TemporalConfig,
    #[serde(default)]
    pub timeline: TimelineConfig,
    #[serde(default)]
    pub ascii: AsciiConfig,
    #[serde(default)]
    pub shape_shifter: ShapeShifterConfig,
    #[serde(default)]
    pub riso: RisoConfig,
    #[serde(default)]
    pub plotter: PlotterConfig,
    #[serde(default)]
    pub direct: DirectConfig,
    #[serde(default)]
    pub analog_synth: AnalogSynthConfig,
    #[serde(default)]
    pub cmyk_press: CmykPressConfig,
    #[serde(default)]
    pub mosaic: MosaicConfig,
    #[serde(default)]
    pub generator: GeneratorConfig,
    #[serde(default)]
    pub compositor: CompositorConfig,
    #[serde(default)]
    pub camera: CameraConfig,
}

impl Default for PipelineConfig {
    fn default() -> Self {
        Self {
            version: 2,
            mode: RenderMode::Dither,
            pre_adjust: PreAdjustConfig::default(),
            algorithm: AlgorithmConfig::default(),
            color: ColorConfig::default(),
            effect_stack: Vec::new(),
            temporal: TemporalConfig::default(),
            timeline: TimelineConfig::default(),
            ascii: AsciiConfig::default(),
            shape_shifter: ShapeShifterConfig::default(),
            riso: RisoConfig::default(),
            plotter: PlotterConfig::default(),
            direct: DirectConfig::default(),
            analog_synth: AnalogSynthConfig::default(),
            cmyk_press: CmykPressConfig::default(),
            mosaic: MosaicConfig::default(),
            generator: GeneratorConfig::default(),
            compositor: CompositorConfig::default(),
            camera: CameraConfig::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Palette {
    pub id: String,
    pub name: String,
    pub category: String,
    pub colors: Vec<[u8; 3]>,
    #[serde(default)]
    pub builtin: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaletteExtractionMethod {
    OklabKMeans,
    MedianCut,
    RetroContrast,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaletteFileFormat {
    Json,
    Hex,
    Gpl,
}

#[derive(Debug, Clone)]
pub struct RenderOutput {
    pub frame: ImageFrame,
    pub grid_width: u32,
    pub grid_height: u32,
    pub render_ms: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "format", rename_all = "snake_case")]
pub enum ExportFormat {
    Png,
    Jpg { quality: u8 },
    Webp,
}
