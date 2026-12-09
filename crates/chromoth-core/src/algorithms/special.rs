use rayon::prelude::*;

use crate::palette::{luminance, PaletteSampler};
use crate::types::{AlgorithmConfig, AlgorithmId};

pub fn run_special(
    pixels: &[[f32; 4]],
    width: u32,
    height: u32,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    match cfg.id {
        AlgorithmId::CmykHalftone => run_cmyk_halftone(pixels, w, h, cfg, sampler),
        AlgorithmId::MonoHalftoneCircle => run_rotated_halftone(pixels, w, h, cfg, sampler, HalftoneShape::Circle),
        AlgorithmId::HalftoneEllipse => run_rotated_halftone(pixels, w, h, cfg, sampler, HalftoneShape::Ellipse),
        AlgorithmId::HalftoneLineScreen => run_rotated_halftone(pixels, w, h, cfg, sampler, HalftoneShape::Line),
        AlgorithmId::HalftoneSquare => run_rotated_halftone(pixels, w, h, cfg, sampler, HalftoneShape::Square),
        AlgorithmId::ConcentricRings => run_concentric_rings(pixels, w, h, cfg, sampler),
        AlgorithmId::SpiralHalftone => run_spiral_halftone(pixels, w, h, cfg, sampler),
        AlgorithmId::ContourEdgeDither => run_contour_edge_dither(pixels, w, h, cfg, sampler),
        AlgorithmId::CrtPhosphorMask => run_crt_mask(pixels, w, h, cfg, sampler, false),
        AlgorithmId::CrtShadowMask => run_crt_mask(pixels, w, h, cfg, sampler, true),
        AlgorithmId::WoodcutEngraving => run_woodcut(pixels, w, h, cfg, sampler),
        AlgorithmId::MezzotintGrain => run_mezzotint(pixels, w, h, cfg, sampler),
        AlgorithmId::RisoDuotone => run_riso_duotone(pixels, w, h, cfg, sampler),
        AlgorithmId::VoronoiMosaic => run_voronoi_mosaic(pixels, w, h, cfg, sampler),
        AlgorithmId::ReactionStripes => run_reaction_stripes(pixels, w, h, cfg, sampler),
        AlgorithmId::OpticalMoire => run_optical_moire(pixels, w, h, cfg, sampler),
        AlgorithmId::LissajousWeave => run_lissajous_weave(pixels, w, h, cfg, sampler),
        AlgorithmId::XeroxGrain => run_xerox_grain(pixels, w, h, cfg, sampler),
        _ => run_cmyk_halftone(pixels, w, h, cfg, sampler),
    }
}

#[derive(Clone, Copy)]
enum HalftoneShape {
    Circle,
    Ellipse,
    Line,
    Square,
}

#[inline]
fn screen_dot_hit(x: f32, y: f32, period: f32, angle_deg: f32, ink: f32) -> bool {
    let rad = angle_deg.to_radians();
    let (s, c) = rad.sin_cos();
    let rx = (x * c - y * s) / period;
    let ry = (x * s + y * c) / period;
    let u = rx.rem_euclid(1.0) - 0.5;
    let v = ry.rem_euclid(1.0) - 0.5;
    let dist = (u * u + v * v).sqrt();
    // Area-accurate radius: max radius ~0.707 covers full square cell
    let radius = ink.clamp(0.0, 1.0).sqrt() * 0.68;
    dist <= radius
}

/// 1. CMYK Halftone (v6.0 headline feature):
/// True 4-plate subtractive print rosette (C=15°, M=75°, Y=0°, K=45° + user angle offset)
/// rendered with realistic print ink overprinting on warm paper white.
fn run_cmyk_halftone(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let period = cfg.cell_size.clamp(2.0, 32.0);
    let angle_off = cfg.angle;
    let bias = cfg.threshold.clamp(-0.5, 0.5);
    let spread = cfg.pattern_spread.clamp(0.2, 1.0);

    // Authentic print inks (slightly richer than pure digital RGB primaries)
    const PAPER: [f32; 3] = [0.975, 0.965, 0.945];
    const INK_C: [f32; 3] = [0.06, 0.68, 0.93];
    const INK_M: [f32; 3] = [0.91, 0.12, 0.55];
    const INK_Y: [f32; 3] = [0.99, 0.89, 0.08];
    const INK_K: [f32; 3] = [0.10, 0.10, 0.12];

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let src_row = y * w;
            let yf = y as f32;
            for x in 0..w {
                let p = pixels[src_row + x];
                let xf = x as f32;

                let r = p[0].clamp(0.0, 1.0);
                let g = p[1].clamp(0.0, 1.0);
                let b = p[2].clamp(0.0, 1.0);

                // RGB -> CMYK with clean under-color removal (GCR)
                let k_raw = 1.0 - r.max(g).max(b);
                let k = (k_raw * 0.85 - bias * 0.5).clamp(0.0, 1.0);
                let denom = (1.0 - k_raw).max(1e-4);
                let c_val = (((1.0 - r - k_raw) / denom) * spread - bias * 0.3).clamp(0.0, 1.0);
                let m_val = (((1.0 - g - k_raw) / denom) * spread - bias * 0.3).clamp(0.0, 1.0);
                let y_val = (((1.0 - b - k_raw) / denom) * spread - bias * 0.3).clamp(0.0, 1.0);

                let hit_c = screen_dot_hit(xf, yf, period, 15.0 + angle_off, c_val);
                let hit_m = screen_dot_hit(xf, yf, period, 75.0 + angle_off, m_val);
                let hit_y = screen_dot_hit(xf, yf, period, 0.0 + angle_off, y_val);
                let hit_k = screen_dot_hit(xf, yf, period, 45.0 + angle_off, k);

                // Subtractive overprint multiply on paper stock
                let mut col = PAPER;
                if hit_c {
                    col[0] *= INK_C[0];
                    col[1] *= INK_C[1];
                    col[2] *= INK_C[2];
                }
                if hit_m {
                    col[0] *= INK_M[0];
                    col[1] *= INK_M[1];
                    col[2] *= INK_M[2];
                }
                if hit_y {
                    col[0] *= INK_Y[0];
                    col[1] *= INK_Y[1];
                    col[2] *= INK_Y[2];
                }
                if hit_k {
                    col[0] *= INK_K[0];
                    col[1] *= INK_K[1];
                    col[2] *= INK_K[2];
                }

                let di = x * 4;
                row[di] = (col[0].clamp(0.0, 1.0) * 255.0).round() as u8;
                row[di + 1] = (col[1].clamp(0.0, 1.0) * 255.0).round() as u8;
                row[di + 2] = (col[2].clamp(0.0, 1.0) * 255.0).round() as u8;
                row[di + 3] = sampler.alpha_u8(p[3]);
            }
        });
    out
}

/// 2–5. Rotated Print Halftone Screens (Circle, Ellipse, Line, Square).
fn run_rotated_halftone(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
    shape: HalftoneShape,
) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let period = cfg.cell_size.clamp(2.0, 32.0);
    let rad = cfg.angle.to_radians();
    let (sin_a, cos_a) = rad.sin_cos();
    let bias = cfg.threshold.clamp(-0.5, 0.5);
    let step_amp = cfg.pattern_spread.clamp(0.0, 1.0) / (sampler.depth.saturating_sub(1).max(1) as f32);

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let src_row = y * w;
            let yf = y as f32;
            for x in 0..w {
                let p = pixels[src_row + x];
                let xf = x as f32;
                let rx = (xf * cos_a - yf * sin_a) / period;
                let ry = (xf * sin_a + yf * cos_a) / period;
                let u = rx.rem_euclid(1.0) - 0.5;
                let v = ry.rem_euclid(1.0) - 0.5;

                let metric = match shape {
                    HalftoneShape::Circle => (u * u + v * v).sqrt() * std::f32::consts::SQRT_2,
                    HalftoneShape::Ellipse => ((u * u * 1.65) + (v * v * 0.72)).sqrt() * 1.32,
                    HalftoneShape::Line => {
                        // Shape-bent anti-aliased engraving line screen (MIT inspired)
                        let bend = cfg.glitch_amount.clamp(0.0, 1.0);
                        let lum = 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2];
                        let bent_ry = ry + bend * 0.55 * (lum - 0.5) * (rx * 0.35).cos();
                        let v_b = bent_ry.rem_euclid(1.0) - 0.5;
                        // Smooth anti-aliased copperplate stroke envelope
                        let wave = 0.5 - 0.5 * (v_b * std::f32::consts::TAU).cos();
                        let aa_w = (1.0 / period).clamp(0.04, 0.35);
                        let linear_m = (v_b.abs() * 2.0).clamp(0.0, 1.0);
                        linear_m * (1.0 - aa_w) + wave * aa_w
                    }
                    HalftoneShape::Square => u.abs().max(v.abs()) * 2.0,
                };
                let t = metric.clamp(0.0, 1.0) - 0.5;
                let (chosen, _) = sampler.quantize([p[0], p[1], p[2]], bias + t * step_amp);
                let di = x * 4;
                row[di] = chosen[0];
                row[di + 1] = chosen[1];
                row[di + 2] = chosen[2];
                row[di + 3] = sampler.alpha_u8(p[3]);
            }
        });
    out
}

/// 6. Concentric Rings Halftone:
/// Bullseye radial engraving screen expanding from the image center.
fn run_concentric_rings(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let period = cfg.cell_size.clamp(2.0, 32.0);
    let bias = cfg.threshold.clamp(-0.5, 0.5);
    let step_amp = cfg.pattern_spread.clamp(0.0, 1.0) / (sampler.depth.saturating_sub(1).max(1) as f32);
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let src_row = y * w;
            let dy = y as f32 - cy;
            for x in 0..w {
                let p = pixels[src_row + x];
                let dx = x as f32 - cx;
                let r = (dx * dx + dy * dy).sqrt();
                let ring = ((r / period).rem_euclid(1.0) - 0.5).abs() * 2.0;
                let t = ring - 0.5;
                let (chosen, _) = sampler.quantize([p[0], p[1], p[2]], bias + t * step_amp);
                let di = x * 4;
                row[di] = chosen[0];
                row[di + 1] = chosen[1];
                row[di + 2] = chosen[2];
                row[di + 3] = sampler.alpha_u8(p[3]);
            }
        });
    out
}

/// 7. Spiral Halftone:
/// Continuous Archimedean spiral engraving whose line weight swells with darkness.
fn run_spiral_halftone(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let period = cfg.cell_size.clamp(2.0, 32.0);
    let arms = cfg.glitch_frequency.clamp(0.5, 8.0).round().max(1.0);
    let bias = cfg.threshold.clamp(-0.5, 0.5);
    let step_amp = cfg.pattern_spread.clamp(0.0, 1.0) / (sampler.depth.saturating_sub(1).max(1) as f32);
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let src_row = y * w;
            let dy = y as f32 - cy;
            for x in 0..w {
                let p = pixels[src_row + x];
                let dx = x as f32 - cx;
                let r = (dx * dx + dy * dy).sqrt();
                let theta = dy.atan2(dx) / std::f32::consts::TAU; // -0.5..0.5
                let spiral = ((r / period + theta * arms).rem_euclid(1.0) - 0.5).abs() * 2.0;
                let t = spiral - 0.5;
                let (chosen, _) = sampler.quantize([p[0], p[1], p[2]], bias + t * step_amp);
                let di = x * 4;
                row[di] = chosen[0];
                row[di + 1] = chosen[1];
                row[di + 2] = chosen[2];
                row[di + 3] = sampler.alpha_u8(p[3]);
            }
        });
    out
}

/// 8. Contour Edge Dither:
/// Sobel edge-enhanced error diffusion that draws crisp ink outlines while dithering interiors.
fn run_contour_edge_dither(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let lums: Vec<f32> = pixels.iter().map(|p| luminance(p[0], p[1], p[2])).collect();
    let lums_ref = lums.as_slice();
    let edge_weight = 0.35 + cfg.glitch_amount.clamp(0.0, 1.0) * 1.4;

    let mut work: Vec<[f32; 3]> = (0..h)
        .into_par_iter()
        .flat_map_iter(|y| {
            let y0 = y.saturating_sub(1);
            let y2 = (y + 1).min(h - 1);
            (0..w).map(move |x| {
                let x0 = x.saturating_sub(1);
                let x2 = (x + 1).min(w - 1);
                let gx = -lums_ref[y0 * w + x0] + lums_ref[y0 * w + x2]
                    - 2.0 * lums_ref[y * w + x0]
                    + 2.0 * lums_ref[y * w + x2]
                    - lums_ref[y2 * w + x0]
                    + lums_ref[y2 * w + x2];
                let gy = -lums_ref[y0 * w + x0] - 2.0 * lums_ref[y0 * w + x] - lums_ref[y0 * w + x2]
                    + lums_ref[y2 * w + x0]
                    + 2.0 * lums_ref[y2 * w + x]
                    + lums_ref[y2 * w + x2];
                let edge = (gx * gx + gy * gy).sqrt().clamp(0.0, 1.0) * edge_weight;
                let p = pixels[y * w + x];
                [
                    (p[0] - edge).clamp(0.0, 1.0),
                    (p[1] - edge).clamp(0.0, 1.0),
                    (p[2] - edge).clamp(0.0, 1.0),
                ]
            })
        })
        .collect();

    let mut out = vec![0u8; w * h * 4];
    let strength = cfg.diffusion_strength.clamp(0.0, 2.0);
    let bias = cfg.threshold.clamp(-0.5, 0.5);

    for y in 0..h {
        let rev = cfg.serpentine && (y % 2 == 1);
        let dir: i32 = if rev { -1 } else { 1 };
        for step in 0..w {
            let x = if rev { w - 1 - step } else { step };
            let idx = y * w + x;
            let (chosen, err) = sampler.quantize(work[idx], bias);
            let oi = idx * 4;
            out[oi] = chosen[0];
            out[oi + 1] = chosen[1];
            out[oi + 2] = chosen[2];
            out[oi + 3] = sampler.alpha_u8(pixels[idx][3]);

            for (dx, dy, wt) in [(1, 0, 7.0 / 16.0), (-1, 1, 3.0 / 16.0), (0, 1, 5.0 / 16.0), (1, 1, 1.0 / 16.0)] {
                let nx = x as i32 + dx * dir;
                let ny = y as i32 + dy;
                if nx >= 0 && nx < w as i32 && ny >= 0 && ny < h as i32 {
                    let ni = (ny as usize) * w + (nx as usize);
                    work[ni][0] = (work[ni][0] + err[0] * wt * strength).clamp(-0.4, 1.4);
                    work[ni][1] = (work[ni][1] + err[1] * wt * strength).clamp(-0.4, 1.4);
                    work[ni][2] = (work[ni][2] + err[2] * wt * strength).clamp(-0.4, 1.4);
                }
            }
        }
    }
    out
}

/// 9 & 10. CRT Phosphor Aperture Grille / Staggered Shadow Mask:
/// Authentic RGB subpixel phosphor triads with subtle scanline darkening.
fn run_crt_mask(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
    shadow_mask: bool,
) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let cell = cfg.cell_size.clamp(2.0, 24.0).round() as usize;
    let mask_depth = 0.35 + cfg.glitch_amount.clamp(0.0, 1.0) * 0.62;
    let bias = cfg.threshold.clamp(-0.5, 0.5);

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let src_row = y * w;
            let row_in_cell = y % cell;
            let scan_atten = if row_in_cell == cell - 1 && cell >= 3 {
                1.0 - mask_depth * 0.72
            } else {
                1.0
            };
            let stagger = if shadow_mask && ((y / cell) % 2 == 1) {
                cell / 2
            } else {
                0
            };

            for x in 0..w {
                let p = pixels[src_row + x];
                let triad = if cell < 3 {
                    (x + stagger) % 3
                } else {
                    ((x + stagger) * 3 / cell) % 3
                };

                // Boost active phosphor channel, attenuate inactive channels
                let base_r = (p[0] + bias).clamp(0.0, 1.0);
                let base_g = (p[1] + bias).clamp(0.0, 1.0);
                let base_b = (p[2] + bias).clamp(0.0, 1.0);

                let atten = 1.0 - mask_depth;
                let boost = 1.0 + mask_depth * 0.45;
                let (r, g, b) = match triad {
                    0 => (base_r * boost, base_g * atten, base_b * atten),
                    1 => (base_r * atten, base_g * boost, base_b * atten),
                    _ => (base_r * atten, base_g * atten, base_b * boost),
                };

                let di = x * 4;
                row[di] = ((r * scan_atten).clamp(0.0, 1.0) * 255.0).round() as u8;
                row[di + 1] = ((g * scan_atten).clamp(0.0, 1.0) * 255.0).round() as u8;
                row[di + 2] = ((b * scan_atten).clamp(0.0, 1.0) * 255.0).round() as u8;
                row[di + 3] = sampler.alpha_u8(p[3]);
            }
        });
    out
}

/// 11. Woodcut Engraving:
/// Multi-angle hand-carved relief grooves that bend organically with image luminance.
fn run_woodcut(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let period = cfg.cell_size.clamp(2.0, 28.0);
    let rad = cfg.angle.to_radians();
    let (sin_a, cos_a) = rad.sin_cos();
    let carve = cfg.glitch_amount.clamp(0.0, 1.0);
    let bias = cfg.threshold.clamp(-0.5, 0.5);
    let step_amp = cfg.pattern_spread.clamp(0.0, 1.0) / (sampler.depth.saturating_sub(1).max(1) as f32);

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let src_row = y * w;
            let yf = y as f32;
            for x in 0..w {
                let p = pixels[src_row + x];
                let xf = x as f32;
                let lum = luminance(p[0], p[1], p[2]);
                let u = xf * cos_a - yf * sin_a;
                let v = xf * sin_a + yf * cos_a;

                // Subtle organic hand-cut wobble along the chisel direction
                let wobble = (u * 0.05).sin() * 1.4 * carve + (lum - 0.5) * 2.2 * carve;
                let groove1 = (((v + wobble) / period).rem_euclid(1.0) - 0.5).abs() * 2.0;
                // Secondary perpendicular shadow cuts only emerge in dark tones
                let groove2 = ((u / (period * 1.15)).rem_euclid(1.0) - 0.5).abs() * 2.0;
                let combined = if lum < 0.35 {
                    groove1.min(groove2 * 1.15)
                } else {
                    groove1
                };

                let t = combined.clamp(0.0, 1.0) - 0.5;
                let (chosen, _) = sampler.quantize([p[0], p[1], p[2]], bias + t * step_amp);
                let di = x * 4;
                row[di] = chosen[0];
                row[di + 1] = chosen[1];
                row[di + 2] = chosen[2];
                row[di + 3] = sampler.alpha_u8(p[3]);
            }
        });
    out
}

/// 12. Mezzotint Grain:
/// Fine directional copperplate burin scratches with textured intaglio roughness.
fn run_mezzotint(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let stroke = cfg.cell_size.clamp(1.0, 16.0);
    let rad = cfg.angle.to_radians();
    let (sin_a, cos_a) = rad.sin_cos();
    let bias = cfg.threshold.clamp(-0.5, 0.5);
    let step_amp = cfg.pattern_spread.clamp(0.0, 1.0) / (sampler.depth.saturating_sub(1).max(1) as f32);

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let src_row = y * w;
            let yf = y as f32;
            for x in 0..w {
                let p = pixels[src_row + x];
                let xf = x as f32;
                let rx = ((xf * cos_a - yf * sin_a) / (stroke * 2.4)).floor() as i32;
                let ry = (xf * sin_a + yf * cos_a).floor() as i32;

                let mut n = (rx.wrapping_mul(374761393) ^ ry.wrapping_mul(668265263)) as u32;
                n = (n ^ (n >> 13)).wrapping_mul(1274126177);
                let g1 = ((n ^ (n >> 16)) & 0xFFFF) as f32 / 65535.0;

                let mut m = ((x as i32).wrapping_mul(1597334677) ^ (y as i32).wrapping_mul(3812015801u32 as i32)) as u32;
                m = (m ^ (m >> 15)).wrapping_mul(2246822519);
                let g2 = ((m ^ (m >> 13)) & 0xFFFF) as f32 / 65535.0;

                let t = (g1 * 0.72 + g2 * 0.28) - 0.5;
                let (chosen, _) = sampler.quantize([p[0], p[1], p[2]], bias + t * step_amp);
                let di = x * 4;
                row[di] = chosen[0];
                row[di + 1] = chosen[1];
                row[di + 2] = chosen[2];
                row[di + 3] = sampler.alpha_u8(p[3]);
            }
        });
    out
}

/// 13. Riso Duotone Overprint:
/// Splits image into two angled risograph ink plates drawn directly from the active palette's
/// dark ink, mid accent ink, and paper highlight!
fn run_riso_duotone(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let period = cfg.cell_size.clamp(2.0, 28.0);
    let angle = cfg.angle;
    let bias = cfg.threshold.clamp(-0.5, 0.5);

    let ink_dark = sampler.ramp_u8[0];
    let ink_paper = *sampler.ramp_u8.last().unwrap();
    let ink_accent = sampler.ramp_u8[sampler.ramp_u8.len() / 2];

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let src_row = y * w;
            let yf = y as f32;
            for x in 0..w {
                let p = pixels[src_row + x];
                let xf = x as f32;
                let lum = (luminance(p[0], p[1], p[2]) + bias).clamp(0.0, 1.0);
                // Shadow plate covers darks; accent plate covers midtones & chromatic areas
                let dark_ink = ((0.62 - lum) / 0.62).clamp(0.0, 1.0);
                let accent_ink = (1.0 - lum).clamp(0.0, 1.0);

                let hit_dark = screen_dot_hit(xf, yf, period, angle, dark_ink);
                let hit_accent = screen_dot_hit(xf, yf, period, angle + 37.0, accent_ink);

                let col = match (hit_dark, hit_accent) {
                    (true, true) => [
                        ((ink_dark[0] as u16 * 3 + ink_accent[0] as u16) / 4) as u8,
                        ((ink_dark[1] as u16 * 3 + ink_accent[1] as u16) / 4) as u8,
                        ((ink_dark[2] as u16 * 3 + ink_accent[2] as u16) / 4) as u8,
                    ],
                    (true, false) => ink_dark,
                    (false, true) => ink_accent,
                    (false, false) => ink_paper,
                };

                let di = x * 4;
                row[di] = col[0];
                row[di + 1] = col[1];
                row[di + 2] = col[2];
                row[di + 3] = sampler.alpha_u8(p[3]);
            }
        });
    out
}

/// 14. Voronoi Mosaic Dither:
/// Cellular Voronoi facets that modulate threshold by distance to cell edges (stained-glass stipple).
fn run_voronoi_mosaic(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let period = cfg.cell_size.clamp(3.0, 32.0);
    let bias = cfg.threshold.clamp(-0.5, 0.5);
    let step_amp = cfg.pattern_spread.clamp(0.0, 1.0) / (sampler.depth.saturating_sub(1).max(1) as f32);

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let yf = y as f32;
            let gy = yf / period;
            let iy = gy.floor() as i32;
            let fy = gy - iy as f32;
            for x in 0..w {
                let xf = x as f32;
                let gx = xf / period;
                let ix = gx.floor() as i32;
                let fx = gx - ix as f32;

                let mut d1 = 9.0f32;
                let mut d2 = 9.0f32;
                let mut best_cell_x = x;
                let mut best_cell_y = y;

                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let cx = ix + dx;
                        let cy = iy + dy;
                        let mut n = (cx.wrapping_mul(374761393) ^ cy.wrapping_mul(668265263)) as u32;
                        n = (n ^ (n >> 13)).wrapping_mul(1274126177);
                        let jx = ((n ^ (n >> 16)) & 0xFFFF) as f32 / 65535.0;
                        let jy = (((n >> 8) ^ (n >> 21)) & 0xFFFF) as f32 / 65535.0;

                        let px = dx as f32 + 0.1 + jx * 0.8;
                        let py = dy as f32 + 0.1 + jy * 0.8;
                        let dist = ((px - fx) * (px - fx) + (py - fy) * (py - fy)).sqrt();
                        if dist < d1 {
                            d2 = d1;
                            d1 = dist;
                            best_cell_x = (((cx as f32 + 0.1 + jx * 0.8) * period).round() as i32)
                                .clamp(0, (w - 1) as i32) as usize;
                            best_cell_y = (((cy as f32 + 0.1 + jy * 0.8) * period).round() as i32)
                                .clamp(0, (h - 1) as i32) as usize;
                        } else if dist < d2 {
                            d2 = dist;
                        }
                    }
                }

                let p = pixels[best_cell_y * w + best_cell_x];
                let edge_dist = (d2 - d1).clamp(0.0, 1.0);
                let t = (edge_dist - 0.42).clamp(-0.5, 0.5);
                let (chosen, _) = sampler.quantize([p[0], p[1], p[2]], bias + t * step_amp);
                let di = x * 4;
                row[di] = chosen[0];
                row[di + 1] = chosen[1];
                row[di + 2] = chosen[2];
                row[di + 3] = sampler.alpha_u8(pixels[y * w + x][3]);
            }
        });
    out
}

/// 15. Reaction Stripes:
/// Organic Turing-like labyrinth/zebra threshold waves driven by image luminance.
fn run_reaction_stripes(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let freq = cfg.glitch_frequency.clamp(0.2, 12.0) * 0.18;
    let warp = 1.0 + cfg.glitch_amount.clamp(0.0, 1.0) * 4.5;
    let bias = cfg.threshold.clamp(-0.5, 0.5);
    let step_amp = cfg.pattern_spread.clamp(0.0, 1.0) / (sampler.depth.saturating_sub(1).max(1) as f32);

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let src_row = y * w;
            let yf = y as f32;
            for x in 0..w {
                let p = pixels[src_row + x];
                let xf = x as f32;
                let lum = luminance(p[0], p[1], p[2]);

                let n1 = (xf * freq + (yf * freq * 0.7).sin() * warp).sin();
                let n2 = (yf * freq * 1.13 + (xf * freq * 0.65 + lum * 4.0).cos() * warp).cos();
                let t = ((n1 + n2) * 0.25).clamp(-0.5, 0.5);

                let (chosen, _) = sampler.quantize([p[0], p[1], p[2]], bias + t * step_amp);
                let di = x * 4;
                row[di] = chosen[0];
                row[di + 1] = chosen[1];
                row[di + 2] = chosen[2];
                row[di + 3] = sampler.alpha_u8(p[3]);
            }
        });
    out
}

/// 16. Optical Moiré:
/// Dual rotated line gratings interfering at a subtle angular offset for op-art moiré beats.
fn run_optical_moire(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let period = cfg.cell_size.clamp(2.0, 28.0);
    let a1 = cfg.angle.to_radians();
    let a2 = (cfg.angle + 6.0 + cfg.glitch_amount.clamp(0.0, 1.0) * 24.0).to_radians();
    let (s1, c1) = a1.sin_cos();
    let (s2, c2) = a2.sin_cos();
    let bias = cfg.threshold.clamp(-0.5, 0.5);
    let step_amp = cfg.pattern_spread.clamp(0.0, 1.0) / (sampler.depth.saturating_sub(1).max(1) as f32);

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let src_row = y * w;
            let yf = y as f32;
            for x in 0..w {
                let p = pixels[src_row + x];
                let xf = x as f32;
                let g1 = ((xf * c1 - yf * s1) / period * std::f32::consts::TAU).sin();
                let g2 = ((xf * c2 - yf * s2) / (period * 1.04) * std::f32::consts::TAU).sin();
                let t = ((g1 * 0.5 + g2 * 0.5) * 0.5).clamp(-0.5, 0.5);

                let (chosen, _) = sampler.quantize([p[0], p[1], p[2]], bias + t * step_amp);
                let di = x * 4;
                row[di] = chosen[0];
                row[di + 1] = chosen[1];
                row[di + 2] = chosen[2];
                row[di + 3] = sampler.alpha_u8(p[3]);
            }
        });
    out
}

/// 17. Lissajous Weave:
/// Harmonic orthogonal sine-lattice reminiscent of jacquard textile and embroidery stitching.
fn run_lissajous_weave(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let period = cfg.cell_size.clamp(2.0, 28.0);
    let freq = cfg.glitch_frequency.clamp(0.5, 10.0);
    let bias = cfg.threshold.clamp(-0.5, 0.5);
    let step_amp = cfg.pattern_spread.clamp(0.0, 1.0) / (sampler.depth.saturating_sub(1).max(1) as f32);

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let src_row = y * w;
            let yf = y as f32;
            for x in 0..w {
                let p = pixels[src_row + x];
                let xf = x as f32;
                let wx = ((xf / period) * std::f32::consts::TAU).sin();
                let wy = ((yf / period) * std::f32::consts::TAU * (1.0 + freq * 0.15)).cos();
                let weave = wx * wy * 0.5;

                let (chosen, _) = sampler.quantize([p[0], p[1], p[2]], bias + weave * step_amp);
                let di = x * 4;
                row[di] = chosen[0];
                row[di + 1] = chosen[1];
                row[di + 2] = chosen[2];
                row[di + 3] = sampler.alpha_u8(p[3]);
            }
        });
    out
}

/// 18. Xerox Grain:
/// Deterministic high-contrast photocopy toner scatter threshold.
fn run_xerox_grain(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let bias = cfg.threshold.clamp(-0.5, 0.5);
    let step_amp = cfg.pattern_spread.clamp(0.0, 1.0) / (sampler.depth.saturating_sub(1).max(1) as f32);

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let src_row = y * w;
            for x in 0..w {
                let p = pixels[src_row + x];
                let mut n = ((x as u32).wrapping_mul(374761393)) ^ ((y as u32).wrapping_mul(668265263));
                n = (n ^ (n >> 13)).wrapping_mul(1274126177);
                let white_noise = ((n ^ (n >> 16)) & 0xFFFF) as f32 / 65535.0 - 0.5;
                let (chosen, _) = sampler.quantize([p[0], p[1], p[2]], bias + white_noise * step_amp);
                let di = x * 4;
                row[di] = chosen[0];
                row[di + 1] = chosen[1];
                row[di + 2] = chosen[2];
                row[di + 3] = sampler.alpha_u8(p[3]);
            }
        });
    out
}
