use std::borrow::Cow;
use std::fs::OpenOptions;
use std::io::{Cursor, Read};
use std::path::Path;
use std::time::Instant;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::metadata::Orientation;
use image::{ColorType, DynamicImage, ImageDecoder, ImageEncoder, ImageFormat, ImageReader};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::adjust::{
    apply_pre_adjust, canonical_grid_dim, compute_spatial_scale, downscale_virtual_grid,
    downscale_virtual_grid_to, resize_frame_if_needed, upscale_nearest, upscale_nearest_to,
};
use crate::algorithms::dispatch_algorithm;
use crate::ascii::render_ascii_frame_scaled;
use crate::effects::{
    apply_compositor_with_scale, composite_engine_layer_with_alpha, EffectStageProfile,
    VideoFrameContext,
};
use crate::engines::{
    render_analog_synth_frame_scaled, render_cmyk_press_frame_scaled, render_direct_frame_scaled,
    render_mosaic_frame_scaled,
};
use crate::generators::render_generator_frame;
use crate::modulators::apply_modulators_to_config;
use crate::palette::PaletteSampler;
use crate::plotter::render_plotter_frame_scaled;
use crate::risograph::render_risograph_frame_scaled;
use crate::shape_shifter::render_shape_shifter_frame_scaled;
use crate::temporal::{apply_temporal_variation, evaluate_config_at_frame};
use crate::types::{
    CompositorConfig, DitherError, EffectParams, EngineTrackSource, ExportFormat, ImageFrame,
    Palette, PipelineConfig, RenderMode, RenderOutput,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StageProfile {
    pub prepare_ms: f64,
    pub pre_adjust_ms: f64,
    pub primary_mode: String,
    pub primary_mode_ms: f64,
    pub effect_layers: Vec<EffectStageProfile>,
    pub effects_total_ms: f64,
    pub compositor_ms: f64,
    pub total_ms: f64,
}

/// Returns true when the active effect stack requires sequential previous-frame feedback
/// (`Datamosh` or `FeedbackLoop`).
pub fn config_needs_sequential_frames(config: &PipelineConfig) -> bool {
    config.effect_stack.iter().any(|l| {
        if !l.enabled {
            return false;
        }
        match l.params {
            EffectParams::Datamosh { .. } | EffectParams::FeedbackLoop { .. } => true,
            EffectParams::AnalogStudioChain { tube_lag, .. } => tube_lag > 0.005,
            _ => false,
        }
    })
}

/// Decodes raw image file bytes (PNG, JPG, WebP, BMP, GIF, TIFF) into an RGBA8 `ImageFrame`,
/// automatically applying any embedded EXIF orientation (e.g. rotated portrait camera/phone JPEGs).
pub fn decode_image_bytes(bytes: &[u8]) -> Result<ImageFrame, DitherError> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| DitherError::DecodeError(e.to_string()))?;
    let mut decoder = reader
        .into_decoder()
        .map_err(|e| DitherError::DecodeError(e.to_string()))?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut dyn_img = DynamicImage::from_decoder(decoder)
        .map_err(|e| DitherError::DecodeError(e.to_string()))?;
    if orientation != Orientation::NoTransforms {
        dyn_img.apply_orientation(orientation);
    }
    let rgba = dyn_img.to_rgba8();
    let (width, height) = rgba.dimensions();
    ImageFrame::new(width, height, rgba.into_raw())
}

/// Pure end-to-end rendering pipeline using built-in palettes at frame 0.
pub fn render_frame(
    source: &ImageFrame,
    config: &PipelineConfig,
    max_preview_dim: Option<u32>,
) -> Result<RenderOutput, DitherError> {
    render_frame_at_time(source, config, &[], 0, max_preview_dim)
}

/// Pure end-to-end rendering pipeline resolving both built-in and user palettes at frame 0.
pub fn render_frame_with_palettes(
    source: &ImageFrame,
    config: &PipelineConfig,
    extra_palettes: &[Palette],
    max_preview_dim: Option<u32>,
) -> Result<RenderOutput, DitherError> {
    render_frame_at_time(source, config, extra_palettes, 0, max_preview_dim)
}

/// Pure end-to-end time-aware rendering pipeline supporting timeline keyframes, LFOs & 9 temporal patterns.
pub fn render_frame_at_time(
    source: &ImageFrame,
    config: &PipelineConfig,
    extra_palettes: &[Palette],
    frame_index: u32,
    max_preview_dim: Option<u32>,
) -> Result<RenderOutput, DitherError> {
    render_frame_with_context(source, config, extra_palettes, frame_index, max_preview_dim, None)
}

/// Opens a path non-blockingly on Unix, verifies the opened descriptor is a regular file,
/// and reads at most `max_bytes` bytes (returning an error if the file exceeds `max_bytes`).
pub fn read_regular_file_bounded(path: &Path, max_bytes: u64) -> Result<Vec<u8>, String> {
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        #[cfg(any(target_os = "linux", target_os = "android"))]
        const O_NONBLOCK: i32 = 0o4000;
        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        const O_NONBLOCK: i32 = 0x0004;
        opts.custom_flags(O_NONBLOCK);
    }
    let mut file = opts
        .open(path)
        .map_err(|e| format!("Failed opening '{}': {e}", path.display()))?;
    let meta = file
        .metadata()
        .map_err(|e| format!("Failed reading metadata for '{}': {e}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("'{}' is not a regular file", path.display()));
    }
    let cap = max_bytes.saturating_add(1);
    let mut buf = Vec::with_capacity((meta.len().min(max_bytes)) as usize);
    file.by_ref()
        .take(cap)
        .read_to_end(&mut buf)
        .map_err(|e| format!("Failed reading '{}': {e}", path.display()))?;
    if (buf.len() as u64) > max_bytes {
        return Err(format!(
            "'{}' exceeds maximum allowed size ({max_bytes} bytes)",
            path.display()
        ));
    }
    Ok(buf)
}

/// Shared pre-engine source preparation stage (active procedural generator + camera motion).
/// Borrows `source` without copying when both generator and camera are disabled.
pub fn prepare_working_source_cow<'a>(
    source: &'a ImageFrame,
    effective: &PipelineConfig,
    frame_index: u32,
) -> Cow<'a, ImageFrame> {
    if !effective.generator.enabled && !effective.camera.enabled {
        return Cow::Borrowed(source);
    }
    let base: Cow<'a, ImageFrame> = if effective.generator.enabled {
        Cow::Owned(render_generator_frame(
            source.width,
            source.height,
            &effective.generator,
            frame_index,
            effective.timeline.total_frames,
        ))
    } else {
        Cow::Borrowed(source)
    };
    if effective.camera.enabled {
        Cow::Owned(crate::cinema_fx::apply_camera_motion(
            base.as_ref(),
            &effective.camera,
            frame_index,
            effective.timeline.total_frames,
        ))
    } else {
        base
    }
}

/// Full context-aware rendering pipeline supporting multi-frame video time-sculpting
/// (`SlitScan`, `Datamosh`, `FeedbackLoop`) and audio-reactive modulators.
pub fn render_frame_with_context(
    source: &ImageFrame,
    config: &PipelineConfig,
    extra_palettes: &[Palette],
    frame_index: u32,
    max_preview_dim: Option<u32>,
    video_ctx: Option<&VideoFrameContext<'_>>,
) -> Result<RenderOutput, DitherError> {
    let (out, _) = render_frame_with_context_inner(
        source,
        config,
        extra_palettes,
        frame_index,
        max_preview_dim,
        video_ctx,
        false,
    )?;
    Ok(out)
}

/// Profiled rendering pipeline returning both the rendered frame and per-stage latency telemetry.
pub fn render_frame_profiled(
    source: &ImageFrame,
    config: &PipelineConfig,
    extra_palettes: &[Palette],
    frame_index: u32,
    max_preview_dim: Option<u32>,
    video_ctx: Option<&VideoFrameContext<'_>>,
) -> Result<(RenderOutput, StageProfile), DitherError> {
    let (out, profile) = render_frame_with_context_inner(
        source,
        config,
        extra_palettes,
        frame_index,
        max_preview_dim,
        video_ctx,
        true,
    )?;
    Ok((out, profile.expect("profile requested")))
}

fn render_frame_with_context_inner(
    source: &ImageFrame,
    config: &PipelineConfig,
    extra_palettes: &[Palette],
    frame_index: u32,
    max_preview_dim: Option<u32>,
    video_ctx: Option<&VideoFrameContext<'_>>,
    collect_profile: bool,
) -> Result<(RenderOutput, Option<StageProfile>), DitherError> {
    let start = Instant::now();
    let t_prepare = Instant::now();
    let mut effective = evaluate_config_at_frame(config, frame_index);
    apply_modulators_to_config(
        &mut effective,
        frame_index,
        video_ctx.and_then(|ctx| ctx.audio),
    );

    let resized: Cow<'_, ImageFrame> = match max_preview_dim {
        Some(limit) if limit > 0 => Cow::Owned(resize_frame_if_needed(source, limit)),
        _ => Cow::Borrowed(source),
    };
    let working = prepare_working_source_cow(resized.as_ref(), &effective, frame_index);

    // Prepare previous frame in the exact same coordinate space when HUD Motion detection is active
    let needs_motion_prev = effective.effect_stack.iter().any(|l| {
        l.enabled
            && matches!(
                l.params,
                crate::types::EffectParams::BlobTrack {
                    detect_mode: crate::types::HudDetectMode::Motion,
                    ..
                }
            )
    });
    let prepared_prev = if needs_motion_prev && frame_index > 0 {
        let prev_frame_idx = frame_index.saturating_sub(1);
        let mut prev_effective = evaluate_config_at_frame(config, prev_frame_idx);
        apply_modulators_to_config(
            &mut prev_effective,
            prev_frame_idx,
            video_ctx.and_then(|ctx| ctx.audio),
        );
        if prev_effective.generator.enabled {
            let blank = ImageFrame::new(
                working.width,
                working.height,
                vec![0u8; (working.width * working.height * 4) as usize],
            )?;
            Some(
                prepare_working_source_cow(&blank, &prev_effective, prev_frame_idx).into_owned(),
            )
        } else if let Some(ctx) = video_ctx {
            if !ctx.video_frames.is_empty() {
                // Always supply previous timeline frame for every video frame > 0 (even when
                // holding the last frame or on a 1-frame video clip) so Motion compares B vs B
                // rather than falling back to still-image edge detection.
                let last = ctx.video_frames.len() - 1;
                let prev_idx = (prev_frame_idx as usize).min(last);
                let prev_raw: Cow<'_, ImageFrame> = match max_preview_dim {
                    Some(limit) if limit > 0 => {
                        Cow::Owned(resize_frame_if_needed(&ctx.video_frames[prev_idx], limit))
                    }
                    _ => Cow::Borrowed(&ctx.video_frames[prev_idx]),
                };
                Some(
                    prepare_working_source_cow(prev_raw.as_ref(), &prev_effective, prev_frame_idx)
                        .into_owned(),
                )
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };

    let prepare_ms = t_prepare.elapsed().as_secs_f64() * 1000.0;
    let t_adjust = Instant::now();
    let spatial_scale =
        compute_spatial_scale(source.width, source.height, working.width, working.height);
    let adjusted = apply_pre_adjust(&working, &effective.pre_adjust);
    let sampler = PaletteSampler::from_config_with_palettes(&effective.color, extra_palettes)?;
    let pre_adjust_ms = t_adjust.elapsed().as_secs_f64() * 1000.0;

    let t_mode = Instant::now();
    let primary_mode_name = render_mode_name(effective.mode);
    let (final_rgba, grid_w, grid_h) = render_primary_engine_pass(
        effective.mode,
        &adjusted,
        working.width,
        working.height,
        &effective,
        &sampler,
        frame_index,
        spatial_scale,
    );

    let primary_mode_ms = t_mode.elapsed().as_secs_f64() * 1000.0;

    let mut frame = ImageFrame::new(working.width, working.height, final_rgba)?;
    let effect_grid_scale = match effective.mode {
        RenderMode::Dither => effective.algorithm.scale.clamp(1, 32),
        _ => 1,
    };
    let t_effects = Instant::now();
    let mut effect_layers = if collect_profile {
        Some(Vec::with_capacity(effective.effect_stack.len()))
    } else {
        None
    };

    let has_engine_layers = effective
        .effect_stack
        .iter()
        .any(|l| l.enabled && matches!(l.params, EffectParams::EngineLayer { .. }));

    if !has_engine_layers {
        crate::effects::apply_effect_stack_with_palette_profiled(
            &mut frame,
            &effective.effect_stack,
            frame_index,
            effective.timeline.total_frames,
            effect_grid_scale,
            spatial_scale,
            video_ctx,
            Some(&working),
            prepared_prev.as_ref(),
            &sampler.ramp_u8,
            effect_layers.as_mut(),
        );
    } else {
        // Execute contiguous standard FX spans in GPU-batched runs while interleaving
        // stackable EngineLayer tracks cleanly at their exact Signal Chain positions.
        let mut span_start = 0usize;
        let stack_len = effective.effect_stack.len();
        while span_start < stack_len {
            let mut span_end = span_start;
            while span_end < stack_len
                && !matches!(
                    effective.effect_stack[span_end].params,
                    EffectParams::EngineLayer { .. }
                )
            {
                span_end += 1;
            }
            if span_end > span_start {
                let prof_before = effect_layers.as_ref().map(|v| v.len()).unwrap_or(0);
                crate::effects::apply_effect_stack_with_palette_profiled(
                    &mut frame,
                    &effective.effect_stack[span_start..span_end],
                    frame_index,
                    effective.timeline.total_frames,
                    effect_grid_scale,
                    spatial_scale,
                    video_ctx,
                    Some(&working),
                    prepared_prev.as_ref(),
                    &sampler.ramp_u8,
                    effect_layers.as_mut(),
                );
                if let Some(ref mut prof) = effect_layers {
                    for entry in &mut prof[prof_before..] {
                        entry.layer_index += span_start;
                    }
                }
            }
            if span_end < stack_len {
                let layer = &effective.effect_stack[span_end];
                if layer.enabled && layer.mix > 1e-4 {
                    if let EffectParams::EngineLayer {
                        engine,
                        source,
                        blend,
                        mask,
                        mask_threshold,
                        invert_mask,
                        ref settings,
                    } = layer.params
                    {
                        let t_eng = Instant::now();
                        let chain_adjusted: Option<Vec<[f32; 4]>> =
                            if source == EngineTrackSource::Chain {
                                Some(
                                    frame
                                        .rgba
                                        .par_chunks_exact(4)
                                        .map(|px| {
                                            [
                                                px[0] as f32 / 255.0,
                                                px[1] as f32 / 255.0,
                                                px[2] as f32 / 255.0,
                                                px[3] as f32 / 255.0,
                                            ]
                                        })
                                        .collect(),
                                )
                            } else {
                                None
                            };
                        let eng_input = chain_adjusted.as_deref().unwrap_or(&adjusted);
                        let layer_cfg_override = settings.as_ref().map(|s| {
                            PipelineConfig {
                                version: effective.version,
                                mode: engine,
                                pre_adjust: effective.pre_adjust.clone(),
                                algorithm: s.algorithm.clone().unwrap_or_else(|| effective.algorithm.clone()),
                                direct: s.direct.clone().unwrap_or_else(|| effective.direct.clone()),
                                analog_synth: s.analog_synth.clone().unwrap_or_else(|| effective.analog_synth.clone()),
                                cmyk_press: s.cmyk_press.clone().unwrap_or_else(|| effective.cmyk_press.clone()),
                                mosaic: s.mosaic.clone().unwrap_or_else(|| effective.mosaic.clone()),
                                color: effective.color.clone(),
                                temporal: effective.temporal.clone(),
                                ascii: s.ascii.clone().unwrap_or_else(|| effective.ascii.clone()),
                                shape_shifter: s.shape_shifter.clone().unwrap_or_else(|| effective.shape_shifter.clone()),
                                riso: s.riso.clone().unwrap_or_else(|| effective.riso.clone()),
                                plotter: s.plotter.clone().unwrap_or_else(|| effective.plotter.clone()),
                                generator: effective.generator.clone(),
                                camera: effective.camera.clone(),
                                effect_stack: Vec::new(),
                                compositor: effective.compositor.clone(),
                                timeline: crate::types::TimelineConfig {
                                    total_frames: effective.timeline.total_frames,
                                    fps: effective.timeline.fps,
                                    ..Default::default()
                                },
                            }
                        });
                        let eng_cfg = layer_cfg_override.as_ref().unwrap_or(&effective);
                        let (layer_rgba, _, _) = render_primary_engine_pass(
                            engine,
                            eng_input,
                            working.width,
                            working.height,
                            eng_cfg,
                            &sampler,
                            frame_index,
                            spatial_scale,
                        );
                        let mut layer_frame =
                            ImageFrame::new(working.width, working.height, layer_rgba)?;
                        let layer_comp = CompositorConfig {
                            blend,
                            opacity: layer.mix.clamp(0.0, 1.0),
                            mask,
                            mask_threshold: mask_threshold.clamp(0.0, 1.0),
                            mask_softness: 0.18,
                            invert_mask,
                        };
                        composite_engine_layer_with_alpha(&mut layer_frame, &frame, &layer_comp, spatial_scale);
                        frame = layer_frame;
                        if let Some(ref mut prof) = effect_layers {
                            let used_gpu = matches!(engine, RenderMode::AnalogSynth)
                                && {
                                    #[cfg(feature = "gpu")]
                                    {
                                        crate::gpu_bridge::should_use_gpu_for_size(working.width, working.height)
                                    }
                                    #[cfg(not(feature = "gpu"))]
                                    {
                                        false
                                    }
                                };
                            prof.push(EffectStageProfile {
                                layer_index: span_end,
                                effect: format!("engine_layer:{}", render_mode_name(engine)),
                                backend: if used_gpu { "gpu" } else { "cpu" }.to_string(),
                                elapsed_ms: t_eng.elapsed().as_secs_f64() * 1000.0,
                            });
                        }
                    }
                }
            }
            span_start = span_end + 1;
        }
    }
    let effects_total_ms = t_effects.elapsed().as_secs_f64() * 1000.0;

    let t_comp = Instant::now();
    apply_compositor_with_scale(&mut frame, &working, &effective.compositor, spatial_scale);
    let compositor_ms = t_comp.elapsed().as_secs_f64() * 1000.0;
    let render_ms = start.elapsed().as_secs_f64() * 1000.0;

    let profile = if collect_profile {
        Some(StageProfile {
            prepare_ms,
            pre_adjust_ms,
            primary_mode: primary_mode_name.to_string(),
            primary_mode_ms,
            effect_layers: effect_layers.unwrap_or_default(),
            effects_total_ms,
            compositor_ms,
            total_ms: render_ms,
        })
    } else {
        None
    };

    Ok((
        RenderOutput {
            frame,
            grid_width: grid_w,
            grid_height: grid_h,
            render_ms,
        },
        profile,
    ))
}

fn render_mode_name(mode: RenderMode) -> &'static str {
    match mode {
        RenderMode::Dither => "dither",
        RenderMode::Direct => "direct",
        RenderMode::AnalogSynth => "analog_synth",
        RenderMode::CmykPress => "cmyk_press",
        RenderMode::Mosaic => "mosaic",
        RenderMode::Ascii => "ascii",
        RenderMode::ShapeShifter => "shape_shifter",
        RenderMode::Risograph => "risograph",
        RenderMode::Plotter => "plotter",
    }
}

#[allow(clippy::too_many_arguments)]
fn render_primary_engine_pass(
    mode: RenderMode,
    adjusted: &[[f32; 4]],
    width: u32,
    height: u32,
    effective: &PipelineConfig,
    sampler: &PaletteSampler,
    frame_index: u32,
    spatial_scale: f32,
) -> (Vec<u8>, u32, u32) {
    match mode {
        RenderMode::Direct => {
            render_direct_frame_scaled(adjusted, width, height, effective, sampler)
        }
        RenderMode::AnalogSynth => render_analog_synth_frame_scaled(
            adjusted,
            width,
            height,
            effective,
            sampler,
            frame_index,
            spatial_scale,
        ),
        RenderMode::CmykPress => render_cmyk_press_frame_scaled(
            adjusted,
            width,
            height,
            effective,
            sampler,
            spatial_scale,
        ),
        RenderMode::Mosaic => render_mosaic_frame_scaled(
            adjusted,
            width,
            height,
            effective,
            sampler,
            spatial_scale,
        ),
        RenderMode::Dither => {
            let scale = effective.algorithm.scale.clamp(1, 32);
            let (mut grid_pixels, gw, gh, exact_int_scale) =
                if (spatial_scale - 1.0).abs() <= 1e-4 {
                    let (g, gw, gh) = downscale_virtual_grid(adjusted, width, height, scale);
                    (g, gw, gh, true)
                } else {
                    let eff_scale = (scale as f32 * spatial_scale).max(1.0);
                    let target_w = canonical_grid_dim(width, eff_scale);
                    let target_h = canonical_grid_dim(height, eff_scale);
                    let (g, gw, gh) = downscale_virtual_grid_to(
                        adjusted,
                        width,
                        height,
                        target_w,
                        target_h,
                    );
                    (g, gw, gh, false)
                };

            apply_temporal_variation(
                &mut grid_pixels,
                gw,
                gh,
                &effective.temporal,
                frame_index,
                effective.timeline.fps,
            );

            let dithered_grid =
                dispatch_algorithm(&grid_pixels, gw, gh, &effective.algorithm, sampler);

            let upscaled = if exact_int_scale {
                upscale_nearest(&dithered_grid, gw, gh, width, height, scale)
            } else {
                upscale_nearest_to(&dithered_grid, gw, gh, width, height)
            };
            (upscaled, gw, gh)
        }
        RenderMode::Ascii => render_ascii_frame_scaled(
            adjusted,
            width,
            height,
            effective,
            sampler,
            frame_index,
            spatial_scale,
        ),
        RenderMode::ShapeShifter => render_shape_shifter_frame_scaled(
            adjusted,
            width,
            height,
            effective,
            sampler,
            frame_index,
            spatial_scale,
        ),
        RenderMode::Risograph => render_risograph_frame_scaled(
            adjusted,
            width,
            height,
            effective,
            sampler,
            frame_index,
            spatial_scale,
        ),
        RenderMode::Plotter => render_plotter_frame_scaled(
            adjusted,
            width,
            height,
            effective,
            sampler,
            frame_index,
            spatial_scale,
        ),
    }
}
/// Uses `CompressionType::Fast` + `FilterType::NoFilter` for minimal preview latency.
pub fn encode_png_bytes(frame: &ImageFrame) -> Result<Vec<u8>, DitherError> {
    let mut out = Vec::with_capacity((frame.width * frame.height) as usize);
    let encoder = PngEncoder::new_with_quality(
        &mut out,
        image::codecs::png::CompressionType::Fast,
        image::codecs::png::FilterType::NoFilter,
    );
    encoder
        .write_image(&frame.rgba, frame.width, frame.height, ColorType::Rgba8.into())
        .map_err(|e| DitherError::EncodeError(e.to_string()))?;
    Ok(out)
}

/// Maximum uncompressed RGBA allocation allowed for a single raster export (1 GiB).
pub const MAX_EXPORT_RGBA_BYTES: u64 = 1024 * 1024 * 1024;
/// Bounded lookback frames replayed deterministically for sequential feedback exports.
pub const FEEDBACK_EXPORT_LOOKBACK_FRAMES: u32 = 24;

/// Validates that upscaled export dimensions do not overflow or exceed the RGBA safety budget.
pub fn validate_export_memory_budget(
    width: u32,
    height: u32,
    upscale_factor: u32,
) -> Result<(u32, u32), DitherError> {
    if width == 0 || height == 0 {
        return Err(DitherError::InvalidDimensions(width, height));
    }
    let factor = upscale_factor.clamp(1, 8) as u64;
    let out_w = (width as u64)
        .checked_mul(factor)
        .and_then(|v| u32::try_from(v).ok())
        .ok_or_else(|| {
            DitherError::EncodeError(format!(
                "Export dimensions {width}x{height} @ {factor}x overflow"
            ))
        })?;
    let out_h = (height as u64)
        .checked_mul(factor)
        .and_then(|v| u32::try_from(v).ok())
        .ok_or_else(|| {
            DitherError::EncodeError(format!(
                "Export dimensions {width}x{height} @ {factor}x overflow"
            ))
        })?;
    let rgba_bytes = (out_w as u64)
        .checked_mul(out_h as u64)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| {
            DitherError::EncodeError(format!("Export buffer {out_w}x{out_h} overflows"))
        })?;
    if rgba_bytes > MAX_EXPORT_RGBA_BYTES {
        let mib = rgba_bytes as f64 / (1024.0 * 1024.0);
        let limit_mib = MAX_EXPORT_RGBA_BYTES as f64 / (1024.0 * 1024.0);
        return Err(DitherError::EncodeError(format!(
            "Export size {out_w}×{out_h} ({mib:.0} MiB uncompressed RGBA) exceeds the {limit_mib:.0} MiB safety budget. Reduce print scale factor."
        )));
    }
    Ok((out_w, out_h))
}

fn has_trailing_path_separator(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        path.as_os_str().as_bytes().ends_with(b"/")
    }
    #[cfg(not(unix))]
    {
        let s = path.as_os_str().to_string_lossy();
        s.ends_with('/') || s.ends_with('\\')
    }
}

/// Atomically writes `bytes` to `path` via a unique temp sibling in the destination directory,
/// preserving existing Unix file permissions on overwrite, syncing to disk before rename, and
/// cleaning up on error so any existing destination is never truncated or replaced on failure.
pub fn write_bytes_atomic(path: &Path, bytes: &[u8]) -> Result<u64, DitherError> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);

    if has_trailing_path_separator(path) || path.file_name().is_none() {
        return Err(DitherError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("Output path '{}' is not a valid file path", path.display()),
        )));
    }
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_dir() => {
            return Err(DitherError::Io(std::io::Error::new(
                std::io::ErrorKind::IsADirectory,
                format!("Output path '{}' is a directory", path.display()),
            )));
        }
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }

    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)?;

    let existing_perms = std::fs::metadata(path).ok().map(|m| m.permissions());
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("output");
    let pid = std::process::id();
    let mut tmp_path = None;
    let mut file = None;
    for _ in 0..32 {
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate = parent.join(format!(".chromoth_tmp_{pid}_{seq}_{file_name}"));
        let mut open_opts = std::fs::OpenOptions::new();
        open_opts.write(true).create_new(true);
        #[cfg(unix)]
        if existing_perms.is_some() {
            use std::os::unix::fs::OpenOptionsExt;
            open_opts.mode(0o600);
        }
        match open_opts.open(&candidate) {
            Ok(f) => {
                tmp_path = Some(candidate);
                file = Some(f);
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    let tmp_path = tmp_path
        .ok_or_else(|| DitherError::EncodeError("Failed to allocate temporary export file".into()))?;
    let mut file = file.unwrap();

    let write_res = (|| -> std::io::Result<()> {
        file.write_all(bytes)?;
        file.flush()?;
        file.sync_all()?;
        if let Some(perms) = existing_perms {
            file.set_permissions(perms)?;
        }
        Ok(())
    })();

    if let Err(e) = write_res {
        drop(file);
        let _ = std::fs::remove_file(&tmp_path);
        return Err(e.into());
    }
    drop(file);

    if let Err(e) = std::fs::rename(&tmp_path, path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(e.into());
    }
    Ok(bytes.len() as u64)
}

/// Renders a single frame deterministically with full video-history, audio-envelope, and
/// bounded sequential feedback replay so Studio exports, Live Control snapshots, and CLI
/// `render` / `project render` produce identical artwork.
pub fn render_frame_deterministic(
    frames: &[ImageFrame],
    is_video: bool,
    config: &PipelineConfig,
    extra_palettes: &[Palette],
    audio: Option<&[crate::types::AudioFrameEnvelope]>,
    frame_index: u32,
    max_dim: Option<u32>,
) -> Result<RenderOutput, DitherError> {
    if frames.is_empty() {
        return Err(DitherError::DecodeError("No source frame provided".into()));
    }
    let frame_for = |f: u32| -> &ImageFrame {
        if is_video {
            let idx = (f as usize).min(frames.len().saturating_sub(1));
            &frames[idx]
        } else {
            &frames[0]
        }
    };
    let video_slice: &[ImageFrame] = if is_video { frames } else { &[] };
    let sequential = config_needs_sequential_frames(config);
    if !sequential || frame_index == 0 {
        let src = frame_for(frame_index);
        let vctx = VideoFrameContext {
            video_frames: video_slice,
            prev_rendered: None,
            audio,
        };
        return render_frame_with_context(
            src,
            config,
            extra_palettes,
            frame_index,
            max_dim,
            Some(&vctx),
        );
    }

    let start_f = frame_index.saturating_sub(FEEDBACK_EXPORT_LOOKBACK_FRAMES);
    let mut prev: Option<ImageFrame> = None;
    let mut final_out: Option<RenderOutput> = None;
    for f in start_f..=frame_index {
        let src = frame_for(f);
        let vctx = VideoFrameContext {
            video_frames: video_slice,
            prev_rendered: prev.as_ref(),
            audio,
        };
        let out = render_frame_with_context(
            src,
            config,
            extra_palettes,
            f,
            max_dim,
            Some(&vctx),
        )?;
        if f < frame_index {
            prev = Some(out.frame);
        } else {
            final_out = Some(out);
        }
    }
    final_out.ok_or_else(|| DitherError::EncodeError("Failed to render frame".into()))
}

/// Exports an `ImageFrame` to disk with optional integer nearest-neighbor lossless print upscaling.
pub fn export_image_to_path(
    frame: &ImageFrame,
    path: &Path,
    format: ExportFormat,
    upscale_factor: u32,
) -> Result<u64, DitherError> {
    export_image_to_path_with_marks(frame, path, format, upscale_factor, None)
        .map(|(bytes, _, _)| bytes)
}

/// Exports an `ImageFrame` to disk with optional lossless upscaling and print bleed / crop marks.
/// Returns `(bytes_written, final_width, final_height)`.
pub fn export_image_to_path_with_marks(
    frame: &ImageFrame,
    path: &Path,
    format: ExportFormat,
    upscale_factor: u32,
    print_marks: Option<&crate::types::PrintMarksConfig>,
) -> Result<(u64, u32, u32), DitherError> {
    let factor = upscale_factor.clamp(1, 8);
    let (out_w, out_h) = validate_export_memory_budget(frame.width, frame.height, factor)?;
    let mut export_frame = if factor > 1 {
        let rgba = upscale_nearest(&frame.rgba, frame.width, frame.height, out_w, out_h, factor);
        ImageFrame::new(out_w, out_h, rgba)?
    } else {
        frame.clone()
    };

    if let Some(marks) = print_marks.filter(|m| m.is_active()) {
        export_frame = crate::print_marks::apply_print_marks_to_frame(&export_frame, marks)?;
    }

    let final_w = export_frame.width;
    let final_h = export_frame.height;

    let bytes = match format {
        ExportFormat::Png => {
            let mut buf = Vec::new();
            let encoder = PngEncoder::new_with_quality(
                &mut buf,
                image::codecs::png::CompressionType::Default,
                image::codecs::png::FilterType::Adaptive,
            );
            encoder
                .write_image(
                    &export_frame.rgba,
                    final_w,
                    final_h,
                    ColorType::Rgba8.into(),
                )
                .map_err(|e| DitherError::EncodeError(e.to_string()))?;
            buf
        }
        ExportFormat::Jpg { quality } => {
            // Composite over opaque black for RGB JPEG output
            let mut rgb = Vec::with_capacity((final_w * final_h * 3) as usize);
            for px in export_frame.rgba.chunks_exact(4) {
                let a = px[3] as f32 / 255.0;
                rgb.push((px[0] as f32 * a).round() as u8);
                rgb.push((px[1] as f32 * a).round() as u8);
                rgb.push((px[2] as f32 * a).round() as u8);
            }
            let mut buf = Vec::new();
            let mut encoder = JpegEncoder::new_with_quality(&mut buf, quality.clamp(1, 100));
            encoder
                .encode(&rgb, final_w, final_h, ColorType::Rgb8.into())
                .map_err(|e| DitherError::EncodeError(e.to_string()))?;
            buf
        }
        ExportFormat::Webp => {
            let img = image::RgbaImage::from_raw(final_w, final_h, export_frame.rgba)
                .ok_or_else(|| DitherError::EncodeError("Invalid RGBA buffer".into()))?;
            let mut cursor = Cursor::new(Vec::new());
            img.write_to(&mut cursor, ImageFormat::WebP)
                .map_err(|e| DitherError::EncodeError(e.to_string()))?;
            cursor.into_inner()
        }
    };

    let bytes_written = write_bytes_atomic(path, &bytes)?;
    Ok((bytes_written, final_w, final_h))
}
