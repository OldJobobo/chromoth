use std::time::Instant;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::adjust::{canonical_grid_dim, compute_spatial_scale};
use crate::ascii::{ascii_charsets, sample_glyph_8x8};
use crate::palette::luminance;
use crate::types::{
    AudioFrameEnvelope, CompositorBlend, CompositorConfig, CompositorMask, DisplacementMode,
    EffectLayer, EffectParams, ImageFrame, PixelSortAxis, PixelSortKey, SlitScanMode,
    ThermalPalette, TintBlendMode,
};

/// Timing breakdown for a single enabled Post-FX layer in a profiled render.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectStageProfile {
    pub layer_index: usize,
    pub effect: String,
    pub backend: String,
    pub elapsed_ms: f64,
}

/// Stable snake_case identifier for any `EffectParams` variant.
pub fn effect_params_kind(params: &EffectParams) -> &'static str {
    match params {
        EffectParams::EpsilonGlow { .. } => "epsilon_glow",
        EffectParams::ChromaticAberration { .. } => "chromatic_aberration",
        EffectParams::JpegGlitch { .. } => "jpeg_glitch",
        EffectParams::Blur { .. } => "blur",
        EffectParams::Sharpen { .. } => "sharpen",
        EffectParams::Tint { .. } => "tint",
        EffectParams::Lick { .. } => "lick",
        EffectParams::StressRelief { .. } => "stress_relief",
        EffectParams::PixelDisintegrate { .. } => "pixel_disintegrate",
        EffectParams::CoronaPulse { .. } => "corona_pulse",
        EffectParams::ScanlineMelt { .. } => "scanline_melt",
        EffectParams::EchoTrail { .. } => "echo_trail",
        EffectParams::AsciiOverlay { .. } => "ascii_overlay",
        EffectParams::InkBleed { .. } => "ink_bleed",
        EffectParams::Copyscan { .. } => "copyscan",
        EffectParams::NtscVhs { .. } => "ntsc_vhs",
        EffectParams::BlobTrack { .. } => "blob_track",
        EffectParams::Displacement { .. } => "displacement",
        EffectParams::Thermal { .. } => "thermal",
        EffectParams::LowPoly { .. } => "low_poly",
        EffectParams::PixelSort { .. } => "pixel_sort",
        EffectParams::SlitScan { .. } => "slit_scan",
        EffectParams::Datamosh { .. } => "datamosh",
        EffectParams::FeedbackLoop { .. } => "feedback_loop",
        EffectParams::Letterpress { .. } => "letterpress",
        EffectParams::PigmentPool { .. } => "pigment_pool",
        EffectParams::GraphiteDryBrush { .. } => "graphite_dry_brush",
        EffectParams::PaperFoldEdge { .. } => "paper_fold_edge",
        EffectParams::ScuffScratches { .. } => "scuff_scratches",
        EffectParams::PrintWear { .. } => "print_wear",
        EffectParams::Lenticular { .. } => "lenticular",
        EffectParams::Diffraction { .. } => "diffraction",
        EffectParams::CalciteSplit { .. } => "calcite_split",
        EffectParams::FilmStock { .. } => "film_stock",
        EffectParams::AnamorphicLens { .. } => "anamorphic_lens",
        EffectParams::NoirAtmosphere { .. } => "noir_atmosphere",
        EffectParams::HeatFracture { .. } => "heat_fracture",
        EffectParams::DisplayOptics { .. } => "display_optics",
        EffectParams::WaterCaustics { .. } => "water_caustics",
        EffectParams::LiquidChrome { .. } => "liquid_chrome",
        EffectParams::TopographicIsolines { .. } => "topographic_isolines",
        EffectParams::DomainWarpedSmoke { .. } => "domain_warped_smoke",
        EffectParams::CrumpledPaper { .. } => "crumpled_paper",
        EffectParams::DitheredPosterize { .. } => "dithered_posterize",
        EffectParams::ScanProcessor { .. } => "scan_processor",
        EffectParams::CrtMonitor { .. } => "crt_monitor",
        EffectParams::AnalogStudioChain { .. } => "analog_studio_chain",
        EffectParams::SignalFaults { .. } => "signal_faults",
        EffectParams::EngineLayer { .. } => "engine_layer",
        EffectParams::OilSlick { .. } => "oil_slick",
        EffectParams::Lichtenberg { .. } => "lichtenberg",
        EffectParams::DarkroomPrint { .. } => "darkroom_print",
        EffectParams::Vignette { .. } => "vignette",
        EffectParams::LensDistortion { .. } => "lens_distortion",
        EffectParams::MotionBlur { .. } => "motion_blur",
        EffectParams::SelectiveColor { .. } => "selective_color",
    }
}

/// Multi-frame video & audio context passed into time-sculpting FX (`SlitScan`, `Datamosh`, `FeedbackLoop`).
#[derive(Debug, Clone, Copy)]
pub struct VideoFrameContext<'a> {
    pub video_frames: &'a [ImageFrame],
    pub prev_rendered: Option<&'a ImageFrame>,
    pub audio: Option<&'a [AudioFrameEnvelope]>,
}

/// Runs all enabled post-processing layers sequentially in stack order at frame 0.
pub fn apply_effect_stack(frame: &mut ImageFrame, stack: &[EffectLayer]) {
    apply_effect_stack_with_context(frame, stack, 0, 48, 1, None);
}

/// Runs all enabled post-processing layers sequentially in stack order with timeline & grid context.
pub fn apply_effect_stack_at_time(
    frame: &mut ImageFrame,
    stack: &[EffectLayer],
    frame_index: u32,
    grid_scale: u32,
) {
    apply_effect_stack_with_context(frame, stack, frame_index, 48, grid_scale, None);
}

/// Runs all enabled post-processing layers with full timeline loop-length awareness.
pub fn apply_effect_stack_with_timeline(
    frame: &mut ImageFrame,
    stack: &[EffectLayer],
    frame_index: u32,
    total_frames: u32,
    grid_scale: u32,
) {
    apply_effect_stack_with_context(frame, stack, frame_index, total_frames, grid_scale, None);
}

/// Runs all enabled post-processing layers with full timeline & multi-frame video context.
pub fn apply_effect_stack_with_context(
    frame: &mut ImageFrame,
    stack: &[EffectLayer],
    frame_index: u32,
    total_frames: u32,
    grid_scale: u32,
    video_ctx: Option<&VideoFrameContext<'_>>,
) {
    let spatial_scale = compute_spatial_scale(frame.width, frame.height, frame.width, frame.height);
    apply_effect_stack_with_scale(
        frame,
        stack,
        frame_index,
        total_frames,
        grid_scale,
        spatial_scale,
        video_ctx,
    );
}

/// Runs all enabled post-processing layers with explicit resolution-independent `spatial_scale`.
pub fn apply_effect_stack_with_scale(
    frame: &mut ImageFrame,
    stack: &[EffectLayer],
    frame_index: u32,
    total_frames: u32,
    grid_scale: u32,
    spatial_scale: f32,
    video_ctx: Option<&VideoFrameContext<'_>>,
) {
    apply_effect_stack_with_raw_source(
        frame,
        stack,
        frame_index,
        total_frames,
        grid_scale,
        spatial_scale,
        video_ctx,
        None,
    );
}

/// Runs all enabled post-processing layers with explicit `spatial_scale` and optional pre-dither
/// `raw_source` so CV HUD detectors (faces, objects, text, motion) can analyze clean source pixels.
#[allow(clippy::too_many_arguments)]
pub fn apply_effect_stack_with_raw_source(
    frame: &mut ImageFrame,
    stack: &[EffectLayer],
    frame_index: u32,
    total_frames: u32,
    grid_scale: u32,
    spatial_scale: f32,
    video_ctx: Option<&VideoFrameContext<'_>>,
    raw_source: Option<&ImageFrame>,
) {
    apply_effect_stack_with_sources(
        frame,
        stack,
        frame_index,
        total_frames,
        grid_scale,
        spatial_scale,
        video_ctx,
        raw_source,
        None,
    );
}

/// Runs all enabled post-processing layers with explicit `raw_source` and optional coordinate-aligned
/// `prev_source_override` (used when camera motion or procedural generators are active).
#[allow(clippy::too_many_arguments)]
pub fn apply_effect_stack_with_sources(
    frame: &mut ImageFrame,
    stack: &[EffectLayer],
    frame_index: u32,
    total_frames: u32,
    grid_scale: u32,
    spatial_scale: f32,
    video_ctx: Option<&VideoFrameContext<'_>>,
    raw_source: Option<&ImageFrame>,
    prev_source_override: Option<&ImageFrame>,
) {
    apply_effect_stack_with_sources_profiled(
        frame,
        stack,
        frame_index,
        total_frames,
        grid_scale,
        spatial_scale,
        video_ctx,
        raw_source,
        prev_source_override,
        None,
    );
}

pub fn apply_effect_stack_with_sources_profiled(
    frame: &mut ImageFrame,
    stack: &[EffectLayer],
    frame_index: u32,
    total_frames: u32,
    grid_scale: u32,
    spatial_scale: f32,
    video_ctx: Option<&VideoFrameContext<'_>>,
    raw_source: Option<&ImageFrame>,
    prev_source_override: Option<&ImageFrame>,
    profile_out: Option<&mut Vec<EffectStageProfile>>,
) {
    apply_effect_stack_with_palette_profiled(
        frame,
        stack,
        frame_index,
        total_frames,
        grid_scale,
        spatial_scale,
        video_ctx,
        raw_source,
        prev_source_override,
        &[],
        profile_out,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn apply_effect_stack_with_palette_profiled(
    frame: &mut ImageFrame,
    stack: &[EffectLayer],
    frame_index: u32,
    total_frames: u32,
    grid_scale: u32,
    spatial_scale: f32,
    video_ctx: Option<&VideoFrameContext<'_>>,
    raw_source: Option<&ImageFrame>,
    prev_source_override: Option<&ImageFrame>,
    palette_ramp: &[[u8; 3]],
    mut profile_out: Option<&mut Vec<EffectStageProfile>>,
) {
    if stack.is_empty() {
        return;
    }
    let prev_source = prev_source_override.or_else(|| {
        video_ctx.and_then(|ctx| {
            if !ctx.video_frames.is_empty() && frame_index > 0 {
                let last = ctx.video_frames.len() - 1;
                let prev_idx = (frame_index.saturating_sub(1) as usize).min(last);
                Some(&ctx.video_frames[prev_idx])
            } else {
                None
            }
        })
    });
    let s = spatial_scale.max(0.05);
    let gpu_enabled = crate::gpu_bridge::should_use_gpu_for_size(frame.width, frame.height);
    let segments = crate::gpu_bridge::plan_hybrid_effect_stack(
        stack,
        gpu_enabled,
        crate::gpu_bridge::effect_supports_gpu,
    );

    for seg in segments {
        let fallback_indices: Vec<usize> = match seg {
            crate::gpu_bridge::StackSegment::GpuRun(indices) => {
                #[cfg(feature = "gpu")]
                {
                    let seg_start = profile_out.as_ref().map(|_| Instant::now());
                    match crate::gpu_bridge::run_gpu_effect_segment(
                        frame,
                        stack,
                        &indices,
                        frame_index,
                        total_frames,
                        s,
                        video_ctx,
                        palette_ramp,
                    ) {
                        Ok(()) => {
                            if let (Some(out), Some(t0)) = (profile_out.as_deref_mut(), seg_start) {
                                let total_ms = t0.elapsed().as_secs_f64() * 1000.0;
                                let per_layer = total_ms / (indices.len().max(1) as f64);
                                for &li in &indices {
                                    out.push(EffectStageProfile {
                                        layer_index: li,
                                        effect: effect_params_kind(&stack[li].params).to_string(),
                                        backend: "gpu".to_string(),
                                        elapsed_ms: per_layer,
                                    });
                                }
                            }
                            continue;
                        }
                        Err(_) => indices,
                    }
                }
                #[cfg(not(feature = "gpu"))]
                {
                    indices
                }
            }
            crate::gpu_bridge::StackSegment::CpuLayer(li) => vec![li],
        };

        for layer_index in fallback_indices {
            let layer = &stack[layer_index];
            let layer_mix = layer.mix.clamp(0.0, 1.0);
            let layer_start = profile_out.as_ref().map(|_| Instant::now());
            let before = if layer_mix < 0.999 {
                Some(frame.rgba.clone())
            } else {
                None
            };
        match &layer.params {
            EffectParams::EpsilonGlow {
                threshold,
                intensity,
                radius,
                soft_knee,
                tint,
            } => apply_epsilon_glow(frame, *threshold, *intensity, *radius, *soft_knee, *tint, s),
            EffectParams::ChromaticAberration {
                offset_x,
                offset_y,
                radial,
                mix,
            } => apply_chromatic_aberration(frame, *offset_x, *offset_y, *radial, *mix, s),
            EffectParams::JpegGlitch {
                amount,
                corrupt,
                chroma_bleed,
            } => apply_jpeg_glitch(frame, *amount, *corrupt, *chroma_bleed, s),
            EffectParams::Blur { radius, mix } => apply_blur(frame, *radius, *mix, s),
            EffectParams::Sharpen { amount, radius } => apply_sharpen(frame, *amount, *radius, s),
            EffectParams::Tint {
                color,
                opacity,
                blend,
            } => apply_tint(frame, *color, *opacity, *blend),
            EffectParams::Lick {
                strength,
                length,
                angle,
            } => apply_lick(frame, *strength, *length, *angle, s),
            EffectParams::StressRelief {
                strength,
                scale,
                grain,
            } => apply_stress_relief(frame, *strength, *scale, *grain, s),
            EffectParams::PixelDisintegrate {
                amount,
                distance,
                angle,
                turbulence,
                threshold,
                speed,
                step_frames,
            } => apply_pixel_disintegrate(
                frame,
                grid_scale,
                frame_index,
                *amount,
                *distance,
                *angle,
                *turbulence,
                *threshold,
                *speed,
                *step_frames,
                s,
            ),
            EffectParams::CoronaPulse {
                intensity,
                radius,
                threshold,
                rings,
                speed,
                tint,
            } => apply_corona_pulse(
                frame,
                frame_index,
                total_frames,
                *intensity,
                *radius,
                *threshold,
                *rings,
                *speed,
                *tint,
                s,
            ),
            EffectParams::ScanlineMelt {
                amount,
                wavelength,
                speed,
                scan_glow,
                chroma_split,
                step_frames,
            } => apply_scanline_melt(
                frame,
                grid_scale,
                frame_index,
                total_frames,
                *amount,
                *wavelength,
                *speed,
                *scan_glow,
                *chroma_split,
                *step_frames,
                s,
            ),
            EffectParams::EchoTrail {
                amount,
                distance,
                angle,
                taps,
                speed,
                chroma_shift,
            } => apply_echo_trail(
                frame,
                frame_index,
                total_frames,
                *amount,
                *distance,
                *angle,
                *taps,
                *speed,
                *chroma_shift,
                s,
            ),
            EffectParams::AsciiOverlay {
                charset_id,
                cell_size,
                opacity,
                min_lum,
                max_lum,
                speed,
                tint,
            } => apply_ascii_overlay(
                frame,
                frame_index,
                total_frames,
                charset_id,
                *cell_size,
                *opacity,
                *min_lum,
                *max_lum,
                *speed,
                *tint,
                s,
            ),
            EffectParams::InkBleed {
                strength,
                spread,
                roughness,
                threshold,
                pooling,
                boil,
                step_frames,
            } => apply_ink_bleed(
                frame,
                frame_index,
                total_frames,
                *strength,
                *spread,
                *roughness,
                *threshold,
                *pooling,
                *boil,
                *step_frames,
                s,
            ),
            EffectParams::Copyscan {
                contrast,
                toner_noise,
                streaks,
                vignette,
                speckle,
                flicker,
                step_frames,
            } => apply_copyscan(
                frame,
                frame_index,
                total_frames,
                *contrast,
                *toner_noise,
                *streaks,
                *vignette,
                *speckle,
                *flicker,
                *step_frames,
                s,
            ),
            EffectParams::NtscVhs {
                chroma_bleed,
                luma_ring,
                dot_crawl,
                tape_jitter,
                head_switch,
                snow,
                crt_curve,
                step_frames,
                carrier_comets,
            } => apply_ntsc_vhs(
                frame,
                frame_index,
                total_frames,
                *chroma_bleed,
                *luma_ring,
                *dot_crawl,
                *tape_jitter,
                *head_switch,
                *snow,
                *crt_curve,
                *step_frames,
                *carrier_comets,
                s,
            ),
            EffectParams::BlobTrack {
                threshold,
                min_area,
                max_blobs,
                show_boxes,
                show_labels,
                connect_lines,
                color,
                opacity,
                detect_mode,
                hud_profile,
                box_style,
                fill_mode,
                use_raw_source,
                target_color,
                custom_labels,
                geo_lat,
                geo_lon,
                accent_color,
            } => crate::hud::apply_blob_track_hud(
                frame,
                &crate::hud::HudRenderParams {
                    threshold: *threshold,
                    min_area: *min_area,
                    max_blobs: *max_blobs,
                    show_boxes: *show_boxes,
                    show_labels: *show_labels,
                    connect_lines: *connect_lines,
                    color: *color,
                    opacity: *opacity,
                    detect_mode: *detect_mode,
                    hud_profile: *hud_profile,
                    box_style: *box_style,
                    fill_mode: *fill_mode,
                    use_raw_source: *use_raw_source,
                    target_color: *target_color,
                    custom_labels,
                    geo_lat: *geo_lat,
                    geo_lon: *geo_lon,
                    accent_color: *accent_color,
                    frame_index,
                    total_frames,
                    scale: s,
                    raw_source,
                    prev_source,
                },
            ),
            EffectParams::Displacement {
                mode,
                strength,
                scale,
                angle,
                speed,
                refract_chroma,
            } => apply_displacement(
                frame,
                frame_index,
                total_frames,
                *mode,
                *strength,
                *scale,
                *angle,
                *speed,
                *refract_chroma,
                s,
            ),
            EffectParams::Thermal {
                palette,
                shift,
                contrast,
                contours,
                mix,
                preserve_black,
            } => apply_thermal(
                frame,
                *palette,
                *shift,
                *contrast,
                *contours,
                *mix,
                *preserve_black,
            ),
            EffectParams::LowPoly {
                cell_size,
                jitter,
                edge_weight,
                wireframe,
                wire_color,
                mix,
            } => apply_low_poly(
                frame,
                *cell_size,
                *jitter,
                *edge_weight,
                *wireframe,
                *wire_color,
                *mix,
                s,
            ),
            EffectParams::PixelSort {
                axis,
                sort_by,
                low_threshold,
                high_threshold,
                reverse,
                span_break,
                drift_speed,
                mix,
            } => apply_pixel_sort(
                frame,
                frame_index,
                total_frames,
                *axis,
                *sort_by,
                *low_threshold,
                *high_threshold,
                *reverse,
                *span_break,
                *drift_speed,
                *mix,
                s,
            ),
            EffectParams::SlitScan {
                mode,
                time_depth,
                frequency,
                speed,
                mix,
            } => apply_slit_scan(
                frame,
                frame_index,
                total_frames,
                *mode,
                *time_depth,
                *frequency,
                *speed,
                *mix,
                video_ctx,
            ),
            EffectParams::Datamosh {
                amount,
                block_size,
                decay,
                refresh_interval,
                chroma_smear,
            } => apply_datamosh(
                frame,
                frame_index,
                total_frames,
                *amount,
                *block_size,
                *decay,
                *refresh_interval,
                *chroma_smear,
                video_ctx,
                s,
            ),
            EffectParams::FeedbackLoop {
                decay,
                zoom,
                rotation,
                hue_drift,
                blend,
            } => apply_feedback_loop(
                frame,
                frame_index,
                total_frames,
                *decay,
                *zoom,
                *rotation,
                *hue_drift,
                *blend,
                video_ctx,
            ),
            EffectParams::Letterpress {
                impression,
                meniscus,
                paper_tooth,
                dry_halo,
                light_angle,
            } => crate::print_fx::apply_letterpress(
                frame,
                *impression,
                *meniscus,
                *paper_tooth,
                *dry_halo,
                *light_angle,
                s,
            ),
            EffectParams::PigmentPool {
                edge_gather,
                bloom_amount,
                granulation,
                scale,
                seed,
            } => crate::print_fx::apply_pigment_pool(
                frame,
                *edge_gather,
                *bloom_amount,
                *granulation,
                *scale,
                *seed,
                s,
            ),
            EffectParams::GraphiteDryBrush {
                mode,
                tooth_scale,
                pressure,
                angle,
                bristle_skip,
            } => crate::print_fx::apply_graphite_dry_brush(
                frame,
                *mode,
                *tooth_scale,
                *pressure,
                *angle,
                *bristle_skip,
                s,
            ),
            EffectParams::PaperFoldEdge {
                fold_layout,
                crease_depth,
                deckle_edge,
                fiber_spread,
                light_angle,
            } => crate::print_fx::apply_paper_fold_edge(
                frame,
                *fold_layout,
                *crease_depth,
                *deckle_edge,
                *fiber_spread,
                *light_angle,
                s,
            ),
            EffectParams::ScuffScratches {
                density,
                depth,
                angle,
                curvature,
                burr_sheen,
                seed,
            } => crate::wear_optics_fx::apply_scuff_scratches(
                frame,
                *density,
                *depth,
                *angle,
                *curvature,
                *burr_sheen,
                *seed,
                s,
            ),
            EffectParams::PrintWear {
                mode,
                amount,
                scale,
                warmth,
                seed,
            } => crate::wear_optics_fx::apply_print_wear(
                frame,
                *mode,
                *amount,
                *scale,
                *warmth,
                *seed,
                s,
            ),
            EffectParams::Lenticular {
                mode,
                pitch,
                refraction,
                angle,
                sheen,
            } => crate::wear_optics_fx::apply_lenticular(
                frame,
                *mode,
                *pitch,
                *refraction,
                *angle,
                *sheen,
                (frame_index % total_frames.max(1)) as f32 / total_frames.max(1) as f32,
                s,
            ),
            EffectParams::Diffraction {
                mode,
                pitch,
                intensity,
                angle,
                phase,
                speed,
            } => crate::wear_optics_fx::apply_diffraction(
                frame,
                *mode,
                *pitch,
                *intensity,
                *angle,
                *phase,
                *speed,
                frame_index,
                total_frames,
                s,
            ),
            EffectParams::CalciteSplit {
                separation,
                angle,
                balance,
                dispersion,
            } => crate::wear_optics_fx::apply_calcite_split(
                frame,
                *separation,
                *angle,
                *balance,
                *dispersion,
                s,
            ),
            EffectParams::FilmStock {
                stock,
                halation,
                grain,
                gate_weave,
                gate,
                shadow_tint,
                highlight_tint,
                split_balance,
                lut_cube,
                ..
            } => crate::cinema_fx::apply_film_stock(
                frame,
                *stock,
                *halation,
                *grain,
                *gate_weave,
                // When blending at partial mix < 1.0, apply the physical cinema gate ONCE after
                // wet/dry blending so feathered aperture edges are never double-darkened.
                if before.is_some() {
                    crate::types::FilmGateFormat::None
                } else {
                    *gate
                },
                *shadow_tint,
                *highlight_tint,
                *split_balance,
                lut_cube.as_deref(),
                frame_index,
                total_frames,
                s,
            ),
            EffectParams::AnamorphicLens {
                flare_intensity,
                flare_threshold,
                flare_tint,
                pro_mist,
                tilt_shift,
                focus_y,
                iris_open,
            } => crate::cinema_fx::apply_anamorphic_lens(
                frame,
                *flare_intensity,
                *flare_threshold,
                *flare_tint,
                *pro_mist,
                *tilt_shift,
                *focus_y,
                *iris_open,
                s,
            ),
            EffectParams::NoirAtmosphere {
                mode,
                intensity,
                scale,
                angle,
                warmth,
                speed,
                seed,
            } => crate::cinema_fx::apply_noir_atmosphere(
                frame,
                *mode,
                *intensity,
                *scale,
                *angle,
                *warmth,
                *speed,
                *seed,
                frame_index,
                total_frames,
                s,
            ),
            EffectParams::HeatFracture {
                mode,
                amount,
                scale,
                speed,
                seed,
            } => crate::cinema_fx::apply_heat_fracture(
                frame,
                *mode,
                *amount,
                *scale,
                *speed,
                *seed,
                frame_index,
                total_frames,
                s,
            ),
            EffectParams::DisplayOptics {
                mode,
                pitch,
                intensity,
                angle,
            } => crate::cinema_fx::apply_display_optics(
                frame,
                *mode,
                *pitch,
                *intensity,
                *angle,
                s,
            ),
            EffectParams::WaterCaustics {
                intensity,
                scale,
                chromatic,
                speed,
                seed,
            } => crate::surface_fx::apply_water_caustics(
                frame,
                *intensity,
                *scale,
                *chromatic,
                *speed,
                *seed,
                frame_index,
                total_frames,
                s,
            ),
            EffectParams::LiquidChrome {
                amount,
                scale,
                specular,
                tint,
                speed,
                seed,
            } => crate::surface_fx::apply_liquid_chrome(
                frame,
                *amount,
                *scale,
                *specular,
                *tint,
                *speed,
                *seed,
                frame_index,
                total_frames,
                s,
            ),
            EffectParams::TopographicIsolines {
                levels,
                line_width,
                elevation_warp,
                color,
                speed,
                mix,
            } => crate::surface_fx::apply_topographic_isolines(
                frame,
                *levels,
                *line_width,
                *elevation_warp,
                *color,
                *speed,
                *mix,
                frame_index,
                total_frames,
                s,
            ),
            EffectParams::DomainWarpedSmoke {
                density,
                scale,
                turbulence,
                tint,
                speed,
                seed,
            } => crate::surface_fx::apply_domain_warped_smoke(
                frame,
                *density,
                *scale,
                *turbulence,
                *tint,
                *speed,
                *seed,
                frame_index,
                total_frames,
            ),
            EffectParams::CrumpledPaper {
                depth,
                scale,
                light_angle,
                sheen,
                seed,
            } => crate::surface_fx::apply_crumpled_paper(
                frame,
                *depth,
                *scale,
                *light_angle,
                *sheen,
                *seed,
                s,
            ),
            EffectParams::DitheredPosterize {
                levels,
                dither_strength,
                contour_bias,
                mix,
            } => crate::surface_fx::apply_dithered_posterize(
                frame,
                *levels,
                *dither_strength,
                *contour_bias,
                *mix,
            ),
            EffectParams::ScanProcessor {
                axis,
                lines,
                elevation,
                tilt_x,
                tilt_y,
                line_width,
                beam_glow,
                occlusion,
                color_mode,
                bg_dim,
            } => crate::analog_synth_fx::apply_scan_processor(
                frame,
                *axis,
                *lines,
                *elevation,
                *tilt_x,
                *tilt_y,
                *line_width,
                *beam_glow,
                *occlusion,
                *color_mode,
                *bg_dim,
                palette_ramp,
                s,
            ),
            EffectParams::CrtMonitor {
                bulge,
                tilt_x,
                tilt_y,
                screen_size,
                phosphor,
                colour_fringe,
                scanline_count,
                roll_bar,
                roll_speed,
            } => crate::analog_synth_fx::apply_crt_monitor(
                frame,
                *bulge,
                *tilt_x,
                *tilt_y,
                *screen_size,
                *phosphor,
                *colour_fringe,
                *scanline_count,
                *roll_bar,
                *roll_speed,
                frame_index,
                total_frames,
            ),
            EffectParams::AnalogStudioChain {
                tube_light,
                tube_lag,
                delay_outline,
                colourizer,
                sync_palette,
                tape_copies,
                carrier_comets,
                tube_lines,
                refilm_exposure,
                lens_aperture,
            } => crate::analog_synth_fx::apply_analog_studio_chain(
                frame,
                *tube_light,
                *tube_lag,
                *delay_outline,
                *colourizer,
                *sync_palette,
                *tape_copies,
                *carrier_comets,
                *tube_lines,
                *refilm_exposure,
                *lens_aperture,
                frame_index,
                total_frames,
                palette_ramp,
                video_ctx,
                s,
            ),
            EffectParams::SignalFaults {
                mode,
                amount,
                scale,
                angle,
                speed,
                seed,
            } => crate::analog_synth_fx::apply_signal_faults(
                frame,
                *mode,
                *amount,
                *scale,
                *angle,
                *speed,
                *seed,
                frame_index,
                total_frames,
                s,
            ),
            // EngineLayer tracks are orchestrated directly by pipeline.rs (with access to
            // pre-adjusted original source + full primary engines + CompositorBlend/Mask).
            EffectParams::EngineLayer { .. } => {}
            EffectParams::DarkroomPrint {
                process,
                exposure,
                contrast,
                chemistry,
                paper_tooth,
                warmth,
                seed,
            } => crate::darkroom_photo_fx::apply_darkroom_print(
                frame,
                *process,
                *exposure,
                *contrast,
                *chemistry,
                *paper_tooth,
                *warmth,
                *seed,
                s,
            ),
            EffectParams::Vignette {
                amount,
                midpoint,
                roundness,
                feather,
                color,
            } => crate::darkroom_photo_fx::apply_vignette(
                frame, *amount, *midpoint, *roundness, *feather, *color,
            ),
            EffectParams::LensDistortion {
                strength,
                fisheye,
                zoom,
                chromatic,
            } => crate::darkroom_photo_fx::apply_lens_distortion(
                frame, *strength, *fisheye, *zoom, *chromatic,
            ),
            EffectParams::MotionBlur {
                mode,
                amount,
                angle,
                center_x,
                center_y,
                samples,
            } => crate::darkroom_photo_fx::apply_motion_blur(
                frame, *mode, *amount, *angle, *center_x, *center_y, *samples, s,
            ),
            EffectParams::SelectiveColor {
                target_color,
                tolerance,
                softness,
                desaturate_bg,
                boost_target,
                invert,
            } => crate::darkroom_photo_fx::apply_selective_color(
                frame,
                *target_color,
                *tolerance,
                *softness,
                *desaturate_bg,
                *boost_target,
                *invert,
            ),
            EffectParams::OilSlick {
                thickness,
                swirl,
                scale,
                iridescence,
                edge_flow,
                wet_contrast,
                speed,
                seed,
            } => crate::oil_slick_fx::apply_oil_slick(
                frame,
                frame_index,
                total_frames,
                *thickness,
                *swirl,
                *scale,
                *iridescence,
                *edge_flow,
                *wet_contrast,
                *speed,
                *seed,
                s,
            ),
            EffectParams::Lichtenberg {
                style,
                layout,
                branching,
                thickness,
                growth,
                image_guide,
                glow,
                speed,
                color,
                seed,
            } => crate::lichtenberg::apply_lichtenberg_fx(
                frame,
                frame_index,
                total_frames,
                *style,
                *layout,
                *branching,
                *thickness,
                *growth,
                *image_guide,
                *glow,
                *speed,
                *color,
                *seed,
                s,
            ),
        }
        if let Some(orig) = before {
            let inv = 1.0 - layer_mix;
            frame
                .rgba
                .par_iter_mut()
                .zip(orig.par_iter())
                .for_each(|(dst, src)| {
                    *dst = ((*src as f32) * inv + (*dst as f32) * layer_mix)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                });
            // Physical cinema aperture gates / sprocket mattes always mask cleanly even when
            // the FilmStock grade itself is blended at mix < 1.0.
            if let EffectParams::FilmStock { gate, .. } = &layer.params {
                if *gate != crate::types::FilmGateFormat::None {
                    crate::cinema_fx::apply_film_gate(frame, *gate);
                }
            }
        }
        if let (Some(out), Some(t0)) = (profile_out.as_deref_mut(), layer_start) {
            out.push(EffectStageProfile {
                layer_index,
                effect: effect_params_kind(&layer.params).to_string(),
                backend: "cpu".to_string(),
                elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
            });
        }
        }
    }
}

#[inline]
fn to_float_rgb(frame: &ImageFrame) -> Vec<[f32; 3]> {
    frame
        .rgba
        .par_chunks_exact(4)
        .map(|px| [px[0] as f32 / 255.0, px[1] as f32 / 255.0, px[2] as f32 / 255.0])
        .collect()
}

#[inline]
fn write_float_rgb(frame: &mut ImageFrame, rgb: &[[f32; 3]]) {
    frame
        .rgba
        .par_chunks_exact_mut(4)
        .zip(rgb.par_iter())
        .for_each(|(dst, src)| {
            dst[0] = (src[0].clamp(0.0, 1.0) * 255.0).round() as u8;
            dst[1] = (src[1].clamp(0.0, 1.0) * 255.0).round() as u8;
            dst[2] = (src[2].clamp(0.0, 1.0) * 255.0).round() as u8;
        });
}

/// Fast separable box blur into pre-allocated scratch buffers (O(N) independent of radius,
/// cache-friendly row-major vertical pass with O(W) scratch instead of per-column Vec allocations).
fn separable_blur_rgb_into(
    src: &[[f32; 3]],
    tmp: &mut [[f32; 3]],
    dst: &mut [[f32; 3]],
    w: usize,
    h: usize,
    radius: usize,
) {
    if radius == 0 || w == 0 || h == 0 {
        dst.copy_from_slice(src);
        return;
    }
    let r = radius.min(w.max(h));
    let win = (2 * r + 1) as f64;

    // Horizontal pass with sliding window (f64 accumulators avoid negative float drift)
    tmp.par_chunks_exact_mut(w)
        .enumerate()
        .for_each(|(y, out_row)| {
            let row = &src[y * w..(y + 1) * w];
            let mut acc = [0.0f64; 3];
            for i in -(r as isize)..=(r as isize) {
                let x = i.clamp(0, (w - 1) as isize) as usize;
                acc[0] += row[x][0] as f64;
                acc[1] += row[x][1] as f64;
                acc[2] += row[x][2] as f64;
            }
            for x in 0..w {
                out_row[x] = [
                    (acc[0] / win).max(0.0) as f32,
                    (acc[1] / win).max(0.0) as f32,
                    (acc[2] / win).max(0.0) as f32,
                ];
                let remove_x = (x as isize - r as isize).clamp(0, (w - 1) as isize) as usize;
                let add_x = (x as isize + r as isize + 1).clamp(0, (w - 1) as isize) as usize;
                acc[0] += row[add_x][0] as f64 - row[remove_x][0] as f64;
                acc[1] += row[add_x][1] as f64 - row[remove_x][1] as f64;
                acc[2] += row[add_x][2] as f64 - row[remove_x][2] as f64;
            }
        });

    // Vertical pass in cache-friendly row-major order using a single O(w) accumulator row
    let mut acc = vec![[0.0f64; 3]; w];
    for i in -(r as isize)..=(r as isize) {
        let y = i.clamp(0, (h - 1) as isize) as usize;
        let row = &tmp[y * w..(y + 1) * w];
        for (a, p) in acc.iter_mut().zip(row.iter()) {
            a[0] += p[0] as f64;
            a[1] += p[1] as f64;
            a[2] += p[2] as f64;
        }
    }
    let inv_win = 1.0 / win;
    for y in 0..h {
        let out_row = &mut dst[y * w..(y + 1) * w];
        for (o, a) in out_row.iter_mut().zip(acc.iter()) {
            *o = [
                (a[0] * inv_win).max(0.0) as f32,
                (a[1] * inv_win).max(0.0) as f32,
                (a[2] * inv_win).max(0.0) as f32,
            ];
        }
        let remove_y = (y as isize - r as isize).clamp(0, (h - 1) as isize) as usize;
        let add_y = (y as isize + r as isize + 1).clamp(0, (h - 1) as isize) as usize;
        let rem_row = &tmp[remove_y * w..(remove_y + 1) * w];
        let add_row = &tmp[add_y * w..(add_y + 1) * w];
        for ((a, p_add), p_rem) in acc.iter_mut().zip(add_row.iter()).zip(rem_row.iter()) {
            a[0] += p_add[0] as f64 - p_rem[0] as f64;
            a[1] += p_add[1] as f64 - p_rem[1] as f64;
            a[2] += p_add[2] as f64 - p_rem[2] as f64;
        }
    }
}

fn separable_blur_rgb(src: &[[f32; 3]], w: usize, h: usize, radius: usize) -> Vec<[f32; 3]> {
    if radius == 0 || w == 0 || h == 0 {
        return src.to_vec();
    }
    let mut tmp = vec![[0.0f32; 3]; w * h];
    let mut dst = vec![[0.0f32; 3]; w * h];
    separable_blur_rgb_into(src, &mut tmp, &mut dst, w, h, radius);
    dst
}

fn gaussian_approx_rgb(src: &[[f32; 3]], w: usize, h: usize, radius: f32) -> Vec<[f32; 3]> {
    let r = (radius.clamp(0.5, 256.0) * 0.55).round() as usize;
    if r == 0 || w == 0 || h == 0 {
        return src.to_vec();
    }
    let mut tmp = vec![[0.0f32; 3]; w * h];
    let mut pass1 = vec![[0.0f32; 3]; w * h];
    separable_blur_rgb_into(src, &mut tmp, &mut pass1, w, h, r);
    let mut pass2 = vec![[0.0f32; 3]; w * h];
    separable_blur_rgb_into(&pass1, &mut tmp, &mut pass2, w, h, (r / 2).max(1));
    pass2
}

fn downsample_2x(src: &[[f32; 3]], w: usize, h: usize) -> (Vec<[f32; 3]>, usize, usize) {
    let nw = (w / 2).max(1);
    let nh = (h / 2).max(1);
    let out: Vec<[f32; 3]> = (0..nh)
        .into_par_iter()
        .flat_map_iter(|y| {
            let y0 = (y * 2).min(h - 1);
            let y1 = (y0 + 1).min(h - 1);
            (0..nw).map(move |x| {
                let x0 = (x * 2).min(w - 1);
                let x1 = (x0 + 1).min(w - 1);
                let a = src[y0 * w + x0];
                let b = src[y0 * w + x1];
                let c = src[y1 * w + x0];
                let d = src[y1 * w + x1];
                [
                    (a[0] + b[0] + c[0] + d[0]) * 0.25,
                    (a[1] + b[1] + c[1] + d[1]) * 0.25,
                    (a[2] + b[2] + c[2] + d[2]) * 0.25,
                ]
            })
        })
        .collect();
    (out, nw, nh)
}

#[inline]
fn sample_bilinear(src: &[[f32; 3]], w: usize, h: usize, fx: f32, fy: f32) -> [f32; 3] {
    let x = fx.clamp(0.0, (w - 1) as f32);
    let y = fy.clamp(0.0, (h - 1) as f32);
    let x0 = x.floor() as usize;
    let y0 = y.floor() as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = x - x0 as f32;
    let ty = y - y0 as f32;

    let a = src[y0 * w + x0];
    let b = src[y0 * w + x1];
    let c = src[y1 * w + x0];
    let d = src[y1 * w + x1];

    let mut out = [0.0f32; 3];
    for ch in 0..3 {
        let top = a[ch] * (1.0 - tx) + b[ch] * tx;
        let bot = c[ch] * (1.0 - tx) + d[ch] * tx;
        out[ch] = top * (1.0 - ty) + bot * ty;
    }
    out
}

/// 1. Epsilon Glow:
/// Luminance-isolated multi-octave bloom tailored for dithered pixels.
fn apply_epsilon_glow(
    frame: &mut ImageFrame,
    threshold: f32,
    intensity: f32,
    radius: f32,
    soft_knee: f32,
    tint: Option<[u8; 3]>,
    s: f32,
) {
    let w = frame.width as usize;
    let h = frame.height as usize;
    let gain = intensity.clamp(0.0, 3.0);
    if gain <= 1e-4 {
        return;
    }
    let thresh = threshold.clamp(0.0, 1.0);
    let knee = soft_knee.clamp(0.005, 0.5);
    let rad = (radius.clamp(1.0, 64.0) * s).clamp(1.0, 256.0);
    let base = to_float_rgb(frame);

    let tint_rgb = tint.map(|c| [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0]);

    // Extract luminance-isolated emitter pixels
    let emitter: Vec<[f32; 3]> = base
        .par_iter()
        .map(|&p| {
            let lum = luminance(p[0], p[1], p[2]);
            let t = ((lum - (thresh - knee)) / (2.0 * knee)).clamp(0.0, 1.0);
            let mask = t * t * (3.0 - 2.0 * t); // smoothstep
            if mask <= 1e-4 {
                [0.0, 0.0, 0.0]
            } else if let Some(tr) = tint_rgb {
                [tr[0] * mask * lum, tr[1] * mask * lum, tr[2] * mask * lum]
            } else {
                [p[0] * mask, p[1] * mask, p[2] * mask]
            }
        })
        .collect();

    // 3-octave bloom pyramid (tight core + medium halo + wide atmospheric falloff)
    let r1 = (rad * 0.28).round().max(1.0) as usize;
    let oct1 = separable_blur_rgb(&emitter, w, h, r1);

    let (d1, w1, h1) = downsample_2x(&emitter, w, h);
    let r2 = (rad * 0.45).round().max(1.0) as usize;
    let oct2 = separable_blur_rgb(&d1, w1, h1, r2);

    let (d2, w2, h2) = downsample_2x(&oct2, w1, h1);
    let r3 = (rad * 0.65).round().max(1.0) as usize;
    let oct3 = separable_blur_rgb(&d2, w2, h2, r3);

    let out: Vec<[f32; 3]> = (0..h)
        .into_par_iter()
        .flat_map_iter(|y| {
            let fy1 = (y as f32 / h as f32) * (h1 as f32 - 1.0).max(0.0);
            let fy2 = (y as f32 / h as f32) * (h2 as f32 - 1.0).max(0.0);
            let oct1_ref = oct1.as_slice();
            let oct2_ref = oct2.as_slice();
            let oct3_ref = oct3.as_slice();
            let base_ref = base.as_slice();
            (0..w).map(move |x| {
                let fx1 = (x as f32 / w as f32) * (w1 as f32 - 1.0).max(0.0);
                let fx2 = (x as f32 / w as f32) * (w2 as f32 - 1.0).max(0.0);
                let b1 = oct1_ref[y * w + x];
                let b2 = sample_bilinear(oct2_ref, w1, h1, fx1, fy1);
                let b3 = sample_bilinear(oct3_ref, w2, h2, fx2, fy2);
                let src = base_ref[y * w + x];

                let mut res = [0.0f32; 3];
                for ch in 0..3 {
                    let glow = (b1[ch] * 0.45 + b2[ch] * 0.35 + b3[ch] * 0.30) * gain;
                    // Soft screen-additive hybrid prevents harsh clipping while staying luminous
                    let added = src[ch] + glow * (1.0 - src[ch] * 0.35);
                    res[ch] = added.clamp(0.0, 1.0);
                }
                res
            })
        })
        .collect();

    write_float_rgb(frame, &out);
}

/// 2. Chromatic Aberration:
/// Directional + radial RGB channel separation.
fn apply_chromatic_aberration(
    frame: &mut ImageFrame,
    offset_x: f32,
    offset_y: f32,
    radial: f32,
    mix: f32,
    s: f32,
) {
    let w = frame.width as usize;
    let h = frame.height as usize;
    let m = mix.clamp(0.0, 1.0);
    if m <= 1e-4 {
        return;
    }
    let base = to_float_rgb(frame);
    let base_ref = base.as_slice();
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let ox = offset_x * s;
    let oy = offset_y * s;
    let rad_scale = radial.clamp(0.0, 1.0) * 18.0 * s;

    let out: Vec<[f32; 3]> = (0..h)
        .into_par_iter()
        .flat_map_iter(|y| {
            let yf = y as f32;
            let dy_n = (yf - cy) / cy.max(1.0);
            (0..w).map(move |x| {
                let xf = x as f32;
                let dx_n = (xf - cx) / cx.max(1.0);
                let sx = ox + dx_n * rad_scale;
                let sy = oy + dy_n * rad_scale;

                let r = sample_bilinear(base_ref, w, h, xf + sx, yf + sy)[0];
                let g = base_ref[y * w + x][1];
                let b = sample_bilinear(base_ref, w, h, xf - sx, yf - sy)[2];
                let orig = base_ref[y * w + x];

                [
                    orig[0] * (1.0 - m) + r * m,
                    orig[1] * (1.0 - m) + g * m,
                    orig[2] * (1.0 - m) + b * m,
                ]
            })
        })
        .collect();

    write_float_rgb(frame, &out);
}

#[inline]
fn hash_u32(mut x: u32) -> f32 {
    x = (x ^ 61) ^ (x >> 16);
    x = x.wrapping_add(x << 3);
    x ^= x >> 4;
    x = x.wrapping_mul(0x27d4eb2d);
    x ^= x >> 15;
    (x & 0xFFFF) as f32 / 65535.0
}

/// 3. JPEG Glitch:
/// Deterministic 8×8 macroblock YCbCr quantization, 4:2:0 chroma block smear,
/// and corrupted block shifts simulating heavily degraded JPEG artifacts.
fn apply_jpeg_glitch(
    frame: &mut ImageFrame,
    amount: f32,
    corrupt: f32,
    chroma_bleed: f32,
    s: f32,
) {
    let w = frame.width as usize;
    let h = frame.height as usize;
    let amt = amount.clamp(0.0, 1.0);
    let cor = corrupt.clamp(0.0, 1.0);
    let bleed = chroma_bleed.clamp(0.0, 1.0);
    if amt <= 1e-4 && cor <= 1e-4 && bleed <= 1e-4 {
        return;
    }

    let base = to_float_rgb(frame);
    let block = (8.0 * s).round().clamp(4.0, 64.0) as usize;
    let block_den = (block - 1).max(1) as f32;
    let bw = w.div_ceil(block);
    let bh = h.div_ceil(block);

    // Precompute block-averaged YCbCr + horizontal/vertical block gradients
    let mut blk_y = vec![0.0f32; bw * bh];
    let mut blk_cb = vec![0.0f32; bw * bh];
    let mut blk_cr = vec![0.0f32; bw * bh];

    for by in 0..bh {
        for bx in 0..bw {
            let x0 = bx * block;
            let y0 = by * block;
            let x1 = (x0 + block).min(w);
            let y1 = (y0 + block).min(h);
            let mut sy = 0.0;
            let mut scb = 0.0;
            let mut scr = 0.0;
            let mut n = 0.0;
            for y in y0..y1 {
                for x in x0..x1 {
                    let p = base[y * w + x];
                    let yv = 0.299 * p[0] + 0.587 * p[1] + 0.114 * p[2];
                    let cb = -0.168736 * p[0] - 0.331264 * p[1] + 0.5 * p[2];
                    let cr = 0.5 * p[0] - 0.418688 * p[1] - 0.081312 * p[2];
                    sy += yv;
                    scb += cb;
                    scr += cr;
                    n += 1.0;
                }
            }
            let bi = by * bw + bx;
            blk_y[bi] = sy / n;
            blk_cb[bi] = scb / n;
            blk_cr[bi] = scr / n;
        }
    }

    let q_steps = (24.0 - amt * 20.0).clamp(3.0, 24.0);
    let c_steps = (14.0 - bleed * 11.0).clamp(2.0, 14.0);
    let base_ref = base.as_slice();
    let blk_y_ref = blk_y.as_slice();
    let blk_cb_ref = blk_cb.as_slice();
    let blk_cr_ref = blk_cr.as_slice();

    let out: Vec<[f32; 3]> = (0..h)
        .into_par_iter()
        .flat_map_iter(|y| {
            let by = y / block;
            (0..w).map(move |x| {
                let bx = x / block;
                let seed = ((bx as u32).wrapping_mul(73856093)) ^ ((by as u32).wrapping_mul(19349663));
                let r1 = hash_u32(seed);
                let r2 = hash_u32(seed.wrapping_add(41));

                // Corrupted macroblock shift / color-channel flip
                let (sx, sy, cor_cb, cor_cr) = if cor > 0.01 && r1 > (1.0 - cor * 0.34) {
                    let shift_x = ((r2 - 0.5) * 48.0 * cor * s).round() as i32;
                    let sx = (x as i32 + shift_x).clamp(0, (w - 1) as i32) as usize;
                    let chroma_jump = (hash_u32(seed ^ 0x5555) - 0.5) * 0.65 * cor;
                    (sx, y, chroma_jump, -chroma_jump * 0.8)
                } else {
                    (x, y, 0.0, 0.0)
                };

                let sbx = sx / block;
                let sby = sy / block;
                let bi = sby * bw + sbx;
                let p = base_ref[sy * w + sx];

                let y_orig = 0.299 * p[0] + 0.587 * p[1] + 0.114 * p[2];
                let cb_orig = -0.168736 * p[0] - 0.331264 * p[1] + 0.5 * p[2];
                let cr_orig = 0.5 * p[0] - 0.418688 * p[1] - 0.081312 * p[2];

                // Blend toward coarse macroblock DC + ringing quantization steps
                let lx = (sx % block) as f32 / block_den - 0.5;
                let ly = (sy % block) as f32 / block_den - 0.5;
                let ring = ((lx * std::f32::consts::PI * 3.0).cos() * (ly * std::f32::consts::PI * 3.0).cos())
                    * 0.06
                    * amt;

                let y_q = ((y_orig * (1.0 - amt * 0.45) + blk_y_ref[bi] * (amt * 0.45) + ring) * q_steps)
                    .round()
                    / q_steps;
                let cb_q = ((cb_orig * (1.0 - bleed * 0.85) + blk_cb_ref[bi] * (bleed * 0.85) + cor_cb)
                    * c_steps)
                    .round()
                    / c_steps;
                let cr_q = ((cr_orig * (1.0 - bleed * 0.85) + blk_cr_ref[bi] * (bleed * 0.85) + cor_cr)
                    * c_steps)
                    .round()
                    / c_steps;

                let r = (y_q + 1.402 * cr_q).clamp(0.0, 1.0);
                let g = (y_q - 0.344136 * cb_q - 0.714136 * cr_q).clamp(0.0, 1.0);
                let b = (y_q + 1.772 * cb_q).clamp(0.0, 1.0);
                [r, g, b]
            })
        })
        .collect();

    write_float_rgb(frame, &out);
}

/// 4. Blur:
fn apply_blur(frame: &mut ImageFrame, radius: f32, mix: f32, s: f32) {
    let m = mix.clamp(0.0, 1.0);
    if m <= 1e-4 || radius <= 0.1 {
        return;
    }
    let w = frame.width as usize;
    let h = frame.height as usize;
    let base = to_float_rgb(frame);
    let blurred = gaussian_approx_rgb(&base, w, h, (radius * s).clamp(0.5, 256.0));
    let out: Vec<[f32; 3]> = base
        .par_iter()
        .zip(blurred.par_iter())
        .map(|(a, b)| {
            [
                a[0] * (1.0 - m) + b[0] * m,
                a[1] * (1.0 - m) + b[1] * m,
                a[2] * (1.0 - m) + b[2] * m,
            ]
        })
        .collect();
    write_float_rgb(frame, &out);
}

/// 5. Sharpen (Unsharp Mask):
fn apply_sharpen(frame: &mut ImageFrame, amount: f32, radius: f32, s: f32) {
    let amt = amount.clamp(0.0, 3.0);
    if amt <= 1e-4 {
        return;
    }
    let w = frame.width as usize;
    let h = frame.height as usize;
    let base = to_float_rgb(frame);
    let blurred = gaussian_approx_rgb(&base, w, h, (radius.clamp(0.5, 12.0) * s).clamp(0.5, 96.0));
    let out: Vec<[f32; 3]> = base
        .par_iter()
        .zip(blurred.par_iter())
        .map(|(a, b)| {
            [
                (a[0] + (a[0] - b[0]) * amt).clamp(0.0, 1.0),
                (a[1] + (a[1] - b[1]) * amt).clamp(0.0, 1.0),
                (a[2] + (a[2] - b[2]) * amt).clamp(0.0, 1.0),
            ]
        })
        .collect();
    write_float_rgb(frame, &out);
}

/// 6. Tint / Color Wash:
fn apply_tint(frame: &mut ImageFrame, color: [u8; 3], opacity: f32, blend: TintBlendMode) {
    let op = opacity.clamp(0.0, 1.0);
    if op <= 1e-4 {
        return;
    }
    let tr = color[0] as f32 / 255.0;
    let tg = color[1] as f32 / 255.0;
    let tb = color[2] as f32 / 255.0;

    frame.rgba.par_chunks_exact_mut(4).for_each(|px| {
        let r = px[0] as f32 / 255.0;
        let g = px[1] as f32 / 255.0;
        let b = px[2] as f32 / 255.0;

        let (br, bg, bb) = match blend {
            TintBlendMode::Colorize => {
                let lum = luminance(r, g, b);
                (lum * tr * 1.4, lum * tg * 1.4, lum * tb * 1.4)
            }
            TintBlendMode::Multiply => (r * tr, g * tg, b * tb),
            TintBlendMode::Screen => (
                1.0 - (1.0 - r) * (1.0 - tr),
                1.0 - (1.0 - g) * (1.0 - tg),
                1.0 - (1.0 - b) * (1.0 - tb),
            ),
            TintBlendMode::Overlay => (
                overlay_ch(r, tr),
                overlay_ch(g, tg),
                overlay_ch(b, tb),
            ),
        };

        px[0] = ((r * (1.0 - op) + br.clamp(0.0, 1.0) * op) * 255.0).round() as u8;
        px[1] = ((g * (1.0 - op) + bg.clamp(0.0, 1.0) * op) * 255.0).round() as u8;
        px[2] = ((b * (1.0 - op) + bb.clamp(0.0, 1.0) * op) * 255.0).round() as u8;
    });
}

#[inline]
fn overlay_ch(base: f32, blend: f32) -> f32 {
    if base < 0.5 {
        2.0 * base * blend
    } else {
        1.0 - 2.0 * (1.0 - base) * (1.0 - blend)
    }
}

/// 7. Mixed Media — Lick (v6.6.6):
/// Painterly wet-brush directional smudge driven by local dither detail, giving dithered
/// palettes an organic oil/gouache mixed-media look.
fn apply_lick(frame: &mut ImageFrame, strength: f32, length: f32, angle: f32, s: f32) {
    let strn = strength.clamp(0.0, 1.0);
    if strn <= 1e-4 {
        return;
    }
    let w = frame.width as usize;
    let h = frame.height as usize;
    let base = to_float_rgb(frame);
    let base_ref = base.as_slice();
    let rad = angle.to_radians();
    let (sin_a, cos_a) = rad.sin_cos();
    let base_len = length.clamp(2.0, 40.0);
    let len = (base_len * s).clamp(2.0, 160.0);
    let taps = (base_len.round() as usize).clamp(3, 16);

    let out: Vec<[f32; 3]> = (0..h)
        .into_par_iter()
        .flat_map_iter(|y| {
            let yf = y as f32;
            (0..w).map(move |x| {
                let xf = x as f32;
                let center = base_ref[y * w + x];
                let center_lum = luminance(center[0], center[1], center[2]);
                // Organic brush bristle jitter perpendicular to stroke
                let bristle = (((xf / s) * sin_a - (yf / s) * cos_a) * 0.45).sin() * 1.6 * s;

                let mut acc = [0.0f32; 3];
                let mut w_sum = 0.0f32;
                for i in 0..taps {
                    let frac = i as f32 / (taps - 1).max(1) as f32;
                    let step = frac * len * (0.4 + 0.6 * strn);
                    let sx = xf - cos_a * step + sin_a * bristle * frac;
                    let sy = yf - sin_a * step - cos_a * bristle * frac;
                    let s = sample_bilinear(base_ref, w, h, sx, sy);
                    let s_lum = luminance(s[0], s[1], s[2]);
                    // Edge-aware painterly weight: prefers smearing similar tones while keeping bold edges
                    let tone_sim = (1.0 - (s_lum - center_lum).abs() * 1.4).clamp(0.15, 1.0);
                    let wt = (1.0 - frac * 0.65) * tone_sim;
                    acc[0] += s[0] * wt;
                    acc[1] += s[1] * wt;
                    acc[2] += s[2] * wt;
                    w_sum += wt;
                }
                let inv = 1.0 / w_sum.max(1e-5);
                let smeared = [acc[0] * inv, acc[1] * inv, acc[2] * inv];
                [
                    center[0] * (1.0 - strn) + smeared[0] * strn,
                    center[1] * (1.0 - strn) + smeared[1] * strn,
                    center[2] * (1.0 - strn) + smeared[2] * strn,
                ]
            })
        })
        .collect();

    write_float_rgb(frame, &out);
}

/// 8. Mixed Media — Stress Relief (v6.6.6):
/// Organic canvas/paper distress, micro-edge displacement wobble, and tactile print-wear fibers.
fn apply_stress_relief(frame: &mut ImageFrame, strength: f32, scale: f32, grain: f32, s: f32) {
    let strn = strength.clamp(0.0, 1.0);
    let gr = grain.clamp(0.0, 1.0);
    if strn <= 1e-4 && gr <= 1e-4 {
        return;
    }
    let w = frame.width as usize;
    let h = frame.height as usize;
    let base = to_float_rgb(frame);
    let base_ref = base.as_slice();
    let sc = (scale.clamp(1.0, 20.0) * s).clamp(1.0, 120.0);

    let out: Vec<[f32; 3]> = (0..h)
        .into_par_iter()
        .flat_map_iter(|y| {
            let yf = y as f32;
            let ny = (yf / s).floor() as u32;
            let ny2 = (yf / (2.0 * s)).floor() as u32;
            (0..w).map(move |x| {
                let xf = x as f32;
                let nx = (xf / s).floor() as u32;
                let nx2 = (xf / (2.0 * s)).floor() as u32;
                // Smooth low-frequency paper buckle warp
                let wx = ((yf / (sc * 3.5)).sin() + (xf / (sc * 6.0)).cos()) * 1.8 * strn * s;
                let wy = ((xf / (sc * 3.2)).cos() - (yf / (sc * 5.5)).sin()) * 1.8 * strn * s;
                let mut col = sample_bilinear(base_ref, w, h, xf + wx, yf + wy);

                // Tactile paper fiber & relief wear
                let n_fine = hash_u32(nx.wrapping_mul(374761393) ^ ny.wrapping_mul(668265263)) - 0.5;
                let fiber_x = (((xf / sc) + (yf / (sc * 2.5)).sin()).sin()) * 0.5;
                let fiber_y = (((yf / (sc * 1.4)) + (xf / (sc * 3.0)).cos()).cos()) * 0.5;
                let texture = (fiber_x * 0.5 + fiber_y * 0.5) * 0.14 * strn + n_fine * 0.22 * gr;

                // Subtle dry-ink paper flecks in darks
                let fleck_seed = hash_u32(nx2.wrapping_mul(1597334677) ^ ny2.wrapping_mul(2246822519));
                let wear = if fleck_seed > (1.0 - gr * 0.045) {
                    0.18 * gr
                } else {
                    0.0
                };

                col[0] = (col[0] + texture + wear).clamp(0.0, 1.0);
                col[1] = (col[1] + texture + wear * 0.96).clamp(0.0, 1.0);
                col[2] = (col[2] + texture + wear * 0.90).clamp(0.0, 1.0);
                col
            })
        })
        .collect();

    write_float_rgb(frame, &out);
}

#[inline]
fn hash_pixel_seed(x: u32, y: u32, salt: u32) -> f32 {
    let h = x
        .wrapping_mul(374761393)
        .wrapping_add(y.wrapping_mul(668265263))
        .wrapping_add(salt.wrapping_mul(1442695041));
    hash_u32(h)
}

/// 9. Animated Directional Pixel Disintegration:
/// Snaps to the active dither block grid (`grid_scale`) so bright edges shed crisp,
/// un-blurred palette-exact pixel sparks that drift along `angle` (270° = rising ash/embers),
/// scatter through a scrolling turbulence field, and thin out into the dark void.
/// `step_frames = 2` holds each step for 2 frames (12 fps retro boil at 24 fps).
#[allow(clippy::too_many_arguments)]
fn apply_pixel_disintegrate(
    frame: &mut ImageFrame,
    grid_scale: u32,
    frame_index: u32,
    amount: f32,
    distance: f32,
    angle: f32,
    turbulence: f32,
    threshold: f32,
    speed: f32,
    step_frames: u32,
    s: f32,
) {
    let amt = amount.clamp(0.0, 1.0);
    let dist_blocks = distance.clamp(1.0, 120.0);
    if amt <= 1e-4 || dist_blocks <= 0.5 {
        return;
    }

    let w = frame.width as usize;
    let h = frame.height as usize;
    if w == 0 || h == 0 {
        return;
    }

    let exact_int = (s - 1.0).abs() <= 1e-4;
    let cell = (grid_scale.clamp(1, 32)) as usize;
    let (gw, gh) = if exact_int {
        (w.div_ceil(cell), h.div_ceil(cell))
    } else {
        let cell_f = (cell as f32 * s).max(1.0);
        (
            canonical_grid_dim(frame.width, cell_f) as usize,
            canonical_grid_dim(frame.height, cell_f) as usize,
        )
    };
    if gw == 0 || gh == 0 {
        return;
    }

    // Sample the crisp block grid at each block's center pixel so quantized palette colors stay exact.
    let mut src_grid = vec![[0u8; 4]; gw * gh];
    let mut lum_grid = vec![0.0f32; gw * gh];
    for gy in 0..gh {
        let py = if exact_int {
            (gy * cell + cell / 2).min(h - 1)
        } else {
            ((gy * h + h / 2) / gh).min(h - 1)
        };
        for gx in 0..gw {
            let px = if exact_int {
                (gx * cell + cell / 2).min(w - 1)
            } else {
                ((gx * w + w / 2) / gw).min(w - 1)
            };
            let idx = (py * w + px) * 4;
            let rgba = [
                frame.rgba[idx],
                frame.rgba[idx + 1],
                frame.rgba[idx + 2],
                frame.rgba[idx + 3],
            ];
            let gi = gy * gw + gx;
            src_grid[gi] = rgba;
            lum_grid[gi] = luminance(
                rgba[0] as f32 / 255.0,
                rgba[1] as f32 / 255.0,
                rgba[2] as f32 / 255.0,
            );
        }
    }

    let rad = angle.to_radians();
    let dir_x = rad.cos();
    let dir_y = rad.sin();
    let perp_x = -dir_y;
    let perp_y = dir_x;

    let step_div = step_frames.clamp(1, 8);
    let step_t = (frame_index / step_div) as f32;
    let spd = speed.clamp(0.0, 4.0);
    let turb = turbulence.clamp(0.0, 1.0);
    let thresh = threshold.clamp(0.0, 0.98);

    // Output grid starts as a copy of the base quantized blocks.
    let mut out_grid = src_grid.clone();
    // Track dark background color (lowest-luminance block in frame) for authentic edge pitting/erosion.
    let mut dark_bg = [0u8, 0, 0, 255u8];
    let mut min_lum = f32::MAX;
    for (gi, &l) in lum_grid.iter().enumerate() {
        if l < min_lum {
            min_lum = l;
            dark_bg = src_grid[gi];
            if min_lum <= 0.01 {
                break;
            }
        }
    }

    // Priority buffer so fresher / brighter sparks compose cleanly over dark space without flickering randomly.
    let mut spark_priority = vec![0.0f32; gw * gh];

    // Forward-step offset used to detect drift-facing silhouette edges.
    let fwd_dx = dir_x.round() as isize;
    let fwd_dy = dir_y.round() as isize;

    for gy in 0..gh {
        for gx in 0..gw {
            let gi = gy * gw + gx;
            let lum = lum_grid[gi];
            if lum <= thresh {
                continue;
            }

            // Detect how exposed this block is toward the drift direction (and 4-neighborhood).
            let sample_lum = |ox: isize, oy: isize| -> f32 {
                let nx = gx as isize + ox;
                let ny = gy as isize + oy;
                if nx < 0 || ny < 0 || nx >= gw as isize || ny >= gh as isize {
                    return 0.0;
                }
                lum_grid[ny as usize * gw + nx as usize]
            };

            let ahead1 = sample_lum(fwd_dx, fwd_dy);
            let ahead2 = sample_lum(fwd_dx * 2, fwd_dy * 2);
            let min_neighbor = sample_lum(-1, 0)
                .min(sample_lum(1, 0))
                .min(sample_lum(0, -1))
                .min(sample_lum(0, 1));

            let ahead_drop = ((lum - ahead1.min(ahead2)) / (1.0 - thresh).max(0.05)).clamp(0.0, 1.0);
            let rim_drop = ((lum - min_neighbor) / (1.0 - thresh).max(0.05)).clamp(0.0, 1.0);
            let edge_weight = (ahead_drop * 0.72 + rim_drop * 0.48).clamp(0.0, 1.0);

            // Subtle stochastic core erosion along outer edges so the silhouette feels genuinely disintegrating.
            if edge_weight > 0.25 {
                let erode_step = ((step_t * spd.max(0.25)).round() as u32) % 24;
                let erode_h = hash_pixel_seed(
                    gx as u32,
                    gy as u32,
                    erode_step.wrapping_mul(31).wrapping_add(7),
                );
                if erode_h < amt * edge_weight * 0.26 {
                    out_grid[gi] = dark_bg;
                }
            }

            // Emit 3 phase-staggered virtual sparks per eligible cell so streams flow continuously.
            let emit_strength = (0.14 + 0.86 * edge_weight) * amt;
            let src_px = src_grid[gi];
            for layer in 0u32..3u32 {
                let salt_base = layer * 97 + 13;
                let h_phase = hash_pixel_seed(gx as u32, gy as u32, salt_base);
                let h_prob = hash_pixel_seed(gx as u32, gy as u32, salt_base + 1);
                let h_reach = hash_pixel_seed(gx as u32, gy as u32, salt_base + 2);
                let h_swirl = hash_pixel_seed(gx as u32, gy as u32, salt_base + 3);
                let h_jitter = hash_pixel_seed(gx as u32, gy as u32, salt_base + 4);

                // Base cycle: 24 steps = 1.0 full lifecycle (48 frames at step=2 loops seamlessly when speed=1,2,3,4).
                let u = (h_phase + step_t * spd / 24.0).fract();
                // Sparks become progressively sparser the further they rise into the void.
                let survival = (1.0 - u).powf(1.45);
                let spawn_gate = emit_strength * survival * (0.48 + 0.52 * lum);

                if h_prob > spawn_gate {
                    continue;
                }

                // Travel distance along drift vector + swirling lateral turbulence.
                let travel = (0.5 + u * dist_blocks * (0.35 + 0.85 * h_reach)).max(1.0);
                let wave = (u * 5.2 + h_swirl * std::f32::consts::TAU).sin();
                let lateral = (wave * 0.26 + (h_jitter - 0.5) * 0.42) * turb * dist_blocks * u;

                let tx = (gx as f32 + dir_x * travel + perp_x * lateral).round() as isize;
                let ty = (gy as f32 + dir_y * travel + perp_y * lateral).round() as isize;

                if tx < 0 || ty < 0 || tx >= gw as isize || ty >= gh as isize {
                    continue;
                }

                let ti = ty as usize * gw + tx as usize;
                let dst_lum = lum_grid[ti];
                // Compose sparks into darker void/midtone space (or flicker sparsely across darker contours)
                // without obliterating bright foreground features.
                if dst_lum > lum * 0.92 && dst_lum > thresh + 0.15 {
                    continue;
                }

                let prio = survival * (0.5 + 0.5 * lum) + (1.0 - u) * 0.25;
                if prio > spark_priority[ti] {
                    spark_priority[ti] = prio;
                    out_grid[ti] = src_px;
                }
            }
        }
    }

    // Write crisp nearest-neighbor pixel blocks back into the RGBA8 frame buffer.
    let out_ref = out_grid.as_slice();
    frame
        .rgba
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let gy = if exact_int {
                (y / cell).min(gh - 1)
            } else {
                ((y * gh) / h).min(gh - 1)
            };
            let row_base = gy * gw;
            for x in 0..w {
                let gx = if exact_int {
                    (x / cell).min(gw - 1)
                } else {
                    ((x * gw) / w).min(gw - 1)
                };
                let px = out_ref[row_base + gx];
                let di = x * 4;
                row[di] = px[0];
                row[di + 1] = px[1];
                row[di + 2] = px[2];
                row[di + 3] = px[3];
            }
        });
}

/// 10. Animated Corona Pulse:
/// Radiates animated concentric harmonic energy waves & breathing luminous aura outward
/// from bright highlights/rims (seamless 48-frame loop at integer speeds).
#[allow(clippy::too_many_arguments)]
fn apply_corona_pulse(
    frame: &mut ImageFrame,
    frame_index: u32,
    total_frames: u32,
    intensity: f32,
    radius: f32,
    threshold: f32,
    rings: f32,
    speed: f32,
    tint: Option<[u8; 3]>,
    s: f32,
) {
    let gain = intensity.clamp(0.0, 2.5);
    let rad = (radius.clamp(2.0, 72.0) * s).clamp(2.0, 288.0);
    if gain <= 1e-4 {
        return;
    }

    let w = frame.width as usize;
    let h = frame.height as usize;
    let base = to_float_rgb(frame);
    let thresh = threshold.clamp(0.05, 0.95);
    let spd = speed.clamp(0.1, 4.0);
    let ring_freq = rings.clamp(1.0, 8.0);
    let period = total_frames.max(1) as f32;
    let cycle = ((frame_index as f32 * spd) % period) / period;
    let phase = cycle * std::f32::consts::TAU;
    let breathe = 0.45 + 0.55 * (0.5 + 0.5 * phase.sin());

    // Extract bright emitter field
    let emitters: Vec<[f32; 3]> = base
        .par_iter()
        .map(|p| {
            let l = luminance(p[0], p[1], p[2]);
            let weight = ((l - thresh) / (1.0 - thresh).max(0.05)).clamp(0.0, 1.0);
            if weight <= 1e-4 {
                [0.0, 0.0, 0.0]
            } else if let Some(t) = tint {
                [
                    (t[0] as f32 / 255.0) * weight,
                    (t[1] as f32 / 255.0) * weight,
                    (t[2] as f32 / 255.0) * weight,
                ]
            } else {
                [p[0] * weight, p[1] * weight, p[2] * weight]
            }
        })
        .collect();

    // Two blur scales (tight core aura + dramatic wide expanding corona field)
    let r_tight = (rad * 0.32).round().max(1.0) as usize;
    let r_wide = (rad * 1.45).round().max(3.0) as usize;
    let tight = separable_blur_rgb(&emitters, w, h, r_tight);
    let wide_pass1 = separable_blur_rgb(&emitters, w, h, r_wide);
    let wide = separable_blur_rgb(&wide_pass1, w, h, (r_wide / 2).max(2));

    // Modulate the outer corona with unmistakable travelling concentric energy shockwaves
    let out: Vec<[f32; 3]> = (0..h)
        .into_par_iter()
        .flat_map_iter(|y| {
            let yf = y as f32;
            let row = y * w;
            let base_ref = base.as_slice();
            let tight_ref = tight.as_slice();
            let wide_ref = wide.as_slice();
            (0..w).map(move |x| {
                let idx = row + x;
                let src = base_ref[idx];
                let t_px = tight_ref[idx];
                let w_px = wide_ref[idx];

                let w_lum = luminance(w_px[0], w_px[1], w_px[2]).max(0.0);
                let t_lum = luminance(t_px[0], t_px[1], t_px[2]).max(0.0);
                let shell = (w_lum - t_lum * 0.35).clamp(0.0, 1.0);

                // Travelling outward concentric wave rings (sharp ridge profile!)
                let raw_ring = ((w_lum.powf(0.55) * ring_freq * std::f32::consts::TAU) + phase).sin() * 0.5 + 0.5;
                let ring_ridge = raw_ring.powf(1.85);

                // Subtle rotating solar rays radiating from center
                let dx = (x as f32) - (w as f32 * 0.5);
                let dy = yf - (h as f32 * 0.5);
                let ray = ((dy.atan2(dx) * 14.0 - phase).sin() * 0.5 + 0.5) * 0.42 + 0.58;

                // Boost outer field visibility so corona rings clearly expand into black void
                let halo_env = (w_lum.powf(0.65) / w_lum.max(1e-4)).min(3.2);
                let pulse_w = (0.28 + 1.55 * ring_ridge * ray) * (0.45 + 0.85 * shell) * breathe * gain * halo_env;
                let core_w = 0.65 * breathe * gain;

                let add_r = t_px[0] * core_w + w_px[0] * pulse_w;
                let add_g = t_px[1] * core_w + w_px[1] * pulse_w;
                let add_b = t_px[2] * core_w + w_px[2] * pulse_w;

                [
                    1.0 - (1.0 - src[0]) * (1.0 - add_r.clamp(0.0, 1.0)),
                    1.0 - (1.0 - src[1]) * (1.0 - add_g.clamp(0.0, 1.0)),
                    1.0 - (1.0 - src[2]) * (1.0 - add_b.clamp(0.0, 1.0)),
                ]
            })
        })
        .collect();

    write_float_rgb(frame, &out);
}

/// 11. Animated Scanline Melt:
/// Block-snapped horizontal signal-wave melt, rolling CRT phosphor bar, and animated RGB split
/// (seamless 48-frame loop at integer speeds).
#[allow(clippy::too_many_arguments)]
fn apply_scanline_melt(
    frame: &mut ImageFrame,
    grid_scale: u32,
    frame_index: u32,
    total_frames: u32,
    amount: f32,
    wavelength: f32,
    speed: f32,
    scan_glow: f32,
    chroma_split: f32,
    step_frames: u32,
    s: f32,
) {
    let amt = amount.clamp(0.0, 1.0);
    let glow = scan_glow.clamp(0.0, 1.0);
    let split = chroma_split.clamp(0.0, 16.0) * s;
    if amt <= 1e-4 && glow <= 1e-4 && split <= 1e-4 {
        return;
    }

    let w = frame.width as usize;
    let h = frame.height as usize;
    if w == 0 || h == 0 {
        return;
    }

    let cell_f = (grid_scale.clamp(1, 32) as f32 * s).max(1.0);
    let step_div = step_frames.clamp(1, 8);
    let period_u = total_frames.max(1);
    let period = period_u as f32;
    let stepped_f = ((frame_index / step_div) * step_div) as f32;
    let spd = speed.clamp(0.1, 4.0);
    let phase = (stepped_f / period) * spd * std::f32::consts::TAU;
    let wave_px = (wavelength.clamp(4.0, 80.0) * cell_f).max(4.0);

    // Rolling phosphor scan bar normalized Y position (0..1, seamless over total_frames)
    let bar_y = ((stepped_f / period) * spd).fract() * h as f32;
    let bar_half = (h as f32 * 0.085).max(12.0 * s);

    let src = frame.rgba.clone();
    let src_ref = src.as_slice();

    frame
        .rgba
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, out_row)| {
            // Snap wave row to dither block height so pixels never shear mid-block
            let row_block = (y as f32 / cell_f).floor();
            let by = row_block * cell_f;
            // Distance to rolling phosphor bar (wrap-around seamless!)
            let mut dy_bar = (y as f32 - bar_y).abs();
            dy_bar = dy_bar.min(h as f32 - dy_bar);
            let bar_env = (1.0 - (dy_bar / bar_half)).clamp(0.0, 1.0);
            let bar_boost = bar_env * bar_env;

            // Compound sine wave + subtle stepped tear inside the rolling scan band
            let w1 = (by / wave_px * std::f32::consts::TAU + phase).sin();
            let w2 = (by / (wave_px * 0.43) * std::f32::consts::TAU - phase * 2.0).cos();
            let row_hash = hash_u32(
                (row_block as u32)
                    .wrapping_mul(2654435761)
                    .wrapping_add(((stepped_f as u32) % period_u).wrapping_mul(17)),
            );
            let tear = if row_hash > 0.94 {
                (row_hash - 0.94) * 16.0 * (if row_hash > 0.97 { 1.0 } else { -1.0 })
            } else {
                0.0
            };

            let max_shift = (amt * 14.0 + bar_boost * amt * 18.0) * cell_f * 0.5;
            let raw_shift = (w1 * 0.65 + w2 * 0.35 + tear * 0.55) * max_shift;
            // Snap displacement to dither blocks for crisp pixel art
            let shift_x = ((raw_shift / cell_f).round() * cell_f).round() as isize;

            let chroma_px =
                (((split * (0.45 + 0.95 * bar_boost)) / cell_f).round() * cell_f).round() as isize;
            let row_off = y * w * 4;

            for x in 0..w {
                let sample_c = |dx: isize, ch: usize| -> u8 {
                    let sx = (x as isize + dx).clamp(0, (w - 1) as isize) as usize;
                    src_ref[row_off + sx * 4 + ch]
                };

                let r = sample_c(shift_x + chroma_px, 0) as f32;
                let g = sample_c(shift_x, 1) as f32;
                let b = sample_c(shift_x - chroma_px, 2) as f32;
                let a = sample_c(shift_x, 3);

                // Only brighten non-black subject pixels with the rolling phosphor bar so void stays black
                let lum = (0.299 * r + 0.587 * g + 0.114 * b) / 255.0;
                let subject_gate = ((lum - 0.02) / 0.08).clamp(0.0, 1.0);
                let boost = 1.0 + bar_boost * glow * 0.75 * subject_gate;

                let di = x * 4;
                out_row[di] = (r * boost).clamp(0.0, 255.0) as u8;
                out_row[di + 1] = (g * boost).clamp(0.0, 255.0) as u8;
                out_row[di + 2] = (b * boost).clamp(0.0, 255.0) as u8;
                out_row[di + 3] = a;
            }
        });
}

/// 12. Animated Echo Trail:
/// Projects animated oscillating multi-tap spectral ghost echoes trailing bright contours
/// (seamless 48-frame loop at integer speeds).
#[allow(clippy::too_many_arguments)]
fn apply_echo_trail(
    frame: &mut ImageFrame,
    frame_index: u32,
    total_frames: u32,
    amount: f32,
    distance: f32,
    angle: f32,
    taps: u32,
    speed: f32,
    chroma_shift: f32,
    s: f32,
) {
    let amt = amount.clamp(0.0, 1.0);
    let dist = (distance.clamp(2.0, 120.0) * s).clamp(2.0, 480.0);
    let n_taps = taps.clamp(2, 8) as usize;
    if amt <= 1e-4 {
        return;
    }

    let w = frame.width as usize;
    let h = frame.height as usize;
    let base = to_float_rgb(frame);
    let base_ref = base.as_slice();

    let spd = speed.clamp(0.1, 4.0);
    let period = total_frames.max(1) as f32;
    let cycle = ((frame_index as f32 * spd) % period) / period;
    let phase = cycle * std::f32::consts::TAU;
    // Smooth breathing trail length & subtle directional sway
    let sway = phase.sin() * 0.22;
    let breath = 0.55 + 0.45 * (phase - 0.4).sin();
    let rad = angle.to_radians() + sway;
    let dx_dir = rad.cos();
    let dy_dir = rad.sin();
    let shift = chroma_shift.clamp(0.0, 1.0);

    let out: Vec<[f32; 3]> = (0..h)
        .into_par_iter()
        .flat_map_iter(|y| {
            let yf = y as f32;
            (0..w).map(move |x| {
                let xf = x as f32;
                let src = base_ref[y * w + x];
                let mut acc = [0.0f32; 3];

                for t in 1..=n_taps {
                    let frac = t as f32 / n_taps as f32;
                    // Staggered animated pulse travelling down the echo taps
                    let tap_pulse = 0.65 + 0.35 * (phase - frac * std::f32::consts::TAU).sin();
                    let step = frac * dist * (0.45 + 0.55 * breath);
                    // Sample upstream (opposite of drift vector) so echo trails along `angle`
                    let sx = (xf - dx_dir * step).round() as isize;
                    let sy = (yf - dy_dir * step).round() as isize;
                    if sx < 0 || sy < 0 || sx >= w as isize || sy >= h as isize {
                        continue;
                    }
                    let s = base_ref[sy as usize * w + sx as usize];
                    let s_lum = luminance(s[0], s[1], s[2]);
                    if s_lum < 0.14 {
                        continue;
                    }
                    let decay = (1.0 - frac * 0.78).powf(1.35) * amt * tap_pulse * 0.62;
                    // Spectral hue separation across successive ghost taps (warm ember -> magenta -> cyan)
                    let tint_r = 1.0 + shift * (0.45 - frac * 0.9);
                    let tint_g = 1.0 - shift * 0.25 * frac;
                    let tint_b = 1.0 + shift * (frac * 0.95 - 0.35);

                    acc[0] = acc[0].max(s[0] * decay * tint_r.clamp(0.25, 1.45));
                    acc[1] = acc[1].max(s[1] * decay * tint_g.clamp(0.25, 1.35));
                    acc[2] = acc[2].max(s[2] * decay * tint_b.clamp(0.25, 1.55));
                }

                // Lighter/Screen composition preserves crisp foreground while projecting spectral echoes into dark void
                [
                    1.0 - (1.0 - src[0]) * (1.0 - acc[0].clamp(0.0, 1.0)),
                    1.0 - (1.0 - src[1]) * (1.0 - acc[1].clamp(0.0, 1.0)),
                    1.0 - (1.0 - src[2]) * (1.0 - acc[2].clamp(0.0, 1.0)),
                ]
            })
        })
        .collect();

    write_float_rgb(frame, &out);
}

/// 13. Animated Stackable ASCII Overlay FX:
/// Sculpted 8×8 crisp Unicode/ASCII glyphs layered directly onto any dithered artwork,
/// luminance-gated so dark voids stay pure black, with an animated Neo-Sweep glyph cycle
/// (seamless 48-frame loop at integer speeds).
#[allow(clippy::too_many_arguments)]
fn apply_ascii_overlay(
    frame: &mut ImageFrame,
    frame_index: u32,
    total_frames: u32,
    charset_id: &str,
    cell_size: u32,
    opacity: f32,
    min_lum: f32,
    max_lum: f32,
    speed: f32,
    tint: Option<[u8; 3]>,
    s: f32,
) {
    let op = opacity.clamp(0.0, 1.0);
    if op <= 1e-4 {
        return;
    }

    let w = frame.width as usize;
    let h = frame.height as usize;
    if w == 0 || h == 0 {
        return;
    }

    let exact_int = (s - 1.0).abs() <= 1e-4;
    let cell = (cell_size.clamp(6, 32)) as usize;
    let (cols, rows) = if exact_int {
        (w.div_ceil(cell), h.div_ceil(cell))
    } else {
        let eff_cell = (cell as f32 * s).max(2.0);
        (
            canonical_grid_dim(frame.width, eff_cell) as usize,
            canonical_grid_dim(frame.height, eff_cell) as usize,
        )
    };

    let ramp: Vec<char> = ascii_charsets()
        .into_iter()
        .find(|c| c.id == charset_id)
        .map(|c| c.chars.chars().filter(|ch| !ch.is_whitespace()).collect::<Vec<_>>())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| ".:-=+*#%@".chars().collect());

    let lo = min_lum.clamp(0.0, 0.95);
    let hi = max_lum.clamp(lo + 0.04, 1.0);
    let spd = speed.clamp(0.0, 4.0);
    let period_u = total_frames.max(1);
    let period = period_u as f32;
    let step_idx = (frame_index / 2) % (period_u / 2).max(1);
    let cycle = ((frame_index as f32 * spd) % period) / period;
    let phase = cycle * std::f32::consts::TAU;
    let sweep_pos = cycle;

    let src = frame.rgba.clone();
    let src_ref = src.as_slice();

    // Precompute per-cell average color, chosen animated glyph, and sweep boost
    let mut cell_chars = vec![' '; cols * rows];
    let mut cell_colors = vec![[0.0f32; 3]; cols * rows];
    let mut cell_active = vec![false; cols * rows];
    let mut cell_boost = vec![1.0f32; cols * rows];

    for cy in 0..rows {
        let (y0, y1) = if exact_int {
            let y0 = cy * cell;
            (y0, (y0 + cell).min(h))
        } else {
            let y0 = (cy * h) / rows;
            (y0, (((cy + 1) * h) / rows).max(y0 + 1).min(h))
        };
        for cx in 0..cols {
            let (x0, x1) = if exact_int {
                let x0 = cx * cell;
                (x0, (x0 + cell).min(w))
            } else {
                let x0 = (cx * w) / cols;
                (x0, (((cx + 1) * w) / cols).max(x0 + 1).min(w))
            };
            let mut sr = 0.0f32;
            let mut sg = 0.0f32;
            let mut sb = 0.0f32;
            let mut cnt = 0.0f32;

            for py in y0..y1 {
                let row_off = py * w * 4;
                for px in x0..x1 {
                    let i = row_off + px * 4;
                    sr += src_ref[i] as f32 / 255.0;
                    sg += src_ref[i + 1] as f32 / 255.0;
                    sb += src_ref[i + 2] as f32 / 255.0;
                    cnt += 1.0;
                }
            }
            if cnt <= 0.0 {
                continue;
            }
            let r = sr / cnt;
            let g = sg / cnt;
            let b = sb / cnt;
            let lum = luminance(r, g, b);

            if lum < lo || lum > hi {
                continue;
            }

            let ci = cy * cols + cx;
            cell_active[ci] = true;

            // Diagonal animated Neo-Sweep band + per-column cascading rain phase (seamless over 48f)
            let diag = ((cx as f32 / cols.max(1) as f32) * 0.45
                + (cy as f32 / rows.max(1) as f32) * 0.55)
                .fract();
            let mut dist = (diag - sweep_pos).abs();
            dist = dist.min(1.0 - dist);
            let sweep = (1.0 - dist / 0.16).clamp(0.0, 1.0);
            let sweep_sq = sweep * sweep;

            let norm_lum = ((lum - lo) / (hi - lo).max(0.05)).clamp(0.0, 1.0);
            let base_idx = (norm_lum * (ramp.len() - 1) as f32).round() as usize;

            // Animated glyph cycling inside the sweep band + subtle periodic column flicker
            let col_seed = hash_pixel_seed(cx as u32, cy as u32, 19);
            let anim_shift = if spd > 0.05 {
                let wave_shift = ((phase + col_seed * std::f32::consts::TAU).sin() * 1.4).round() as isize;
                let sweep_shift = if sweep > 0.25 {
                    ((step_idx as isize + cx as isize + cy as isize) % 5) - 2
                } else {
                    0
                };
                wave_shift + sweep_shift
            } else {
                0
            };

            let final_idx = (base_idx as isize + anim_shift).rem_euclid(ramp.len() as isize) as usize;
            cell_chars[ci] = ramp[final_idx];

            let glyph_rgb = if let Some(t) = tint {
                let mult = 0.55 + 0.65 * norm_lum;
                [
                    (t[0] as f32 / 255.0) * mult,
                    (t[1] as f32 / 255.0) * mult,
                    (t[2] as f32 / 255.0) * mult,
                ]
            } else {
                [r * 1.25 + 0.08, g * 1.25 + 0.08, b * 1.25 + 0.08]
            };

            cell_colors[ci] = glyph_rgb;
            cell_boost[ci] = 1.0 + sweep_sq * 0.85;
        }
    }

    let chars_ref = cell_chars.as_slice();
    let colors_ref = cell_colors.as_slice();
    let active_ref = cell_active.as_slice();
    let boost_ref = cell_boost.as_slice();

    frame
        .rgba
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, out_row)| {
            let (cy, ly) = if exact_int {
                ((y / cell).min(rows - 1), ((y % cell) * 8) / cell)
            } else {
                let cy = ((y * rows) / h).min(rows - 1);
                let ly = ((((y * rows) % h) * 8) / h).min(7);
                (cy, ly)
            };
            for x in 0..w {
                let (cx, lx) = if exact_int {
                    ((x / cell).min(cols - 1), ((x % cell) * 8) / cell)
                } else {
                    let cx = ((x * cols) / w).min(cols - 1);
                    let lx = ((((x * cols) % w) * 8) / w).min(7);
                    (cx, lx)
                };
                let ci = cy * cols + cx;
                if !active_ref[ci] {
                    continue;
                }
                let on = sample_glyph_8x8(chars_ref[ci], lx, ly);
                let di = x * 4;
                let sr = out_row[di] as f32 / 255.0;
                let sg = out_row[di + 1] as f32 / 255.0;
                let sb = out_row[di + 2] as f32 / 255.0;

                if on {
                    let gc = colors_ref[ci];
                    let boost = boost_ref[ci];
                    let gr = (gc[0] * boost).clamp(0.0, 1.0);
                    let gg = (gc[1] * boost).clamp(0.0, 1.0);
                    let gb = (gc[2] * boost).clamp(0.0, 1.0);
                    out_row[di] = ((sr * (1.0 - op) + gr * op) * 255.0).clamp(0.0, 255.0) as u8;
                    out_row[di + 1] = ((sg * (1.0 - op) + gg * op) * 255.0).clamp(0.0, 255.0) as u8;
                    out_row[di + 2] = ((sb * (1.0 - op) + gb * op) * 255.0).clamp(0.0, 255.0) as u8;
                } else {
                    // Subtle cell backdrop recess so glyphs read with razor contrast over dither grain
                    let dim = 1.0 - op * 0.58;
                    out_row[di] = (sr * dim * 255.0).clamp(0.0, 255.0) as u8;
                    out_row[di + 1] = (sg * dim * 255.0).clamp(0.0, 255.0) as u8;
                    out_row[di + 2] = (sb * dim * 255.0).clamp(0.0, 255.0) as u8;
                }
            }
        });
}

/// 14. Ink Bleed (Trash Machine / Letterpress Ink Pooling):
/// Organic edge roughness + blurred luminance threshold + dark ink spread into bright paper fibers.
/// Smoothly breathes/undulates ink contours across the timeline loop (`boil > 0`) without harsh strobe.
#[allow(clippy::too_many_arguments)]
fn apply_ink_bleed(
    frame: &mut ImageFrame,
    frame_index: u32,
    total_frames: u32,
    strength: f32,
    spread: f32,
    roughness: f32,
    threshold: f32,
    pooling: f32,
    boil: f32,
    step_frames: u32,
    s: f32,
) {
    let strn = strength.clamp(0.0, 1.0);
    if strn <= 1e-4 {
        return;
    }
    let w = frame.width as usize;
    let h = frame.height as usize;
    let base = to_float_rgb(frame);
    let base_sp = spread.clamp(1.0, 12.0);
    let sp = (base_sp * s).clamp(1.0, 96.0);
    let rough = roughness.clamp(0.0, 1.0);
    let thresh = threshold.clamp(0.1, 0.9);
    let pool = pooling.clamp(0.0, 1.0);
    let boil_amt = boil.clamp(0.0, 1.0);
    let cadence = step_frames.clamp(1, 4);
    let loop_frames = total_frames.max(24);
    let q_frame = (frame_index / cadence) * cadence;
    let phase = if boil_amt > 1e-4 {
        ((q_frame % loop_frames) as f32 / loop_frames as f32) * std::f32::consts::TAU
    } else {
        0.0
    };

    // Multi-scale blur simulates ink soaking laterally through paper fibers & rounding sharp corners
    let soaked = gaussian_approx_rgb(&base, w, h, sp);
    let wide = gaussian_approx_rgb(&soaked, w, h, (sp * 1.8).min(160.0));
    let base_ref = base.as_slice();
    let soaked_ref = soaked.as_slice();
    let wide_ref = wide.as_slice();

    let out: Vec<[f32; 3]> = (0..h)
        .into_par_iter()
        .flat_map_iter(|y| {
            let yf = y as f32;
            let yf_n = yf / s;
            let ny_c = (yf_n / 3.0).floor() as u32;
            let ny_f = yf_n.floor() as u32;
            (0..w).map(move |x| {
                let xf = x as f32;
                let xf_n = xf / s;
                let nx_c = (xf_n / 3.0).floor() as u32;
                let nx_f = xf_n.floor() as u32;
                // Stable organic fiber grain + smooth living wave undulation (zero strobing static)
                let n_coarse = hash_pixel_seed(nx_c, ny_c, 19) - 0.5;
                let n_fine = hash_pixel_seed(nx_f, ny_f, 73) - 0.5;
                let wave_x = ((yf_n * 0.08 + xf_n * 0.03 + phase).sin()
                    + (yf_n * 0.21 - phase).cos() * 0.45)
                    * (0.55 + boil_amt * 0.65);
                let wave_y = ((xf_n * 0.09 - yf_n * 0.03 + phase).cos()
                    + (xf_n * 0.19 + phase).sin() * 0.45)
                    * (0.55 + boil_amt * 0.65);
                let disp = (rough * 0.85 + boil_amt * 0.35) * (0.7 + base_sp * 0.22) * s;
                let sx = xf + (wave_x + n_coarse * 1.1) * disp;
                let sy = yf + (wave_y + n_fine * 0.9) * disp;

                let orig = base_ref[y * w + x];
                let warped = sample_bilinear(base_ref, w, h, sx, sy);
                let blur_p = sample_bilinear(soaked_ref, w, h, sx, sy);
                let wide_p = wide_ref[y * w + x];

                let lum_blur = luminance(blur_p[0], blur_p[1], blur_p[2]);
                let lum_wide = luminance(wide_p[0], wide_p[1], wide_p[2]);

                // Threshold-driven wet ink edge with gentle breathing contour modulation
                let breath = (phase + (xf_n + yf_n) * 0.015).sin() * 0.045 * boil_amt;
                let edge_jitter = (n_coarse * 0.12 + n_fine * 0.08) * rough + breath;
                let knee = (0.14 - strn * 0.06).max(0.03);
                let t = ((lum_blur + edge_jitter - (thresh - knee)) / (2.0 * knee)).clamp(0.0, 1.0);
                let smooth_t = t * t * (3.0 - 2.0 * t);

                // Ink pooling: dense ink regions darken & bleed slightly outward into corners
                let ink_density = (1.0 - lum_wide).clamp(0.0, 1.0);
                let pool_darken = 1.0 - ink_density * pool * 0.42;

                // Blend warped original with soaked ink-spread color & crushed ink mass
                let mut res = [0.0f32; 3];
                for ch in 0..3 {
                    let bleed_col = warped[ch].min(blur_p[ch] * 1.08);
                    let ink_tone = bleed_col * 0.45 * pool_darken;
                    let paper_tone = (warped[ch] * 0.72 + blur_p[ch] * 0.28).max(bleed_col);
                    let mixed = ink_tone * (1.0 - smooth_t) + paper_tone * smooth_t;
                    res[ch] = (orig[ch] * (1.0 - strn) + mixed * strn).clamp(0.0, 1.0);
                }
                res
            })
        })
        .collect();

    write_float_rgb(frame, &out);
}

/// 15. Copyscan (Xerox / Photocopier Degradation):
/// Crushed S-curve toner contrast, vertical drum roller streaks, scanner lid vignette, and dust flecks.
/// Smoothly drifts roller sheen & analog lamp exposure across the timeline loop (`flicker > 0`).
#[allow(clippy::too_many_arguments)]
fn apply_copyscan(
    frame: &mut ImageFrame,
    frame_index: u32,
    total_frames: u32,
    contrast: f32,
    toner_noise: f32,
    streaks: f32,
    vignette: f32,
    speckle: f32,
    flicker: f32,
    step_frames: u32,
    s: f32,
) {
    let con = contrast.clamp(0.0, 1.0);
    let noise = toner_noise.clamp(0.0, 1.0);
    let stk = streaks.clamp(0.0, 1.0);
    let vig = vignette.clamp(0.0, 1.0);
    let spk = speckle.clamp(0.0, 1.0);
    let flk = flicker.clamp(0.0, 1.0);
    if con <= 1e-4 && noise <= 1e-4 && stk <= 1e-4 && vig <= 1e-4 && spk <= 1e-4 {
        return;
    }

    let w = frame.width as usize;
    let h = frame.height as usize;
    let base = to_float_rgb(frame);
    let base_ref = base.as_slice();

    let cadence = step_frames.clamp(1, 4);
    let loop_frames = total_frames.max(24);
    let q_frame = (frame_index / cadence) * cadence;
    let phase = if flk > 1e-4 {
        ((q_frame % loop_frames) as f32 / loop_frames as f32) * std::f32::consts::TAU
    } else {
        0.0
    };
    // Calm sinusoidal analog lamp exposure breath instead of jarring random flashes
    let lamp_shift = phase.sin() * 0.045 * flk;

    // Coherent vertical roller streaks stay stable horizontally while shimmering smoothly vertically
    let col_streaks: Vec<f32> = (0..w)
        .map(|x| {
            let cx = (x as f32 / s).floor() as u32;
            let h1 = hash_u32(cx.wrapping_mul(2654435761));
            let h2 = hash_u32((cx / 3).wrapping_mul(2246822519));
            let thin_line = if h1 > 0.945 { -(h1 - 0.945) * 10.5 } else { 0.0 };
            let band = (h2 - 0.5) * 0.22;
            (thin_line + band) * stk
        })
        .collect();
    let streak_ref = col_streaks.as_slice();

    let out: Vec<[f32; 3]> = (0..h)
        .into_par_iter()
        .flat_map_iter(|y| {
            let yn = (y as f32 / (h.max(1) as f32)) * 2.0 - 1.0;
            let yf_n = y as f32 / s;
            let cy_f = yf_n.floor() as u32;
            let cy_m = (yf_n / 2.0).floor() as u32;
            // Gentle smooth horizontal drift wave rather than rapid random line tearing
            let row_shift = ((yf_n * 0.05 + phase).sin()) * (stk * 0.35 + flk * 0.55) * s;
            (0..w).map(move |x| {
                let xn = (x as f32 / (w.max(1) as f32)) * 2.0 - 1.0;
                let xf_n = x as f32 / s;
                let cx_f = xf_n.floor() as u32;
                let cx_m = (xf_n / 2.0).floor() as u32;
                let p = if stk > 0.05 || flk > 0.05 {
                    sample_bilinear(base_ref, w, h, x as f32 + row_shift, y as f32)
                } else {
                    base_ref[y * w + x]
                };

                // Gate photocopy grain/streaks/dust off pure pitch-black void so black backgrounds stay #000000
                let src_lum = luminance(p[0], p[1], p[2]);
                let void_gate = ((src_lum - 0.015) / 0.055).clamp(0.0, 1.0);

                // Edge shadow vignette from photocopier lid gap
                let edge_dist = (xn * xn * 0.7 + yn * yn * 0.7).clamp(0.0, 1.5);
                let vig_mul = 1.0 - (edge_dist * edge_dist * 0.36 * vig).clamp(0.0, 0.72);

                // Calm dry toner grain + smoothly travelling roller sheen (gated to non-void pixels)
                let grain_fine =
                    (hash_pixel_seed(cx_f, cy_f, 311) - 0.5) * 0.34 * noise * void_gate;
                let grain_mid =
                    (hash_pixel_seed(cx_m, cy_m, 577) - 0.5) * 0.22 * noise * void_gate;
                let streak_v =
                    streak_ref[x] * (0.65 + 0.35 * ((yf_n * 0.035 - phase).sin())) * void_gate;

                // Photocopy contrast crush S-curve + smooth lamp breath
                let gain = 1.0 + con * 3.4;
                let mut res = [0.0f32; 3];
                for ch in 0..3 {
                    let v = (p[ch] * vig_mul
                        + lamp_shift * void_gate
                        + grain_fine
                        + grain_mid
                        + streak_v)
                        .clamp(0.0, 1.0);
                    let crushed = ((v - 0.5) * gain + 0.5).clamp(0.0, 1.0);
                    res[ch] = v * (1.0 - con * 0.85) + crushed * (con * 0.85);
                }

                // Stable dust & subtle breathing speckles (never polluting pure black void)
                if spk > 1e-3 && void_gate > 0.05 {
                    let r_dust = hash_pixel_seed(cx_f, cy_f, 919);
                    let r_blot = hash_pixel_seed(cx_m, cy_m, 1301);
                    if r_dust > 1.0 - spk * 0.020 {
                        let shimmer = 0.65 + 0.35 * (phase + r_dust * 31.0).sin();
                        let amt = 0.68 * spk * shimmer * void_gate;
                        res[0] = (res[0] + amt).clamp(0.0, 1.0);
                        res[1] = (res[1] + amt).clamp(0.0, 1.0);
                        res[2] = (res[2] + amt).clamp(0.0, 1.0);
                    } else if r_blot > 1.0 - spk * 0.011 {
                        let mul = 1.0 - 0.78 * spk * void_gate;
                        res[0] *= mul;
                        res[1] *= mul;
                        res[2] *= mul;
                    }
                }

                res
            })
        })
        .collect();

    write_float_rgb(frame, &out);
}

/// Output Compositor & Mask:
/// Blends the rendered frame back over `source` using blend modes and optional Highlights / Shadows / Edges mask.
/// Zero-cost fast path when `blend == Normal && opacity >= 0.999 && mask == None`.
pub fn apply_compositor(frame: &mut ImageFrame, source: &ImageFrame, cfg: &CompositorConfig) {
    let spatial_scale = compute_spatial_scale(source.width, source.height, frame.width, frame.height);
    apply_compositor_with_scale(frame, source, cfg, spatial_scale);
}

/// Resolution-independent Output Compositor & Mask scaled by `spatial_scale`.
pub fn apply_compositor_with_scale(
    frame: &mut ImageFrame,
    source: &ImageFrame,
    cfg: &CompositorConfig,
    spatial_scale: f32,
) {
    let opacity = cfg.opacity.clamp(0.0, 1.0);
    if cfg.blend == CompositorBlend::Normal
        && opacity >= 0.999
        && cfg.mask == CompositorMask::None
    {
        return;
    }
    if frame.width != source.width || frame.height != source.height {
        return;
    }

    let w = frame.width as usize;
    let h = frame.height as usize;
    let edge_step = (spatial_scale.max(0.05).round() as usize).max(1);

    // Precompute source luminance for Highlights / Shadows / Edges mask
    let src_luma: Option<Vec<f32>> = if cfg.mask != CompositorMask::None {
        Some(
            source
                .rgba
                .par_chunks_exact(4)
                .map(|px| {
                    luminance(
                        px[0] as f32 / 255.0,
                        px[1] as f32 / 255.0,
                        px[2] as f32 / 255.0,
                    )
                })
                .collect(),
        )
    } else {
        None
    };

    let thresh = cfg.mask_threshold.clamp(0.0, 1.0);
    let soft = cfg.mask_softness.clamp(0.02, 0.6);
    let blend = cfg.blend;
    let mask_mode = cfg.mask;
    let invert = cfg.invert_mask;
    let src_rgba = source.rgba.as_slice();
    let luma_ref = src_luma.as_deref();

    frame
        .rgba
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, out_row)| {
            for x in 0..w {
                let idx = (y * w + x) * 4;
                let di = x * 4;

                let sr = src_rgba[idx] as f32 / 255.0;
                let sg = src_rgba[idx + 1] as f32 / 255.0;
                let sb = src_rgba[idx + 2] as f32 / 255.0;

                let fr = out_row[di] as f32 / 255.0;
                let fg = out_row[di + 1] as f32 / 255.0;
                let fb = out_row[di + 2] as f32 / 255.0;

                let mut mask_val = match mask_mode {
                    CompositorMask::None => 1.0,
                    CompositorMask::Highlights => {
                        let l = luma_ref.unwrap()[y * w + x];
                        let t = ((l - (thresh - soft)) / (2.0 * soft)).clamp(0.0, 1.0);
                        t * t * (3.0 - 2.0 * t)
                    }
                    CompositorMask::Shadows => {
                        let l = 1.0 - luma_ref.unwrap()[y * w + x];
                        let t = ((l - (thresh - soft)) / (2.0 * soft)).clamp(0.0, 1.0);
                        t * t * (3.0 - 2.0 * t)
                    }
                    CompositorMask::Edges => {
                        let lum = luma_ref.unwrap();
                        let xm = x.saturating_sub(edge_step);
                        let xp = (x + edge_step).min(w - 1);
                        let ym = y.saturating_sub(edge_step);
                        let yp = (y + edge_step).min(h - 1);
                        let gx = -lum[ym * w + xm] + lum[ym * w + xp]
                            - 2.0 * lum[y * w + xm]
                            + 2.0 * lum[y * w + xp]
                            - lum[yp * w + xm]
                            + lum[yp * w + xp];
                        let gy = -lum[ym * w + xm] - 2.0 * lum[ym * w + x] - lum[ym * w + xp]
                            + lum[yp * w + xm]
                            + 2.0 * lum[yp * w + x]
                            + lum[yp * w + xp];
                        let mag = ((gx * gx + gy * gy).sqrt() * 0.5).clamp(0.0, 1.0);
                        let t = ((mag - (thresh * 0.5 - soft * 0.5)) / soft).clamp(0.0, 1.0);
                        t * t * (3.0 - 2.0 * t)
                    }
                };
                if invert && mask_mode != CompositorMask::None {
                    mask_val = 1.0 - mask_val;
                }

                let eff = (opacity * mask_val).clamp(0.0, 1.0);
                let (br, bg, bb) = match blend {
                    CompositorBlend::Normal => (fr, fg, fb),
                    CompositorBlend::Multiply => (sr * fr, sg * fg, sb * fb),
                    CompositorBlend::Screen => (
                        1.0 - (1.0 - sr) * (1.0 - fr),
                        1.0 - (1.0 - sg) * (1.0 - fg),
                        1.0 - (1.0 - sb) * (1.0 - fb),
                    ),
                    CompositorBlend::Overlay => (
                        overlay_ch(sr, fr),
                        overlay_ch(sg, fg),
                        overlay_ch(sb, fb),
                    ),
                    CompositorBlend::Difference => {
                        ((sr - fr).abs(), (sg - fg).abs(), (sb - fb).abs())
                    }
                    CompositorBlend::Exclusion => (
                        sr + fr - 2.0 * sr * fr,
                        sg + fg - 2.0 * sg * fg,
                        sb + fb - 2.0 * sb * fb,
                    ),
                };

                out_row[di] = ((sr * (1.0 - eff) + br.clamp(0.0, 1.0) * eff) * 255.0).round() as u8;
                out_row[di + 1] =
                    ((sg * (1.0 - eff) + bg.clamp(0.0, 1.0) * eff) * 255.0).round() as u8;
                out_row[di + 2] =
                    ((sb * (1.0 - eff) + bb.clamp(0.0, 1.0) * eff) * 255.0).round() as u8;
            }
        });
}

pub fn composite_engine_layer_with_alpha(
    layer_frame: &mut ImageFrame,
    base: &ImageFrame,
    cfg: &CompositorConfig,
    spatial_scale: f32,
) {
    let has_transparency = layer_frame
        .rgba
        .chunks_exact(4)
        .any(|px| px[3] < 255);
    if !has_transparency {
        apply_compositor_with_scale(layer_frame, base, cfg, spatial_scale);
        return;
    }
    if layer_frame.width != base.width || layer_frame.height != base.height {
        return;
    }
    let w = layer_frame.width as usize;
    let h = layer_frame.height as usize;
    let edge_step = (spatial_scale.max(0.05).round() as usize).max(1);
    let opacity = cfg.opacity.clamp(0.0, 1.0);
    let thresh = cfg.mask_threshold.clamp(0.0, 1.0);
    let soft = cfg.mask_softness.clamp(0.02, 0.6);
    let blend = cfg.blend;
    let mask_mode = cfg.mask;
    let invert = cfg.invert_mask;
    let src_luma: Option<Vec<f32>> = if mask_mode != CompositorMask::None {
        Some(
            base.rgba
                .par_chunks_exact(4)
                .map(|px| luminance(px[0] as f32 / 255.0, px[1] as f32 / 255.0, px[2] as f32 / 255.0))
                .collect(),
        )
    } else {
        None
    };
    let src_rgba = base.rgba.as_slice();
    let luma_ref = src_luma.as_deref();

    layer_frame
        .rgba
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, out_row)| {
            for x in 0..w {
                let idx = (y * w + x) * 4;
                let di = x * 4;
                let sr = src_rgba[idx] as f32 / 255.0;
                let sg = src_rgba[idx + 1] as f32 / 255.0;
                let sb = src_rgba[idx + 2] as f32 / 255.0;
                let sa = src_rgba[idx + 3] as f32 / 255.0;
                let fr = out_row[di] as f32 / 255.0;
                let fg = out_row[di + 1] as f32 / 255.0;
                let fb = out_row[di + 2] as f32 / 255.0;
                let fa = out_row[di + 3] as f32 / 255.0;

                let mut mask_val = match mask_mode {
                    CompositorMask::None => 1.0,
                    CompositorMask::Highlights => {
                        let l = luma_ref.unwrap()[y * w + x];
                        let t = ((l - (thresh - soft)) / (2.0 * soft)).clamp(0.0, 1.0);
                        t * t * (3.0 - 2.0 * t)
                    }
                    CompositorMask::Shadows => {
                        let l = 1.0 - luma_ref.unwrap()[y * w + x];
                        let t = ((l - (thresh - soft)) / (2.0 * soft)).clamp(0.0, 1.0);
                        t * t * (3.0 - 2.0 * t)
                    }
                    CompositorMask::Edges => {
                        let lum = luma_ref.unwrap();
                        let xm = x.saturating_sub(edge_step);
                        let xp = (x + edge_step).min(w - 1);
                        let ym = y.saturating_sub(edge_step);
                        let yp = (y + edge_step).min(h - 1);
                        let gx = -lum[ym * w + xm] + lum[ym * w + xp]
                            - 2.0 * lum[y * w + xm] + 2.0 * lum[y * w + xp]
                            - lum[yp * w + xm] + lum[yp * w + xp];
                        let gy = -lum[ym * w + xm] - 2.0 * lum[ym * w + x] - lum[ym * w + xp]
                            + lum[yp * w + xm] + 2.0 * lum[yp * w + x] + lum[yp * w + xp];
                        let mag = ((gx * gx + gy * gy).sqrt() * 0.5).clamp(0.0, 1.0);
                        let t = ((mag - (thresh * 0.5 - soft * 0.5)) / soft).clamp(0.0, 1.0);
                        t * t * (3.0 - 2.0 * t)
                    }
                };
                if invert && mask_mode != CompositorMask::None {
                    mask_val = 1.0 - mask_val;
                }
                let eff = (opacity * mask_val * fa).clamp(0.0, 1.0);
                let (br, bg, bb) = match blend {
                    CompositorBlend::Normal => (fr, fg, fb),
                    CompositorBlend::Multiply => (sr * fr, sg * fg, sb * fb),
                    CompositorBlend::Screen => (
                        1.0 - (1.0 - sr) * (1.0 - fr),
                        1.0 - (1.0 - sg) * (1.0 - fg),
                        1.0 - (1.0 - sb) * (1.0 - fb),
                    ),
                    CompositorBlend::Overlay => (overlay_ch(sr, fr), overlay_ch(sg, fg), overlay_ch(sb, fb)),
                    CompositorBlend::Difference => ((sr - fr).abs(), (sg - fg).abs(), (sb - fb).abs()),
                    CompositorBlend::Exclusion => (
                        sr + fr - 2.0 * sr * fr,
                        sg + fg - 2.0 * sg * fg,
                        sb + fb - 2.0 * sb * fb,
                    ),
                };
                out_row[di] = ((sr * (1.0 - eff) + br.clamp(0.0, 1.0) * eff) * 255.0).round() as u8;
                out_row[di + 1] = ((sg * (1.0 - eff) + bg.clamp(0.0, 1.0) * eff) * 255.0).round() as u8;
                out_row[di + 2] = ((sb * (1.0 - eff) + bb.clamp(0.0, 1.0) * eff) * 255.0).round() as u8;
                out_row[di + 3] = ((sa + eff * (1.0 - sa)).clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        });
}

#[inline]
fn ntsc_hash(a: u32, b: u32, seed: u32) -> f32 {
    let mut x = a
        .wrapping_mul(374_761_393)
        .wrapping_add(b.wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(2_147_483_647));
    x = (x ^ (x >> 13)).wrapping_mul(1_274_126_177);
    x ^= x >> 16;
    (x & 0x00FF_FFFF) as f32 / 16_777_215.0
}

#[inline]
fn rgb_to_yiq(rgb: [f32; 3]) -> [f32; 3] {
    let (r, g, b) = (rgb[0], rgb[1], rgb[2]);
    [
        0.299 * r + 0.587 * g + 0.114 * b,
        0.5959 * r - 0.2746 * g - 0.3213 * b,
        0.2115 * r - 0.5227 * g + 0.3112 * b,
    ]
}

#[inline]
fn yiq_to_rgb(yiq: [f32; 3]) -> [f32; 3] {
    let (y, i, q) = (yiq[0], yiq[1], yiq[2]);
    [
        (y + 0.9563 * i + 0.6210 * q).clamp(0.0, 1.0),
        (y - 0.2721 * i - 0.6474 * q).clamp(0.0, 1.0),
        (y - 1.1070 * i + 1.7046 * q).clamp(0.0, 1.0),
    ]
}

/// Phase 2: Authentic analog NTSC composite / VHS tape signal degradation & optional curved CRT.
#[allow(clippy::too_many_arguments)]
fn apply_ntsc_vhs(
    frame: &mut ImageFrame,
    frame_index: u32,
    total_frames: u32,
    chroma_bleed: f32,
    luma_ring: f32,
    dot_crawl: f32,
    tape_jitter: f32,
    head_switch: f32,
    snow: f32,
    crt_curve: f32,
    step_frames: u32,
    carrier_comets: f32,
    s: f32,
) {
    let bleed = chroma_bleed.clamp(0.0, 1.0);
    let ring = luma_ring.clamp(0.0, 1.0);
    let crawl = dot_crawl.clamp(0.0, 1.0);
    let jitter = tape_jitter.clamp(0.0, 1.0);
    let head = head_switch.clamp(0.0, 1.0);
    let snow_amt = snow.clamp(0.0, 1.0);
    let curve = crt_curve.clamp(0.0, 1.0);
    let comets = carrier_comets.clamp(0.0, 1.0);

    if bleed <= 0.001
        && ring <= 0.001
        && crawl <= 0.001
        && jitter <= 0.001
        && head <= 0.001
        && snow_amt <= 0.001
        && curve <= 0.001
        && comets <= 0.001
    {
        return;
    }

    let w = frame.width as usize;
    let h = frame.height as usize;
    if w < 2 || h < 2 {
        return;
    }

    let cadence = step_frames.clamp(1, 6);
    let stepped = frame_index / cadence;
    let cycle_steps = (total_frames.max(1) / cadence).max(1);
    let phase = (stepped as f32 / cycle_steps as f32) * std::f32::consts::TAU;
    let subcarrier_step = (frame_index % 4) as f32 * std::f32::consts::FRAC_PI_2;

    let src = to_float_rgb(frame);
    let mut signal = vec![[0.0f32; 3]; w * h];

    // Canonical resolution scaling: constant ratio across 768px playback, 1600px preview, and 4K+ export
    let canon_w = w as f32 / s;
    let base_scale = (canon_w / 512.0).clamp(0.5, 2.5);
    let res_scale = (base_scale * s).max(0.25);
    let i_radius = ((bleed * 9.0 * res_scale).round() as usize).clamp(0, 256);
    let q_radius = ((bleed * 15.0 * res_scale).round() as usize).clamp(0, 360);
    let chroma_lag = (bleed * 3.0 * res_scale).round() as isize;
    let head_max = (h / 4).max(2).min(h);
    let head_rows = ((h as f32 * (0.025 + head * 0.045)).round() as usize).clamp(2.min(h), head_max);
    let seam_h = (2.0 * s).round().max(2.0) as usize;
    let tear_center = ((phase / std::f32::consts::TAU).rem_euclid(1.0) * h as f32) as isize;
    let dc_step = (s.round() as usize).max(1);

    signal
        .par_chunks_exact_mut(w)
        .enumerate()
        .for_each(|(y, out_row)| {
            let src_row = &src[y * w..(y + 1) * w];

            // --- Stage 1: Per-scanline VHS H-sync jitter & head-switching shift ---
            let yf = y as f32;
            let yf_n = yf / s;
            let vhs_row = yf_n.floor() as u32;
            let mut shift_x = 0.0f32;
            if jitter > 0.001 {
                let slow_wave = (yf_n * 0.024 + phase).sin() * 2.2
                    + (yf_n * 0.071 - phase * 2.0).sin() * 1.1;
                let line_noise = (ntsc_hash(vhs_row, stepped, 101) - 0.5) * 3.6;
                // Gentle rolling VHS tracking band
                let dist_tear = ((y as isize - tear_center).abs()) as f32;
                let tear_env = (1.0 - dist_tear / (14.0 * res_scale)).max(0.0);
                let tear_kick = tear_env * tear_env * (ntsc_hash(vhs_row, stepped, 211) - 0.35) * 18.0;
                shift_x += (slow_wave + line_noise + tear_kick) * jitter * res_scale;
            }

            let mut head_static = 0.0f32;
            if head > 0.001 && y + head_rows >= h {
                let from_bottom = h - 1 - y;
                let norm = 1.0 - (from_bottom as f32 / head_rows as f32); // 0 at top of bar -> 1 at bottom
                let pull = (norm * norm * 24.0 + (ntsc_hash(vhs_row, stepped, 307) - 0.5) * 6.0)
                    * head
                    * res_scale;
                shift_x += pull;
                // Crisp head-switching seam at the top edge of the bar
                if from_bottom + seam_h >= head_rows {
                    head_static = head * 0.55;
                }
            }

            // Build shifted scanline in YIQ space
            let mut y_ch = vec![0.0f32; w];
            let mut i_ch = vec![0.0f32; w];
            let mut q_ch = vec![0.0f32; w];

            for x in 0..w {
                let sx = (x as f32 - shift_x).clamp(0.0, (w - 1) as f32);
                let x0 = sx.floor() as usize;
                let x1 = (x0 + 1).min(w - 1);
                let fx = sx - x0 as f32;
                let p0 = src_row[x0];
                let p1 = src_row[x1];
                let rgb = [
                    p0[0] + (p1[0] - p0[0]) * fx,
                    p0[1] + (p1[1] - p0[1]) * fx,
                    p0[2] + (p1[2] - p0[2]) * fx,
                ];
                let yiq = rgb_to_yiq(rgb);
                y_ch[x] = yiq[0];
                i_ch[x] = yiq[1];
                q_ch[x] = yiq[2];
            }

            // --- Stage 2: Horizontal YIQ chroma low-pass smear (prefix-sum O(W)) ---
            let mut i_blur = vec![0.0f32; w];
            let mut q_blur = vec![0.0f32; w];

            if i_radius > 0 {
                let mut pref_i = vec![0.0f64; w + 1];
                let mut pref_q = vec![0.0f64; w + 1];
                for x in 0..w {
                    pref_i[x + 1] = pref_i[x] + i_ch[x] as f64;
                    pref_q[x + 1] = pref_q[x] + q_ch[x] as f64;
                }
                for x in 0..w {
                    // Causal lag shifts sample center slightly left so chroma bleeds rightward
                    let cx = (x as isize - chroma_lag).clamp(0, (w - 1) as isize) as usize;
                    let il = cx.saturating_sub(i_radius);
                    let ir = (cx + i_radius + 1).min(w);
                    let ql = cx.saturating_sub(q_radius);
                    let qr = (cx + q_radius + 1).min(w);
                    let ib = ((pref_i[ir] - pref_i[il]) / (ir - il).max(1) as f64) as f32;
                    let qb = ((pref_q[qr] - pref_q[ql]) / (qr - ql).max(1) as f64) as f32;
                    i_blur[x] = i_ch[x] * (1.0 - bleed * 0.85) + ib * (bleed * 0.85);
                    q_blur[x] = q_ch[x] * (1.0 - bleed * 0.92) + qb * (bleed * 0.92);
                }
            } else {
                i_blur.copy_from_slice(&i_ch);
                q_blur.copy_from_slice(&q_ch);
            }

            // Optional VHS tape dropout streak on this row (sparse, authentic)
            let dropout_active = snow_amt > 0.02
                && ntsc_hash(vhs_row, stepped, 419) < snow_amt * 0.055;
            let dropout_start = (ntsc_hash(vhs_row, stepped, 431) * w as f32) as usize;
            let dropout_len =
                ((6.0 + ntsc_hash(vhs_row, stepped, 443) * 38.0) * res_scale) as usize;
            let dropout_bright = ntsc_hash(vhs_row, stepped, 457) > 0.35;

            // --- Stage 3: Luma Ringing + 3.58MHz Dot Crawl + Tape Snow ---
            let d1 = (2.0 * res_scale).round().max(1.0) as usize;
            let d2 = (5.0 * res_scale).round().max(2.0) as usize;

            for x in 0..w {
                let mut yv = y_ch[x];
                let mut iv = i_blur[x];
                let mut qv = q_blur[x];
                let xf_n = x as f32 / s;
                let vhs_col = xf_n.floor() as u32;

                // Composite luminance edge ringing (zero effect on flat pure-black areas)
                if ring > 0.001 {
                    let xl1 = x.saturating_sub(d1);
                    let xr1 = (x + d1).min(w - 1);
                    let xl2 = x.saturating_sub(d2);
                    let xr2 = (x + d2).min(w - 1);
                    let avg1 = 0.5 * (y_ch[xl1] + y_ch[xr1]);
                    let avg2 = 0.5 * (y_ch[xl2] + y_ch[xr2]);
                    let overshoot = (yv - avg1) * 0.52 - (yv - avg2) * 0.24;
                    yv = (yv + overshoot * ring).clamp(0.0, 1.0);
                }

                // Animated 3.58MHz subcarrier dot crawl along chroma/luma transitions
                if crawl > 0.001 {
                    let xm = x.saturating_sub(dc_step);
                    let xp = (x + dc_step).min(w - 1);
                    let c_edge = (i_ch[xp] - i_ch[xm]).abs()
                        + (q_ch[xp] - q_ch[xm]).abs()
                        + (y_ch[xp] - y_ch[xm]).abs() * 0.55;
                    if c_edge > 0.025 {
                        let carrier = (xf_n * std::f32::consts::FRAC_PI_2
                            + yf_n * std::f32::consts::FRAC_PI_2
                            + subcarrier_step)
                            .sin();
                        let mod_amt = (c_edge * 1.6).min(1.0) * crawl;
                        yv = (yv + carrier * 0.14 * mod_amt).clamp(0.0, 1.0);
                        iv += carrier * 0.10 * mod_amt;
                        qv -= carrier * 0.08 * mod_amt;
                    }
                }

                // VHS head-switch seam static
                if head_static > 0.01 {
                    let h_n = ntsc_hash(vhs_col, vhs_row, stepped.wrapping_add(509));
                    if h_n > 0.62 {
                        yv = (yv + (h_n - 0.5) * head_static).clamp(0.0, 1.0);
                        iv *= 0.25;
                        qv *= 0.25;
                    }
                }

                // Analog snow & horizontal tape dropouts
                if snow_amt > 0.005 {
                    if dropout_active && x >= dropout_start && x < dropout_start + dropout_len {
                        let t = (x - dropout_start) as f32 / dropout_len.max(1) as f32;
                        let env = (1.0 - t).powf(0.6);
                        if dropout_bright {
                            yv = (yv + env * (0.55 + snow_amt * 0.45)).clamp(0.0, 1.0);
                            iv *= 1.0 - env * 0.8;
                            qv *= 1.0 - env * 0.8;
                        } else {
                            yv *= 1.0 - env * 0.85;
                        }
                    } else if yv > 0.015 || snow_amt > 0.35 {
                        // Gentle luminance-weighted composite grain (keeps low-snow black voids clean)
                        let gate = if snow_amt > 0.35 {
                            ((snow_amt - 0.35) / 0.65).max((yv * 5.0).min(1.0))
                        } else {
                            (yv * 5.0).min(1.0)
                        };
                        let n = (ntsc_hash(vhs_col, vhs_row, stepped.wrapping_add(613)) - 0.5)
                            * 0.16
                            * snow_amt
                            * gate;
                        yv = (yv + n).clamp(0.0, 1.0);
                    }
                }

                // FM carrier-loss comets shooting rightward off steep bright edges
                if comets > 0.001 {
                    let comet_step = (2.75 * res_scale).max(1.0);
                    let mut best_comet = 0.0f32;
                    let mut best_decay = 0.0f32;
                    for k in 1..=16usize {
                        let back = (k as f32 * comet_step).round() as usize;
                        if back > x {
                            break;
                        }
                        let xk = x - back;
                        let xk_prev = xk.saturating_sub(d1);
                        let yk = y_ch[xk];
                        let edge = yk - y_ch[xk_prev];
                        if yk > 0.52 && edge > 0.14 {
                            let trigger = ntsc_hash(vhs_row, (xk as f32 / s).floor() as u32, stepped.wrapping_add(733));
                            if trigger < 0.25 + 0.70 * comets {
                                let t_c = k as f32 / 16.0;
                                let decay = (-t_c * (3.6 - 1.5 * comets)).exp();
                                let strength = ((edge - 0.14) * 2.4).min(1.0) * comets * decay;
                                if strength > best_comet {
                                    best_comet = strength;
                                    best_decay = t_c;
                                }
                            }
                        }
                    }
                    if best_comet > 0.005 {
                        let core = (1.0 - best_decay * 2.2).clamp(0.0, 1.0);
                        yv = (yv + best_comet * (0.72 + 0.28 * core)).clamp(0.0, 1.0);
                        iv += best_comet * 0.34 * (1.0 - core * 0.75);
                        qv += best_comet * 0.14 * (1.0 - core * 0.75);
                    }
                }

                out_row[x] = yiq_to_rgb([yv, iv, qv]);
            }
        });

    // --- Stage 4: Optional Curved CRT Barrel Warp, Phosphor Scanlines & Corner Vignette ---
    if curve > 0.005 {
        let mut warped = vec![[0.0f32; 3]; w * h];
        let wf = (w - 1) as f32;
        let hf = (h - 1) as f32;
        let k = curve * 0.18;
        let scan_depth = curve * 0.28;
        let vig_strength = curve * 0.42;
        let scan_div = s.max(1.0);

        warped
            .par_chunks_exact_mut(w)
            .enumerate()
            .for_each(|(y, out_row)| {
                let v = (y as f32 / hf) * 2.0 - 1.0;
                // Crisp horizontal CRT phosphor scanline groove (scales cleanly above 1600px without moiré)
                let scan_wave = 0.5 + 0.5 * ((y as f32 / scan_div) * std::f32::consts::PI).cos();
                let scan_mul = 1.0 - scan_depth * (1.0 - scan_wave);

                for x in 0..w {
                    let u = (x as f32 / wf) * 2.0 - 1.0;
                    let r2 = u * u + v * v;
                    let scale = 1.0 + k * r2;
                    let su = u * scale;
                    let sv = v * scale;

                    if su.abs() > 1.0 || sv.abs() > 1.0 {
                        out_row[x] = [0.0, 0.0, 0.0];
                        continue;
                    }

                    let sx = (su * 0.5 + 0.5) * wf;
                    let sy = (sv * 0.5 + 0.5) * hf;
                    let x0 = sx.floor() as usize;
                    let y0 = sy.floor() as usize;
                    let x1 = (x0 + 1).min(w - 1);
                    let y1 = (y0 + 1).min(h - 1);
                    let fx = sx - x0 as f32;
                    let fy = sy - y0 as f32;

                    let c00 = signal[y0 * w + x0];
                    let c10 = signal[y0 * w + x1];
                    let c01 = signal[y1 * w + x0];
                    let c11 = signal[y1 * w + x1];

                    let mut rgb = [0.0f32; 3];
                    for c in 0..3 {
                        let top = c00[c] + (c10[c] - c00[c]) * fx;
                        let bot = c01[c] + (c11[c] - c01[c]) * fx;
                        rgb[c] = top + (bot - top) * fy;
                    }

                    // Rounded CRT bezel corner falloff + subtle phosphor bloom on highlights
                    let edge_x = (1.0 - su.abs()).min(1.0);
                    let edge_y = (1.0 - sv.abs()).min(1.0);
                    let bezel = ((edge_x * 16.0).min(1.0) * (edge_y * 16.0).min(1.0)).powf(0.5);
                    let vig = (1.0 - vig_strength * (r2 * 0.42).min(1.0)) * bezel;
                    let lum = luminance(rgb[0], rgb[1], rgb[2]);
                    // Bright phosphor beams expand slightly across scanline gaps
                    let eff_scan = scan_mul + (1.0 - scan_mul) * lum * 0.45;
                    let gain = eff_scan * vig * (1.0 + curve * 0.08);

                    out_row[x] = [
                        (rgb[0] * gain).clamp(0.0, 1.0),
                        (rgb[1] * gain).clamp(0.0, 1.0),
                        (rgb[2] * gain).clamp(0.0, 1.0),
                    ];
                }
            });

        write_float_rgb(frame, &warped);
    } else {
        write_float_rgb(frame, &signal);
    }
}

// =========================================================================
// Phase 4 Post-FX: Displacement, Thermal, LowPoly (BlobTrack HUD in hud.rs)
// =========================================================================

#[inline]
fn disp_value_noise(x: f32, y: f32, seed: u32) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let a = ntsc_hash(ix as u32, iy as u32, seed);
    let b = ntsc_hash((ix + 1) as u32, iy as u32, seed);
    let c = ntsc_hash(ix as u32, (iy + 1) as u32, seed);
    let d = ntsc_hash((ix + 1) as u32, (iy + 1) as u32, seed);
    let top = a + (b - a) * ux;
    let bot = c + (d - c) * ux;
    (top + (bot - top) * uy) * 2.0 - 1.0
}

#[inline]
fn sample_rgb_bilinear(src: &[[f32; 3]], w: usize, h: usize, x: f32, y: f32) -> [f32; 3] {
    let sx = x.clamp(0.0, (w - 1) as f32);
    let sy = y.clamp(0.0, (h - 1) as f32);
    let x0 = sx.floor() as usize;
    let y0 = sy.floor() as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = sx - x0 as f32;
    let fy = sy - y0 as f32;
    let c00 = src[y0 * w + x0];
    let c10 = src[y0 * w + x1];
    let c01 = src[y1 * w + x0];
    let c11 = src[y1 * w + x1];
    let mut out = [0.0f32; 3];
    for c in 0..3 {
        let top = c00[c] + (c10[c] - c00[c]) * fx;
        let bot = c01[c] + (c11[c] - c01[c]) * fx;
        out[c] = top + (bot - top) * fy;
    }
    out
}

/// Optical Displacement FX: Fluted/Reeded Glass, Liquid Warp, Concentric Ripple, and Kaleidoscope.
#[allow(clippy::too_many_arguments)]
fn apply_displacement(
    frame: &mut ImageFrame,
    frame_index: u32,
    total_frames: u32,
    mode: DisplacementMode,
    strength: f32,
    scale: f32,
    angle: f32,
    speed: f32,
    refract_chroma: f32,
    s: f32,
) {
    let amt = strength.clamp(0.0, 1.0);
    if amt <= 0.002 {
        return;
    }
    let w = frame.width as usize;
    let h = frame.height as usize;
    if w < 2 || h < 2 {
        return;
    }

    let src = to_float_rgb(frame);
    let mut dst = vec![[0.0f32; 3]; w * h];

    let total = total_frames.max(1) as f32;
    let phase = ((frame_index % total_frames.max(1)) as f32 / total)
        * std::f32::consts::TAU
        * speed.clamp(0.0, 4.0);
    let base_sc = scale.clamp(4.0, 96.0);
    let sc = (base_sc * s).clamp(2.0, 512.0);
    let rad = angle.to_radians();
    let (sin_a, cos_a) = rad.sin_cos();
    let chroma = refract_chroma.clamp(0.0, 1.0);
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;

    dst.par_chunks_exact_mut(w)
        .enumerate()
        .for_each(|(y, out_row)| {
            let yf = y as f32;
            for x in 0..w {
                let xf = x as f32;
                let (dx, dy, flute_spec) = match mode {
                    DisplacementMode::FlutedGlass => {
                        let u = (xf - cx) * cos_a + (yf - cy) * sin_a;
                        let flute_phase = (u / sc + phase / std::f32::consts::TAU).rem_euclid(1.0);
                        // Cylindrical glass lens refraction profile per reed
                        let lens = (flute_phase * std::f32::consts::TAU - std::f32::consts::PI).sin();
                        let off = lens * sc * amt * 0.62;
                        let spec = (flute_phase - 0.5).abs().powf(4.0) * 0.35 * amt;
                        (off * cos_a, off * sin_a, spec)
                    }
                    DisplacementMode::Liquid => {
                        let inv_s = 1.0 / (sc * 1.4);
                        let ox = phase.cos() * 0.65;
                        let oy = phase.sin() * 0.65;
                        let n1 = disp_value_noise(xf * inv_s + ox, yf * inv_s + oy, 31);
                        let n2 = disp_value_noise(xf * inv_s - oy + 11.4, yf * inv_s + ox - 5.2, 73);
                        let amp = sc * amt * 0.85;
                        (n1 * amp, n2 * amp, 0.0)
                    }
                    DisplacementMode::Ripple => {
                        let rx = xf - cx;
                        let ry = yf - cy;
                        let r = (rx * rx + ry * ry).sqrt().max(1.0);
                        let wave = (r / sc * std::f32::consts::TAU - phase).sin();
                        let amp = wave * sc * amt * 0.36;
                        ((rx / r) * amp, (ry / r) * amp, 0.0)
                    }
                    DisplacementMode::Kaleidoscope => {
                        let rx = xf - cx;
                        let ry = yf - cy;
                        let r = (rx * rx + ry * ry).sqrt();
                        let sectors = (base_sc / 6.0).round().clamp(3.0, 16.0);
                        let wedge = std::f32::consts::TAU / sectors;
                        let mut theta = (ry.atan2(rx) + rad + phase * 0.25).rem_euclid(wedge);
                        if theta > wedge * 0.5 {
                            theta = wedge - theta;
                        }
                        let kx = cx + r * (theta - rad).cos();
                        let ky = cy + r * (theta - rad).sin();
                        let mx = (kx - xf) * amt;
                        let my = (ky - yf) * amt;
                        (mx, my, 0.0)
                    }
                };

                let mut col = if chroma > 0.01 {
                    let spread = 1.0 + chroma * 0.45;
                    let c_r = sample_rgb_bilinear(&src, w, h, xf + dx * spread, yf + dy * spread);
                    let c_g = sample_rgb_bilinear(&src, w, h, xf + dx, yf + dy);
                    let c_b = sample_rgb_bilinear(&src, w, h, xf + dx / spread, yf + dy / spread);
                    [c_r[0], c_g[1], c_b[2]]
                } else {
                    sample_rgb_bilinear(&src, w, h, xf + dx, yf + dy)
                };

                // Subtle glass-rib highlight gated by local luminance so pure black stays pure black
                if flute_spec > 0.002 {
                    let lum = luminance(col[0], col[1], col[2]);
                    let boost = flute_spec * (lum * 2.4).min(1.0);
                    col[0] = (col[0] + boost).clamp(0.0, 1.0);
                    col[1] = (col[1] + boost).clamp(0.0, 1.0);
                    col[2] = (col[2] + boost).clamp(0.0, 1.0);
                }

                out_row[x] = col;
            }
        });

    write_float_rgb(frame, &dst);
}

#[inline]
fn sample_ramp_5(stops: [[f32; 3]; 5], t: f32) -> [f32; 3] {
    let x = t.clamp(0.0, 1.0) * 4.0;
    let i = (x.floor() as usize).min(3);
    let f = x - i as f32;
    [
        stops[i][0] + (stops[i + 1][0] - stops[i][0]) * f,
        stops[i][1] + (stops[i + 1][1] - stops[i][1]) * f,
        stops[i][2] + (stops[i + 1][2] - stops[i][2]) * f,
    ]
}

/// False-color FLIR / Infrared / Acid Chrome / Solarize / Cobalt Heat thermal remapping.
fn apply_thermal(
    frame: &mut ImageFrame,
    palette: ThermalPalette,
    shift: f32,
    contrast: f32,
    contours: f32,
    mix: f32,
    preserve_black: bool,
) {
    let m = mix.clamp(0.0, 1.0);
    if m <= 0.002 {
        return;
    }
    let c = contrast.clamp(0.4, 2.5);
    let sh = shift.clamp(-1.0, 1.0);
    let cont = contours.clamp(0.0, 1.0);

    const FLIR_IRON: [[f32; 3]; 5] = [
        [0.04, 0.02, 0.18],
        [0.36, 0.05, 0.56],
        [0.82, 0.14, 0.24],
        [0.99, 0.62, 0.06],
        [1.00, 0.98, 0.88],
    ];
    const INFRARED: [[f32; 3]; 5] = [
        [0.02, 0.04, 0.24],
        [0.02, 0.58, 0.92],
        [0.14, 0.92, 0.36],
        [0.98, 0.94, 0.12],
        [0.98, 0.14, 0.16],
    ];
    const ACID_CHROME: [[f32; 3]; 5] = [
        [0.03, 0.04, 0.06],
        [0.24, 0.30, 0.38],
        [0.86, 0.90, 0.94],
        [0.82, 1.00, 0.26],
        [1.00, 1.00, 1.00],
    ];
    const COBALT_HEAT: [[f32; 3]; 5] = [
        [0.02, 0.04, 0.14],
        [0.08, 0.24, 0.72],
        [0.18, 0.82, 0.96],
        [0.98, 0.66, 0.42],
        [1.00, 0.96, 0.78],
    ];

    frame.rgba.par_chunks_exact_mut(4).for_each(|px| {
        let sr = px[0] as f32 / 255.0;
        let sg = px[1] as f32 / 255.0;
        let sb = px[2] as f32 / 255.0;
        let lum = luminance(sr, sg, sb);

        let void_gate = if preserve_black {
            ((lum - 0.012) / 0.045).clamp(0.0, 1.0)
        } else {
            1.0
        };
        if void_gate <= 1e-4 {
            return;
        }

        let temp_raw = ((lum - 0.5) * c + 0.5 + sh * 0.5).clamp(0.0, 1.0);
        let mut mapped = match palette {
            ThermalPalette::FlirIron => sample_ramp_5(FLIR_IRON, temp_raw),
            ThermalPalette::Infrared => sample_ramp_5(INFRARED, temp_raw),
            ThermalPalette::AcidChrome => sample_ramp_5(ACID_CHROME, temp_raw),
            ThermalPalette::CobaltHeat => sample_ramp_5(COBALT_HEAT, temp_raw),
            ThermalPalette::Solarize => {
                // Sabattier solarization curve with metallic iridescence
                let fold = (temp_raw * std::f32::consts::PI * 2.0).sin().abs();
                let r = (fold * 1.15).clamp(0.0, 1.0);
                let g = ((temp_raw * std::f32::consts::PI * 2.0 + 1.1).sin().abs() * 0.95)
                    .clamp(0.0, 1.0);
                let b = ((temp_raw * std::f32::consts::PI * 2.0 + 2.3).cos().abs() * 1.1)
                    .clamp(0.0, 1.0);
                [r, g, b]
            }
        };

        // Topographic isotherm contour bands
        if cont > 0.01 {
            let band_pos = (temp_raw * 9.0).fract();
            let edge = ((0.06 - band_pos.min(1.0 - band_pos)) / 0.06).clamp(0.0, 1.0);
            let line = edge * cont;
            mapped[0] *= 1.0 - line * 0.72;
            mapped[1] *= 1.0 - line * 0.72;
            mapped[2] *= 1.0 - line * 0.72;
        }

        let eff = m * void_gate;
        px[0] = ((sr * (1.0 - eff) + mapped[0] * eff).clamp(0.0, 1.0) * 255.0).round() as u8;
        px[1] = ((sg * (1.0 - eff) + mapped[1] * eff).clamp(0.0, 1.0) * 255.0).round() as u8;
        px[2] = ((sb * (1.0 - eff) + mapped[2] * eff).clamp(0.0, 1.0) * 255.0).round() as u8;
    });
}

/// Feature-snapped Voronoi crystal / low-poly triangulation with optional wireframe mesh.
#[allow(clippy::too_many_arguments)]
fn apply_low_poly(
    frame: &mut ImageFrame,
    cell_size: f32,
    jitter: f32,
    edge_weight: f32,
    wireframe: f32,
    wire_color: Option<[u8; 3]>,
    mix: f32,
    spatial_scale: f32,
) {
    let m = mix.clamp(0.0, 1.0);
    if m <= 0.002 {
        return;
    }
    let w = frame.width as usize;
    let h = frame.height as usize;
    if w < 8 || h < 8 {
        return;
    }

    let cell = (cell_size.clamp(8.0, 80.0) * spatial_scale).clamp(4.0, 400.0);
    let jit = jitter.clamp(0.0, 1.0);
    let ew = edge_weight.clamp(0.0, 1.0);
    let wf_amt = wireframe.clamp(0.0, 1.0);

    let src = to_float_rgb(frame);
    let gx_cnt = ((w as f32 / cell).ceil() as usize).max(2);
    let gy_cnt = ((h as f32 / cell).ceil() as usize).max(2);

    // Optional Sobel edge magnitude map for feature-snapping crystal vertices
    let edges: Option<Vec<f32>> = if ew > 0.05 {
        let lums: Vec<f32> = src
            .par_iter()
            .map(|p| luminance(p[0], p[1], p[2]))
            .collect();
        let mut mag = vec![0.0f32; w * h];
        mag.par_chunks_exact_mut(w)
            .enumerate()
            .for_each(|(y, row)| {
                let ym = y.saturating_sub(1);
                let yp = (y + 1).min(h - 1);
                for x in 0..w {
                    let xm = x.saturating_sub(1);
                    let xp = (x + 1).min(w - 1);
                    let gx = -lums[ym * w + xm] + lums[ym * w + xp]
                        - 2.0 * lums[y * w + xm]
                        + 2.0 * lums[y * w + xp]
                        - lums[yp * w + xm]
                        + lums[yp * w + xp];
                    let gy = -lums[ym * w + xm] - 2.0 * lums[ym * w + x] - lums[ym * w + xp]
                        + lums[yp * w + xm]
                        + 2.0 * lums[yp * w + x]
                        + lums[yp * w + xp];
                    row[x] = (gx * gx + gy * gy).sqrt();
                }
            });
        Some(mag)
    } else {
        None
    };

    // Place one crystal seed per grid cell, optionally snapping toward strongest local contour
    let mut seeds = vec![[0.0f32; 2]; gx_cnt * gy_cnt];
    for cy in 0..gy_cnt {
        for cx in 0..gx_cnt {
            let h1 = ntsc_hash(cx as u32, cy as u32, 701);
            let h2 = ntsc_hash(cx as u32, cy as u32, 709);
            let mut sx = ((cx as f32 + 0.5 + (h1 - 0.5) * 0.86 * jit) * cell)
                .clamp(0.0, (w - 1) as f32);
            let mut sy = ((cy as f32 + 0.5 + (h2 - 0.5) * 0.86 * jit) * cell)
                .clamp(0.0, (h - 1) as f32);

            if let Some(em) = &edges {
                let x0 = (cx as f32 * cell) as usize;
                let y0 = (cy as f32 * cell) as usize;
                let x1 = (((cx + 1) as f32 * cell) as usize).min(w);
                let y1 = (((cy + 1) as f32 * cell) as usize).min(h);
                let stride = ((cell / 5.0).round() as usize).max(1);
                let mut best_e = 0.08f32;
                let mut bx = sx;
                let mut by = sy;
                for py in (y0..y1).step_by(stride) {
                    for px in (x0..x1).step_by(stride) {
                        let e = em[py * w + px];
                        if e > best_e {
                            best_e = e;
                            bx = px as f32;
                            by = py as f32;
                        }
                    }
                }
                sx = sx * (1.0 - ew) + bx * ew;
                sy = sy * (1.0 - ew) + by * ew;
            }

            seeds[cy * gx_cnt + cx] = [sx, sy];
        }
    }

    // Pass 1: Assign every pixel to nearest crystal facet and record border distance (d2 - d1)
    let mut owner = vec![0usize; w * h];
    let mut border_dist = vec![0.0f32; w * h];

    owner
        .par_chunks_exact_mut(w)
        .zip(border_dist.par_chunks_exact_mut(w))
        .enumerate()
        .for_each(|(y, (own_row, bd_row))| {
            let yf = y as f32;
            let cy = ((yf / cell) as usize).min(gy_cnt - 1);
            let cy0 = cy.saturating_sub(1);
            let cy1 = (cy + 1).min(gy_cnt - 1);

            for x in 0..w {
                let xf = x as f32;
                let cx = ((xf / cell) as usize).min(gx_cnt - 1);
                let cx0 = cx.saturating_sub(1);
                let cx1 = (cx + 1).min(gx_cnt - 1);

                let mut d1 = f32::MAX;
                let mut d2 = f32::MAX;
                let mut id1 = 0usize;

                for ny in cy0..=cy1 {
                    for nx in cx0..=cx1 {
                        let si = ny * gx_cnt + nx;
                        let s = seeds[si];
                        let d = ((xf - s[0]).powi(2) + (yf - s[1]).powi(2)).sqrt();
                        if d < d1 {
                            d2 = d1;
                            d1 = d;
                            id1 = si;
                        } else if d < d2 {
                            d2 = d;
                        }
                    }
                }
                own_row[x] = id1;
                bd_row[x] = (d2 - d1).max(0.0);
            }
        });

    // Pass 2: Average RGB color per crystal facet
    let num_cells = gx_cnt * gy_cnt;
    let mut sum_rgb = vec![[0.0f64; 3]; num_cells];
    let mut cnt = vec![0u32; num_cells];
    for (i, &cell_id) in owner.iter().enumerate() {
        let p = src[i];
        sum_rgb[cell_id][0] += p[0] as f64;
        sum_rgb[cell_id][1] += p[1] as f64;
        sum_rgb[cell_id][2] += p[2] as f64;
        cnt[cell_id] += 1;
    }

    let facet_colors: Vec<[f32; 3]> = (0..num_cells)
        .map(|i| {
            let n = cnt[i].max(1) as f64;
            [
                (sum_rgb[i][0] / n) as f32,
                (sum_rgb[i][1] / n) as f32,
                (sum_rgb[i][2] / n) as f32,
            ]
        })
        .collect();

    let wire_rgb = wire_color.map(|c| [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0]);

    // Pass 3: Render faceted crystal mesh + crisp anti-aliased wireframe edges
    let mut dst = vec![[0.0f32; 3]; w * h];
    dst.par_chunks_exact_mut(w)
        .enumerate()
        .for_each(|(y, out_row)| {
            let base = y * w;
            for x in 0..w {
                let idx = base + x;
                let s = src[idx];
                let mut fcol = facet_colors[owner[idx]];

                if wf_amt > 0.01 {
                    let bd = border_dist[idx];
                    let wire_w = (1.4 * spatial_scale).max(1.0);
                    let edge_a = ((wire_w - bd) / wire_w).clamp(0.0, 1.0) * wf_amt;
                    if edge_a > 0.005 {
                        // Gate wireframe subtly on pure black voids so background stays clean
                        let lum = luminance(fcol[0], fcol[1], fcol[2]);
                        let gate = ((lum - 0.01) / 0.04).clamp(0.0, 1.0);
                        let eff_w = edge_a * gate;
                        let wc = wire_rgb.unwrap_or_else(|| {
                            if lum > 0.45 {
                                [fcol[0] * 0.55, fcol[1] * 0.55, fcol[2] * 0.55]
                            } else {
                                [
                                    (fcol[0] + 0.28).min(1.0),
                                    (fcol[1] + 0.28).min(1.0),
                                    (fcol[2] + 0.28).min(1.0),
                                ]
                            }
                        });
                        fcol[0] = fcol[0] * (1.0 - eff_w) + wc[0] * eff_w;
                        fcol[1] = fcol[1] * (1.0 - eff_w) + wc[1] * eff_w;
                        fcol[2] = fcol[2] * (1.0 - eff_w) + wc[2] * eff_w;
                    }
                }

                out_row[x] = [
                    s[0] * (1.0 - m) + fcol[0] * m,
                    s[1] * (1.0 - m) + fcol[1] * m,
                    s[2] * (1.0 - m) + fcol[2] * m,
                ];
            }
        });

    write_float_rgb(frame, &dst);
}

// =========================================================================
// Phase 5 Post-FX: Masked Pixel Sort, Slit-Scan, Optical-Flow Datamosh, Feedback Loop
// =========================================================================

#[inline]
fn pixel_sort_metric(px: [u8; 4], key: PixelSortKey) -> f32 {
    let r = px[0] as f32 / 255.0;
    let g = px[1] as f32 / 255.0;
    let b = px[2] as f32 / 255.0;
    match key {
        PixelSortKey::Luminance => luminance(r, g, b),
        PixelSortKey::Red => r,
        PixelSortKey::Saturation => {
            let max_c = r.max(g).max(b);
            let min_c = r.min(g).min(b);
            if max_c > 1e-5 {
                (max_c - min_c) / max_c
            } else {
                0.0
            }
        }
        PixelSortKey::Hue => {
            let max_c = r.max(g).max(b);
            let min_c = r.min(g).min(b);
            let d = max_c - min_c;
            if d < 1e-5 {
                0.0
            } else if (max_c - r).abs() < 1e-5 {
                ((g - b) / d).rem_euclid(6.0) / 6.0
            } else if (max_c - g).abs() < 1e-5 {
                ((b - r) / d + 2.0) / 6.0
            } else {
                ((r - g) / d + 4.0) / 6.0
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn sort_pixel_line(
    line: &mut [[u8; 4]],
    key: PixelSortKey,
    low: f32,
    high: f32,
    reverse: bool,
    span_break: f32,
    seed: u32,
    s: f32,
) {
    let n = line.len();
    let mut i = 0usize;
    let brk = span_break.clamp(0.0, 1.0) * 0.14;
    let canon_seed = (seed as f32 / s).floor() as u32;
    while i < n {
        let lum_i = luminance(
            line[i][0] as f32 / 255.0,
            line[i][1] as f32 / 255.0,
            line[i][2] as f32 / 255.0,
        );
        if lum_i < low || lum_i > high {
            i += 1;
            continue;
        }
        let start = i;
        let mut prev_canon_i = (i as f32 / s).floor() as u32;
        i += 1;
        while i < n {
            let lum_c = luminance(
                line[i][0] as f32 / 255.0,
                line[i][1] as f32 / 255.0,
                line[i][2] as f32 / 255.0,
            );
            if lum_c < low || lum_c > high {
                break;
            }
            if brk > 0.002 {
                let canon_i = (i as f32 / s).floor() as u32;
                if canon_i != prev_canon_i {
                    prev_canon_i = canon_i;
                    if ntsc_hash(canon_i, canon_seed, 811) < brk {
                        break;
                    }
                }
            }
            i += 1;
        }
        if i - start >= 2 {
            let span = &mut line[start..i];
            if reverse {
                span.sort_unstable_by(|a, b| {
                    pixel_sort_metric(*b, key).total_cmp(&pixel_sort_metric(*a, key))
                });
            } else {
                span.sort_unstable_by(|a, b| {
                    pixel_sort_metric(*a, key).total_cmp(&pixel_sort_metric(*b, key))
                });
            }
        }
    }
}

/// Masked Pixel Sorting along Horizontal, Vertical, Diagonal, or Radial axes.
#[allow(clippy::too_many_arguments)]
fn apply_pixel_sort(
    frame: &mut ImageFrame,
    frame_index: u32,
    total_frames: u32,
    axis: PixelSortAxis,
    sort_by: PixelSortKey,
    low_threshold: f32,
    high_threshold: f32,
    reverse: bool,
    span_break: f32,
    drift_speed: f32,
    mix: f32,
    s: f32,
) {
    let m = mix.clamp(0.0, 1.0);
    if m <= 0.002 {
        return;
    }
    let w = frame.width as usize;
    let h = frame.height as usize;
    if w < 2 || h < 2 {
        return;
    }

    let total = total_frames.max(1) as f32;
    let phase = ((frame_index % total_frames.max(1)) as f32 / total)
        * std::f32::consts::TAU
        * drift_speed.clamp(0.0, 4.0);
    let drift = if drift_speed > 0.01 {
        phase.sin() * 0.14
    } else {
        0.0
    };
    let low = (low_threshold + drift).clamp(0.0, 0.94);
    let high = (high_threshold + drift).clamp(low + 0.04, 1.0);

    let orig = frame.rgba.clone();
    let mut sorted = orig.clone();

    match axis {
        PixelSortAxis::Horizontal => {
            sorted
                .par_chunks_exact_mut(w * 4)
                .enumerate()
                .for_each(|(y, row)| {
                    let mut line: Vec<[u8; 4]> = row
                        .chunks_exact(4)
                        .map(|p| [p[0], p[1], p[2], p[3]])
                        .collect();
                    sort_pixel_line(&mut line, sort_by, low, high, reverse, span_break, y as u32, s);
                    for (x, px) in line.into_iter().enumerate() {
                        let di = x * 4;
                        row[di..di + 4].copy_from_slice(&px);
                    }
                });
        }
        PixelSortAxis::Vertical => {
            let cols: Vec<Vec<[u8; 4]>> = (0..w)
                .into_par_iter()
                .map(|x| {
                    let mut line: Vec<[u8; 4]> = (0..h)
                        .map(|y| {
                            let idx = (y * w + x) * 4;
                            [orig[idx], orig[idx + 1], orig[idx + 2], orig[idx + 3]]
                        })
                        .collect();
                    sort_pixel_line(&mut line, sort_by, low, high, reverse, span_break, x as u32, s);
                    line
                })
                .collect();
            for (x, col) in cols.into_iter().enumerate() {
                for (y, px) in col.into_iter().enumerate() {
                    let idx = (y * w + x) * 4;
                    sorted[idx..idx + 4].copy_from_slice(&px);
                }
            }
        }
        PixelSortAxis::Diagonal => {
            let num_diags = w + h - 1;
            let diags: Vec<Vec<(usize, usize, [u8; 4])>> = (0..num_diags)
                .into_par_iter()
                .map(|d| {
                    let mut coords = Vec::new();
                    let mut line = Vec::new();
                    let x_start = d.saturating_sub(h - 1);
                    let x_end = d.min(w - 1);
                    for x in x_start..=x_end {
                        let y = d - x;
                        let idx = (y * w + x) * 4;
                        coords.push((x, y));
                        line.push([orig[idx], orig[idx + 1], orig[idx + 2], orig[idx + 3]]);
                    }
                    sort_pixel_line(&mut line, sort_by, low, high, reverse, span_break, d as u32, s);
                    coords
                        .into_iter()
                        .zip(line)
                        .map(|((x, y), px)| (x, y, px))
                        .collect()
                })
                .collect();
            for diag in diags {
                for (x, y, px) in diag {
                    let idx = (y * w + x) * 4;
                    sorted[idx..idx + 4].copy_from_slice(&px);
                }
            }
        }
        PixelSortAxis::Radial => {
            let cx = w as f32 * 0.5;
            let cy = h as f32 * 0.5;
            let max_r = (cx * cx + cy * cy).sqrt().ceil() as usize;
            let num_rays = (w.max(h) * 3).clamp(360, 12000);
            for ray in 0..num_rays {
                let ang = (ray as f32 / num_rays as f32) * std::f32::consts::TAU;
                let (sa, ca) = ang.sin_cos();
                let mut coords = Vec::with_capacity(max_r);
                let mut line = Vec::with_capacity(max_r);
                let mut last = (usize::MAX, usize::MAX);
                for r in 0..max_r {
                    let x = (cx + r as f32 * ca).round() as isize;
                    let y = (cy + r as f32 * sa).round() as isize;
                    if x < 0 || y < 0 || x >= w as isize || y >= h as isize {
                        break;
                    }
                    let ux = x as usize;
                    let uy = y as usize;
                    if (ux, uy) == last {
                        continue;
                    }
                    last = (ux, uy);
                    let idx = (uy * w + ux) * 4;
                    coords.push((ux, uy));
                    line.push([orig[idx], orig[idx + 1], orig[idx + 2], orig[idx + 3]]);
                }
                sort_pixel_line(&mut line, sort_by, low, high, reverse, span_break, ray as u32, s);
                for ((ux, uy), px) in coords.into_iter().zip(line) {
                    let idx = (uy * w + ux) * 4;
                    sorted[idx..idx + 4].copy_from_slice(&px);
                }
            }
        }
    }

    if m >= 0.999 {
        frame.rgba = sorted;
    } else {
        frame
            .rgba
            .par_chunks_exact_mut(4)
            .zip(orig.par_chunks_exact(4))
            .zip(sorted.par_chunks_exact(4))
            .for_each(|((dst, o), s)| {
                dst[0] = (o[0] as f32 * (1.0 - m) + s[0] as f32 * m).round() as u8;
                dst[1] = (o[1] as f32 * (1.0 - m) + s[1] as f32 * m).round() as u8;
                dst[2] = (o[2] as f32 * (1.0 - m) + s[2] as f32 * m).round() as u8;
            });
    }
}

#[inline]
fn sample_frame_scaled_rgb(src: &ImageFrame, u: f32, v: f32) -> [f32; 3] {
    let sx = (u.clamp(0.0, 1.0) * (src.width.saturating_sub(1)) as f32).round() as usize;
    let sy = (v.clamp(0.0, 1.0) * (src.height.saturating_sub(1)) as f32).round() as usize;
    let idx = (sy * src.width as usize + sx) * 4;
    [
        src.rgba[idx] as f32 / 255.0,
        src.rgba[idx + 1] as f32 / 255.0,
        src.rgba[idx + 2] as f32 / 255.0,
    ]
}

/// Multi-frame temporal Slit-Scan (with smooth spatial-temporal fallback on single-frame stills).
#[allow(clippy::too_many_arguments)]
fn apply_slit_scan(
    frame: &mut ImageFrame,
    frame_index: u32,
    total_frames: u32,
    mode: SlitScanMode,
    time_depth: f32,
    frequency: f32,
    speed: f32,
    mix: f32,
    video_ctx: Option<&VideoFrameContext<'_>>,
) {
    let m = mix.clamp(0.0, 1.0);
    let depth = time_depth.clamp(0.0, 1.0);
    if m <= 0.002 || depth <= 0.002 {
        return;
    }

    let w = frame.width as usize;
    let h = frame.height as usize;
    let src = to_float_rgb(frame);
    let mut dst = vec![[0.0f32; 3]; w * h];

    let total = total_frames.max(1) as f32;
    let phase = ((frame_index % total_frames.max(1)) as f32 / total)
        * std::f32::consts::TAU
        * speed.clamp(0.0, 4.0);
    let freq = frequency.clamp(0.5, 8.0);
    let wf = (w - 1).max(1) as f32;
    let hf = (h - 1).max(1) as f32;

    let video_frames = video_ctx
        .map(|ctx| ctx.video_frames)
        .filter(|vf| vf.len() > 1);

    dst.par_chunks_exact_mut(w)
        .enumerate()
        .for_each(|(y, out_row)| {
            let v = y as f32 / hf;
            for x in 0..w {
                let u = x as f32 / wf;
                let cur = src[y * w + x];
                let lum = luminance(cur[0], cur[1], cur[2]);

                // Normalized slit offset in [0.0..=1.0]
                let slit = match mode {
                    SlitScanMode::LinearX => (u * freq + phase / std::f32::consts::TAU).rem_euclid(1.0),
                    SlitScanMode::LinearY => (v * freq + phase / std::f32::consts::TAU).rem_euclid(1.0),
                    SlitScanMode::Radial => {
                        let dx = u - 0.5;
                        let dy = v - 0.5;
                        ((dx * dx + dy * dy).sqrt() * 2.0 * freq - phase / std::f32::consts::TAU)
                            .rem_euclid(1.0)
                    }
                    SlitScanMode::SineWave => {
                        0.5 + 0.5 * (u * std::f32::consts::TAU * freq + phase + (v * 6.0).sin()).sin()
                    }
                    SlitScanMode::Luminance => (lum + phase / std::f32::consts::TAU).rem_euclid(1.0),
                };

                let sampled = if let Some(frames) = video_frames {
                    let n = frames.len();
                    let span = ((n as f32 - 1.0) * depth).max(1.0);
                    let offset = (slit * span).round() as isize;
                    let fi = ((frame_index as isize - offset).rem_euclid(n as isize)) as usize;
                    sample_frame_scaled_rgb(&frames[fi], u, v)
                } else {
                    // Graceful still-image slit-scan ribbon shear so preview & still loops look sculptural
                    let shift_px = (slit - 0.5) * depth * (w.min(h) as f32) * 0.24;
                    match mode {
                        SlitScanMode::LinearX | SlitScanMode::SineWave => {
                            sample_rgb_bilinear(&src, w, h, x as f32, y as f32 + shift_px)
                        }
                        SlitScanMode::LinearY | SlitScanMode::Luminance => {
                            sample_rgb_bilinear(&src, w, h, x as f32 + shift_px, y as f32)
                        }
                        SlitScanMode::Radial => {
                            let dx = x as f32 - w as f32 * 0.5;
                            let dy = y as f32 - h as f32 * 0.5;
                            let r = (dx * dx + dy * dy).sqrt().max(1.0);
                            sample_rgb_bilinear(
                                &src,
                                w,
                                h,
                                x as f32 + (dx / r) * shift_px,
                                y as f32 + (dy / r) * shift_px,
                            )
                        }
                    }
                };

                out_row[x] = [
                    cur[0] * (1.0 - m) + sampled[0] * m,
                    cur[1] * (1.0 - m) + sampled[1] * m,
                    cur[2] * (1.0 - m) + sampled[2] * m,
                ];
            }
        });

    write_float_rgb(frame, &dst);
}

/// Block-matching optical-flow Datamosh advecting frozen pixels along macroblock motion vectors.
#[allow(clippy::too_many_arguments)]
fn apply_datamosh(
    frame: &mut ImageFrame,
    frame_index: u32,
    total_frames: u32,
    amount: f32,
    block_size: u32,
    decay: f32,
    refresh_interval: u32,
    chroma_smear: f32,
    video_ctx: Option<&VideoFrameContext<'_>>,
    s: f32,
) {
    let amt = amount.clamp(0.0, 1.0);
    if amt <= 0.002 {
        return;
    }
    if refresh_interval > 0 && frame_index % refresh_interval == 0 && frame_index > 0 {
        return;
    }

    let w = frame.width as usize;
    let h = frame.height as usize;
    let bs = (block_size.clamp(8, 32) as f32 * s).round().clamp(4.0, 128.0) as usize;
    let bx_cnt = w.div_ceil(bs);
    let by_cnt = h.div_ceil(bs);

    let cur_rgb = to_float_rgb(frame);
    // Source canvas to advect from: previous rendered frame if available, else current frame
    let prev_rgb: Vec<[f32; 3]> = if let Some(prev) = video_ctx.and_then(|c| c.prev_rendered) {
        if prev.width == frame.width && prev.height == frame.height {
            to_float_rgb(prev)
        } else {
            let wf = (w - 1).max(1) as f32;
            let hf = (h - 1).max(1) as f32;
            (0..(w * h))
                .into_par_iter()
                .map(|i| {
                    let x = (i % w) as f32 / wf;
                    let y = (i / w) as f32 / hf;
                    sample_frame_scaled_rgb(prev, x, y)
                })
                .collect()
        }
    } else {
        cur_rgb.clone()
    };

    // Estimate per-macroblock motion vectors (dx, dy) via fast SAD block matching between video[t-1] and video[t]
    let video_pair: Option<(&ImageFrame, &ImageFrame)> = video_ctx.and_then(|ctx| {
        if ctx.video_frames.len() > 1 && frame_index > 0 {
            let n = ctx.video_frames.len();
            let cur_i = (frame_index as usize).min(n - 1);
            let prev_i = cur_i.saturating_sub(1);
            Some((&ctx.video_frames[prev_i], &ctx.video_frames[cur_i]))
        } else {
            None
        }
    });

    let total = total_frames.max(1) as f32;
    let phase = ((frame_index % total_frames.max(1)) as f32 / total) * std::f32::consts::TAU;
    let max_shift = (bs as f32) * (0.4 + amt * 1.4);

    let motion_vecs: Vec<[f32; 2]> = (0..(bx_cnt * by_cnt))
        .into_par_iter()
        .map(|bi| {
            let bx = bi % bx_cnt;
            let by = bi / bx_cnt;
            let cx = (bx * bs + bs / 2).min(w - 1) as f32;
            let cy = (by * bs + bs / 2).min(h - 1) as f32;

            if let Some((vf_prev, vf_cur)) = video_pair {
                // Fast coarse 5x5 SAD block match in normalized coordinates
                let wf = (w - 1).max(1) as f32;
                let hf = (h - 1).max(1) as f32;
                let step_px = (bs as f32 * 0.45).max(3.0);
                let mut best_dx = 0.0f32;
                let mut best_dy = 0.0f32;
                let mut best_sad = f32::MAX;
                let cur_s = sample_frame_scaled_rgb(vf_cur, cx / wf, cy / hf);
                for dy_i in -2i32..=2 {
                    for dx_i in -2i32..=2 {
                        let ox = dx_i as f32 * step_px;
                        let oy = dy_i as f32 * step_px;
                        let p = sample_frame_scaled_rgb(
                            vf_prev,
                            ((cx + ox) / wf).clamp(0.0, 1.0),
                            ((cy + oy) / hf).clamp(0.0, 1.0),
                        );
                        let sad = (cur_s[0] - p[0]).abs()
                            + (cur_s[1] - p[1]).abs()
                            + (cur_s[2] - p[2]).abs();
                        if sad < best_sad {
                            best_sad = sad;
                            best_dx = ox;
                            best_dy = oy;
                        }
                    }
                }
                [best_dx * (0.5 + amt * 1.5), best_dy * (0.5 + amt * 1.5)]
            } else {
                // Synthetic coherent macroblock drift when running on a still or frame 0
                let n1 = disp_value_noise(bx as f32 * 0.25 + phase.cos() * 0.5, by as f32 * 0.25 + phase.sin() * 0.5, 911);
                let n2 = disp_value_noise(bx as f32 * 0.25 - phase.sin() * 0.5, by as f32 * 0.25 + phase.cos() * 0.5, 977);
                [n1 * max_shift, n2 * max_shift]
            }
        })
        .collect();

    let persist = decay.clamp(0.0, 0.98) * amt;
    let csmear = chroma_smear.clamp(0.0, 1.0);
    let mut dst = vec![[0.0f32; 3]; w * h];

    dst.par_chunks_exact_mut(w)
        .enumerate()
        .for_each(|(y, out_row)| {
            let by = (y / bs).min(by_cnt - 1);
            for x in 0..w {
                let bx = (x / bs).min(bx_cnt - 1);
                let mv = motion_vecs[by * bx_cnt + bx];
                let cur = cur_rgb[y * w + x];

                let adv = if csmear > 0.02 {
                    let r = sample_rgb_bilinear(&prev_rgb, w, h, x as f32 + mv[0] * (1.0 + csmear * 0.4), y as f32 + mv[1]);
                    let g = sample_rgb_bilinear(&prev_rgb, w, h, x as f32 + mv[0], y as f32 + mv[1]);
                    let b = sample_rgb_bilinear(&prev_rgb, w, h, x as f32 + mv[0] * (1.0 - csmear * 0.4), y as f32 + mv[1]);
                    [r[0], g[1], b[2]]
                } else {
                    sample_rgb_bilinear(&prev_rgb, w, h, x as f32 + mv[0], y as f32 + mv[1])
                };

                // Keep pure-black areas from getting smeared if both current and advected are black
                out_row[x] = [
                    cur[0] * (1.0 - persist) + adv[0] * persist,
                    cur[1] * (1.0 - persist) + adv[1] * persist,
                    cur[2] * (1.0 - persist) + adv[2] * persist,
                ];
            }
        });

    write_float_rgb(frame, &dst);
}

#[inline]
fn rotate_hue_rgb(rgb: [f32; 3], angle_rad: f32) -> [f32; 3] {
    if angle_rad.abs() < 1e-4 {
        return rgb;
    }
    let (s, c) = angle_rad.sin_cos();
    let k = 1.0 / 3.0;
    let sq = (1.0f32 / 3.0).sqrt();
    let m00 = c + (1.0 - c) * k;
    let m01 = k * (1.0 - c) - sq * s;
    let m02 = k * (1.0 - c) + sq * s;
    let m10 = k * (1.0 - c) + sq * s;
    let m11 = c + (1.0 - c) * k;
    let m12 = k * (1.0 - c) - sq * s;
    let m20 = k * (1.0 - c) - sq * s;
    let m21 = k * (1.0 - c) + sq * s;
    let m22 = c + (1.0 - c) * k;
    [
        (rgb[0] * m00 + rgb[1] * m01 + rgb[2] * m02).clamp(0.0, 1.0),
        (rgb[0] * m10 + rgb[1] * m11 + rgb[2] * m12).clamp(0.0, 1.0),
        (rgb[0] * m20 + rgb[1] * m21 + rgb[2] * m22).clamp(0.0, 1.0),
    ]
}

/// Recursive optical Feedback Loop blending previous rendered frame with zoom, rotation & hue drift.
#[allow(clippy::too_many_arguments)]
fn apply_feedback_loop(
    frame: &mut ImageFrame,
    frame_index: u32,
    total_frames: u32,
    decay: f32,
    zoom: f32,
    rotation: f32,
    hue_drift: f32,
    blend: CompositorBlend,
    video_ctx: Option<&VideoFrameContext<'_>>,
) {
    let dec = decay.clamp(0.0, 0.96);
    if dec <= 0.005 {
        return;
    }
    let w = frame.width as usize;
    let h = frame.height as usize;
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;

    let cur = to_float_rgb(frame);
    let mut dst = vec![[0.0f32; 3]; w * h];

    let has_prev = video_ctx.and_then(|c| c.prev_rendered).is_some();
    let prev_rgb: Option<Vec<[f32; 3]>> = video_ctx.and_then(|c| c.prev_rendered).map(|prev| {
        if prev.width == frame.width && prev.height == frame.height {
            to_float_rgb(prev)
        } else {
            let wf = (w - 1).max(1) as f32;
            let hf = (h - 1).max(1) as f32;
            (0..(w * h))
                .into_par_iter()
                .map(|i| sample_frame_scaled_rgb(prev, (i % w) as f32 / wf, (i / w) as f32 / hf))
                .collect()
        }
    });

    let z = (1.0 - zoom.clamp(-0.12, 0.12)).max(0.5);
    let rot_rad = rotation.clamp(-15.0, 15.0).to_radians();
    let hue_rad = hue_drift.clamp(-1.0, 1.0) * 0.45;
    let total = total_frames.max(1) as f32;
    let phase = ((frame_index % total_frames.max(1)) as f32 / total) * std::f32::consts::TAU;

    let blend_rgb = |a: [f32; 3], b: [f32; 3]| -> [f32; 3] {
        match blend {
            CompositorBlend::Normal => b,
            CompositorBlend::Multiply => [a[0] * b[0], a[1] * b[1], a[2] * b[2]],
            CompositorBlend::Screen => [
                1.0 - (1.0 - a[0]) * (1.0 - b[0]),
                1.0 - (1.0 - a[1]) * (1.0 - b[1]),
                1.0 - (1.0 - a[2]) * (1.0 - b[2]),
            ],
            CompositorBlend::Overlay => [
                overlay_ch(a[0], b[0]),
                overlay_ch(a[1], b[1]),
                overlay_ch(a[2], b[2]),
            ],
            CompositorBlend::Difference => [
                (a[0] - b[0]).abs(),
                (a[1] - b[1]).abs(),
                (a[2] - b[2]).abs(),
            ],
            CompositorBlend::Exclusion => [
                a[0] + b[0] - 2.0 * a[0] * b[0],
                a[1] + b[1] - 2.0 * a[1] * b[1],
                a[2] + b[2] - 2.0 * a[2] * b[2],
            ],
        }
    };

    if has_prev {
        let prev = prev_rgb.as_ref().unwrap();
        let (sr, cr) = rot_rad.sin_cos();
        dst.par_chunks_exact_mut(w)
            .enumerate()
            .for_each(|(y, out_row)| {
                let dy = y as f32 - cy;
                for x in 0..w {
                    let dx = x as f32 - cx;
                    let sx = cx + (dx * cr - dy * sr) * z;
                    let sy = cy + (dx * sr + dy * cr) * z;
                    let fb = if sx >= 0.0 && sx < w as f32 && sy >= 0.0 && sy < h as f32 {
                        rotate_hue_rgb(sample_rgb_bilinear(prev, w, h, sx, sy), hue_rad)
                    } else {
                        [0.0, 0.0, 0.0]
                    };
                    let c = cur[y * w + x];
                    let mixed = blend_rgb(c, [fb[0] * dec, fb[1] * dec, fb[2] * dec]);
                    let eff = if blend == CompositorBlend::Normal { dec } else { 1.0 };
                    out_row[x] = [
                        (c[0] * (1.0 - eff) + mixed[0] * eff).clamp(0.0, 1.0),
                        (c[1] * (1.0 - eff) + mixed[1] * eff).clamp(0.0, 1.0),
                        (c[2] * (1.0 - eff) + mixed[2] * eff).clamp(0.0, 1.0),
                    ];
                }
            });
    } else {
        // Single-frame geometric tunnel preview (5 recursive taps so users see the feedback trail immediately!)
        dst.par_chunks_exact_mut(w)
            .enumerate()
            .for_each(|(y, out_row)| {
                let dy = y as f32 - cy;
                for x in 0..w {
                    let dx = x as f32 - cx;
                    let c = cur[y * w + x];
                    let mut acc = c;
                    let mut w_tap = dec;
                    for tap in 1..=5u32 {
                        let tf = tap as f32;
                        let zt = z.powf(tf);
                        let rt = rot_rad * tf + phase * 0.08 * tf;
                        let (sr, cr) = rt.sin_cos();
                        let sx = cx + (dx * cr - dy * sr) * zt;
                        let sy = cy + (dx * sr + dy * cr) * zt;
                        if sx >= 0.0 && sx < w as f32 && sy >= 0.0 && sy < h as f32 {
                            let s = rotate_hue_rgb(sample_rgb_bilinear(&cur, w, h, sx, sy), hue_rad * tf);
                            let scaled = [s[0] * w_tap, s[1] * w_tap, s[2] * w_tap];
                            let mixed = blend_rgb(acc, scaled);
                            let eff = if blend == CompositorBlend::Normal { w_tap * 0.55 } else { 0.85 };
                            acc = [
                                (acc[0] * (1.0 - eff) + mixed[0] * eff).clamp(0.0, 1.0),
                                (acc[1] * (1.0 - eff) + mixed[1] * eff).clamp(0.0, 1.0),
                                (acc[2] * (1.0 - eff) + mixed[2] * eff).clamp(0.0, 1.0),
                            ];
                        }
                        w_tap *= dec;
                    }
                    out_row[x] = acc;
                }
            });
    }

    write_float_rgb(frame, &dst);
}
