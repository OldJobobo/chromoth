use std::io::Cursor;
use std::path::Path;
use std::time::Instant;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::metadata::Orientation;
use image::{ColorType, DynamicImage, ImageDecoder, ImageEncoder, ImageFormat, ImageReader};

use crate::adjust::{
    apply_pre_adjust, canonical_grid_dim, compute_spatial_scale, downscale_virtual_grid,
    downscale_virtual_grid_to, resize_frame_if_needed, upscale_nearest, upscale_nearest_to,
};
use crate::algorithms::dispatch_algorithm;
use crate::ascii::render_ascii_frame_scaled;
use crate::effects::{
    apply_compositor_with_scale, apply_effect_stack_with_scale, VideoFrameContext,
};
use crate::generators::render_generator_frame;
use crate::modulators::apply_modulators_to_config;
use crate::palette::PaletteSampler;
use crate::plotter::render_plotter_frame_scaled;
use crate::risograph::render_risograph_frame_scaled;
use crate::shape_shifter::render_shape_shifter_frame_scaled;
use crate::temporal::{apply_temporal_variation, evaluate_config_at_frame};
use crate::types::{
    DitherError, EffectParams, ExportFormat, ImageFrame, Palette, PipelineConfig, RenderMode,
    RenderOutput,
};

/// Returns true when the active effect stack requires sequential previous-frame feedback
/// (`Datamosh` or `FeedbackLoop`).
pub fn config_needs_sequential_frames(config: &PipelineConfig) -> bool {
    config.effect_stack.iter().any(|l| {
        l.enabled
            && matches!(
                l.params,
                EffectParams::Datamosh { .. } | EffectParams::FeedbackLoop { .. }
            )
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
    let start = Instant::now();
    let mut effective = evaluate_config_at_frame(config, frame_index);
    apply_modulators_to_config(
        &mut effective,
        frame_index,
        video_ctx.and_then(|ctx| ctx.audio),
    );

    let working = match max_preview_dim {
        Some(limit) if limit > 0 => resize_frame_if_needed(source, limit),
        _ => source.clone(),
    };
    let working = if effective.generator.enabled {
        render_generator_frame(
            working.width,
            working.height,
            &effective.generator,
            frame_index,
            effective.timeline.total_frames,
        )
    } else {
        working
    };

    let spatial_scale =
        compute_spatial_scale(source.width, source.height, working.width, working.height);
    let adjusted = apply_pre_adjust(&working, &effective.pre_adjust);
    let sampler = PaletteSampler::from_config_with_palettes(&effective.color, extra_palettes)?;

    let (final_rgba, grid_w, grid_h) = match effective.mode {
        RenderMode::Dither => {
            let scale = effective.algorithm.scale.clamp(1, 32);
            let (mut grid_pixels, gw, gh, exact_int_scale) =
                if (spatial_scale - 1.0).abs() <= 1e-4 {
                    let (g, gw, gh) =
                        downscale_virtual_grid(&adjusted, working.width, working.height, scale);
                    (g, gw, gh, true)
                } else {
                    let eff_scale = (scale as f32 * spatial_scale).max(1.0);
                    let target_w = canonical_grid_dim(working.width, eff_scale);
                    let target_h = canonical_grid_dim(working.height, eff_scale);
                    let (g, gw, gh) = downscale_virtual_grid_to(
                        &adjusted,
                        working.width,
                        working.height,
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
                dispatch_algorithm(&grid_pixels, gw, gh, &effective.algorithm, &sampler);

            let upscaled = if exact_int_scale {
                upscale_nearest(
                    &dithered_grid,
                    gw,
                    gh,
                    working.width,
                    working.height,
                    scale,
                )
            } else {
                upscale_nearest_to(&dithered_grid, gw, gh, working.width, working.height)
            };
            (upscaled, gw, gh)
        }
        RenderMode::Ascii => render_ascii_frame_scaled(
            &adjusted,
            working.width,
            working.height,
            &effective,
            &sampler,
            frame_index,
            spatial_scale,
        ),
        RenderMode::ShapeShifter => render_shape_shifter_frame_scaled(
            &adjusted,
            working.width,
            working.height,
            &effective,
            &sampler,
            frame_index,
            spatial_scale,
        ),
        RenderMode::Risograph => render_risograph_frame_scaled(
            &adjusted,
            working.width,
            working.height,
            &effective,
            &sampler,
            frame_index,
            spatial_scale,
        ),
        RenderMode::Plotter => render_plotter_frame_scaled(
            &adjusted,
            working.width,
            working.height,
            &effective,
            frame_index,
            spatial_scale,
        ),
    };

    let mut frame = ImageFrame::new(working.width, working.height, final_rgba)?;
    let effect_grid_scale = match effective.mode {
        RenderMode::Dither => effective.algorithm.scale.clamp(1, 32),
        RenderMode::Ascii => 1,
        RenderMode::ShapeShifter => 1,
        RenderMode::Risograph => 1,
        RenderMode::Plotter => 1,
    };
    apply_effect_stack_with_scale(
        &mut frame,
        &effective.effect_stack,
        frame_index,
        effective.timeline.total_frames,
        effect_grid_scale,
        spatial_scale,
        video_ctx,
    );
    apply_compositor_with_scale(&mut frame, &working, &effective.compositor, spatial_scale);
    let render_ms = start.elapsed().as_secs_f64() * 1000.0;

    Ok(RenderOutput {
        frame,
        grid_width: grid_w,
        grid_height: grid_h,
        render_ms,
    })
}

/// Encodes an `ImageFrame` as fast lossless PNG bytes (for viewport transfer or clipboard/file output).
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

/// Exports an `ImageFrame` to disk with optional integer nearest-neighbor lossless print upscaling.
pub fn export_image_to_path(
    frame: &ImageFrame,
    path: &Path,
    format: ExportFormat,
    upscale_factor: u32,
) -> Result<u64, DitherError> {
    let factor = upscale_factor.clamp(1, 8);
    let export_frame = if factor > 1 {
        let out_w = frame.width * factor;
        let out_h = frame.height * factor;
        let rgba = upscale_nearest(&frame.rgba, frame.width, frame.height, out_w, out_h, factor);
        ImageFrame::new(out_w, out_h, rgba)?
    } else {
        frame.clone()
    };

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
                    export_frame.width,
                    export_frame.height,
                    ColorType::Rgba8.into(),
                )
                .map_err(|e| DitherError::EncodeError(e.to_string()))?;
            buf
        }
        ExportFormat::Jpg { quality } => {
            // Composite over opaque black for RGB JPEG output
            let mut rgb = Vec::with_capacity((export_frame.width * export_frame.height * 3) as usize);
            for px in export_frame.rgba.chunks_exact(4) {
                let a = px[3] as f32 / 255.0;
                rgb.push((px[0] as f32 * a).round() as u8);
                rgb.push((px[1] as f32 * a).round() as u8);
                rgb.push((px[2] as f32 * a).round() as u8);
            }
            let mut buf = Vec::new();
            let mut encoder = JpegEncoder::new_with_quality(&mut buf, quality.clamp(1, 100));
            encoder
                .encode(
                    &rgb,
                    export_frame.width,
                    export_frame.height,
                    ColorType::Rgb8.into(),
                )
                .map_err(|e| DitherError::EncodeError(e.to_string()))?;
            buf
        }
        ExportFormat::Webp => {
            let img = image::RgbaImage::from_raw(
                export_frame.width,
                export_frame.height,
                export_frame.rgba,
            )
            .ok_or_else(|| DitherError::EncodeError("Invalid RGBA buffer".into()))?;
            let mut cursor = Cursor::new(Vec::new());
            img.write_to(&mut cursor, ImageFormat::WebP)
                .map_err(|e| DitherError::EncodeError(e.to_string()))?;
            cursor.into_inner()
        }
    };

    std::fs::write(path, &bytes)?;
    Ok(bytes.len() as u64)
}
