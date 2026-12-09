use std::f32::consts::{PI, TAU};

use rayon::prelude::*;

use crate::effects::VideoFrameContext;
use crate::palette::luminance;
use crate::print_fx::{sample_rgba_bilinear, smoothstep};
use crate::types::{ImageFrame, ScanAxis, ScanColorMode, SignalFaultMode};

#[inline]
fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[inline]
fn gauss(x: f32) -> f32 {
    (-x * x).exp()
}

#[inline]
fn synth_hash(a: u32, b: u32, seed: u32) -> f32 {
    let mut x = a
        .wrapping_mul(374_761_393)
        .wrapping_add(b.wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(2_147_483_647));
    x = (x ^ (x >> 13)).wrapping_mul(1_274_126_177);
    x ^= x >> 16;
    (x & 0x00FF_FFFF) as f32 / 16_777_215.0
}

pub(crate) fn build_5stop_ramp(palette_ramp: &[[u8; 3]], sync_palette: bool) -> [[f32; 3]; 5] {
    const STUDIO_BROADCAST: [[f32; 3]; 5] = [
        [0.03, 0.05, 0.24],
        [0.06, 0.34, 0.86],
        [0.64, 0.90, 0.98],
        [0.98, 0.56, 0.16],
        [0.98, 0.14, 0.26],
    ];
    if !sync_palette || palette_ramp.is_empty() {
        return STUDIO_BROADCAST;
    }
    let n = palette_ramp.len();
    let mut out = [[0.0f32; 3]; 5];
    for (i, slot) in out.iter_mut().enumerate() {
        let pos = (i as f32 / 4.0) * ((n - 1) as f32);
        let lo = (pos.floor() as usize).min(n - 1);
        let hi = (lo + 1).min(n - 1);
        let f = pos - lo as f32;
        let a = palette_ramp[lo];
        let b = palette_ramp[hi];
        *slot = [
            (a[0] as f32 * (1.0 - f) + b[0] as f32 * f) / 255.0,
            (a[1] as f32 * (1.0 - f) + b[1] as f32 * f) / 255.0,
            (a[2] as f32 * (1.0 - f) + b[2] as f32 * f) / 255.0,
        ];
    }
    out
}

#[inline]
fn sample_5stop(stops: &[[f32; 3]; 5], t: f32) -> [f32; 3] {
    let x = t.clamp(0.0, 1.0) * 4.0;
    let idx = (x.floor() as usize).min(3);
    let f = x - idx as f32;
    [
        stops[idx][0] + (stops[idx + 1][0] - stops[idx][0]) * f,
        stops[idx][1] + (stops[idx + 1][1] - stops[idx][1]) * f,
        stops[idx][2] + (stops[idx + 1][2] - stops[idx][2]) * f,
    ]
}

#[inline]
pub(crate) fn unproject_plane(sx: f32, sy: f32, yaw_rad: f32, pitch_rad: f32) -> Option<(f32, f32)> {
    let cam_z = 2.6f32;
    let ty = yaw_rad.tan() * 0.58;
    let tp = pitch_rad.tan() * 0.58;
    let denom = 1.0 - (sx * ty + sy * tp) / cam_z;
    if denom <= 0.12 {
        return None;
    }
    let scale = 1.0 / denom;
    let ux = sx * scale / yaw_rad.cos().max(0.35);
    let vy = sy * scale / pitch_rad.cos().max(0.35);
    Some((ux, vy))
}

#[allow(clippy::too_many_arguments)]
pub fn apply_scan_processor(
    frame: &mut ImageFrame,
    axis: ScanAxis,
    lines: u32,
    elevation: f32,
    tilt_x: f32,
    tilt_y: f32,
    line_width: f32,
    beam_glow: f32,
    occlusion: f32,
    color_mode: ScanColorMode,
    bg_dim: f32,
    palette_ramp: &[[u8; 3]],
    spatial_scale: f32,
) {
    let w = frame.width as usize;
    let h = frame.height as usize;
    if w < 2 || h < 2 {
        return;
    }
    let wf = w as f32;
    let hf = h as f32;
    let n_lines = lines.clamp(24, 240);
    let elev = elevation.clamp(0.0, 2.0);
    let yaw = tilt_x.clamp(-45.0, 45.0).to_radians();
    let pitch = tilt_y.clamp(-45.0, 45.0).to_radians();
    let glow = beam_glow.clamp(0.0, 2.0);
    let occ = occlusion.clamp(0.0, 1.0);
    let bg_k = bg_dim.clamp(0.0, 1.0);
    let _ = spatial_scale;

    let line_step = 2.0 / (n_lines as f32);
    let beam_w = (line_width.clamp(0.5, 4.0) * 0.0022).max(line_step * 0.09);
    let halo_w = beam_w * 3.4;
    let disp_gain = elev * 0.34;
    let stops = build_5stop_ramp(palette_ramp, true);
    let src = frame.rgba.clone();

    let is_vertical = axis == ScanAxis::Vertical;
    let max_ahead = ((disp_gain / line_step).ceil() as i32 + 3).min(n_lines as i32);

    frame
        .rgba
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let sy = (y as f32 / (hf - 1.0).max(1.0)) * 2.0 - 1.0;
            for x in 0..w {
                let i = x * 4;
                let orig_a = src[(y * w + x) * 4 + 3];
                let sx = (x as f32 / (wf - 1.0).max(1.0)) * 2.0 - 1.0;

                let Some((pu, pv)) = unproject_plane(sx, sy, yaw, pitch) else {
                    row[i] = 0;
                    row[i + 1] = 0;
                    row[i + 2] = 0;
                    row[i + 3] = orig_a;
                    continue;
                };

                if pu.abs() > 1.04 || pv.abs() > 1.04 {
                    row[i] = 0;
                    row[i + 1] = 0;
                    row[i + 2] = 0;
                    row[i + 3] = orig_a;
                    continue;
                }

                let (along, across) = if is_vertical { (pv, pu) } else { (pu, pv) };
                let u_tex = ((pu * 0.5 + 0.5) * (wf - 1.0)).clamp(0.0, wf - 1.0);
                let v_tex = ((pv * 0.5 + 0.5) * (hf - 1.0)).clamp(0.0, hf - 1.0);

                let mut acc_r = 0.0f32;
                let mut acc_g = 0.0f32;
                let mut acc_b = 0.0f32;
                if bg_k > 1e-4 && pu.abs() <= 1.0 && pv.abs() <= 1.0 {
                    let bg = sample_rgba_bilinear(&src, w, h, u_tex, v_tex);
                    acc_r = bg[0] * bg_k * 0.35;
                    acc_g = bg[1] * bg_k * 0.35;
                    acc_b = bg[2] * bg_k * 0.35;
                }

                let k_center = ((across + 1.0) / line_step - 0.5).floor() as i32;
                let k_min = (k_center - 2).max(0);
                let k_max = (k_center + max_ahead).min(n_lines as i32 - 1);

                let mut horizon = 9.0f32;
                for k in (k_min..=k_max).rev() {
                    let base_k = -1.0 + (k as f32 + 0.5) * line_step;
                    let (sx_k, sy_k) = if is_vertical {
                        (
                            ((base_k * 0.5 + 0.5) * (wf - 1.0)).clamp(0.0, wf - 1.0),
                            ((along * 0.5 + 0.5) * (hf - 1.0)).clamp(0.0, hf - 1.0),
                        )
                    } else {
                        (
                            ((along * 0.5 + 0.5) * (wf - 1.0)).clamp(0.0, wf - 1.0),
                            ((base_k * 0.5 + 0.5) * (hf - 1.0)).clamp(0.0, hf - 1.0),
                        )
                    };
                    let smp = sample_rgba_bilinear(&src, w, h, sx_k, sy_k);
                    let lum = luminance(smp[0], smp[1], smp[2]) * smp[3];
                    let proj = base_k - lum * disp_gain;

                    let vis = if proj > horizon {
                        1.0 - occ
                    } else {
                        1.0
                    };
                    if proj < horizon {
                        horizon = proj;
                    }

                    let dist = (across - proj).abs();
                    if dist < halo_w * 3.0 {
                        let core = gauss(dist / beam_w);
                        let halo = gauss(dist / halo_w) * 0.28 * glow;
                        let energy = (core + halo) * vis * (0.20 + 0.95 * lum);
                        let col = match color_mode {
                            ScanColorMode::Source => [smp[0], smp[1], smp[2]],
                            ScanColorMode::PhosphorCyan => {
                                let hot = (lum * 1.15).clamp(0.0, 1.0);
                                [
                                    0.18 + 0.82 * hot * hot,
                                    0.78 + 0.22 * hot,
                                    0.94 + 0.06 * hot,
                                ]
                            }
                            ScanColorMode::PaletteRamp => sample_5stop(&stops, lum),
                        };
                        acc_r += col[0] * energy;
                        acc_g += col[1] * energy;
                        acc_b += col[2] * energy;
                    }
                }

                let roll = |v: f32| -> f32 {
                    let x = v.max(0.0);
                    (x / (1.0 + x * 0.42)).clamp(0.0, 1.0)
                };
                row[i] = to_u8(roll(acc_r));
                row[i + 1] = to_u8(roll(acc_g));
                row[i + 2] = to_u8(roll(acc_b));
                row[i + 3] = orig_a;
            }
        });
}

#[allow(clippy::too_many_arguments)]
pub fn apply_crt_monitor(
    frame: &mut ImageFrame,
    bulge: f32,
    tilt_x: f32,
    tilt_y: f32,
    screen_size: f32,
    phosphor: f32,
    colour_fringe: f32,
    scanline_count: u32,
    roll_bar: f32,
    roll_speed: f32,
    frame_index: u32,
    total_frames: u32,
) {
    let w = frame.width as usize;
    let h = frame.height as usize;
    if w < 2 || h < 2 {
        return;
    }
    let wf = w as f32;
    let hf = h as f32;
    let bul = bulge.clamp(0.0, 1.0);
    let yaw = tilt_x.clamp(-25.0, 25.0).to_radians();
    let pitch = tilt_y.clamp(-25.0, 25.0).to_radians();
    let s_size = screen_size.clamp(0.65, 1.0);
    let phos = phosphor.clamp(0.0, 1.0);
    let fringe = colour_fringe.clamp(0.0, 1.0);
    let scans = scanline_count.clamp(110, 540) as f32;
    let r_bar = roll_bar.clamp(0.0, 1.0);
    let total = total_frames.max(1) as f32;
    let roll_phase =
        ((frame_index % total_frames.max(1)) as f32 / total) * roll_speed.clamp(-4.0, 4.0);

    let src = frame.rgba.clone();

    frame
        .rgba
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let sy = (y as f32 / (hf - 1.0).max(1.0)) * 2.0 - 1.0;
            for x in 0..w {
                let i = x * 4;
                let orig_a = src[(y * w + x) * 4 + 3];
                let sx = (x as f32 / (wf - 1.0).max(1.0)) * 2.0 - 1.0;

                let Some((pu_raw, pv_raw)) = unproject_plane(sx, sy, yaw, pitch) else {
                    row[i] = 4;
                    row[i + 1] = 4;
                    row[i + 2] = 5;
                    row[i + 3] = orig_a;
                    continue;
                };

                let pu = pu_raw / s_size;
                let pv = pv_raw / s_size;
                let r2 = pu * pu + pv * pv;
                let warp = 1.0 + bul * 0.24 * r2;
                let cu = pu * warp;
                let cv = pv * warp;

                let bx = cu.abs().powf(6.0);
                let by = cv.abs().powf(6.0);
                let bezel_r = (bx + by).powf(1.0 / 6.0);
                if bezel_r > 1.02 || cu.abs() > 1.02 || cv.abs() > 1.02 {
                    let rim_glint = gauss((bezel_r - 1.05) / 0.045)
                        * (0.04 + 0.08 * ((-pu - pv) * 0.5 + 0.5).clamp(0.0, 1.0));
                    row[i] = to_u8(0.022 + rim_glint * 0.85);
                    row[i + 1] = to_u8(0.024 + rim_glint * 0.90);
                    row[i + 2] = to_u8(0.028 + rim_glint);
                    row[i + 3] = orig_a;
                    continue;
                }

                let edge_mask = 1.0 - smoothstep(0.955, 1.015, bezel_r);
                let f_off = r2 * fringe * 0.022;
                let fx_r = ((cu + pu * f_off) * 0.5 + 0.5) * (wf - 1.0);
                let fy_r = ((cv + pv * f_off) * 0.5 + 0.5) * (hf - 1.0);
                let fx_g = (cu * 0.5 + 0.5) * (wf - 1.0);
                let fy_g = (cv * 0.5 + 0.5) * (hf - 1.0);
                let fx_b = ((cu - pu * f_off) * 0.5 + 0.5) * (wf - 1.0);
                let fy_b = ((cv - pv * f_off) * 0.5 + 0.5) * (hf - 1.0);

                let sr = sample_rgba_bilinear(&src, w, h, fx_r, fy_r)[0];
                let sg = sample_rgba_bilinear(&src, w, h, fx_g, fy_g)[1];
                let sb = sample_rgba_bilinear(&src, w, h, fx_b, fy_b)[2];
                let lum = luminance(sr, sg, sb);

                let scan_pos = (cv * 0.5 + 0.5) * scans;
                let scan_d = (scan_pos.rem_euclid(1.0) - 0.5).abs() * 2.0;
                let beam_env = 1.0 - smoothstep(0.32 + lum * 0.36, 0.96, scan_d);
                let scan_mul = 1.0 - phos * 0.52 * (1.0 - beam_env);

                let triad_pos = ((cu * 0.5 + 0.5) * (scans * 1.35)).rem_euclid(1.0);
                let tr = 0.72 + 0.58 * gauss((triad_pos - 0.167) / 0.22);
                let tg = 0.72 + 0.58 * gauss((triad_pos - 0.500) / 0.22);
                let tb = 0.72 + 0.58 * gauss((triad_pos - 0.833) / 0.22);
                let pr = sr * (1.0 - phos * 0.45 + phos * 0.45 * tr);
                let pg = sg * (1.0 - phos * 0.45 + phos * 0.45 * tg);
                let pb = sb * (1.0 - phos * 0.45 + phos * 0.45 * tb);

                let mut hum = 1.0f32;
                if r_bar > 1e-4 {
                    let bar_y = ((cv * 0.5 + 0.5) - roll_phase).rem_euclid(1.0);
                    let bar_d = (bar_y - 0.5).abs();
                    let dip = gauss(bar_d / 0.13);
                    hum = 1.0 - r_bar * 0.46 * dip;
                }

                let glass_refl = gauss(((pu + 0.48) * 1.15).hypot((pv + 0.46) * 1.55) / 0.42)
                    * (0.04 + 0.08 * bul);
                let vig = (1.0 - (0.14 + 0.22 * bul) * (r2 * 0.45).min(1.0)) * edge_mask;
                let gain = scan_mul * hum * vig * (1.0 + phos * 0.24);

                let out_r = (pr * gain + glass_refl * edge_mask).clamp(0.0, 1.0);
                let out_g = (pg * gain + glass_refl * 1.02 * edge_mask).clamp(0.0, 1.0);
                let out_b = (pb * gain + glass_refl * 1.08 * edge_mask).clamp(0.0, 1.0);
                row[i] = to_u8(out_r);
                row[i + 1] = to_u8(out_g);
                row[i + 2] = to_u8(out_b);
                row[i + 3] = orig_a;
            }
        });
}

#[allow(clippy::too_many_arguments)]
pub fn apply_analog_studio_chain(
    frame: &mut ImageFrame,
    tube_light: f32,
    tube_lag: f32,
    delay_outline: f32,
    colourizer: f32,
    sync_palette: bool,
    tape_copies: u32,
    carrier_comets: f32,
    tube_lines: u32,
    refilm_exposure: f32,
    lens_aperture: f32,
    frame_index: u32,
    total_frames: u32,
    palette_ramp: &[[u8; 3]],
    video_ctx: Option<&VideoFrameContext<'_>>,
    spatial_scale: f32,
) {
    let w = frame.width as usize;
    let h = frame.height as usize;
    if w < 2 || h < 2 {
        return;
    }
    let wf = w as f32;
    let hf = h as f32;
    let s = spatial_scale.max(0.05);
    let light = tube_light.clamp(0.2, 3.0);
    let lag = tube_lag.clamp(0.0, 0.95);
    let outline = delay_outline.clamp(0.0, 1.0);
    let col_mix = colourizer.clamp(0.0, 1.0);
    let copies = tape_copies.clamp(0, 8) as f32;
    let comets = carrier_comets.clamp(0.0, 1.0);
    let lines = tube_lines.clamp(80, 360) as f32;
    let exposure = refilm_exposure.clamp(1.0, 24.0);
    let aperture = lens_aperture.clamp(0.0, 1.0);
    let total = total_frames.max(1) as f32;
    let phase = ((frame_index % total_frames.max(1)) as f32 / total) * TAU;
    let stops = build_5stop_ramp(palette_ramp, sync_palette);

    let src_rgba = frame.rgba.as_slice();
    let prev_opt = video_ctx
        .and_then(|c| c.prev_rendered)
        .filter(|p| p.width == frame.width && p.height == frame.height);

    let mut vidicon = vec![[0.0f32; 3]; w * h];
    vidicon
        .par_chunks_exact_mut(w)
        .enumerate()
        .for_each(|(y, out_row)| {
            for x in 0..w {
                let si = (y * w + x) * 4;
                let mut r = (src_rgba[si] as f32 / 255.0) * light;
                let mut g = (src_rgba[si + 1] as f32 / 255.0) * light;
                let mut b = (src_rgba[si + 2] as f32 / 255.0) * light;
                r = r / (1.0 + r * 0.35);
                g = g / (1.0 + g * 0.35);
                b = b / (1.0 + b * 0.35);

                if lag > 0.005 {
                    if let Some(prev) = prev_opt {
                        let pr = prev.rgba[si] as f32 / 255.0;
                        let pg = prev.rgba[si + 1] as f32 / 255.0;
                        let pb = prev.rgba[si + 2] as f32 / 255.0;
                        let p_lum = luminance(pr, pg, pb);
                        let asym = lag * (0.28 + 0.72 * smoothstep(0.15, 0.85, p_lum));
                        r = r.max(pr * asym) * 0.72 + (r * (1.0 - asym) + pr * asym) * 0.28;
                        g = g.max(pg * asym) * 0.72 + (g * (1.0 - asym) + pg * asym) * 0.28;
                        b = b.max(pb * asym) * 0.72 + (b * (1.0 - asym) + pb * asym) * 0.28;
                    } else {
                        let smear_step = (3.5 * s).max(1.0);
                        let mut trail = [0.0f32; 3];
                        let mut wt = lag * 0.55;
                        for k in 1..=6usize {
                            let sx = (x as f32 - k as f32 * smear_step).clamp(0.0, wf - 1.0);
                            let smp = sample_rgba_bilinear(src_rgba, w, h, sx, y as f32);
                            let sl = luminance(smp[0], smp[1], smp[2]);
                            let hi = smoothstep(0.35, 0.92, sl) * wt;
                            trail[0] = trail[0].max(smp[0] * hi * light);
                            trail[1] = trail[1].max(smp[1] * hi * light);
                            trail[2] = trail[2].max(smp[2] * hi * light);
                            wt *= lag * 0.85;
                        }
                        r = (r + trail[0] * 0.55).min(1.8);
                        g = (g + trail[1] * 0.55).min(1.8);
                        b = (b + trail[2] * 0.55).min(1.8);
                    }
                }
                out_row[x] = [r, g, b];
            }
        });

    let mut tube_hdr = vec![[0.0f32; 3]; w * h];
    let delay_px = (4.5 * s).round().max(1.0) as usize;
    let comet_step = (2.8 * s).max(1.0);
    let d_edge = (2.0 * s).round().max(1.0) as usize;
    let exp_gain = 1.0 + (exposure - 1.0) * 0.14;

    tube_hdr
        .par_chunks_exact_mut(w)
        .enumerate()
        .for_each(|(y, out_row)| {
            let yf = y as f32;
            let row_u = (yf / s).floor() as u32;
            let slip = if copies > 0.01 {
                let n = (synth_hash(row_u, frame_index, 811) - 0.5) * 2.4
                    + (yf / s * 0.045 + phase).sin() * 1.4;
                n * copies * 0.85 * s
            } else {
                0.0
            };
            let chroma_lag = copies * 2.2 * s;
            let scan_pos = (yf / hf) * lines;
            let scan_d = (scan_pos.rem_euclid(1.0) - 0.5).abs() * 2.0;

            for x in 0..w {
                let xf = x as f32;
                let sample_vid = |fx: f32| -> [f32; 3] {
                    let cx = fx.clamp(0.0, wf - 1.0);
                    let x0 = cx.floor() as usize;
                    let x1 = (x0 + 1).min(w - 1);
                    let t = cx - x0 as f32;
                    let a = vidicon[y * w + x0];
                    let b = vidicon[y * w + x1];
                    [
                        a[0] + (b[0] - a[0]) * t,
                        a[1] + (b[1] - a[1]) * t,
                        a[2] + (b[2] - a[2]) * t,
                    ]
                };

                let base_c = sample_vid(xf - slip);
                let luma = luminance(base_c[0], base_c[1], base_c[2]).clamp(0.0, 1.5);

                let mut edge_boost = 0.0f32;
                if outline > 1e-4 {
                    let dl = sample_vid(xf - slip - delay_px as f32);
                    let dl_lum = luminance(dl[0], dl[1], dl[2]);
                    edge_boost = ((luma - dl_lum).abs() * 2.6).min(1.2) * outline;
                }

                let mut col = base_c;
                if col_mix > 1e-4 {
                    let level_t = (luma * 0.92 + edge_boost * 0.35).clamp(0.0, 1.0);
                    let banded = (level_t * 5.0).floor() / 4.0 * 0.45 + level_t * 0.55;
                    let mapped = sample_5stop(&stops, banded);
                    col = [
                        col[0] * (1.0 - col_mix) + mapped[0] * col_mix,
                        col[1] * (1.0 - col_mix) + mapped[1] * col_mix,
                        col[2] * (1.0 - col_mix) + mapped[2] * col_mix,
                    ];
                }
                if edge_boost > 1e-4 {
                    col[0] += edge_boost * 0.65;
                    col[1] += edge_boost * 0.72;
                    col[2] += edge_boost * 0.80;
                }

                if chroma_lag > 0.25 {
                    let lag_c = sample_vid(xf - slip - chroma_lag);
                    let w_lag = (copies * 0.08).clamp(0.0, 0.52);
                    col[0] = col[0] * (1.0 - w_lag * 0.7) + lag_c[0] * (w_lag * 0.7);
                    col[2] = col[2] * (1.0 - w_lag) + lag_c[2] * w_lag;
                }

                if comets > 0.005 {
                    let mut best_c = 0.0f32;
                    let mut best_t = 0.0f32;
                    for k in 1..=14usize {
                        let back = (k as f32 * comet_step).round() as usize;
                        if back > x {
                            break;
                        }
                        let xk = x - back;
                        let xk_prev = xk.saturating_sub(d_edge);
                        let yk = luminance(vidicon[y * w + xk][0], vidicon[y * w + xk][1], vidicon[y * w + xk][2]);
                        let yp = luminance(vidicon[y * w + xk_prev][0], vidicon[y * w + xk_prev][1], vidicon[y * w + xk_prev][2]);
                        let edge = yk - yp;
                        if yk > 0.48 && edge > 0.14 {
                            let trig = synth_hash(row_u, (xk as f32 / s).floor() as u32, frame_index.wrapping_add(919));
                            if trig < 0.28 + 0.68 * comets {
                                let tc = k as f32 / 14.0;
                                let dec = (-tc * (3.4 - 1.4 * comets)).exp();
                                let st = ((edge - 0.14) * 2.5).min(1.0) * comets * dec;
                                if st > best_c {
                                    best_c = st;
                                    best_t = tc;
                                }
                            }
                        }
                    }
                    if best_c > 0.005 {
                        let core = (1.0 - best_t * 2.0).clamp(0.0, 1.0);
                        col[0] += best_c * (1.15 + 0.35 * core);
                        col[1] += best_c * (0.28 + 0.92 * core);
                        col[2] += best_c * (0.22 + 0.88 * core);
                    }
                }

                let lum_c = luminance(col[0], col[1], col[2]).clamp(0.0, 2.0);
                let beam = 1.0 - smoothstep(0.28 + lum_c.min(1.0) * 0.42, 0.96, scan_d);
                let scan_mul = 0.26 + 0.94 * beam;
                out_row[x] = [
                    col[0] * scan_mul * exp_gain,
                    col[1] * scan_mul * exp_gain,
                    col[2] * scan_mul * exp_gain,
                ];
            }
        });

    let bokeh_r = (aperture * 22.0 * s).clamp(0.0, 48.0);
    if bokeh_r >= 0.75 {
        const TAPS: usize = 32;
        const GOLDEN: f32 = 2.399_963_2;
        let offsets: [(f32, f32); TAPS] = std::array::from_fn(|i| {
            let r = ((i as f32 + 0.5) / TAPS as f32).sqrt() * bokeh_r;
            let ang = i as f32 * GOLDEN;
            (ang.cos() * r, ang.sin() * r)
        });
        frame
            .rgba
            .par_chunks_exact_mut(w * 4)
            .enumerate()
            .for_each(|(y, row)| {
                let yf = y as f32;
                for x in 0..w {
                    let xf = x as f32;
                    let mut acc = [0.0f32; 3];
                    for &(ox, oy) in &offsets {
                        let sx = (xf + ox).clamp(0.0, wf - 1.0).round() as usize;
                        let sy = (yf + oy).clamp(0.0, hf - 1.0).round() as usize;
                        let c = tube_hdr[sy * w + sx];
                        acc[0] += c[0];
                        acc[1] += c[1];
                        acc[2] += c[2];
                    }
                    let inv = 1.0 / TAPS as f32;
                    let c0 = tube_hdr[y * w + x];
                    let b_mix = (0.35 + 0.65 * aperture).clamp(0.0, 1.0);
                    let rr = c0[0] * (1.0 - b_mix) + acc[0] * inv * b_mix;
                    let gg = c0[1] * (1.0 - b_mix) + acc[1] * inv * b_mix;
                    let bb = c0[2] * (1.0 - b_mix) + acc[2] * inv * b_mix;
                    let i = x * 4;
                    row[i] = to_u8(rr / (1.0 + rr * 0.48));
                    row[i + 1] = to_u8(gg / (1.0 + gg * 0.48));
                    row[i + 2] = to_u8(bb / (1.0 + bb * 0.48));
                }
            });
    } else {
        frame
            .rgba
            .par_chunks_exact_mut(w * 4)
            .enumerate()
            .for_each(|(y, row)| {
                for x in 0..w {
                    let c = tube_hdr[y * w + x];
                    let i = x * 4;
                    row[i] = to_u8(c[0] / (1.0 + c[0] * 0.48));
                    row[i + 1] = to_u8(c[1] / (1.0 + c[1] * 0.48));
                    row[i + 2] = to_u8(c[2] / (1.0 + c[2] * 0.48));
                }
            });
    }
}

#[allow(clippy::too_many_arguments)]
pub fn apply_signal_faults(
    frame: &mut ImageFrame,
    mode: SignalFaultMode,
    amount: f32,
    scale: f32,
    angle: f32,
    speed: f32,
    seed: u32,
    frame_index: u32,
    total_frames: u32,
    spatial_scale: f32,
) {
    let amt = amount.clamp(0.0, 1.0);
    if amt <= 1e-4 && mode != SignalFaultMode::PictureWall {
        return;
    }
    let w = frame.width as usize;
    let h = frame.height as usize;
    if w < 2 || h < 2 {
        return;
    }
    let wf = w as f32;
    let hf = h as f32;
    let min_d = wf.min(hf).max(1.0);
    let sc = scale.clamp(0.1, 4.0);
    let rad = angle.to_radians();
    let (sin_a, cos_a) = rad.sin_cos();
    let total = total_frames.max(1) as f32;
    let t_norm = (frame_index % total_frames.max(1)) as f32 / total;
    let phase = t_norm * TAU * speed.clamp(0.0, 4.0);
    let s = spatial_scale.max(0.05);
    let src = frame.rgba.clone();

    frame
        .rgba
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let yf = y as f32;
            let v = yf / (hf - 1.0).max(1.0);
            let py = (2.0 * yf - hf) / min_d;
            for x in 0..w {
                let i = x * 4;
                let orig_a = src[(y * w + x) * 4 + 3];
                let xf = x as f32;
                let u = xf / (wf - 1.0).max(1.0);
                let px = (2.0 * xf - wf) / min_d;

                let out = match mode {
                    SignalFaultMode::Degauss => {
                        let r = (px * px + py * py).sqrt();
                        let ang = py.atan2(px);
                        let wave = (r * (9.5 * sc) - phase * 2.0 + (ang * 2.0).sin() * 0.6).sin();
                        let env = (-r * 1.15).exp() * amt;
                        let shift = wave * env * 28.0 * s;
                        let ux = if r > 1e-4 { px / r } else { 1.0 };
                        let uy = if r > 1e-4 { py / r } else { 0.0 };
                        let sr = sample_rgba_bilinear(&src, w, h, xf + ux * shift * 1.35, yf + uy * shift * 1.35)[0];
                        let sg = sample_rgba_bilinear(&src, w, h, xf + ux * shift, yf + uy * shift)[1];
                        let sb = sample_rgba_bilinear(&src, w, h, xf + ux * shift * 0.65, yf + uy * shift * 0.65)[2];
                        let p_ang = r * (7.0 * sc) + phase + ang;
                        let pr = 0.5 + 0.5 * p_ang.sin();
                        let pg = 0.5 + 0.5 * (p_ang + 2.094).sin();
                        let pb = 0.5 + 0.5 * (p_ang + 4.188).sin();
                        let purity = amt * 0.55 * (0.25 + 0.75 * r.min(1.0));
                        [
                            (sr * (1.0 - purity * 0.45) + sr * pr * purity * 1.1 + pr * 0.14 * purity).clamp(0.0, 1.0),
                            (sg * (1.0 - purity * 0.45) + sg * pg * purity * 1.1 + pg * 0.14 * purity).clamp(0.0, 1.0),
                            (sb * (1.0 - purity * 0.45) + sb * pb * purity * 1.1 + pb * 0.14 * purity).clamp(0.0, 1.0),
                        ]
                    }
                    SignalFaultMode::SwitchOn => {
                        let p_y = (v - 0.5) * 2.0;
                        let p_x = (u - 0.5) * 2.0;
                        let vert_scale = (1.0 - (amt / 0.78).min(1.0)).max(0.008);
                        let horiz_scale = if amt > 0.72 {
                            (1.0 - ((amt - 0.72) / 0.28).min(1.0)).max(0.015)
                        } else {
                            1.0
                        };
                        let sv = p_y / vert_scale;
                        let su = p_x / horiz_scale;
                        let beam_line = gauss(p_y / (0.012 + 0.035 * vert_scale))
                            * (1.0 - smoothstep(horiz_scale * 0.85, horiz_scale * 1.05, p_x.abs()));
                        let center_dot = gauss((p_x * p_x + p_y * p_y).sqrt() / (0.025 + 0.045 * horiz_scale));
                        let flash = amt * (0.75 * beam_line + 1.15 * center_dot * smoothstep(0.55, 0.95, amt));
                        if su.abs() <= 1.0 && sv.abs() <= 1.0 {
                            let smp = sample_rgba_bilinear(
                                &src,
                                w,
                                h,
                                (su * 0.5 + 0.5) * (wf - 1.0),
                                (sv * 0.5 + 0.5) * (hf - 1.0),
                            );
                            let boost = 1.0 + amt * 1.4;
                            [
                                (smp[0] * boost + flash).clamp(0.0, 1.0),
                                (smp[1] * boost + flash * 0.96).clamp(0.0, 1.0),
                                (smp[2] * boost + flash * 1.05).clamp(0.0, 1.0),
                            ]
                        } else {
                            [
                                (flash * 0.96).clamp(0.0, 1.0),
                                (flash * 0.98).clamp(0.0, 1.0),
                                (flash * 1.05).clamp(0.0, 1.0),
                            ]
                        }
                    }
                    SignalFaultMode::VerticalHoldRoll => {
                        let roll_off = (t_norm * speed.clamp(0.0, 4.0).max(1.0) + amt * 0.5).rem_euclid(1.0);
                        let rv = (v + roll_off).rem_euclid(1.0);
                        let bar_h = 0.05 + amt * 0.07;
                        if rv < bar_h {
                            let edge = gauss((rv - bar_h * 0.5) / (bar_h * 0.35));
                            let jitter_n = synth_hash(x as u32 / 2, y as u32, seed.wrapping_add(frame_index));
                            let sync_pulse = if rv < bar_h * 0.25 && jitter_n > 0.72 { 0.22 * amt } else { 0.0 };
                            let v_col = (0.02 + sync_pulse) * (1.0 - edge * 0.5);
                            [v_col, v_col, v_col]
                        } else {
                            let mapped_v = (rv - bar_h) / (1.0 - bar_h).max(0.01);
                            let edge_near = (1.0 - smoothstep(0.0, 0.08, rv - bar_h))
                                + smoothstep(0.92, 1.0, rv);
                            let h_jit = (synth_hash(y as u32, frame_index, seed.wrapping_add(17)) - 0.5)
                                * 22.0
                                * amt
                                * edge_near
                                * s;
                            let smp = sample_rgba_bilinear(&src, w, h, xf + h_jit, mapped_v * (hf - 1.0));
                            [smp[0], smp[1], smp[2]]
                        }
                    }
                    SignalFaultMode::HorizontalHoldSlip => {
                        let hook = (1.0 - smoothstep(0.0, 0.24, v)).powf(1.8) * 78.0 * amt * s;
                        let slip_slope = v * wf * (0.28 * amt * sc) + (phase / TAU) * wf * amt;
                        let tear_band = ((v * 6.0 * sc + phase).sin()).powi(5) * 42.0 * amt * s;
                        let sx = (xf + hook + slip_slope + tear_band).rem_euclid(wf);
                        let smp = sample_rgba_bilinear(&src, w, h, sx, yf);
                        [smp[0], smp[1], smp[2]]
                    }
                    SignalFaultMode::RfGhost => {
                        let base = sample_rgba_bilinear(&src, w, h, xf, yf);
                        let step_d = (14.0 + 28.0 * sc) * amt * s;
                        let g1 = sample_rgba_bilinear(&src, w, h, xf - cos_a * step_d, yf - sin_a * step_d);
                        let g2 = sample_rgba_bilinear(&src, w, h, xf - cos_a * step_d * 2.1, yf - sin_a * step_d * 2.1);
                        let g3 = sample_rgba_bilinear(&src, w, h, xf - cos_a * step_d * 3.3, yf - sin_a * step_d * 3.3);
                        let w1 = 0.44 * amt;
                        let w2 = 0.24 * amt;
                        let w3 = 0.12 * amt;
                        let norm = 1.0 / (1.0 + w1 + w2 + w3);
                        [
                            ((base[0] + g1[0] * w1 * 1.12 + g2[0] * w2 * 0.90 + g3[0] * w3) * norm).clamp(0.0, 1.0),
                            ((base[1] + g1[1] * w1 * 0.95 + g2[1] * w2 * 1.08 + g3[1] * w3) * norm).clamp(0.0, 1.0),
                            ((base[2] + g1[2] * w1 * 0.88 + g2[2] * w2 * 1.15 + g3[2] * w3) * norm).clamp(0.0, 1.0),
                        ]
                    }
                    SignalFaultMode::ColourLockBands => {
                        let c = sample_rgba_bilinear(&src, w, h, xf, yf);
                        let band_ang = v * TAU * (2.5 * sc) + phase + rad;
                        let ca = band_ang.cos();
                        let sa = band_ang.sin();
                        let k = 1.0 / 3.0;
                        let sq = (1.0f32 / 3.0).sqrt();
                        let rot_r = (c[0] * (ca + (1.0 - ca) * k)
                            + c[1] * (k * (1.0 - ca) - sq * sa)
                            + c[2] * (k * (1.0 - ca) + sq * sa))
                            .clamp(0.0, 1.0);
                        let rot_g = (c[0] * (k * (1.0 - ca) + sq * sa)
                            + c[1] * (ca + (1.0 - ca) * k)
                            + c[2] * (k * (1.0 - ca) - sq * sa))
                            .clamp(0.0, 1.0);
                        let rot_b = (c[0] * (k * (1.0 - ca) - sq * sa)
                            + c[1] * (k * (1.0 - ca) + sq * sa)
                            + c[2] * (ca + (1.0 - ca) * k))
                            .clamp(0.0, 1.0);
                        let band_tint = [
                            0.5 + 0.5 * band_ang.sin(),
                            0.5 + 0.5 * (band_ang + 2.094).sin(),
                            0.5 + 0.5 * (band_ang + 4.188).sin(),
                        ];
                        let lum = luminance(c[0], c[1], c[2]);
                        [
                            (c[0] * (1.0 - amt) + (rot_r * 0.72 + band_tint[0] * lum * 0.55) * amt).clamp(0.0, 1.0),
                            (c[1] * (1.0 - amt) + (rot_g * 0.72 + band_tint[1] * lum * 0.55) * amt).clamp(0.0, 1.0),
                            (c[2] * (1.0 - amt) + (rot_b * 0.72 + band_tint[2] * lum * 0.55) * amt).clamp(0.0, 1.0),
                        ]
                    }
                    SignalFaultMode::PictureWall => {
                        let grid = (1.5 + sc * 1.4).round().clamp(2.0, 5.0);
                        let gu = u * grid;
                        let gv = v * grid;
                        let cx_i = gu.floor() as u32;
                        let cy_i = gv.floor() as u32;
                        let lu = gu.fract();
                        let lv = gv.fract();
                        let bezel = 0.045;
                        if lu < bezel || lu > 1.0 - bezel || lv < bezel || lv > 1.0 - bezel {
                            [0.035, 0.038, 0.042]
                        } else {
                            let su = (lu - bezel) / (1.0 - 2.0 * bezel);
                            let sv = (lv - bezel) / (1.0 - 2.0 * bezel);
                            let h_gain = 0.84 + 0.32 * synth_hash(cx_i, cy_i, seed.wrapping_add(31));
                            let h_r = 1.0 + (synth_hash(cx_i, cy_i, seed.wrapping_add(41)) - 0.5) * 0.28 * amt;
                            let h_g = 1.0 + (synth_hash(cx_i, cy_i, seed.wrapping_add(53)) - 0.5) * 0.20 * amt;
                            let h_b = 1.0 + (synth_hash(cx_i, cy_i, seed.wrapping_add(67)) - 0.5) * 0.32 * amt;
                            let smp = sample_rgba_bilinear(&src, w, h, su * (wf - 1.0), sv * (hf - 1.0));
                            let scan = 0.88 + 0.12 * (sv * 72.0 * PI).cos();
                            let gain = (1.0 - amt * 0.35 + amt * 0.35 * h_gain) * scan;
                            [
                                (smp[0] * gain * h_r).clamp(0.0, 1.0),
                                (smp[1] * gain * h_g).clamp(0.0, 1.0),
                                (smp[2] * gain * h_b).clamp(0.0, 1.0),
                            ]
                        }
                    }
                };

                row[i] = to_u8(out[0]);
                row[i + 1] = to_u8(out[1]);
                row[i + 2] = to_u8(out[2]);
                row[i + 3] = orig_a;
            }
        });
}
