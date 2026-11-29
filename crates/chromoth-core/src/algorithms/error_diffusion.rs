use crate::palette::{luminance, PaletteSampler};
use crate::types::{AlgorithmConfig, AlgorithmId};

/// Diffusion tap: `(dx, dy, weight)` where `dx` is flipped on right-to-left serpentine passes.
type Tap = (i32, i32, f32);

const FLOYD_STEINBERG: &[Tap] = &[
    (1, 0, 7.0 / 16.0),
    (-1, 1, 3.0 / 16.0),
    (0, 1, 5.0 / 16.0),
    (1, 1, 1.0 / 16.0),
];

const FALSE_FLOYD_STEINBERG: &[Tap] = &[
    (1, 0, 3.0 / 8.0),
    (0, 1, 3.0 / 8.0),
    (1, 1, 2.0 / 8.0),
];

const ATKINSON: &[Tap] = &[
    (1, 0, 1.0 / 8.0),
    (2, 0, 1.0 / 8.0),
    (-1, 1, 1.0 / 8.0),
    (0, 1, 1.0 / 8.0),
    (1, 1, 1.0 / 8.0),
    (0, 2, 1.0 / 8.0),
];

const JARVIS_JUDICE_NINKE: &[Tap] = &[
    (1, 0, 7.0 / 48.0),
    (2, 0, 5.0 / 48.0),
    (-2, 1, 3.0 / 48.0),
    (-1, 1, 5.0 / 48.0),
    (0, 1, 7.0 / 48.0),
    (1, 1, 5.0 / 48.0),
    (2, 1, 3.0 / 48.0),
    (-2, 2, 1.0 / 48.0),
    (-1, 2, 3.0 / 48.0),
    (0, 2, 5.0 / 48.0),
    (1, 2, 3.0 / 48.0),
    (2, 2, 1.0 / 48.0),
];

const STUCKI: &[Tap] = &[
    (1, 0, 8.0 / 42.0),
    (2, 0, 4.0 / 42.0),
    (-2, 1, 2.0 / 42.0),
    (-1, 1, 4.0 / 42.0),
    (0, 1, 8.0 / 42.0),
    (1, 1, 4.0 / 42.0),
    (2, 1, 2.0 / 42.0),
    (-2, 2, 1.0 / 42.0),
    (-1, 2, 2.0 / 42.0),
    (0, 2, 4.0 / 42.0),
    (1, 2, 2.0 / 42.0),
    (2, 2, 1.0 / 42.0),
];

const BURKES: &[Tap] = &[
    (1, 0, 8.0 / 32.0),
    (2, 0, 4.0 / 32.0),
    (-2, 1, 2.0 / 32.0),
    (-1, 1, 4.0 / 32.0),
    (0, 1, 8.0 / 32.0),
    (1, 1, 4.0 / 32.0),
    (2, 1, 2.0 / 32.0),
];

const SIERRA_3: &[Tap] = &[
    (1, 0, 5.0 / 32.0),
    (2, 0, 3.0 / 32.0),
    (-2, 1, 2.0 / 32.0),
    (-1, 1, 4.0 / 32.0),
    (0, 1, 5.0 / 32.0),
    (1, 1, 4.0 / 32.0),
    (2, 1, 2.0 / 32.0),
    (-1, 2, 2.0 / 32.0),
    (0, 2, 3.0 / 32.0),
    (1, 2, 2.0 / 32.0),
];

const SIERRA_TWO_ROW: &[Tap] = &[
    (1, 0, 4.0 / 16.0),
    (2, 0, 3.0 / 16.0),
    (-2, 1, 1.0 / 16.0),
    (-1, 1, 2.0 / 16.0),
    (0, 1, 3.0 / 16.0),
    (1, 1, 2.0 / 16.0),
    (2, 1, 1.0 / 16.0),
];

const SIERRA_LITE: &[Tap] = &[
    (1, 0, 2.0 / 4.0),
    (-1, 1, 1.0 / 4.0),
    (0, 1, 1.0 / 4.0),
];

const STEVENSON_ARCE: &[Tap] = &[
    (2, 0, 32.0 / 200.0),
    (-3, 1, 12.0 / 200.0),
    (-1, 1, 26.0 / 200.0),
    (1, 1, 30.0 / 200.0),
    (3, 1, 16.0 / 200.0),
    (-2, 2, 12.0 / 200.0),
    (0, 2, 26.0 / 200.0),
    (2, 2, 12.0 / 200.0),
    (-3, 3, 5.0 / 200.0),
    (-1, 3, 12.0 / 200.0),
    (1, 3, 12.0 / 200.0),
    (3, 3, 5.0 / 200.0),
];

const SHIAU_FAN_4: &[Tap] = &[
    (1, 0, 4.0 / 8.0),
    (-2, 1, 1.0 / 8.0),
    (-1, 1, 1.0 / 8.0),
    (0, 1, 2.0 / 8.0),
];

const SHIAU_FAN_5: &[Tap] = &[
    (1, 0, 8.0 / 16.0),
    (-3, 1, 1.0 / 16.0),
    (-2, 1, 1.0 / 16.0),
    (-1, 1, 2.0 / 16.0),
    (0, 1, 4.0 / 16.0),
];

const FAN: &[Tap] = &[
    (1, 0, 7.0 / 16.0),
    (-2, 1, 1.0 / 16.0),
    (-1, 1, 3.0 / 16.0),
    (0, 1, 5.0 / 16.0),
];

pub fn run_error_diffusion(
    pixels: &[[f32; 4]],
    width: u32,
    height: u32,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    match cfg.id {
        AlgorithmId::Riemersma => run_riemersma(pixels, width, height, cfg, sampler),
        AlgorithmId::VariableDiffusion => run_variable_diffusion(pixels, width, height, cfg, sampler),
        _ => {
            let kernel = match cfg.id {
                AlgorithmId::FloydSteinberg => FLOYD_STEINBERG,
                AlgorithmId::FalseFloydSteinberg => FALSE_FLOYD_STEINBERG,
                AlgorithmId::Atkinson => ATKINSON,
                AlgorithmId::JarvisJudiceNinke => JARVIS_JUDICE_NINKE,
                AlgorithmId::Stucki => STUCKI,
                AlgorithmId::Burkes => BURKES,
                AlgorithmId::Sierra3 => SIERRA_3,
                AlgorithmId::SierraTwoRow => SIERRA_TWO_ROW,
                AlgorithmId::SierraLite => SIERRA_LITE,
                AlgorithmId::StevensonArce => STEVENSON_ARCE,
                AlgorithmId::ShiauFan4 => SHIAU_FAN_4,
                AlgorithmId::ShiauFan5 => SHIAU_FAN_5,
                AlgorithmId::Fan => FAN,
                _ => FLOYD_STEINBERG,
            };
            run_kernel_diffusion(pixels, width, height, kernel, cfg, sampler)
        }
    }
}

fn run_kernel_diffusion(
    pixels: &[[f32; 4]],
    width: u32,
    height: u32,
    kernel: &[Tap],
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    let mut work: Vec<[f32; 3]> = pixels.iter().map(|p| [p[0], p[1], p[2]]).collect();
    let mut out = vec![0u8; w * h * 4];

    let strength = cfg.diffusion_strength.clamp(0.0, 2.0);
    let bias = cfg.threshold.clamp(-0.5, 0.5);

    for y in 0..h {
        let reverse = cfg.serpentine && (y % 2 == 1);
        let dir: i32 = if reverse { -1 } else { 1 };

        for step in 0..w {
            let x = if reverse { w - 1 - step } else { step };
            let idx = y * w + x;
            let rgb = work[idx];

            let (chosen, err) = sampler.quantize(rgb, bias);
            let oi = idx * 4;
            out[oi] = chosen[0];
            out[oi + 1] = chosen[1];
            out[oi + 2] = chosen[2];
            out[oi + 3] = sampler.alpha_u8(pixels[idx][3]);

            if strength > 0.0 {
                let er = err[0] * strength;
                let eg = err[1] * strength;
                let eb = err[2] * strength;
                for &(dx, dy, weight) in kernel {
                    let nx = x as i32 + dx * dir;
                    let ny = y as i32 + dy;
                    if nx >= 0 && nx < w as i32 && ny >= 0 && ny < h as i32 {
                        let nidx = (ny as usize) * w + (nx as usize);
                        work[nidx][0] = (work[nidx][0] + er * weight).clamp(-0.5, 1.5);
                        work[nidx][1] = (work[nidx][1] + eg * weight).clamp(-0.5, 1.5);
                        work[nidx][2] = (work[nidx][2] + eb * weight).clamp(-0.5, 1.5);
                    }
                }
            }
        }
    }

    out
}

/// Ostromoukhov-inspired variable-coefficient 3-neighbor diffusion.
/// Smoothly adapts `(right, down-left, down)` weights based on local luminance to suppress worms.
fn run_variable_diffusion(
    pixels: &[[f32; 4]],
    width: u32,
    height: u32,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    let mut work: Vec<[f32; 3]> = pixels.iter().map(|p| [p[0], p[1], p[2]]).collect();
    let mut out = vec![0u8; w * h * 4];

    let strength = cfg.diffusion_strength.clamp(0.0, 2.0);
    let bias = cfg.threshold.clamp(-0.5, 0.5);

    // Key anchor weights across symmetric luminance 0.0..=0.5 (d_right, d_down_left, d_down)
    const ANCHORS: &[(f32, f32, f32, f32)] = &[
        (0.00, 0.50, 0.00, 0.50),
        (0.10, 0.72, 0.08, 0.20),
        (0.25, 0.62, 0.16, 0.22),
        (0.38, 0.45, 0.25, 0.30),
        (0.50, 0.38, 0.28, 0.34),
    ];

    for y in 0..h {
        let reverse = cfg.serpentine && (y % 2 == 1);
        let dir: i32 = if reverse { -1 } else { 1 };

        for step in 0..w {
            let x = if reverse { w - 1 - step } else { step };
            let idx = y * w + x;
            let rgb = work[idx];

            let lum = luminance(rgb[0], rgb[1], rgb[2]).clamp(0.0, 1.0);
            let sym = if lum > 0.5 { 1.0 - lum } else { lum };
            let (wr, wdl, wd) = interpolate_var_weights(sym, ANCHORS);

            let (chosen, err) = sampler.quantize(rgb, bias);
            let oi = idx * 4;
            out[oi] = chosen[0];
            out[oi + 1] = chosen[1];
            out[oi + 2] = chosen[2];
            out[oi + 3] = sampler.alpha_u8(pixels[idx][3]);

            if strength > 0.0 {
                let er = err[0] * strength;
                let eg = err[1] * strength;
                let eb = err[2] * strength;
                let taps = [(1, 0, wr), (-1, 1, wdl), (0, 1, wd)];
                for (dx, dy, weight) in taps {
                    let nx = x as i32 + dx * dir;
                    let ny = y as i32 + dy;
                    if nx >= 0 && nx < w as i32 && ny >= 0 && ny < h as i32 {
                        let nidx = (ny as usize) * w + (nx as usize);
                        work[nidx][0] = (work[nidx][0] + er * weight).clamp(-0.5, 1.5);
                        work[nidx][1] = (work[nidx][1] + eg * weight).clamp(-0.5, 1.5);
                        work[nidx][2] = (work[nidx][2] + eb * weight).clamp(-0.5, 1.5);
                    }
                }
            }
        }
    }

    out
}

fn interpolate_var_weights(sym: f32, anchors: &[(f32, f32, f32, f32)]) -> (f32, f32, f32) {
    for win in anchors.windows(2) {
        let (t0, a0, b0, c0) = win[0];
        let (t1, a1, b1, c1) = win[1];
        if sym >= t0 && sym <= t1 {
            let f = (sym - t0) / (t1 - t0).max(1e-5);
            return (
                a0 + (a1 - a0) * f,
                b0 + (b1 - b0) * f,
                c0 + (c1 - c0) * f,
            );
        }
    }
    let (_, a, b, c) = *anchors.last().unwrap();
    (a, b, c)
}

/// Riemersma dithering along a Hilbert space-filling curve using a 16-tap exponential decay queue.
fn run_riemersma(
    pixels: &[[f32; 4]],
    width: u32,
    height: u32,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    let mut out = vec![0u8; w * h * 4];

    const QUEUE_LEN: usize = 16;
    const RATIO: f32 = 16.0;
    let mut weights = [0.0f32; QUEUE_LEN];
    let mut w_sum = 0.0f32;
    for i in 0..QUEUE_LEN {
        let wt = RATIO.powf(i as f32 / (QUEUE_LEN - 1) as f32);
        weights[i] = wt;
        w_sum += wt;
    }
    for wt in &mut weights {
        *wt /= w_sum;
    }

    let strength = cfg.diffusion_strength.clamp(0.0, 2.0);
    let bias = cfg.threshold.clamp(-0.5, 0.5);

    let side = width.max(height).next_power_of_two();
    let mut err_queue = [[0.0f32; 3]; QUEUE_LEN];
    let mut q_head = 0usize;

    // Top-down recursive Hilbert traversal matching hilbert_d2xy order while pruning
    // any sub-quadrant outside [0..width) x [0..height), bounding work to O(width * height)
    // even on extreme narrow strips like 16384x1.
    #[allow(clippy::too_many_arguments)]
    fn visit_hilbert(
        x0: u32,
        y0: u32,
        size: u32,
        orient: u8,
        width: u32,
        height: u32,
        w: usize,
        pixels: &[[f32; 4]],
        out: &mut [u8],
        sampler: &PaletteSampler,
        weights: &[f32; QUEUE_LEN],
        strength: f32,
        bias: f32,
        err_queue: &mut [[f32; 3]; QUEUE_LEN],
        q_head: &mut usize,
    ) {
        if x0 >= width || y0 >= height {
            return;
        }
        if size == 1 {
            let idx = (y0 as usize) * w + (x0 as usize);
            let p = pixels[idx];

            let mut acc = [0.0f32; 3];
            if strength > 0.0 {
                for (i, wt_base) in weights.iter().enumerate() {
                    let qi = (*q_head + i) % QUEUE_LEN;
                    let wt = *wt_base * strength;
                    acc[0] += err_queue[qi][0] * wt;
                    acc[1] += err_queue[qi][1] * wt;
                    acc[2] += err_queue[qi][2] * wt;
                }
            }

            let target = [
                (p[0] + acc[0]).clamp(-0.5, 1.5),
                (p[1] + acc[1]).clamp(-0.5, 1.5),
                (p[2] + acc[2]).clamp(-0.5, 1.5),
            ];

            let (chosen, err) = sampler.quantize(target, bias);
            let oi = idx * 4;
            out[oi] = chosen[0];
            out[oi + 1] = chosen[1];
            out[oi + 2] = chosen[2];
            out[oi + 3] = sampler.alpha_u8(p[3]);

            err_queue[*q_head] = err;
            *q_head = (*q_head + 1) % QUEUE_LEN;
            return;
        }

        let h = size >> 1;
        let children: [(u32, u32, u8); 4] = match orient {
            0 => [
                (x0, y0, 1),
                (x0, y0 + h, 0),
                (x0 + h, y0 + h, 0),
                (x0 + h, y0, 3),
            ],
            1 => [
                (x0, y0, 0),
                (x0 + h, y0, 1),
                (x0 + h, y0 + h, 1),
                (x0, y0 + h, 2),
            ],
            2 => [
                (x0 + h, y0 + h, 3),
                (x0 + h, y0, 2),
                (x0, y0, 2),
                (x0, y0 + h, 1),
            ],
            _ => [
                (x0 + h, y0 + h, 2),
                (x0, y0 + h, 3),
                (x0, y0, 3),
                (x0 + h, y0, 0),
            ],
        };
        for (cx, cy, co) in children {
            visit_hilbert(
                cx, cy, h, co, width, height, w, pixels, out, sampler, weights, strength, bias,
                err_queue, q_head,
            );
        }
    }

    visit_hilbert(
        0,
        0,
        side,
        0,
        width,
        height,
        w,
        pixels,
        &mut out,
        sampler,
        &weights,
        strength,
        bias,
        &mut err_queue,
        &mut q_head,
    );

    out
}
