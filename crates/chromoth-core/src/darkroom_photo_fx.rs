//! Alternative darkroom chemical processes and standard optical/photo FX.
//!
//! Covers Cyanotype, Lith Print, Gum Bichromate, Sepia Tone, Selenium Tone,
//! standalone Vignette, Brown-Conrady / Fisheye Lens Distortion, Motion/Radial Blur,
//! and HSV Selective Color isolation.

use rayon::prelude::*;

use crate::palette::luminance;
use crate::print_fx::{
    blur_scalar_2pass, cellulose_tile, fbm_2d, hash_2i, sample_rgba_bilinear, smoothstep,
    value_noise_2d,
};
use crate::types::{DarkroomProcess, ImageFrame, MotionBlurMode};

#[inline]
fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[inline]
fn lerp_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let k = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * k,
        a[1] + (b[1] - a[1]) * k,
        a[2] + (b[2] - a[2]) * k,
    ]
}

#[inline]
fn ramp_3(c0: [f32; 3], c1: [f32; 3], c2: [f32; 3], mid: f32, t: f32) -> [f32; 3] {
    let u = t.clamp(0.0, 1.0);
    if u <= mid {
        lerp_rgb(c0, c1, u / mid.max(1e-4))
    } else {
        lerp_rgb(c1, c2, (u - mid) / (1.0 - mid).max(1e-4))
    }
}

#[inline]
fn ramp_4(
    c0: [f32; 3],
    c1: [f32; 3],
    c2: [f32; 3],
    c3: [f32; 3],
    t1: f32,
    t2: f32,
    t: f32,
) -> [f32; 3] {
    let u = t.clamp(0.0, 1.0);
    if u <= t1 {
        lerp_rgb(c0, c1, u / t1.max(1e-4))
    } else if u <= t2 {
        lerp_rgb(c1, c2, (u - t1) / (t2 - t1).max(1e-4))
    } else {
        lerp_rgb(c2, c3, (u - t2) / (1.0 - t2).max(1e-4))
    }
}

#[inline]
fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max_c = r.max(g).max(b);
    let min_c = r.min(g).min(b);
    let delta = max_c - min_c;
    let h = if delta <= 1e-6 {
        0.0
    } else if (max_c - r).abs() <= 1e-6 {
        ((g - b) / delta).rem_euclid(6.0) / 6.0
    } else if (max_c - g).abs() <= 1e-6 {
        ((b - r) / delta + 2.0) / 6.0
    } else {
        ((r - g) / delta + 4.0) / 6.0
    };
    let s = if max_c <= 1e-6 { 0.0 } else { delta / max_c };
    (h, s, max_c)
}

#[inline]
fn sample_bounded_rgba(src: &[u8], w: usize, h: usize, fx: f32, fy: f32) -> [f32; 4] {
    let wf = w as f32;
    let hf = h as f32;
    if fx < -1.0 || fy < -1.0 || fx > wf || fy > hf {
        return [0.0, 0.0, 0.0, 0.0];
    }
    let mut px = sample_rgba_bilinear(src, w, h, fx, fy);
    let edge_x = if fx < 0.0 {
        (1.0 + fx).clamp(0.0, 1.0)
    } else if fx > wf - 1.0 {
        (wf - fx).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let edge_y = if fy < 0.0 {
        (1.0 + fy).clamp(0.0, 1.0)
    } else if fy > hf - 1.0 {
        (hf - fy).clamp(0.0, 1.0)
    } else {
        1.0
    };
    px[3] *= edge_x * edge_y;
    px
}

/// Applies alternative darkroom photographic printing processes:
/// Cyanotype, Lith Print (infectious shadow development), Gum Bichromate, Sepia, or Selenium.
#[allow(clippy::too_many_arguments)]
pub fn apply_darkroom_print(
    frame: &mut ImageFrame,
    process: DarkroomProcess,
    exposure: f32,
    contrast: f32,
    chemistry: f32,
    paper_tooth: f32,
    warmth: f32,
    seed: u32,
    spatial_scale: f32,
) {
    let w = frame.width as usize;
    let h = frame.height as usize;
    if w == 0 || h == 0 {
        return;
    }

    let s = spatial_scale.max(0.05);
    let inv_s = 1.0 / s;
    let exp_shift = exposure.clamp(-1.0, 1.0) * 0.35;
    let cf = (1.0 + contrast.clamp(-0.5, 1.0) * 1.4).max(0.25);
    let chem = chemistry.clamp(0.0, 1.0);
    let tooth = paper_tooth.clamp(0.0, 1.0);
    let warm = warmth.clamp(-1.0, 1.0);
    let src = frame.rgba.clone();
    let tile = cellulose_tile();

    // Precompute local density & 2-pass blur for Lith infectious shadow development
    let lith_blur = if process == DarkroomProcess::LithPrint {
        let mut dens = vec![0.0f32; w * h];
        dens.par_chunks_exact_mut(w)
            .enumerate()
            .for_each(|(y, row)| {
                for (x, dst) in row.iter_mut().enumerate() {
                    let si = (y * w + x) * 4;
                    let r = src[si] as f32 / 255.0;
                    let g = src[si + 1] as f32 / 255.0;
                    let b = src[si + 2] as f32 / 255.0;
                    let l = (luminance(r, g, b) + exp_shift).clamp(0.0, 1.0);
                    let lc = ((l - 0.5) * cf + 0.5).clamp(0.0, 1.0);
                    *dst = 1.0 - lc;
                }
            });
        let r_lith = (6.0 * s).round().clamp(2.0, 32.0) as usize;
        Some(blur_scalar_2pass(&dens, w, h, r_lith))
    } else {
        None
    };

    frame
        .rgba
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let ny = y as f32 * inv_s;
            for x in 0..w {
                let i = x * 4;
                let si = (y * w + x) * 4;
                let a = src[si + 3];
                if a == 0 {
                    continue;
                }
                let nx = x as f32 * inv_s;

                let r0 = src[si] as f32 / 255.0;
                let g0 = src[si + 1] as f32 / 255.0;
                let b0 = src[si + 2] as f32 / 255.0;

                let base_lum = luminance(r0, g0, b0);
                let l_adj = ((base_lum + exp_shift - 0.5) * cf + 0.5).clamp(0.0, 1.0);
                let density = (1.0 - l_adj).clamp(0.0, 1.0);

                let pulp = tile.sample(nx * 0.82, ny * 0.82);
                let pulp_h = pulp[0];
                let pulp_occ = pulp[1];
                let cold_tooth = pulp[2];
                let brush_fbm = fbm_2d(nx * 0.011, ny * 0.011, seed);

                let mut out_rgb = match process {
                    DarkroomProcess::Cyanotype => {
                        let brush_var = (brush_fbm - 0.5) * 0.16 * chem;
                        let uv_curve = smoothstep(0.04, 0.96, (density + brush_var).clamp(0.0, 1.0));
                        let paper_col = [0.955, 0.945, 0.915];
                        let pale_cyan = [
                            (0.56 - warm * 0.08).clamp(0.0, 1.0),
                            (0.76 - warm * 0.03).clamp(0.0, 1.0),
                            (0.86 + warm * 0.04).clamp(0.0, 1.0),
                        ];
                        let prussian = [
                            (0.06 + warm * 0.03).clamp(0.0, 1.0),
                            (0.24 - warm * 0.06).clamp(0.0, 1.0),
                            (0.50 + warm * 0.08).clamp(0.0, 1.0),
                        ];
                        let berlin = [
                            (0.025 + warm * 0.02).clamp(0.0, 1.0),
                            (0.075 - warm * 0.02).clamp(0.0, 1.0),
                            (0.20 + warm * 0.05).clamp(0.0, 1.0),
                        ];
                        let mut col = ramp_4(paper_col, pale_cyan, prussian, berlin, 0.28, 0.68, uv_curve);
                        // UV over-exposure bronze-slate solarization in extreme shadows
                        let solar = smoothstep(0.84, 1.0, density) * chem * 0.36;
                        if solar > 1e-4 {
                            col = lerp_rgb(col, [0.16, 0.17, 0.19], solar);
                        }
                        // Highlight brush edge texture & cotton fiber breakthrough
                        let fiber_miss = smoothstep(0.70, 0.95, pulp_h) * tooth * 0.32 * uv_curve;
                        lerp_rgb(col, paper_col, fiber_miss)
                    }
                    DarkroomProcess::LithPrint => {
                        let local_blur = lith_blur.as_ref().map(|b| b[y * w + x]).unwrap_or(density);
                        let infect =
                            (density * 0.68 + local_blur * (0.34 + chem * 0.36)).clamp(0.0, 1.0);
                        // Pepper grain characteristic of infectious hydroquinone lith development
                        let fine_grain = value_noise_2d(nx * 0.65, ny * 0.65, seed.wrapping_add(19)) - 0.5;
                        let coarse_pepper = hash_2i(nx.floor() as i32, ny.floor() as i32, seed ^ 0x51F3) - 0.5;
                        let shadow_gate = smoothstep(0.42, 0.85, infect);
                        let grit = (fine_grain * 0.22 + coarse_pepper * 0.18 * shadow_gate) * (0.35 + chem * 0.65);

                        let lith_tone = smoothstep(0.10, 0.82, (infect + grit).clamp(0.0, 1.0));
                        let paper_hi = [0.975, 0.925, 0.855];
                        let apricot_mid = [
                            (0.88 + warm * 0.05).clamp(0.0, 1.0),
                            (0.67 + warm * 0.06).clamp(0.0, 1.0),
                            (0.54 - warm * 0.10).clamp(0.0, 1.0),
                        ];
                        let lith_black = [0.065, 0.052, 0.048];
                        ramp_3(paper_hi, apricot_mid, lith_black, 0.44, lith_tone)
                    }
                    DarkroomProcess::GumBichromate => {
                        let paper_col = [0.955, 0.93, 0.875];
                        // Anisotropic hand-coated sensitizer brush strokes
                        let coat_brush = fbm_2d(nx * 0.006, ny * 0.022, seed.wrapping_add(37));
                        let wash_out = smoothstep(0.66, 0.94, l_adj);
                        let valley_gran = (1.0 - cold_tooth) * chem * 0.34 * (0.4 + 0.6 * density);
                        let pig_load = ((density * 0.92 + (coat_brush - 0.5) * 0.18 + valley_gran)
                            * (1.0 - wash_out * 0.62))
                            .clamp(0.0, 1.0);

                        // Multi-coat watercolor mineral palette (burnt sienna / ultramarine / charcoal)
                        let earth_mid = [
                            (0.56 + warm * 0.16).clamp(0.0, 1.0),
                            (0.36 + warm * 0.04).clamp(0.0, 1.0),
                            (0.28 - warm * 0.14).clamp(0.0, 1.0),
                        ];
                        let mineral_dark = [
                            (0.14 + warm * 0.06).clamp(0.0, 1.0),
                            (0.10 + warm * 0.01).clamp(0.0, 1.0),
                            (0.13 - warm * 0.05).clamp(0.0, 1.0),
                        ];
                        let gum_ramp = ramp_3(paper_col, earth_mid, mineral_dark, 0.48, pig_load);

                        // Blend back 42% of source chromatic hue for layered gum pigment separation
                        let src_tinted = [
                            (r0 + exp_shift * 0.6).clamp(0.0, 1.0),
                            (g0 + exp_shift * 0.6).clamp(0.0, 1.0),
                            (b0 + exp_shift * 0.6).clamp(0.0, 1.0),
                        ];
                        let blended = lerp_rgb(gum_ramp, src_tinted, 0.38 * (1.0 - wash_out * 0.5));
                        lerp_rgb(blended, paper_col, wash_out * 0.48 * (0.5 + 0.5 * tooth))
                    }
                    DarkroomProcess::SepiaTone => {
                        let tone = smoothstep(0.03, 0.97, density);
                        let ivory = [0.97, 0.948, 0.895];
                        let gold_sepia = [
                            (0.68 + warm * 0.08).clamp(0.0, 1.0),
                            (0.49 + warm * 0.03).clamp(0.0, 1.0),
                            (0.30 - warm * 0.08).clamp(0.0, 1.0),
                        ];
                        let umber_shadow = [
                            (0.11 + warm * 0.03).clamp(0.0, 1.0),
                            (0.065 + warm * 0.01).clamp(0.0, 1.0),
                            (0.035 - warm * 0.01).clamp(0.0, 1.0),
                        ];
                        let full_sepia = ramp_3(ivory, gold_sepia, umber_shadow, 0.48, tone);
                        // Split-bleach chemistry keeps crisp cool silver highlights while warming mid/shadows
                        let neutral = [l_adj, l_adj, l_adj];
                        let bleach_hi = (1.0 - smoothstep(0.15, 0.55, density)) * (1.0 - chem * 0.7);
                        lerp_rgb(full_sepia, neutral, bleach_hi)
                    }
                    DarkroomProcess::SeleniumTone => {
                        let tone = smoothstep(0.02, 0.96, density);
                        // Selenium deepens shadow D-max and adds cool plum-aubergine split toning
                        let pearl_hi = [0.955, 0.952, 0.958];
                        let plum_mid = [
                            (0.28 + warm * 0.08).clamp(0.0, 1.0),
                            (0.22 - warm * 0.03).clamp(0.0, 1.0),
                            (0.27 - warm * 0.06).clamp(0.0, 1.0),
                        ];
                        let dmax_black = [
                            (0.03 + chem * 0.01).clamp(0.0, 1.0),
                            0.018,
                            (0.035 - warm * 0.01).clamp(0.0, 1.0),
                        ];
                        let toned = ramp_3(pearl_hi, plum_mid, dmax_black, 0.58, tone);
                        let neutral = [l_adj, l_adj, l_adj];
                        let split = (0.30 + chem * 0.70) * smoothstep(0.12, 0.75, density);
                        lerp_rgb(neutral, toned, split)
                    }
                };

                // Tactile cotton rag cellulose tooth modulation
                if tooth > 1e-4 {
                    let relief = 1.0 + tooth * (0.12 * (pulp_h - 0.5) - 0.08 * pulp_occ);
                    out_rgb[0] *= relief;
                    out_rgb[1] *= relief;
                    out_rgb[2] *= relief;
                }

                row[i] = to_u8(out_rgb[0]);
                row[i + 1] = to_u8(out_rgb[1]);
                row[i + 2] = to_u8(out_rgb[2]);
                row[i + 3] = a;
            }
        });
}

/// Applies standalone optical edge vignette with aspect/roundness control and custom tint color.
pub fn apply_vignette(
    frame: &mut ImageFrame,
    amount: f32,
    midpoint: f32,
    roundness: f32,
    feather: f32,
    color: Option<[u8; 3]>,
) {
    let amt = amount.clamp(0.0, 1.0);
    if amt <= 1e-4 {
        return;
    }
    let w = frame.width as usize;
    let h = frame.height as usize;
    if w == 0 || h == 0 {
        return;
    }
    let wf = w as f32;
    let hf = h as f32;
    let aspect = wf / hf.max(1.0);
    let rnd = roundness.clamp(0.0, 1.0);
    let mid = midpoint.clamp(0.1, 0.95);
    let half_f = feather.clamp(0.05, 1.0) * 0.55;
    let sx = if aspect >= 1.0 { 1.0 + rnd * (aspect - 1.0) } else { 1.0 };
    let sy = if aspect < 1.0 { 1.0 + rnd * (1.0 / aspect - 1.0) } else { 1.0 };

    let target = color
        .map(|c| [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0])
        .unwrap_or([0.0, 0.0, 0.0]);

    frame
        .rgba
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let dy = ((y as f32 + 0.5) / hf - 0.5) * 2.0 * sy;
            for x in 0..w {
                let i = x * 4;
                if row[i + 3] == 0 {
                    continue;
                }
                let dx = ((x as f32 + 0.5) / wf - 0.5) * 2.0 * sx;
                let r = (dx * dx + dy * dy).sqrt() * std::f32::consts::FRAC_1_SQRT_2;
                let falloff = smoothstep(mid - half_f, mid + half_f, r) * amt;
                if falloff > 1e-4 {
                    let r0 = row[i] as f32 / 255.0;
                    let g0 = row[i + 1] as f32 / 255.0;
                    let b0 = row[i + 2] as f32 / 255.0;
                    row[i] = to_u8(r0 + (target[0] - r0) * falloff);
                    row[i + 1] = to_u8(g0 + (target[1] - g0) * falloff);
                    row[i + 2] = to_u8(b0 + (target[2] - b0) * falloff);
                }
            }
        });
}

/// Applies optical Brown-Conrady barrel/pincushion & fisheye lens distortion with lateral chromatic dispersion.
pub fn apply_lens_distortion(
    frame: &mut ImageFrame,
    strength: f32,
    fisheye: f32,
    zoom: f32,
    chromatic: f32,
) {
    let str_k = strength.clamp(-1.0, 1.0);
    let fish = fisheye.clamp(0.0, 1.0);
    let z = zoom.clamp(0.5, 2.0);
    let ca = chromatic.clamp(0.0, 1.0);
    if str_k.abs() <= 1e-4 && fish <= 1e-4 && (z - 1.0).abs() <= 1e-4 && ca <= 1e-4 {
        return;
    }

    let w = frame.width as usize;
    let h = frame.height as usize;
    if w == 0 || h == 0 {
        return;
    }
    let wf = w as f32;
    let hf = h as f32;
    let cx = wf * 0.5;
    let cy = hf * 0.5;
    let norm = (0.5 * wf.min(hf)).max(1.0);
    let inv_zoom_norm = 1.0 / (z * norm);
    let src = frame.rgba.clone();

    let ca_spread = ca * 0.032;
    let scale_r = 1.0 + ca_spread;
    let scale_b = 1.0 - ca_spread;

    frame
        .rgba
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let ny = (y as f32 + 0.5 - cy) * inv_zoom_norm;
            for x in 0..w {
                let nx = (x as f32 + 0.5 - cx) * inv_zoom_norm;
                let r = (nx * nx + ny * ny).sqrt();
                let r2 = r * r;

                let r_brown = if str_k >= 0.0 {
                    r * (1.0 + str_k * 0.52 * r2)
                } else {
                    r / (1.0 + (-str_k) * 0.58 * r2)
                };

                let r_fish = if fish > 1e-4 {
                    let fk = fish * 1.35;
                    (r_brown * fk).atan() / fk
                } else {
                    r_brown
                };

                let ratio = if r > 1e-6 { r_fish / r } else { 1.0 };
                let dx = nx * ratio * norm;
                let dy = ny * ratio * norm;

                let g_px = sample_bounded_rgba(&src, w, h, cx + dx, cy + dy);
                let (rr, bb) = if ca > 1e-4 {
                    let r_px = sample_bounded_rgba(&src, w, h, cx + dx * scale_r, cy + dy * scale_r);
                    let b_px = sample_bounded_rgba(&src, w, h, cx + dx * scale_b, cy + dy * scale_b);
                    (r_px[0], b_px[2])
                } else {
                    (g_px[0], g_px[2])
                };

                let i = x * 4;
                row[i] = to_u8(rr);
                row[i + 1] = to_u8(g_px[1]);
                row[i + 2] = to_u8(bb);
                row[i + 3] = to_u8(g_px[3]);
            }
        });
}

/// Applies directional Linear, Radial Zoom, or Rotational Spin motion blur.
#[allow(clippy::too_many_arguments)]
pub fn apply_motion_blur(
    frame: &mut ImageFrame,
    mode: MotionBlurMode,
    amount: f32,
    angle: f32,
    center_x: f32,
    center_y: f32,
    samples: u32,
    spatial_scale: f32,
) {
    let amt = amount.clamp(0.0, 1.0);
    if amt <= 1e-4 {
        return;
    }
    let w = frame.width as usize;
    let h = frame.height as usize;
    if w == 0 || h == 0 {
        return;
    }

    let s = spatial_scale.max(0.05);
    let taps = samples.clamp(4, 32) as usize;
    let wf = w as f32;
    let hf = h as f32;
    let cx = center_x.clamp(0.0, 1.0) * wf;
    let cy = center_y.clamp(0.0, 1.0) * hf;
    let rad = angle.to_radians();
    let (sin_a, cos_a) = rad.sin_cos();
    let lin_reach = amt * 46.0 * s;
    let max_spin_rad = amt * 0.42;
    let zoom_reach = amt * 0.34;
    let src = frame.rgba.clone();

    frame
        .rgba
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let yf = y as f32;
            let dy_c = yf - cy;
            for x in 0..w {
                let i = x * 4;
                let si = (y * w + x) * 4;
                if src[si + 3] == 0 {
                    continue;
                }
                let xf = x as f32;
                let dx_c = xf - cx;

                let mut acc_r = 0.0f32;
                let mut acc_g = 0.0f32;
                let mut acc_b = 0.0f32;
                let mut acc_a = 0.0f32;
                let mut w_sum = 0.0f32;

                for t in 0..taps {
                    let u = if taps > 1 {
                        (t as f32 / (taps - 1) as f32) * 2.0 - 1.0
                    } else {
                        0.0
                    };
                    // Smooth triangular tent weight centered on t=0
                    let wt = 1.0 - 0.65 * u.abs();
                    let (sx, sy) = match mode {
                        MotionBlurMode::Linear => (xf + cos_a * lin_reach * u, yf + sin_a * lin_reach * u),
                        MotionBlurMode::RadialZoom => {
                            let scale = (1.0 - zoom_reach * u).max(0.1);
                            (cx + dx_c * scale, cy + dy_c * scale)
                        }
                        MotionBlurMode::RadialSpin => {
                            let theta = u * max_spin_rad;
                            let (st, ct) = theta.sin_cos();
                            (cx + dx_c * ct - dy_c * st, cy + dx_c * st + dy_c * ct)
                        }
                    };

                    let px = sample_rgba_bilinear(&src, w, h, sx, sy);
                    let pa = px[3];
                    acc_r += px[0] * pa * wt;
                    acc_g += px[1] * pa * wt;
                    acc_b += px[2] * pa * wt;
                    acc_a += pa * wt;
                    w_sum += wt;
                }

                let avg_a = if w_sum > 0.0 { acc_a / w_sum } else { 0.0 };
                if acc_a > 1e-5 {
                    row[i] = to_u8(acc_r / acc_a);
                    row[i + 1] = to_u8(acc_g / acc_a);
                    row[i + 2] = to_u8(acc_b / acc_a);
                    row[i + 3] = to_u8(avg_a);
                }
            }
        });
}

/// Isolates a target HSV hue/color while desaturating the background (or vice versa when inverted).
pub fn apply_selective_color(
    frame: &mut ImageFrame,
    target_color: [u8; 3],
    tolerance: f32,
    softness: f32,
    desaturate_bg: f32,
    boost_target: f32,
    invert: bool,
) {
    let tol = tolerance.clamp(0.03, 0.8);
    let soft = softness.clamp(0.02, 0.6);
    let desat = desaturate_bg.clamp(0.0, 1.0);
    let boost = boost_target.clamp(-0.5, 1.0);

    let (th, ts, _tv) = rgb_to_hsv(
        target_color[0] as f32 / 255.0,
        target_color[1] as f32 / 255.0,
        target_color[2] as f32 / 255.0,
    );
    let w = frame.width as usize;

    frame.rgba.par_chunks_exact_mut(w * 4).for_each(|row| {
        for x in 0..w {
            let i = x * 4;
            if row[i + 3] == 0 {
                continue;
            }
            let r = row[i] as f32 / 255.0;
            let g = row[i + 1] as f32 / 255.0;
            let b = row[i + 2] as f32 / 255.0;
            let lum = luminance(r, g, b);
            let (h, s, _) = rgb_to_hsv(r, g, b);

            let mut dh = (h - th).abs();
            if dh > 0.5 {
                dh = 1.0 - dh;
            }
            // Convert hue turn distance [0..0.5] into normalized [0..1] scale
            let hue_dist = dh * 2.0;
            // Require minimum saturation when targeting chromatic hues so gray pixels don't leak
            let sat_gate = if ts > 0.12 {
                smoothstep(0.04, 0.22, s)
            } else {
                1.0 - smoothstep(0.18, 0.45, s)
            };

            let mut mask = (1.0 - smoothstep(tol * 0.5, tol + soft, hue_dist)) * sat_gate;
            if invert {
                mask = 1.0 - mask;
            }

            // Desaturate background pixels and optionally boost selected target saturation
            let sat_mult = (1.0 - desat) + mask * (desat + boost);
            let nr = lum + (r - lum) * sat_mult;
            let ng = lum + (g - lum) * sat_mult;
            let nb = lum + (b - lum) * sat_mult;

            row[i] = to_u8(nr);
            row[i + 1] = to_u8(ng);
            row[i + 2] = to_u8(nb);
        }
    });
}
