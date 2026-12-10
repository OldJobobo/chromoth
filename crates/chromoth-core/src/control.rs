use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::algorithms::algorithm_registry;
use crate::ascii::ascii_charsets;
use crate::palette::builtin_palettes;
use crate::preset::builtin_presets;
use crate::risograph::riso_ink_catalog;
use crate::types::{
    AnamorphicFlareTint, CompositorBlend, DarkroomProcess, DiffractionMode, DisplacementMode,
    DisplayOpticsMode, DitherError, EffectLayer, EffectParams, FilmGateFormat, FilmStockLook,
    GraphiteBrushMode, HeatFractureMode, HudBoxStyle, HudDetectMode, HudFillMode, HudProfile,
    LenticularMode, MotionBlurMode, LichtenbergLayout, LichtenbergStyle, NoirAtmosphereMode, PaperFoldLayout, PipelineConfig,
    PixelSortAxis, PixelSortKey, PrintWearMode, ScanAxis, ScanColorMode, SignalFaultMode,
    SlitScanMode, ThermalPalette, TintBlendMode,
};

/// Default local user-scoped Unix socket path for Chromoth Live Desktop Control.
pub fn default_control_socket_path() -> PathBuf {
    if let Ok(explicit) = std::env::var("CHROMOTH_CONTROL_SOCKET") {
        if !explicit.trim().is_empty() {
            return PathBuf::from(explicit);
        }
    }
    if let Ok(legacy) = std::env::var("DITHERLAB_CONTROL_SOCKET") {
        if !legacy.trim().is_empty() {
            return PathBuf::from(legacy);
        }
    }
    if let Ok(runtime) = std::env::var("XDG_RUNTIME_DIR") {
        if !runtime.trim().is_empty() {
            return PathBuf::from(runtime).join("chromoth-control.sock");
        }
    }
    #[cfg(unix)]
    {
        let uid = unsafe { libc_getuid() };
        std::env::temp_dir()
            .join(format!("chromoth-{uid}"))
            .join("chromoth-control.sock")
    }
    #[cfg(not(unix))]
    {
        std::env::temp_dir().join("chromoth-control.sock")
    }
}

#[cfg(unix)]
unsafe fn libc_getuid() -> u32 {
    unsafe extern "C" {
        fn getuid() -> u32;
    }
    unsafe { getuid() }
}

/// Applies an RFC 7396 JSON Merge Patch onto `target`.
pub fn merge_json_patch(target: &mut Value, patch: &Value) {
    match (target, patch) {
        (Value::Object(t_map), Value::Object(p_map)) => {
            for (k, v) in p_map {
                if v.is_null() {
                    // Preserve explicit null on Option<T> fields instead of deleting the key
                    t_map.insert(k.clone(), Value::Null);
                } else if let Some(existing) = t_map.get_mut(k) {
                    merge_json_patch(existing, v);
                } else {
                    t_map.insert(k.clone(), v.clone());
                }
            }
        }
        (t, p) => {
            *t = p.clone();
        }
    }
}

/// Zero-allocation serde Serializer that verifies every `f32`/`f64` inside a value is finite.
struct FiniteFloatValidator;

#[derive(Debug)]
struct NonFiniteError(String);

impl std::fmt::Display for NonFiniteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NonFiniteError {}

impl serde::ser::Error for NonFiniteError {
    fn custom<T: std::fmt::Display>(msg: T) -> Self {
        Self(msg.to_string())
    }
}

impl serde::Serializer for FiniteFloatValidator {
    type Ok = ();
    type Error = NonFiniteError;
    type SerializeSeq = Self;
    type SerializeTuple = Self;
    type SerializeTupleStruct = Self;
    type SerializeTupleVariant = Self;
    type SerializeMap = Self;
    type SerializeStruct = Self;
    type SerializeStructVariant = Self;

    fn serialize_bool(self, _: bool) -> Result<(), Self::Error> { Ok(()) }
    fn serialize_i8(self, _: i8) -> Result<(), Self::Error> { Ok(()) }
    fn serialize_i16(self, _: i16) -> Result<(), Self::Error> { Ok(()) }
    fn serialize_i32(self, _: i32) -> Result<(), Self::Error> { Ok(()) }
    fn serialize_i64(self, _: i64) -> Result<(), Self::Error> { Ok(()) }
    fn serialize_u8(self, _: u8) -> Result<(), Self::Error> { Ok(()) }
    fn serialize_u16(self, _: u16) -> Result<(), Self::Error> { Ok(()) }
    fn serialize_u32(self, _: u32) -> Result<(), Self::Error> { Ok(()) }
    fn serialize_u64(self, _: u64) -> Result<(), Self::Error> { Ok(()) }
    fn serialize_f32(self, v: f32) -> Result<(), Self::Error> {
        if v.is_finite() {
            Ok(())
        } else {
            Err(NonFiniteError(format!(
                "Configuration contains non-finite numeric value ({v})"
            )))
        }
    }
    fn serialize_f64(self, v: f64) -> Result<(), Self::Error> {
        if v.is_finite() {
            Ok(())
        } else {
            Err(NonFiniteError(format!(
                "Configuration contains non-finite numeric value ({v})"
            )))
        }
    }
    fn serialize_char(self, _: char) -> Result<(), Self::Error> { Ok(()) }
    fn serialize_str(self, _: &str) -> Result<(), Self::Error> { Ok(()) }
    fn serialize_bytes(self, _: &[u8]) -> Result<(), Self::Error> { Ok(()) }
    fn serialize_none(self) -> Result<(), Self::Error> { Ok(()) }
    fn serialize_some<T: ?Sized + Serialize>(self, v: &T) -> Result<(), Self::Error> {
        v.serialize(self)
    }
    fn serialize_unit(self) -> Result<(), Self::Error> { Ok(()) }
    fn serialize_unit_struct(self, _: &'static str) -> Result<(), Self::Error> { Ok(()) }
    fn serialize_unit_variant(self, _: &'static str, _: u32, _: &'static str) -> Result<(), Self::Error> { Ok(()) }
    fn serialize_newtype_struct<T: ?Sized + Serialize>(self, _: &'static str, v: &T) -> Result<(), Self::Error> {
        v.serialize(self)
    }
    fn serialize_newtype_variant<T: ?Sized + Serialize>(self, _: &'static str, _: u32, _: &'static str, v: &T) -> Result<(), Self::Error> {
        v.serialize(self)
    }
    fn serialize_seq(self, _: Option<usize>) -> Result<Self::SerializeSeq, Self::Error> { Ok(self) }
    fn serialize_tuple(self, _: usize) -> Result<Self::SerializeTuple, Self::Error> { Ok(self) }
    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<Self::SerializeTupleStruct, Self::Error> { Ok(self) }
    fn serialize_tuple_variant(self, _: &'static str, _: u32, _: &'static str, _: usize) -> Result<Self::SerializeTupleVariant, Self::Error> { Ok(self) }
    fn serialize_map(self, _: Option<usize>) -> Result<Self::SerializeMap, Self::Error> { Ok(self) }
    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Self::SerializeStruct, Self::Error> { Ok(self) }
    fn serialize_struct_variant(self, _: &'static str, _: u32, _: &'static str, _: usize) -> Result<Self::SerializeStructVariant, Self::Error> { Ok(self) }
}

impl serde::ser::SerializeSeq for FiniteFloatValidator {
    type Ok = ();
    type Error = NonFiniteError;
    fn serialize_element<T: ?Sized + Serialize>(&mut self, v: &T) -> Result<(), Self::Error> {
        v.serialize(FiniteFloatValidator)
    }
    fn end(self) -> Result<(), Self::Error> { Ok(()) }
}

impl serde::ser::SerializeTuple for FiniteFloatValidator {
    type Ok = ();
    type Error = NonFiniteError;
    fn serialize_element<T: ?Sized + Serialize>(&mut self, v: &T) -> Result<(), Self::Error> {
        v.serialize(FiniteFloatValidator)
    }
    fn end(self) -> Result<(), Self::Error> { Ok(()) }
}

impl serde::ser::SerializeTupleStruct for FiniteFloatValidator {
    type Ok = ();
    type Error = NonFiniteError;
    fn serialize_field<T: ?Sized + Serialize>(&mut self, v: &T) -> Result<(), Self::Error> {
        v.serialize(FiniteFloatValidator)
    }
    fn end(self) -> Result<(), Self::Error> { Ok(()) }
}

impl serde::ser::SerializeTupleVariant for FiniteFloatValidator {
    type Ok = ();
    type Error = NonFiniteError;
    fn serialize_field<T: ?Sized + Serialize>(&mut self, v: &T) -> Result<(), Self::Error> {
        v.serialize(FiniteFloatValidator)
    }
    fn end(self) -> Result<(), Self::Error> { Ok(()) }
}

impl serde::ser::SerializeMap for FiniteFloatValidator {
    type Ok = ();
    type Error = NonFiniteError;
    fn serialize_key<T: ?Sized + Serialize>(&mut self, k: &T) -> Result<(), Self::Error> {
        k.serialize(FiniteFloatValidator)
    }
    fn serialize_value<T: ?Sized + Serialize>(&mut self, v: &T) -> Result<(), Self::Error> {
        v.serialize(FiniteFloatValidator)
    }
    fn end(self) -> Result<(), Self::Error> { Ok(()) }
}

impl serde::ser::SerializeStruct for FiniteFloatValidator {
    type Ok = ();
    type Error = NonFiniteError;
    fn serialize_field<T: ?Sized + Serialize>(&mut self, key: &'static str, v: &T) -> Result<(), Self::Error> {
        v.serialize(FiniteFloatValidator)
            .map_err(|e| NonFiniteError(format!("Invalid numeric field '{key}': {}", e.0)))
    }
    fn end(self) -> Result<(), Self::Error> { Ok(()) }
}

impl serde::ser::SerializeStructVariant for FiniteFloatValidator {
    type Ok = ();
    type Error = NonFiniteError;
    fn serialize_field<T: ?Sized + Serialize>(&mut self, key: &'static str, v: &T) -> Result<(), Self::Error> {
        v.serialize(FiniteFloatValidator)
            .map_err(|e| NonFiniteError(format!("Invalid numeric field '{key}': {}", e.0)))
    }
    fn end(self) -> Result<(), Self::Error> { Ok(()) }
}

/// Validates that every floating-point field in a `PipelineConfig` is finite and JSON-serializable.
pub fn validate_pipeline_config(config: &PipelineConfig) -> Result<(), DitherError> {
    config
        .serialize(FiniteFloatValidator)
        .map_err(|e| DitherError::DecodeError(e.0))?;
    if !config.timeline.fps.is_finite() || config.timeline.fps <= 0.0 {
        return Err(DitherError::DecodeError(format!(
            "Invalid timeline FPS: {} (must be a positive finite number)",
            config.timeline.fps
        )));
    }
    for layer in &config.effect_stack {
        if let EffectParams::FilmStock {
            lut_cube: Some(cube),
            ..
        } = &layer.params
        {
            if cube.len() > crate::cinema_fx::MAX_LUT_CUBE_BYTES {
                return Err(DitherError::DecodeError(format!(
                    "Embedded .cube 3D LUT in FX layer '{}' exceeds {} MiB safety limit",
                    layer.id,
                    crate::cinema_fx::MAX_LUT_CUBE_BYTES / (1024 * 1024)
                )));
            }
            if !cube.trim().is_empty() {
                crate::cinema_fx::Lut3D::parse_cube(cube).map_err(|e| {
                    DitherError::DecodeError(format!(
                        "Invalid embedded .cube 3D LUT in FX layer '{}': {e}",
                        layer.id
                    ))
                })?;
            }
        }
    }
    Ok(())
}

/// Applies a partial JSON patch onto a `PipelineConfig` and validates the resulting typed config.
pub fn apply_config_patch(
    base: &PipelineConfig,
    patch: &Value,
) -> Result<PipelineConfig, DitherError> {
    validate_pipeline_config(base)?;
    let mut val = serde_json::to_value(base)
        .map_err(|e| DitherError::EncodeError(format!("Failed to serialize base config: {e}")))?;
    merge_json_patch(&mut val, patch);
    let next: PipelineConfig = serde_json::from_value(val)
        .map_err(|e| DitherError::DecodeError(format!("Invalid config patch: {e}")))?;
    validate_pipeline_config(&next)?;
    Ok(next)
}

/// Constructs a default `EffectLayer` by effect kind string, optionally merged with custom params.
pub fn build_effect_layer(
    kind: &str,
    id: String,
    params_override: Option<&Value>,
) -> Result<EffectLayer, DitherError> {
    let base_params = match kind {
        "epsilon_glow" => EffectParams::EpsilonGlow {
            threshold: 0.72,
            intensity: 1.35,
            radius: 18.0,
            soft_knee: 0.08,
            tint: None,
        },
        "chromatic_aberration" => EffectParams::ChromaticAberration {
            offset_x: 3.0,
            offset_y: 0.0,
            radial: 0.2,
            mix: 0.85,
        },
        "jpeg_glitch" => EffectParams::JpegGlitch {
            amount: 0.55,
            corrupt: 0.25,
            chroma_bleed: 0.65,
        },
        "blur" => EffectParams::Blur {
            radius: 3.0,
            mix: 0.6,
        },
        "sharpen" => EffectParams::Sharpen {
            amount: 1.0,
            radius: 1.5,
        },
        "tint" => EffectParams::Tint {
            color: [200, 255, 61],
            opacity: 0.35,
            blend: TintBlendMode::Overlay,
        },
        "lick" => EffectParams::Lick {
            strength: 0.5,
            length: 12.0,
            angle: 30.0,
        },
        "stress_relief" => EffectParams::StressRelief {
            strength: 0.45,
            scale: 5.0,
            grain: 0.35,
        },
        "pixel_disintegrate" | "disintegrate" => EffectParams::PixelDisintegrate {
            amount: 0.65,
            distance: 26.0,
            angle: 270.0,
            turbulence: 0.45,
            threshold: 0.12,
            speed: 1.0,
            step_frames: 2,
        },
        "corona_pulse" | "corona" => EffectParams::CoronaPulse {
            intensity: 1.15,
            radius: 28.0,
            threshold: 0.58,
            rings: 3.0,
            speed: 1.0,
            tint: Some([255, 162, 68]),
        },
        "scanline_melt" | "melt" => EffectParams::ScanlineMelt {
            amount: 0.42,
            wavelength: 18.0,
            speed: 1.0,
            scan_glow: 0.35,
            chroma_split: 3.0,
            step_frames: 2,
        },
        "echo_trail" | "echo" => EffectParams::EchoTrail {
            amount: 0.58,
            distance: 32.0,
            angle: 270.0,
            taps: 5,
            speed: 1.0,
            chroma_shift: 0.65,
        },
        "ascii_overlay" | "ascii" => EffectParams::AsciiOverlay {
            charset_id: "classic_code".to_string(),
            cell_size: 12,
            opacity: 0.85,
            min_lum: 0.08,
            max_lum: 0.96,
            speed: 1.0,
            tint: None,
        },
        "ink_bleed" | "trash" | "bleed" => EffectParams::InkBleed {
            strength: 0.62,
            spread: 4.5,
            roughness: 0.55,
            threshold: 0.48,
            pooling: 0.5,
            boil: 0.45,
            step_frames: 2,
        },
        "copyscan" | "xerox" | "photocopy" => EffectParams::Copyscan {
            contrast: 0.68,
            toner_noise: 0.45,
            streaks: 0.35,
            vignette: 0.4,
            speckle: 0.32,
            flicker: 0.45,
            step_frames: 2,
        },
        "ntsc_vhs" | "ntsc" | "vhs" | "crt" => EffectParams::NtscVhs {
            chroma_bleed: 0.55,
            luma_ring: 0.38,
            dot_crawl: 0.35,
            tape_jitter: 0.30,
            head_switch: 0.42,
            snow: 0.22,
            crt_curve: 0.25,
            step_frames: 1,
            carrier_comets: 0.0,
        },
        "blob_track" | "blob" | "hud" => EffectParams::BlobTrack {
            threshold: 0.42,
            min_area: 0.004,
            max_blobs: 12,
            show_boxes: true,
            show_labels: true,
            connect_lines: true,
            color: [208, 255, 68],
            opacity: 0.92,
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
        "displacement" | "displace" | "fluted" | "glass" => EffectParams::Displacement {
            mode: DisplacementMode::FlutedGlass,
            strength: 0.55,
            scale: 24.0,
            angle: 0.0,
            speed: 1.0,
            refract_chroma: 0.45,
        },
        "thermal" | "flir" | "infrared" => EffectParams::Thermal {
            palette: ThermalPalette::FlirIron,
            shift: 0.0,
            contrast: 1.15,
            contours: 0.35,
            mix: 1.0,
            preserve_black: true,
        },
        "low_poly" | "lowpoly" | "crystal" => EffectParams::LowPoly {
            cell_size: 26.0,
            jitter: 0.85,
            edge_weight: 0.65,
            wireframe: 0.35,
            wire_color: None,
            mix: 1.0,
        },
        "pixel_sort" | "pixelsort" | "sort" => EffectParams::PixelSort {
            axis: PixelSortAxis::Horizontal,
            sort_by: PixelSortKey::Luminance,
            low_threshold: 0.22,
            high_threshold: 0.82,
            reverse: false,
            span_break: 0.2,
            drift_speed: 1.0,
            mix: 1.0,
        },
        "slit_scan" | "slitscan" | "slit" => EffectParams::SlitScan {
            mode: SlitScanMode::SineWave,
            time_depth: 0.72,
            frequency: 2.0,
            speed: 1.0,
            mix: 1.0,
        },
        "datamosh" | "mosh" => EffectParams::Datamosh {
            amount: 0.65,
            block_size: 16,
            decay: 0.82,
            refresh_interval: 24,
            chroma_smear: 0.45,
        },
        "feedback_loop" | "feedback" => EffectParams::FeedbackLoop {
            decay: 0.76,
            zoom: 0.035,
            rotation: 2.5,
            hue_drift: 0.28,
            blend: CompositorBlend::Screen,
        },
        "letterpress" | "deboss" => EffectParams::Letterpress {
            impression: 0.65,
            meniscus: 0.58,
            paper_tooth: 0.48,
            dry_halo: 0.42,
            light_angle: 315.0,
        },
        "pigment_pool" | "watercolor" | "pigment" => EffectParams::PigmentPool {
            edge_gather: 0.62,
            bloom_amount: 0.42,
            granulation: 0.48,
            scale: 1.0,
            seed: 42,
        },
        "graphite_dry_brush" | "graphite" | "dry_brush" => EffectParams::GraphiteDryBrush {
            mode: if kind == "dry_brush" {
                GraphiteBrushMode::DryBrush
            } else {
                GraphiteBrushMode::Graphite
            },
            tooth_scale: 1.0,
            pressure: 0.68,
            angle: 32.0,
            bristle_skip: 0.52,
        },
        "paper_fold_edge" | "paper_fold" | "deckle" | "fold" => EffectParams::PaperFoldEdge {
            fold_layout: PaperFoldLayout::Half,
            crease_depth: 0.62,
            deckle_edge: 0.50,
            fiber_spread: 0.55,
            light_angle: 320.0,
        },
        "scuff_scratches" | "scratches" | "scuff" => EffectParams::ScuffScratches {
            density: 0.55,
            depth: 0.58,
            angle: 18.0,
            curvature: 0.42,
            burr_sheen: 0.62,
            seed: 42,
        },
        "print_wear" | "wear" | "char" | "water_stain" | "fingerprint" => EffectParams::PrintWear {
            mode: match kind {
                "char" => PrintWearMode::CharFront,
                "fingerprint" => PrintWearMode::Fingerprint,
                _ => PrintWearMode::WaterStain,
            },
            amount: 0.52,
            scale: 1.0,
            warmth: 0.65,
            seed: 42,
        },
        "lenticular" | "fresnel" | "fluted_glass" => EffectParams::Lenticular {
            mode: match kind {
                "fresnel" => LenticularMode::Fresnel,
                "fluted_glass" => LenticularMode::FlutedGlass,
                _ => LenticularMode::Lenticular,
            },
            pitch: 18.0,
            refraction: 0.58,
            angle: 0.0,
            sheen: 0.52,
        },
        "diffraction" | "grating" | "polarizer" => EffectParams::Diffraction {
            mode: if kind == "polarizer" {
                DiffractionMode::PolarizerStress
            } else {
                DiffractionMode::Grating
            },
            pitch: 1.15,
            intensity: 0.68,
            angle: 22.0,
            phase: 0.0,
            speed: 1.0,
        },
        "calcite_split" | "calcite" | "birefringence" => EffectParams::CalciteSplit {
            separation: 14.0,
            angle: 28.0,
            balance: 0.48,
            dispersion: 0.55,
        },
        "film_stock" | "film" | "35mm" | "halation" => EffectParams::FilmStock {
            stock: FilmStockLook::Kodak2383,
            halation: 0.58,
            grain: 0.36,
            gate_weave: 0.25,
            gate: FilmGateFormat::Scope239,
            shadow_tint: None,
            highlight_tint: None,
            split_balance: 0.0,
            lut_name: None,
            lut_cube: None,
        },
        "anamorphic_lens" | "anamorphic" | "promist" | "iris" => EffectParams::AnamorphicLens {
            flare_intensity: 0.72,
            flare_threshold: 0.64,
            flare_tint: AnamorphicFlareTint::CobaltBlue,
            pro_mist: 0.42,
            tilt_shift: 0.0,
            focus_y: 0.5,
            iris_open: 1.0,
        },
        "noir_atmosphere" | "noir" | "gobo" | "rain_lens" | "light_leak" => {
            EffectParams::NoirAtmosphere {
                mode: match kind {
                    "rain_lens" => NoirAtmosphereMode::RainLens,
                    "light_leak" => NoirAtmosphereMode::LightLeak,
                    _ => NoirAtmosphereMode::VenetianBlinds,
                },
                intensity: 0.65,
                scale: 1.0,
                angle: 28.0,
                warmth: 0.58,
                speed: 1.0,
                seed: 42,
            }
        }
        "heat_fracture" | "heat_haze" | "shattered" | "kintsugi" => EffectParams::HeatFracture {
            mode: match kind {
                "shattered" => HeatFractureMode::ShatteredGlass,
                "kintsugi" => HeatFractureMode::KintsugiGold,
                _ => HeatFractureMode::SchlierenHaze,
            },
            amount: 0.58,
            scale: 1.0,
            speed: 1.0,
            seed: 42,
        },
        "display_optics" | "fiber_optic" | "trinitron" | "oled" | "dichroic" => {
            EffectParams::DisplayOptics {
                mode: match kind {
                    "trinitron" => DisplayOpticsMode::TrinitronGrille,
                    "oled" => DisplayOpticsMode::OledPentile,
                    "dichroic" => DisplayOpticsMode::DichroicGlass,
                    _ => DisplayOpticsMode::FiberOptic,
                },
                pitch: 12.0,
                intensity: 0.82,
                angle: 24.0,
            }
        }
        "water_caustics" | "caustics" => EffectParams::WaterCaustics {
            intensity: 0.68,
            scale: 1.0,
            chromatic: 0.45,
            speed: 1.0,
            seed: 42,
        },
        "liquid_chrome" | "chrome" => EffectParams::LiquidChrome {
            amount: 0.72,
            scale: 1.0,
            specular: 0.85,
            tint: None,
            speed: 1.0,
            seed: 42,
        },
        "topographic_isolines" | "isolines" | "topo" => EffectParams::TopographicIsolines {
            levels: 12,
            line_width: 1.25,
            elevation_warp: 0.35,
            color: None,
            speed: 1.0,
            mix: 0.85,
        },
        "domain_warped_smoke" | "smoke" => EffectParams::DomainWarpedSmoke {
            density: 0.55,
            scale: 1.0,
            turbulence: 0.55,
            tint: None,
            speed: 1.0,
            seed: 42,
        },
        "crumpled_paper" | "crumple" => EffectParams::CrumpledPaper {
            depth: 0.62,
            scale: 1.0,
            light_angle: 315.0,
            sheen: 0.45,
            seed: 42,
        },
        "dithered_posterize" | "posterize" => EffectParams::DitheredPosterize {
            levels: 6,
            dither_strength: 0.65,
            contour_bias: 0.25,
            mix: 1.0,
        },
        "scan_processor" | "rutt_etra" | "scanlines" => EffectParams::ScanProcessor {
            axis: ScanAxis::Horizontal,
            lines: 96,
            elevation: 0.75,
            tilt_x: 0.0,
            tilt_y: 14.0,
            line_width: 1.35,
            beam_glow: 0.85,
            occlusion: 0.75,
            color_mode: ScanColorMode::PhosphorCyan,
            bg_dim: 0.0,
        },
        "crt_monitor" | "crt_tube" | "pvm" => EffectParams::CrtMonitor {
            bulge: 0.28,
            tilt_x: 0.0,
            tilt_y: 0.0,
            screen_size: 0.94,
            phosphor: 0.55,
            colour_fringe: 0.35,
            scanline_count: 270,
            roll_bar: 0.30,
            roll_speed: 1.0,
        },
        "analog_studio_chain" | "vidicon" | "colourizer" | "studio_chain" => {
            EffectParams::AnalogStudioChain {
                tube_light: 1.5,
                tube_lag: 0.62,
                delay_outline: 0.45,
                colourizer: 0.75,
                sync_palette: true,
                tape_copies: 4,
                carrier_comets: 0.65,
                tube_lines: 110,
                refilm_exposure: 6.0,
                lens_aperture: 0.35,
            }
        }
        "signal_faults" | "degauss" | "switch_on" | "picture_wall" | "rf_ghost" => {
            EffectParams::SignalFaults {
                mode: match kind {
                    "switch_on" => SignalFaultMode::SwitchOn,
                    "picture_wall" => SignalFaultMode::PictureWall,
                    "rf_ghost" => SignalFaultMode::RfGhost,
                    _ => SignalFaultMode::Degauss,
                },
                amount: 0.65,
                scale: 1.0,
                angle: 0.0,
                speed: 1.0,
                seed: 42,
            }
        }
        "engine_layer" | "engine_track" | "engine_mix" => EffectParams::EngineLayer {
            engine: crate::types::RenderMode::Dither,
            source: crate::types::EngineTrackSource::Original,
            blend: crate::types::CompositorBlend::Screen,
            mask: crate::types::CompositorMask::None,
            mask_threshold: 0.45,
            invert_mask: false,
            settings: None,
        },
        "darkroom_print"
        | "darkroom"
        | "cyanotype"
        | "lith"
        | "lith_print"
        | "gum_bichromate"
        | "gum"
        | "sepia"
        | "selenium" => EffectParams::DarkroomPrint {
            process: match kind {
                "lith" | "lith_print" => DarkroomProcess::LithPrint,
                "gum_bichromate" | "gum" => DarkroomProcess::GumBichromate,
                "sepia" => DarkroomProcess::SepiaTone,
                "selenium" => DarkroomProcess::SeleniumTone,
                _ => DarkroomProcess::Cyanotype,
            },
            exposure: 0.0,
            contrast: 0.25,
            chemistry: 0.55,
            paper_tooth: 0.45,
            warmth: 0.0,
            seed: 42,
        },
        "vignette" => EffectParams::Vignette {
            amount: 0.55,
            midpoint: 0.52,
            roundness: 0.35,
            feather: 0.45,
            color: None,
        },
        "lens_distortion" | "fisheye" | "barrel" => EffectParams::LensDistortion {
            strength: if kind == "fisheye" { -0.45 } else { -0.35 },
            fisheye: if kind == "fisheye" { 0.65 } else { 0.2 },
            zoom: 1.0,
            chromatic: 0.25,
        },
        "motion_blur" | "radial_blur" | "zoom_blur" | "spin_blur" => EffectParams::MotionBlur {
            mode: match kind {
                "radial_blur" | "zoom_blur" => MotionBlurMode::RadialZoom,
                "spin_blur" => MotionBlurMode::RadialSpin,
                _ => MotionBlurMode::Linear,
            },
            amount: 0.45,
            angle: 0.0,
            center_x: 0.5,
            center_y: 0.5,
            samples: 14,
        },
        "selective_color" | "color_splash" => EffectParams::SelectiveColor {
            target_color: [235, 58, 72],
            tolerance: 0.32,
            softness: 0.18,
            desaturate_bg: 0.92,
            boost_target: 0.22,
            invert: false,
        },
        "oil_slick" | "oil" | "thin_film" => EffectParams::OilSlick {
            thickness: 1.0,
            swirl: 0.65,
            scale: 1.0,
            iridescence: 0.85,
            edge_flow: 0.55,
            wet_contrast: 0.45,
            speed: 1.0,
            seed: 42,
        },
        "lichtenberg" | "lightning" | "wood_burn" => EffectParams::Lichtenberg {
            style: if kind == "wood_burn" {
                LichtenbergStyle::WoodBurn
            } else {
                LichtenbergStyle::PlasmaArc
            },
            layout: LichtenbergLayout::Radial,
            branching: 0.65,
            thickness: 1.8,
            growth: 1.0,
            image_guide: 0.55,
            glow: 0.85,
            speed: 1.0,
            color: None,
            seed: 42,
        },
        other => {
            return Err(DitherError::DecodeError(format!(
                "Unknown effect kind '{other}'. Expected one of: epsilon_glow, chromatic_aberration, jpeg_glitch, blur, sharpen, tint, lick, stress_relief, ink_bleed, copyscan, ntsc_vhs, blob_track, displacement, thermal, low_poly, pixel_sort, slit_scan, datamosh, feedback_loop, pixel_disintegrate, corona_pulse, scanline_melt, echo_trail, ascii_overlay, letterpress, pigment_pool, graphite_dry_brush, paper_fold_edge, scuff_scratches, print_wear, lenticular, diffraction, calcite_split, film_stock, anamorphic_lens, noir_atmosphere, heat_fracture, display_optics, water_caustics, liquid_chrome, topographic_isolines, domain_warped_smoke, crumpled_paper, dithered_posterize, scan_processor, crt_monitor, analog_studio_chain, signal_faults, engine_layer, darkroom_print, vignette, lens_distortion, motion_blur, selective_color, oil_slick, lichtenberg"
            )));
        }
    };

    let params = if let Some(ov) = params_override.filter(|v| !v.is_null()) {
        let mut val = serde_json::to_value(&base_params)
            .map_err(|e| DitherError::EncodeError(e.to_string()))?;
        merge_json_patch(&mut val, ov);
        let parsed: EffectParams = serde_json::from_value(val)
            .map_err(|e| DitherError::DecodeError(format!("Invalid effect params: {e}")))?;
        parsed
            .serialize(FiniteFloatValidator)
            .map_err(|e| DitherError::DecodeError(e.0))?;
        parsed
    } else {
        base_params
    };

    Ok(EffectLayer {
        id,
        enabled: true,
        mix: 1.0,
        params,
    })
}

/// Complete machine-readable capability schema for AI agents driving Chromoth.
pub fn engine_schema_json() -> Value {
    let mut schema = serde_json::json!({
        "app": "Chromoth",
        "version": env!("CARGO_PKG_VERSION"),
        "renderModes": ["dither", "direct", "analog_synth", "cmyk_press", "mosaic", "ascii", "shape_shifter", "risograph", "plotter"],
        "plotterAlgorithms": ["line_raster", "flow_field", "voronoi_stipple", "squiggle_spiral", "scan_lines"],
        "shapeDistributions": ["grid", "hex", "jittered", "wave", "twist", "radial", "polar", "perlin_flow"],
        "generatorKinds": ["kinetic_type", "mesh_gradient", "simplex_noise", "optical_moire", "combed_marbling", "contour_strata", "lichtenberg"],
        "kineticTypeLayouts": ["wave", "ribbon", "repeat_grid", "swiss_poster"],
        "strataLayouts": ["damascus", "agate_cavity"],
        "displacementModes": ["fluted_glass", "liquid", "ripple", "kaleidoscope"],
        "hudDetectModes": ["luminance", "dark_blobs", "edges", "color", "motion", "text_lines", "faces", "objects"],
        "hudProfiles": ["cv_blob", "face_id", "location_id", "tactical", "ocr_scan"],
        "hudBoxStyles": ["brackets", "full_box", "circle", "diamond", "crosshair", "leader"],
        "hudFillModes": ["none", "tint", "scanlines", "pixelate"],
        "thermalPalettes": ["flir_iron", "infrared", "acid_chrome", "solarize", "cobalt_heat"],
        "pixelSortAxes": ["horizontal", "vertical", "diagonal", "radial"],
        "slitScanModes": ["linear_x", "linear_y", "radial", "sine_wave", "luminance"],
        "lfoWaveforms": ["sine", "triangle", "saw", "square", "random_step", "perlin"],
        "lfoSyncModes": ["loop_cycles", "free_hz", "quarter", "half", "bar1", "bar2"],
        "audioBands": ["bass", "mid", "treble", "rms"],
        "quantizeModes": ["luminance_ramp", "nearest_oklab", "nearest_rgb"],
        "rampBehaviors": ["interpolate", "cycle_mismatch"],
        "compositorBlends": ["normal", "multiply", "screen", "overlay", "difference", "exclusion"],
        "compositorMasks": ["none", "highlights", "shadows", "edges"],
        "risoPaperStocks": ["warm_cream", "newsprint", "pure_white", "kraft", "obsidian", "custom"],
        "risoPaperTextures": ["classic", "cellulose"],
        "risoScreenModes": ["stochastic_grain", "halftone_dot", "halftone_line"],
        "risoSeparationModes": ["auto_spot", "luminance_bands", "channel_rgb"],
        "risoInks": riso_ink_catalog(),
    });
    if let Some(obj) = schema.as_object_mut() {
        obj.insert("graphiteBrushModes".into(), serde_json::json!(["graphite", "dry_brush"]));
        obj.insert("paperFoldLayouts".into(), serde_json::json!(["none", "half", "quarter", "trifold"]));
        obj.insert("printWearModes".into(), serde_json::json!(["water_stain", "water_rings", "char_front", "fingerprint"]));
        obj.insert("lenticularModes".into(), serde_json::json!(["lenticular", "fresnel", "fluted_glass"]));
        obj.insert("analogSynthModes".into(), serde_json::json!(["rutt_etra", "paik_abe", "studio_chain", "oscillator"]));
        obj.insert("cmykScreenModes".into(), serde_json::json!(["rosette", "stochastic", "engraving", "cross_engrave"]));
        obj.insert("mosaicStyles".into(), serde_json::json!(["voronoi", "delaunay", "stained_glass", "isometric"]));
        obj.insert("engineTrackSources".into(), serde_json::json!(["original", "chain"]));
        obj.insert("scanAxes".into(), serde_json::json!(["horizontal", "vertical"]));
        obj.insert("scanColorModes".into(), serde_json::json!(["source", "phosphor_cyan", "palette_ramp"]));
        obj.insert("signalFaultModes".into(), serde_json::json!(["degauss", "switch_on", "vertical_hold_roll", "horizontal_hold_slip", "rf_ghost", "colour_lock_bands", "picture_wall"]));
        obj.insert("diffractionModes".into(), serde_json::json!(["grating", "polarizer_stress"]));
        obj.insert("filmStockLooks".into(), serde_json::json!(["kodak2383", "cinestill800_t", "fuji_eterna", "bleach_bypass", "technicolor2_strip", "tri_x400", "none"]));
        obj.insert("filmGateFormats".into(), serde_json::json!(["none", "scope239", "flat185", "academy43", "super16_sprockets", "film35_sprockets"]));
        obj.insert("anamorphicFlareTints".into(), serde_json::json!(["cobalt_blue", "warm_amber", "natural"]));
        obj.insert("noirAtmosphereModes".into(), serde_json::json!(["venetian_blinds", "searchlight", "light_pillars", "rain_lens", "light_leak"]));
        obj.insert("heatFractureModes".into(), serde_json::json!(["schlieren_haze", "shattered_glass", "kintsugi_gold"]));
        obj.insert("displayOpticsModes".into(), serde_json::json!(["fiber_optic", "trinitron_grille", "oled_pentile", "e_ink_stipple", "dichroic_glass"]));
        obj.insert("darkroomProcesses".into(), serde_json::json!(["cyanotype", "lith_print", "gum_bichromate", "sepia_tone", "selenium_tone"]));
        obj.insert("motionBlurModes".into(), serde_json::json!(["linear", "radial_zoom", "radial_spin"]));
        obj.insert("lichtenbergStyles".into(), serde_json::json!(["plasma_arc", "wood_burn", "ink_crack"]));
        obj.insert("lichtenbergLayouts".into(), serde_json::json!(["radial", "bipolar", "cascade"]));
        obj.insert("temporalPatterns".into(), serde_json::json!([
            "blue_noise_shift",
            "bayer_phase_offset",
            "crt_scanline_roll",
            "interlaced_flicker",
            "analog_film_grain",
            "simplex_drift",
            "wave_interference",
            "checker_strobe",
            "seeded_jitter"
        ]));
        obj.insert("effectKinds".into(), serde_json::json!([
            "epsilon_glow",
            "chromatic_aberration",
            "jpeg_glitch",
            "blur",
            "sharpen",
            "tint",
            "lick",
            "stress_relief",
            "ink_bleed",
            "copyscan",
            "ntsc_vhs",
            "blob_track",
            "displacement",
            "thermal",
            "low_poly",
            "pixel_sort",
            "slit_scan",
            "datamosh",
            "feedback_loop",
            "pixel_disintegrate",
            "corona_pulse",
            "scanline_melt",
            "echo_trail",
            "ascii_overlay",
            "letterpress",
            "pigment_pool",
            "graphite_dry_brush",
            "paper_fold_edge",
            "scuff_scratches",
            "print_wear",
            "lenticular",
            "diffraction",
            "calcite_split",
            "film_stock",
            "anamorphic_lens",
            "noir_atmosphere",
            "heat_fracture",
            "display_optics",
            "water_caustics",
            "liquid_chrome",
            "topographic_isolines",
            "domain_warped_smoke",
            "crumpled_paper",
            "dithered_posterize",
            "scan_processor",
            "crt_monitor",
            "analog_studio_chain",
            "signal_faults",
            "engine_layer",
            "darkroom_print",
            "vignette",
            "lens_distortion",
            "motion_blur",
            "selective_color",
            "oil_slick",
            "lichtenberg"
        ]));
        obj.insert("builtinShapes".into(), serde_json::json!([
            "dot", "ring", "square", "hollow_square", "diamond",
            "triangle_up", "triangle_down", "cross", "plus",
            "star4", "star5", "hexagon", "slash", "backslash",
            "heart", "skull"
        ]));
        obj.insert("extractionMethods".into(), serde_json::json!(["retro_contrast", "oklab_k_means", "median_cut"]));
        obj.insert("algorithms".into(), serde_json::json!(algorithm_registry()));
        obj.insert("asciiCharsets".into(), serde_json::json!(ascii_charsets()));
        obj.insert("builtinPalettes".into(), serde_json::json!(builtin_palettes()));
        obj.insert("builtinPresets".into(), serde_json::json!(builtin_presets()));
        obj.insert("defaultConfig".into(), serde_json::json!(PipelineConfig::default()));
    }
    schema
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlRequest {
    pub command: String,
    #[serde(default)]
    pub args: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlResponse {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl ControlResponse {
    pub fn success(result: Value) -> Self {
        Self {
            ok: true,
            result: Some(result),
            error: None,
        }
    }

    pub fn failure(msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            result: None,
            error: Some(msg.into()),
        }
    }
}
