use rayon::prelude::*;

use crate::palette::{luminance, PaletteSampler};
use crate::types::{AlgorithmConfig, AlgorithmId};

pub fn run_glitch(
    pixels: &[[f32; 4]],
    width: u32,
    height: u32,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    match cfg.id {
        AlgorithmId::UniformModulationX => run_uniform_modulation(pixels, w, h, cfg, sampler, false),
        AlgorithmId::UniformModulationY => run_uniform_modulation(pixels, w, h, cfg, sampler, true),
        AlgorithmId::ModulationLines => run_modulation_lines(pixels, w, h, cfg, sampler),
        AlgorithmId::WaveDither => run_wave_dither(pixels, w, h, cfg, sampler),
        AlgorithmId::ErrorOverflow => run_error_overflow(pixels, w, h, cfg, sampler),
        AlgorithmId::DirectionalBleedX => run_directional_bleed(pixels, w, h, cfg, sampler, false),
        AlgorithmId::DirectionalBleedY => run_directional_bleed(pixels, w, h, cfg, sampler, true),
        AlgorithmId::ScanlineDrift => run_scanline_drift(pixels, w, h, cfg, sampler),
        AlgorithmId::RowSortDither => run_row_sort_dither(pixels, w, h, cfg, sampler),
        AlgorithmId::ChannelDesync => run_channel_desync(pixels, w, h, cfg, sampler),
        AlgorithmId::ThresholdWrap => run_threshold_wrap(pixels, w, h, cfg, sampler),
        AlgorithmId::BitCrushDiffusion => run_bit_crush_diffusion(pixels, w, h, cfg, sampler),
        AlgorithmId::BlockCorrupt => run_block_corrupt(pixels, w, h, cfg, sampler),
        AlgorithmId::SignalInterference => run_signal_interference(pixels, w, h, cfg, sampler),
        AlgorithmId::FeedbackEcho => run_feedback_echo(pixels, w, h, cfg, sampler),
        AlgorithmId::PixelTear => run_pixel_tear(pixels, w, h, cfg, sampler),
        AlgorithmId::BitplaneXor => run_bitplane_xor(pixels, w, h, cfg, sampler),
        _ => run_uniform_modulation(pixels, w, h, cfg, sampler, false),
    }
}

#[inline]
fn hash_u32(mut x: u32) -> f32 {
    x = (x ^ 61) ^ (x >> 16);
    x = x.wrapping_add(x << 3);
    x ^= x >> 4;
    x = x.wrapping_mul(0x27d4eb2d);
    x ^= x >> 15;
    (x & 0xFFFF) as f32 / 65535.0
}

#[inline]
fn bayer4(x: usize, y: usize) -> f32 {
    const M: [f32; 16] = [
        0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0,
    ];
    (M[(y & 3) * 4 + (x & 3)] + 0.5) / 16.0 - 0.5
}

/// 1 & 2. Uniform Modulation X / Y:
/// Carries accumulated luminance/error along a single axis (horizontal or vertical) with resonant
/// carrier feedback, connecting highlights into crisp graphic pixel strings!
fn run_uniform_modulation(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
    vertical: bool,
) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let amt = cfg.glitch_amount.clamp(0.0, 1.0);
    let freq = cfg.glitch_frequency.clamp(0.1, 12.0);
    let bias = cfg.threshold.clamp(-0.5, 0.5);
    let carry_gain = (0.35 + amt * 0.72) * cfg.diffusion_strength.clamp(0.0, 2.0);
    let mod_amp = amt * 0.28;

    let outer = if vertical { w } else { h };
    let inner = if vertical { h } else { w };

    for o in 0..outer {
        let mut carry = [0.0f32; 3];
        let mut streak = 0.0f32;
        for i in 0..inner {
            let (x, y) = if vertical { (o, i) } else { (i, o) };
            let idx = y * w + x;
            let p = pixels[idx];

            let carrier = ((i as f32 * freq * 0.22 + o as f32 * 0.13).sin()) * mod_amp;
            let rgb = [
                (p[0] + carry[0] * carry_gain + streak * amt * 0.22).clamp(-0.35, 1.35),
                (p[1] + carry[1] * carry_gain + streak * amt * 0.22).clamp(-0.35, 1.35),
                (p[2] + carry[2] * carry_gain + streak * amt * 0.22).clamp(-0.35, 1.35),
            ];

            let (chosen, err) = sampler.quantize(rgb, bias + carrier);
            let oi = idx * 4;
            out[oi] = chosen[0];
            out[oi + 1] = chosen[1];
            out[oi + 2] = chosen[2];
            out[oi + 3] = sampler.alpha_u8(p[3]);

            // Strong directional carry creates connected highlight filaments
            carry = [
                carry[0] * 0.22 + err[0] * 0.85,
                carry[1] * 0.22 + err[1] * 0.85,
                carry[2] * 0.22 + err[2] * 0.85,
            ];
            let lum = luminance(p[0], p[1], p[2]);
            streak = streak * (0.68 + amt * 0.22) + (lum - 0.5) * 0.32;
        }
    }
    out
}

/// 3. Modulation Lines:
/// Analog FM video-synth scanline carrier whose wave frequency & width modulate with local luminance.
fn run_modulation_lines(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let cs = cfg.cell_size.clamp(1.5, 32.0);
    let amt = cfg.glitch_amount.clamp(0.0, 1.0);
    let freq = cfg.glitch_frequency.clamp(0.1, 12.0);
    let bias = cfg.threshold.clamp(-0.5, 0.5);
    let rad = cfg.angle.to_radians();
    let (sin_a, cos_a) = rad.sin_cos();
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

                // FM carrier wave warped by local luminance
                let phase = (v / cs) * std::f32::consts::TAU
                    + (u * 0.04 * freq + lum * std::f32::consts::TAU * (0.5 + amt * 2.2)).sin()
                        * (1.5 + amt * 3.5);
                let wave = phase.sin() * 0.5;

                let (chosen, _) = sampler.quantize([p[0], p[1], p[2]], bias + wave * step_amp);
                let di = x * 4;
                row[di] = chosen[0];
                row[di + 1] = chosen[1];
                row[di + 2] = chosen[2];
                row[di + 3] = sampler.alpha_u8(p[3]);
            }
        });
    out
}

/// 4. Wave Dither:
/// Sinusoidal coordinate warp applied to an ordered Bayer/striped threshold field.
fn run_wave_dither(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let amt = cfg.glitch_amount.clamp(0.0, 1.0);
    let freq = cfg.glitch_frequency.clamp(0.1, 12.0);
    let bias = cfg.threshold.clamp(-0.5, 0.5);
    let rad = cfg.angle.to_radians();
    let (sin_a, cos_a) = rad.sin_cos();
    let step_amp = cfg.pattern_spread.clamp(0.0, 1.0) / (sampler.depth.saturating_sub(1).max(1) as f32);

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let src_row = y * w;
            let yf = y as f32;
            for x in 0..w {
                let p = pixels[src_row + x];
                let xf = x as f32;
                let u = xf * cos_a + yf * sin_a;
                let v = -xf * sin_a + yf * cos_a;

                let warp = (v * 0.08 * freq).sin() * (4.0 + amt * 18.0);
                let wx = ((u + warp).round() as i32).rem_euclid(4) as usize;
                let wy = (v.round() as i32).rem_euclid(4) as usize;
                let wave_bias = (u * 0.06 * freq + (v * 0.04 * freq).cos() * 2.0).sin() * 0.25 * amt;
                let t = (bayer4(wx, wy) + wave_bias).clamp(-0.5, 0.5);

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

/// 5. Error Overflow:
/// Over-driven error diffusion (>125% energy gain) producing electric runaway feedback halos.
fn run_error_overflow(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let mut work: Vec<[f32; 3]> = pixels.iter().map(|p| [p[0], p[1], p[2]]).collect();
    let mut out = vec![0u8; w * h * 4];
    let gain = (1.15 + cfg.glitch_amount.clamp(0.0, 1.0) * 0.85) * cfg.diffusion_strength.clamp(0.0, 2.0);
    let bias = cfg.threshold.clamp(-0.5, 0.5);

    const TAPS: &[(i32, i32, f32)] = &[
        (1, 0, 7.0 / 16.0),
        (2, 0, 2.0 / 16.0),
        (-1, 1, 3.0 / 16.0),
        (0, 1, 4.0 / 16.0),
        (1, 1, 2.0 / 16.0),
    ];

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

            for &(dx, dy, wt) in TAPS {
                let nx = x as i32 + dx * dir;
                let ny = y as i32 + dy;
                if nx >= 0 && nx < w as i32 && ny >= 0 && ny < h as i32 {
                    let ni = (ny as usize) * w + (nx as usize);
                    work[ni][0] = (work[ni][0] + err[0] * wt * gain).clamp(-1.2, 2.2);
                    work[ni][1] = (work[ni][1] + err[1] * wt * gain).clamp(-1.2, 2.2);
                    work[ni][2] = (work[ni][2] + err[2] * wt * gain).clamp(-1.2, 2.2);
                }
            }
        }
    }
    out
}

/// 6 & 7. Directional Bleed X / Y:
/// Long-tail one-axis error bleed creating dripping/streaking glitch diffusion.
fn run_directional_bleed(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
    vertical: bool,
) -> Vec<u8> {
    let mut work: Vec<[f32; 3]> = pixels.iter().map(|p| [p[0], p[1], p[2]]).collect();
    let mut out = vec![0u8; w * h * 4];
    let amt = cfg.glitch_amount.clamp(0.0, 1.0);
    let strength = (0.8 + amt * 0.9) * cfg.diffusion_strength.clamp(0.0, 2.0);
    let bias = cfg.threshold.clamp(-0.5, 0.5);
    let reach = (2.0 + amt * 6.0).round() as usize;

    let outer = if vertical { w } else { h };
    let inner = if vertical { h } else { w };

    for o in 0..outer {
        for i in 0..inner {
            let (x, y) = if vertical { (o, i) } else { (i, o) };
            let idx = y * w + x;
            let (chosen, err) = sampler.quantize(work[idx], bias);
            let oi = idx * 4;
            out[oi] = chosen[0];
            out[oi + 1] = chosen[1];
            out[oi + 2] = chosen[2];
            out[oi + 3] = sampler.alpha_u8(pixels[idx][3]);

            let norm = (reach as f32).max(1.0);
            for r in 1..=reach {
                let ni_pos = i + r;
                if ni_pos >= inner {
                    break;
                }
                let (nx, ny) = if vertical { (o, ni_pos) } else { (ni_pos, o) };
                let ni = ny * w + nx;
                let wt = ((reach + 1 - r) as f32 / (norm * (norm + 1.0) * 0.5)) * strength;
                work[ni][0] = (work[ni][0] + err[0] * wt).clamp(-0.6, 1.6);
                work[ni][1] = (work[ni][1] + err[1] * wt).clamp(-0.6, 1.6);
                work[ni][2] = (work[ni][2] + err[2] * wt).clamp(-0.6, 1.6);
            }
        }
    }
    out
}

/// 8. Scanline Drift:
/// Horizontal CRT sync instability shifting scanlines and ordered thresholds per row.
fn run_scanline_drift(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let amt = cfg.glitch_amount.clamp(0.0, 1.0);
    let freq = cfg.glitch_frequency.clamp(0.1, 12.0);
    let bias = cfg.threshold.clamp(-0.5, 0.5);
    let step_amp = cfg.pattern_spread.clamp(0.0, 1.0) / (sampler.depth.saturating_sub(1).max(1) as f32);

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let hval = hash_u32((y as u32).wrapping_mul(2654435761));
            let burst = if hval > (1.0 - amt * 0.35) {
                (hval - 0.5) * 44.0 * amt
            } else {
                0.0
            };
            let drift = ((y as f32 * 0.14 * freq).sin() * 8.0 * amt + burst).round() as i32;
            let row_bias = (hval - 0.5) * 0.22 * amt;

            for x in 0..w {
                let sx = (x as i32 + drift).clamp(0, (w - 1) as i32) as usize;
                let p = pixels[y * w + sx];
                let t = bayer4(x, y) + row_bias;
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

/// 9. Row Sort Dither:
/// Threshold-gated horizontal pixel-sorting intervals combined with ordered dithering.
fn run_row_sort_dither(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let amt = cfg.glitch_amount.clamp(0.0, 1.0);
    let bias = cfg.threshold.clamp(-0.5, 0.5);
    let step_amp = cfg.pattern_spread.clamp(0.0, 1.0) / (sampler.depth.saturating_sub(1).max(1) as f32);

    let lo_gate = (0.5 - amt * 0.45).clamp(0.02, 0.48);
    let hi_gate = (0.5 + amt * 0.48).clamp(0.52, 0.99);

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let mut line: Vec<[f32; 4]> = pixels[y * w..(y + 1) * w].to_vec();
            let mut x = 0usize;
            while x < w {
                let l = luminance(line[x][0], line[x][1], line[x][2]);
                if l >= lo_gate && l <= hi_gate {
                    let start = x;
                    let max_run = (6.0 + amt * 90.0) as usize;
                    while x < w && (x - start) < max_run {
                        let lx = luminance(line[x][0], line[x][1], line[x][2]);
                        if lx < lo_gate || lx > hi_gate {
                            break;
                        }
                        x += 1;
                    }
                    line[start..x].sort_by(|a, b| {
                        luminance(a[0], a[1], a[2])
                            .partial_cmp(&luminance(b[0], b[1], b[2]))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    });
                } else {
                    x += 1;
                }
            }

            for (xi, p) in line.iter().enumerate() {
                let t = bayer4(xi, y);
                let (chosen, _) = sampler.quantize([p[0], p[1], p[2]], bias + t * step_amp);
                let di = xi * 4;
                row[di] = chosen[0];
                row[di + 1] = chosen[1];
                row[di + 2] = chosen[2];
                row[di + 3] = sampler.alpha_u8(p[3]);
            }
        });
    out
}

/// 10. Channel Desync:
/// Shifts R, G, and B channels spatially before running error diffusion for chromatic misregistration.
fn run_channel_desync(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let shift = (1.0 + cfg.glitch_amount.clamp(0.0, 1.0) * 14.0).round() as i32;
    let rad = cfg.angle.to_radians();
    let dx = (rad.cos() * shift as f32).round() as i32;
    let dy = (rad.sin() * shift as f32).round() as i32;

    let mut work = vec![[0.0f32; 3]; w * h];
    for y in 0..h {
        for x in 0..w {
            let rx = (x as i32 + dx).clamp(0, (w - 1) as i32) as usize;
            let ry = (y as i32 + dy).clamp(0, (h - 1) as i32) as usize;
            let bx = (x as i32 - dx).clamp(0, (w - 1) as i32) as usize;
            let by = (y as i32 - dy).clamp(0, (h - 1) as i32) as usize;
            work[y * w + x] = [
                pixels[ry * w + rx][0],
                pixels[y * w + x][1],
                pixels[by * w + bx][2],
            ];
        }
    }

    let mut out = vec![0u8; w * h * 4];
    let strength = cfg.diffusion_strength.clamp(0.0, 2.0);
    let bias = cfg.threshold.clamp(-0.5, 0.5);

    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            let (chosen, err) = sampler.quantize(work[idx], bias);
            let oi = idx * 4;
            out[oi] = chosen[0];
            out[oi + 1] = chosen[1];
            out[oi + 2] = chosen[2];
            out[oi + 3] = sampler.alpha_u8(pixels[idx][3]);

            if x + 1 < w {
                work[idx + 1][0] = (work[idx + 1][0] + err[0] * 0.45 * strength).clamp(-0.5, 1.5);
                work[idx + 1][1] = (work[idx + 1][1] + err[1] * 0.45 * strength).clamp(-0.5, 1.5);
                work[idx + 1][2] = (work[idx + 1][2] + err[2] * 0.45 * strength).clamp(-0.5, 1.5);
            }
            if y + 1 < h {
                let row_below = (y + 1) * w;
                work[row_below + x][0] = (work[row_below + x][0] + err[0] * 0.35 * strength).clamp(-0.5, 1.5);
                work[row_below + x][1] = (work[row_below + x][1] + err[1] * 0.35 * strength).clamp(-0.5, 1.5);
                work[row_below + x][2] = (work[row_below + x][2] + err[2] * 0.35 * strength).clamp(-0.5, 1.5);
                if x > 0 {
                    work[row_below + x - 1][0] = (work[row_below + x - 1][0] + err[0] * 0.2 * strength).clamp(-0.5, 1.5);
                    work[row_below + x - 1][1] = (work[row_below + x - 1][1] + err[1] * 0.2 * strength).clamp(-0.5, 1.5);
                    work[row_below + x - 1][2] = (work[row_below + x - 1][2] + err[2] * 0.2 * strength).clamp(-0.5, 1.5);
                }
            }
        }
    }
    out
}

/// 11. Threshold Wrap:
/// Modulo-wrapped solarization injected before ordered dithering for psychedelic contour bands.
fn run_threshold_wrap(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let wraps = 1.0 + cfg.glitch_amount.clamp(0.0, 1.0) * 4.5;
    let bias = cfg.threshold.clamp(-0.5, 0.5);
    let step_amp = cfg.pattern_spread.clamp(0.0, 1.0) / (sampler.depth.saturating_sub(1).max(1) as f32);

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let src_row = y * w;
            for x in 0..w {
                let p = pixels[src_row + x];
                let wr = (p[0] * wraps).fract();
                let wg = (p[1] * wraps).fract();
                let wb = (p[2] * wraps).fract();
                let t = bayer4(x, y);
                let (chosen, _) = sampler.quantize([wr, wg, wb], bias + t * step_amp);
                let di = x * 4;
                row[di] = chosen[0];
                row[di + 1] = chosen[1];
                row[di + 2] = chosen[2];
                row[di + 3] = sampler.alpha_u8(p[3]);
            }
        });
    out
}

/// 12. Bit-Crush Diffusion:
/// Hard bit-plane truncation during error propagation yielding jagged 4-bit console banding.
fn run_bit_crush_diffusion(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let mut work: Vec<[f32; 3]> = pixels.iter().map(|p| [p[0], p[1], p[2]]).collect();
    let mut out = vec![0u8; w * h * 4];
    let levels = (16.0 - cfg.glitch_amount.clamp(0.0, 1.0) * 13.0).clamp(2.0, 16.0);
    let strength = cfg.diffusion_strength.clamp(0.0, 2.0);
    let bias = cfg.threshold.clamp(-0.5, 0.5);

    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            let crushed = [
                (work[idx][0] * levels).floor() / levels,
                (work[idx][1] * levels).floor() / levels,
                (work[idx][2] * levels).floor() / levels,
            ];
            let (chosen, err) = sampler.quantize(crushed, bias);
            let oi = idx * 4;
            out[oi] = chosen[0];
            out[oi + 1] = chosen[1];
            out[oi + 2] = chosen[2];
            out[oi + 3] = sampler.alpha_u8(pixels[idx][3]);

            // Quantized error propagation creates staircase glitch steps
            let qerr = [
                (err[0] * 4.0).round() * 0.25 * strength,
                (err[1] * 4.0).round() * 0.25 * strength,
                (err[2] * 4.0).round() * 0.25 * strength,
            ];
            if x + 1 < w {
                work[idx + 1][0] = (work[idx + 1][0] + qerr[0] * 0.5).clamp(-0.5, 1.5);
                work[idx + 1][1] = (work[idx + 1][1] + qerr[1] * 0.5).clamp(-0.5, 1.5);
                work[idx + 1][2] = (work[idx + 1][2] + qerr[2] * 0.5).clamp(-0.5, 1.5);
            }
            if y + 1 < h {
                let ni = (y + 1) * w + x;
                work[ni][0] = (work[ni][0] + qerr[0] * 0.5).clamp(-0.5, 1.5);
                work[ni][1] = (work[ni][1] + qerr[1] * 0.5).clamp(-0.5, 1.5);
                work[ni][2] = (work[ni][2] + qerr[2] * 0.5).clamp(-0.5, 1.5);
            }
        }
    }
    out
}

/// 13. Block Corrupt:
/// Macroblock-aligned displacement and threshold jumps simulating damaged MPEG/JPEG blocks.
fn run_block_corrupt(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let block = cfg.cell_size.clamp(2.0, 32.0).round() as usize;
    let amt = cfg.glitch_amount.clamp(0.0, 1.0);
    let bias = cfg.threshold.clamp(-0.5, 0.5);
    let step_amp = cfg.pattern_spread.clamp(0.0, 1.0) / (sampler.depth.saturating_sub(1).max(1) as f32);

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let by = y / block;
            for x in 0..w {
                let bx = x / block;
                let seed = ((bx as u32).wrapping_mul(73856093)) ^ ((by as u32).wrapping_mul(19349663));
                let r1 = hash_u32(seed);
                let r2 = hash_u32(seed.wrapping_add(17));

                let (sx, sy, blk_bias) = if r1 > (1.0 - amt * 0.45) {
                    let ox = ((r2 - 0.5) * block as f32 * 4.0 * amt).round() as i32;
                    let oy = ((hash_u32(seed.wrapping_add(99)) - 0.5) * block as f32 * 2.0 * amt).round() as i32;
                    (
                        (x as i32 + ox).clamp(0, (w - 1) as i32) as usize,
                        (y as i32 + oy).clamp(0, (h - 1) as i32) as usize,
                        (r2 - 0.5) * 0.42 * amt,
                    )
                } else {
                    (x, y, 0.0)
                };

                let p = pixels[sy * w + sx];
                let t = bayer4(x, y) + blk_bias;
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

/// 14. Signal Interference:
/// Beat-frequency RF carrier waves creating broadcast-static interference patterns.
fn run_signal_interference(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let amt = cfg.glitch_amount.clamp(0.0, 1.0);
    let freq = cfg.glitch_frequency.clamp(0.1, 12.0);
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
                let w1 = (xf * 0.31 * freq + yf * 0.05).sin();
                let w2 = (xf * 0.29 * freq - yf * 0.17 * freq).cos();
                let w3 = ((xf + yf) * 0.13 * freq).sin();
                let carrier = (w1 * w2 + w3 * 0.4) * 0.38 * (0.3 + amt);
                let t = (carrier + bayer4(x, y) * 0.45).clamp(-0.5, 0.5);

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

/// 15. Feedback Echo:
/// Multi-tap long-delay horizontal echo diffusion producing ghosted analog delay trails.
fn run_feedback_echo(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let mut work: Vec<[f32; 3]> = pixels.iter().map(|p| [p[0], p[1], p[2]]).collect();
    let mut out = vec![0u8; w * h * 4];
    let amt = cfg.glitch_amount.clamp(0.0, 1.0);
    let strength = cfg.diffusion_strength.clamp(0.0, 2.0);
    let bias = cfg.threshold.clamp(-0.5, 0.5);
    let delay = (3.0 + cfg.glitch_frequency.clamp(0.1, 12.0) * 1.8).round() as usize;

    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            let (chosen, err) = sampler.quantize(work[idx], bias);
            let oi = idx * 4;
            out[oi] = chosen[0];
            out[oi + 1] = chosen[1];
            out[oi + 2] = chosen[2];
            out[oi + 3] = sampler.alpha_u8(pixels[idx][3]);

            let taps = [
                (1usize, 0.35),
                (delay, 0.38 * amt),
                (delay * 2, 0.24 * amt),
            ];
            for (dx, wt) in taps {
                if x + dx < w {
                    let ni = idx + dx;
                    work[ni][0] = (work[ni][0] + err[0] * wt * strength).clamp(-0.6, 1.6);
                    work[ni][1] = (work[ni][1] + err[1] * wt * strength).clamp(-0.6, 1.6);
                    work[ni][2] = (work[ni][2] + err[2] * wt * strength).clamp(-0.6, 1.6);
                }
            }
            if y + 1 < h {
                let ni = (y + 1) * w + x;
                work[ni][0] = (work[ni][0] + err[0] * 0.28 * strength).clamp(-0.6, 1.6);
                work[ni][1] = (work[ni][1] + err[1] * 0.28 * strength).clamp(-0.6, 1.6);
                work[ni][2] = (work[ni][2] + err[2] * 0.28 * strength).clamp(-0.6, 1.6);
            }
        }
    }
    out
}

/// 16. Pixel Tear:
/// Edge-coupled horizontal VHS tearing slices combined with crisp ordered dithering.
fn run_pixel_tear(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let amt = cfg.glitch_amount.clamp(0.0, 1.0);
    let band_h = (2.0 + cfg.cell_size.clamp(1.0, 24.0)).round() as usize;
    let bias = cfg.threshold.clamp(-0.5, 0.5);
    let step_amp = cfg.pattern_spread.clamp(0.0, 1.0) / (sampler.depth.saturating_sub(1).max(1) as f32);

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let band = y / band_h;
            let r = hash_u32((band as u32).wrapping_mul(1597334677));
            let tear = if r > (1.0 - amt * 0.55) {
                ((hash_u32(band as u32 ^ 0x9e3779b9) - 0.5) * w as f32 * 0.22 * amt).round() as i32
            } else {
                0
            };

            for x in 0..w {
                let sx = (x as i32 + tear).rem_euclid(w as i32) as usize;
                let p = pixels[y * w + sx];
                let t = bayer4(x, y);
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

/// 17. Bitplane XOR:
/// Fractal bitwise XOR coordinate pattern ("Munching Squares") threshold modulation.
fn run_bitplane_xor(
    pixels: &[[f32; 4]],
    w: usize,
    h: usize,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let amt = cfg.glitch_amount.clamp(0.0, 1.0);
    let mask = ((1u32 << (3 + (cfg.glitch_frequency.clamp(0.5, 6.0) as u32).min(5))) - 1).max(7);
    let bias = cfg.threshold.clamp(-0.5, 0.5);
    let step_amp = cfg.pattern_spread.clamp(0.0, 1.0) / (sampler.depth.saturating_sub(1).max(1) as f32);

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let src_row = y * w;
            for x in 0..w {
                let p = pixels[src_row + x];
                let xor_val = (((x as u32) ^ (y as u32)) & mask) as f32 / mask as f32 - 0.5;
                let t = xor_val * (0.4 + amt * 0.6);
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
