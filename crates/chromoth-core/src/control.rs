use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::algorithms::algorithm_registry;
use crate::ascii::ascii_charsets;
use crate::palette::builtin_palettes;
use crate::preset::builtin_presets;
use crate::risograph::riso_ink_catalog;
use crate::types::{
    CompositorBlend, DisplacementMode, DitherError, EffectLayer, EffectParams, PipelineConfig,
    PixelSortAxis, PixelSortKey, SlitScanMode, ThermalPalette, TintBlendMode,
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

/// Applies a partial JSON patch onto a `PipelineConfig` and validates the resulting typed config.
pub fn apply_config_patch(
    base: &PipelineConfig,
    patch: &Value,
) -> Result<PipelineConfig, DitherError> {
    let mut val = serde_json::to_value(base)
        .map_err(|e| DitherError::EncodeError(format!("Failed to serialize base config: {e}")))?;
    merge_json_patch(&mut val, patch);
    serde_json::from_value(val)
        .map_err(|e| DitherError::DecodeError(format!("Invalid config patch: {e}")))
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
        other => {
            return Err(DitherError::DecodeError(format!(
                "Unknown effect kind '{other}'. Expected one of: epsilon_glow, chromatic_aberration, jpeg_glitch, blur, sharpen, tint, lick, stress_relief, ink_bleed, copyscan, ntsc_vhs, blob_track, displacement, thermal, low_poly, pixel_sort, slit_scan, datamosh, feedback_loop, pixel_disintegrate, corona_pulse, scanline_melt, echo_trail, ascii_overlay"
            )));
        }
    };

    let params = if let Some(ov) = params_override.filter(|v| !v.is_null()) {
        let mut val = serde_json::to_value(&base_params)
            .map_err(|e| DitherError::EncodeError(e.to_string()))?;
        merge_json_patch(&mut val, ov);
        serde_json::from_value(val)
            .map_err(|e| DitherError::DecodeError(format!("Invalid effect params: {e}")))?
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
    serde_json::json!({
        "app": "Chromoth",
        "version": env!("CARGO_PKG_VERSION"),
        "renderModes": ["dither", "ascii", "shape_shifter", "risograph", "plotter"],
        "plotterAlgorithms": ["line_raster", "flow_field", "voronoi_stipple", "squiggle_spiral"],
        "shapeDistributions": ["grid", "hex", "jittered", "wave", "twist", "radial", "polar", "perlin_flow"],
        "generatorKinds": ["kinetic_type", "mesh_gradient", "simplex_noise", "optical_moire"],
        "kineticTypeLayouts": ["wave", "ribbon", "repeat_grid", "swiss_poster"],
        "displacementModes": ["fluted_glass", "liquid", "ripple", "kaleidoscope"],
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
        "risoScreenModes": ["stochastic_grain", "halftone_dot", "halftone_line"],
        "risoSeparationModes": ["auto_spot", "luminance_bands", "channel_rgb"],
        "risoInks": riso_ink_catalog(),
        "temporalPatterns": [
            "blue_noise_shift",
            "bayer_phase_offset",
            "crt_scanline_roll",
            "interlaced_flicker",
            "analog_film_grain",
            "simplex_drift",
            "wave_interference",
            "checker_strobe",
            "seeded_jitter"
        ],
        "effectKinds": [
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
            "ascii_overlay"
        ],
        "builtinShapes": [
            "dot", "ring", "square", "hollow_square", "diamond",
            "triangle_up", "triangle_down", "cross", "plus",
            "star4", "star5", "hexagon", "slash", "backslash",
            "heart", "skull"
        ],
        "extractionMethods": ["retro_contrast", "oklab_k_means", "median_cut"],
        "algorithms": algorithm_registry(),
        "asciiCharsets": ascii_charsets(),
        "builtinPalettes": builtin_palettes(),
        "builtinPresets": builtin_presets(),
        "defaultConfig": PipelineConfig::default(),
    })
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
