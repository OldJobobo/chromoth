use rayon::prelude::*;

use crate::palette::{luminance, srgb_to_oklab, PaletteSampler};
use crate::types::{PipelineConfig, PlotterAlgorithm, PlotterConfig, QuantizeMode};

#[derive(Debug, Clone)]
pub struct PlotterPolyline {
    pub points: Vec<[f32; 2]>,
    pub stroke_width: f32,
    pub color: [u8; 3],
}

#[derive(Debug, Clone)]
pub struct PlotterCircle {
    pub cx: f32,
    pub cy: f32,
    pub radius: f32,
    pub color: [u8; 3],
}

/// First-class vector intermediate representation shared by both the anti-aliased
/// SDF stroke rasterizer and the native stroke-based SVG exporter.
#[derive(Debug, Clone)]
pub struct VectorDrawing {
    pub width: u32,
    pub height: u32,
    pub bg_color: Option<[u8; 3]>,
    pub polylines: Vec<PlotterPolyline>,
    pub circles: Vec<PlotterCircle>,
}

impl VectorDrawing {
    /// Greedy nearest-neighbor stroke ordering (with reversal) to minimize pen-up travel distance.
    pub fn optimize_stroke_order(&mut self) {
        let n = self.polylines.len();
        if n <= 2 {
            return;
        }
        let mut used = vec![false; n];
        let mut ordered = Vec::with_capacity(n);

        // Start from the polyline closest to top-left origin
        let mut cur_idx = 0usize;
        let mut best_d = f32::MAX;
        for (i, pl) in self.polylines.iter().enumerate() {
            if let Some(&p) = pl.points.first() {
                let d = p[0] * p[0] + p[1] * p[1];
                if d < best_d {
                    best_d = d;
                    cur_idx = i;
                }
            }
        }

        used[cur_idx] = true;
        let mut cur_end = *self.polylines[cur_idx].points.last().unwrap_or(&[0.0, 0.0]);
        ordered.push(std::mem::replace(
            &mut self.polylines[cur_idx],
            PlotterPolyline {
                points: Vec::new(),
                stroke_width: 1.0,
                color: [0, 0, 0],
            },
        ));

        for _ in 1..n {
            let mut best_next = None;
            let mut best_rev = false;
            let mut best_dist = f32::MAX;

            for (i, pl) in self.polylines.iter().enumerate() {
                if used[i] || pl.points.is_empty() {
                    continue;
                }
                let p_start = pl.points[0];
                let d_start = (p_start[0] - cur_end[0]).powi(2) + (p_start[1] - cur_end[1]).powi(2);
                if d_start < best_dist {
                    best_dist = d_start;
                    best_next = Some(i);
                    best_rev = false;
                }
                let p_end = *pl.points.last().unwrap();
                let d_end = (p_end[0] - cur_end[0]).powi(2) + (p_end[1] - cur_end[1]).powi(2);
                if d_end < best_dist {
                    best_dist = d_end;
                    best_next = Some(i);
                    best_rev = true;
                }
            }

            let Some(next_i) = best_next else {
                break;
            };
            used[next_i] = true;
            let mut pl = std::mem::replace(
                &mut self.polylines[next_i],
                PlotterPolyline {
                    points: Vec::new(),
                    stroke_width: 1.0,
                    color: [0, 0, 0],
                },
            );
            if best_rev {
                pl.points.reverse();
            }
            cur_end = *pl.points.last().unwrap_or(&cur_end);
            ordered.push(pl);
        }

        self.polylines = ordered;
    }

    /// Trims polylines and circles to match progressive `draw_progress` (`0.0..=1.0`).
    pub fn apply_draw_progress(&mut self, progress: f32) {
        let p = progress.clamp(0.0, 1.0);
        if p >= 0.999 {
            return;
        }
        if p <= 0.001 {
            self.polylines.clear();
            self.circles.clear();
            return;
        }

        if !self.polylines.is_empty() {
            let mut total_len = 0.0f32;
            let seg_lens: Vec<f32> = self
                .polylines
                .iter()
                .map(|pl| {
                    let l: f32 = pl
                        .points
                        .windows(2)
                        .map(|w| ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2)).sqrt())
                        .sum();
                    total_len += l;
                    l
                })
                .collect();

            let target = total_len * p;
            let mut acc = 0.0f32;
            let mut trimmed = Vec::new();

            for (pl, len) in self.polylines.drain(..).zip(seg_lens) {
                if acc + len <= target {
                    acc += len;
                    trimmed.push(pl);
                } else {
                    let rem = (target - acc).max(0.0);
                    if rem > 0.25 && pl.points.len() >= 2 {
                        let mut pts = vec![pl.points[0]];
                        let mut walked = 0.0f32;
                        for w in pl.points.windows(2) {
                            let dx = w[1][0] - w[0][0];
                            let dy = w[1][1] - w[0][1];
                            let d = (dx * dx + dy * dy).sqrt();
                            if walked + d >= rem {
                                let t = if d > 1e-5 { (rem - walked) / d } else { 0.0 };
                                pts.push([w[0][0] + dx * t, w[0][1] + dy * t]);
                                break;
                            }
                            walked += d;
                            pts.push(w[1]);
                        }
                        if pts.len() >= 2 {
                            trimmed.push(PlotterPolyline {
                                points: pts,
                                stroke_width: pl.stroke_width,
                                color: pl.color,
                            });
                        }
                    }
                    break;
                }
            }
            self.polylines = trimmed;
        }

        if !self.circles.is_empty() {
            let keep = ((self.circles.len() as f32) * p).round() as usize;
            self.circles.truncate(keep);
        }
    }
}

#[inline]
fn hash_u32(mut x: u32) -> f32 {
    x = (x ^ 61) ^ (x >> 16);
    x = x.wrapping_add(x << 3);
    x ^= x >> 4;
    x = x.wrapping_mul(0x27d4_eb2d);
    x ^= x >> 15;
    (x & 0x00FF_FFFF) as f32 / 16_777_215.0
}

#[inline]
fn sample_bilinear_tone_and_rgb(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    x: f32,
    y: f32,
    invert_tone: bool,
) -> (f32, [u8; 3]) {
    let sx = x.clamp(0.0, (w - 1) as f32);
    let sy = y.clamp(0.0, (h - 1) as f32);
    let x0 = sx.floor() as usize;
    let y0 = sy.floor() as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = sx - x0 as f32;
    let fy = sy - y0 as f32;

    let p00 = pixels[y0 * w + x0];
    let p10 = pixels[y0 * w + x1];
    let p01 = pixels[y1 * w + x0];
    let p11 = pixels[y1 * w + x1];

    let mut rgb = [0.0f32; 3];
    for c in 0..3 {
        let top = p00[c] + (p10[c] - p00[c]) * fx;
        let bot = p01[c] + (p11[c] - p01[c]) * fx;
        rgb[c] = top + (bot - top) * fy;
    }

    let lum = luminance(rgb[0], rgb[1], rgb[2]).clamp(0.0, 1.0);
    let tone = if invert_tone { lum } else { 1.0 - lum };
    let u8_rgb = [
        (rgb[0].clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgb[1].clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgb[2].clamp(0.0, 1.0) * 255.0).round() as u8,
    ];
    (tone, u8_rgb)
}

/// Resolved effective colors for a Plotter render after applying active Palette Bank sync.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedPlotterColors {
    pub bg_color: Option<[u8; 3]>,
    pub mono_ink: [u8; 3],
    pub pen_colors: Vec<[u8; 3]>,
    pub pen_oklab: Vec<[f32; 3]>,
}

#[inline]
fn rgb_dist2_i32(a: [u8; 3], b: [u8; 3]) -> i32 {
    let dr = a[0] as i32 - b[0] as i32;
    let dg = a[1] as i32 - b[1] as i32;
    let db = a[2] as i32 - b[2] as i32;
    dr * dr + dg * dg + db * db
}

#[inline]
fn rgb_luma_i32(c: [u8; 3]) -> i32 {
    2126 * c[0] as i32 + 7152 * c[1] as i32 + 722 * c[2] as i32
}

/// Resolves effective Plotter paper and pen colors from `cfg` and the active Palette Bank ramp.
/// When `cfg.sync_palette` is enabled and `palette_colors` is non-empty:
/// - If `cfg.palette_bg` is enabled, paper background uses the palette's darkest swatch on
///   `invert_tone` (light-on-dark) or lightest swatch on `!invert_tone` (dark-on-paper).
/// - Candidate multi-pen inks exclude swatches too close to the active paper stock so strokes stay
///   legible (matching Risograph's contrast threshold).
/// - Mono pen uses explicit `cfg.ink_palette_slot` when in range, otherwise the highest-contrast
///   pen against the active background.
pub fn resolve_plotter_colors(
    cfg: &PlotterConfig,
    palette_colors: &[[u8; 3]],
) -> ResolvedPlotterColors {
    if !cfg.sync_palette || palette_colors.is_empty() {
        return ResolvedPlotterColors {
            bg_color: cfg.bg_color,
            mono_ink: cfg.ink_color,
            pen_colors: Vec::new(),
            pen_oklab: Vec::new(),
        };
    }

    const PAPER_CONTRAST_THRESHOLD2: i32 = 1275;

    let bg_color = if cfg.palette_bg {
        let mut chosen = palette_colors[0];
        let mut best_luma = rgb_luma_i32(chosen);
        for &c in &palette_colors[1..] {
            let l = rgb_luma_i32(c);
            let better = if cfg.invert_tone {
                l < best_luma
            } else {
                l > best_luma
            };
            if better {
                best_luma = l;
                chosen = c;
            }
        }
        Some(chosen)
    } else {
        cfg.bg_color
    };

    let mut unique_colors: Vec<[u8; 3]> = Vec::with_capacity(palette_colors.len());
    for &c in palette_colors {
        if !unique_colors.contains(&c) {
            unique_colors.push(c);
        }
    }

    let pen_colors: Vec<[u8; 3]> = if let Some(bg) = bg_color {
        let contrasting: Vec<[u8; 3]> = unique_colors
            .iter()
            .copied()
            .filter(|&c| rgb_dist2_i32(c, bg) >= PAPER_CONTRAST_THRESHOLD2)
            .collect();
        if !contrasting.is_empty() {
            contrasting
        } else {
            let mut best = unique_colors[0];
            let mut best_d2 = rgb_dist2_i32(best, bg);
            for &c in &unique_colors[1..] {
                let d2 = rgb_dist2_i32(c, bg);
                if d2 > best_d2 {
                    best_d2 = d2;
                    best = c;
                }
            }
            vec![best]
        }
    } else {
        unique_colors
    };

    let mono_ink = if let Some(slot) = cfg.ink_palette_slot.filter(|&s| s < palette_colors.len()) {
        palette_colors[slot]
    } else {
        let ref_bg = bg_color.unwrap_or(if cfg.invert_tone {
            [0, 0, 0]
        } else {
            [255, 255, 255]
        });
        let mut best = pen_colors[0];
        let mut best_d2 = rgb_dist2_i32(best, ref_bg);
        for &c in &pen_colors[1..] {
            let d2 = rgb_dist2_i32(c, ref_bg);
            if d2 > best_d2 {
                best_d2 = d2;
                best = c;
            }
        }
        best
    };

    let pen_oklab: Vec<[f32; 3]> = pen_colors
        .iter()
        .map(|c| srgb_to_oklab(c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0))
        .collect();

    ResolvedPlotterColors {
        bg_color,
        mono_ink,
        pen_colors,
        pen_oklab,
    }
}

#[inline]
fn pick_stroke_color(
    cfg: &PlotterConfig,
    resolved: &ResolvedPlotterColors,
    quantize_mode: QuantizeMode,
    sampled: [u8; 3],
) -> [u8; 3] {
    if !cfg.use_source_color {
        return resolved.mono_ink;
    }
    if cfg.sync_palette && !resolved.pen_colors.is_empty() {
        if resolved.pen_colors.len() == 1 {
            return resolved.pen_colors[0];
        }
        return match quantize_mode {
            QuantizeMode::LuminanceRamp => {
                let lum = luminance(
                    sampled[0] as f32 / 255.0,
                    sampled[1] as f32 / 255.0,
                    sampled[2] as f32 / 255.0,
                );
                let max_idx = (resolved.pen_colors.len() - 1) as f32;
                let idx = (lum * max_idx).round().clamp(0.0, max_idx) as usize;
                resolved.pen_colors[idx]
            }
            QuantizeMode::NearestOklab => {
                let target = srgb_to_oklab(
                    sampled[0] as f32 / 255.0,
                    sampled[1] as f32 / 255.0,
                    sampled[2] as f32 / 255.0,
                );
                let mut best_idx = 0usize;
                let mut best_dist = f32::MAX;
                for (i, lab) in resolved.pen_oklab.iter().enumerate() {
                    let dl = target[0] - lab[0];
                    let da = target[1] - lab[1];
                    let db = target[2] - lab[2];
                    let d = dl * dl + da * da + db * db;
                    if d < best_dist {
                        best_dist = d;
                        best_idx = i;
                    }
                }
                resolved.pen_colors[best_idx]
            }
            QuantizeMode::NearestRgb => {
                let mut best_idx = 0usize;
                let mut best_dist = i64::MAX;
                for (i, c) in resolved.pen_colors.iter().enumerate() {
                    let dr = sampled[0] as i64 - c[0] as i64;
                    let dg = sampled[1] as i64 - c[1] as i64;
                    let db = sampled[2] as i64 - c[2] as i64;
                    let d = 2 * dr * dr + 4 * dg * dg + 3 * db * db;
                    if d < best_dist {
                        best_dist = d;
                        best_idx = i;
                    }
                }
                resolved.pen_colors[best_idx]
            }
        };
    }
    // Unlinked raw source color: quantize to 16-level steps so SVG groups stay compact
    [
        ((sampled[0] as u16 + 8) / 16 * 16).min(255) as u8,
        ((sampled[1] as u16 + 8) / 16 * 16).min(255) as u8,
        ((sampled[2] as u16 + 8) / 16 * 16).min(255) as u8,
    ]
}

/// Builds the complete `VectorDrawing` for the active `PlotterConfig` (without external palette ramp).
pub fn generate_plotter_drawing(
    adjusted: &[[f32; 4]],
    width: u32,
    height: u32,
    cfg: &PlotterConfig,
) -> VectorDrawing {
    generate_plotter_drawing_with_palette(
        adjusted,
        width,
        height,
        cfg,
        1.0,
        &[],
        QuantizeMode::NearestOklab,
    )
}

/// Resolution-independent plotter generator scaled by `spatial_scale` (without external palette ramp).
pub fn generate_plotter_drawing_scaled(
    adjusted: &[[f32; 4]],
    width: u32,
    height: u32,
    cfg: &PlotterConfig,
    spatial_scale: f32,
) -> VectorDrawing {
    generate_plotter_drawing_with_palette(
        adjusted,
        width,
        height,
        cfg,
        spatial_scale,
        &[],
        QuantizeMode::NearestOklab,
    )
}

/// Resolution-independent plotter generator connected to the active Palette Bank ramp & quantize mode.
pub fn generate_plotter_drawing_with_palette(
    adjusted: &[[f32; 4]],
    width: u32,
    height: u32,
    cfg: &PlotterConfig,
    spatial_scale: f32,
    palette_colors: &[[u8; 3]],
    quantize_mode: QuantizeMode,
) -> VectorDrawing {
    let w = width as usize;
    let h = height as usize;
    let s = spatial_scale.max(0.05);
    let resolved = resolve_plotter_colors(cfg, palette_colors);
    let mut drawing = match cfg.algorithm {
        PlotterAlgorithm::LineRaster => {
            generate_line_raster(adjusted, w, h, cfg, &resolved, quantize_mode, s)
        }
        PlotterAlgorithm::FlowField => {
            generate_flow_field(adjusted, w, h, cfg, &resolved, quantize_mode, s)
        }
        PlotterAlgorithm::VoronoiStipple => {
            generate_voronoi_stipple(adjusted, w, h, cfg, &resolved, quantize_mode, s)
        }
        PlotterAlgorithm::SquiggleSpiral => {
            generate_squiggle_spiral(adjusted, w, h, cfg, &resolved, quantize_mode, s)
        }
        PlotterAlgorithm::ScanLines => {
            generate_scan_lines(adjusted, w, h, cfg, &resolved, quantize_mode, s)
        }
    };

    if matches!(
        cfg.algorithm,
        PlotterAlgorithm::LineRaster | PlotterAlgorithm::FlowField | PlotterAlgorithm::ScanLines
    ) {
        drawing.optimize_stroke_order();
    }
    drawing.apply_draw_progress(cfg.draw_progress);
    drawing
}

/// 5. Rutt-Etra / Joy Division Scanline Relief (5th AxiDraw Vector Mode).
/// Deflects horizontal scanlines upward by local luminance/ink density with true front-to-back
/// hidden-line horizon occlusion and Palette Bank pen segmentation.
fn generate_scan_lines(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &PlotterConfig,
    resolved: &ResolvedPlotterColors,
    quantize_mode: QuantizeMode,
    s: f32,
) -> VectorDrawing {
    let wf = w as f32;
    let hf = h as f32;
    let spacing = (cfg.spacing.clamp(3.0, 32.0) * s).max(2.0);
    let base_min = cfg.min_stroke.clamp(0.2, 4.0);
    let stroke_w = ((base_min + cfg.max_stroke.clamp(base_min, 12.0)) * 0.5) * s;
    let thresh = cfg.threshold.clamp(0.0, 0.9);
    let elev_px = (0.28 + cfg.curvature.clamp(0.0, 1.0) * 1.45) * (hf * 0.14);
    let step_x = (spacing * 0.42).clamp((2.0 * s).max(1.0), (6.0 * s).max(2.0));
    let cols = ((wf / step_x).ceil() as usize).max(2);
    let rows = ((hf / spacing).round() as usize).clamp(12, 260);

    // Front-to-back horizon array: tracks highest (smallest Y) foreground ridge drawn at each column
    let mut horizon = vec![hf + 64.0f32; cols];
    let mut polylines: Vec<PlotterPolyline> = Vec::with_capacity(rows * 2);

    // Scan bottom-to-top so foreground ridges naturally occlude background scanlines
    for row_idx in (0..rows).rev() {
        let base_y = ((row_idx as f32 + 0.5) / rows as f32) * (hf - 1.0);
        let mut cur_pts: Vec<[f32; 2]> = Vec::new();
        let mut cur_col = resolved.mono_ink;

        for c in 0..cols {
            let x = ((c as f32) / (cols - 1) as f32) * (wf - 1.0);
            let xi = (x.round() as usize).min(w - 1);
            let yi = (base_y.round() as usize).min(h - 1);
            let p = pixels[yi * w + xi];
            let lum = luminance(p[0], p[1], p[2]);
            let signal = if cfg.invert_tone { lum } else { 1.0 - lum };
            let active = signal >= thresh * 0.45 && p[3] > 0.1;

            let y_proj = (base_y - signal * elev_px).clamp(0.0, hf - 1.0);
            let visible = y_proj <= horizon[c];
            if y_proj < horizon[c] {
                horizon[c] = y_proj;
            }

            if active && visible {
                let sampled_u8 = [
                    (p[0].clamp(0.0, 1.0) * 255.0).round() as u8,
                    (p[1].clamp(0.0, 1.0) * 255.0).round() as u8,
                    (p[2].clamp(0.0, 1.0) * 255.0).round() as u8,
                ];
                let col = pick_stroke_color(cfg, resolved, quantize_mode, sampled_u8);
                if !cur_pts.is_empty() && col != cur_col {
                    cur_pts.push([x, y_proj]);
                    if cur_pts.len() >= 2 {
                        polylines.push(PlotterPolyline {
                            points: std::mem::take(&mut cur_pts),
                            stroke_width: stroke_w,
                            color: cur_col,
                        });
                    }
                    cur_pts.push([x, y_proj]);
                    cur_col = col;
                } else {
                    if cur_pts.is_empty() {
                        cur_col = col;
                    }
                    cur_pts.push([x, y_proj]);
                }
            } else if cur_pts.len() >= 2 {
                polylines.push(PlotterPolyline {
                    points: std::mem::take(&mut cur_pts),
                    stroke_width: stroke_w,
                    color: cur_col,
                });
            } else {
                cur_pts.clear();
            }
        }

        if cur_pts.len() >= 2 {
            polylines.push(PlotterPolyline {
                points: cur_pts,
                stroke_width: stroke_w,
                color: cur_col,
            });
        }
    }

    VectorDrawing {
        width: w as u32,
        height: h as u32,
        bg_color: resolved.bg_color,
        polylines,
        circles: Vec::new(),
    }
}

/// 1. Variable-Width & Wavy Line Raster (DrawingBot / copperplate engraving style).
fn generate_line_raster(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &PlotterConfig,
    resolved: &ResolvedPlotterColors,
    quantize_mode: QuantizeMode,
    s: f32,
) -> VectorDrawing {
    let spacing = (cfg.spacing.clamp(3.0, 32.0) * s).max(1.5);
    let base_min = cfg.min_stroke.clamp(0.2, 4.0);
    let min_w = base_min * s;
    let max_w = cfg.max_stroke.clamp(base_min, 12.0) * s;
    let thresh = cfg.threshold.clamp(0.0, 0.9);
    let curv = cfg.curvature.clamp(0.0, 1.0);
    let rad = cfg.angle.to_radians();
    let (sin_a, cos_a) = rad.sin_cos();

    let wf = w as f32;
    let hf = h as f32;
    let cx = wf * 0.5;
    let cy = hf * 0.5;
    let diag = (wf * wf + hf * hf).sqrt();
    let half_d = diag * 0.5 + spacing;
    let step = (spacing * 0.45).clamp((2.0 * s).max(1.0), (5.0 * s).max(2.0));
    let wave_amp = curv * spacing * 0.44;
    let wave_freq = (0.14 + curv * 0.18) / s;
    let width_step = (0.5 * s).max(0.25);
    let width_delta = (0.45 * s).max(0.2);

    let num_lines = ((diag + spacing * 2.0) / spacing).ceil() as i32;
    let polylines: Vec<PlotterPolyline> = (0..num_lines)
        .into_par_iter()
        .flat_map_iter(|li| {
            let v_base = -half_d + li as f32 * spacing;
            let mut local_lines = Vec::new();
            let mut cur_pts: Vec<[f32; 2]> = Vec::new();
            let mut cur_w = min_w;
            let mut cur_col = resolved.mono_ink;
            let mut u = -half_d;

            while u <= half_d {
                let bx = cx + u * cos_a - v_base * sin_a;
                let by = cy + u * sin_a + v_base * cos_a;

                if bx >= 0.0 && bx < wf && by >= 0.0 && by < hf {
                    let (tone, rgb) =
                        sample_bilinear_tone_and_rgb(pixels, w, h, bx, by, cfg.invert_tone);
                    if tone >= thresh {
                        let norm = ((tone - thresh) / (1.0 - thresh).max(0.01)).clamp(0.0, 1.0);
                        let sw = ((min_w + (max_w - min_w) * norm) / width_step).round() * width_step;
                        let col = pick_stroke_color(cfg, resolved, quantize_mode, rgb);
                        let disp = if wave_amp > 0.05 {
                            (u * wave_freq + li as f32 * 0.7).sin() * wave_amp * norm
                        } else {
                            0.0
                        };
                        let px = bx - disp * sin_a;
                        let py = by + disp * cos_a;

                        let width_changed = !cur_pts.is_empty() && (sw - cur_w).abs() >= width_delta;
                        let color_changed = !cur_pts.is_empty() && cfg.use_source_color && col != cur_col;

                        if width_changed || color_changed {
                            // Overlap connecting vertex so tapered stroke stays seamless
                            cur_pts.push([px, py]);
                            if cur_pts.len() >= 2 {
                                local_lines.push(PlotterPolyline {
                                    points: std::mem::take(&mut cur_pts),
                                    stroke_width: cur_w,
                                    color: cur_col,
                                });
                            }
                            cur_pts.push([px, py]);
                            cur_w = sw;
                            cur_col = col;
                        } else {
                            if cur_pts.is_empty() {
                                cur_w = sw;
                                cur_col = col;
                            }
                            cur_pts.push([px, py]);
                        }
                    } else if cur_pts.len() >= 2 {
                        local_lines.push(PlotterPolyline {
                            points: std::mem::take(&mut cur_pts),
                            stroke_width: cur_w,
                            color: cur_col,
                        });
                    } else {
                        cur_pts.clear();
                    }
                } else if cur_pts.len() >= 2 {
                    local_lines.push(PlotterPolyline {
                        points: std::mem::take(&mut cur_pts),
                        stroke_width: cur_w,
                        color: cur_col,
                    });
                } else {
                    cur_pts.clear();
                }

                u += step;
            }

            if cur_pts.len() >= 2 {
                local_lines.push(PlotterPolyline {
                    points: cur_pts,
                    stroke_width: cur_w,
                    color: cur_col,
                });
            }
            local_lines
        })
        .collect();

    VectorDrawing {
        width: w as u32,
        height: h as u32,
        bg_color: resolved.bg_color,
        polylines,
        circles: Vec::new(),
    }
}

/// 2. Flow-Field Streamlines (RK2 tangent integration following Sobel image contours).
fn generate_flow_field(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &PlotterConfig,
    resolved: &ResolvedPlotterColors,
    quantize_mode: QuantizeMode,
    s: f32,
) -> VectorDrawing {
    let spacing = (cfg.spacing.clamp(3.0, 32.0) * s).max(1.5);
    let base_min = cfg.min_stroke.clamp(0.2, 4.0);
    let min_w = base_min * s;
    let max_w = cfg.max_stroke.clamp(base_min, 12.0) * s;
    let thresh = cfg.threshold.clamp(0.0, 0.9);
    let curv = cfg.curvature.clamp(0.0, 1.0);
    let max_steps = (10 + cfg.iterations.clamp(1, 12) * 8) as usize;
    let base_angle = cfg.angle.to_radians();

    // Compute downscaled luminance field (max 256px) for clean smoothed Sobel tangents
    let scale = ((w.max(h) as f32) / 256.0).max(1.0);
    let fw = ((w as f32 / scale).round() as usize).max(4);
    let fh = ((h as f32 / scale).round() as usize).max(4);

    let mut lum_grid = vec![0.0f32; fw * fh];
    for fy in 0..fh {
        let sy = (((fy as f32 + 0.5) * scale) as usize).min(h - 1);
        for fx in 0..fw {
            let sx = (((fx as f32 + 0.5) * scale) as usize).min(w - 1);
            let p = pixels[sy * w + sx];
            lum_grid[fy * fw + fx] = luminance(p[0], p[1], p[2]);
        }
    }

    // Smooth 3x3 box pass to suppress noisy micro-gradients
    let mut smooth = vec![0.0f32; fw * fh];
    for fy in 0..fh {
        for fx in 0..fw {
            let mut sum = 0.0f32;
            let mut cnt = 0.0f32;
            for dy in -1isize..=1 {
                let yy = (fy as isize + dy).clamp(0, fh as isize - 1) as usize;
                for dx in -1isize..=1 {
                    let xx = (fx as isize + dx).clamp(0, fw as isize - 1) as usize;
                    sum += lum_grid[yy * fw + xx];
                    cnt += 1.0;
                }
            }
            smooth[fy * fw + fx] = sum / cnt;
        }
    }

    // Sobel tangent field (tx, ty)
    let mut field = vec![[base_angle.cos(), base_angle.sin()]; fw * fh];
    for fy in 0..fh {
        let ym = fy.saturating_sub(1);
        let yp = (fy + 1).min(fh - 1);
        for fx in 0..fw {
            let xm = fx.saturating_sub(1);
            let xp = (fx + 1).min(fw - 1);
            let gx = -smooth[ym * fw + xm] + smooth[ym * fw + xp]
                - 2.0 * smooth[fy * fw + xm]
                + 2.0 * smooth[fy * fw + xp]
                - smooth[yp * fw + xm]
                + smooth[yp * fw + xp];
            let gy = -smooth[ym * fw + xm] - 2.0 * smooth[ym * fw + fx] - smooth[ym * fw + xp]
                + smooth[yp * fw + xm]
                + 2.0 * smooth[yp * fw + fx]
                + smooth[yp * fw + xp];
            let mag = (gx * gx + gy * gy).sqrt();
            // Coherent gentle curl fallback where image is flat
            let swirl_a = base_angle
                + ((fx as f32 * 0.045).sin() + (fy as f32 * 0.045).cos()) * curv * 1.4;
            let (fx_def, fy_def) = (swirl_a.cos(), swirl_a.sin());

            if mag > 0.025 {
                let tx = -gy / mag;
                let ty = gx / mag;
                let blend = (mag * 4.0).clamp(0.0, 1.0) * (0.35 + curv * 0.65);
                let vx = fx_def * (1.0 - blend) + tx * blend;
                let vy = fy_def * (1.0 - blend) + ty * blend;
                let vl = (vx * vx + vy * vy).sqrt().max(1e-5);
                field[fy * fw + fx] = [vx / vl, vy / vl];
            } else {
                field[fy * fw + fx] = [fx_def, fy_def];
            }
        }
    }

    let sample_field = |x: f32, y: f32| -> [f32; 2] {
        let fx = (x / scale).clamp(0.0, (fw - 1) as f32);
        let fy = (y / scale).clamp(0.0, (fh - 1) as f32);
        let x0 = fx.floor() as usize;
        let y0 = fy.floor() as usize;
        let x1 = (x0 + 1).min(fw - 1);
        let y1 = (y0 + 1).min(fh - 1);
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;
        let v00 = field[y0 * fw + x0];
        let v10 = field[y0 * fw + x1];
        let v01 = field[y1 * fw + x0];
        let v11 = field[y1 * fw + x1];
        let vx = (v00[0] + (v10[0] - v00[0]) * tx) * (1.0 - ty)
            + (v01[0] + (v11[0] - v01[0]) * tx) * ty;
        let vy = (v00[1] + (v10[1] - v00[1]) * tx) * (1.0 - ty)
            + (v01[1] + (v11[1] - v01[1]) * tx) * ty;
        let len = (vx * vx + vy * vy).sqrt().max(1e-5);
        [vx / len, vy / len]
    };

    // Occupancy grid prevents overlapping muddy bundles
    let occ_cell = (spacing * 0.72).max((2.5 * s).max(1.2));
    let occ_w = ((w as f32 / occ_cell).ceil() as usize).max(1);
    let occ_h = ((h as f32 / occ_cell).ceil() as usize).max(1);
    let mut occupied = vec![false; occ_w * occ_h];

    // Candidate seeds sorted by descending ink tone so dark/focal features get traced first
    let seed_step = spacing.max((3.0 * s).max(1.5));
    let sx_count = ((w as f32 / seed_step).ceil() as usize).max(1);
    let sy_count = ((h as f32 / seed_step).ceil() as usize).max(1);
    let mut seeds: Vec<(f32, f32, f32)> = Vec::with_capacity(sx_count * sy_count);

    for gy in 0..sy_count {
        for gx in 0..sx_count {
            let h1 = hash_u32((gx as u32).wrapping_mul(73_856_093) ^ (gy as u32).wrapping_mul(19_349_663));
            let h2 = hash_u32((gx as u32).wrapping_mul(83_492_791) ^ (gy as u32).wrapping_mul(29_712_150));
            let x = ((gx as f32 + 0.15 + h1 * 0.7) * seed_step).min(w as f32 - 1.0);
            let y = ((gy as f32 + 0.15 + h2 * 0.7) * seed_step).min(h as f32 - 1.0);
            let (tone, _) = sample_bilinear_tone_and_rgb(pixels, w, h, x, y, cfg.invert_tone);
            if tone >= thresh {
                seeds.push((tone, x, y));
            }
        }
    }
    seeds.sort_by(|a, b| b.0.total_cmp(&a.0));

    let step_len = (spacing * 0.48).clamp((1.8 * s).max(1.0), (5.5 * s).max(2.0));
    let mut polylines = Vec::new();
    let wf = w as f32;
    let hf = h as f32;

    for (seed_tone, sx, sy) in seeds {
        let ox = ((sx / occ_cell) as usize).min(occ_w - 1);
        let oy = ((sy / occ_cell) as usize).min(occ_h - 1);
        if occupied[oy * occ_w + ox] {
            continue;
        }

        let trace_dir = |dir: f32| -> Vec<[f32; 2]> {
            let mut pts = Vec::new();
            let mut x = sx;
            let mut y = sy;
            let mut prev_v = sample_field(x, y);
            prev_v = [prev_v[0] * dir, prev_v[1] * dir];

            for s in 0..max_steps {
                let v1_raw = sample_field(x, y);
                // Keep orientation consistent along the streamline (avoid 180-deg flip)
                let dot1 = v1_raw[0] * prev_v[0] + v1_raw[1] * prev_v[1];
                let v1 = if dot1 < 0.0 {
                    [-v1_raw[0], -v1_raw[1]]
                } else {
                    v1_raw
                };

                // RK2 midpoint
                let mx = x + v1[0] * step_len * 0.5;
                let my = y + v1[1] * step_len * 0.5;
                if mx < 0.0 || mx >= wf || my < 0.0 || my >= hf {
                    break;
                }
                let v2_raw = sample_field(mx, my);
                let dot2 = v2_raw[0] * v1[0] + v2_raw[1] * v1[1];
                let v2 = if dot2 < 0.0 {
                    [-v2_raw[0], -v2_raw[1]]
                } else {
                    v2_raw
                };

                let nx = x + v2[0] * step_len;
                let ny = y + v2[1] * step_len;
                if nx < 0.0 || nx >= wf || ny < 0.0 || ny >= hf {
                    break;
                }

                let (tone, _) = sample_bilinear_tone_and_rgb(pixels, w, h, nx, ny, cfg.invert_tone);
                if tone < thresh * 0.85 {
                    break;
                }

                let cx_i = ((nx / occ_cell) as usize).min(occ_w - 1);
                let cy_i = ((ny / occ_cell) as usize).min(occ_h - 1);
                if s > 2 && occupied[cy_i * occ_w + cx_i] {
                    break;
                }

                pts.push([nx, ny]);
                x = nx;
                y = ny;
                prev_v = v2;
            }
            pts
        };

        let mut back = trace_dir(-1.0);
        let fwd = trace_dir(1.0);
        back.reverse();
        back.push([sx, sy]);
        back.extend(fwd);

        if back.len() >= 3 {
            // Mark occupancy cells along accepted streamline
            let mut tone_sum = seed_tone;
            for &[px, py] in &back {
                let cx_i = ((px / occ_cell) as usize).min(occ_w - 1);
                let cy_i = ((py / occ_cell) as usize).min(occ_h - 1);
                occupied[cy_i * occ_w + cx_i] = true;
                let (t, _) = sample_bilinear_tone_and_rgb(pixels, w, h, px, py, cfg.invert_tone);
                tone_sum += t;
            }
            let avg_tone = tone_sum / (back.len() as f32 + 1.0);
            let norm = ((avg_tone - thresh) / (1.0 - thresh).max(0.01)).clamp(0.0, 1.0);
            let sw = min_w + (max_w - min_w) * norm;
            let (_, rgb) = sample_bilinear_tone_and_rgb(pixels, w, h, sx, sy, cfg.invert_tone);
            polylines.push(PlotterPolyline {
                points: back,
                stroke_width: sw,
                color: pick_stroke_color(cfg, resolved, quantize_mode, rgb),
            });
        }
    }

    VectorDrawing {
        width: w as u32,
        height: h as u32,
        bg_color: resolved.bg_color,
        polylines,
        circles: Vec::new(),
    }
}

/// 3. Weighted Voronoi Stippling (importance-seeded sites + fast spatial-grid Lloyd relaxation).
fn generate_voronoi_stipple(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &PlotterConfig,
    resolved: &ResolvedPlotterColors,
    quantize_mode: QuantizeMode,
    s: f32,
) -> VectorDrawing {
    let spacing = (cfg.spacing.clamp(3.0, 32.0) * s).max(1.5);
    let base_min_r = (cfg.min_stroke * 0.5).clamp(0.35, 3.0);
    let min_r = base_min_r * s;
    let max_r = (cfg.max_stroke * 0.85).clamp(base_min_r, 10.0) * s;
    let thresh = cfg.threshold.clamp(0.0, 0.9);
    let iters = cfg.iterations.clamp(1, 10);

    // Work on a compact importance grid (max 256px) for blazingly fast Lloyd passes
    let scale = ((w.max(h) as f32) / 256.0).max(1.0);
    let gw = ((w as f32 / scale).round() as usize).max(8);
    let gh = ((h as f32 / scale).round() as usize).max(8);

    let mut weights = vec![0.0f32; gw * gh];
    let mut total_weight = 0.0f32;
    for gy in 0..gh {
        let sy = ((gy as f32 + 0.5) * scale).min(h as f32 - 1.0);
        for gx in 0..gw {
            let sx = ((gx as f32 + 0.5) * scale).min(w as f32 - 1.0);
            let (tone, _) = sample_bilinear_tone_and_rgb(pixels, w, h, sx, sy, cfg.invert_tone);
            if tone >= thresh {
                let norm = ((tone - thresh) / (1.0 - thresh).max(0.01)).clamp(0.0, 1.0);
                let wt = norm.powf(1.45) + 0.02;
                weights[gy * gw + gx] = wt;
                total_weight += wt;
            }
        }
    }

    if total_weight <= 1e-4 {
        return VectorDrawing {
            width: w as u32,
            height: h as u32,
            bg_color: resolved.bg_color,
            polylines: Vec::new(),
            circles: Vec::new(),
        };
    }

    // Target stipple count scaled by canvas area / spacing^2
    let raw_count = ((w as f32 * h as f32) / (spacing * spacing * 2.1)).round() as usize;
    let num_sites = raw_count.clamp(120, 4800);

    // Deterministic CDF importance sampling
    let mut cdf = Vec::with_capacity(gw * gh);
    let mut run = 0.0f32;
    for &wt in &weights {
        run += wt;
        cdf.push(run);
    }

    let mut sites: Vec<[f32; 2]> = Vec::with_capacity(num_sites);
    for i in 0..num_sites {
        // Stratified quasi-random target in CDF
        let jitter = hash_u32((i as u32).wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
        let u = ((i as f32 + jitter) / num_sites as f32) * total_weight;
        let idx = cdf
            .binary_search_by(|v| v.total_cmp(&u))
            .unwrap_or_else(|e| e.min(cdf.len() - 1));
        let gx = idx % gw;
        let gy = idx / gw;
        let jx = hash_u32((i as u32).wrapping_mul(2_246_822_519));
        let jy = hash_u32((i as u32).wrapping_mul(3_266_489_917));
        sites.push([
            (gx as f32 + jx).clamp(0.0, gw as f32 - 0.01),
            (gy as f32 + jy).clamp(0.0, gh as f32 - 0.01),
        ]);
    }

    // Spatial bin size so each pixel only checks local neighboring stipples
    let avg_cell = (((gw * gh) as f32 / num_sites as f32).sqrt() * 1.4).max(3.0);
    let bw = ((gw as f32 / avg_cell).ceil() as usize).max(1);
    let bh = ((gh as f32 / avg_cell).ceil() as usize).max(1);

    for _ in 0..iters {
        let mut bins: Vec<Vec<usize>> = vec![Vec::new(); bw * bh];
        for (si, &[sx, sy]) in sites.iter().enumerate() {
            let bx = ((sx / avg_cell) as usize).min(bw - 1);
            let by = ((sy / avg_cell) as usize).min(bh - 1);
            bins[by * bw + bx].push(si);
        }

        // Parallel row accumulation of weighted centroids
        let row_accs: Vec<Vec<(f32, f32, f32)>> = (0..gh)
            .into_par_iter()
            .map(|gy| {
                let mut local = vec![(0.0f32, 0.0f32, 0.0f32); num_sites];
                let py = gy as f32 + 0.5;
                let by = ((py / avg_cell) as usize).min(bh - 1);
                let by0 = by.saturating_sub(2);
                let by1 = (by + 2).min(bh - 1);

                for gx in 0..gw {
                    let wt = weights[gy * gw + gx];
                    if wt <= 1e-5 {
                        continue;
                    }
                    let px = gx as f32 + 0.5;
                    let bx = ((px / avg_cell) as usize).min(bw - 1);
                    let bx0 = bx.saturating_sub(2);
                    let bx1 = (bx + 2).min(bw - 1);

                    let mut best_si = usize::MAX;
                    let mut best_d = f32::MAX;
                    for cby in by0..=by1 {
                        for cbx in bx0..=bx1 {
                            for &si in &bins[cby * bw + cbx] {
                                let s = sites[si];
                                let d = (px - s[0]).powi(2) + (py - s[1]).powi(2);
                                if d < best_d {
                                    best_d = d;
                                    best_si = si;
                                }
                            }
                        }
                    }

                    if best_si < num_sites {
                        local[best_si].0 += px * wt;
                        local[best_si].1 += py * wt;
                        local[best_si].2 += wt;
                    }
                }
                local
            })
            .collect();

        let mut sum_x = vec![0.0f32; num_sites];
        let mut sum_y = vec![0.0f32; num_sites];
        let mut sum_w = vec![0.0f32; num_sites];
        for row in row_accs {
            for i in 0..num_sites {
                sum_x[i] += row[i].0;
                sum_y[i] += row[i].1;
                sum_w[i] += row[i].2;
            }
        }

        let relax = 0.85;
        for i in 0..num_sites {
            if sum_w[i] > 1e-5 {
                let nx = sum_x[i] / sum_w[i];
                let ny = sum_y[i] / sum_w[i];
                sites[i][0] = (sites[i][0] * (1.0 - relax) + nx * relax).clamp(0.0, gw as f32 - 0.01);
                sites[i][1] = (sites[i][1] * (1.0 - relax) + ny * relax).clamp(0.0, gh as f32 - 0.01);
            }
        }
    }

    // Order circles radially/spatially so progressive draw_progress reveals cleanly
    sites.sort_by(|a, b| {
        let ay = (a[1] / 6.0).floor() as i32;
        let by = (b[1] / 6.0).floor() as i32;
        ay.cmp(&by).then_with(|| a[0].total_cmp(&b[0]))
    });

    let mut circles = Vec::with_capacity(sites.len());
    for [sx, sy] in sites {
        let px = (sx * scale).clamp(0.0, w as f32 - 1.0);
        let py = (sy * scale).clamp(0.0, h as f32 - 1.0);
        let (tone, rgb) = sample_bilinear_tone_and_rgb(pixels, w, h, px, py, cfg.invert_tone);
        if tone < thresh {
            continue;
        }
        let norm = ((tone - thresh) / (1.0 - thresh).max(0.01)).clamp(0.0, 1.0);
        let radius = min_r + (max_r - min_r) * norm.powf(0.85);
        circles.push(PlotterCircle {
            cx: px,
            cy: py,
            radius,
            color: pick_stroke_color(cfg, resolved, quantize_mode, rgb),
        });
    }

    VectorDrawing {
        width: w as u32,
        height: h as u32,
        bg_color: resolved.bg_color,
        polylines: Vec::new(),
        circles,
    }
}

/// 4. Continuous Squiggle / Archimedean Spiral Portrait (classic single-line pen plotter).
fn generate_squiggle_spiral(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &PlotterConfig,
    resolved: &ResolvedPlotterColors,
    quantize_mode: QuantizeMode,
    s: f32,
) -> VectorDrawing {
    let spacing = (cfg.spacing.clamp(3.0, 32.0) * s).max(1.5);
    let stroke_w = ((cfg.min_stroke + cfg.max_stroke) * 0.45).clamp(0.4, 8.0) * s;
    let thresh = cfg.threshold.clamp(0.0, 0.9);
    let curv = cfg.curvature.clamp(0.0, 1.0);

    let wf = w as f32;
    let hf = h as f32;
    let cx = wf * 0.5;
    let cy = hf * 0.5;
    let max_r = (cx * cx + cy * cy).sqrt();
    let b = spacing / std::f32::consts::TAU;
    let max_amp = spacing * 0.44 * (0.3 + curv * 0.85);
    let arc_step = (spacing * 0.28).clamp((1.2 * s).max(0.8), (3.2 * s).max(1.6));
    let squig_freq = (0.25 + curv * 0.45) / s;

    let mut theta = 0.25f32;
    let mut arc = 0.0f32;
    let mut polylines = Vec::new();
    let mut cur_pts: Vec<[f32; 2]> = Vec::new();
    let mut cur_col = resolved.mono_ink;

    while b * theta <= max_r {
        let r = b * theta;
        let bx = cx + r * theta.cos();
        let by = cy + r * theta.sin();

        if bx >= 0.0 && bx < wf && by >= 0.0 && by < hf {
            let (tone, rgb) = sample_bilinear_tone_and_rgb(pixels, w, h, bx, by, cfg.invert_tone);
            if tone >= thresh {
                let norm = ((tone - thresh) / (1.0 - thresh).max(0.01)).clamp(0.0, 1.0);
                let osc = (arc * squig_freq).sin() * max_amp * norm;
                let rx = cx + (r + osc) * theta.cos();
                let ry = cy + (r + osc) * theta.sin();
                let col = pick_stroke_color(cfg, resolved, quantize_mode, rgb);

                if !cur_pts.is_empty() && cfg.use_source_color && col != cur_col {
                    cur_pts.push([rx, ry]);
                    if cur_pts.len() >= 2 {
                        polylines.push(PlotterPolyline {
                            points: std::mem::take(&mut cur_pts),
                            stroke_width: stroke_w,
                            color: cur_col,
                        });
                    }
                    cur_pts.push([rx, ry]);
                    cur_col = col;
                } else {
                    if cur_pts.is_empty() {
                        cur_col = col;
                    }
                    cur_pts.push([rx, ry]);
                }
            } else if cur_pts.len() >= 2 {
                polylines.push(PlotterPolyline {
                    points: std::mem::take(&mut cur_pts),
                    stroke_width: stroke_w,
                    color: cur_col,
                });
            } else {
                cur_pts.clear();
            }
        } else if cur_pts.len() >= 2 {
            polylines.push(PlotterPolyline {
                points: std::mem::take(&mut cur_pts),
                stroke_width: stroke_w,
                color: cur_col,
            });
        } else {
            cur_pts.clear();
        }

        let d_theta = arc_step / r.max(spacing * 0.45);
        theta += d_theta;
        arc += arc_step;
    }

    if cur_pts.len() >= 2 {
        polylines.push(PlotterPolyline {
            points: cur_pts,
            stroke_width: stroke_w,
            color: cur_col,
        });
    }

    VectorDrawing {
        width: w as u32,
        height: h as u32,
        bg_color: resolved.bg_color,
        polylines,
        circles: Vec::new(),
    }
}

#[inline]
fn blend_pixel(buf: &mut [u8], idx: usize, color: [u8; 3], cov: f32) {
    let a = cov.clamp(0.0, 1.0);
    if a <= 0.002 {
        return;
    }
    let inv = 1.0 - a;
    let dst_a = buf[idx + 3] as f32 / 255.0;
    if dst_a < 0.01 {
        buf[idx] = color[0];
        buf[idx + 1] = color[1];
        buf[idx + 2] = color[2];
        buf[idx + 3] = (a * 255.0).round() as u8;
    } else {
        buf[idx] = (buf[idx] as f32 * inv + color[0] as f32 * a).round() as u8;
        buf[idx + 1] = (buf[idx + 1] as f32 * inv + color[1] as f32 * a).round() as u8;
        buf[idx + 2] = (buf[idx + 2] as f32 * inv + color[2] as f32 * a).round() as u8;
        buf[idx + 3] = ((dst_a + a * (1.0 - dst_a)).clamp(0.0, 1.0) * 255.0).round() as u8;
    }
}

/// Crisp anti-aliased SDF capsule & circle rasterizer for `VectorDrawing`.
pub fn rasterize_vector_drawing(drawing: &VectorDrawing) -> Vec<u8> {
    let w = drawing.width as usize;
    let h = drawing.height as usize;
    let mut out = vec![0u8; w * h * 4];

    if let Some(bg) = drawing.bg_color {
        out.par_chunks_exact_mut(4).for_each(|px| {
            px[0] = bg[0];
            px[1] = bg[1];
            px[2] = bg[2];
            px[3] = 255;
        });
    }

    // Draw anti-aliased line capsules for polylines
    for pl in &drawing.polylines {
        let half_r = (pl.stroke_width * 0.5).max(0.25);
        let pad = half_r + 1.25;
        let col = pl.color;

        for seg in pl.points.windows(2) {
            let ax = seg[0][0];
            let ay = seg[0][1];
            let bx = seg[1][0];
            let by = seg[1][1];
            let abx = bx - ax;
            let aby = by - ay;
            let ab_len_sq = abx * abx + aby * aby;

            let min_x = (ax.min(bx) - pad).floor().max(0.0) as usize;
            let max_x = (ax.max(bx) + pad).ceil().min((w - 1) as f32) as usize;
            let min_y = (ay.min(by) - pad).floor().max(0.0) as usize;
            let max_y = (ay.max(by) + pad).ceil().min((h - 1) as f32) as usize;

            for y in min_y..=max_y {
                let py = y as f32 + 0.5;
                for x in min_x..=max_x {
                    let px = x as f32 + 0.5;
                    let t = if ab_len_sq > 1e-6 {
                        (((px - ax) * abx + (py - ay) * aby) / ab_len_sq).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let dx = px - (ax + abx * t);
                    let dy = py - (ay + aby * t);
                    let dist = (dx * dx + dy * dy).sqrt();
                    let cov = (half_r + 0.55 - dist).clamp(0.0, 1.0);
                    if cov > 0.002 {
                        let idx = (y * w + x) * 4;
                        blend_pixel(&mut out, idx, col, cov);
                    }
                }
            }
        }
    }

    // Draw anti-aliased SDF circles for stippling
    for c in &drawing.circles {
        let r = c.radius.max(0.3);
        let pad = r + 1.25;
        let min_x = (c.cx - pad).floor().max(0.0) as usize;
        let max_x = (c.cx + pad).ceil().min((w - 1) as f32) as usize;
        let min_y = (c.cy - pad).floor().max(0.0) as usize;
        let max_y = (c.cy + pad).ceil().min((h - 1) as f32) as usize;

        for y in min_y..=max_y {
            let dy = (y as f32 + 0.5) - c.cy;
            for x in min_x..=max_x {
                let dx = (x as f32 + 0.5) - c.cx;
                let dist = (dx * dx + dy * dy).sqrt();
                let cov = (r + 0.55 - dist).clamp(0.0, 1.0);
                if cov > 0.002 {
                    let idx = (y * w + x) * 4;
                    blend_pixel(&mut out, idx, c.color, cov);
                }
            }
        }
    }

    out
}

/// Top-level pipeline entry point for `RenderMode::Plotter`.
pub fn render_plotter_frame(
    adjusted: &[[f32; 4]],
    width: u32,
    height: u32,
    cfg: &PipelineConfig,
    sampler: &PaletteSampler,
    frame_index: u32,
) -> (Vec<u8>, u32, u32) {
    render_plotter_frame_scaled(adjusted, width, height, cfg, sampler, frame_index, 1.0)
}

/// Resolution-independent top-level entry point for `RenderMode::Plotter`.
pub fn render_plotter_frame_scaled(
    adjusted: &[[f32; 4]],
    width: u32,
    height: u32,
    cfg: &PipelineConfig,
    sampler: &PaletteSampler,
    _frame_index: u32,
    spatial_scale: f32,
) -> (Vec<u8>, u32, u32) {
    let drawing = generate_plotter_drawing_with_palette(
        adjusted,
        width,
        height,
        &cfg.plotter,
        spatial_scale,
        &sampler.ramp_u8,
        sampler.mode,
    );
    let stroke_count = (drawing.polylines.len() + drawing.circles.len()) as u32;
    let rgba = rasterize_vector_drawing(&drawing);
    (rgba, stroke_count.max(1), 1)
}
