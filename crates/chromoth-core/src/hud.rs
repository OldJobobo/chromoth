use crate::ascii::sample_glyph_8x8;
use crate::onnx_cv::{detect_faces_yunet, detect_objects_nanodet};
use crate::palette::luminance;
use crate::types::{HudBoxStyle, HudDetectMode, HudFillMode, HudProfile, ImageFrame};

pub struct HudRenderParams<'a> {
    pub threshold: f32,
    pub min_area: f32,
    pub max_blobs: u32,
    pub show_boxes: bool,
    pub show_labels: bool,
    pub connect_lines: bool,
    pub color: [u8; 3],
    pub opacity: f32,
    pub detect_mode: HudDetectMode,
    pub hud_profile: HudProfile,
    pub box_style: HudBoxStyle,
    pub fill_mode: HudFillMode,
    pub use_raw_source: bool,
    pub target_color: [u8; 3],
    pub custom_labels: &'a str,
    pub geo_lat: f32,
    pub geo_lon: f32,
    pub accent_color: Option<[u8; 3]>,
    pub frame_index: u32,
    pub total_frames: u32,
    pub scale: f32,
    pub raw_source: Option<&'a ImageFrame>,
    pub prev_source: Option<&'a ImageFrame>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetectionProvenance {
    Heuristic,
    Yunet,
    Nanodet,
}

#[derive(Debug, Clone)]
pub struct TrackedTarget {
    pub min_x: i32,
    pub min_y: i32,
    pub max_x: i32,
    pub max_y: i32,
    pub cx: i32,
    pub cy: i32,
    pub area_px: usize,
    pub area_pct: f32,
    pub confidence: f32,
    pub class_label: Option<String>,
    pub landmarks: Option<[[f32; 2]; 5]>,
    pub velocity: Option<[f32; 2]>,
    pub provenance: DetectionProvenance,
}

#[inline]
fn blend_px_rgba(rgba: &mut [u8], w: usize, h: usize, x: i32, y: i32, col: [u8; 3], alpha: f32) {
    if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 || alpha <= 0.002 {
        return;
    }
    let idx = ((y as usize) * w + (x as usize)) * 4;
    let a = alpha.clamp(0.0, 1.0);
    let inv = 1.0 - a;
    rgba[idx] = (rgba[idx] as f32 * inv + col[0] as f32 * a).round() as u8;
    rgba[idx + 1] = (rgba[idx + 1] as f32 * inv + col[1] as f32 * a).round() as u8;
    rgba[idx + 2] = (rgba[idx + 2] as f32 * inv + col[2] as f32 * a).round() as u8;
}

fn draw_hud_line(
    rgba: &mut [u8],
    w: usize,
    h: usize,
    mut x0: i32,
    mut y0: i32,
    x1: i32,
    y1: i32,
    col: [u8; 3],
    alpha: f32,
) {
    let dx = (x1 - x0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let dy = -(y1 - y0).abs();
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    let max_steps = (dx.max(-dy) + 2) as usize;
    for _ in 0..max_steps {
        blend_px_rgba(rgba, w, h, x0, y0, col, alpha);
        if x0 == x1 && y0 == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x0 += sx;
        }
        if e2 <= dx {
            err += dx;
            y0 += sy;
        }
    }
}

fn draw_hud_circle(
    rgba: &mut [u8],
    w: usize,
    h: usize,
    cx: i32,
    cy: i32,
    radius: i32,
    thick: i32,
    col: [u8; 3],
    alpha: f32,
) {
    let r_outer = radius.max(2);
    let r_inner = (r_outer - thick.max(1)).max(0);
    let ro2 = (r_outer * r_outer) as f32;
    let ri2 = (r_inner * r_inner) as f32;
    for dy in -r_outer..=r_outer {
        let y = cy + dy;
        if y < 0 || y >= h as i32 {
            continue;
        }
        for dx in -r_outer..=r_outer {
            let x = cx + dx;
            if x < 0 || x >= w as i32 {
                continue;
            }
            let d2 = (dx * dx + dy * dy) as f32;
            if d2 <= ro2 && d2 >= ri2 {
                blend_px_rgba(rgba, w, h, x, y, col, alpha);
            }
        }
    }
}

const MAX_CUSTOM_LABEL_COUNT: usize = 64;
const MAX_CUSTOM_LABEL_CHARS: usize = 48;
const MAX_DRAWN_HUD_CHARS: usize = 64;

fn truncate_hud_str(s: &str, max_chars: usize) -> &str {
    match s.char_indices().nth(max_chars) {
        Some((idx, _)) => &s[..idx],
        None => s,
    }
}

fn draw_hud_text(
    rgba: &mut [u8],
    w: usize,
    h: usize,
    start_x: i32,
    start_y: i32,
    text: &str,
    scale: i32,
    col: [u8; 3],
    alpha: f32,
) {
    if text.is_empty() || start_x >= w as i32 || start_y >= h as i32 {
        return;
    }
    let s = scale.clamp(1, 8);
    let char_w = 8 * s;
    let char_h = 8 * s;
    let max_fit_chars = if start_x < 0 {
        MAX_DRAWN_HUD_CHARS
    } else {
        (((w as i32 - start_x) / char_w).max(0) as usize + 1).min(MAX_DRAWN_HUD_CHARS)
    };
    let clipped_text = truncate_hud_str(text, max_fit_chars);
    let char_count = clipped_text.chars().count() as i32;
    if char_count <= 0 {
        return;
    }
    let total_w = char_count * char_w + 4;
    let bg_x0 = (start_x - 2).clamp(0, w as i32);
    let bg_x1 = (start_x + total_w).clamp(0, w as i32);
    let bg_y0 = (start_y - 2).clamp(0, h as i32);
    let bg_y1 = (start_y + char_h + 2).clamp(0, h as i32);
    for py in bg_y0..bg_y1 {
        for px in bg_x0..bg_x1 {
            blend_px_rgba(rgba, w, h, px, py, [6, 8, 10], alpha * 0.72);
        }
    }
    for (ci, ch) in clipped_text.chars().enumerate() {
        let ox = start_x + ci as i32 * char_w;
        if ox >= w as i32 {
            break;
        }
        if ox + char_w <= 0 {
            continue;
        }
        for gy in 0..8 {
            for gx in 0..8 {
                if sample_glyph_8x8(ch, gx, gy) {
                    for sy in 0..s {
                        for sx in 0..s {
                            blend_px_rgba(
                                rgba,
                                w,
                                h,
                                ox + gx as i32 * s + sx,
                                start_y + gy as i32 * s + sy,
                                col,
                                alpha,
                            );
                        }
                    }
                }
            }
        }
    }
}

fn dilate_mask(mask: &[bool], gw: usize, gh: usize, rx: usize, ry: usize) -> Vec<bool> {
    if rx == 0 && ry == 0 {
        return mask.to_vec();
    }
    let mut horiz = vec![false; gw * gh];
    for y in 0..gh {
        for x in 0..gw {
            let x0 = x.saturating_sub(rx);
            let x1 = (x + rx).min(gw - 1);
            let mut hit = false;
            for xx in x0..=x1 {
                if mask[y * gw + xx] {
                    hit = true;
                    break;
                }
            }
            horiz[y * gw + x] = hit;
        }
    }
    if ry == 0 {
        return horiz;
    }
    let mut out = vec![false; gw * gh];
    for y in 0..gh {
        let y0 = y.saturating_sub(ry);
        let y1 = (y + ry).min(gh - 1);
        for x in 0..gw {
            let mut hit = false;
            for yy in y0..=y1 {
                if horiz[yy * gw + x] {
                    hit = true;
                    break;
                }
            }
            out[y * gw + x] = hit;
        }
    }
    out
}

fn connected_components(
    mask: &[bool],
    score_grid: Option<&[f32]>,
    gw: usize,
    gh: usize,
    scale_x: f32,
    scale_y: f32,
    out_w: usize,
    out_h: usize,
    min_cells: usize,
    class_label: Option<&str>,
) -> Vec<TrackedTarget> {
    let mut visited = vec![false; gw * gh];
    let mut queue: Vec<(usize, usize)> = Vec::with_capacity(256);
    let mut targets: Vec<TrackedTarget> = Vec::new();

    for sy in 0..gh {
        for sx in 0..gw {
            let start = sy * gw + sx;
            if !mask[start] || visited[start] {
                continue;
            }
            visited[start] = true;
            queue.clear();
            queue.push((sx, sy));

            let mut head = 0usize;
            let mut min_x = sx;
            let mut max_x = sx;
            let mut min_y = sy;
            let mut max_y = sy;
            let mut sum_x = 0usize;
            let mut sum_y = 0usize;
            let mut score_sum = 0.0f32;

            while head < queue.len() {
                let (cx, cy) = queue[head];
                head += 1;
                min_x = min_x.min(cx);
                max_x = max_x.max(cx);
                min_y = min_y.min(cy);
                max_y = max_y.max(cy);
                sum_x += cx;
                sum_y += cy;
                if let Some(sg) = score_grid {
                    score_sum += sg[cy * gw + cx];
                }

                let neighbors = [
                    (cx.wrapping_sub(1), cy),
                    (cx + 1, cy),
                    (cx, cy.wrapping_sub(1)),
                    (cx, cy + 1),
                ];
                for (nx, ny) in neighbors {
                    if nx < gw && ny < gh {
                        let ni = ny * gw + nx;
                        if mask[ni] && !visited[ni] {
                            visited[ni] = true;
                            queue.push((nx, ny));
                        }
                    }
                }
            }

            let count = queue.len();
            if count >= min_cells {
                let fx0 = (min_x as f32 * scale_x).floor() as i32;
                let fy0 = (min_y as f32 * scale_y).floor() as i32;
                let fx1 = (((max_x + 1) as f32) * scale_x)
                    .ceil()
                    .min((out_w - 1) as f32) as i32;
                let fy1 = (((max_y + 1) as f32) * scale_y)
                    .ceil()
                    .min((out_h - 1) as f32) as i32;
                let fcx = ((sum_x as f32 / count as f32 + 0.5) * scale_x).round() as i32;
                let fcy = ((sum_y as f32 / count as f32 + 0.5) * scale_y).round() as i32;
                let area_pct = (count as f32 / (gw * gh) as f32) * 100.0;
                let avg_score = if score_grid.is_some() {
                    (score_sum / count as f32).clamp(0.45, 0.99)
                } else {
                    (0.72 + (area_pct / 40.0).min(0.26)).clamp(0.55, 0.99)
                };
                targets.push(TrackedTarget {
                    min_x: fx0,
                    min_y: fy0,
                    max_x: fx1,
                    max_y: fy1,
                    cx: fcx,
                    cy: fcy,
                    area_px: count,
                    area_pct,
                    confidence: avg_score,
                    class_label: class_label.map(|s| s.to_string()),
                    landmarks: None,
                    velocity: None,
                    provenance: DetectionProvenance::Heuristic,
                });
            }
        }
    }
    targets
}

fn sample_grid_rgb_lum(src: &ImageFrame, gw: usize, gh: usize) -> (Vec<[f32; 3]>, Vec<f32>) {
    let sw = src.width as usize;
    let sh = src.height as usize;
    let sx_scale = sw as f32 / gw as f32;
    let sy_scale = sh as f32 / gh as f32;
    let mut rgb = vec![[0.0f32; 3]; gw * gh];
    let mut lum = vec![0.0f32; gw * gh];
    for gy in 0..gh {
        let sy = (((gy as f32 + 0.5) * sy_scale) as usize).min(sh - 1);
        for gx in 0..gw {
            let sx = (((gx as f32 + 0.5) * sx_scale) as usize).min(sw - 1);
            let idx = (sy * sw + sx) * 4;
            let a = src.rgba[idx + 3] as f32 / 255.0;
            let r = (src.rgba[idx] as f32 / 255.0) * a;
            let g = (src.rgba[idx + 1] as f32 / 255.0) * a;
            let b = (src.rgba[idx + 2] as f32 / 255.0) * a;
            let gi = gy * gw + gx;
            rgb[gi] = [r, g, b];
            lum[gi] = luminance(r, g, b);
        }
    }
    (rgb, lum)
}

fn detect_targets_pure_rust(
    src: &ImageFrame,
    prev: Option<&ImageFrame>,
    out_w: usize,
    out_h: usize,
    mode: HudDetectMode,
    threshold: f32,
    min_area: f32,
    max_blobs: usize,
    target_color: [u8; 3],
) -> Vec<TrackedTarget> {
    let max_side = src.width.max(src.height) as usize;
    let grid_cap = match mode {
        HudDetectMode::TextLines => 220.0f32,
        _ => 160.0f32,
    };
    let scale = ((max_side as f32) / grid_cap).max(1.0);
    let gw = ((src.width as f32 / scale).round() as usize).max(8);
    let gh = ((src.height as f32 / scale).round() as usize).max(8);
    let scale_x = out_w as f32 / gw as f32;
    let scale_y = out_h as f32 / gh as f32;
    let thresh = threshold.clamp(0.05, 0.95);
    let min_cells = ((gw * gh) as f32 * min_area.clamp(0.0005, 0.25)).max(3.0) as usize;

    let (rgb, lum) = sample_grid_rgb_lum(src, gw, gh);

    let mut targets = match mode {
        HudDetectMode::Luminance => {
            let mask: Vec<bool> = lum.iter().map(|&l| l >= thresh).collect();
            connected_components(&mask, None, gw, gh, scale_x, scale_y, out_w, out_h, min_cells, None)
        }
        HudDetectMode::DarkBlobs => {
            let mask: Vec<bool> = lum.iter().map(|&l| (1.0 - l) >= thresh).collect();
            connected_components(
                &mask,
                None,
                gw,
                gh,
                scale_x,
                scale_y,
                out_w,
                out_h,
                min_cells,
                Some("SHADOW"),
            )
        }
        HudDetectMode::Edges => {
            let mut grad = vec![0.0f32; gw * gh];
            let mut mask = vec![false; gw * gh];
            let edge_cut = (thresh * 0.65).clamp(0.06, 0.85);
            for y in 1..(gh - 1) {
                for x in 1..(gw - 1) {
                    let gx = -lum[(y - 1) * gw + (x - 1)] + lum[(y - 1) * gw + (x + 1)]
                        - 2.0 * lum[y * gw + (x - 1)]
                        + 2.0 * lum[y * gw + (x + 1)]
                        - lum[(y + 1) * gw + (x - 1)]
                        + lum[(y + 1) * gw + (x + 1)];
                    let gy = -lum[(y - 1) * gw + (x - 1)]
                        - 2.0 * lum[(y - 1) * gw + x]
                        - lum[(y - 1) * gw + (x + 1)]
                        + lum[(y + 1) * gw + (x - 1)]
                        + 2.0 * lum[(y + 1) * gw + x]
                        + lum[(y + 1) * gw + (x + 1)];
                    let mag = (gx * gx + gy * gy).sqrt() * 0.35;
                    grad[y * gw + x] = mag.clamp(0.0, 1.0);
                    mask[y * gw + x] = mag >= edge_cut;
                }
            }
            let closed = dilate_mask(&mask, gw, gh, 1, 1);
            connected_components(
                &closed,
                Some(&grad),
                gw,
                gh,
                scale_x,
                scale_y,
                out_w,
                out_h,
                min_cells,
                Some("STRUCT"),
            )
        }
        HudDetectMode::Color => {
            let tr = target_color[0] as f32 / 255.0;
            let tg = target_color[1] as f32 / 255.0;
            let tb = target_color[2] as f32 / 255.0;
            let max_dist = (1.0 - thresh).clamp(0.08, 0.92);
            let mut scores = vec![0.0f32; gw * gh];
            let mut mask = vec![false; gw * gh];
            for i in 0..(gw * gh) {
                let dr = rgb[i][0] - tr;
                let dg = rgb[i][1] - tg;
                let db = rgb[i][2] - tb;
                let dist = ((2.0 * dr * dr + 4.0 * dg * dg + 3.0 * db * db) / 9.0).sqrt();
                let sim = (1.0 - dist).clamp(0.0, 1.0);
                scores[i] = sim;
                mask[i] = dist <= max_dist;
            }
            let closed = dilate_mask(&mask, gw, gh, 1, 1);
            connected_components(
                &closed,
                Some(&scores),
                gw,
                gh,
                scale_x,
                scale_y,
                out_w,
                out_h,
                min_cells,
                Some("CHROMA"),
            )
        }
        HudDetectMode::Motion => {
            if let Some(prev_frame) = prev {
                let (prev_rgb, _) = sample_grid_rgb_lum(prev_frame, gw, gh);
                let mut diff = vec![0.0f32; gw * gh];
                let mut mask = vec![false; gw * gh];
                let cut = (thresh * 0.45).clamp(0.04, 0.7);
                for i in 0..(gw * gh) {
                    let d = ((rgb[i][0] - prev_rgb[i][0]).abs()
                        + (rgb[i][1] - prev_rgb[i][1]).abs()
                        + (rgb[i][2] - prev_rgb[i][2]).abs())
                        / 3.0;
                    diff[i] = (d * 2.5).clamp(0.0, 1.0);
                    mask[i] = d >= cut;
                }
                let closed = dilate_mask(&mask, gw, gh, 2, 2);
                let mut comps = connected_components(
                    &closed,
                    Some(&diff),
                    gw,
                    gh,
                    scale_x,
                    scale_y,
                    out_w,
                    out_h,
                    min_cells,
                    Some("MOTION"),
                );
                // Estimate local shift vector per moving target via centroid of brightness-weighted delta
                for t in &mut comps {
                    let x0 = ((t.min_x as f32 / scale_x).floor() as usize).min(gw - 1);
                    let y0 = ((t.min_y as f32 / scale_y).floor() as usize).min(gh - 1);
                    let x1 = ((t.max_x as f32 / scale_x).ceil() as usize).min(gw - 1);
                    let y1 = ((t.max_y as f32 / scale_y).ceil() as usize).min(gh - 1);
                    let (mut cur_wx, mut cur_wy, mut cur_w) = (0.0f32, 0.0f32, 0.0f32);
                    let (mut prev_wx, mut prev_wy, mut prev_w) = (0.0f32, 0.0f32, 0.0f32);
                    for yy in y0..=y1 {
                        for xx in x0..=x1 {
                            let gi = yy * gw + xx;
                            let cl = lum[gi];
                            let pl = luminance(prev_rgb[gi][0], prev_rgb[gi][1], prev_rgb[gi][2]);
                            cur_wx += xx as f32 * cl;
                            cur_wy += yy as f32 * cl;
                            cur_w += cl;
                            prev_wx += xx as f32 * pl;
                            prev_wy += yy as f32 * pl;
                            prev_w += pl;
                        }
                    }
                    if cur_w > 1e-3 && prev_w > 1e-3 {
                        let vx = (cur_wx / cur_w - prev_wx / prev_w) * scale_x * 2.5;
                        let vy = (cur_wy / cur_w - prev_wy / prev_w) * scale_y * 2.5;
                        t.velocity = Some([vx.clamp(-80.0, 80.0), vy.clamp(-80.0, 80.0)]);
                    }
                }
                comps
            } else {
                // On single stills, gracefully fall back to high-energy edge tracking
                return detect_targets_pure_rust(
                    src,
                    None,
                    out_w,
                    out_h,
                    HudDetectMode::Edges,
                    threshold,
                    min_area,
                    max_blobs,
                    target_color,
                );
            }
        }
        HudDetectMode::TextLines => {
            // Horizontal stroke-run detector: high |Gx| transitions grouped horizontally into word/line boxes
            let mut gx_score = vec![0.0f32; gw * gh];
            let mut mask = vec![false; gw * gh];
            let cut = (thresh * 0.55).clamp(0.08, 0.75);
            for y in 1..(gh - 1) {
                for x in 1..(gw - 1) {
                    let gx = (lum[y * gw + (x + 1)] - lum[y * gw + (x - 1)]).abs();
                    let gy = (lum[(y + 1) * gw + x] - lum[(y - 1) * gw + x]).abs();
                    let stroke = gx * 0.85 + gy * 0.25;
                    gx_score[y * gw + x] = (stroke * 1.4).clamp(0.0, 1.0);
                    mask[y * gw + x] = stroke >= cut;
                }
            }
            // Bridge individual glyphs into horizontal word/line spans
            let bridged = dilate_mask(&mask, gw, gh, 4, 1);
            let mut comps = connected_components(
                &bridged,
                Some(&gx_score),
                gw,
                gh,
                scale_x,
                scale_y,
                out_w,
                out_h,
                min_cells.max(6),
                Some("TEXT"),
            );
            // Prefer horizontal word/line aspect ratios
            let filtered: Vec<TrackedTarget> = comps
                .iter()
                .filter(|t| {
                    let bw = (t.max_x - t.min_x).max(1) as f32;
                    let bh = (t.max_y - t.min_y).max(1) as f32;
                    let aspect = bw / bh;
                    aspect >= 1.15 && bh < (out_h as f32 * 0.35)
                })
                .cloned()
                .collect();
            if !filtered.is_empty() {
                comps = filtered;
            }
            comps
        }
        HudDetectMode::Faces => {
            // Pure-Rust multi-cue face/portrait fallback (YCbCr skin-tone + local contrast + portrait proportions)
            let mut mask = vec![false; gw * gh];
            let mut scores = vec![0.0f32; gw * gh];
            for i in 0..(gw * gh) {
                let r = rgb[i][0] * 255.0;
                let g = rgb[i][1] * 255.0;
                let b = rgb[i][2] * 255.0;
                let y = 0.299 * r + 0.587 * g + 0.114 * b;
                let cb = 128.0 - 0.168736 * r - 0.331264 * g + 0.5 * b;
                let cr = 128.0 + 0.5 * r - 0.418688 * g - 0.081312 * b;
                let skin = y > 45.0
                    && (77.0..=127.0).contains(&cb)
                    && (133.0..=178.0).contains(&cr)
                    && r > b;
                if skin {
                    let cb_c = 1.0 - ((cb - 102.0).abs() / 28.0).min(1.0);
                    let cr_c = 1.0 - ((cr - 154.0).abs() / 26.0).min(1.0);
                    let sc = (0.55 + 0.45 * (cb_c * cr_c).sqrt()).clamp(0.0, 0.97);
                    scores[i] = sc;
                    mask[i] = sc >= (thresh * 0.85).clamp(0.25, 0.9);
                }
            }
            let closed = dilate_mask(&mask, gw, gh, 1, 1);
            let mut comps = connected_components(
                &closed,
                Some(&scores),
                gw,
                gh,
                scale_x,
                scale_y,
                out_w,
                out_h,
                min_cells.max(10),
                Some("FACE"),
            );
            // Keep face-like aspect ratios and synthesize proportional biometric landmarks
            comps.retain(|t| {
                let bw = (t.max_x - t.min_x).max(1) as f32;
                let bh = (t.max_y - t.min_y).max(1) as f32;
                let ratio = bw / bh;
                (0.45..=1.65).contains(&ratio)
            });
            for t in &mut comps {
                let bw = (t.max_x - t.min_x) as f32;
                let bh = (t.max_y - t.min_y) as f32;
                t.landmarks = Some([
                    [t.min_x as f32 + bw * 0.33, t.min_y as f32 + bh * 0.38],
                    [t.min_x as f32 + bw * 0.67, t.min_y as f32 + bh * 0.38],
                    [t.min_x as f32 + bw * 0.50, t.min_y as f32 + bh * 0.56],
                    [t.min_x as f32 + bw * 0.38, t.min_y as f32 + bh * 0.74],
                    [t.min_x as f32 + bw * 0.62, t.min_y as f32 + bh * 0.74],
                ]);
            }
            comps
        }
        HudDetectMode::Objects => {
            // Pure-Rust salient object fallback: border-color contrast + Sobel edge energy
            let mut bg_r = 0.0f32;
            let mut bg_g = 0.0f32;
            let mut bg_b = 0.0f32;
            let mut border_n = 0.0f32;
            for x in 0..gw {
                for y in [0usize, gh - 1] {
                    let c = rgb[y * gw + x];
                    bg_r += c[0];
                    bg_g += c[1];
                    bg_b += c[2];
                    border_n += 1.0;
                }
            }
            for y in 1..(gh - 1) {
                for x in [0usize, gw - 1] {
                    let c = rgb[y * gw + x];
                    bg_r += c[0];
                    bg_g += c[1];
                    bg_b += c[2];
                    border_n += 1.0;
                }
            }
            bg_r /= border_n.max(1.0);
            bg_g /= border_n.max(1.0);
            bg_b /= border_n.max(1.0);

            let mut sal = vec![0.0f32; gw * gh];
            let mut mask = vec![false; gw * gh];
            let cut = (thresh * 0.65).clamp(0.12, 0.85);
            for y in 1..(gh - 1) {
                for x in 1..(gw - 1) {
                    let gi = y * gw + x;
                    let dr = rgb[gi][0] - bg_r;
                    let dg = rgb[gi][1] - bg_g;
                    let db = rgb[gi][2] - bg_b;
                    let col_sal = (dr * dr + dg * dg + db * db).sqrt();
                    let gx = (lum[y * gw + (x + 1)] - lum[y * gw + (x - 1)]).abs();
                    let gy = (lum[(y + 1) * gw + x] - lum[(y - 1) * gw + x]).abs();
                    let edge_sal = (gx * gx + gy * gy).sqrt();
                    let s_val = (col_sal * 0.72 + edge_sal * 0.55).clamp(0.0, 1.0);
                    sal[gi] = s_val;
                    mask[gi] = s_val >= cut;
                }
            }
            let closed = dilate_mask(&mask, gw, gh, 2, 2);
            connected_components(
                &closed,
                Some(&sal),
                gw,
                gh,
                scale_x,
                scale_y,
                out_w,
                out_h,
                min_cells.max(12),
                Some("OBJECT"),
            )
        }
    };

    targets.sort_by(|a, b| b.area_px.cmp(&a.area_px));
    targets.truncate(max_blobs.clamp(1, 32));
    targets
}

fn detect_targets(frame: &ImageFrame, params: &HudRenderParams<'_>) -> Vec<TrackedTarget> {
    let max_blobs = params.max_blobs.clamp(1, 32) as usize;
    let out_w = frame.width as usize;
    let out_h = frame.height as usize;

    // Neural modes (Faces / Objects) default to raw source when available since dithering destroys
    // facial & COCO features; other modes honor `use_raw_source`.
    let prefer_raw = params.use_raw_source
        || matches!(
            params.detect_mode,
            HudDetectMode::Faces | HudDetectMode::Objects | HudDetectMode::Motion
        );
    let analysis_src = if prefer_raw {
        params.raw_source.unwrap_or(frame)
    } else {
        frame
    };

    let sx_to_out = out_w as f32 / analysis_src.width.max(1) as f32;
    let sy_to_out = out_h as f32 / analysis_src.height.max(1) as f32;

    let min_area_frac = params.min_area.clamp(0.0005, 0.25);

    // Try real local ONNX neural models first for Faces (YuNet) & Objects (NanoDet)
    match params.detect_mode {
        HudDetectMode::Faces => {
            if let Ok(Some(dets)) = detect_faces_yunet(analysis_src, params.threshold, 64) {
                return dets
                    .into_iter()
                    .filter_map(|d| {
                        let min_x = (d.min_x * sx_to_out).round() as i32;
                        let min_y = (d.min_y * sy_to_out).round() as i32;
                        let max_x = (d.max_x * sx_to_out).round() as i32;
                        let max_y = (d.max_y * sy_to_out).round() as i32;
                        let area = ((max_x - min_x).max(1) as usize)
                            * ((max_y - min_y).max(1) as usize);
                        let area_frac = area as f32 / (out_w * out_h).max(1) as f32;
                        if area_frac < min_area_frac {
                            return None;
                        }
                        let area_pct = area_frac * 100.0;
                        let landmarks = d.landmarks.map(|pts| {
                            let mut scaled = [[0.0f32; 2]; 5];
                            for i in 0..5 {
                                scaled[i] = [pts[i][0] * sx_to_out, pts[i][1] * sy_to_out];
                            }
                            scaled
                        });
                        Some(TrackedTarget {
                            min_x,
                            min_y,
                            max_x,
                            max_y,
                            cx: (min_x + max_x) / 2,
                            cy: (min_y + max_y) / 2,
                            area_px: area,
                            area_pct,
                            confidence: d.score,
                            class_label: Some(d.label),
                            landmarks,
                            velocity: None,
                            provenance: DetectionProvenance::Yunet,
                        })
                    })
                    .take(max_blobs)
                    .collect();
            }
        }
        HudDetectMode::Objects => {
            if let Ok(Some(dets)) = detect_objects_nanodet(analysis_src, params.threshold, 64) {
                return dets
                    .into_iter()
                    .filter_map(|d| {
                        let min_x = (d.min_x * sx_to_out).round() as i32;
                        let min_y = (d.min_y * sy_to_out).round() as i32;
                        let max_x = (d.max_x * sx_to_out).round() as i32;
                        let max_y = (d.max_y * sy_to_out).round() as i32;
                        let area = ((max_x - min_x).max(1) as usize)
                            * ((max_y - min_y).max(1) as usize);
                        let area_frac = area as f32 / (out_w * out_h).max(1) as f32;
                        if area_frac < min_area_frac {
                            return None;
                        }
                        let area_pct = area_frac * 100.0;
                        Some(TrackedTarget {
                            min_x,
                            min_y,
                            max_x,
                            max_y,
                            cx: (min_x + max_x) / 2,
                            cy: (min_y + max_y) / 2,
                            area_px: area,
                            area_pct,
                            confidence: d.score,
                            class_label: Some(d.label),
                            landmarks: None,
                            velocity: None,
                            provenance: DetectionProvenance::Nanodet,
                        })
                    })
                    .take(max_blobs)
                    .collect();
            }
        }
        _ => {}
    }

    detect_targets_pure_rust(
        analysis_src,
        params.prev_source,
        out_w,
        out_h,
        params.detect_mode,
        params.threshold,
        params.min_area,
        max_blobs,
        params.target_color,
    )
}

fn apply_interior_fill(
    rgba: &mut [u8],
    w: usize,
    h: usize,
    b: &TrackedTarget,
    fill_mode: HudFillMode,
    col: [u8; 3],
    accent: [u8; 3],
    op: f32,
    scan_phase: f32,
    s: f32,
) {
    let x0 = b.min_x.clamp(0, w as i32 - 1) as usize;
    let y0 = b.min_y.clamp(0, h as i32 - 1) as usize;
    let x1 = b.max_x.clamp(0, w as i32 - 1) as usize;
    let y1 = b.max_y.clamp(0, h as i32 - 1) as usize;
    if x1 <= x0 || y1 <= y0 {
        return;
    }

    match fill_mode {
        HudFillMode::None => {}
        HudFillMode::Tint => {
            for y in y0..=y1 {
                for x in x0..=x1 {
                    blend_px_rgba(rgba, w, h, x as i32, y as i32, col, op * 0.16);
                }
            }
        }
        HudFillMode::Scanlines => {
            let step = (4.0 * s).round().clamp(2.0, 12.0) as usize;
            let bh = (y1 - y0).max(1) as f32;
            let sweep_y = y0 as f32 + scan_phase * bh;
            let sweep_band = (6.0 * s).max(3.0);
            for y in y0..=y1 {
                let on_bar = (y - y0) % step == 0;
                let dist_sweep = (y as f32 - sweep_y).abs();
                let on_sweep = dist_sweep < sweep_band;
                if !on_bar && !on_sweep {
                    continue;
                }
                let sweep_a = if on_sweep {
                    (1.0 - dist_sweep / sweep_band) * op * 0.45
                } else {
                    0.0
                };
                for x in x0..=x1 {
                    if on_bar {
                        blend_px_rgba(rgba, w, h, x as i32, y as i32, col, op * 0.18);
                    }
                    if sweep_a > 0.01 {
                        blend_px_rgba(rgba, w, h, x as i32, y as i32, accent, sweep_a);
                    }
                }
            }
        }
        HudFillMode::Pixelate => {
            let block = (10.0 * s).round().clamp(4.0, 32.0) as usize;
            let mut by = y0;
            while by <= y1 {
                let by_end = (by + block - 1).min(y1);
                let mut bx = x0;
                while bx <= x1 {
                    let bx_end = (bx + block - 1).min(x1);
                    let (mut sr, mut sg, mut sb, mut n) = (0u32, 0u32, 0u32, 0u32);
                    for y in by..=by_end {
                        for x in bx..=bx_end {
                            let idx = (y * w + x) * 4;
                            sr += rgba[idx] as u32;
                            sg += rgba[idx + 1] as u32;
                            sb += rgba[idx + 2] as u32;
                            n += 1;
                        }
                    }
                    if n > 0 {
                        let mr = (sr / n) as u8;
                        let mg = (sg / n) as u8;
                        let mb = (sb / n) as u8;
                        for y in by..=by_end {
                            for x in bx..=bx_end {
                                blend_px_rgba(rgba, w, h, x as i32, y as i32, [mr, mg, mb], op);
                            }
                        }
                    }
                    bx += block;
                }
                by += block;
            }
        }
    }
}

fn format_target_labels(
    bi: usize,
    b: &TrackedTarget,
    w: usize,
    h: usize,
    params: &HudRenderParams<'_>,
    custom_pool: &[&str],
) -> (String, Option<String>) {
    let custom_tag = if !custom_pool.is_empty() {
        Some(custom_pool[bi % custom_pool.len()])
    } else {
        None
    };
    let conf_pct = (b.confidence * 100.0).clamp(1.0, 99.9);
    // Deterministic resolution-independent 16-bit signature from index & quantized normalized centroid
    let ncx = (((b.cx as f32 / w.max(1) as f32).clamp(0.0, 1.0)) * 256.0).round() as u32;
    let ncy = (((b.cy as f32 / h.max(1) as f32).clamp(0.0, 1.0)) * 256.0).round() as u32;
    let sig = (((bi as u32 + 1)
        .wrapping_mul(0x9E37_79B1)
        ^ ncx.wrapping_mul(0x85EB_CA6B)
        ^ ncy.wrapping_mul(0xC2B2_AE35))
        >> 16)
        & 0xFFFF;

    match params.hud_profile {
        HudProfile::CvBlob => {
            if let Some(tag) = custom_tag {
                (
                    format!("{tag} {},{} {:.1}%", b.cx, b.cy, b.area_pct),
                    None,
                )
            } else if let Some(cls) = &b.class_label {
                (
                    format!("ID{:02} {cls} {:.0}%", bi + 1, conf_pct),
                    Some(format!("{},{} {:.1}%", b.cx, b.cy, b.area_pct)),
                )
            } else {
                (
                    format!("ID{:02} {},{} {:.1}%", bi + 1, b.cx, b.cy, b.area_pct),
                    None,
                )
            }
        }
        HudProfile::FaceId => {
            let subject = custom_tag
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("SUBJ-{:02}", bi + 1));
            let line1 = format!("{subject} MATCH {conf_pct:.1}%");
            let mode_tag = match b.provenance {
                DetectionProvenance::Yunet => "YUNET-5PT",
                DetectionProvenance::Nanodet => "NANODET",
                DetectionProvenance::Heuristic => "BIO-SCAN",
            };
            let line2 = format!("{mode_tag} ID:{sig:04X}");
            (line1, Some(line2))
        }
        HudProfile::LocationId => {
            let nx = (b.cx as f32 / w.max(1) as f32) - 0.5;
            let ny = 0.5 - (b.cy as f32 / h.max(1) as f32);
            let lat = params.geo_lat + ny * 0.045;
            let lon = params.geo_lon + nx * 0.060;
            let lat_h = if lat >= 0.0 { 'N' } else { 'S' };
            let lon_h = if lon >= 0.0 { 'E' } else { 'W' };
            let elev = 12 + ((sig % 140) as i32);
            let head = custom_tag
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("SECT-{:02}", bi + 1));
            let line1 = format!("{head} {:.4}{lat_h} {:.4}{lon_h}", lat.abs(), lon.abs());
            let line2 = format!("ALT {elev}M // LOCK {:.0}%", conf_pct);
            (line1, Some(line2))
        }
        HudProfile::Tactical => {
            let cls = custom_tag
                .map(|s| s.to_string())
                .or_else(|| b.class_label.clone())
                .unwrap_or_else(|| "TARGET".to_string());
            let line1 = format!("[{:02}] {cls} {conf_pct:.0}%", bi + 1);
            let line2 = if let Some([vx, vy]) = b.velocity {
                format!("VEL {:+.0},{:+.0} A:{:.1}%", vx, vy, b.area_pct)
            } else {
                let rng = (100.0 / (b.area_pct.sqrt().max(0.4))).clamp(2.5, 250.0);
                format!("RNG {rng:.1}M // {sig:04X}")
            };
            (line1, Some(line2))
        }
        HudProfile::OcrScan => {
            let tag = custom_tag
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("TXT-{:02}", bi + 1));
            let est_chars = ((b.max_x - b.min_x).max(8) / ((b.max_y - b.min_y).max(6) / 2).max(4))
                .clamp(2, 32);
            let line1 = format!("{tag} CONF {conf_pct:.0}%");
            let line2 = format!("LEN:{est_chars:02} 0X{sig:04X}");
            (line1, Some(line2))
        }
    }
}

/// Applies CV HUD v2 (`EffectParams::BlobTrack`) onto `frame`.
pub fn apply_blob_track_hud(frame: &mut ImageFrame, params: &HudRenderParams<'_>) {
    let op = params.opacity.clamp(0.0, 1.0);
    if op <= 0.005
        || (!params.show_boxes
            && !params.show_labels
            && !params.connect_lines
            && params.fill_mode == HudFillMode::None)
    {
        return;
    }

    let w = frame.width as usize;
    let h = frame.height as usize;
    if w < 16 || h < 16 {
        return;
    }

    let targets = detect_targets(frame, params);
    if targets.is_empty() {
        return;
    }

    let s = params.scale.max(0.25);
    let primary_col = params.color;
    let accent_col = params.accent_color.unwrap_or([
        primary_col[0].saturating_add(40),
        primary_col[1].saturating_add(40),
        primary_col[2].saturating_add(40),
    ]);
    let scan_phase = if params.total_frames > 1 {
        (params.frame_index % params.total_frames) as f32 / params.total_frames as f32
    } else {
        0.38
    };

    let rgba = &mut frame.rgba;

    // 0. Interior box fills (tint / scanlines / privacy pixelate)
    if params.fill_mode != HudFillMode::None {
        for (bi, b) in targets.iter().enumerate() {
            let box_col = if bi == 0 && params.accent_color.is_some() {
                accent_col
            } else {
                primary_col
            };
            apply_interior_fill(
                rgba,
                w,
                h,
                b,
                params.fill_mode,
                box_col,
                accent_col,
                op,
                scan_phase,
                s,
            );
        }
    }

    // 1. K-nearest-neighbor constellation lines
    if params.connect_lines && targets.len() >= 2 {
        for i in 0..targets.len() {
            let mut dists: Vec<(f32, usize)> = (0..targets.len())
                .filter(|&j| j != i)
                .map(|j| {
                    let dx = (targets[i].cx - targets[j].cx) as f32;
                    let dy = (targets[i].cy - targets[j].cy) as f32;
                    (dx * dx + dy * dy, j)
                })
                .collect();
            dists.sort_by(|a, b| a.0.total_cmp(&b.0));
            for &(_, j) in dists.iter().take(2) {
                if i < j {
                    draw_hud_line(
                        rgba,
                        w,
                        h,
                        targets[i].cx,
                        targets[i].cy,
                        targets[j].cx,
                        targets[j].cy,
                        primary_col,
                        op * 0.52,
                    );
                }
            }
        }
    }

    let base_text_scale = if (w as f32 / s) >= 720.0 { 2.0 } else { 1.0 };
    let text_scale = (base_text_scale * s).round().clamp(1.0, 8.0) as i32;
    let brk_min = (5.0 * s).round().max(3.0) as i32;
    let brk_max = (22.0 * s).round().max(8.0) as i32;
    let thick = (2.0 * s).round().clamp(1.0, 8.0) as i32;
    let ch = (6.0 * s).round().clamp(3.0, 24.0) as i32;

    let custom_pool: Vec<&str> = params
        .custom_labels
        .split(',')
        .map(|part| part.trim())
        .filter(|part| !part.is_empty())
        .take(MAX_CUSTOM_LABEL_COUNT)
        .map(|part| truncate_hud_str(part, MAX_CUSTOM_LABEL_CHARS))
        .collect();

    // Track occupied label rectangles `[x0, y0, x1, y1]` so clustered targets never overwrite each other
    let mut occupied_labels: Vec<[i32; 4]> = Vec::with_capacity(targets.len());

    // 2. Reticles, landmarks, motion vectors, and telemetry labels
    for (bi, b) in targets.iter().enumerate() {
        let box_col = if bi == 0 && params.accent_color.is_some() {
            accent_col
        } else {
            primary_col
        };
        let bw = (b.max_x - b.min_x).max(4);
        let bh = (b.max_y - b.min_y).max(4);

        let mut label_anchor_x = b.min_x;
        let mut label_anchor_y = b.min_y - (8 * text_scale) - 6;

        if params.show_boxes {
            match params.box_style {
                HudBoxStyle::Brackets => {
                    let brk = (bw.min(bh) / 4).clamp(brk_min, brk_max);
                    draw_hud_line(rgba, w, h, b.min_x, b.min_y, b.max_x, b.min_y, box_col, op * 0.34);
                    draw_hud_line(rgba, w, h, b.min_x, b.max_y, b.max_x, b.max_y, box_col, op * 0.34);
                    draw_hud_line(rgba, w, h, b.min_x, b.min_y, b.min_x, b.max_y, box_col, op * 0.34);
                    draw_hud_line(rgba, w, h, b.max_x, b.min_y, b.max_x, b.max_y, box_col, op * 0.34);

                    for t in 0..thick {
                        draw_hud_line(rgba, w, h, b.min_x, b.min_y + t, b.min_x + brk, b.min_y + t, box_col, op);
                        draw_hud_line(rgba, w, h, b.min_x + t, b.min_y, b.min_x + t, b.min_y + brk, box_col, op);
                        draw_hud_line(rgba, w, h, b.max_x - brk, b.min_y + t, b.max_x, b.min_y + t, box_col, op);
                        draw_hud_line(rgba, w, h, b.max_x - t, b.min_y, b.max_x - t, b.min_y + brk, box_col, op);
                        draw_hud_line(rgba, w, h, b.min_x, b.max_y - t, b.min_x + brk, b.max_y - t, box_col, op);
                        draw_hud_line(rgba, w, h, b.min_x + t, b.max_y - brk, b.min_x + t, b.max_y, box_col, op);
                        draw_hud_line(rgba, w, h, b.max_x - brk, b.max_y - t, b.max_x, b.max_y - t, box_col, op);
                        draw_hud_line(rgba, w, h, b.max_x - t, b.max_y - brk, b.max_x - t, b.max_y, box_col, op);
                    }
                    draw_hud_line(rgba, w, h, b.cx - ch, b.cy, b.cx + ch, b.cy, box_col, op * 0.92);
                    draw_hud_line(rgba, w, h, b.cx, b.cy - ch, b.cx, b.cy + ch, box_col, op * 0.92);
                }
                HudBoxStyle::FullBox => {
                    for t in 0..thick {
                        draw_hud_line(rgba, w, h, b.min_x, b.min_y + t, b.max_x, b.min_y + t, box_col, op);
                        draw_hud_line(rgba, w, h, b.min_x, b.max_y - t, b.max_x, b.max_y - t, box_col, op);
                        draw_hud_line(rgba, w, h, b.min_x + t, b.min_y, b.min_x + t, b.max_y, box_col, op);
                        draw_hud_line(rgba, w, h, b.max_x - t, b.min_y, b.max_x - t, b.max_y, box_col, op);
                    }
                    draw_hud_line(rgba, w, h, b.cx - ch, b.cy, b.cx + ch, b.cy, accent_col, op * 0.85);
                    draw_hud_line(rgba, w, h, b.cx, b.cy - ch, b.cx, b.cy + ch, accent_col, op * 0.85);
                }
                HudBoxStyle::Circle => {
                    let rad = (bw.max(bh) / 2).max(ch + 4);
                    draw_hud_circle(rgba, w, h, b.cx, b.cy, rad, thick, box_col, op);
                    let tick = (rad / 4).clamp(4, 18);
                    draw_hud_line(rgba, w, h, b.cx - rad - tick, b.cy, b.cx - rad + 2, b.cy, box_col, op);
                    draw_hud_line(rgba, w, h, b.cx + rad - 2, b.cy, b.cx + rad + tick, b.cy, box_col, op);
                    draw_hud_line(rgba, w, h, b.cx, b.cy - rad - tick, b.cx, b.cy - rad + 2, box_col, op);
                    draw_hud_line(rgba, w, h, b.cx, b.cy + rad - 2, b.cx, b.cy + rad + tick, box_col, op);
                    draw_hud_line(rgba, w, h, b.cx - ch, b.cy, b.cx + ch, b.cy, accent_col, op * 0.9);
                    draw_hud_line(rgba, w, h, b.cx, b.cy - ch, b.cx, b.cy + ch, accent_col, op * 0.9);
                    label_anchor_x = b.cx - rad;
                    label_anchor_y = b.cy - rad - (8 * text_scale) - 8;
                }
                HudBoxStyle::Diamond => {
                    let rx = (bw / 2).max(ch + 4);
                    let ry = (bh / 2).max(ch + 4);
                    for t in 0..thick {
                        draw_hud_line(rgba, w, h, b.cx, b.cy - ry + t, b.cx + rx - t, b.cy, box_col, op);
                        draw_hud_line(rgba, w, h, b.cx + rx - t, b.cy, b.cx, b.cy + ry - t, box_col, op);
                        draw_hud_line(rgba, w, h, b.cx, b.cy + ry - t, b.cx - rx + t, b.cy, box_col, op);
                        draw_hud_line(rgba, w, h, b.cx - rx + t, b.cy, b.cx, b.cy - ry + t, box_col, op);
                    }
                    draw_hud_line(rgba, w, h, b.cx - ch, b.cy, b.cx + ch, b.cy, accent_col, op);
                    draw_hud_line(rgba, w, h, b.cx, b.cy - ch, b.cx, b.cy + ch, accent_col, op);
                }
                HudBoxStyle::Crosshair => {
                    let arm = (bw.max(bh) / 2).clamp(ch * 2, (80.0 * s) as i32);
                    let gap = (ch / 2).max(3);
                    for t in 0..thick {
                        draw_hud_line(rgba, w, h, b.cx - arm, b.cy + t, b.cx - gap, b.cy + t, box_col, op);
                        draw_hud_line(rgba, w, h, b.cx + gap, b.cy + t, b.cx + arm, b.cy + t, box_col, op);
                        draw_hud_line(rgba, w, h, b.cx + t, b.cy - arm, b.cx + t, b.cy - gap, box_col, op);
                        draw_hud_line(rgba, w, h, b.cx + t, b.cy + gap, b.cx + t, b.cy + arm, box_col, op);
                    }
                    draw_hud_circle(rgba, w, h, b.cx, b.cy, gap + 4, 1, accent_col, op * 0.9);
                    label_anchor_x = b.cx + gap + 8;
                    label_anchor_y = b.cy - (8 * text_scale) - 4;
                }
                HudBoxStyle::Leader => {
                    let ring_r = (ch + 3).max(6);
                    draw_hud_circle(rgba, w, h, b.cx, b.cy, ring_r, thick, accent_col, op);
                    draw_hud_line(rgba, w, h, b.cx - ch, b.cy, b.cx + ch, b.cy, box_col, op);
                    draw_hud_line(rgba, w, h, b.cx, b.cy - ch, b.cx, b.cy + ch, box_col, op);
                    let inset_x = (w as i32 / 6).clamp(2, 8);
                    let inset_y = (h as i32 / 6).clamp(2, 16);
                    let max_x = (w as i32 - inset_x).max(inset_x);
                    let max_y = (h as i32 - inset_y).max(inset_y);
                    if h >= 28 && w >= 36 {
                        let dir_x = if b.cx > (w as i32 / 2) { -1 } else { 1 };
                        let dir_y = if b.cy < (h as i32 / 3) { 1 } else { -1 };
                        let leg = ((28.0 * s).round() as i32).min((h as i32 / 3).max(4));
                        let elbow_x = (b.cx + dir_x * leg).clamp(inset_x, max_x);
                        let elbow_y = (b.cy + dir_y * leg).clamp(inset_y, max_y);
                        let shelf = ((36.0 * s).round() as i32).min((w as i32 / 3).max(4));
                        let tip_x = (elbow_x + dir_x * shelf).clamp(inset_x, max_x);
                        draw_hud_line(rgba, w, h, b.cx, b.cy, elbow_x, elbow_y, box_col, op * 0.92);
                        draw_hud_line(rgba, w, h, elbow_x, elbow_y, tip_x, elbow_y, box_col, op * 0.92);
                        label_anchor_x = if dir_x > 0 { elbow_x + 4 } else { tip_x };
                        label_anchor_y = elbow_y - (8 * text_scale) - 5;
                    }
                }
            }

            // Face ID 5-point landmarks & biometric scanbar
            if let Some(pts) = b.landmarks {
                if params.hud_profile == HudProfile::FaceId || params.detect_mode == HudDetectMode::Faces {
                    let lr = (3.0 * s).round().clamp(2.0, 8.0) as i32;
                    // Subtle biometric eye-nose-mouth triangulation mesh
                    let pairs = [(0, 1), (0, 2), (1, 2), (2, 3), (2, 4), (3, 4)];
                    for (a, c) in pairs {
                        draw_hud_line(
                            rgba,
                            w,
                            h,
                            pts[a][0].round() as i32,
                            pts[a][1].round() as i32,
                            pts[c][0].round() as i32,
                            pts[c][1].round() as i32,
                            accent_col,
                            op * 0.45,
                        );
                    }
                    for p in pts {
                        let px = p[0].round() as i32;
                        let py = p[1].round() as i32;
                        draw_hud_line(rgba, w, h, px - lr, py, px + lr, py, accent_col, op);
                        draw_hud_line(rgba, w, h, px, py - lr, px, py + lr, accent_col, op);
                    }
                }
            }

            // Face ID animated scanbar (when interior fill isn't already Scanlines)
            if params.hud_profile == HudProfile::FaceId && params.fill_mode != HudFillMode::Scanlines {
                let sy = b.min_y + (scan_phase * bh as f32).round() as i32;
                draw_hud_line(rgba, w, h, b.min_x + 2, sy, b.max_x - 2, sy, accent_col, op * 0.72);
            }

            // Velocity vector arrow when motion is available
            if let Some([vx, vy]) = b.velocity {
                if vx * vx + vy * vy > 9.0 {
                    let tx = (b.cx + vx.round() as i32).clamp(2, w as i32 - 3);
                    let ty = (b.cy + vy.round() as i32).clamp(2, h as i32 - 3);
                    draw_hud_line(rgba, w, h, b.cx, b.cy, tx, ty, accent_col, op);
                    draw_hud_circle(rgba, w, h, tx, ty, 2, 2, accent_col, op);
                }
            }
        }

        if params.show_labels {
            let (raw_line1, raw_line2) = format_target_labels(bi, b, w, h, params, &custom_pool);
            let line1 = truncate_hud_str(&raw_line1, MAX_DRAWN_HUD_CHARS);
            let line2 = raw_line2
                .as_deref()
                .map(|sub| truncate_hud_str(sub, MAX_DRAWN_HUD_CHARS));
            let char_w = 8 * text_scale;
            let char_h = 8 * text_scale;
            let line_gap = 5;
            let pad = 4;

            let measure = |l1: &str, l2: Option<&str>| -> (i32, i32) {
                let c1 = l1.chars().count() as i32;
                let c2 = l2.map(|s| s.chars().count() as i32).unwrap_or(0);
                let rw = c1.max(c2) * char_w + 8;
                let rh = if l2.is_some() {
                    char_h * 2 + line_gap + 4
                } else {
                    char_h + 4
                };
                (rw, rh)
            };

            let collides = |rect: [i32; 4], used: &[[i32; 4]]| -> bool {
                used.iter().any(|u| {
                    rect[0] < u[2] + 3 && rect[2] + 3 > u[0] && rect[1] < u[3] + 3 && rect[3] + 3 > u[1]
                })
            };

            let fits_and_clear = |cx: i32, cy: i32, rw: i32, rh: i32, used: &[[i32; 4]]| -> Option<[i32; 4]> {
                if rw + 2 * pad > w as i32 || rh + 2 * pad > h as i32 {
                    return None;
                }
                let max_x = w as i32 - rw - pad;
                let max_y = h as i32 - rh - pad;
                let x = cx.clamp(pad, max_x);
                let y = cy.clamp(pad, max_y);
                let rect = [x - 2, y - 2, x + rw + 2, y + rh + 2];
                if rect[0] < 0 || rect[1] < 0 || rect[2] > w as i32 || rect[3] > h as i32 {
                    return None;
                }
                if collides(rect, used) {
                    return None;
                }
                Some(rect)
            };

            let try_place = |l1: &str, l2: Option<&str>, used: &[[i32; 4]]| -> Option<(i32, i32, [i32; 4], bool)> {
                let (rw, rh) = measure(l1, l2);
                let above_y = b.min_y - rh - 6;
                let below_y = b.max_y + 6;
                let right_x = b.max_x + 8;
                let left_x = b.min_x - rw - 8;
                // Candidate anchors prioritize keeping both lines completely clear of box edges
                let candidates = [
                    (label_anchor_x, if params.box_style == HudBoxStyle::Leader { label_anchor_y - if l2.is_some() { char_h + line_gap } else { 0 } } else { above_y }),
                    (b.min_x, above_y),
                    (b.min_x, below_y),
                    (b.max_x - rw, above_y),
                    (b.max_x - rw, below_y),
                    (right_x, b.min_y),
                    (left_x, b.min_y),
                    (right_x, b.cy - rh / 2),
                    (left_x, b.cy - rh / 2),
                    (b.min_x + 4, b.min_y + 6),
                ];
                for &(cx_raw, cy_raw) in &candidates {
                    if let Some(rect) = fits_and_clear(cx_raw, cy_raw, rw, rh, used) {
                        let cx = rect[0] + 2;
                        let cy = rect[1] + 2;
                        let far = (cx - b.min_x).abs() > rw + 24 || (cy - b.min_y).abs() > bh + rh + 24;
                        return Some((cx, cy, rect, far));
                    }
                }
                // Try vertically nudged slots above/below with a leader tick
                for step in 1..=6 {
                    let dy = step * (rh + 6);
                    for &(cx_raw, cy_raw) in &[
                        (b.min_x, above_y - dy),
                        (b.min_x, below_y + dy),
                        (right_x, b.min_y + dy),
                        (left_x, b.min_y + dy),
                    ] {
                        if let Some(rect) = fits_and_clear(cx_raw, cy_raw, rw, rh, used) {
                            let cx = rect[0] + 2;
                            let cy = rect[1] + 2;
                            return Some((cx, cy, rect, true));
                        }
                    }
                }
                None
            };

            let placed = if let Some((x, y, r, far)) = try_place(line1, line2, &occupied_labels) {
                Some((x, y, line2, r, far))
            } else if let Some((x, y, r, far)) = try_place(line1, None, &occupied_labels) {
                // Omit secondary telemetry row if 2-line box cannot fit without colliding
                Some((x, y, None, r, far))
            } else {
                // No non-colliding fitting slot exists: omit lower-priority label cleanly
                None
            };

            if let Some((lx, ly, chosen_line2, rect, draw_leader)) = placed {
                occupied_labels.push(rect);
                if draw_leader && params.show_boxes {
                    let anchor_tx = (lx + 6).clamp(b.min_x.min(lx), b.max_x.max(lx));
                    let anchor_ty = if ly > b.cy { ly - 2 } else { rect[3] };
                    draw_hud_line(rgba, w, h, b.cx, b.cy, anchor_tx, anchor_ty, box_col, op * 0.55);
                }

                draw_hud_text(rgba, w, h, lx, ly, line1, text_scale, box_col, op);
                if let Some(sub) = chosen_line2 {
                    draw_hud_text(
                        rgba,
                        w,
                        h,
                        lx,
                        ly + char_h + line_gap,
                        sub,
                        text_scale,
                        accent_col,
                        op * 0.88,
                    );
                }
            }
        }
    }
}
