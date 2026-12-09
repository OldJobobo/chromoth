use std::f32::consts::TAU;

use rayon::prelude::*;

use crate::palette::luminance;
use crate::print_fx::{fbm_2d, hash_2i, sample_rgba_bilinear, smoothstep, value_noise_2d};
use crate::types::ImageFrame;

#[inline]
fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[inline]
fn caustic_voronoi(x: f32, y: f32, phase: f32, seed: u32) -> f32 {
    let kx = x.floor() as i32;
    let ky = y.floor() as i32;
    let mut f1 = 9.0f32;
    let mut f2 = 9.0f32;
    for dy in -1..=1i32 {
        for dx in -1..=1i32 {
            let ix = kx + dx;
            let iy = ky + dy;
            let h1 = hash_2i(ix, iy, seed);
            let h2 = hash_2i(ix + 19, iy + 37, seed.wrapping_add(11));
            let ang = h1 * TAU + phase;
            let ox = 0.5 + 0.34 * ang.cos();
            let oy = 0.5 + 0.34 * (ang + h2 * 2.1).sin();
            let vx = ix as f32 + ox - x;
            let vy = iy as f32 + oy - y;
            let d = (vx * vx + vy * vy).sqrt();
            if d < f1 {
                f2 = f1;
                f1 = d;
            } else if d < f2 {
                f2 = d;
            }
        }
    }
    (f2 - f1).max(0.0)
}

#[allow(clippy::too_many_arguments)]
pub fn apply_water_caustics(
    frame: &mut ImageFrame,
    intensity: f32,
    scale: f32,
    chromatic: f32,
    speed: f32,
    seed: u32,
    frame_index: u32,
    total_frames: u32,
    spatial_scale: f32,
) {
    let inten = intensity.clamp(0.0, 1.0);
    if inten <= 1e-4 {
        return;
    }
    let w = frame.width as usize;
    let h = frame.height as usize;
    let wf = w.max(1) as f32;
    let hf = h.max(1) as f32;
    let min_d = wf.min(hf);
    let sc = scale.clamp(0.3, 3.0);
    let chr = chromatic.clamp(0.0, 1.0);
    let total = total_frames.max(1) as f32;
    let phase = ((frame_index % total_frames.max(1)) as f32 / total) * TAU * speed.clamp(0.0, 4.0);
    let refr_px = 14.0 * inten * spatial_scale.max(0.05);
    let src = frame.rgba.clone();

    frame
        .rgba
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let py = (2.0 * y as f32 - hf) / min_d;
            for x in 0..w {
                let i = x * 4;
                let a = src[(y * w + x) * 4 + 3];
                if a == 0 {
                    continue;
                }
                let px = (2.0 * x as f32 - wf) / min_d;
                let u = px * (3.6 * sc);
                let v = py * (3.6 * sc);
                let w1 = caustic_voronoi(u, v, phase, seed);
                let w2 = caustic_voronoi(u * 1.42 + 2.3, v * 1.42 - 1.7, -phase, seed.wrapping_add(53));
                let web_r = ((-w1 * 7.5).exp() * 0.65 + (-w2 * 8.2).exp() * 0.55).clamp(0.0, 1.5);
                let web_g = ((-(caustic_voronoi(u + 0.04 * chr, v, phase, seed)) * 7.5).exp() * 0.65
                    + (-w2 * 8.2).exp() * 0.55)
                    .clamp(0.0, 1.5);
                let web_b = ((-(caustic_voronoi(u - 0.05 * chr, v + 0.03 * chr, phase, seed)) * 7.5).exp() * 0.65
                    + (-w2 * 8.2).exp() * 0.55)
                    .clamp(0.0, 1.5);

                let dx = (fbm_2d(u * 0.65 + phase.cos() * 0.4, v * 0.65 + phase.sin() * 0.4, seed.wrapping_add(7)) - 0.5) * refr_px;
                let dy = (fbm_2d(u * 0.65 - phase.sin() * 0.4 + 4.1, v * 0.65 + phase.cos() * 0.4, seed.wrapping_add(19)) - 0.5) * refr_px;
                let s_r = sample_rgba_bilinear(&src, w, h, x as f32 + dx * (1.0 + 0.28 * chr), y as f32 + dy)[0];
                let s_g = sample_rgba_bilinear(&src, w, h, x as f32 + dx, y as f32 + dy)[1];
                let s_b = sample_rgba_bilinear(&src, w, h, x as f32 + dx * (1.0 - 0.28 * chr), y as f32 + dy)[2];

                let lum = luminance(s_r, s_g, s_b);
                let env = 0.28 + 0.72 * lum;
                let cr = (s_r + web_r * 0.52 * inten * env).clamp(0.0, 1.0);
                let cg = (s_g + web_g * 0.64 * inten * env).clamp(0.0, 1.0);
                let cb = (s_b + web_b * 0.76 * inten * env).clamp(0.0, 1.0);
                row[i] = to_u8(cr);
                row[i + 1] = to_u8(cg);
                row[i + 2] = to_u8(cb);
                row[i + 3] = a;
            }
        });
}

#[allow(clippy::too_many_arguments)]
pub fn apply_liquid_chrome(
    frame: &mut ImageFrame,
    amount: f32,
    scale: f32,
    specular: f32,
    tint: Option<[u8; 3]>,
    speed: f32,
    seed: u32,
    frame_index: u32,
    total_frames: u32,
    spatial_scale: f32,
) {
    let amt = amount.clamp(0.0, 1.0);
    if amt <= 1e-4 {
        return;
    }
    let w = frame.width as usize;
    let h = frame.height as usize;
    let wf = w.max(1) as f32;
    let hf = h.max(1) as f32;
    let min_d = wf.min(hf);
    let sc = scale.clamp(0.3, 3.0);
    let spec_k = specular.clamp(0.0, 1.5);
    let total = total_frames.max(1) as f32;
    let phase = ((frame_index % total_frames.max(1)) as f32 / total) * TAU * speed.clamp(0.0, 4.0);
    let tint_rgb = tint.map(|c| [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0]).unwrap_or([0.92, 0.96, 1.0]);
    let warp_px = 26.0 * amt * spatial_scale.max(0.05);
    let src = frame.rgba.clone();

    let eval_h = |qx: f32, qy: f32| -> f32 {
        let u = qx * (2.8 * sc);
        let v = qy * (2.8 * sc);
        let w1 = fbm_2d(u + phase.cos() * 0.55, v + phase.sin() * 0.55, seed);
        let w2 = fbm_2d(u - phase.sin() * 0.55 + 3.4, v + phase.cos() * 0.55 - 2.1, seed.wrapping_add(23));
        let wave = (u * 1.9 + w1 * 4.2 + phase).sin() * 0.5 + (v * 2.1 - w2 * 3.8 - phase).cos() * 0.5;
        0.55 * w1 + 0.30 * w2 + 0.25 * wave
    };

    frame
        .rgba
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let py = (2.0 * y as f32 - hf) / min_d;
            for x in 0..w {
                let i = x * 4;
                let si = (y * w + x) * 4;
                let a = src[si + 3];
                if a == 0 {
                    continue;
                }
                let px = (2.0 * x as f32 - wf) / min_d;
                let eps = 0.008;
                let h0 = eval_h(px, py);
                let hx = eval_h(px + eps, py);
                let hy = eval_h(px, py + eps);
                let gx = (hx - h0) / eps;
                let gy = (hy - h0) / eps;
                let inv_n = (gx * gx + gy * gy + 1.0).sqrt().recip();
                let nx = -gx * inv_n;
                let ny = -gy * inv_n;
                let nz = inv_n;

                let refr = sample_rgba_bilinear(&src, w, h, x as f32 + nx * warp_px, y as f32 + ny * warp_px);
                let base_lum = luminance(refr[0], refr[1], refr[2]);

                let env_y = (ny * 0.72 + nx * 0.35 + base_lum * 0.55).clamp(-1.0, 1.0);
                let band = (0.5 + 0.5 * (env_y * 7.5 + h0 * 3.0).cos()).powf(1.8);
                let rim = (1.0 - nz).clamp(0.0, 1.0).powf(2.2);
                let spec_hi = (nx * -0.45 + ny * -0.55 + nz * 0.70).max(0.0).powf(12.0) * spec_k;
                let metal = (0.14 + 0.78 * band + 0.42 * rim * spec_k + spec_hi).clamp(0.0, 1.35);

                let chr_r = (refr[0] * 0.38 + metal * tint_rgb[0] * 0.78 + 0.14 * rim).clamp(0.0, 1.0);
                let chr_g = (refr[1] * 0.38 + metal * tint_rgb[1] * 0.78 + 0.10 * rim).clamp(0.0, 1.0);
                let chr_b = (refr[2] * 0.38 + metal * tint_rgb[2] * 0.78 + 0.18 * rim).clamp(0.0, 1.0);

                let orig_r = src[si] as f32 / 255.0;
                let orig_g = src[si + 1] as f32 / 255.0;
                let orig_b = src[si + 2] as f32 / 255.0;
                row[i] = to_u8(orig_r + (chr_r - orig_r) * amt);
                row[i + 1] = to_u8(orig_g + (chr_g - orig_g) * amt);
                row[i + 2] = to_u8(orig_b + (chr_b - orig_b) * amt);
                row[i + 3] = a;
            }
        });
}

#[allow(clippy::too_many_arguments)]
pub fn apply_topographic_isolines(
    frame: &mut ImageFrame,
    levels: u32,
    line_width: f32,
    elevation_warp: f32,
    color: Option<[u8; 3]>,
    speed: f32,
    mix_amt: f32,
    frame_index: u32,
    total_frames: u32,
    spatial_scale: f32,
) {
    let m = mix_amt.clamp(0.0, 1.0);
    if m <= 1e-4 {
        return;
    }
    let w = frame.width as usize;
    let h = frame.height as usize;
    let wf = w.max(1) as f32;
    let hf = h.max(1) as f32;
    let min_d = wf.min(hf);
    let lvls = levels.clamp(4, 32) as f32;
    let lw = (line_width.clamp(0.4, 3.5) * 0.048).clamp(0.015, 0.24);
    let warp = elevation_warp.clamp(0.0, 1.0);
    let total = total_frames.max(1) as f32;
    let phase = ((frame_index % total_frames.max(1)) as f32 / total) * TAU * speed.clamp(0.0, 4.0);
    let step = (1.5 * spatial_scale.max(0.05)).round().max(1.0) as usize;
    let src = frame.rgba.clone();
    let ink_override = color.map(|c| [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0]);

    let phase_cos = phase.cos() * 0.35;
    let phase_sin = phase.sin() * 0.35;
    let phase_turn = phase / TAU;
    let mut elev = vec![0.0f32; w * h];
    elev.par_chunks_exact_mut(w)
        .enumerate()
        .for_each(|(y, e_row)| {
            let py = (2.0 * y as f32 - hf) / min_d;
            for x in 0..w {
                let si = (y * w + x) * 4;
                let lum = luminance(src[si] as f32 / 255.0, src[si + 1] as f32 / 255.0, src[si + 2] as f32 / 255.0);
                let val = if warp > 1e-4 {
                    let px = (2.0 * x as f32 - wf) / min_d;
                    let n = fbm_2d(px * 2.4 + phase_cos, py * 2.4 + phase_sin, 311);
                    (lum * (1.0 - warp * 0.55) + n * (warp * 0.65)).clamp(0.0, 1.0)
                } else {
                    lum
                };
                e_row[x] = val * lvls + phase_turn;
            }
        });

    frame
        .rgba
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let ym = y.saturating_sub(step);
            let yp = (y + step).min(h - 1);
            for x in 0..w {
                let i = x * 4;
                let si = (y * w + x) * 4;
                let a = src[si + 3];
                if a == 0 {
                    continue;
                }
                let xm = x.saturating_sub(step);
                let xp = (x + step).min(w - 1);
                let e0 = elev[y * w + x];
                let ex = elev[y * w + xp];
                let ey = elev[yp * w + x];
                let emx = elev[y * w + xm];
                let emy = elev[ym * w + x];
                let grad = (((ex - emx) * 0.5).powi(2) + ((ey - emy) * 0.5).powi(2)).sqrt().max(0.015);
                let dist_to_line = (e0.rem_euclid(1.0) - 0.5).abs();
                let aa_dist = dist_to_line / (grad * 1.15 + 0.08);
                let stroke = 1.0 - smoothstep(lw * 0.5, lw * 1.45, aa_dist);

                let r0 = src[si] as f32 / 255.0;
                let g0 = src[si + 1] as f32 / 255.0;
                let b0 = src[si + 2] as f32 / 255.0;
                let line_col = ink_override.unwrap_or_else(|| {
                    let lum = luminance(r0, g0, b0);
                    if lum > 0.5 { [0.06, 0.07, 0.09] } else { [0.94, 0.96, 0.92] }
                });
                let eff = stroke * m;
                row[i] = to_u8(r0 + (line_col[0] - r0) * eff);
                row[i + 1] = to_u8(g0 + (line_col[1] - g0) * eff);
                row[i + 2] = to_u8(b0 + (line_col[2] - b0) * eff);
                row[i + 3] = a;
            }
        });
}

#[allow(clippy::too_many_arguments)]
pub fn apply_domain_warped_smoke(
    frame: &mut ImageFrame,
    density: f32,
    scale: f32,
    turbulence: f32,
    tint: Option<[u8; 3]>,
    speed: f32,
    seed: u32,
    frame_index: u32,
    total_frames: u32,
) {
    let dens = density.clamp(0.0, 1.0);
    if dens <= 1e-4 {
        return;
    }
    let w = frame.width as usize;
    let h = frame.height as usize;
    let wf = w.max(1) as f32;
    let hf = h.max(1) as f32;
    let min_d = wf.min(hf);
    let sc = scale.clamp(0.3, 3.0);
    let turb = turbulence.clamp(0.0, 1.0);
    let total = total_frames.max(1) as f32;
    let phase = ((frame_index % total_frames.max(1)) as f32 / total) * TAU * speed.clamp(0.0, 4.0);
    let ox = phase.cos() * 0.65;
    let oy = phase.sin() * 0.65;
    let smoke_col = tint.map(|c| [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0]).unwrap_or([0.84, 0.88, 0.94]);

    frame
        .rgba
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let py = (2.0 * y as f32 - hf) / min_d;
            for x in 0..w {
                let i = x * 4;
                let a = row[i + 3];
                if a == 0 {
                    continue;
                }
                let px = (2.0 * x as f32 - wf) / min_d;
                let u = px * (2.2 * sc);
                let v = py * (2.2 * sc);
                let qx = fbm_2d(u + ox, v + oy, seed);
                let qy = fbm_2d(u - oy + 5.2, v + ox + 1.3, seed.wrapping_add(17));
                let rx = fbm_2d(u + (1.2 + 2.4 * turb) * qx + 1.7, v + (1.2 + 2.4 * turb) * qy + 9.2, seed.wrapping_add(37));
                let ry = fbm_2d(u + (1.2 + 2.4 * turb) * qx + 8.3, v + (1.2 + 2.4 * turb) * qy + 2.8, seed.wrapping_add(59));
                let f = fbm_2d(u + 1.8 * rx, v + 1.8 * ry, seed.wrapping_add(83));
                let plume = smoothstep(0.24, 0.82, f) * dens;

                let r0 = row[i] as f32 / 255.0;
                let g0 = row[i + 1] as f32 / 255.0;
                let b0 = row[i + 2] as f32 / 255.0;
                let s_r = smoke_col[0] * (0.68 + 0.36 * rx);
                let s_g = smoke_col[1] * (0.68 + 0.36 * f);
                let s_b = smoke_col[2] * (0.72 + 0.34 * ry);
                let out_r = (r0 * (1.0 - plume * 0.65) + s_r * plume).clamp(0.0, 1.0);
                let out_g = (g0 * (1.0 - plume * 0.65) + s_g * plume).clamp(0.0, 1.0);
                let out_b = (b0 * (1.0 - plume * 0.65) + s_b * plume).clamp(0.0, 1.0);
                row[i] = to_u8(out_r);
                row[i + 1] = to_u8(out_g);
                row[i + 2] = to_u8(out_b);
            }
        });
}

#[inline]
fn crumple_height(x: f32, y: f32, seed: u32) -> (f32, f32) {
    let kx = x.floor() as i32;
    let ky = y.floor() as i32;
    let mut f1 = 9.0f32;
    let mut f2 = 9.0f32;
    for dy in -1..=1i32 {
        for dx in -1..=1i32 {
            let ix = kx + dx;
            let iy = ky + dy;
            let rx = hash_2i(ix, iy, seed);
            let ry = hash_2i(ix + 31, iy + 13, seed.wrapping_add(7));
            let vx = ix as f32 + 0.12 + 0.76 * rx - x;
            let vy = iy as f32 + 0.12 + 0.76 * ry - y;
            let d = (vx * vx + vy * vy).sqrt();
            if d < f1 {
                f2 = f1;
                f1 = d;
            } else if d < f2 {
                f2 = d;
            }
        }
    }
    let ridge = (f2 - f1).max(0.0);
    let h = f1 * 0.68 + 0.18 * value_noise_2d(x * 3.5, y * 3.5, seed.wrapping_add(41));
    (h, ridge)
}

#[allow(clippy::too_many_arguments)]
pub fn apply_crumpled_paper(
    frame: &mut ImageFrame,
    depth: f32,
    scale: f32,
    light_angle: f32,
    sheen: f32,
    seed: u32,
    spatial_scale: f32,
) {
    let dep = depth.clamp(0.0, 1.0);
    if dep <= 1e-4 {
        return;
    }
    let w = frame.width as usize;
    let h = frame.height as usize;
    let wf = w.max(1) as f32;
    let hf = h.max(1) as f32;
    let min_d = wf.min(hf);
    let sc = scale.clamp(0.3, 3.0);
    let sh = sheen.clamp(0.0, 1.0);
    let rad = light_angle.to_radians();
    let lx = rad.cos() * 0.82;
    let ly = rad.sin() * 0.82;
    let lz = 0.57f32;
    let warp_px = 9.0 * dep * spatial_scale.max(0.05);
    let src = frame.rgba.clone();

    frame
        .rgba
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let py = (2.0 * y as f32 - hf) / min_d;
            for x in 0..w {
                let i = x * 4;
                let a = src[(y * w + x) * 4 + 3];
                if a == 0 {
                    continue;
                }
                let px = (2.0 * x as f32 - wf) / min_d;
                let u = px * (3.2 * sc);
                let v = py * (3.2 * sc);
                let eps = 0.025;
                let (h0, ridge) = crumple_height(u, v, seed);
                let (hx, _) = crumple_height(u + eps, v, seed);
                let (hy, _) = crumple_height(u, v + eps, seed);
                let gx = (hx - h0) / eps;
                let gy = (hy - h0) / eps;
                let inv_n = (gx * gx + gy * gy + 1.0).sqrt().recip();
                let nx = -gx * inv_n;
                let ny = -gy * inv_n;
                let nz = inv_n;

                let sampled = sample_rgba_bilinear(&src, w, h, x as f32 + nx * warp_px, y as f32 + ny * warp_px);
                let ndl = (nx * lx + ny * ly + nz * lz).clamp(0.0, 1.0);
                let shade = 1.0 - dep * 0.48 + dep * 0.72 * ndl;
                let crease_line = (-ridge * 22.0).exp();
                let crease_hi = crease_line * (0.14 + 0.34 * sh) * dep;
                let out_r = (sampled[0] * shade + crease_hi * 0.98).clamp(0.0, 1.0);
                let out_g = (sampled[1] * shade + crease_hi * 0.96).clamp(0.0, 1.0);
                let out_b = (sampled[2] * shade + crease_hi * 0.92).clamp(0.0, 1.0);
                row[i] = to_u8(out_r);
                row[i + 1] = to_u8(out_g);
                row[i + 2] = to_u8(out_b);
                row[i + 3] = a;
            }
        });
}

pub fn apply_dithered_posterize(
    frame: &mut ImageFrame,
    levels: u32,
    dither_strength: f32,
    contour_bias: f32,
    mix_amt: f32,
) {
    let m = mix_amt.clamp(0.0, 1.0);
    if m <= 1e-4 {
        return;
    }
    let w = frame.width as usize;
    let h = frame.height as usize;
    let lvls = levels.clamp(2, 16) as f32;
    let steps = (lvls - 1.0).max(1.0);
    let d_str = dither_strength.clamp(0.0, 1.0);
    let c_bias = contour_bias.clamp(0.0, 1.0);
    let src_opt = if c_bias > 1e-4 {
        Some(frame.rgba.clone())
    } else {
        None
    };

    let bayer4 = |x: usize, y: usize| -> f32 {
        let mut acc = 0u32;
        for b in 0..2u32 {
            let bx = ((x as u32) >> b) & 1;
            let by = ((y as u32) >> b) & 1;
            let q = ((bx ^ by) << 1) | by;
            acc = (acc << 2) | q;
        }
        ((acc as f32 + 0.5) / 16.0) - 0.5
    };

    frame
        .rgba
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let yp = (y + 1).min(h - 1);
            for x in 0..w {
                let i = x * 4;
                let a = row[i + 3];
                if a == 0 {
                    continue;
                }
                let r0 = row[i] as f32 / 255.0;
                let g0 = row[i + 1] as f32 / 255.0;
                let b0 = row[i + 2] as f32 / 255.0;
                let d_off = (bayer4(x, y) * d_str) / steps;
                let mut qr = ((r0 + d_off).clamp(0.0, 1.0) * steps).round() / steps;
                let mut qg = ((g0 + d_off).clamp(0.0, 1.0) * steps).round() / steps;
                let mut qb = ((b0 + d_off).clamp(0.0, 1.0) * steps).round() / steps;

                if let Some(src) = src_opt.as_deref() {
                    let xp = (x + 1).min(w - 1);
                    let l0 = (luminance(r0, g0, b0) * steps).round();
                    let lx = (luminance(
                        src[(y * w + xp) * 4] as f32 / 255.0,
                        src[(y * w + xp) * 4 + 1] as f32 / 255.0,
                        src[(y * w + xp) * 4 + 2] as f32 / 255.0,
                    ) * steps)
                        .round();
                    let ly = (luminance(
                        src[(yp * w + x) * 4] as f32 / 255.0,
                        src[(yp * w + x) * 4 + 1] as f32 / 255.0,
                        src[(yp * w + x) * 4 + 2] as f32 / 255.0,
                    ) * steps)
                        .round();
                    if (l0 - lx).abs() > 0.5 || (l0 - ly).abs() > 0.5 {
                        let dark = 1.0 - c_bias * 0.62;
                        qr *= dark;
                        qg *= dark;
                        qb *= dark;
                    }
                }

                row[i] = to_u8(r0 + (qr - r0) * m);
                row[i + 1] = to_u8(g0 + (qg - g0) * m);
                row[i + 2] = to_u8(b0 + (qb - b0) * m);
            }
        });
}
