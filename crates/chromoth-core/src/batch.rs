use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::adjust::resize_frame_if_needed;
use crate::ascii::render_ascii_text;
use crate::control::validate_pipeline_config;
use crate::pipeline::{
    decode_image_bytes, export_image_to_path, render_frame_at_time, write_bytes_atomic,
};
use crate::types::{ExportFormat, Palette, PipelineConfig, RenderMode};
use crate::vector_export::{
    export_frame_to_svg, export_plotter_to_svg_with_palettes,
    export_riso_plates_to_svg_with_palettes, SvgExportMode,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum BatchResizeMode {
    KeepOriginal,
    NormalizeMaxDim { max_dim: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "format", rename_all = "snake_case")]
pub enum BatchOutputFormat {
    Png,
    Jpg { quality: u8 },
    Webp,
    SvgBlack,
    SvgColor,
    SvgRisoPlates,
    SvgPlotter,
    SvgMosaic,
    AsciiTxt,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchReport {
    pub processed: usize,
    pub failed: usize,
    pub total_bytes: u64,
    pub errors: Vec<String>,
}

/// Runs a multi-image batch export using a unified `PipelineConfig`, reporting exact per-file outcomes.
pub fn run_batch_processing(
    input_paths: &[PathBuf],
    output_dir: &Path,
    config: &PipelineConfig,
    extra_palettes: &[Palette],
    resize_mode: BatchResizeMode,
    output_format: BatchOutputFormat,
    upscale_factor: u32,
) -> Result<BatchReport, String> {
    validate_pipeline_config(config).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(output_dir)
        .map_err(|e| format!("Failed to create output folder: {e}"))?;

    let mut processed = 0usize;
    let mut failed = 0usize;
    let mut total_bytes = 0u64;
    let mut errors = Vec::new();
    let out_dir_canonical =
        std::fs::canonicalize(output_dir).unwrap_or_else(|_| output_dir.to_path_buf());
    let input_canonical: std::collections::HashSet<PathBuf> = input_paths
        .iter()
        .map(|p| std::fs::canonicalize(p).unwrap_or_else(|_| p.clone()))
        .collect();

    let suffix_for_format = match output_format {
        BatchOutputFormat::AsciiTxt => "-chromoth.txt",
        BatchOutputFormat::SvgRisoPlates => "-riso-plates.svg",
        BatchOutputFormat::SvgPlotter => "-plotter.svg",
        BatchOutputFormat::SvgMosaic => "-mosaic.svg",
        BatchOutputFormat::SvgBlack | BatchOutputFormat::SvgColor => "-chromoth.svg",
        BatchOutputFormat::Png => "-chromoth.png",
        BatchOutputFormat::Jpg { .. } => "-chromoth.jpg",
        BatchOutputFormat::Webp => "-chromoth.webp",
    };

    let mut reserved_outputs: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
    let mut allocated_outputs: Vec<PathBuf> = Vec::with_capacity(input_paths.len());
    for path in input_paths {
        let raw_stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("image");
        let mut stem = raw_stem.to_string();
        let mut suffix = 2usize;
        let out_path = loop {
            let file_name = format!("{stem}{suffix_for_format}");
            let canon_candidate = out_dir_canonical.join(&file_name);
            let collides_with_input = input_canonical.contains(&canon_candidate);
            let existing_is_symlink = std::fs::symlink_metadata(&canon_candidate)
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false);
            if !collides_with_input
                && !existing_is_symlink
                && reserved_outputs.insert(canon_candidate)
            {
                break output_dir.join(file_name);
            }
            stem = format!("{raw_stem}-{suffix}");
            suffix += 1;
        };
        allocated_outputs.push(out_path);
    }

    for (path, out_p) in input_paths.iter().zip(allocated_outputs.iter()) {
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                failed += 1;
                errors.push(format!("{}: {e}", path.display()));
                continue;
            }
        };

        let mut source = match decode_image_bytes(&bytes) {
            Ok(f) => f,
            Err(e) => {
                failed += 1;
                errors.push(format!("{}: {e}", path.display()));
                continue;
            }
        };

        if let BatchResizeMode::NormalizeMaxDim { max_dim } = resize_mode {
            source = resize_frame_if_needed(&source, max_dim.clamp(64, 4096));
        }

        let res: Result<u64, String> = match output_format {
            BatchOutputFormat::AsciiTxt => {
                render_ascii_text(&source, config, 0)
                    .map_err(|e| e.to_string())
                    .and_then(|txt| {
                        write_bytes_atomic(out_p, txt.as_bytes()).map_err(|e| e.to_string())
                    })
            }
            BatchOutputFormat::SvgRisoPlates => {
                export_riso_plates_to_svg_with_palettes(&source, config, extra_palettes, 0, true, 1)
                    .map_err(|e| e.to_string())
                    .and_then(|svg_res| {
                        write_bytes_atomic(out_p, svg_res.svg.as_bytes())
                            .map_err(|e| e.to_string())
                    })
            }
            BatchOutputFormat::SvgPlotter => {
                let svg_res =
                    export_plotter_to_svg_with_palettes(&source, config, extra_palettes, 0);
                write_bytes_atomic(out_p, svg_res.svg.as_bytes()).map_err(|e| e.to_string())
            }
            BatchOutputFormat::SvgMosaic => {
                crate::engines::export_mosaic_to_svg(&source, config, extra_palettes)
                    .map_err(|e| e.to_string())
                    .and_then(|svg_res| {
                        write_bytes_atomic(out_p, svg_res.svg.as_bytes())
                            .map_err(|e| e.to_string())
                    })
            }
            BatchOutputFormat::SvgBlack | BatchOutputFormat::SvgColor => {
                render_frame_at_time(&source, config, extra_palettes, 0, None)
                    .map_err(|e| e.to_string())
                    .and_then(|rendered| {
                        let stride = if config.mode == RenderMode::Dither && config.effect_stack.is_empty() {
                            config.algorithm.scale.clamp(1, 32)
                        } else {
                            1
                        };
                        let mode = if output_format == BatchOutputFormat::SvgBlack {
                            SvgExportMode::BlackEmbroidery {
                                threshold: 0.5,
                                invert: false,
                            }
                        } else {
                            SvgExportMode::ColorLayers
                        };
                        let svg_res = export_frame_to_svg(&rendered.frame, mode, stride);
                        write_bytes_atomic(out_p, svg_res.svg.as_bytes())
                            .map_err(|e| e.to_string())
                    })
            }
            BatchOutputFormat::Png | BatchOutputFormat::Jpg { .. } | BatchOutputFormat::Webp => {
                let fmt = match output_format {
                    BatchOutputFormat::Png => ExportFormat::Png,
                    BatchOutputFormat::Jpg { quality } => ExportFormat::Jpg { quality },
                    BatchOutputFormat::Webp => ExportFormat::Webp,
                    _ => unreachable!(),
                };
                render_frame_at_time(&source, config, extra_palettes, 0, None)
                    .map_err(|e| e.to_string())
                    .and_then(|rendered| {
                        export_image_to_path(&rendered.frame, out_p, fmt, upscale_factor)
                            .map_err(|e| e.to_string())
                    })
            }
        };

        match res {
            Ok(written) => {
                processed += 1;
                total_bytes += written;
            }
            Err(e) => {
                failed += 1;
                errors.push(format!("{}: {e}", path.display()));
            }
        }
    }

    Ok(BatchReport {
        processed,
        failed,
        total_bytes,
        errors,
    })
}
