use rayon::prelude::*;

use crate::palette::PaletteSampler;
use crate::types::{AlgorithmConfig, AlgorithmId};

pub fn run_pattern(
    pixels: &[[f32; 4]],
    width: u32,
    height: u32,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    let cs = cfg.cell_size.clamp(1.0, 32.0);
    let bias = cfg.threshold.clamp(-0.5, 0.5);
    let spread = cfg.pattern_spread.clamp(0.0, 1.0);
    let step_amp = spread / (sampler.depth.saturating_sub(1).max(1) as f32);

    let mut out = vec![0u8; w * h * 4];
    let algo = cfg.id;

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let src_row = y * w;
            let yf = y as f32;

            for x in 0..w {
                let p = pixels[src_row + x];
                let xf = x as f32;

                // Returns centered threshold in [-0.5, 0.5]
                let t = match algo {
                    AlgorithmId::Crosshatch => pattern_crosshatch(xf, yf, cs),
                    AlgorithmId::DiagonalHatch => pattern_diagonal_hatch(xf, yf, cs),
                    AlgorithmId::HorizontalLines => pattern_horizontal_lines(yf, cs),
                    AlgorithmId::VerticalLines => pattern_vertical_lines(xf, cs),
                    AlgorithmId::HalftoneDots => pattern_halftone_dots(xf, yf, cs),
                    AlgorithmId::DiamondGrid => pattern_diamond_grid(xf, yf, cs),
                    AlgorithmId::Stipple => pattern_stipple(xf, yf, cs),
                    AlgorithmId::BlueNoise => pattern_blue_noise(x, y),
                    _ => 0.0,
                };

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

#[inline]
fn pattern_crosshatch(x: f32, y: f32, cs: f32) -> f32 {
    let period = cs.max(2.0);
    let d1 = (((x + y) / period).rem_euclid(1.0) - 0.5).abs() * 2.0; // 0 at stroke, 1 between
    let d2 = (((x - y) / period).rem_euclid(1.0) - 0.5).abs() * 2.0;
    // Combine primary & secondary hatches so shadows crosshatch while midtones single-hatch
    let combined = (d1 * 0.62 + d2 * 0.38).min(d1.min(d2) * 0.5 + 0.5 * d1.max(d2));
    combined - 0.5
}

#[inline]
fn pattern_diagonal_hatch(x: f32, y: f32, cs: f32) -> f32 {
    let period = cs.max(2.0);
    let d = (((x + y) / period).rem_euclid(1.0) - 0.5).abs() * 2.0;
    d - 0.5
}

#[inline]
fn pattern_horizontal_lines(y: f32, cs: f32) -> f32 {
    let period = cs.max(2.0);
    let d = ((y / period).rem_euclid(1.0) - 0.5).abs() * 2.0;
    d - 0.5
}

#[inline]
fn pattern_vertical_lines(x: f32, cs: f32) -> f32 {
    let period = cs.max(2.0);
    let d = ((x / period).rem_euclid(1.0) - 0.5).abs() * 2.0;
    d - 0.5
}

#[inline]
fn pattern_halftone_dots(x: f32, y: f32, cs: f32) -> f32 {
    let period = cs.max(2.0);
    // 45-degree rotated screen coordinates for classic print halftone feel
    let s = std::f32::consts::FRAC_1_SQRT_2;
    let rx = (x * s - y * s) / period;
    let ry = (x * s + y * s) / period;
    let u = rx.rem_euclid(1.0) - 0.5;
    let v = ry.rem_euclid(1.0) - 0.5;
    let r = (u * u + v * v).sqrt() * std::f32::consts::SQRT_2; // 0..1
    r.clamp(0.0, 1.0) - 0.5
}

#[inline]
fn pattern_diamond_grid(x: f32, y: f32, cs: f32) -> f32 {
    let period = cs.max(2.0);
    let u = ((x / period).rem_euclid(1.0) - 0.5).abs();
    let v = ((y / period).rem_euclid(1.0) - 0.5).abs();
    let manhattan = (u + v).clamp(0.0, 1.0);
    manhattan - 0.5
}

#[inline]
fn hash2(ix: i32, iy: i32) -> (f32, f32) {
    let mut n = (ix.wrapping_mul(374761393) ^ iy.wrapping_mul(668265263)) as u32;
    n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    let h1 = ((n ^ (n >> 16)) & 0xFFFF) as f32 / 65535.0;
    let mut m = (ix.wrapping_mul(2246822519u32 as i32) ^ iy.wrapping_mul(3266489917u32 as i32)) as u32;
    m = (m ^ (m >> 15)).wrapping_mul(668265263);
    let h2 = ((m ^ (m >> 13)) & 0xFFFF) as f32 / 65535.0;
    (h1, h2)
}

#[inline]
fn pattern_stipple(x: f32, y: f32, cs: f32) -> f32 {
    let period = cs.max(2.0);
    let gx = x / period;
    let gy = y / period;
    let ix = gx.floor() as i32;
    let iy = gy.floor() as i32;
    let fx = gx - ix as f32;
    let fy = gy - iy as f32;

    // Nearest jittered cell seed distance (Voronoi F1)
    let mut min_d2 = 4.0f32;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let (jx, jy) = hash2(ix + dx, iy + dy);
            let px = dx as f32 + 0.15 + jx * 0.70;
            let py = dy as f32 + 0.15 + jy * 0.70;
            let d2 = (px - fx) * (px - fx) + (py - fy) * (py - fy);
            if d2 < min_d2 {
                min_d2 = d2;
            }
        }
    }
    let d = (min_d2.sqrt() * 1.18).clamp(0.0, 1.0);
    d - 0.5
}

/// High-frequency blue-noise approximation combining Interleaved Gradient Noise with triangular-PDF shaping.
#[inline]
fn pattern_blue_noise(x: usize, y: usize) -> f32 {
    let xf = x as f32;
    let yf = y as f32;
    // Jorge Jimenez Interleaved Gradient Noise (high-pass blue-noise spectrum)
    let n1 = (52.9829189 * ((0.06711056 * xf + 0.00583715 * yf).fract())).fract();
    let n2 = (52.9829189 * ((0.06711056 * (xf + 17.0) + 0.00583715 * (yf + 31.0)).fract())).fract();
    // Triangular distribution centered in [-0.5, 0.5]
    (n1 + n2) * 0.5 - 0.5
}
