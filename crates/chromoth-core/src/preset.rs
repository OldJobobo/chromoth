use serde::{Deserialize, Serialize};

use crate::palette_io::slugify_id;
use crate::types::{
    AlgorithmConfig, AlgorithmId, AnalogSynthConfig, AnalogSynthMode, AnamorphicFlareTint,
    AsciiConfig, CameraConfig, CmykPressConfig, CmykScreenMode, ColorConfig, CompositorBlend,
    CompositorConfig, CompositorMask, DiffractionMode, DirectConfig, DisplacementMode,
    DisplayOpticsMode, DitherError, EffectLayer, EffectModParam, EffectParams, EngineTrackSource,
    FilmGateFormat, FilmStockLook, GeneratorConfig, GeneratorKind, GraphiteBrushMode,
    HeatFractureMode, HudBoxStyle, HudDetectMode, HudFillMode, HudProfile, KineticTypeLayout,
    LenticularMode, LfoSync, LfoWaveform, Modulator, ModulatorSource, ModulatorTarget,
    MosaicConfig, MosaicStyle, NoirAtmosphereMode, PaperFoldLayout, PipelineConfig, PixelSortAxis,
    PixelSortKey, PlotterAlgorithm, PlotterConfig, PreAdjustConfig, PrintWearMode, QuantizeMode,
    RampBehavior, RenderMode, RisoConfig, RisoPaperStock, RisoPaperTexture, ScanAxis,
    ScanColorMode, ShapeDistribution, ShapeShifterConfig, SignalFaultMode, StrataLayout,
    TemporalConfig, ThermalPalette, TimelineConfig,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub category: String,
    #[serde(default)]
    pub description: String,
    pub config: PipelineConfig,
    #[serde(default)]
    pub builtin: bool,
}

pub const MAX_PRESET_FILE_BYTES: usize = 8 * 1024 * 1024;

pub fn export_preset_bytes(preset: &Preset) -> Result<Vec<u8>, DitherError> {
    crate::control::validate_pipeline_config(&preset.config)
        .map_err(|e| DitherError::EncodeError(format!("Invalid preset config: {e}")))?;
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct ExportEnvelope<'a> {
        format: &'static str,
        version: u32,
        id: &'a str,
        name: &'a str,
        category: &'a str,
        description: &'a str,
        config: &'a PipelineConfig,
    }
    let env = ExportEnvelope {
        format: "chromoth_preset",
        version: 2,
        id: &preset.id,
        name: &preset.name,
        category: &preset.category,
        description: &preset.description,
        config: &preset.config,
    };
    let bytes = serde_json::to_vec_pretty(&env).map_err(|e| DitherError::EncodeError(e.to_string()))?;
    if bytes.len() > MAX_PRESET_FILE_BYTES {
        return Err(DitherError::EncodeError(format!(
            "Preset export size ({} bytes) exceeds {} MiB limit; remove or shrink embedded .cube LUTs",
            bytes.len(),
            MAX_PRESET_FILE_BYTES / (1024 * 1024)
        )));
    }
    Ok(bytes)
}

pub fn import_preset_bytes(filename: &str, bytes: &[u8]) -> Result<Preset, DitherError> {
    if bytes.len() > MAX_PRESET_FILE_BYTES {
        return Err(DitherError::PresetParseError(format!(
            "Preset file exceeds {} MiB safety limit",
            MAX_PRESET_FILE_BYTES / (1024 * 1024)
        )));
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|e| DitherError::PresetParseError(e.to_string()))?;
    let val: serde_json::Value = serde_json::from_str(text)
        .map_err(|e| DitherError::PresetParseError(format!("Invalid JSON: {e}")))?;

    let stem = std::path::Path::new(filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Imported Preset");

    // Accept either a full Preset object OR a raw PipelineConfig JSON, validating both strictly
    let preset = if val.get("config").is_some() {
        let mut preset: Preset = serde_json::from_value(val)
            .map_err(|e| DitherError::PresetParseError(format!("Invalid preset schema: {e}")))?;
        preset.builtin = false;
        if preset.name.trim().is_empty() {
            preset.name = stem.replace(['_', '-'], " ");
        }
        if preset.category.trim().is_empty() {
            preset.category = "Imported".into();
        }
        if preset.id.trim().is_empty() {
            preset.id = format!("preset_{}", slugify_id(&preset.name));
        }
        preset
    } else {
        let config: PipelineConfig = serde_json::from_value(val)
            .map_err(|e| DitherError::PresetParseError(format!("Invalid pipeline config: {e}")))?;
        let name = stem.replace(['_', '-'], " ");
        Preset {
            id: format!("preset_{}", slugify_id(&name)),
            name,
            category: "Imported".into(),
            description: "Imported pipeline preset".into(),
            config,
            builtin: false,
        }
    };
    crate::control::validate_pipeline_config(&preset.config)
        .map_err(|e| DitherError::PresetParseError(format!("Invalid preset config: {e}")))?;
    Ok(preset)
}

pub fn builtin_presets() -> Vec<Preset> {
    vec![
        Preset {
            id: "builtin_mac_1bit".into(),
            name: "Macintosh 1-Bit Crisp".into(),
            category: "Classic".into(),
            description: "High-contrast Atkinson error diffusion on obsidian/paper 1-bit tones.".into(),
            config: PipelineConfig {
                version: 1,
                mode: RenderMode::Dither,
                pre_adjust: PreAdjustConfig {
                    brightness: 0.04,
                    contrast: 0.18,
                    gamma: 1.0,
                    saturation: -1.0,
                    invert: false,
                },
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::Atkinson,
                    scale: 2,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "monochrome_1bit".into(),
                    depth: 2,
                    mode: QuantizeMode::LuminanceRamp,
                    ..ColorConfig::default()
                },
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
            },
            builtin: true,
        },
        Preset {
            id: "builtin_cmyk_print".into(),
            name: "CMYK Newsprint Plate".into(),
            category: "Print".into(),
            description: "True 4-channel angled CMYK halftone screen separation on full-color images.".into(),
            config: PipelineConfig {
                version: 1,
                mode: RenderMode::Dither,
                pre_adjust: PreAdjustConfig {
                    contrast: 0.12,
                    saturation: 0.2,
                    ..PreAdjustConfig::default()
                },
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::CmykHalftone,
                    scale: 1,
                    cell_size: 6.0,
                    angle: 0.0,
                    pattern_spread: 0.9,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "pure_bw".into(),
                    depth: 4,
                    mode: QuantizeMode::NearestOklab,
                    ..ColorConfig::default()
                },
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
            },
            builtin: true,
        },
        Preset {
            id: "builtin_cyber_modulation".into(),
            name: "Cyber Rim Modulation".into(),
            category: "Glitch".into(),
            description: "Uniform Modulation X pulling rim highlights into glowing orange-red pixel strings.".into(),
            config: PipelineConfig {
                version: 1,
                mode: RenderMode::Dither,
                pre_adjust: PreAdjustConfig {
                    brightness: -0.14,
                    contrast: 0.32,
                    gamma: 0.95,
                    saturation: 0.0,
                    invert: false,
                },
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::UniformModulationX,
                    scale: 2,
                    glitch_amount: 0.72,
                    glitch_frequency: 2.5,
                    diffusion_strength: 1.15,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "cyber_rim".into(),
                    depth: 5,
                    mode: QuantizeMode::LuminanceRamp,
                    ..ColorConfig::default()
                },
                effect_stack: vec![
                    EffectLayer {
                        id: "fx_cyber_glow".into(),
                        enabled: true,
                        mix: 1.0,
                        params: EffectParams::EpsilonGlow {
                            threshold: 0.68,
                            intensity: 1.45,
                            radius: 22.0,
                            soft_knee: 0.08,
                            tint: None,
                        },
                    },
                    EffectLayer {
                        id: "fx_cyber_ca".into(),
                        enabled: true,
                        mix: 1.0,
                        params: EffectParams::ChromaticAberration {
                            offset_x: 2.0,
                            offset_y: 0.0,
                            radial: 0.15,
                            mix: 0.75,
                        },
                    },
                ],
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
            },
            builtin: true,
        },
        Preset {
            id: "builtin_beehive_broken".into(),
            name: "Beehive Broken Bitmap".into(),
            category: "Glitch".into(),
            description: "Pushes Beehive Cell Size below grid resolution to intentionally fracture cells into dotted grids.".into(),
            config: PipelineConfig {
                version: 1,
                mode: RenderMode::Dither,
                pre_adjust: PreAdjustConfig {
                    brightness: -0.12,
                    contrast: 0.42,
                    gamma: 1.0,
                    saturation: -0.4,
                    invert: false,
                },
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::Beehive,
                    scale: 3,
                    cell_size: 1.75,
                    pattern_spread: 0.92,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "phosphor_lime".into(),
                    depth: 4,
                    mode: QuantizeMode::LuminanceRamp,
                    ..ColorConfig::default()
                },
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
            },
            builtin: true,
        },
        Preset {
            id: "builtin_modulation_lines".into(),
            name: "Modulation Carrier Lines".into(),
            category: "Glitch".into(),
            description: "Frequency-modulated scanline engraving inspired by analog video synthesizers.".into(),
            config: PipelineConfig {
                version: 1,
                mode: RenderMode::Dither,
                pre_adjust: PreAdjustConfig {
                    contrast: 0.24,
                    ..PreAdjustConfig::default()
                },
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::ModulationLines,
                    scale: 1,
                    cell_size: 5.0,
                    glitch_amount: 0.78,
                    glitch_frequency: 3.4,
                    angle: 0.0,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "phosphor_amber".into(),
                    depth: 4,
                    mode: QuantizeMode::LuminanceRamp,
                    ..ColorConfig::default()
                },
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
            },
            builtin: true,
        },
        Preset {
            id: "builtin_wave_signal".into(),
            name: "Signal Wave Distortion".into(),
            category: "Glitch".into(),
            description: "Sinusoidal phase-warped Bayer threshold with retro cycle-glitch palette banding.".into(),
            config: PipelineConfig {
                version: 1,
                mode: RenderMode::Dither,
                pre_adjust: PreAdjustConfig {
                    contrast: 0.2,
                    ..PreAdjustConfig::default()
                },
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::WaveDither,
                    scale: 2,
                    glitch_amount: 0.68,
                    glitch_frequency: 2.8,
                    angle: 20.0,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "acid_thermal".into(),
                    depth: 9,
                    mode: QuantizeMode::LuminanceRamp,
                    ramp_behavior: RampBehavior::CycleMismatch,
                    ..ColorConfig::default()
                },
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
            },
            builtin: true,
        },
        Preset {
            id: "builtin_riso_duotone".into(),
            name: "Riso Crimson Overprint".into(),
            category: "Print".into(),
            description: "Dual-angle risograph ink screen separation with crisp crimson & dark ink dot clash.".into(),
            config: PipelineConfig {
                version: 1,
                mode: RenderMode::Dither,
                pre_adjust: PreAdjustConfig {
                    contrast: 0.16,
                    ..PreAdjustConfig::default()
                },
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::RisoDuotone,
                    scale: 1,
                    cell_size: 5.5,
                    angle: 30.0,
                    pattern_spread: 0.9,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "riso_crimson".into(),
                    depth: 3,
                    mode: QuantizeMode::LuminanceRamp,
                    ..ColorConfig::default()
                },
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
            },
            builtin: true,
        },
        Preset {
            id: "builtin_spiral_banknote".into(),
            name: "Spiral Engraving Plate".into(),
            category: "Special".into(),
            description: "Continuous Archimedean spiral engraving modulated by local luminance.".into(),
            config: PipelineConfig {
                version: 1,
                mode: RenderMode::Dither,
                pre_adjust: PreAdjustConfig {
                    contrast: 0.22,
                    ..PreAdjustConfig::default()
                },
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::SpiralHalftone,
                    scale: 1,
                    cell_size: 6.0,
                    glitch_frequency: 2.0,
                    pattern_spread: 0.9,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "parchment_codex".into(),
                    depth: 4,
                    mode: QuantizeMode::LuminanceRamp,
                    ..ColorConfig::default()
                },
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
            },
            builtin: true,
        },
        Preset {
            id: "builtin_crt_aperture".into(),
            name: "CRT Aperture Grille".into(),
            category: "Special".into(),
            description: "Subpixel RGB phosphor slot-mask with authentic glowing scanline separation.".into(),
            config: PipelineConfig {
                version: 1,
                mode: RenderMode::Dither,
                pre_adjust: PreAdjustConfig {
                    brightness: 0.08,
                    contrast: 0.14,
                    saturation: 0.25,
                    ..PreAdjustConfig::default()
                },
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::CrtPhosphorMask,
                    scale: 1,
                    cell_size: 4.0,
                    glitch_amount: 0.65,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "pico_studio".into(),
                    depth: 8,
                    mode: QuantizeMode::NearestOklab,
                    ..ColorConfig::default()
                },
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
            },
            builtin: true,
        },
        Preset {
            id: "builtin_xerox_zine".into(),
            name: "Xerox Zine Photocopy".into(),
            category: "Print".into(),
            description: "Gritty photocopy noise grain with bold crimson/black zine contrast.".into(),
            config: PipelineConfig {
                version: 1,
                mode: RenderMode::Dither,
                pre_adjust: PreAdjustConfig {
                    contrast: 0.45,
                    gamma: 0.9,
                    ..PreAdjustConfig::default()
                },
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::XeroxGrain,
                    scale: 2,
                    pattern_spread: 0.72,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "xerox_punk".into(),
                    depth: 3,
                    mode: QuantizeMode::LuminanceRamp,
                    ..ColorConfig::default()
                },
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
            },
            builtin: true,
        },
        Preset {
            id: "builtin_chromoth_riso_3drum".into(),
            name: "3-Drum Risograph Poster".into(),
            category: "Print".into(),
            description: "Fluorescent Pink, Federal Blue & Sunflower soy inks with physical drum misregistration on warm cotton stock.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Risograph,
                pre_adjust: PreAdjustConfig {
                    contrast: 0.14,
                    saturation: 0.18,
                    ..PreAdjustConfig::default()
                },
                riso: RisoConfig {
                    sync_palette: false,
                    ..RisoConfig::default()
                },
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_trash_press".into(),
            name: "Trash Press Ink Bleed".into(),
            category: "Print".into(),
            description: "1-bit Atkinson dither melted through heavy organic ink pooling and paper-fiber distress.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Dither,
                pre_adjust: PreAdjustConfig {
                    contrast: 0.28,
                    saturation: -1.0,
                    ..PreAdjustConfig::default()
                },
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::Atkinson,
                    scale: 2,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "monochrome_1bit".into(),
                    depth: 2,
                    ..ColorConfig::default()
                },
                effect_stack: vec![
                    EffectLayer {
                        id: "fx_trash_bleed".into(),
                        enabled: true,
                        mix: 1.0,
                        params: EffectParams::InkBleed {
                            strength: 0.72,
                            spread: 5.0,
                            roughness: 0.62,
                            threshold: 0.48,
                            pooling: 0.58,
                            boil: 0.45,
                            step_frames: 2,
                        },
                    },
                    EffectLayer {
                        id: "fx_trash_paper".into(),
                        enabled: true,
                        mix: 1.0,
                        params: EffectParams::StressRelief {
                            strength: 0.35,
                            scale: 6.0,
                            grain: 0.42,
                        },
                    },
                ],
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_zine_copyscan".into(),
            name: "Zine Copyscan Crushed".into(),
            category: "Print".into(),
            description: "Photocopier toner crush, vertical roller streaks, and subtle edge-masked screen blend.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Dither,
                pre_adjust: PreAdjustConfig {
                    contrast: 0.24,
                    ..PreAdjustConfig::default()
                },
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::HalftoneDots,
                    scale: 1,
                    cell_size: 5.0,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "xerox_punk".into(),
                    depth: 3,
                    ..ColorConfig::default()
                },
                effect_stack: vec![EffectLayer {
                    id: "fx_zine_copyscan".into(),
                    enabled: true,
                        mix: 1.0,
                    params: EffectParams::Copyscan {
                        contrast: 0.74,
                        toner_noise: 0.5,
                        streaks: 0.42,
                        vignette: 0.45,
                        speckle: 0.38,
                        flicker: 0.5,
                        step_frames: 2,
                    },
                }],
                compositor: CompositorConfig {
                    blend: CompositorBlend::Normal,
                    opacity: 0.94,
                    mask: CompositorMask::None,
                    ..CompositorConfig::default()
                },
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_zx_spectrum_clash".into(),
            name: "ZX Spectrum 8×8 Clash".into(),
            category: "Hardware".into(),
            description: "Authentic 8×8 Sinclair attribute blocks limited to two colors per cell with ordered sub-dither.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Dither,
                pre_adjust: PreAdjustConfig {
                    contrast: 0.16,
                    saturation: 0.25,
                    ..PreAdjustConfig::default()
                },
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::ZxSpectrumClash,
                    scale: 2,
                    pattern_spread: 0.72,
                    glitch_amount: 0.45,
                    ..AlgorithmConfig::default()
                },
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_gameboy_dmg".into(),
            name: "Game Boy DMG Pocket".into(),
            category: "Hardware".into(),
            description: "4-shade reflective olive-green dot matrix with physical LCD pixel gaps and subtle crystal drop-shadow.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Dither,
                pre_adjust: PreAdjustConfig {
                    contrast: 0.22,
                    ..PreAdjustConfig::default()
                },
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::GameBoyDmg,
                    scale: 1,
                    cell_size: 4.0,
                    pattern_spread: 0.82,
                    glitch_amount: 0.6,
                    ..AlgorithmConfig::default()
                },
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_ntsc_vhs_broadcast".into(),
            name: "Late-Night VHS Broadcast".into(),
            category: "Analog".into(),
            description: "Apple II / composite analog NTSC signal with YIQ chroma bleed, 3.58MHz dot crawl, head-switching bar, and curved CRT.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Dither,
                pre_adjust: PreAdjustConfig {
                    contrast: 0.18,
                    saturation: 0.12,
                    ..PreAdjustConfig::default()
                },
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::Bayer4x4,
                    scale: 2,
                    pattern_spread: 0.65,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "cyber_rim".into(),
                    depth: 8,
                    mode: QuantizeMode::NearestOklab,
                    ..ColorConfig::default()
                },
                effect_stack: vec![EffectLayer {
                    id: "fx_ntsc_broadcast".into(),
                    enabled: true,
                        mix: 1.0,
                    params: EffectParams::NtscVhs {
                        chroma_bleed: 0.62,
                        luma_ring: 0.44,
                        dot_crawl: 0.42,
                        tape_jitter: 0.34,
                        head_switch: 0.48,
                        snow: 0.24,
                        crt_curve: 0.42,
                        step_frames: 1,
                        carrier_comets: 0.0,
                    },
                }],
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_plotter_flow_gold".into(),
            name: "Obsidian Flow Plotter".into(),
            category: "Plotter".into(),
            description: "Sobel contour-following RK2 pen-plotter streamlines rendered in gilded ink over pure black.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Plotter,
                pre_adjust: PreAdjustConfig {
                    contrast: 0.2,
                    ..PreAdjustConfig::default()
                },
                plotter: PlotterConfig {
                    algorithm: PlotterAlgorithm::FlowField,
                    spacing: 6.5,
                    min_stroke: 0.7,
                    max_stroke: 2.6,
                    angle: 15.0,
                    curvature: 0.72,
                    iterations: 6,
                    threshold: 0.08,
                    invert_tone: true,
                    use_source_color: true,
                    sync_palette: true,
                    palette_bg: false,
                    ink_palette_slot: None,
                    ink_color: [242, 206, 120],
                    bg_color: Some([0, 0, 0]),
                    draw_progress: 1.0,
                },
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_plotter_stipple".into(),
            name: "Voronoi Pen Stipple".into(),
            category: "Plotter".into(),
            description: "Weighted Lloyd-relaxed Voronoi stippling in deep India ink on warm archival paper.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Plotter,
                pre_adjust: PreAdjustConfig {
                    contrast: 0.18,
                    ..PreAdjustConfig::default()
                },
                plotter: PlotterConfig {
                    algorithm: PlotterAlgorithm::VoronoiStipple,
                    spacing: 8.5,
                    min_stroke: 0.7,
                    max_stroke: 3.8,
                    angle: 0.0,
                    curvature: 0.4,
                    iterations: 5,
                    threshold: 0.12,
                    invert_tone: false,
                    use_source_color: false,
                    sync_palette: true,
                    palette_bg: false,
                    ink_palette_slot: None,
                    ink_color: [18, 18, 22],
                    bg_color: Some([246, 241, 230]),
                    draw_progress: 1.0,
                },
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_vectoraster_radial".into(),
            name: "Vectoraster Radial Warp".into(),
            category: "Vector".into(),
            description: "Concentric warped radial shape grid with continuous luminance scaling and contour-aligned rotation.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::ShapeShifter,
                pre_adjust: PreAdjustConfig {
                    contrast: 0.22,
                    ..PreAdjustConfig::default()
                },
                shape_shifter: ShapeShifterConfig {
                    cell_size: 11,
                    distribution: ShapeDistribution::Radial,
                    warp_amount: 0.42,
                    warp_frequency: 2.2,
                    luma_scale: true,
                    edge_rotate: true,
                    bg_color: Some([0, 0, 0]),
                    ..ShapeShifterConfig::default()
                },
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_brutalist_cv_hud".into(),
            name: "Brutalist CV Blob HUD".into(),
            category: "FX Lab".into(),
            description: "High-contrast Floyd-Steinberg dither with live connected-component bounding boxes, telemetry & constellation lines.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Dither,
                pre_adjust: PreAdjustConfig {
                    contrast: 0.22,
                    ..PreAdjustConfig::default()
                },
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::FloydSteinberg,
                    scale: 2,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "monochrome_1bit".into(),
                    depth: 2,
                    ..ColorConfig::default()
                },
                effect_stack: vec![EffectLayer {
                    id: "fx_blob_hud".into(),
                    enabled: true,
                        mix: 1.0,
                    params: EffectParams::BlobTrack {
                        threshold: 0.42,
                        min_area: 0.004,
                        max_blobs: 12,
                        show_boxes: true,
                        show_labels: true,
                        connect_lines: true,
                        color: [208, 255, 68],
                        opacity: 0.94,
                        detect_mode: HudDetectMode::Luminance,
                        hud_profile: HudProfile::CvBlob,
                        box_style: HudBoxStyle::Brackets,
                        fill_mode: HudFillMode::None,
                        use_raw_source: false,
                        target_color: [255, 72, 96],
                        custom_labels: String::new(),
                        geo_lat: 35.6762,
                        geo_lon: 139.6503,
                        accent_color: None,
                    },
                }],
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_fluted_thermal_glass".into(),
            name: "Fluted Thermal Glass".into(),
            category: "FX Lab".into(),
            description: "FLIR Ironbow false-color thermography refracted through prismatic vertical reeded glass.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Dither,
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::Bayer8x8,
                    scale: 2,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "cyber_rim".into(),
                    depth: 12,
                    mode: QuantizeMode::NearestOklab,
                    ..ColorConfig::default()
                },
                effect_stack: vec![
                    EffectLayer {
                        id: "fx_flir_heat".into(),
                        enabled: true,
                        mix: 1.0,
                        params: EffectParams::Thermal {
                            palette: ThermalPalette::FlirIron,
                            shift: 0.0,
                            contrast: 1.2,
                            contours: 0.35,
                            mix: 1.0,
                            preserve_black: true,
                        },
                    },
                    EffectLayer {
                        id: "fx_fluted_prism".into(),
                        enabled: true,
                        mix: 1.0,
                        params: EffectParams::Displacement {
                            mode: DisplacementMode::FlutedGlass,
                            strength: 0.58,
                            scale: 26.0,
                            angle: 0.0,
                            speed: 1.0,
                            refract_chroma: 0.55,
                        },
                    },
                ],
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_kinetic_swiss_poster".into(),
            name: "Kinetic Swiss Poster".into(),
            category: "Generator".into(),
            description: "Standalone live kinetic typography poster synthesized directly in Chromoth with zero input file required.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Dither,
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::Bayer4x4,
                    scale: 2,
                    pattern_spread: 0.68,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "cyber_rim".into(),
                    depth: 8,
                    mode: QuantizeMode::NearestOklab,
                    ..ColorConfig::default()
                },
                generator: GeneratorConfig {
                    enabled: true,
                    kind: GeneratorKind::KineticType,
                    layout: KineticTypeLayout::SwissPoster,
                    strata_layout: StrataLayout::Damascus,
                    text: "CHROMOTH".into(),
                    subtext: "SIGNAL LAB 04".into(),
                    scale: 1.0,
                    speed: 1.0,
                    distortion: 0.45,
                    angle: 0.0,
                    color_a: [244, 244, 240],
                    color_b: [208, 255, 68],
                    bg_color: [0, 0, 0],
                    seed: 42,
                    ..GeneratorConfig::default()
                },
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_masked_pixel_sort".into(),
            name: "Masked Pixel Sort Melt".into(),
            category: "Time FX".into(),
            description: "Threshold-masked vertical luminance pixel sorting with smooth drifting streaks over clean black voids.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Dither,
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::FloydSteinberg,
                    scale: 2,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "cyber_rim".into(),
                    depth: 12,
                    mode: QuantizeMode::NearestOklab,
                    ..ColorConfig::default()
                },
                effect_stack: vec![EffectLayer {
                    id: "fx_psort".into(),
                    enabled: true,
                        mix: 1.0,
                    params: EffectParams::PixelSort {
                        axis: PixelSortAxis::Vertical,
                        sort_by: PixelSortKey::Luminance,
                        low_threshold: 0.24,
                        high_threshold: 0.88,
                        reverse: false,
                        span_break: 0.18,
                        drift_speed: 1.0,
                        mix: 1.0,
                    },
                }],
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_lfo_breathing_thermal".into(),
            name: "LFO Breathing Thermal".into(),
            category: "Time FX".into(),
            description: "Sine LFO patched directly into Thermal temperature shift and Fluted Glass strength for a living seamless loop.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Dither,
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::Bayer8x8,
                    scale: 2,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "cyber_rim".into(),
                    depth: 16,
                    mode: QuantizeMode::NearestOklab,
                    ..ColorConfig::default()
                },
                effect_stack: vec![
                    EffectLayer {
                        id: "fx_lfo_th".into(),
                        enabled: true,
                        mix: 1.0,
                        params: EffectParams::Thermal {
                            palette: ThermalPalette::FlirIron,
                            shift: 0.0,
                            contrast: 1.25,
                            contours: 0.4,
                            mix: 1.0,
                            preserve_black: true,
                        },
                    },
                    EffectLayer {
                        id: "fx_lfo_disp".into(),
                        enabled: true,
                        mix: 1.0,
                        params: EffectParams::Displacement {
                            mode: DisplacementMode::Ripple,
                            strength: 0.4,
                            scale: 28.0,
                            angle: 0.0,
                            speed: 1.0,
                            refract_chroma: 0.5,
                        },
                    },
                ],
                timeline: TimelineConfig {
                    modulators: vec![
                        Modulator {
                            id: "mod_thermal_shift".into(),
                            enabled: true,
                            source: ModulatorSource::Lfo {
                                waveform: LfoWaveform::Sine,
                                sync: LfoSync::LoopCycles,
                                rate: 1.0,
                                bpm: 120.0,
                                phase: 0.0,
                            },
                            target: ModulatorTarget::EffectParam {
                                layer_index: 0,
                                param: EffectModParam::Primary,
                            },
                            depth: 0.45,
                            bias: 0.0,
                        },
                        Modulator {
                            id: "mod_ripple_str".into(),
                            enabled: true,
                            source: ModulatorSource::Lfo {
                                waveform: LfoWaveform::Triangle,
                                sync: LfoSync::LoopCycles,
                                rate: 2.0,
                                bpm: 120.0,
                                phase: 0.25,
                            },
                            target: ModulatorTarget::EffectParam {
                                layer_index: 1,
                                param: EffectModParam::Primary,
                            },
                            depth: 0.35,
                            bias: 0.0,
                        },
                    ],
                    ..TimelineConfig::default()
                },
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_optical_feedback_tunnel".into(),
            name: "Optical Feedback Tunnel".into(),
            category: "Time FX".into(),
            description: "Recursive video feedback loop with inward zoom, gentle spin, and prismatic hue drift.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Dither,
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::Atkinson,
                    scale: 2,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "cyber_rim".into(),
                    depth: 8,
                    mode: QuantizeMode::NearestOklab,
                    ..ColorConfig::default()
                },
                effect_stack: vec![EffectLayer {
                    id: "fx_feedback".into(),
                    enabled: true,
                        mix: 1.0,
                    params: EffectParams::FeedbackLoop {
                        decay: 0.78,
                        zoom: 0.04,
                        rotation: 3.0,
                        hue_drift: 0.35,
                        blend: CompositorBlend::Screen,
                    },
                }],
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_letterpress_zine".into(),
            name: "Letterpress Zine".into(),
            category: "Print & Analog".into(),
            description: "Cellulose Risograph print finished with physical letterpress deboss, edge meniscus squeeze, and folded deckle border.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Risograph,
                pre_adjust: PreAdjustConfig {
                    contrast: 0.16,
                    ..PreAdjustConfig::default()
                },
                riso: RisoConfig {
                    paper_stock: RisoPaperStock::WarmCream,
                    paper_grain: 0.62,
                    paper_texture: RisoPaperTexture::Cellulose,
                    ..RisoConfig::default()
                },
                effect_stack: vec![
                    EffectLayer {
                        id: "fx_letterpress".into(),
                        enabled: true,
                        mix: 1.0,
                        params: EffectParams::Letterpress {
                            impression: 0.72,
                            meniscus: 0.64,
                            paper_tooth: 0.56,
                            dry_halo: 0.48,
                            light_angle: 315.0,
                        },
                    },
                    EffectLayer {
                        id: "fx_fold_deckle".into(),
                        enabled: true,
                        mix: 1.0,
                        params: EffectParams::PaperFoldEdge {
                            fold_layout: PaperFoldLayout::Half,
                            crease_depth: 0.55,
                            deckle_edge: 0.48,
                            fiber_spread: 0.62,
                            light_angle: 320.0,
                        },
                    },
                ],
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_ebru_marbled_press".into(),
            name: "Ebru Marbled Press".into(),
            category: "Generator".into(),
            description: "Animated combed book-endpaper marbling printed through 3-drum cellulose Risograph with watercolor drying edges.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Risograph,
                generator: GeneratorConfig {
                    enabled: true,
                    kind: GeneratorKind::CombedMarbling,
                    scale: 1.15,
                    speed: 1.0,
                    distortion: 0.62,
                    angle: 18.0,
                    color_a: [242, 224, 182],
                    color_b: [224, 82, 64],
                    bg_color: [22, 42, 68],
                    seed: 108,
                    ..GeneratorConfig::default()
                },
                riso: RisoConfig {
                    paper_stock: RisoPaperStock::WarmCream,
                    paper_grain: 0.54,
                    paper_texture: RisoPaperTexture::Cellulose,
                    sync_palette: false,
                    ..RisoConfig::default()
                },
                effect_stack: vec![EffectLayer {
                    id: "fx_ebru_pigment".into(),
                    enabled: true,
                    mix: 0.85,
                    params: EffectParams::PigmentPool {
                        edge_gather: 0.56,
                        bloom_amount: 0.34,
                        granulation: 0.44,
                        scale: 1.0,
                        seed: 77,
                    },
                }],
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_watercolor_riso".into(),
            name: "Watercolor Riso Wash".into(),
            category: "Print & Analog".into(),
            description: "Cellulose Risograph spot inks dissolved into capillary drying edges, cauliflower blooms, and cold-press granulation.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Risograph,
                riso: RisoConfig {
                    paper_stock: RisoPaperStock::WarmCream,
                    paper_grain: 0.58,
                    paper_texture: RisoPaperTexture::Cellulose,
                    ..RisoConfig::default()
                },
                effect_stack: vec![EffectLayer {
                    id: "fx_watercolor_pool".into(),
                    enabled: true,
                    mix: 1.0,
                    params: EffectParams::PigmentPool {
                        edge_gather: 0.72,
                        bloom_amount: 0.58,
                        granulation: 0.62,
                        scale: 1.1,
                        seed: 42,
                    },
                }],
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_graphite_study".into(),
            name: "Graphite Tooth Study".into(),
            category: "Print & Analog".into(),
            description: "Fine cross-hatched graphite catching on cold-press cotton tooth over monochrome Atkinson dither.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Dither,
                pre_adjust: PreAdjustConfig {
                    contrast: 0.14,
                    ..PreAdjustConfig::default()
                },
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::Atkinson,
                    scale: 2,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "newsprint_4".into(),
                    depth: 4,
                    ..ColorConfig::default()
                },
                effect_stack: vec![
                    EffectLayer {
                        id: "fx_graphite_tooth".into(),
                        enabled: true,
                        mix: 1.0,
                        params: EffectParams::GraphiteDryBrush {
                            mode: GraphiteBrushMode::Graphite,
                            tooth_scale: 1.05,
                            pressure: 0.66,
                            angle: 34.0,
                            bristle_skip: 0.58,
                        },
                    },
                    EffectLayer {
                        id: "fx_sketch_deckle".into(),
                        enabled: true,
                        mix: 1.0,
                        params: EffectParams::PaperFoldEdge {
                            fold_layout: PaperFoldLayout::None,
                            crease_depth: 0.0,
                            deckle_edge: 0.42,
                            fiber_spread: 0.68,
                            light_angle: 315.0,
                        },
                    },
                ],
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_damascus_plotter".into(),
            name: "Damascus Contour Plotter".into(),
            category: "Plotter".into(),
            description: "Pattern-welded Damascus steel strata generator traced by Flow Field pen plotter lines.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Plotter,
                generator: GeneratorConfig {
                    enabled: true,
                    kind: GeneratorKind::ContourStrata,
                    strata_layout: StrataLayout::Damascus,
                    scale: 0.38,
                    speed: 1.0,
                    distortion: 0.22,
                    angle: 14.0,
                    color_a: [236, 236, 230],
                    color_b: [130, 134, 140],
                    bg_color: [18, 18, 22],
                    seed: 19,
                    ..GeneratorConfig::default()
                },
                plotter: PlotterConfig {
                    algorithm: PlotterAlgorithm::FlowField,
                    spacing: 8.5,
                    min_stroke: 0.7,
                    max_stroke: 2.2,
                    threshold: 0.18,
                    curvature: 0.85,
                    iterations: 10,
                    ..PlotterConfig::default()
                },
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_charred_archive".into(),
            name: "Charred Archive".into(),
            category: "Print & Analog".into(),
            description: "Photocopied archive sheet with abrasive surface scuffs and a glowing Voronoi pyrolysis charring front.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Dither,
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::FloydSteinberg,
                    scale: 2,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "newsprint_4".into(),
                    depth: 3,
                    ..ColorConfig::default()
                },
                effect_stack: vec![
                    EffectLayer {
                        id: "fx_archive_scuff".into(),
                        enabled: true,
                        mix: 0.82,
                        params: EffectParams::ScuffScratches {
                            density: 0.52,
                            depth: 0.54,
                            angle: 22.0,
                            curvature: 0.45,
                            burr_sheen: 0.55,
                            seed: 88,
                        },
                    },
                    EffectLayer {
                        id: "fx_char_front".into(),
                        enabled: true,
                        mix: 1.0,
                        params: EffectParams::PrintWear {
                            mode: PrintWearMode::CharFront,
                            amount: 0.46,
                            scale: 1.05,
                            warmth: 0.85,
                            seed: 42,
                        },
                    },
                ],
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_lenticular_signal".into(),
            name: "Lenticular Signal".into(),
            category: "FX Lab".into(),
            description: "Refractive ribbed PMMA lenticular sheet with chromatic dispersion over Bayer ordered dither.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Dither,
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::Bayer8x8,
                    scale: 2,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "cyber_rim".into(),
                    depth: 10,
                    mode: QuantizeMode::NearestOklab,
                    ..ColorConfig::default()
                },
                effect_stack: vec![EffectLayer {
                    id: "fx_lenticular".into(),
                    enabled: true,
                    mix: 1.0,
                    params: EffectParams::Lenticular {
                        mode: LenticularMode::Lenticular,
                        pitch: 18.0,
                        refraction: 0.68,
                        angle: 0.0,
                        sheen: 0.62,
                    },
                }],
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_diffraction_chrome".into(),
            name: "Diffraction Chrome".into(),
            category: "FX Lab".into(),
            description: "Animated ruled spectral diffraction grating casting physical rainbow orders across crisp dither highlights.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Dither,
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::FloydSteinberg,
                    scale: 2,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "monochrome_1bit".into(),
                    depth: 4,
                    ..ColorConfig::default()
                },
                effect_stack: vec![EffectLayer {
                    id: "fx_diffraction".into(),
                    enabled: true,
                    mix: 1.0,
                    params: EffectParams::Diffraction {
                        mode: DiffractionMode::Grating,
                        pitch: 1.25,
                        intensity: 0.78,
                        angle: 18.0,
                        phase: 0.0,
                        speed: 1.0,
                    },
                }],
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_calcite_prism".into(),
            name: "Calcite Prism Double".into(),
            category: "FX Lab".into(),
            description: "Birefringent Iceland-spar calcite double-imaging with extraordinary ray walk-off and crystal cleavage glints.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Dither,
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::Stucki,
                    scale: 2,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "graphite_5".into(),
                    depth: 6,
                    mode: QuantizeMode::LuminanceRamp,
                    ..ColorConfig::default()
                },
                effect_stack: vec![EffectLayer {
                    id: "fx_calcite".into(),
                    enabled: true,
                    mix: 1.0,
                    params: EffectParams::CalciteSplit {
                        separation: 16.0,
                        angle: 26.0,
                        balance: 0.48,
                        dispersion: 0.65,
                    },
                }],
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_cinestill_anamorphic".into(),
            name: "Cinestill 800T Anamorphic".into(),
            category: "Cinema Lab".into(),
            description: "Continuous-tone tungsten Cinestill 800T print with physical red-orange halation, cobalt anamorphic streak flares, Pro-Mist bloom, and 2.39:1 Cinemascope gate.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Direct,
                direct: DirectConfig {
                    saturation: 1.08,
                    ..DirectConfig::default()
                },
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::FloydSteinberg,
                    scale: 2,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "cyber_rim".into(),
                    depth: 12,
                    mode: QuantizeMode::NearestOklab,
                    ..ColorConfig::default()
                },
                effect_stack: vec![
                    EffectLayer {
                        id: "fx_anamorphic".into(),
                        enabled: true,
                        mix: 1.0,
                        params: EffectParams::AnamorphicLens {
                            flare_intensity: 0.64,
                            flare_threshold: 0.78,
                            flare_tint: AnamorphicFlareTint::CobaltBlue,
                            pro_mist: 0.28,
                            tilt_shift: 0.0,
                            focus_y: 0.5,
                            iris_open: 1.0,
                        },
                    },
                    EffectLayer {
                        id: "fx_cinestill".into(),
                        enabled: true,
                        mix: 1.0,
                        params: EffectParams::FilmStock {
                            stock: FilmStockLook::Cinestill800T,
                            halation: 0.44,
                            grain: 0.34,
                            gate_weave: 0.24,
                            gate: FilmGateFormat::Scope239,
                            shadow_tint: None,
                            highlight_tint: None,
                            split_balance: 0.0,
                            lut_name: None,
                            lut_cube: None,
                        },
                    },
                ],
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_film_noir_blinds".into(),
            name: "Film Noir Venetian Gobo".into(),
            category: "Cinema Lab".into(),
            description: "Tri-X 400 silver-gelatin B&W with slatted Venetian blind shadows, dusty room haze, and 35mm film sprocket borders.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Dither,
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::Atkinson,
                    scale: 2,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "graphite_5".into(),
                    depth: 6,
                    ..ColorConfig::default()
                },
                effect_stack: vec![
                    EffectLayer {
                        id: "fx_noir_blinds".into(),
                        enabled: true,
                        mix: 1.0,
                        params: EffectParams::NoirAtmosphere {
                            mode: NoirAtmosphereMode::VenetianBlinds,
                            intensity: 0.82,
                            scale: 1.05,
                            angle: 24.0,
                            warmth: 0.42,
                            speed: 1.0,
                            seed: 19,
                        },
                    },
                    EffectLayer {
                        id: "fx_trix".into(),
                        enabled: true,
                        mix: 1.0,
                        params: EffectParams::FilmStock {
                            stock: FilmStockLook::TriX400,
                            halation: 0.28,
                            grain: 0.52,
                            gate_weave: 0.32,
                            gate: FilmGateFormat::Film35Sprockets,
                            shadow_tint: None,
                            highlight_tint: None,
                            split_balance: 0.0,
                            lut_name: None,
                            lut_cube: None,
                        },
                    },
                ],
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_rain_noir_lens".into(),
            name: "Midnight Rain on Lens".into(),
            category: "Cinema Lab".into(),
            description: "Refractive raindrops sliding down misty glass over continuous-tone Kodak 2383 cinema print with subtle handheld camera drift.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Direct,
                direct: DirectConfig {
                    warmth: -0.18,
                    palette_grade: 0.24,
                    ..DirectConfig::default()
                },
                camera: CameraConfig {
                    enabled: true,
                    zoom: 1.06,
                    zoom_delta: 0.08,
                    handheld: 0.35,
                    ..CameraConfig::default()
                },
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::Stucki,
                    scale: 2,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "mac_cobalt".into(),
                    depth: 10,
                    mode: QuantizeMode::LuminanceRamp,
                    ..ColorConfig::default()
                },
                effect_stack: vec![
                    EffectLayer {
                        id: "fx_rain".into(),
                        enabled: true,
                        mix: 1.0,
                        params: EffectParams::NoirAtmosphere {
                            mode: NoirAtmosphereMode::RainLens,
                            intensity: 0.84,
                            scale: 1.12,
                            angle: 0.0,
                            warmth: 0.20,
                            speed: 1.0,
                            seed: 73,
                        },
                    },
                    EffectLayer {
                        id: "fx_kodak".into(),
                        enabled: true,
                        mix: 1.0,
                        params: EffectParams::FilmStock {
                            stock: FilmStockLook::Kodak2383,
                            halation: 0.45,
                            grain: 0.32,
                            gate_weave: 0.22,
                            gate: FilmGateFormat::Flat185,
                            shadow_tint: None,
                            highlight_tint: None,
                            split_balance: 0.0,
                            lut_name: None,
                            lut_cube: None,
                        },
                    },
                ],
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_kintsugi_gold_press".into(),
            name: "Kintsugi Gold Fracture".into(),
            category: "Cinema Lab".into(),
            description: "Domain-warped stoneware fracture seams repaired with lustrous 24k molten gold lacquer and urushi bevels.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Dither,
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::Atkinson,
                    scale: 2,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "monochrome_1bit".into(),
                    depth: 4,
                    ..ColorConfig::default()
                },
                effect_stack: vec![EffectLayer {
                    id: "fx_kintsugi".into(),
                    enabled: true,
                    mix: 1.0,
                    params: EffectParams::HeatFracture {
                        mode: HeatFractureMode::KintsugiGold,
                        amount: 0.68,
                        scale: 1.0,
                        speed: 0.0,
                        seed: 42,
                    },
                }],
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_shattered_cinema_glass".into(),
            name: "Shattered Safety Lens".into(),
            category: "Cinema Lab".into(),
            description: "Laminated safety-glass spiderweb impact fracture with per-shard refractive displacement and Bleach Bypass cinema contrast.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Direct,
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::FloydSteinberg,
                    scale: 2,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "cyber_rim".into(),
                    depth: 10,
                    mode: QuantizeMode::NearestOklab,
                    ..ColorConfig::default()
                },
                effect_stack: vec![
                    EffectLayer {
                        id: "fx_shatter".into(),
                        enabled: true,
                        mix: 1.0,
                        params: EffectParams::HeatFracture {
                            mode: HeatFractureMode::ShatteredGlass,
                            amount: 0.72,
                            scale: 1.0,
                            speed: 0.0,
                            seed: 27,
                        },
                    },
                    EffectLayer {
                        id: "fx_bleach".into(),
                        enabled: true,
                        mix: 0.85,
                        params: EffectParams::FilmStock {
                            stock: FilmStockLook::BleachBypass,
                            halation: 0.35,
                            grain: 0.38,
                            gate_weave: 0.18,
                            gate: FilmGateFormat::Scope239,
                            shadow_tint: None,
                            highlight_tint: None,
                            split_balance: 0.0,
                            lut_name: None,
                            lut_cube: None,
                        },
                    },
                ],
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_fiber_optic_faceplate".into(),
            name: "Fiber-Optic Faceplate".into(),
            category: "Cinema Lab".into(),
            description: "Hexagonal coherent glass fiber-optic bundle faceplate transmitting luminous dither cores through dark EMA cladding.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Dither,
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::Bayer8x8,
                    scale: 2,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "cyber_rim".into(),
                    depth: 12,
                    mode: QuantizeMode::NearestOklab,
                    ..ColorConfig::default()
                },
                effect_stack: vec![EffectLayer {
                    id: "fx_fiber".into(),
                    enabled: true,
                    mix: 1.0,
                    params: EffectParams::DisplayOptics {
                        mode: DisplayOpticsMode::FiberOptic,
                        pitch: 12.0,
                        intensity: 0.92,
                        angle: 0.0,
                    },
                }],
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_trinitron_macro_dichroic".into(),
            name: "Dichroic Prism & Trinitron".into(),
            category: "Cinema Lab".into(),
            description: "Kiln-fused dielectric thin-film dichroic color-shift glass viewed through macro Sony Trinitron aperture grille stripes.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Dither,
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::FloydSteinberg,
                    scale: 2,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "monochrome_1bit".into(),
                    depth: 6,
                    ..ColorConfig::default()
                },
                effect_stack: vec![
                    EffectLayer {
                        id: "fx_dichroic".into(),
                        enabled: true,
                        mix: 0.85,
                        params: EffectParams::DisplayOptics {
                            mode: DisplayOpticsMode::DichroicGlass,
                            pitch: 10.0,
                            intensity: 0.85,
                            angle: 32.0,
                        },
                    },
                    EffectLayer {
                        id: "fx_trinitron".into(),
                        enabled: true,
                        mix: 0.82,
                        params: EffectParams::DisplayOptics {
                            mode: DisplayOpticsMode::TrinitronGrille,
                            pitch: 9.0,
                            intensity: 0.85,
                            angle: 0.0,
                        },
                    },
                ],
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        // =========================================================================
        // v0.4.0 Analog Video Synth & Filmed-Tube Presets (8)
        // =========================================================================
        Preset {
            id: "builtin_rutt_etra_cyan_scope".into(),
            name: "Rutt-Etra Cyan Scope".into(),
            category: "Analog Synth".into(),
            description: "Dedicated Analog Synth Rutt-Etra 3D luminance-deflected P31 phosphor cyan scanlines filmed off a gently tilted curved CRT monitor.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::AnalogSynth,
                analog_synth: AnalogSynthConfig {
                    mode: AnalogSynthMode::RuttEtra,
                    scan_axis: ScanAxis::Horizontal,
                    scan_lines: 104,
                    elevation: 0.92,
                    tilt_x: -10.0,
                    tilt_y: 18.0,
                    beam_glow: 1.1,
                    color_mode: ScanColorMode::PhosphorCyan,
                    osc_mix: 0.0,
                    ..AnalogSynthConfig::default()
                },
                color: ColorConfig {
                    palette_id: "cyber_rim".into(),
                    depth: 8,
                    ..ColorConfig::default()
                },
                effect_stack: vec![EffectLayer {
                    id: "fx_crt_scope".into(),
                    enabled: true,
                    mix: 0.92,
                    params: EffectParams::CrtMonitor {
                        bulge: 0.30,
                        tilt_x: 6.0,
                        tilt_y: -4.0,
                        screen_size: 0.94,
                        phosphor: 0.62,
                        colour_fringe: 0.38,
                        scanline_count: 320,
                        roll_bar: 0.28,
                        roll_speed: 1.0,
                    },
                }],
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_vertical_scan_portrait".into(),
            name: "Vertical Scan Portrait".into(),
            category: "Analog Synth".into(),
            description: "Vertical Rutt-Etra ribbon traces deflecting continuous source colors with luminous additive phosphor rim bunching.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::AnalogSynth,
                analog_synth: AnalogSynthConfig {
                    mode: AnalogSynthMode::RuttEtra,
                    scan_axis: ScanAxis::Vertical,
                    scan_lines: 112,
                    elevation: 0.85,
                    tilt_x: 12.0,
                    tilt_y: 4.0,
                    beam_glow: 1.25,
                    color_mode: ScanColorMode::Source,
                    osc_mix: 0.0,
                    ..AnalogSynthConfig::default()
                },
                color: ColorConfig {
                    palette_id: "neon_miami".into(),
                    depth: 12,
                    ..ColorConfig::default()
                },
                effect_stack: Vec::new(),
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_rutt_etra_plotter_relief".into(),
            name: "Rutt-Etra Plotter Relief".into(),
            category: "Plotter".into(),
            description: "AxiDraw-ready Rutt-Etra / Joy Division horizontal relief strokes with front-to-back hidden-line occlusion and Palette Bank pens.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Plotter,
                color: ColorConfig {
                    palette_id: "cyber_rim".into(),
                    depth: 6,
                    ..ColorConfig::default()
                },
                plotter: PlotterConfig {
                    algorithm: PlotterAlgorithm::ScanLines,
                    spacing: 9.0,
                    min_stroke: 0.8,
                    max_stroke: 2.2,
                    curvature: 0.72,
                    threshold: 0.12,
                    invert_tone: true,
                    use_source_color: true,
                    sync_palette: true,
                    palette_bg: true,
                    ..PlotterConfig::default()
                },
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_overdriven_studio_chain".into(),
            name: "Overdriven Studio Chain".into(),
            category: "Analog Synth".into(),
            description: "Continuous-tone 4-stage 1970s broadcast chain: overdriven Vidicon lag, delay-line outline, 4-gen VHS FM comets, and coarse 110-line fast-aperture bokeh re-film.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Direct,
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::Bayer4x4,
                    scale: 1,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "monochrome_1bit".into(),
                    depth: 16,
                    ..ColorConfig::default()
                },
                effect_stack: vec![EffectLayer {
                    id: "fx_studio_chain".into(),
                    enabled: true,
                    mix: 1.0,
                    params: EffectParams::AnalogStudioChain {
                        tube_light: 1.75,
                        tube_lag: 0.68,
                        delay_outline: 0.52,
                        colourizer: 0.78,
                        sync_palette: false,
                        tape_copies: 4,
                        carrier_comets: 0.72,
                        tube_lines: 110,
                        refilm_exposure: 8.5,
                        lens_aperture: 0.42,
                    },
                }],
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_paik_abe_colourizer".into(),
            name: "Paik/Abe Colourizer".into(),
            category: "Analog Synth".into(),
            description: "Palette-synced analog video synthesizer level-keyed colourizer with crisp delay-line polarity edge outlines.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Direct,
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::BlueNoise,
                    scale: 1,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "cyber_rim".into(),
                    depth: 8,
                    ..ColorConfig::default()
                },
                effect_stack: vec![EffectLayer {
                    id: "fx_paik_abe".into(),
                    enabled: true,
                    mix: 1.0,
                    params: EffectParams::AnalogStudioChain {
                        tube_light: 1.4,
                        tube_lag: 0.35,
                        delay_outline: 0.72,
                        colourizer: 0.92,
                        sync_palette: true,
                        tape_copies: 2,
                        carrier_comets: 0.32,
                        tube_lines: 220,
                        refilm_exposure: 3.5,
                        lens_aperture: 0.14,
                    },
                }],
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_filmed_pvm_off_axis".into(),
            name: "Filmed PVM Off-Axis".into(),
            category: "Analog Synth".into(),
            description: "Continuous-tone broadcast studio PVM monitor filmed off-axis with convex glass bulge, radial corner misconvergence, and drifting shutter hum bar.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Direct,
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::Bayer8x8,
                    scale: 1,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "neon_miami".into(),
                    depth: 12,
                    ..ColorConfig::default()
                },
                effect_stack: vec![EffectLayer {
                    id: "fx_pvm".into(),
                    enabled: true,
                    mix: 1.0,
                    params: EffectParams::CrtMonitor {
                        bulge: 0.42,
                        tilt_x: -14.0,
                        tilt_y: 8.0,
                        screen_size: 0.88,
                        phosphor: 0.74,
                        colour_fringe: 0.56,
                        scanline_count: 240,
                        roll_bar: 0.45,
                        roll_speed: 1.0,
                    },
                }],
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_degauss_bass_hit".into(),
            name: "Degauss Bass Hit".into(),
            category: "Analog Synth".into(),
            description: "Magnetic degauss coil wobble and rainbow shadow-mask purity rings modulated live by LFO/audio into a curved CRT tube.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Direct,
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::Bayer4x4,
                    scale: 2,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "cyber_rim".into(),
                    depth: 8,
                    ..ColorConfig::default()
                },
                effect_stack: vec![
                    EffectLayer {
                        id: "fx_degauss".into(),
                        enabled: true,
                        mix: 1.0,
                        params: EffectParams::SignalFaults {
                            mode: SignalFaultMode::Degauss,
                            amount: 0.68,
                            scale: 1.25,
                            angle: 0.0,
                            speed: 1.0,
                            seed: 42,
                        },
                    },
                    EffectLayer {
                        id: "fx_degauss_crt".into(),
                        enabled: true,
                        mix: 0.92,
                        params: EffectParams::CrtMonitor {
                            bulge: 0.34,
                            tilt_x: 0.0,
                            tilt_y: 0.0,
                            screen_size: 0.94,
                            phosphor: 0.60,
                            colour_fringe: 0.42,
                            scanline_count: 270,
                            roll_bar: 0.25,
                            roll_speed: 1.0,
                        },
                    },
                ],
                timeline: TimelineConfig {
                    modulators: vec![Modulator {
                        id: "mod_degauss_pulse".into(),
                        enabled: true,
                        source: ModulatorSource::Lfo {
                            waveform: LfoWaveform::Sine,
                            sync: LfoSync::LoopCycles,
                            rate: 1.0,
                            bpm: 120.0,
                            phase: 0.0,
                        },
                        target: ModulatorTarget::EffectParam {
                            layer_index: 0,
                            param: EffectModParam::Primary,
                        },
                        depth: 0.45,
                        bias: 0.0,
                    }],
                    ..TimelineConfig::default()
                },
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_cctv_monitor_wall".into(),
            name: "CCTV Monitor Wall".into(),
            category: "Analog Synth".into(),
            description: "3×3 broadcast control-room monitor wall with per-screen calibration drift and VHS FM carrier comets.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Direct,
                direct: DirectConfig {
                    saturation: 0.45,
                    ..DirectConfig::default()
                },
                algorithm: AlgorithmConfig {
                    id: AlgorithmId::Bayer8x8,
                    scale: 1,
                    ..AlgorithmConfig::default()
                },
                color: ColorConfig {
                    palette_id: "monochrome_1bit".into(),
                    depth: 8,
                    ..ColorConfig::default()
                },
                effect_stack: vec![
                    EffectLayer {
                        id: "fx_cctv_vhs".into(),
                        enabled: true,
                        mix: 0.85,
                        params: EffectParams::NtscVhs {
                            chroma_bleed: 0.48,
                            luma_ring: 0.40,
                            dot_crawl: 0.35,
                            tape_jitter: 0.28,
                            head_switch: 0.36,
                            snow: 0.22,
                            crt_curve: 0.0,
                            step_frames: 1,
                            carrier_comets: 0.68,
                        },
                    },
                    EffectLayer {
                        id: "fx_cctv_wall".into(),
                        enabled: true,
                        mix: 1.0,
                        params: EffectParams::SignalFaults {
                            mode: SignalFaultMode::PictureWall,
                            amount: 0.72,
                            scale: 1.15,
                            angle: 0.0,
                            speed: 1.0,
                            seed: 88,
                        },
                    },
                ],
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        // =========================================================================
        // v0.4.0 Multi-Engine Showcase Presets (CMYK Press, Mosaic, Hybrid Mixing)
        // =========================================================================
        Preset {
            id: "builtin_cmyk_rosette_press".into(),
            name: "CMYK Offset Rosette".into(),
            category: "Print & Analog".into(),
            description: "Authentic 4-plate rotated CMYK halftone rosette press with Murray-Davies dot gain, subtle mechanical misregistration, and warm cotton stock.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::CmykPress,
                cmyk_press: CmykPressConfig {
                    screen: CmykScreenMode::Rosette,
                    lpi: 48.0,
                    dot_gain: 0.30,
                    misregistration: 1.8,
                    key_black: 0.76,
                    paper_stock: RisoPaperStock::WarmCream,
                    paper_grain: 0.34,
                    angle_offset: 0.0,
                    sync_palette: false,
                },
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_copperplate_engraving".into(),
            name: "Copperplate Engraving Press".into(),
            category: "Print & Analog".into(),
            description: "Cross-hatched intaglio copperplate burin engraving pressed onto newsprint stock synced to the active Palette Bank.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::CmykPress,
                color: ColorConfig {
                    palette_id: "parchment_codex".into(),
                    depth: 5,
                    ..ColorConfig::default()
                },
                cmyk_press: CmykPressConfig {
                    screen: CmykScreenMode::CrossEngrave,
                    lpi: 44.0,
                    dot_gain: 0.24,
                    misregistration: 0.6,
                    key_black: 0.85,
                    paper_stock: RisoPaperStock::Newsprint,
                    paper_grain: 0.42,
                    angle_offset: 12.0,
                    sync_palette: true,
                },
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_cathedral_stained_glass".into(),
            name: "Cathedral Stained Glass".into(),
            category: "Mosaic".into(),
            description: "Edge-adaptive Voronoi stained-glass panes with dark lead cames, cathedral jewel bevel refraction, and warm Pro-Mist halation.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Mosaic,
                mosaic: MosaicConfig {
                    style: MosaicStyle::StainedGlass,
                    cell_size: 28.0,
                    jitter: 0.78,
                    edge_adapt: 0.65,
                    grout_width: 2.2,
                    grout_color: [14, 15, 19],
                    bevel: 0.72,
                    sync_palette: false,
                    seed: 42,
                },
                effect_stack: vec![EffectLayer {
                    id: "fx_glass_glow".into(),
                    enabled: true,
                    mix: 0.55,
                    params: EffectParams::AnamorphicLens {
                        flare_intensity: 0.25,
                        flare_threshold: 0.82,
                        flare_tint: AnamorphicFlareTint::WarmAmber,
                        pro_mist: 0.45,
                        tilt_shift: 0.0,
                        focus_y: 0.5,
                        iris_open: 1.0,
                    },
                }],
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_isometric_prism_mosaic".into(),
            name: "Isometric Cube Mosaic".into(),
            category: "Mosaic".into(),
            description: "3D architectural isometric cube tessellation sampling live lighting across beveled top, left, and right faces.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Mosaic,
                mosaic: MosaicConfig {
                    style: MosaicStyle::Isometric,
                    cell_size: 24.0,
                    jitter: 0.0,
                    edge_adapt: 0.0,
                    grout_width: 1.2,
                    grout_color: [12, 14, 18],
                    bevel: 0.75,
                    sync_palette: false,
                    seed: 42,
                },
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_delaunay_vector_poly".into(),
            name: "Delaunay Low-Poly Vector".into(),
            category: "Mosaic".into(),
            description: "Edge-hugging faceted Delaunay triangulation with bevel shading — exports cleanly as geometric vector SVG polygons.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Mosaic,
                mosaic: MosaicConfig {
                    style: MosaicStyle::Delaunay,
                    cell_size: 32.0,
                    jitter: 0.74,
                    edge_adapt: 0.72,
                    grout_width: 0.8,
                    grout_color: [16, 18, 24],
                    bevel: 0.48,
                    sync_palette: false,
                    seed: 77,
                },
                ..PipelineConfig::default()
            },
            builtin: true,
        },
        Preset {
            id: "builtin_hybrid_synth_plotter_mix".into(),
            name: "Hybrid: Synth × Plotter Mix".into(),
            category: "Analog Synth".into(),
            description: "Multi-engine track mixing: Continuous Direct base layered with parallel Analog Synth Rutt-Etra trace + edge-masked Plotter ink strokes.".into(),
            config: PipelineConfig {
                version: 2,
                mode: RenderMode::Direct,
                direct: DirectConfig {
                    exposure: -0.15,
                    saturation: 1.12,
                    ..DirectConfig::default()
                },
                analog_synth: AnalogSynthConfig {
                    mode: AnalogSynthMode::RuttEtra,
                    scan_axis: ScanAxis::Horizontal,
                    scan_lines: 96,
                    elevation: 0.85,
                    tilt_x: -8.0,
                    tilt_y: 14.0,
                    beam_glow: 1.0,
                    color_mode: ScanColorMode::PhosphorCyan,
                    osc_mix: 0.15,
                    ..AnalogSynthConfig::default()
                },
                plotter: PlotterConfig {
                    algorithm: PlotterAlgorithm::FlowField,
                    spacing: 8.0,
                    min_stroke: 0.7,
                    max_stroke: 2.0,
                    invert_tone: true,
                    sync_palette: true,
                    ..PlotterConfig::default()
                },
                color: ColorConfig {
                    palette_id: "cyber_rim".into(),
                    depth: 6,
                    ..ColorConfig::default()
                },
                effect_stack: vec![
                    EffectLayer {
                        id: "eng_synth_track".into(),
                        enabled: true,
                        mix: 0.82,
                        params: EffectParams::EngineLayer {
                            engine: RenderMode::AnalogSynth,
                            source: EngineTrackSource::Original,
                            blend: CompositorBlend::Screen,
                            mask: CompositorMask::None,
                            mask_threshold: 0.45,
                            invert_mask: false,
                            settings: Some(Box::new(crate::types::EngineLayerSettings {
                                analog_synth: Some(AnalogSynthConfig {
                                    mode: AnalogSynthMode::RuttEtra,
                                    scan_axis: ScanAxis::Horizontal,
                                    scan_lines: 96,
                                    elevation: 0.85,
                                    tilt_x: -8.0,
                                    tilt_y: 14.0,
                                    beam_glow: 1.0,
                                    color_mode: ScanColorMode::PhosphorCyan,
                                    osc_mix: 0.15,
                                    ..AnalogSynthConfig::default()
                                }),
                                ..crate::types::EngineLayerSettings::default()
                            })),
                        },
                    },
                    EffectLayer {
                        id: "eng_plotter_track".into(),
                        enabled: true,
                        mix: 0.65,
                        params: EffectParams::EngineLayer {
                            engine: RenderMode::Plotter,
                            source: EngineTrackSource::Original,
                            blend: CompositorBlend::Overlay,
                            mask: CompositorMask::Edges,
                            mask_threshold: 0.35,
                            invert_mask: false,
                            settings: Some(Box::new(crate::types::EngineLayerSettings {
                                plotter: Some(PlotterConfig {
                                    algorithm: PlotterAlgorithm::FlowField,
                                    spacing: 8.0,
                                    min_stroke: 0.7,
                                    max_stroke: 2.0,
                                    invert_tone: true,
                                    sync_palette: true,
                                    ..PlotterConfig::default()
                                }),
                                ..crate::types::EngineLayerSettings::default()
                            })),
                        },
                    },
                ],
                ..PipelineConfig::default()
            },
            builtin: true,
        },
    ]
}
