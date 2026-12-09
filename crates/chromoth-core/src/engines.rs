use std::f32::consts::{PI, TAU};

use rayon::prelude::*;

use crate::analog_synth_fx::{apply_analog_studio_chain, apply_scan_processor};
use crate::palette::{luminance, PaletteSampler};
use crate::types::{
    AnalogSynthMode, CmykScreenMode, ImageFrame, MosaicStyle, PipelineConfig, RisoPaperStock,
};
use crate::vector_export::SvgExportResult;

#[inline]
fn hash2(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((y as u32).wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(1_442_695_041));
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0x00ff_ffff) as f32 / 16_777_215.0
}

#[inline]
fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn sample_palette_smooth(ramp: &[[f32; 3]], t: f32) -> [f32; 3] {
    if ramp.is_empty() {
        return [t, t, t];
    }
    if ramp.len() == 1 {
        return ramp[0];
    }
    let pos = t.clamp(0.0, 1.0) * (ramp.len() - 1) as f32;
    let i0 = (pos.floor() as usize).min(ramp.len() - 1);
    let i1 = (i0 + 1).min(ramp.len() - 1);
    let f = pos - i0 as f32;
    [
        ramp[i0][0] + (ramp[i1][0] - ramp[i0][0]) * f,
        ramp[i0][1] + (ramp[i1][1] - ramp[i0][1]) * f,
        ramp[i0][2] + (ramp[i1][2] - ramp[i0][2]) * f,
    ]
}

#[inline]
fn paper_stock_rgb(stock: RisoPaperStock) -> [f32; 3] {
    match stock {
        RisoPaperStock::WarmCream | RisoPaperStock::Custom => [0.96, 0.94, 0.89],
        RisoPaperStock::PureWhite => [0.97, 0.97, 0.96],
        RisoPaperStock::Newsprint => [0.89, 0.87, 0.81],
        RisoPaperStock::Kraft => [0.78, 0.67, 0.51],
        RisoPaperStock::Obsidian => [0.045, 0.048, 0.058],
    }
}

pub fn render_direct_frame_scaled(
    adjusted: &[[f32; 4]],
    width: u32,
    height: u32,
    config: &PipelineConfig,
    sampler: &PaletteSampler,
) -> (Vec<u8>, u32, u32) {
    let d = &config.direct;
    let exposure = d.exposure.clamp(-1.5, 1.5);
    let gain = 2.0f32.powf(exposure);
    let sat = d.saturation.clamp(0.0, 2.0);
    let warmth = d.warmth.clamp(-1.0, 1.0);
    let pal_grade = d.palette_grade.clamp(0.0, 1.0);
    let preserve_luma = d.preserve_luma;
    let is_neutral = exposure.abs() < 1e-4
        && (sat - 1.0).abs() < 1e-4
        && warmth.abs() < 1e-4
        && pal_grade < 1e-4;

    let mut out = vec![0u8; (width * height * 4) as usize];
    if is_neutral {
        out.par_chunks_exact_mut(4)
            .zip(adjusted.par_iter())
            .for_each(|(dst, px)| {
                dst[0] = to_u8(px[0]);
                dst[1] = to_u8(px[1]);
                dst[2] = to_u8(px[2]);
                dst[3] = sampler.alpha_u8(px[3]);
            });
        return (out, width, height);
    }

    let r_warm = 1.0 + warmth * 0.16;
    let b_warm = 1.0 - warmth * 0.16;
    let ramp = &sampler.ramp_rgb;

    out.par_chunks_exact_mut(4)
        .zip(adjusted.par_iter())
        .for_each(|(dst, px)| {
            let mut r = (px[0] * gain * r_warm).clamp(0.0, 1.0);
            let mut g = (px[1] * gain).clamp(0.0, 1.0);
            let mut b = (px[2] * gain * b_warm).clamp(0.0, 1.0);

            let luma = luminance(r, g, b);
            if (sat - 1.0).abs() > 1e-4 {
                r = (luma + (r - luma) * sat).clamp(0.0, 1.0);
                g = (luma + (g - luma) * sat).clamp(0.0, 1.0);
                b = (luma + (b - luma) * sat).clamp(0.0, 1.0);
            }

            if pal_grade > 1e-4 {
                let graded = sample_palette_smooth(ramp, luma);
                let (gr, gg, gb) = if preserve_luma {
                    let g_luma = luminance(graded[0], graded[1], graded[2]).max(0.05);
                    let scale = (0.35 + 0.65 * (luma / g_luma)).clamp(0.45, 1.65);
                    (
                        (graded[0] * scale).clamp(0.0, 1.0),
                        (graded[1] * scale).clamp(0.0, 1.0),
                        (graded[2] * scale).clamp(0.0, 1.0),
                    )
                } else {
                    (graded[0], graded[1], graded[2])
                };
                r = r + (gr - r) * pal_grade;
                g = g + (gg - g) * pal_grade;
                b = b + (gb - b) * pal_grade;
            }

            dst[0] = to_u8(r);
            dst[1] = to_u8(g);
            dst[2] = to_u8(b);
            dst[3] = sampler.alpha_u8(px[3]);
        });

    (out, width, height)
}

pub fn render_analog_synth_frame_scaled(
    adjusted: &[[f32; 4]],
    width: u32,
    height: u32,
    config: &PipelineConfig,
    sampler: &PaletteSampler,
    frame_index: u32,
    spatial_scale: f32,
) -> (Vec<u8>, u32, u32) {
    let s = &config.analog_synth;
    let total_frames = config.timeline.total_frames.max(1);
    let phase = (frame_index % total_frames) as f32 / total_frames as f32 * TAU;

    let osc_mix = s.osc_mix.clamp(0.0, 1.0);
    let osc_freq = s.osc_freq.clamp(1.0, 24.0);
    let wf = width.max(1) as f32;
    let hf = height.max(1) as f32;

    let mut rgba = vec![0u8; (width * height * 4) as usize];
    rgba.par_chunks_exact_mut((width * 4) as usize)
        .enumerate()
        .for_each(|(y, row)| {
            let v = y as f32 / hf;
            for x in 0..width as usize {
                let px = adjusted[y * width as usize + x];
                let mut r = px[0];
                let mut g = px[1];
                let mut b = px[2];

                if osc_mix > 0.005
                    && (s.mode == AnalogSynthMode::Oscillator
                        || s.mode == AnalogSynthMode::RuttEtra
                        || s.mode == AnalogSynthMode::PaikAbe)
                {
                    let u = x as f32 / wf;
                    let luma = luminance(r, g, b);
                    let fm = (u * osc_freq * TAU + luma * 4.2 + phase).sin();
                    let carrier = (v * osc_freq * 0.75 * TAU - phase + fm * 1.4).sin() * 0.5 + 0.5;
                    let strength = if s.mode == AnalogSynthMode::Oscillator {
                        osc_mix
                    } else {
                        osc_mix * 0.35
                    };
                    let wave_col = if s.sync_palette {
                        sample_palette_smooth(&sampler.ramp_rgb, (luma * 0.55 + carrier * 0.45).clamp(0.0, 1.0))
                    } else {
                        [
                            (0.5 + 0.5 * (carrier * TAU).sin()),
                            (0.5 + 0.5 * (carrier * TAU + 2.09).sin()),
                            (0.5 + 0.5 * (carrier * TAU + 4.18).sin()),
                        ]
                    };
                    r = (r * (1.0 - strength) + wave_col[0] * strength).clamp(0.0, 1.0);
                    g = (g * (1.0 - strength) + wave_col[1] * strength).clamp(0.0, 1.0);
                    b = (b * (1.0 - strength) + wave_col[2] * strength).clamp(0.0, 1.0);
                }

                let idx = x * 4;
                row[idx] = to_u8(r);
                row[idx + 1] = to_u8(g);
                row[idx + 2] = to_u8(b);
                row[idx + 3] = sampler.alpha_u8(px[3]);
            }
        });

    let mut frame = ImageFrame {
        width,
        height,
        rgba,
    };

    let layer_params = match s.mode {
        AnalogSynthMode::RuttEtra | AnalogSynthMode::Oscillator => {
            crate::types::EffectParams::ScanProcessor {
                axis: s.scan_axis,
                lines: s.scan_lines.clamp(24, 240),
                elevation: s.elevation.clamp(0.0, 2.0),
                tilt_x: s.tilt_x.clamp(-45.0, 45.0),
                tilt_y: s.tilt_y.clamp(-45.0, 45.0),
                line_width: 1.35,
                beam_glow: s.beam_glow.clamp(0.0, 2.0),
                occlusion: 0.78,
                color_mode: if s.sync_palette && s.mode == AnalogSynthMode::Oscillator {
                    crate::types::ScanColorMode::PaletteRamp
                } else {
                    s.color_mode
                },
                bg_dim: 0.08,
            }
        }
        AnalogSynthMode::PaikAbe => crate::types::EffectParams::AnalogStudioChain {
            tube_light: s.tube_drive.clamp(0.2, 3.0),
            tube_lag: 0.0,
            delay_outline: s.delay_outline.clamp(0.0, 1.0),
            colourizer: s.colourizer.clamp(0.0, 1.0),
            sync_palette: s.sync_palette,
            tape_copies: 1,
            carrier_comets: 0.18,
            tube_lines: 260,
            refilm_exposure: 2.2,
            lens_aperture: 0.08,
        },
        AnalogSynthMode::StudioChain => crate::types::EffectParams::AnalogStudioChain {
            tube_light: s.tube_drive.clamp(0.2, 3.0),
            tube_lag: 0.0,
            delay_outline: s.delay_outline.clamp(0.0, 1.0),
            colourizer: s.colourizer.clamp(0.0, 1.0),
            sync_palette: s.sync_palette,
            tape_copies: 3,
            carrier_comets: 0.55,
            tube_lines: s.scan_lines.clamp(80, 360),
            refilm_exposure: 6.5,
            lens_aperture: 0.32,
        },
    };

    let synth_layer = crate::types::EffectLayer {
        id: "__analog_synth_engine".into(),
        enabled: true,
        mix: 1.0,
        params: layer_params,
    };
    #[cfg(feature = "gpu")]
    let ran_gpu = if crate::gpu_bridge::should_use_gpu_for_size(frame.width, frame.height) {
        crate::gpu_bridge::run_gpu_effect_segment(
            &mut frame,
            std::slice::from_ref(&synth_layer),
            &[0],
            frame_index,
            total_frames,
            spatial_scale,
            None,
            &sampler.ramp_u8,
        )
        .is_ok()
    } else {
        false
    };
    #[cfg(not(feature = "gpu"))]
    let ran_gpu = false;
    if !ran_gpu {
        match synth_layer.params {
            crate::types::EffectParams::ScanProcessor {
                axis,
                lines,
                elevation,
                tilt_x,
                tilt_y,
                line_width,
                beam_glow,
                occlusion,
                color_mode,
                bg_dim,
            } => apply_scan_processor(
                &mut frame,
                axis,
                lines,
                elevation,
                tilt_x,
                tilt_y,
                line_width,
                beam_glow,
                occlusion,
                color_mode,
                bg_dim,
                &sampler.ramp_u8,
                spatial_scale,
            ),
            crate::types::EffectParams::AnalogStudioChain {
                tube_light,
                tube_lag,
                delay_outline,
                colourizer,
                sync_palette,
                tape_copies,
                carrier_comets,
                tube_lines,
                refilm_exposure,
                lens_aperture,
            } => apply_analog_studio_chain(
                &mut frame,
                tube_light,
                tube_lag,
                delay_outline,
                colourizer,
                sync_palette,
                tape_copies,
                carrier_comets,
                tube_lines,
                refilm_exposure,
                lens_aperture,
                frame_index,
                total_frames,
                &sampler.ramp_u8,
                None,
                spatial_scale,
            ),
            _ => {}
        }
    }

    (frame.rgba, width, height)
}

pub fn render_cmyk_press_frame_scaled(
    adjusted: &[[f32; 4]],
    width: u32,
    height: u32,
    config: &PipelineConfig,
    sampler: &PaletteSampler,
    spatial_scale: f32,
) -> (Vec<u8>, u32, u32) {
    let c = &config.cmyk_press;
    let s = spatial_scale.max(0.15);
    let lpi = c.lpi.clamp(16.0, 140.0);
    let period = (600.0 / lpi * s).clamp(2.2, 64.0);
    let dot_gain = c.dot_gain.clamp(0.0, 1.0);
    let misreg = c.misregistration.clamp(0.0, 10.0) * s;
    let key_black = c.key_black.clamp(0.0, 1.0);
    let grain = c.paper_grain.clamp(0.0, 1.0);
    let paper = paper_stock_rgb(c.paper_stock);
    let dark_paper = luminance(paper[0], paper[1], paper[2]) < 0.25;

    let base_angles = [
        (15.0 + c.angle_offset).to_radians(),
        (75.0 + c.angle_offset).to_radians(),
        (0.0 + c.angle_offset).to_radians(),
        (45.0 + c.angle_offset).to_radians(),
    ];
    let plate_offsets = [
        (-0.85 * misreg, -0.35 * misreg),
        (0.95 * misreg, 0.45 * misreg),
        (-0.30 * misreg, 0.85 * misreg),
        (0.0, 0.0),
    ];

    let inks: [[f32; 3]; 4] = if c.sync_palette && sampler.ramp_rgb.len() >= 2 {
        [
            sample_palette_smooth(&sampler.ramp_rgb, 0.22),
            sample_palette_smooth(&sampler.ramp_rgb, 0.55),
            sample_palette_smooth(&sampler.ramp_rgb, 0.85),
            sample_palette_smooth(&sampler.ramp_rgb, 0.04),
        ]
    } else {
        [
            [0.02, 0.64, 0.89],
            [0.91, 0.11, 0.52],
            [0.98, 0.86, 0.06],
            [0.08, 0.08, 0.09],
        ]
    };

    let sample_src = |fx: f32, fy: f32| -> [f32; 4] {
        let ix = (fx.round() as i32).clamp(0, width as i32 - 1) as usize;
        let iy = (fy.round() as i32).clamp(0, height as i32 - 1) as usize;
        adjusted[iy * width as usize + ix]
    };

    let plate_sc: [(f32, f32); 4] = [
        base_angles[0].sin_cos(),
        base_angles[1].sin_cos(),
        base_angles[2].sin_cos(),
        base_angles[3].sin_cos(),
    ];
    let has_misreg = misreg > 1e-4;

    let screen_cov = |plate: usize, x: f32, y: f32, density: f32| -> f32 {
        let d = (density + dot_gain * 0.42 * density * (1.0 - density)).clamp(0.0, 1.0);
        if d <= 0.004 {
            return 0.0;
        }
        if d >= 0.996 {
            return 1.0;
        }
        let (sa, ca) = plate_sc[plate];
        let rx = x * ca - y * sa;
        let ry = x * sa + y * ca;

        match c.screen {
            CmykScreenMode::Rosette => {
                let gx = (rx / period).rem_euclid(1.0) - 0.5;
                let gy = (ry / period).rem_euclid(1.0) - 0.5;
                let dist = gx.hypot(gy);
                let radius = (d * 0.56).sqrt();
                let aa = (0.75 / period).clamp(0.03, 0.22);
                1.0 - smoothstep(radius - aa, radius + aa, dist)
            }
            CmykScreenMode::Stochastic => {
                let cell = (period * 0.36).max(1.5);
                let cx = (x / cell).floor() as i32;
                let cy = (y / cell).floor() as i32;
                let h = hash2(cx, cy, 911 + plate as u32 * 317);
                let h2 = hash2(cx + 1, cy - 1, 1301 + plate as u32 * 193);
                let thresh = h * 0.72 + h2 * 0.28;
                smoothstep(thresh - 0.08, thresh + 0.08, d)
            }
            CmykScreenMode::Engraving => {
                let line_pos = ((ry / period).rem_euclid(1.0) - 0.5).abs() * 2.0;
                let wave = (rx / (period * 3.5)).sin() * 0.08;
                let aa = (1.1 / period).clamp(0.04, 0.25);
                1.0 - smoothstep(d - aa, d + aa, (line_pos + wave).clamp(0.0, 1.0))
            }
            CmykScreenMode::CrossEngrave => {
                let l1 = ((ry / period).rem_euclid(1.0) - 0.5).abs() * 2.0;
                let l2 = ((rx / period).rem_euclid(1.0) - 0.5).abs() * 2.0;
                let aa = (1.1 / period).clamp(0.04, 0.25);
                let stroke1 = 1.0 - smoothstep(d * 1.1 - aa, d * 1.1 + aa, l1);
                let d2 = ((d - 0.38) * 1.45).clamp(0.0, 1.0);
                let stroke2 = 1.0 - smoothstep(d2 - aa, d2 + aa, l2);
                stroke1.max(stroke2)
            }
        }
    };

    let mut out = vec![0u8; (width * height * 4) as usize];
    out.par_chunks_exact_mut((width * 4) as usize)
        .enumerate()
        .for_each(|(y, row)| {
            let yf = y as f32;
            for x in 0..width as usize {
                let xf = x as f32;
                let base_px = adjusted[y * width as usize + x];
                let g_noise = (hash2(x as i32, y as i32, 777) - 0.5) * 0.09 * grain;
                let mut r = (paper[0] + g_noise).clamp(0.0, 1.0);
                let mut g = (paper[1] + g_noise * 0.95).clamp(0.0, 1.0);
                let mut b = (paper[2] + g_noise * 0.90).clamp(0.0, 1.0);

                let plates = if !has_misreg {
                    let sr = base_px[0].clamp(0.0, 1.0);
                    let sg = base_px[1].clamp(0.0, 1.0);
                    let sb = base_px[2].clamp(0.0, 1.0);
                    let k = (1.0 - sr.max(sg).max(sb)) * key_black;
                    let denom = (1.0 - k).max(0.02);
                    [
                        ((1.0 - sr - k) / denom).clamp(0.0, 1.0),
                        ((1.0 - sg - k) / denom).clamp(0.0, 1.0),
                        ((1.0 - sb - k) / denom).clamp(0.0, 1.0),
                        k.clamp(0.0, 1.0),
                    ]
                } else {
                    let mut pl = [0.0f32; 4];
                    for p in 0..4 {
                        let (ox, oy) = plate_offsets[p];
                        let sp = sample_src(xf + ox, yf + oy);
                        let sr = sp[0].clamp(0.0, 1.0);
                        let sg = sp[1].clamp(0.0, 1.0);
                        let sb = sp[2].clamp(0.0, 1.0);
                        let k = (1.0 - sr.max(sg).max(sb)) * key_black;
                        let denom = (1.0 - k).max(0.02);
                        pl[p] = match p {
                            0 => ((1.0 - sr - k) / denom).clamp(0.0, 1.0),
                            1 => ((1.0 - sg - k) / denom).clamp(0.0, 1.0),
                            2 => ((1.0 - sb - k) / denom).clamp(0.0, 1.0),
                            _ => k.clamp(0.0, 1.0),
                        };
                    }
                    pl
                };

                for p in 0..4 {
                    let cov = screen_cov(p, xf, yf, plates[p]);
                    if cov > 1e-4 {
                        let ink = inks[p];
                        if dark_paper {
                            let lift = 1.0 - plates[p];
                            r = (r + ink[0] * cov * (0.45 + 0.55 * lift)).clamp(0.0, 1.0);
                            g = (g + ink[1] * cov * (0.45 + 0.55 * lift)).clamp(0.0, 1.0);
                            b = (b + ink[2] * cov * (0.45 + 0.55 * lift)).clamp(0.0, 1.0);
                        } else {
                            r *= 1.0 - cov * (1.0 - ink[0]);
                            g *= 1.0 - cov * (1.0 - ink[1]);
                            b *= 1.0 - cov * (1.0 - ink[2]);
                        }
                    }
                }

                let idx = x * 4;
                row[idx] = to_u8(r);
                row[idx + 1] = to_u8(g);
                row[idx + 2] = to_u8(b);
                row[idx + 3] = sampler.alpha_u8(base_px[3]);
            }
        });

    (out, width, height)
}

struct MosaicGrid {
    cols: usize,
    rows: usize,
    cell: f32,
    seeds: Vec<[f32; 2]>,
    colors: Vec<[f32; 3]>,
}

fn build_mosaic_grid(
    adjusted: &[[f32; 4]],
    width: u32,
    height: u32,
    cell_px: f32,
    jitter: f32,
    edge_adapt: f32,
    seed: u32,
    sync_palette: bool,
    sampler: &PaletteSampler,
) -> MosaicGrid {
    let wf = width as f32;
    let hf = height as f32;
    let cell = cell_px.clamp(4.0, 192.0);
    let cols = ((wf / cell).ceil() as usize).max(2) + 2;
    let rows = ((hf / cell).ceil() as usize).max(2) + 2;

    let sample_luma = |x: i32, y: i32| -> f32 {
        let ix = x.clamp(0, width as i32 - 1) as usize;
        let iy = y.clamp(0, height as i32 - 1) as usize;
        let p = adjusted[iy * width as usize + ix];
        luminance(p[0], p[1], p[2])
    };

    let mut seeds = vec![[0.0f32; 2]; cols * rows];
    let mut colors = vec![[0.0f32; 3]; cols * rows];

    seeds
        .par_chunks_exact_mut(cols)
        .zip(colors.par_chunks_exact_mut(cols))
        .enumerate()
        .for_each(|(gy, (seed_row, col_row))| {
            let border_y = gy == 0 || gy == rows - 1;
            for gx in 0..cols {
                let border_x = gx == 0 || gx == cols - 1;
                let base_x = (gx as f32 - 0.5) * cell;
                let base_y = (gy as f32 - 0.5) * cell;
                let hx = hash2(gx as i32, gy as i32, seed.wrapping_add(17));
                let hy = hash2(gx as i32, gy as i32, seed.wrapping_add(109));
                let mut sx = base_x + (hx - 0.5) * jitter * 0.72 * cell;
                let mut sy = base_y + (hy - 0.5) * jitter * 0.72 * cell;

                if edge_adapt > 0.02 && !border_x && !border_y {
                    let mut best_g = -1.0f32;
                    let mut best_x = sx;
                    let mut best_y = sy;
                    let step = (cell * 0.24).max(1.5);
                    for oy in -1..=1 {
                        for ox in -1..=1 {
                            let tx = sx + ox as f32 * step;
                            let ty = sy + oy as f32 * step;
                            let ix = tx.round() as i32;
                            let iy = ty.round() as i32;
                            let gx_l = sample_luma(ix + 2, iy) - sample_luma(ix - 2, iy);
                            let gy_l = sample_luma(ix, iy + 2) - sample_luma(ix, iy - 2);
                            let mag = gx_l.hypot(gy_l);
                            if mag > best_g {
                                best_g = mag;
                                best_x = tx;
                                best_y = ty;
                            }
                        }
                    }
                    sx += (best_x - sx) * edge_adapt;
                    sy += (best_y - sy) * edge_adapt;
                }

                let max_disp = cell * 0.46;
                sx = sx.clamp(base_x - max_disp, base_x + max_disp);
                sy = sy.clamp(base_y - max_disp, base_y + max_disp);
                if gx == 0 {
                    sx = sx.min(-0.25 * cell);
                } else if gx == cols - 1 {
                    sx = sx.max(wf + 0.25 * cell);
                }
                if gy == 0 {
                    sy = sy.min(-0.25 * cell);
                } else if gy == rows - 1 {
                    sy = sy.max(hf + 0.25 * cell);
                }

                seed_row[gx] = [sx, sy];

                let ix = sx.round() as i32;
                let iy = sy.round() as i32;
                let rad = (cell * 0.22).round() as i32;
                let taps = [(0, 0), (-rad, 0), (rad, 0), (0, -rad), (0, rad)];
                let mut cr = 0.0f32;
                let mut cg = 0.0f32;
                let mut cb = 0.0f32;
                for (dx, dy) in taps {
                    let tx = (ix + dx).clamp(0, width as i32 - 1) as usize;
                    let ty = (iy + dy).clamp(0, height as i32 - 1) as usize;
                    let p = adjusted[ty * width as usize + tx];
                    cr += p[0];
                    cg += p[1];
                    cb += p[2];
                }
                let mut rgb = [cr * 0.2, cg * 0.2, cb * 0.2];
                if sync_palette {
                    let (q, _) = sampler.quantize(rgb, 0.0);
                    rgb = [q[0] as f32 / 255.0, q[1] as f32 / 255.0, q[2] as f32 / 255.0];
                }
                col_row[gx] = rgb;
            }
        });

    MosaicGrid {
        cols,
        rows,
        cell,
        seeds,
        colors,
    }
}

pub fn render_mosaic_frame_scaled(
    adjusted: &[[f32; 4]],
    width: u32,
    height: u32,
    config: &PipelineConfig,
    sampler: &PaletteSampler,
    spatial_scale: f32,
) -> (Vec<u8>, u32, u32) {
    let m = &config.mosaic;
    let s = spatial_scale.max(0.15);
    let cell = (m.cell_size.clamp(8.0, 96.0) * s).clamp(4.0, 192.0);
    let jitter = m.jitter.clamp(0.0, 1.0);
    let edge_adapt = m.edge_adapt.clamp(0.0, 1.0);
    let grout_w = m.grout_width.clamp(0.0, 6.0) * s;
    let grout_rgb = [
        m.grout_color[0] as f32 / 255.0,
        m.grout_color[1] as f32 / 255.0,
        m.grout_color[2] as f32 / 255.0,
    ];
    let bevel = m.bevel.clamp(0.0, 1.0);

    let mut out = vec![0u8; (width * height * 4) as usize];

    if m.style == MosaicStyle::Isometric {
        let hex_r = cell * 0.85;
        let dx_step = hex_r * 1.7320508;
        let dy_step = hex_r * 1.5;

        out.par_chunks_exact_mut((width * 4) as usize)
            .enumerate()
            .for_each(|(y, row)| {
                let yf = y as f32;
                for x in 0..width as usize {
                    let xf = x as f32;
                    let base_px = adjusted[y * width as usize + x];

                    let row_i = (yf / dy_step).round() as i32;
                    let mut best_d = f32::MAX;
                    let mut best_cx = 0.0f32;
                    let mut best_cy = 0.0f32;
                    for dr in -1..=1 {
                        let rr = row_i + dr;
                        let x_off = if rr.rem_euclid(2) == 1 { dx_step * 0.5 } else { 0.0 };
                        let col_i = ((xf - x_off) / dx_step).round() as i32;
                        for dc in -1..=1 {
                            let cc = col_i + dc;
                            let cx = cc as f32 * dx_step + x_off;
                            let cy = rr as f32 * dy_step;
                            let d = (xf - cx).hypot(yf - cy);
                            if d < best_d {
                                best_d = d;
                                best_cx = cx;
                                best_cy = cy;
                            }
                        }
                    }

                    let lx = xf - best_cx;
                    let ly = yf - best_cy;
                    let ang = ly.atan2(lx);
                    let (face_id, shade, off_x, off_y) = if ang >= -5.0 * PI / 6.0 && ang < -PI / 6.0 {
                        (0, 1.0 + 0.22 * bevel, 0.0, -hex_r * 0.42)
                    } else if ang >= -PI / 6.0 && ang < PI / 2.0 {
                        (1, 1.0 - 0.14 * bevel, hex_r * 0.36, hex_r * 0.22)
                    } else {
                        (2, 1.0 - 0.30 * bevel, -hex_r * 0.36, hex_r * 0.22)
                    };

                    let seam_a = (ly - lx * 0.57735).abs() * 0.866025;
                    let seam_b = (ly + lx * 0.57735).abs() * 0.866025;
                    let seam_c = if ly > 0.0 { lx.abs() } else { f32::MAX };
                    let inner_edge = seam_a.min(seam_b).min(seam_c);
                    let outer_d = (lx.abs() * 0.866025 + ly.abs() * 0.5).max(lx.abs());
                    let outer_edge = (hex_r * 0.866025 - outer_d).abs();
                    let edge_dist = inner_edge.min(outer_edge);

                    let sx = (best_cx + off_x).round().clamp(0.0, width as f32 - 1.0) as usize;
                    let sy = (best_cy + off_y).round().clamp(0.0, height as f32 - 1.0) as usize;
                    let sp = adjusted[sy * width as usize + sx];
                    let mut rgb = [sp[0], sp[1], sp[2]];
                    if m.sync_palette {
                        let (q, _) = sampler.quantize(rgb, 0.0);
                        rgb = [q[0] as f32 / 255.0, q[1] as f32 / 255.0, q[2] as f32 / 255.0];
                    }

                    let mut r = (rgb[0] * shade).clamp(0.0, 1.0);
                    let mut g = (rgb[1] * shade).clamp(0.0, 1.0);
                    let mut b = (rgb[2] * shade).clamp(0.0, 1.0);

                    if bevel > 0.05 && face_id == 0 && edge_dist < grout_w + 2.0 * s {
                        let rim = (1.0 - (edge_dist / (grout_w + 2.0 * s)).clamp(0.0, 1.0)) * 0.18 * bevel;
                        r = (r + rim).clamp(0.0, 1.0);
                        g = (g + rim).clamp(0.0, 1.0);
                        b = (b + rim).clamp(0.0, 1.0);
                    }

                    if grout_w > 0.05 {
                        let gm = 1.0 - smoothstep(grout_w * 0.55, grout_w * 0.55 + 1.0, edge_dist);
                        r = r + (grout_rgb[0] - r) * gm;
                        g = g + (grout_rgb[1] - g) * gm;
                        b = b + (grout_rgb[2] - b) * gm;
                    }

                    let idx = x * 4;
                    row[idx] = to_u8(r);
                    row[idx + 1] = to_u8(g);
                    row[idx + 2] = to_u8(b);
                    row[idx + 3] = sampler.alpha_u8(base_px[3]);
                }
            });

        return (out, width, height);
    }

    let grid = build_mosaic_grid(
        adjusted,
        width,
        height,
        cell,
        jitter,
        edge_adapt,
        m.seed,
        m.sync_palette,
        sampler,
    );

    if m.style == MosaicStyle::Delaunay {
        let q_cols = grid.cols - 1;
        let q_rows = grid.rows - 1;
        let tri_count = q_cols * q_rows * 2;
        let mut tri_verts = vec![[[0.0f32; 2]; 3]; tri_count];
        let mut tri_cols = vec![[0.0f32; 3]; tri_count];
        let mut tri_shade = vec![1.0f32; tri_count];

        let sample_rgb = |fx: f32, fy: f32| -> [f32; 3] {
            let ix = fx.round().clamp(0.0, width as f32 - 1.0) as usize;
            let iy = fy.round().clamp(0.0, height as f32 - 1.0) as usize;
            let p = adjusted[iy * width as usize + ix];
            [p[0], p[1], p[2]]
        };

        for qy in 0..q_rows {
            for qx in 0..q_cols {
                let p00 = grid.seeds[qy * grid.cols + qx];
                let p10 = grid.seeds[qy * grid.cols + qx + 1];
                let p01 = grid.seeds[(qy + 1) * grid.cols + qx];
                let p11 = grid.seeds[(qy + 1) * grid.cols + qx + 1];
                let c00 = grid.colors[qy * grid.cols + qx];
                let c10 = grid.colors[qy * grid.cols + qx + 1];
                let c01 = grid.colors[(qy + 1) * grid.cols + qx];
                let c11 = grid.colors[(qy + 1) * grid.cols + qx + 1];
                let d_main = (c00[0] - c11[0]).abs() + (c00[1] - c11[1]).abs() + (c00[2] - c11[2]).abs();
                let d_alt = (c10[0] - c01[0]).abs() + (c10[1] - c01[1]).abs() + (c10[2] - c01[2]).abs();

                let tris = if d_main <= d_alt {
                    [[p00, p10, p11], [p00, p11, p01]]
                } else {
                    [[p00, p10, p01], [p10, p11, p01]]
                };

                for (k, tri) in tris.iter().enumerate() {
                    let tid = (qy * q_cols + qx) * 2 + k;
                    tri_verts[tid] = *tri;
                    let cx = (tri[0][0] + tri[1][0] + tri[2][0]) / 3.0;
                    let cy = (tri[0][1] + tri[1][1] + tri[2][1]) / 3.0;
                    let mut rgb = sample_rgb(cx, cy);
                    if m.sync_palette {
                        let (q, _) = sampler.quantize(rgb, 0.0);
                        rgb = [q[0] as f32 / 255.0, q[1] as f32 / 255.0, q[2] as f32 / 255.0];
                    }
                    tri_cols[tid] = rgb;
                    let h = hash2(qx as i32 * 2 + k as i32, qy as i32, m.seed.wrapping_add(503));
                    tri_shade[tid] = 1.0 + (h - 0.5) * 0.28 * bevel;
                }
            }
        }

        out.par_chunks_exact_mut((width * 4) as usize)
            .enumerate()
            .for_each(|(y, row)| {
                let yf = y as f32;
                let base_qy = ((yf / grid.cell) + 0.5).floor() as i32;
                for x in 0..width as usize {
                    let xf = x as f32;
                    let base_qx = ((xf / grid.cell) + 0.5).floor() as i32;
                    let base_px = adjusted[y * width as usize + x];
                    let mut hit_col = [base_px[0], base_px[1], base_px[2]];
                    let mut edge_dist = f32::MAX;

                    'search: for dqy in -1..=1 {
                        let qy = base_qy + dqy;
                        if qy < 0 || qy >= q_rows as i32 {
                            continue;
                        }
                        for dqx in -1..=1 {
                            let qx = base_qx + dqx;
                            if qx < 0 || qx >= q_cols as i32 {
                                continue;
                            }
                            for k in 0..2 {
                                let tid = (qy as usize * q_cols + qx as usize) * 2 + k;
                                let [a, b, c_pt] = tri_verts[tid];
                                let v0x = b[0] - a[0];
                                let v0y = b[1] - a[1];
                                let v1x = c_pt[0] - a[0];
                                let v1y = c_pt[1] - a[1];
                                let denom = v0x * v1y - v0y * v1x;
                                if denom.abs() < 1e-4 {
                                    continue;
                                }
                                let px = xf - a[0];
                                let py = yf - a[1];
                                let u = (px * v1y - py * v1x) / denom;
                                let v = (v0x * py - v0y * px) / denom;
                                if u >= -0.002 && v >= -0.002 && (u + v) <= 1.002 {
                                    let sh = tri_shade[tid];
                                    let tc = tri_cols[tid];
                                    hit_col = [
                                        (tc[0] * sh).clamp(0.0, 1.0),
                                        (tc[1] * sh).clamp(0.0, 1.0),
                                        (tc[2] * sh).clamp(0.0, 1.0),
                                    ];
                                    let area2 = denom.abs();
                                    let d_ab = area2 * (1.0 - u - v).max(0.0) / (c_pt[0] - b[0]).hypot(c_pt[1] - b[1]).max(1.0);
                                    let d_bc = area2 * u.max(0.0) / v1x.hypot(v1y).max(1.0);
                                    let d_ca = area2 * v.max(0.0) / v0x.hypot(v0y).max(1.0);
                                    edge_dist = d_ab.min(d_bc).min(d_ca);
                                    break 'search;
                                }
                            }
                        }
                    }

                    let mut r = hit_col[0];
                    let mut g = hit_col[1];
                    let mut b = hit_col[2];
                    if grout_w > 0.05 && edge_dist < grout_w + 1.5 {
                        let gm = 1.0 - smoothstep(grout_w * 0.5, grout_w * 0.5 + 1.0, edge_dist);
                        r = r + (grout_rgb[0] - r) * gm;
                        g = g + (grout_rgb[1] - g) * gm;
                        b = b + (grout_rgb[2] - b) * gm;
                    }

                    let idx = x * 4;
                    row[idx] = to_u8(r);
                    row[idx + 1] = to_u8(g);
                    row[idx + 2] = to_u8(b);
                    row[idx + 3] = sampler.alpha_u8(base_px[3]);
                }
            });

        return (out, width, height);
    }

    let is_stained = m.style == MosaicStyle::StainedGlass;
    let effective_grout = if is_stained {
        (grout_w.max(1.2 * s)) * 1.25
    } else {
        grout_w
    };

    out.par_chunks_exact_mut((width * 4) as usize)
        .enumerate()
        .for_each(|(y, row)| {
            let yf = y as f32;
            let cy_base = ((yf / grid.cell) + 0.5).floor() as i32;
            for x in 0..width as usize {
                let xf = x as f32;
                let cx_base = ((xf / grid.cell) + 0.5).floor() as i32;
                let base_px = adjusted[y * width as usize + x];

                let mut d1 = f32::MAX;
                let mut d2 = f32::MAX;
                let mut id1 = 0usize;
                let mut seed1 = [xf, yf];
                let mut seed2 = [xf, yf];

                for oy in -1..=1 {
                    let gy = cy_base + oy;
                    if gy < 0 || gy >= grid.rows as i32 {
                        continue;
                    }
                    for ox in -1..=1 {
                        let gx = cx_base + ox;
                        if gx < 0 || gx >= grid.cols as i32 {
                            continue;
                        }
                        let idx = gy as usize * grid.cols + gx as usize;
                        let sp = grid.seeds[idx];
                        let dist = (xf - sp[0]).hypot(yf - sp[1]);
                        if dist < d1 {
                            d2 = d1;
                            seed2 = seed1;
                            d1 = dist;
                            id1 = idx;
                            seed1 = sp;
                        } else if dist < d2 {
                            d2 = dist;
                            seed2 = sp;
                        }
                    }
                }

                let bx = seed2[0] - seed1[0];
                let by = seed2[1] - seed1[1];
                let blen = bx.hypot(by).max(1e-4);
                let mx = 0.5 * (seed1[0] + seed2[0]);
                let my = 0.5 * (seed1[1] + seed2[1]);
                let edge_dist = ((mx - xf) * bx + (my - yf) * by).abs() / blen;

                let col = grid.colors[id1];
                let mut r = col[0];
                let mut g = col[1];
                let mut b = col[2];

                if is_stained {
                    let rel_x = (xf - seed1[0]) / grid.cell;
                    let rel_y = (yf - seed1[1]) / grid.cell;
                    let ripple = ((rel_x * 9.0 + rel_y * 6.0).sin() * 0.06 + (rel_y * 11.0).cos() * 0.04) * bevel;
                    let center_glow = (1.0 - (d1 / (grid.cell * 0.72)).clamp(0.0, 1.0)) * 0.24 * bevel;
                    let edge_nx = bx / blen;
                    let edge_ny = by / blen;
                    let rim_band = 1.0 - smoothstep(effective_grout * 0.5, effective_grout * 0.5 + 4.0 * s, edge_dist);
                    let rim_lit = (-edge_nx * 0.7 - edge_ny * 0.7) * rim_band * 0.36 * bevel;
                    let luma = luminance(r, g, b);
                    let sat_boost = 1.0 + 0.28 * bevel;
                    r = (luma + (r - luma) * sat_boost + center_glow + ripple + rim_lit).clamp(0.0, 1.0);
                    g = (luma + (g - luma) * sat_boost + center_glow + ripple + rim_lit).clamp(0.0, 1.0);
                    b = (luma + (b - luma) * sat_boost + center_glow + ripple + rim_lit).clamp(0.0, 1.0);
                } else if bevel > 0.02 {
                    let edge_nx = bx / blen;
                    let edge_ny = by / blen;
                    let rim_band = 1.0 - smoothstep(effective_grout * 0.5, effective_grout * 0.5 + 3.0 * s, edge_dist);
                    let rim_lit = (-edge_nx * 0.65 - edge_ny * 0.75) * rim_band * 0.28 * bevel;
                    r = (r + rim_lit).clamp(0.0, 1.0);
                    g = (g + rim_lit).clamp(0.0, 1.0);
                    b = (b + rim_lit).clamp(0.0, 1.0);
                }

                if effective_grout > 0.05 {
                    let gm = 1.0 - smoothstep(effective_grout * 0.5, effective_grout * 0.5 + 1.1, edge_dist);
                    r = r + (grout_rgb[0] - r) * gm;
                    g = g + (grout_rgb[1] - g) * gm;
                    b = b + (grout_rgb[2] - b) * gm;
                }

                let idx = x * 4;
                row[idx] = to_u8(r);
                row[idx + 1] = to_u8(g);
                row[idx + 2] = to_u8(b);
                row[idx + 3] = sampler.alpha_u8(base_px[3]);
            }
        });

    (out, width, height)
}

pub fn export_mosaic_to_svg(
    source: &ImageFrame,
    config: &PipelineConfig,
    extra_palettes: &[crate::types::Palette],
) -> Result<SvgExportResult, crate::types::DitherError> {
    let sampler = PaletteSampler::from_config_with_palettes(&config.color, extra_palettes)?;
    let adjusted = crate::adjust::apply_pre_adjust(source, &config.pre_adjust);
    let m = &config.mosaic;
    let w = source.width;
    let h = source.height;
    let stroke_hex = format!(
        "#{:02x}{:02x}{:02x}",
        m.grout_color[0], m.grout_color[1], m.grout_color[2]
    );
    let sw = m.grout_width.clamp(0.0, 6.0);
    let mut svg = String::with_capacity(64 * 1024);
    svg.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" width=\"{w}\" height=\"{h}\">\n"
    ));
    svg.push_str(&format!(
        "  <rect width=\"{w}\" height=\"{h}\" fill=\"{stroke_hex}\"/>\n  <g stroke=\"{stroke_hex}\" stroke-width=\"{sw:.2}\" stroke-linejoin=\"round\">\n"
    ));

    let sample_rgb = |fx: f32, fy: f32| -> [f32; 3] {
        let cx = fx.round().clamp(0.0, w as f32 - 1.0) as usize;
        let cy = fy.round().clamp(0.0, h as f32 - 1.0) as usize;
        let p = adjusted[cy * w as usize + cx];
        let mut rgb = [p[0], p[1], p[2]];
        if m.sync_palette {
            let (q, _) = sampler.quantize(rgb, 0.0);
            rgb = [q[0] as f32 / 255.0, q[1] as f32 / 255.0, q[2] as f32 / 255.0];
        }
        rgb
    };

    let mut contours = 0usize;
    if m.style == MosaicStyle::Isometric {
        let r = m.cell_size.clamp(8.0, 96.0) * 0.62;
        let dx = r * 1.732_050_8;
        let dy = r * 1.5;
        let cols = ((w as f32 / dx).ceil() as i32) + 2;
        let rows = ((h as f32 / dy).ceil() as i32) + 2;
        let bev = m.bevel.clamp(0.0, 1.0);
        for row in -1..rows {
            for col in -1..cols {
                let cx = col as f32 * dx + if row & 1 != 0 { dx * 0.5 } else { 0.0 };
                let cy = row as f32 * dy;
                let base = sample_rgb(cx, cy);
                let top = [
                    (base[0] * (1.0 + 0.24 * bev)).min(1.0),
                    (base[1] * (1.0 + 0.24 * bev)).min(1.0),
                    (base[2] * (1.0 + 0.24 * bev)).min(1.0),
                ];
                let left = [
                    base[0] * (1.0 - 0.14 * bev),
                    base[1] * (1.0 - 0.14 * bev),
                    base[2] * (1.0 - 0.14 * bev),
                ];
                let right = [
                    base[0] * (1.0 - 0.34 * bev),
                    base[1] * (1.0 - 0.34 * bev),
                    base[2] * (1.0 - 0.34 * bev),
                ];
                let hx = r * 0.866_025_4;
                let hy = r * 0.5;
                let faces = [
                    ([(cx, cy), (cx - hx, cy - hy), (cx, cy - r), (cx + hx, cy - hy)], top),
                    ([(cx, cy), (cx - hx, cy - hy), (cx - hx, cy + hy), (cx, cy + r)], left),
                    ([(cx, cy), (cx + hx, cy - hy), (cx + hx, cy + hy), (cx, cy + r)], right),
                ];
                for (pts, c) in faces {
                    svg.push_str(&format!(
                        "    <polygon points=\"{:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"#{:02x}{:02x}{:02x}\"/>\n",
                        pts[0].0, pts[0].1, pts[1].0, pts[1].1, pts[2].0, pts[2].1, pts[3].0, pts[3].1,
                        to_u8(c[0]), to_u8(c[1]), to_u8(c[2])
                    ));
                    contours += 1;
                }
            }
        }
    } else {
        let grid = build_mosaic_grid(
            &adjusted,
            w,
            h,
            m.cell_size.clamp(8.0, 96.0),
            m.jitter.clamp(0.0, 1.0),
            m.edge_adapt.clamp(0.0, 1.0),
            m.seed,
            m.sync_palette,
            &sampler,
        );
        let q_cols = grid.cols - 1;
        let q_rows = grid.rows - 1;
        for qy in 0..q_rows {
            for qx in 0..q_cols {
                let p00 = grid.seeds[qy * grid.cols + qx];
                let p10 = grid.seeds[qy * grid.cols + qx + 1];
                let p01 = grid.seeds[(qy + 1) * grid.cols + qx];
                let p11 = grid.seeds[(qy + 1) * grid.cols + qx + 1];
                let c00 = grid.colors[qy * grid.cols + qx];
                let c10 = grid.colors[qy * grid.cols + qx + 1];
                let c01 = grid.colors[(qy + 1) * grid.cols + qx];
                let c11 = grid.colors[(qy + 1) * grid.cols + qx + 1];
                let d_main = (c00[0] - c11[0]).abs() + (c00[1] - c11[1]).abs() + (c00[2] - c11[2]).abs();
                let d_alt = (c10[0] - c01[0]).abs() + (c10[1] - c01[1]).abs() + (c10[2] - c01[2]).abs();
                let tris = if d_main <= d_alt {
                    [[p00, p10, p11], [p00, p11, p01]]
                } else {
                    [[p00, p10, p01], [p10, p11, p01]]
                };
                for tri in tris {
                    let rgb = sample_rgb(
                        (tri[0][0] + tri[1][0] + tri[2][0]) / 3.0,
                        (tri[0][1] + tri[1][1] + tri[2][1]) / 3.0,
                    );
                    svg.push_str(&format!(
                        "    <polygon points=\"{:.1},{:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"#{:02x}{:02x}{:02x}\"/>\n",
                        tri[0][0], tri[0][1], tri[1][0], tri[1][1], tri[2][0], tri[2][1],
                        to_u8(rgb[0]), to_u8(rgb[1]), to_u8(rgb[2])
                    ));
                    contours += 1;
                }
            }
        }
    }
    svg.push_str("  </g>\n</svg>\n");

    Ok(SvgExportResult {
        svg,
        layer_count: 1,
        contour_count: contours,
    })
}
