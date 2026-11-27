use rayon::prelude::*;

use crate::palette::PaletteSampler;
use crate::types::{AlgorithmConfig, AlgorithmId};

pub fn run_ordered(
    pixels: &[[f32; 4]],
    width: u32,
    height: u32,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    let bias = cfg.threshold.clamp(-0.5, 0.5);
    let spread = cfg.pattern_spread.clamp(0.0, 1.0);
    // Scale threshold amplitude inversely with palette depth so multi-level palettes stay crisp
    let step_amp = spread / (sampler.depth.saturating_sub(1).max(1) as f32);

    match cfg.id {
        AlgorithmId::Bayer2x2 => run_bayer(pixels, w, h, 2, bias, step_amp, sampler),
        AlgorithmId::Bayer4x4 => run_bayer(pixels, w, h, 4, bias, step_amp, sampler),
        AlgorithmId::Bayer8x8 => run_bayer(pixels, w, h, 8, bias, step_amp, sampler),
        AlgorithmId::Bayer16x16 => run_bayer(pixels, w, h, 16, bias, step_amp, sampler),
        AlgorithmId::Beehive => run_beehive(pixels, w, h, cfg.cell_size, bias, step_amp, sampler),
        _ => run_bayer(pixels, w, h, 4, bias, step_amp, sampler),
    }
}

/// Generates a canonical normalized Bayer matrix of size `n x n` (`n` power of 2), centered in `[-0.5, +0.5]`.
fn bayer_matrix(n: usize) -> Vec<f32> {
    let mut m = vec![0u32; 1];
    let mut size = 1usize;
    while size < n {
        let next_size = size * 2;
        let mut next = vec![0u32; next_size * next_size];
        for y in 0..size {
            for x in 0..size {
                let v = m[y * size + x] * 4;
                next[y * next_size + x] = v;
                next[y * next_size + (x + size)] = v + 2;
                next[(y + size) * next_size + x] = v + 3;
                next[(y + size) * next_size + (x + size)] = v + 1;
            }
        }
        m = next;
        size = next_size;
    }
    let denom = (n * n) as f32;
    m.into_iter()
        .map(|v| ((v as f32 + 0.5) / denom) - 0.5)
        .collect()
}

fn run_bayer(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    n: usize,
    bias: f32,
    step_amp: f32,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let matrix = bayer_matrix(n);
    let mask = n - 1;
    let mut out = vec![0u8; w * h * 4];

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let my = (y & mask) * n;
            let src_row = y * w;
            for x in 0..w {
                let p = pixels[src_row + x];
                let lum = 0.299 * p[0] + 0.587 * p[1] + 0.114 * p[2];
                // Keep pure dead-black backgrounds clean instead of speckling void space with matrix noise
                let black_gate = ((lum - 0.008) / 0.032).clamp(0.0, 1.0);
                let t = matrix[my + (x & mask)];
                let (chosen, _) =
                    sampler.quantize([p[0], p[1], p[2]], bias + t * step_amp * black_gate);
                let di = x * 4;
                row[di] = chosen[0];
                row[di + 1] = chosen[1];
                row[di + 2] = chosen[2];
                row[di + 3] = sampler.alpha_u8(p[3]);
            }
        });

    out
}

/// Hexagonal Beehive ordered dither with intentionally decoupled `cell_size`.
/// - At normal `cell_size` (>= 4.0): crisp honeycomb hex cells modulated by Bayer sub-ordering.
/// - At tiny `cell_size` (1.0..2.5): hex walls alias against the grid, producing glitchy dotted-line bitmaps!
fn run_beehive(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cell_size: f32,
    bias: f32,
    step_amp: f32,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let cs = cell_size.clamp(1.0, 32.0);
    let bayer4 = bayer_matrix(4);
    let mut out = vec![0u8; w * h * 4];

    // Hex grid spacing
    let hex_w = cs;
    let hex_h = cs * 0.8660254; // sqrt(3)/2

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let src_row = y * w;
            let yf = y as f32;
            let row_idx = (yf / hex_h).floor();
            let ly = (yf - row_idx * hex_h) / hex_h - 0.5;
            let row_offset = if (row_idx as i32).rem_euclid(2) == 1 {
                0.5 * hex_w
            } else {
                0.0
            };

            for x in 0..w {
                let p = pixels[src_row + x];
                let xf = x as f32 + row_offset;
                let col_idx = (xf / hex_w).floor();
                let lx = (xf - col_idx * hex_w) / hex_w - 0.5;

                // Hexagonal SDF distance from cell center (0 at center, ~0.5 at edge)
                let ax = lx.abs();
                let ay = ly.abs();
                let hex_dist = (ax * 0.8660254 + ay * 0.5).max(ay) * 2.0;

                // Subtle Bayer micro-dither combined with honeycomb cell distance
                let bm = bayer4[(y & 3) * 4 + (x & 3)];
                // When cell_size is tiny (< 2.5), amplify grid-border interference for glitch bitmap aesthetics
                let border_pulse = if hex_dist > 0.78 { 0.35 } else { 0.0 };
                let t = ((hex_dist - 0.5) * 0.85 + bm * 0.35 + border_pulse - 0.1).clamp(-0.5, 0.5);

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
