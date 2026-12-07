use std::fmt::Write as FmtWrite;

use crate::palette::luminance_u8;
use crate::pipeline::validate_export_memory_budget;
use crate::types::{CropMarkStyle, DitherError, ImageFrame, PrintMarksConfig};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PrintSheetLayout {
    pub trim_w: usize,
    pub trim_h: usize,
    pub bleed_px: usize,
    pub slug_px: usize,
    pub total_w: usize,
    pub total_h: usize,
    pub trim_x0: usize,
    pub trim_y0: usize,
    pub bleed_x0: usize,
    pub bleed_y0: usize,
    pub bleed_w: usize,
    pub bleed_h: usize,
    pub tonbo_sep: usize,
    pub bleed_mm: f32,
    pub dpi: f32,
}

/// Computes exact sheet, bleed, trim, and slug layout in pixels from physical mm & DPI.
pub fn compute_print_sheet_layout(
    trim_w: u32,
    trim_h: u32,
    marks: &PrintMarksConfig,
) -> PrintSheetLayout {
    let bleed_mm = if marks.bleed_mm.is_finite() {
        marks.bleed_mm.clamp(0.0, 15.0)
    } else {
        0.0
    };
    let dpi = if marks.dpi.is_finite() {
        marks.dpi.clamp(72.0, 1200.0)
    } else {
        300.0
    };
    let px_per_mm = dpi / 25.4;
    let bleed_px = ((bleed_mm * px_per_mm).round() as usize).min(1024);

    let slug_px = if marks.crop_marks != CropMarkStyle::None {
        ((10.0 * px_per_mm).round() as usize).clamp(28, 160)
    } else if marks.show_trim_box {
        16
    } else {
        0
    };

    // Authentic JIS tonbo uses `bleed_px` separation when bleed >= 4px, or a clean ~3mm fallback
    // offset when `bleed_mm == 0` so double-line tonbo brackets always remain distinct.
    let tonbo_sep = if bleed_px >= 4 {
        bleed_px
    } else {
        ((3.0 * px_per_mm).round() as usize).clamp(6, 24)
    };

    let tw = trim_w.max(1) as usize;
    let th = trim_h.max(1) as usize;
    let total_w = tw + 2 * (bleed_px + slug_px);
    let total_h = th + 2 * (bleed_px + slug_px);
    let bleed_x0 = slug_px;
    let bleed_y0 = slug_px;
    let bleed_w = tw + 2 * bleed_px;
    let bleed_h = th + 2 * bleed_px;
    let trim_x0 = slug_px + bleed_px;
    let trim_y0 = slug_px + bleed_px;

    PrintSheetLayout {
        trim_w: tw,
        trim_h: th,
        bleed_px,
        slug_px,
        total_w,
        total_h,
        trim_x0,
        trim_y0,
        bleed_x0,
        bleed_y0,
        bleed_w,
        bleed_h,
        tonbo_sep,
        bleed_mm,
        dpi,
    }
}

/// Smoothly reflects an out-of-bounds integer coordinate across `[0, len)`.
#[inline]
pub(crate) fn mirror_coord(i: isize, len: usize) -> usize {
    if len <= 1 {
        return 0;
    }
    let period = (len * 2) as isize;
    let m = i.rem_euclid(period) as usize;
    if m < len {
        m
    } else {
        period as usize - 1 - m
    }
}

/// Mirror-pads pre-adjusted float pixels by `bleed_px` on all four sides so Risograph drums
/// extend ink screens cleanly across the bleed allowance.
pub(crate) fn pad_adjusted_for_bleed(
    adjusted: &[[f32; 4]],
    w: usize,
    h: usize,
    bleed_px: usize,
) -> Vec<[f32; 4]> {
    if bleed_px == 0 || w == 0 || h == 0 {
        return adjusted.to_vec();
    }
    let bw = w + 2 * bleed_px;
    let bh = h + 2 * bleed_px;
    let mut padded = Vec::with_capacity(bw * bh);
    let bp = bleed_px as isize;
    for y in 0..bh {
        let sy = mirror_coord(y as isize - bp, h);
        let srow = &adjusted[sy * w..(sy + 1) * w];
        for x in 0..bw {
            let sx = mirror_coord(x as isize - bp, w);
            padded.push(srow[sx]);
        }
    }
    padded
}

#[inline]
fn put_pixel_blend(buf: &mut [u8], w: usize, h: usize, x: isize, y: isize, rgb: [u8; 3], alpha: f32) {
    if x < 0 || y < 0 || x >= w as isize || y >= h as isize {
        return;
    }
    let i = ((y as usize) * w + (x as usize)) * 4;
    if alpha >= 0.999 {
        buf[i] = rgb[0];
        buf[i + 1] = rgb[1];
        buf[i + 2] = rgb[2];
        buf[i + 3] = 255;
    } else {
        let a = alpha.clamp(0.0, 1.0);
        let inv = 1.0 - a;
        buf[i] = (buf[i] as f32 * inv + rgb[0] as f32 * a).round() as u8;
        buf[i + 1] = (buf[i + 1] as f32 * inv + rgb[1] as f32 * a).round() as u8;
        buf[i + 2] = (buf[i + 2] as f32 * inv + rgb[2] as f32 * a).round() as u8;
        buf[i + 3] = 255;
    }
}

fn draw_hline(
    buf: &mut [u8],
    w: usize,
    h: usize,
    x0: usize,
    x1: usize,
    y: usize,
    sw: usize,
    rgb: [u8; 3],
    alpha: f32,
) {
    let lo = x0.min(x1);
    let hi = x0.max(x1);
    let half_lo = sw / 2;
    for dy in 0..sw {
        let py = y as isize + dy as isize - half_lo as isize;
        for x in lo..=hi {
            put_pixel_blend(buf, w, h, x as isize, py, rgb, alpha);
        }
    }
}

fn draw_vline(
    buf: &mut [u8],
    w: usize,
    h: usize,
    x: usize,
    y0: usize,
    y1: usize,
    sw: usize,
    rgb: [u8; 3],
    alpha: f32,
) {
    let lo = y0.min(y1);
    let hi = y0.max(y1);
    let half_lo = sw / 2;
    for dx in 0..sw {
        let px = x as isize + dx as isize - half_lo as isize;
        for y in lo..=hi {
            put_pixel_blend(buf, w, h, px, y as isize, rgb, alpha);
        }
    }
}

fn draw_circle_outline(
    buf: &mut [u8],
    w: usize,
    h: usize,
    cx: usize,
    cy: usize,
    r: usize,
    sw: usize,
    rgb: [u8; 3],
) {
    let rf = r as f32;
    let tol = (sw as f32 * 0.5).max(0.65);
    let bound = (r + sw + 2) as isize;
    for dy in -bound..=bound {
        for dx in -bound..=bound {
            let d = ((dx * dx + dy * dy) as f32).sqrt();
            if (d - rf).abs() <= tol {
                put_pixel_blend(buf, w, h, cx as isize + dx, cy as isize + dy, rgb, 1.0);
            }
        }
    }
}

fn draw_dashed_rect(
    buf: &mut [u8],
    w: usize,
    h: usize,
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    rgb: [u8; 3],
    alpha: f32,
) {
    let dash = 6usize;
    let period = 10usize;
    for x in x0..=x1 {
        if ((x - x0) % period) < dash {
            put_pixel_blend(buf, w, h, x as isize, y0 as isize, rgb, alpha);
            put_pixel_blend(buf, w, h, x as isize, y1 as isize, rgb, alpha);
        }
    }
    for y in y0..=y1 {
        if ((y - y0) % period) < dash {
            put_pixel_blend(buf, w, h, x0 as isize, y as isize, rgb, alpha);
            put_pixel_blend(buf, w, h, x1 as isize, y as isize, rgb, alpha);
        }
    }
}

/// Applies configurable bleed extension, slug sheet margin, standard or Japanese double-line
/// (*tonbo*) crop marks, registration targets, and optional trim-box hairline to a raster frame.
pub fn apply_print_marks_to_frame(
    frame: &ImageFrame,
    marks: &PrintMarksConfig,
) -> Result<ImageFrame, DitherError> {
    if !marks.is_active() {
        return Ok(frame.clone());
    }

    let layout = compute_print_sheet_layout(frame.width, frame.height, marks);
    validate_export_memory_budget(layout.total_w as u32, layout.total_h as u32, 1)?;

    let paper = marks.paper_color.unwrap_or([255, 255, 255]);
    let mark_ink: [u8; 3] = if luminance_u8(paper) < 0.25 {
        [238, 238, 242]
    } else {
        [18, 18, 22]
    };

    let tw = layout.total_w;
    let th = layout.total_h;
    let sw_src = frame.width as usize;
    let sh_src = frame.height as usize;

    let mut out = vec![0u8; tw * th * 4];
    for px in out.chunks_exact_mut(4) {
        px[0] = paper[0];
        px[1] = paper[1];
        px[2] = paper[2];
        px[3] = 255;
    }

    // Populate bleed + trim artwork region via smooth boundary reflection
    for y in layout.bleed_y0..(layout.bleed_y0 + layout.bleed_h) {
        let sy = mirror_coord(y as isize - layout.trim_y0 as isize, sh_src);
        for x in layout.bleed_x0..(layout.bleed_x0 + layout.bleed_w) {
            let sx = mirror_coord(x as isize - layout.trim_x0 as isize, sw_src);
            let si = (sy * sw_src + sx) * 4;
            let di = (y * tw + x) * 4;
            let a = frame.rgba[si + 3] as f32 / 255.0;
            if a >= 0.999 {
                out[di] = frame.rgba[si];
                out[di + 1] = frame.rgba[si + 1];
                out[di + 2] = frame.rgba[si + 2];
                out[di + 3] = 255;
            } else {
                let inv = 1.0 - a;
                out[di] = (paper[0] as f32 * inv + frame.rgba[si] as f32 * a).round() as u8;
                out[di + 1] = (paper[1] as f32 * inv + frame.rgba[si + 1] as f32 * a).round() as u8;
                out[di + 2] = (paper[2] as f32 * inv + frame.rgba[si + 2] as f32 * a).round() as u8;
                out[di + 3] = 255;
            }
        }
    }

    let tx0 = layout.trim_x0;
    let ty0 = layout.trim_y0;
    let tx1 = (layout.trim_x0 + layout.trim_w).saturating_sub(1);
    let ty1 = (layout.trim_y0 + layout.trim_h).saturating_sub(1);
    let bx0 = layout.bleed_x0;
    let by0 = layout.bleed_y0;
    let bx1 = (layout.bleed_x0 + layout.bleed_w).saturating_sub(1);
    let by1 = (layout.bleed_y0 + layout.bleed_h).saturating_sub(1);

    let sw = ((layout.dpi / 300.0).round() as usize).clamp(1, 3);
    let gap = (layout.slug_px / 5).clamp(4, 14);
    let margin_edge = 3usize;

    match marks.crop_marks {
        CropMarkStyle::None => {}
        CropMarkStyle::Standard => {
            let lx0 = margin_edge;
            let lx1 = bx0.saturating_sub(gap);
            let rx0 = (bx1 + gap).min(tw - 1);
            let rx1 = tw.saturating_sub(1 + margin_edge);
            let ty_top0 = margin_edge;
            let ty_top1 = by0.saturating_sub(gap);
            let by_bot0 = (by1 + gap).min(th - 1);
            let by_bot1 = th.saturating_sub(1 + margin_edge);

            // Top-left, Top-right, Bottom-left, Bottom-right single corner crop marks
            draw_vline(&mut out, tw, th, tx0, ty_top0, ty_top1, sw, mark_ink, 1.0);
            draw_hline(&mut out, tw, th, lx0, lx1, ty0, sw, mark_ink, 1.0);

            draw_vline(&mut out, tw, th, tx1, ty_top0, ty_top1, sw, mark_ink, 1.0);
            draw_hline(&mut out, tw, th, rx0, rx1, ty0, sw, mark_ink, 1.0);

            draw_vline(&mut out, tw, th, tx0, by_bot0, by_bot1, sw, mark_ink, 1.0);
            draw_hline(&mut out, tw, th, lx0, lx1, ty1, sw, mark_ink, 1.0);

            draw_vline(&mut out, tw, th, tx1, by_bot0, by_bot1, sw, mark_ink, 1.0);
            draw_hline(&mut out, tw, th, rx0, rx1, ty1, sw, mark_ink, 1.0);

            if marks.registration_marks {
                let cx = tx0 + layout.trim_w / 2;
                let cy = ty0 + layout.trim_h / 2;
                let reg_r = (layout.slug_px / 5).clamp(5, 14);
                let cross = reg_r + (reg_r / 2).max(2);
                let top_cy = layout.slug_px / 2;
                let bot_cy = th.saturating_sub(1 + layout.slug_px / 2);
                let left_cx = layout.slug_px / 2;
                let right_cx = tw.saturating_sub(1 + layout.slug_px / 2);

                for (rcx, rcy) in [
                    (cx, top_cy),
                    (cx, bot_cy),
                    (left_cx, cy),
                    (right_cx, cy),
                ] {
                    draw_circle_outline(&mut out, tw, th, rcx, rcy, reg_r, sw, mark_ink);
                    draw_hline(
                        &mut out,
                        tw,
                        th,
                        rcx.saturating_sub(cross),
                        (rcx + cross).min(tw - 1),
                        rcy,
                        sw,
                        mark_ink,
                        1.0,
                    );
                    draw_vline(
                        &mut out,
                        tw,
                        th,
                        rcx,
                        rcy.saturating_sub(cross),
                        (rcy + cross).min(th - 1),
                        sw,
                        mark_ink,
                        1.0,
                    );
                }
            }
        }
        CropMarkStyle::JapaneseTonbo => {
            // Double-line JIS corner tonbo (trim line + outer bleed line separated by `tonbo_sep`)
            let sep = layout.tonbo_sep;
            let ox0 = tx0.saturating_sub(sep);
            let oy0 = ty0.saturating_sub(sep);
            let ox1 = (tx1 + sep).min(tw - 1);
            let oy1 = (ty1 + sep).min(th - 1);

            let lx0 = margin_edge;
            let lx1 = bx0.saturating_sub(gap);
            let rx0 = (bx1 + gap).min(tw - 1);
            let rx1 = tw.saturating_sub(1 + margin_edge);
            let ty_top0 = margin_edge;
            let ty_top1 = by0.saturating_sub(gap);
            let by_bot0 = (by1 + gap).min(th - 1);
            let by_bot1 = th.saturating_sub(1 + margin_edge);

            let step_ext = (gap / 2).max(3);
            let lx_bleed_end = (lx1 + step_ext).min(bx0.saturating_sub(1));
            let rx_bleed_start = rx0.saturating_sub(step_ext).max(bx1 + 1);
            let ty_bleed_end = (ty_top1 + step_ext).min(by0.saturating_sub(1));
            let by_bleed_start = by_bot0.saturating_sub(step_ext).max(by1 + 1);

            // Top-Left corner tonbo
            draw_hline(&mut out, tw, th, lx0, lx1, ty0, sw, mark_ink, 1.0);
            draw_hline(&mut out, tw, th, lx0, lx_bleed_end, oy0, sw, mark_ink, 1.0);
            draw_vline(&mut out, tw, th, tx0, ty_top0, ty_top1, sw, mark_ink, 1.0);
            draw_vline(&mut out, tw, th, ox0, ty_top0, ty_bleed_end, sw, mark_ink, 1.0);

            // Top-Right corner tonbo
            draw_hline(&mut out, tw, th, rx0, rx1, ty0, sw, mark_ink, 1.0);
            draw_hline(&mut out, tw, th, rx_bleed_start, rx1, oy0, sw, mark_ink, 1.0);
            draw_vline(&mut out, tw, th, tx1, ty_top0, ty_top1, sw, mark_ink, 1.0);
            draw_vline(&mut out, tw, th, ox1, ty_top0, ty_bleed_end, sw, mark_ink, 1.0);

            // Bottom-Left corner tonbo
            draw_hline(&mut out, tw, th, lx0, lx1, ty1, sw, mark_ink, 1.0);
            draw_hline(&mut out, tw, th, lx0, lx_bleed_end, oy1, sw, mark_ink, 1.0);
            draw_vline(&mut out, tw, th, tx0, by_bot0, by_bot1, sw, mark_ink, 1.0);
            draw_vline(&mut out, tw, th, ox0, by_bleed_start, by_bot1, sw, mark_ink, 1.0);

            // Bottom-Right corner tonbo
            draw_hline(&mut out, tw, th, rx0, rx1, ty1, sw, mark_ink, 1.0);
            draw_hline(&mut out, tw, th, rx_bleed_start, rx1, oy1, sw, mark_ink, 1.0);
            draw_vline(&mut out, tw, th, tx1, by_bot0, by_bot1, sw, mark_ink, 1.0);
            draw_vline(&mut out, tw, th, ox1, by_bleed_start, by_bot1, sw, mark_ink, 1.0);

            if marks.registration_marks {
                let cx = tx0 + layout.trim_w / 2;
                let cy = ty0 + layout.trim_h / 2;
                let half_bar = (layout.slug_px / 2).clamp(10, 32);
                let top_bar_y = (ty_top0 + ty_top1) / 2;
                let bot_bar_y = (by_bot0 + by_bot1) / 2;
                let left_bar_x = (lx0 + lx1) / 2;
                let right_bar_x = (rx0 + rx1) / 2;

                // Top & Bottom center tonbo
                draw_hline(
                    &mut out,
                    tw,
                    th,
                    cx.saturating_sub(half_bar),
                    (cx + half_bar).min(tw - 1),
                    top_bar_y,
                    sw,
                    mark_ink,
                    1.0,
                );
                draw_vline(&mut out, tw, th, cx, ty_top0, ty_top1, sw, mark_ink, 1.0);

                draw_hline(
                    &mut out,
                    tw,
                    th,
                    cx.saturating_sub(half_bar),
                    (cx + half_bar).min(tw - 1),
                    bot_bar_y,
                    sw,
                    mark_ink,
                    1.0,
                );
                draw_vline(&mut out, tw, th, cx, by_bot0, by_bot1, sw, mark_ink, 1.0);

                // Left & Right center tonbo
                draw_vline(
                    &mut out,
                    tw,
                    th,
                    left_bar_x,
                    cy.saturating_sub(half_bar),
                    (cy + half_bar).min(th - 1),
                    sw,
                    mark_ink,
                    1.0,
                );
                draw_hline(&mut out, tw, th, lx0, lx1, cy, sw, mark_ink, 1.0);

                draw_vline(
                    &mut out,
                    tw,
                    th,
                    right_bar_x,
                    cy.saturating_sub(half_bar),
                    (cy + half_bar).min(th - 1),
                    sw,
                    mark_ink,
                    1.0,
                );
                draw_hline(&mut out, tw, th, rx0, rx1, cy, sw, mark_ink, 1.0);
            }
        }
    }

    if marks.show_trim_box {
        draw_dashed_rect(&mut out, tw, th, tx0, ty0, tx1, ty1, [0, 174, 239], 0.65);
    }

    ImageFrame::new(tw as u32, th as u32, out)
}

/// Renders SVG crop marks (`Standard` or `JapaneseTonbo`), registration targets, and optional
/// trim-box guide matching `compute_print_sheet_layout`.
pub fn render_svg_print_marks(layout: &PrintSheetLayout, marks: &PrintMarksConfig) -> String {
    let mut svg = String::new();
    let tw = layout.total_w as f32;
    let th = layout.total_h as f32;
    let tx0 = layout.trim_x0 as f32;
    let ty0 = layout.trim_y0 as f32;
    let tx1 = (layout.trim_x0 + layout.trim_w) as f32;
    let ty1 = (layout.trim_y0 + layout.trim_h) as f32;
    let bx0 = layout.bleed_x0 as f32;
    let by0 = layout.bleed_y0 as f32;
    let bx1 = (layout.bleed_x0 + layout.bleed_w) as f32;
    let by1 = (layout.bleed_y0 + layout.bleed_h) as f32;

    let sw = (layout.dpi / 300.0).clamp(0.75, 2.5);
    let gap = ((layout.slug_px as f32) * 0.2).clamp(4.0, 14.0);
    let margin_edge = 3.0f32;

    match marks.crop_marks {
        CropMarkStyle::None => {}
        CropMarkStyle::Standard => {
            let lx0 = margin_edge;
            let lx1 = (bx0 - gap).max(lx0 + 2.0);
            let rx0 = (bx1 + gap).min(tw - margin_edge - 2.0);
            let rx1 = tw - margin_edge;
            let top0 = margin_edge;
            let top1 = (by0 - gap).max(top0 + 2.0);
            let bot0 = (by1 + gap).min(th - margin_edge - 2.0);
            let bot1 = th - margin_edge;

            let _ = writeln!(
                svg,
                r##"  <g id="crop_marks" data-style="standard" stroke="#000000" stroke-width="{sw:.2}" fill="none">
    <path d="M{tx0} {top0} V{top1} M{lx0} {ty0} H{lx1} M{tx1} {top0} V{top1} M{rx0} {ty0} H{rx1} M{tx0} {bot0} V{bot1} M{lx0} {ty1} H{lx1} M{tx1} {bot0} V{bot1} M{rx0} {ty1} H{rx1}"/>
  </g>"##
            );

            if marks.registration_marks {
                let cx = tx0 + (layout.trim_w as f32) * 0.5;
                let cy = ty0 + (layout.trim_h as f32) * 0.5;
                let reg_r = ((layout.slug_px as f32) * 0.22).clamp(5.0, 14.0);
                let cross = reg_r * 1.5;
                let top_cy = (layout.slug_px as f32) * 0.5;
                let bot_cy = th - (layout.slug_px as f32) * 0.5;
                let left_cx = (layout.slug_px as f32) * 0.5;
                let right_cx = tw - (layout.slug_px as f32) * 0.5;

                let _ = writeln!(
                    svg,
                    r##"  <g id="registration_marks" data-style="standard" stroke="#000000" stroke-width="{sw:.2}" fill="none">
    <circle cx="{cx:.1}" cy="{top_cy:.1}" r="{reg_r:.1}"/><path d="M{:.1} {top_cy:.1} H{:.1} M{cx:.1} {:.1} V{:.1}"/>
    <circle cx="{cx:.1}" cy="{bot_cy:.1}" r="{reg_r:.1}"/><path d="M{:.1} {bot_cy:.1} H{:.1} M{cx:.1} {:.1} V{:.1}"/>
    <circle cx="{left_cx:.1}" cy="{cy:.1}" r="{reg_r:.1}"/><path d="M{:.1} {cy:.1} H{:.1} M{left_cx:.1} {:.1} V{:.1}"/>
    <circle cx="{right_cx:.1}" cy="{cy:.1}" r="{reg_r:.1}"/><path d="M{:.1} {cy:.1} H{:.1} M{right_cx:.1} {:.1} V{:.1}"/>
  </g>"##,
                    cx - cross, cx + cross, top_cy - cross, top_cy + cross,
                    cx - cross, cx + cross, bot_cy - cross, bot_cy + cross,
                    left_cx - cross, left_cx + cross, cy - cross, cy + cross,
                    right_cx - cross, right_cx + cross, cy - cross, cy + cross,
                );
            }
        }
        CropMarkStyle::JapaneseTonbo => {
            let sep = layout.tonbo_sep as f32;
            let ox0 = tx0 - sep;
            let oy0 = ty0 - sep;
            let ox1 = tx1 + sep;
            let oy1 = ty1 + sep;

            let lx0 = margin_edge;
            let lx1 = (bx0 - gap).max(lx0 + 2.0);
            let rx0 = (bx1 + gap).min(tw - margin_edge - 2.0);
            let rx1 = tw - margin_edge;
            let top0 = margin_edge;
            let top1 = (by0 - gap).max(top0 + 2.0);
            let bot0 = (by1 + gap).min(th - margin_edge - 2.0);
            let bot1 = th - margin_edge;

            let step_ext = (gap * 0.5).max(3.0);
            let lx_bleed_end = (lx1 + step_ext).min(bx0 - 1.0);
            let rx_bleed_start = (rx0 - step_ext).max(bx1 + 1.0);
            let top_bleed_end = (top1 + step_ext).min(by0 - 1.0);
            let bot_bleed_start = (bot0 - step_ext).max(by1 + 1.0);

            let _ = writeln!(
                svg,
                r##"  <g id="crop_marks" data-style="japanese_tonbo" stroke="#000000" stroke-width="{sw:.2}" fill="none">
    <!-- Corner Japanese double-line tonbo (trim + bleed) -->
    <path d="M{lx0} {ty0} H{lx1} M{lx0} {oy0} H{lx_bleed_end} M{tx0} {top0} V{top1} M{ox0} {top0} V{top_bleed_end}"/>
    <path d="M{rx0} {ty0} H{rx1} M{rx_bleed_start} {oy0} H{rx1} M{tx1} {top0} V{top1} M{ox1} {top0} V{top_bleed_end}"/>
    <path d="M{lx0} {ty1} H{lx1} M{lx0} {oy1} H{lx_bleed_end} M{tx0} {bot0} V{bot1} M{ox0} {bot_bleed_start} V{bot1}"/>
    <path d="M{rx0} {ty1} H{rx1} M{rx_bleed_start} {oy1} H{rx1} M{tx1} {bot0} V{bot1} M{ox1} {bot_bleed_start} V{bot1}"/>
  </g>"##
            );

            if marks.registration_marks {
                let cx = tx0 + (layout.trim_w as f32) * 0.5;
                let cy = ty0 + (layout.trim_h as f32) * 0.5;
                let half_bar = ((layout.slug_px as f32) * 0.45).clamp(10.0, 32.0);
                let top_bar_y = (top0 + top1) * 0.5;
                let bot_bar_y = (bot0 + bot1) * 0.5;
                let left_bar_x = (lx0 + lx1) * 0.5;
                let right_bar_x = (rx0 + rx1) * 0.5;

                let _ = writeln!(
                    svg,
                    r##"  <g id="registration_marks" data-style="japanese_tonbo" stroke="#000000" stroke-width="{sw:.2}" fill="none">
    <path d="M{:.1} {top_bar_y:.1} H{:.1} M{cx:.1} {top0:.1} V{top1:.1}"/>
    <path d="M{:.1} {bot_bar_y:.1} H{:.1} M{cx:.1} {bot0:.1} V{bot1:.1}"/>
    <path d="M{left_bar_x:.1} {:.1} V{:.1} M{lx0:.1} {cy:.1} H{lx1:.1}"/>
    <path d="M{right_bar_x:.1} {:.1} V{:.1} M{rx0:.1} {cy:.1} H{rx1:.1}"/>
  </g>"##,
                    cx - half_bar, cx + half_bar,
                    cx - half_bar, cx + half_bar,
                    cy - half_bar, cy + half_bar,
                    cy - half_bar, cy + half_bar,
                );
            }
        }
    }

    if marks.show_trim_box {
        let _ = writeln!(
            svg,
            r##"  <g id="trim_box" stroke="#00AEEF" stroke-width="0.75" stroke-dasharray="4 3" fill="none"><rect x="{tx0:.1}" y="{ty0:.1}" width="{}" height="{}"/></g>"##,
            layout.trim_w, layout.trim_h
        );
    }

    svg
}
