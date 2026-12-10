use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as FmtWrite;

use serde::{Deserialize, Serialize};

use crate::adjust::{apply_pre_adjust, compute_spatial_scale};
use crate::modulators::apply_modulators_to_config;
use crate::palette::{luminance, luminance_u8, PaletteSampler};
use crate::palette_io::{format_hex_color, slugify_id};
use crate::plotter::generate_plotter_drawing_with_palette;
use crate::print_marks::{
    compute_print_sheet_layout, pad_adjusted_for_bleed, render_svg_print_marks,
};
use crate::risograph::{extract_riso_plate_masks_scaled, paper_stock_rgb};
use crate::temporal::evaluate_config_at_frame;
use crate::types::{
    AudioFrameEnvelope, CropMarkStyle, DitherError, ImageFrame, Palette, PipelineConfig,
    PrintMarksConfig, QuantizeMode,
};

fn default_riso_dpi() -> f32 {
    300.0
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum SvgExportMode {
    /// Clean monochrome black vector paths ideal for screen print, plotters, and embroidery.
    #[serde(rename_all = "camelCase")]
    BlackEmbroidery { threshold: f32, invert: bool },
    /// Separates every distinct color into its own merged `<path>` layer.
    ColorLayers,
    /// Multi-drum Risograph spot-color plate export with optional bleed, crop marks & registration targets.
    #[serde(rename_all = "camelCase")]
    RisoPlates {
        registration_marks: bool,
        #[serde(default)]
        crop_marks: Option<CropMarkStyle>,
        #[serde(default)]
        bleed_mm: f32,
        #[serde(default = "default_riso_dpi")]
        dpi: f32,
        #[serde(default)]
        show_trim_box: bool,
    },
    /// Native pen-plotter stroke SVG (`<path fill="none" stroke="...">` & `<circle>`) with nearest-neighbor path sorting.
    PlotterStrokes,
    /// Native geometric mosaic polygon SVG (Voronoi / Delaunay / Stained Glass / Isometric facets).
    MosaicPolygons,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SvgExportResult {
    pub svg: String,
    pub layer_count: usize,
    pub contour_count: usize,
}

/// Converts a dithered `ImageFrame` into clean, watertight orthogonal SVG paths by merging
/// adjacent same-color pixels and eliminating interior edges + collinear vertices.
/// If `grid_stride > 1`, samples directly on the virtual dither grid and scales coordinates cleanly.
pub fn export_frame_to_svg(
    frame: &ImageFrame,
    mode: SvgExportMode,
    grid_stride: u32,
) -> SvgExportResult {
    let stride = grid_stride.clamp(1, 32) as usize;
    let gw = (frame.width as usize).div_ceil(stride);
    let gh = (frame.height as usize).div_ceil(stride);
    let fw = frame.width as usize;

    let mut svg = String::with_capacity(gw * gh * 2);
    let _ = writeln!(
        svg,
        r#"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {} {}" width="{}" height="{}" shape-rendering="crispEdges">"#,
        frame.width, frame.height, frame.width, frame.height
    );

    let mut layer_count = 0usize;
    let mut contour_count = 0usize;

    match mode {
        SvgExportMode::BlackEmbroidery { threshold, invert } => {
            let thresh = threshold.clamp(0.05, 0.95);
            let mut mask = vec![false; gw * gh];
            for gy in 0..gh {
                let sy = (gy * stride).min(frame.height as usize - 1);
                for gx in 0..gw {
                    let sx = (gx * stride).min(fw - 1);
                    let idx = (sy * fw + sx) * 4;
                    if frame.rgba[idx + 3] < 128 {
                        continue;
                    }
                    let lum = luminance_u8([
                        frame.rgba[idx],
                        frame.rgba[idx + 1],
                        frame.rgba[idx + 2],
                    ]);
                    let is_ink = if invert { lum >= thresh } else { lum <= thresh };
                    mask[gy * gw + gx] = is_ink;
                }
            }
            let (d, loops) = trace_mask_to_svg_path(
                &mask,
                gw,
                gh,
                stride,
                frame.width as usize,
                frame.height as usize,
            );
            if !d.is_empty() {
                layer_count = 1;
                contour_count = loops;
                let _ = writeln!(
                    svg,
                    r##"  <g id="ink_layer"><path fill="#000000" fill-rule="evenodd" d="{d}"/></g>"##
                );
            }
        }
        SvgExportMode::ColorLayers
        | SvgExportMode::RisoPlates { .. }
        | SvgExportMode::PlotterStrokes
        | SvgExportMode::MosaicPolygons => {
            // Quantize slightly only if raw post-FX created thousands of continuous colors
            let mut palette_bins: BTreeMap<[u8; 3], Vec<usize>> = BTreeMap::new();
            for gy in 0..gh {
                let sy = (gy * stride).min(frame.height as usize - 1);
                for gx in 0..gw {
                    let sx = (gx * stride).min(fw - 1);
                    let idx = (sy * fw + sx) * 4;
                    if frame.rgba[idx + 3] < 128 {
                        continue;
                    }
                    let rgb = [frame.rgba[idx], frame.rgba[idx + 1], frame.rgba[idx + 2]];
                    palette_bins.entry(rgb).or_default().push(gy * gw + gx);
                }
            }

            // If post-FX (like glow) produced > 48 unique shades, quantize into 6 uniform levels per channel
            // (0, 51, 102, 153, 204, 255) so pure white (#ffffff) and black (#000000) remain exact.
            let bins: BTreeMap<[u8; 3], Vec<usize>> = if palette_bins.len() > 48 {
                let qch = |c: u8| -> u8 { (((c as u16) * 5 + 127) / 255) as u8 * 51 };
                let mut reduced: BTreeMap<[u8; 3], Vec<usize>> = BTreeMap::new();
                for (rgb, cells) in palette_bins {
                    let q = [qch(rgb[0]), qch(rgb[1]), qch(rgb[2])];
                    reduced.entry(q).or_default().extend(cells);
                }
                reduced
            } else {
                palette_bins
            };

            let mut mask = vec![false; gw * gh];
            for (rgb, cells) in bins {
                mask.fill(false);
                for ci in cells {
                    mask[ci] = true;
                }
                let (d, loops) = trace_mask_to_svg_path(
                &mask,
                gw,
                gh,
                stride,
                frame.width as usize,
                frame.height as usize,
            );
                if !d.is_empty() {
                    layer_count += 1;
                    contour_count += loops;
                    let hex = format_hex_color(rgb);
                    let id = hex.trim_start_matches('#');
                    let _ = writeln!(
                        svg,
                        r#"  <g id="color_{id}"><path fill="{hex}" fill-rule="evenodd" d="{d}"/></g>"#
                    );
                }
            }
        }
    }

    svg.push_str("</svg>\n");

    SvgExportResult {
        svg,
        layer_count,
        contour_count,
    }
}

/// Exports true per-drum Risograph spot-color separation plates directly from source media + `PipelineConfig`.
/// Each active drum becomes its own `<g id="drum_..." data-ink="...">` with optional print registration crosshairs.
pub fn export_riso_plates_to_svg(
    source: &ImageFrame,
    config: &PipelineConfig,
    registration_marks: bool,
    grid_stride: u32,
) -> Result<SvgExportResult, DitherError> {
    export_riso_plates_to_svg_with_palettes(source, config, &[], 0, registration_marks, grid_stride)
}

/// Multi-layer spot-color Risograph SVG export resolving keyframes, modulators, generator canvas,
/// misregistration drift, and custom/user palettes when `riso.sync_palette` is enabled.
pub fn export_riso_plates_to_svg_with_palettes(
    source: &ImageFrame,
    config: &PipelineConfig,
    extra_palettes: &[crate::types::Palette],
    frame_index: u32,
    registration_marks: bool,
    grid_stride: u32,
) -> Result<SvgExportResult, DitherError> {
    export_riso_plates_to_svg_with_context(
        source,
        config,
        extra_palettes,
        frame_index,
        None,
        registration_marks,
        grid_stride,
    )
}

/// Full context-aware Risograph SVG plate export including audio-reactive modulator envelopes.
pub fn export_riso_plates_to_svg_with_context(
    source: &ImageFrame,
    config: &PipelineConfig,
    extra_palettes: &[crate::types::Palette],
    frame_index: u32,
    audio: Option<&[AudioFrameEnvelope]>,
    registration_marks: bool,
    grid_stride: u32,
) -> Result<SvgExportResult, DitherError> {
    let marks = PrintMarksConfig {
        crop_marks: if registration_marks {
            CropMarkStyle::Standard
        } else {
            CropMarkStyle::None
        },
        bleed_mm: 0.0,
        dpi: 300.0,
        registration_marks,
        show_trim_box: false,
        paper_color: None,
    };
    export_riso_plates_to_svg_with_print_marks(
        source,
        config,
        extra_palettes,
        frame_index,
        audio,
        &marks,
        grid_stride,
    )
}

/// Full print-ready Risograph SVG plate export with configurable bleed (mm/DPI), trim-box guide,
/// and Standard or Japanese double-line (*tonbo*) crop marks.
pub fn export_riso_plates_to_svg_with_print_marks(
    source: &ImageFrame,
    config: &PipelineConfig,
    extra_palettes: &[crate::types::Palette],
    frame_index: u32,
    audio: Option<&[AudioFrameEnvelope]>,
    marks: &PrintMarksConfig,
    grid_stride: u32,
) -> Result<SvgExportResult, DitherError> {
    let stride = grid_stride.clamp(1, 32) as usize;
    let mut effective = evaluate_config_at_frame(config, frame_index);
    apply_modulators_to_config(&mut effective, frame_index, audio);

    let working = crate::pipeline::prepare_working_source_cow(source, &effective, frame_index);
    let adjusted = apply_pre_adjust(working.as_ref(), &effective.pre_adjust);
    let palette_ramp = if effective.riso.sync_palette {
        Some(
            crate::palette::PaletteSampler::from_config_with_palettes(
                &effective.color,
                extra_palettes,
            )?
            .ramp_u8,
        )
    } else {
        None
    };
    let spatial_scale =
        compute_spatial_scale(source.width, source.height, working.width, working.height);

    let layout = compute_print_sheet_layout(working.width, working.height, marks);
    let plate_adjusted = if layout.bleed_px > 0 {
        std::borrow::Cow::Owned(pad_adjusted_for_bleed(
            &adjusted,
            working.width as usize,
            working.height as usize,
            layout.bleed_px,
        ))
    } else {
        std::borrow::Cow::Borrowed(adjusted.as_slice())
    };
    let (plates, gw, gh) = extract_riso_plate_masks_scaled(
        plate_adjusted.as_ref(),
        layout.bleed_w as u32,
        layout.bleed_h as u32,
        &effective,
        palette_ramp.as_deref(),
        frame_index,
        stride as u32,
        spatial_scale,
    );

    let paper = paper_stock_rgb(effective.riso.paper_stock, effective.riso.custom_paper);
    let dark_paper = luminance(paper[0], paper[1], paper[2]) < 0.22;
    let blend_mode = if dark_paper { "screen" } else { "multiply" };

    let total_w = layout.total_w;
    let total_h = layout.total_h;

    let mut svg = String::with_capacity(gw * gh * 2);
    let _ = writeln!(
        svg,
        r#"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {total_w} {total_h}" width="{total_w}" height="{total_h}" data-trim-box="{} {} {} {}" data-bleed-mm="{:.2}" data-dpi="{:.0}" shape-rendering="crispEdges">"#,
        layout.trim_x0,
        layout.trim_y0,
        layout.trim_w,
        layout.trim_h,
        layout.bleed_mm,
        layout.dpi,
    );

    let mut layer_count = 0usize;
    let mut contour_count = 0usize;

    for (idx, plate) in plates.iter().enumerate() {
        let (d, loops) = trace_mask_to_svg_path(
            &plate.mask,
            gw,
            gh,
            stride,
            layout.bleed_w,
            layout.bleed_h,
        );
        if d.is_empty() {
            continue;
        }
        layer_count += 1;
        contour_count += loops;
        let hex = format_hex_color(plate.color);
        let slug = slugify_id(&plate.name);
        let escaped_name = escape_xml_attr(&plate.name);
        let tx = layout.bleed_x0;
        let ty = layout.bleed_y0;
        let _ = writeln!(
            svg,
            r#"  <g id="drum_{}_{slug}" data-ink="{escaped_name}" style="mix-blend-mode:{blend_mode}" transform="translate({tx},{ty})"><path fill="{hex}" fill-rule="evenodd" d="{d}"/></g>"#,
            idx + 1,
        );
    }

    svg.push_str(&render_svg_print_marks(&layout, marks));
    svg.push_str("</svg>\n");

    Ok(SvgExportResult {
        svg,
        layer_count,
        contour_count,
    })
}

/// Exports true native stroke-based SVG primitives (`<path fill="none" stroke="..."/>` and `<circle>`)
/// directly from the Plotter Engine's `VectorDrawing` IR, sorted for minimal pen-up travel.
pub fn export_plotter_to_svg(
    source: &ImageFrame,
    config: &PipelineConfig,
    frame_index: u32,
) -> SvgExportResult {
    export_plotter_to_svg_with_context(source, config, &[], frame_index, None)
}

/// Exports native Plotter stroke SVG with custom/user palettes resolved for `plotter.sync_palette`.
pub fn export_plotter_to_svg_with_palettes(
    source: &ImageFrame,
    config: &PipelineConfig,
    extra_palettes: &[Palette],
    frame_index: u32,
) -> SvgExportResult {
    export_plotter_to_svg_with_context(source, config, extra_palettes, frame_index, None)
}

/// Exports native Plotter stroke SVG with custom/user palettes and optional audio envelope modulation.
pub fn export_plotter_to_svg_with_context(
    source: &ImageFrame,
    config: &PipelineConfig,
    extra_palettes: &[Palette],
    frame_index: u32,
    audio: Option<&[AudioFrameEnvelope]>,
) -> SvgExportResult {
    let mut effective = evaluate_config_at_frame(config, frame_index);
    apply_modulators_to_config(&mut effective, frame_index, audio);
    let working = crate::pipeline::prepare_working_source_cow(source, &effective, frame_index);
    let adjusted = apply_pre_adjust(working.as_ref(), &effective.pre_adjust);
    let spatial_scale = compute_spatial_scale(
        source.width,
        source.height,
        working.width,
        working.height,
    );
    let (palette_ramp, quantize_mode): (Vec<[u8; 3]>, QuantizeMode) =
        if effective.plotter.sync_palette {
            PaletteSampler::from_config_with_palettes(&effective.color, extra_palettes)
                .map(|s| (s.ramp_u8, s.mode))
                .unwrap_or_else(|_| (Vec::new(), effective.color.mode))
        } else {
            (Vec::new(), effective.color.mode)
        };
    let drawing = generate_plotter_drawing_with_palette(
        &adjusted,
        working.width,
        working.height,
        &effective.plotter,
        spatial_scale,
        &palette_ramp,
        quantize_mode,
    );

    let mut svg = String::with_capacity(
        (drawing.polylines.len() * 64 + drawing.circles.len() * 48).max(1024),
    );
    let _ = writeln!(
        svg,
        r#"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {} {}" width="{}" height="{}" stroke-linecap="round" stroke-linejoin="round">"#,
        drawing.width, drawing.height, drawing.width, drawing.height
    );

    if let Some(bg) = drawing.bg_color {
        let hex = format_hex_color(bg);
        let _ = writeln!(
            svg,
            r#"  <rect id="paper_bg" width="{}" height="{}" fill="{hex}"/>"#,
            drawing.width, drawing.height
        );
    }

    // Group polylines by color so multi-pen plotters get one `<g>` layer per pen color
    let mut pen_lines: BTreeMap<[u8; 3], Vec<usize>> = BTreeMap::new();
    for (idx, pl) in drawing.polylines.iter().enumerate() {
        if pl.points.len() >= 2 {
            pen_lines.entry(pl.color).or_default().push(idx);
        }
    }

    let mut pen_circles: BTreeMap<[u8; 3], Vec<usize>> = BTreeMap::new();
    for (idx, c) in drawing.circles.iter().enumerate() {
        pen_circles.entry(c.color).or_default().push(idx);
    }

    let mut all_colors: BTreeMap<[u8; 3], ()> = BTreeMap::new();
    for &c in pen_lines.keys() {
        all_colors.insert(c, ());
    }
    for &c in pen_circles.keys() {
        all_colors.insert(c, ());
    }

    let mut layer_count = 0usize;
    let mut contour_count = 0usize;

    for (rgb, _) in all_colors {
        layer_count += 1;
        let hex = format_hex_color(rgb);
        let id = hex.trim_start_matches('#');
        let _ = writeln!(svg, r#"  <g id="pen_{id}">"#);

        if let Some(indices) = pen_lines.get(&rgb) {
            for &pi in indices {
                let pl = &drawing.polylines[pi];
                contour_count += 1;
                let _ = write!(
                    svg,
                    r#"    <path fill="none" stroke="{hex}" stroke-width="{:.2}" d="M{:.2} {:.2}"#,
                    pl.stroke_width, pl.points[0][0], pl.points[0][1]
                );
                for pt in &pl.points[1..] {
                    let _ = write!(svg, " L{:.2} {:.2}", pt[0], pt[1]);
                }
                svg.push_str("\"/>\n");
            }
        }

        if let Some(indices) = pen_circles.get(&rgb) {
            for &ci in indices {
                let c = &drawing.circles[ci];
                contour_count += 1;
                let _ = writeln!(
                    svg,
                    r#"    <circle cx="{:.2}" cy="{:.2}" r="{:.2}" fill="{hex}"/>"#,
                    c.cx, c.cy, c.radius
                );
            }
        }

        svg.push_str("  </g>\n");
    }

    svg.push_str("</svg>\n");

    SvgExportResult {
        svg,
        layer_count,
        contour_count,
    }
}

/// Traces exact orthogonal closed loops around `true` cells in `mask` (`gw × gh`) by emitting
/// directed perimeter edges around foreground pixels and stitching them with collinear merging.
fn trace_mask_to_svg_path(
    mask: &[bool],
    gw: usize,
    gh: usize,
    stride: usize,
    max_w: usize,
    max_h: usize,
) -> (String, usize) {
    // Map start vertex (x, y) -> outgoing target vertices
    let mut adj: HashMap<(usize, usize), Vec<(usize, usize)>> = HashMap::new();

    for y in 0..gh {
        for x in 0..gw {
            if !mask[y * gw + x] {
                continue;
            }
            // Top edge: (x, y) -> (x+1, y) if top neighbor is empty
            if y == 0 || !mask[(y - 1) * gw + x] {
                adj.entry((x, y)).or_default().push((x + 1, y));
            }
            // Right edge: (x+1, y) -> (x+1, y+1) if right neighbor is empty
            if x + 1 >= gw || !mask[y * gw + (x + 1)] {
                adj.entry((x + 1, y)).or_default().push((x + 1, y + 1));
            }
            // Bottom edge: (x+1, y+1) -> (x, y+1) if bottom neighbor is empty
            if y + 1 >= gh || !mask[(y + 1) * gw + x] {
                adj.entry((x + 1, y + 1)).or_default().push((x, y + 1));
            }
            // Left edge: (x, y+1) -> (x, y) if left neighbor is empty
            if x == 0 || !mask[y * gw + (x - 1)] {
                adj.entry((x, y + 1)).or_default().push((x, y));
            }
        }
    }

    let mut path_d = String::new();
    let mut loops = 0usize;

    let mut starts: Vec<(usize, usize)> = adj.keys().copied().collect();
    starts.sort_unstable();
    for start in starts {
        loop {
            let next_opt = adj.get_mut(&start).and_then(|v| v.pop());
            let Some(mut curr) = next_opt else {
                break;
            };

            let mut poly = vec![start];
            let mut prev = start;

            while curr != start {
                poly.push(curr);
                let dx = curr.0 as isize - prev.0 as isize;
                let dy = curr.1 as isize - prev.1 as isize;

                // Prefer right-most turn at saddle corners (chessboard 2x2 diagonal touch)
                // to guarantee non-self-intersecting watertight polygons for embroidery/CAD.
                let next_pt = if let Some(outs) = adj.get_mut(&curr) {
                    if outs.is_empty() {
                        break;
                    }
                    let pick_idx = if outs.len() == 1 {
                        0
                    } else {
                        // Right turn vector for (dx, dy) in screen coords (+y down) is (-dy, dx)
                        let rx = -dy;
                        let ry = dx;
                        outs.iter()
                            .position(|&(nx, ny)| {
                                (nx as isize - curr.0 as isize) == rx
                                    && (ny as isize - curr.1 as isize) == ry
                            })
                            .unwrap_or(0)
                    };
                    outs.swap_remove(pick_idx)
                } else {
                    break;
                };
                prev = curr;
                curr = next_pt;
            }

            if poly.len() < 4 {
                continue;
            }

            // Simplify collinear consecutive orthogonal segments
            let mut corners: Vec<(usize, usize)> = Vec::with_capacity(poly.len());
            let n = poly.len();
            for i in 0..n {
                let p_prev = poly[(i + n - 1) % n];
                let p_cur = poly[i];
                let p_next = poly[(i + 1) % n];
                let same_x = p_prev.0 == p_cur.0 && p_cur.0 == p_next.0;
                let same_y = p_prev.1 == p_cur.1 && p_cur.1 == p_next.1;
                if !same_x && !same_y {
                    corners.push(p_cur);
                }
            }

            if corners.len() >= 3 {
                loops += 1;
                let (x0, y0) = (
                    (corners[0].0 * stride).min(max_w),
                    (corners[0].1 * stride).min(max_h),
                );
                let _ = write!(path_d, "M{x0} {y0}");
                let mut lx = x0;
                let mut ly = y0;
                for &(cx, cy) in &corners[1..] {
                    let sx = (cx * stride).min(max_w);
                    let sy = (cy * stride).min(max_h);
                    if sx != lx && sy == ly {
                        let _ = write!(path_d, "H{sx}");
                    } else if sy != ly && sx == lx {
                        let _ = write!(path_d, "V{sy}");
                    } else {
                        let _ = write!(path_d, "L{sx} {sy}");
                    }
                    lx = sx;
                    ly = sy;
                }
                path_d.push('Z');
            }
        }
    }

    (path_d, loops)
}

fn is_valid_xml_1_0_char(ch: char) -> bool {
    matches!(
        ch,
        '\u{09}'
            | '\u{0A}'
            | '\u{0D}'
            | '\u{20}'..='\u{D7FF}'
            | '\u{E000}'..='\u{FFFD}'
            | '\u{10000}'..='\u{10FFFF}'
    )
}

fn escape_xml_attr(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if !is_valid_xml_1_0_char(ch) {
            continue;
        }
        match ch {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}
