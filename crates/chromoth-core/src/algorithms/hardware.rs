use rayon::prelude::*;

use crate::palette::luminance;
use crate::types::{AlgorithmConfig, AlgorithmId};

/// Authentic Sinclair ZX Spectrum 15-color palette:
/// Bank 0 (BRIGHT=0): normal saturation (0x00 / 0xCD)
/// Bank 1 (BRIGHT=1): full saturation (0x00 / 0xFF)
const ZX_NORMAL: [[f32; 3]; 8] = [
    [0.0, 0.0, 0.0],       // 0 Black
    [0.0, 0.0, 0.804],     // 1 Blue
    [0.804, 0.0, 0.0],     // 2 Red
    [0.804, 0.0, 0.804],   // 3 Magenta
    [0.0, 0.804, 0.0],     // 4 Green
    [0.0, 0.804, 0.804],   // 5 Cyan
    [0.804, 0.804, 0.0],   // 6 Yellow
    [0.804, 0.804, 0.804], // 7 White
];

const ZX_BRIGHT: [[f32; 3]; 8] = [
    [0.0, 0.0, 0.0], // 0 Black
    [0.0, 0.0, 1.0], // 1 Bright Blue
    [1.0, 0.0, 0.0], // 2 Bright Red
    [1.0, 0.0, 1.0], // 3 Bright Magenta
    [0.0, 1.0, 0.0], // 4 Bright Green
    [0.0, 1.0, 1.0], // 5 Bright Cyan
    [1.0, 1.0, 0.0], // 6 Bright Yellow
    [1.0, 1.0, 1.0], // 7 Bright White
];

/// Authentic Commodore 64 Pepto 16-color palette (normalized RGB).
const C64_PEPTO: [[f32; 3]; 16] = [
    [0.000, 0.000, 0.000], // 0  Black
    [1.000, 1.000, 1.000], // 1  White
    [0.408, 0.216, 0.169], // 2  Red
    [0.439, 0.643, 0.698], // 3  Cyan
    [0.435, 0.239, 0.525], // 4  Purple
    [0.345, 0.553, 0.263], // 5  Green
    [0.208, 0.157, 0.475], // 6  Blue
    [0.722, 0.780, 0.435], // 7  Yellow
    [0.435, 0.310, 0.145], // 8  Orange
    [0.263, 0.224, 0.000], // 9  Brown
    [0.604, 0.404, 0.349], // 10 Light Red
    [0.267, 0.267, 0.267], // 11 Dark Grey
    [0.424, 0.424, 0.424], // 12 Mid Grey
    [0.604, 0.824, 0.518], // 13 Light Green
    [0.424, 0.369, 0.710], // 14 Light Blue
    [0.584, 0.584, 0.584], // 15 Light Grey
];

/// Authentic original Game Boy DMG-01 4-shade olive LCD shades (darkest -> lightest).
const DMG_PALETTE: [[f32; 3]; 4] = [
    [15.0 / 255.0, 56.0 / 255.0, 15.0 / 255.0],   // 0 Darkest pixel
    [48.0 / 255.0, 98.0 / 255.0, 48.0 / 255.0],   // 1 Dark olive
    [139.0 / 255.0, 172.0 / 255.0, 15.0 / 255.0], // 2 Light olive
    [155.0 / 255.0, 188.0 / 255.0, 15.0 / 255.0], // 3 Reflective LCD backing
];

const BAYER_4X4: [[f32; 4]; 4] = [
    [0.0 / 16.0, 8.0 / 16.0, 2.0 / 16.0, 10.0 / 16.0],
    [12.0 / 16.0, 4.0 / 16.0, 14.0 / 16.0, 6.0 / 16.0],
    [3.0 / 16.0, 11.0 / 16.0, 1.0 / 16.0, 9.0 / 16.0],
    [15.0 / 16.0, 7.0 / 16.0, 13.0 / 16.0, 5.0 / 16.0],
];

pub fn run_hardware(
    pixels: &[[f32; 4]],
    width: u32,
    height: u32,
    cfg: &AlgorithmConfig,
) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    match cfg.id {
        AlgorithmId::ZxSpectrumClash => run_zx_spectrum_clash(pixels, w, h, cfg),
        AlgorithmId::C64Multicolor => run_c64_multicolor(pixels, w, h, cfg),
        AlgorithmId::GameBoyDmg => run_gameboy_dmg(pixels, w, h, cfg),
        AlgorithmId::Apple2Artifact => run_apple2_artifact(pixels, w, h, cfg),
        _ => run_zx_spectrum_clash(pixels, w, h, cfg),
    }
}

#[inline]
fn color_dist_sq(a: [f32; 3], b: [f32; 3]) -> f32 {
    // Weighted perceptual RGB distance (fast approximation to human sensitivity)
    let dr = a[0] - b[0];
    let dg = a[1] - b[1];
    let db = a[2] - b[2];
    2.2 * dr * dr + 4.3 * dg * dg + 1.5 * db * db
}

#[inline]
fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[inline]
fn bayer4(x: usize, y: usize) -> f32 {
    BAYER_4X4[y & 3][x & 3] - 0.5
}

/// 1. ZX Spectrum Attribute Clash:
/// 8x8 pixel attribute blocks restricted to 2 colors (Paper + Ink) from either the
/// normal or bright 8-color bank, with optional ordered Bayer dithering inside each cell.
fn run_zx_spectrum_clash(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let spread = cfg.pattern_spread.clamp(0.0, 1.0);
    let bias = cfg.threshold.clamp(-0.5, 0.5);
    // Optional clash emphasis: pushes blocks slightly further toward vivid bright bank
    let clash_push = cfg.glitch_amount.clamp(0.0, 1.0);

    let bx_count = w.div_ceil(8);
    let by_count = h.div_ceil(8);

    // Solve each 8x8 attribute cell in parallel
    let blocks: Vec<([f32; 3], [f32; 3])> = (0..(bx_count * by_count))
        .into_par_iter()
        .map(|bi| {
            let bx = (bi % bx_count) * 8;
            let by = (bi / bx_count) * 8;
            let x_end = (bx + 8).min(w);
            let y_end = (by + 8).min(h);

            let mut cell = [[0.0f32; 3]; 64];
            let mut n = 0usize;
            let mut max_c = 0.0f32;
            for y in by..y_end {
                for x in bx..x_end {
                    let p = pixels[y * w + x];
                    let r = (p[0] + bias * 0.35).clamp(0.0, 1.0);
                    let g = (p[1] + bias * 0.35).clamp(0.0, 1.0);
                    let b = (p[2] + bias * 0.35).clamp(0.0, 1.0);
                    max_c = max_c.max(r).max(g).max(b);
                    cell[n] = [r, g, b];
                    n += 1;
                }
            }

            // Preserve pure-black void cells cleanly with zero gray lift
            if max_c < 0.015 {
                return ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]);
            }

            let mut best_err = f32::MAX;
            let mut best_pair = (ZX_NORMAL[0], ZX_NORMAL[7]);

            for (bank_idx, bank) in [&ZX_NORMAL, &ZX_BRIGHT].iter().enumerate() {
                // Slight preference for bright bank when clash_push is elevated
                let bank_mult = if bank_idx == 1 {
                    1.0 - clash_push * 0.14
                } else {
                    1.0
                };

                for i in 0..8 {
                    let c0 = bank[i];
                    for j in i..8 {
                        let c1 = bank[j];
                        let dr = c1[0] - c0[0];
                        let dg = c1[1] - c0[1];
                        let db = c1[2] - c0[2];
                        let seg_len_sq = dr * dr + dg * dg + db * db;

                        let mut err = 0.0f32;
                        if seg_len_sq < 1e-6 {
                            for &px in &cell[..n] {
                                err += color_dist_sq(px, c0);
                            }
                        } else {
                            // Evaluate both direct nearest and dither-segment projection error
                            let dither_w = spread * 0.65;
                            for &px in &cell[..n] {
                                let d0 = color_dist_sq(px, c0);
                                let d1 = color_dist_sq(px, c1);
                                let hard_err = d0.min(d1);
                                if dither_w > 0.01 {
                                    let t = (((px[0] - c0[0]) * dr
                                        + (px[1] - c0[1]) * dg
                                        + (px[2] - c0[2]) * db)
                                        / seg_len_sq)
                                        .clamp(0.0, 1.0);
                                    let proj = [c0[0] + dr * t, c0[1] + dg * t, c0[2] + db * t];
                                    let soft_err = color_dist_sq(px, proj);
                                    err += hard_err * (1.0 - dither_w) + soft_err * dither_w;
                                } else {
                                    err += hard_err;
                                }
                            }
                        }

                        err *= bank_mult;
                        if err < best_err {
                            best_err = err;
                            best_pair = (c0, c1);
                        }
                    }
                }
            }

            best_pair
        })
        .collect();

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let by = y / 8;
            for x in 0..w {
                let bx = x / 8;
                let (c0, c1) = blocks[by * bx_count + bx];
                let p = pixels[y * w + x];
                let px = [
                    (p[0] + bias * 0.35).clamp(0.0, 1.0),
                    (p[1] + bias * 0.35).clamp(0.0, 1.0),
                    (p[2] + bias * 0.35).clamp(0.0, 1.0),
                ];

                let dr = c1[0] - c0[0];
                let dg = c1[1] - c0[1];
                let db = c1[2] - c0[2];
                let seg_len_sq = dr * dr + dg * dg + db * db;

                let chosen = if seg_len_sq < 1e-6 {
                    c0
                } else {
                    let t = (((px[0] - c0[0]) * dr
                        + (px[1] - c0[1]) * dg
                        + (px[2] - c0[2]) * db)
                        / seg_len_sq)
                        .clamp(0.0, 1.0);
                    let thresh = 0.5 + bayer4(x, y) * spread * 0.92;
                    if t >= thresh {
                        c1
                    } else {
                        c0
                    }
                };

                let di = x * 4;
                row[di] = to_u8(chosen[0]);
                row[di + 1] = to_u8(chosen[1]);
                row[di + 2] = to_u8(chosen[2]);
                row[di + 3] = to_u8(p[3]);
            }
        });

    out
}

#[inline]
fn nearest_c64_index(rgb: [f32; 3]) -> usize {
    let mut best_i = 0;
    let mut best_d = f32::MAX;
    for (i, &c) in C64_PEPTO.iter().enumerate() {
        let d = color_dist_sq(rgb, c);
        if d < best_d {
            best_d = d;
            best_i = i;
        }
    }
    best_i
}

/// 2. Commodore 64 Multicolor Mode:
/// Authentic double-wide 2:1 pixels in 4x8 character cells (8x8 virtual pixels),
/// 16-color Pepto palette with 1 global background color + 3 local colors per cell.
fn run_c64_multicolor(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let spread = cfg.pattern_spread.clamp(0.0, 1.0);
    let bias = cfg.threshold.clamp(-0.5, 0.5);

    // Pick global background color (most frequent nearest Pepto color across canvas)
    let mut hist = [0u32; 16];
    let step = ((w * h) / 4096).max(1);
    for idx in (0..(w * h)).step_by(step) {
        let p = pixels[idx];
        let c = [
            (p[0] + bias * 0.3).clamp(0.0, 1.0),
            (p[1] + bias * 0.3).clamp(0.0, 1.0),
            (p[2] + bias * 0.3).clamp(0.0, 1.0),
        ];
        hist[nearest_c64_index(c)] += 1;
    }
    let global_bg = hist
        .iter()
        .enumerate()
        .max_by_key(|&(_, count)| count)
        .map(|(idx, _)| idx)
        .unwrap_or(0);

    // 4 double-wide pixels = 8 virtual pixels wide; 8 rows tall
    let bx_count = w.div_ceil(8);
    let by_count = h.div_ceil(8);

    // For each 4x8 multicolor cell, pick up to 3 local Pepto colors alongside global_bg
    let cell_palettes: Vec<[usize; 4]> = (0..(bx_count * by_count))
        .into_par_iter()
        .map(|bi| {
            let bx = (bi % bx_count) * 8;
            let by = (bi / bx_count) * 8;
            let y_end = (by + 8).min(h);

            let mut wide_px = [[0.0f32; 3]; 32];
            let mut n = 0usize;
            for y in by..y_end {
                for cx in 0..4 {
                    let x0 = bx + cx * 2;
                    if x0 >= w {
                        break;
                    }
                    let x1 = (x0 + 1).min(w - 1);
                    let p0 = pixels[y * w + x0];
                    let p1 = pixels[y * w + x1];
                    wide_px[n] = [
                        ((p0[0] + p1[0]) * 0.5 + bias * 0.3).clamp(0.0, 1.0),
                        ((p0[1] + p1[1]) * 0.5 + bias * 0.3).clamp(0.0, 1.0),
                        ((p0[2] + p1[2]) * 0.5 + bias * 0.3).clamp(0.0, 1.0),
                    ];
                    n += 1;
                }
            }

            // Greedy farthest-error selection of 3 local colors (minimizing cell quantization MSE)
            let mut chosen = [global_bg; 4];
            let mut min_dist = [0.0f32; 32];
            for k in 0..n {
                min_dist[k] = color_dist_sq(wide_px[k], C64_PEPTO[global_bg]);
            }

            for slot in 1..4 {
                let mut best_c = global_bg;
                let mut best_total = f32::MAX;
                for ci in 0..16 {
                    if chosen[..slot].contains(&ci) {
                        continue;
                    }
                    let cand = C64_PEPTO[ci];
                    let mut total = 0.0f32;
                    for k in 0..n {
                        let d = color_dist_sq(wide_px[k], cand);
                        total += d.min(min_dist[k]);
                    }
                    if total < best_total {
                        best_total = total;
                        best_c = ci;
                    }
                }
                chosen[slot] = best_c;
                let cand = C64_PEPTO[best_c];
                for k in 0..n {
                    min_dist[k] = min_dist[k].min(color_dist_sq(wide_px[k], cand));
                }
            }

            chosen
        })
        .collect();

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let by = y / 8;
            let mut x = 0;
            while x < w {
                let bx = x / 8;
                let pal = cell_palettes[by * bx_count + bx];
                let x1 = (x + 1).min(w - 1);
                let p0 = pixels[y * w + x];
                let p1 = pixels[y * w + x1];

                // Double-wide pixel color + subtle Bayer dither perturbation
                let dither = bayer4(x / 2, y) * spread * 0.16;
                let avg = [
                    ((p0[0] + p1[0]) * 0.5 + bias * 0.3 + dither).clamp(0.0, 1.0),
                    ((p0[1] + p1[1]) * 0.5 + bias * 0.3 + dither).clamp(0.0, 1.0),
                    ((p0[2] + p1[2]) * 0.5 + bias * 0.3 + dither).clamp(0.0, 1.0),
                ];

                let mut best_col = C64_PEPTO[pal[0]];
                let mut best_d = f32::MAX;
                for &ci in &pal {
                    let c = C64_PEPTO[ci];
                    let d = color_dist_sq(avg, c);
                    if d < best_d {
                        best_d = d;
                        best_col = c;
                    }
                }

                let r = to_u8(best_col[0]);
                let g = to_u8(best_col[1]);
                let b = to_u8(best_col[2]);

                let di0 = x * 4;
                row[di0] = r;
                row[di0 + 1] = g;
                row[di0 + 2] = b;
                row[di0 + 3] = to_u8(p0[3]);

                if x + 1 < w {
                    let di1 = (x + 1) * 4;
                    row[di1] = r;
                    row[di1 + 1] = g;
                    row[di1 + 2] = b;
                    row[di1 + 3] = to_u8(p1[3]);
                }

                x += 2;
            }
        });

    out
}

/// 3. Game Boy DMG-01 Reflective Dot-Matrix LCD:
/// Authentic 4-shade olive-green palette with physical subpixel matrix grid gap
/// and subtle diagonal drop-shadow cast onto the reflective LCD backing.
fn run_gameboy_dmg(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let cell = (cfg.cell_size.round() as usize).clamp(1, 16);
    let spread = cfg.pattern_spread.clamp(0.0, 1.0);
    let bias = cfg.threshold.clamp(-0.5, 0.5);
    let lcd_depth = cfg.glitch_amount.clamp(0.0, 1.0);

    let cols = w.div_ceil(cell);
    let rows = h.div_ceil(cell);

    // Compute 4-level shade index (0 = darkest ink .. 3 = lightest backing) per LCD dot
    let shades: Vec<u8> = (0..(cols * rows))
        .into_par_iter()
        .map(|idx| {
            let cx = idx % cols;
            let cy = idx / cols;
            let x0 = cx * cell;
            let y0 = cy * cell;
            let x1 = (x0 + cell).min(w);
            let y1 = (y0 + cell).min(h);

            let mut lum_sum = 0.0f32;
            let mut count = 0.0f32;
            for y in y0..y1 {
                for x in x0..x1 {
                    let p = pixels[y * w + x];
                    lum_sum += luminance(p[0], p[1], p[2]);
                    count += 1.0;
                }
            }
            let lum = (lum_sum / count.max(1.0) + bias * 0.5).clamp(0.0, 1.0);
            let dithered = (lum + bayer4(cx, cy) * spread * 0.28).clamp(0.0, 1.0);
            (dithered * 3.0).round().clamp(0.0, 3.0) as u8
        })
        .collect();

    // Subtle olive grid gap color (reflective polarizer seam between LCD cells)
    let gap_col = [166.0 / 255.0, 198.0 / 255.0, 34.0 / 255.0];
    let grid_strength = if cell >= 3 { 0.36 + lcd_depth * 0.34 } else { 0.0 };
    let shadow_strength = if cell >= 3 { 0.14 + lcd_depth * 0.22 } else { 0.0 };

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let cy = y / cell;
            let ly = y % cell;
            for x in 0..w {
                let cx = x / cell;
                let lx = x % cell;
                let shade = shades[cy * cols + cx];
                let mut col = DMG_PALETTE[shade as usize];

                if cell >= 3 {
                    let is_gap = lx == cell - 1 || ly == cell - 1;
                    if is_gap {
                        // Physical inter-dot polarizer gap
                        col[0] = col[0] * (1.0 - grid_strength) + gap_col[0] * grid_strength;
                        col[1] = col[1] * (1.0 - grid_strength) + gap_col[1] * grid_strength;
                        col[2] = col[2] * (1.0 - grid_strength) + gap_col[2] * grid_strength;
                    } else if lx == 0 || ly == 0 {
                        // Subtle drop-shadow cast from the upper-left active crystal cell
                        let src_cx = if lx == 0 && cx > 0 { cx - 1 } else { cx };
                        let src_cy = if ly == 0 && cy > 0 { cy - 1 } else { cy };
                        let caster = shades[src_cy * cols + src_cx];
                        if caster < shade {
                            let cast_amt = ((shade - caster) as f32 / 3.0) * shadow_strength;
                            col[0] *= 1.0 - cast_amt * 0.55;
                            col[1] *= 1.0 - cast_amt * 0.55;
                            col[2] *= 1.0 - cast_amt * 0.55;
                        }
                    }
                }

                let di = x * 4;
                row[di] = to_u8(col[0]);
                row[di + 1] = to_u8(col[1]);
                row[di + 2] = to_u8(col[2]);
                row[di + 3] = to_u8(pixels[y * w + x][3]);
            }
        });

    out
}

/// 4. Apple II Hi-Res NTSC Artifact Chroma:
/// Encodes each 7-pixel byte group into a 1-bit monochrome scanline + palette-group bit (bit 7),
/// then demodulates adjacent bit patterns into authentic Violet/Green (group 0) and
/// Blue/Orange (group 1) NTSC artifact fringes while keeping empty 0-runs pure black.
fn run_apple2_artifact(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let spread = cfg.pattern_spread.clamp(0.0, 1.0);
    let bias = cfg.threshold.clamp(-0.5, 0.5);
    let artifact_bleed = cfg.glitch_amount.clamp(0.0, 1.0);

    // Authentic Apple II NTSC artifact chroma colors
    const BLACK: [f32; 3] = [0.0, 0.0, 0.0];
    const WHITE: [f32; 3] = [0.97, 0.98, 0.96];
    const VIOLET: [f32; 3] = [0.80, 0.24, 1.00]; // Group 0, even bit
    const GREEN: [f32; 3] = [0.16, 0.88, 0.24]; // Group 0, odd bit
    const BLUE: [f32; 3] = [0.14, 0.66, 1.00]; // Group 1, even bit
    const ORANGE: [f32; 3] = [1.00, 0.44, 0.08]; // Group 1, odd bit

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let src_row = &pixels[y * w..(y + 1) * w];
            let groups = w.div_ceil(7);
            let mut group_high = vec![false; groups];
            let mut bits = vec![0u8; w];

            // Step 1: Choose palette-group bit (bit 7) per 7-pixel Apple II Hi-Res byte
            for g in 0..groups {
                let x0 = g * 7;
                let x1 = (x0 + 7).min(w);
                let mut score_g0 = 0.0f32;
                let mut score_g1 = 0.0f32;
                for x in x0..x1 {
                    let p = src_row[x];
                    let rgb = [p[0], p[1], p[2]];
                    let lum = luminance(p[0], p[1], p[2]);
                    let sat = p[0].max(p[1]).max(p[2]) - p[0].min(p[1]).min(p[2]);
                    if lum > 0.04 && sat > 0.08 {
                        let d_g0 = color_dist_sq(rgb, VIOLET).min(color_dist_sq(rgb, GREEN));
                        let d_g1 = color_dist_sq(rgb, BLUE).min(color_dist_sq(rgb, ORANGE));
                        score_g0 += d_g0;
                        score_g1 += d_g1;
                    }
                }
                group_high[g] = score_g1 < score_g0;
            }

            // Step 2: Chroma-guided 1-bit Hi-Res encoding with ordered dithering
            for x in 0..w {
                let p = src_row[x];
                let lum = (luminance(p[0], p[1], p[2]) + bias * 0.45).clamp(0.0, 1.0);
                // Keep pure black voids cleanly 0
                if lum < 0.025 {
                    bits[x] = 0;
                    continue;
                }

                let hi = group_high[x / 7];
                let even_col = if hi { BLUE } else { VIOLET };
                let odd_col = if hi { ORANGE } else { GREEN };
                let rgb = [p[0], p[1], p[2]];

                // Chroma phase affinity: strongly purple/blue pixels favor even bits;
                // strongly green/orange pixels favor odd bits.
                let sat = (p[0].max(p[1]).max(p[2]) - p[0].min(p[1]).min(p[2])).clamp(0.0, 1.0);
                let d_even = color_dist_sq(rgb, even_col);
                let d_odd = color_dist_sq(rgb, odd_col);
                let want_even = d_even < d_odd;
                let is_even = (x & 1) == 0;

                let phase_boost = if sat > 0.14 && lum < 0.82 {
                    if want_even == is_even {
                        sat * 0.42
                    } else {
                        -sat * 0.42
                    }
                } else {
                    0.0
                };

                let thresh = 0.5 + bayer4(x, y) * spread * 0.65;
                bits[x] = if lum + phase_boost >= thresh { 1 } else { 0 };
            }

            // Step 3: Horizontal NTSC 1-bit artifact demodulation
            let mut decoded = vec![BLACK; w];
            for x in 0..w {
                let b_prev = if x > 0 { bits[x - 1] } else { 0 };
                let b_cur = bits[x];
                let b_next = if x + 1 < w { bits[x + 1] } else { 0 };
                let hi = group_high[x / 7];
                let even_col = if hi { BLUE } else { VIOLET };
                let odd_col = if hi { ORANGE } else { GREEN };

                let col = if b_cur == 1 && (b_prev == 1 || b_next == 1) {
                    // Two adjacent lit bits produce crisp NTSC white
                    WHITE
                } else if b_cur == 1 {
                    // Isolated lit bit generates NTSC artifact chroma by phase parity
                    if (x & 1) == 0 {
                        even_col
                    } else {
                        odd_col
                    }
                } else if b_prev == 1 && b_next == 1 {
                    // Alternating 1-0-1 carrier fills the unlit center with the same chroma!
                    if (x & 1) == 0 {
                        odd_col
                    } else {
                        even_col
                    }
                } else {
                    BLACK
                };
                decoded[x] = col;
            }

            // Optional horizontal artifact chroma fringe bleed (authentic composite CRT smear)
            let bleed = artifact_bleed * 0.38;
            for x in 0..w {
                let c = decoded[x];
                let mut r = c[0];
                let mut g = c[1];
                let mut b = c[2];
                if bleed > 0.01 && (r > 0.0 || g > 0.0 || b > 0.0) {
                    let prev = if x > 0 { decoded[x - 1] } else { BLACK };
                    let next = if x + 1 < w { decoded[x + 1] } else { BLACK };
                    r = (r * (1.0 - bleed) + (prev[0] + next[0]) * 0.5 * bleed).clamp(0.0, 1.0);
                    g = (g * (1.0 - bleed) + (prev[1] + next[1]) * 0.5 * bleed).clamp(0.0, 1.0);
                    b = (b * (1.0 - bleed) + (prev[2] + next[2]) * 0.5 * bleed).clamp(0.0, 1.0);
                }

                let di = x * 4;
                row[di] = to_u8(r);
                row[di + 1] = to_u8(g);
                row[di + 2] = to_u8(b);
                row[di + 3] = to_u8(src_row[x][3]);
            }
        });

    out
}
