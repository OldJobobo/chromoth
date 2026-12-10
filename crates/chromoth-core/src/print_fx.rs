//! Physical print, paper, pigment, graphite, dry-brush, and fold/deckle Post-FX.
//!
//! Procedural formulas adapted from Gökay Aydoğan's `glsl-studies` (MIT License)
//! and ported to resolution-independent, Rayon-parallelized 2D Rust.

use std::f32::consts::TAU;
use std::sync::OnceLock;

use rayon::prelude::*;

use crate::palette::luminance;
use crate::types::{GraphiteBrushMode, ImageFrame, PaperFoldLayout};

const TILE_SIZE: usize = 512;
const TILE_MASK: usize = TILE_SIZE - 1;

/// Seamless 512x512 precomputed cellulose paper tile.
/// Each texel stores `[pulp_height, pulp_occlusion, cold_press_tooth, cotton_strands]`,
/// all normalized in `0.0..=1.0`.
pub(crate) struct CelluloseTile {
    data: Vec<[f32; 4]>,
}

static CELLULOSE_TILE: OnceLock<CelluloseTile> = OnceLock::new();

pub(crate) fn cellulose_tile() -> &'static CelluloseTile {
    CELLULOSE_TILE.get_or_init(CelluloseTile::build)
}

#[inline]
pub(crate) fn hash_2i(ix: i32, iy: i32, seed: u32) -> f32 {
    let ux = (ix as u32).wrapping_add(seed.wrapping_mul(747_796_405));
    let uy = (iy as u32).wrapping_add(seed.wrapping_mul(2_891_336_453));
    let mut n = ux.wrapping_mul(1_597_334_677) ^ uy.wrapping_mul(3_812_015_801);
    n = (n ^ (n >> 16)).wrapping_mul(2_246_822_519);
    n = (n ^ (n >> 13)).wrapping_mul(3_266_489_917);
    ((n ^ (n >> 16)) >> 8) as f32 * (1.0 / 16_777_216.0)
}

#[inline]
fn periodic_noise(x: f32, y: f32, period: i32, seed: u32) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);

    let x0 = ix.rem_euclid(period);
    let y0 = iy.rem_euclid(period);
    let x1 = (x0 + 1).rem_euclid(period);
    let y1 = (y0 + 1).rem_euclid(period);

    let a = hash_2i(x0, y0, seed);
    let b = hash_2i(x1, y0, seed);
    let c = hash_2i(x0, y1, seed);
    let d = hash_2i(x1, y1, seed);
    let top = a + (b - a) * ux;
    let bot = c + (d - c) * ux;
    top + (bot - top) * uy
}

#[inline]
pub(crate) fn value_noise_2d(x: f32, y: f32, seed: u32) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);

    let a = hash_2i(ix, iy, seed);
    let b = hash_2i(ix + 1, iy, seed);
    let c = hash_2i(ix, iy + 1, seed);
    let d = hash_2i(ix + 1, iy + 1, seed);
    let top = a + (b - a) * ux;
    let bot = c + (d - c) * ux;
    top + (bot - top) * uy
}

#[inline]
pub(crate) fn fbm_2d(mut x: f32, mut y: f32, seed: u32) -> f32 {
    let mut sum = 0.0f32;
    let mut amp = 0.52f32;
    for oct in 0..4u32 {
        sum += amp * value_noise_2d(x, y, seed.wrapping_add(oct * 37));
        let nx = 1.67 * x + 1.21 * y + 5.1;
        let ny = -1.21 * x + 1.67 * y + 7.6;
        x = nx;
        y = ny;
        amp *= 0.48;
    }
    sum
}

#[inline]
pub(crate) fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let diff = edge1 - edge0;
    if diff.abs() < 1e-6 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / diff).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

impl CelluloseTile {
    fn build() -> Self {
        let len = TILE_SIZE * TILE_SIZE;
        let mut pulp_h = vec![0.0f32; len];
        let mut pulp_occ = vec![0.0f32; len];
        let mut strands = vec![0.0f32; len];

        // 3 rotated cellulose sheets (0.29 + 1.08 * sheet radians) splatted toroidally
        // for exact arbitrary fiber angles with 100% seamless wrapping.
        let size_f = TILE_SIZE as f32;
        for sheet in 0..3u32 {
            let base_angle = 0.29 + 1.08 * sheet as f32;
            let count = 780u32;
            for i in 0..count {
                let s0 = hash_2i(i as i32, sheet as i32 * 19 + 3, 101);
                let s1 = hash_2i(i as i32 + 31, sheet as i32 * 41 + 7, 202);
                let s2 = hash_2i(i as i32 + 73, sheet as i32 * 67 + 11, 303);
                let s3 = hash_2i(i as i32 + 137, sheet as i32 * 89 + 17, 404);

                let cx = s0 * size_f;
                let cy = s1 * size_f;
                let angle = base_angle + (s2 - 0.5) * 0.44;
                let (sin_a, cos_a) = angle.sin_cos();
                let half_len = 8.0 + 18.0 * s3;
                let base_rad = 1.15 + 1.45 * s2;
                let bend = (s3 - 0.5) * 2.2;
                let amp = 0.15 + 0.20 * s2;

                let bound = (half_len + base_rad + 3.5).ceil() as i32;
                let icx = cx.floor() as i32;
                let icy = cy.floor() as i32;
                let inv_hl = 1.0 / half_len.max(1.0);

                for dy_i in -bound..=bound {
                    let wy = (icy + dy_i).rem_euclid(TILE_SIZE as i32) as usize;
                    let dy = (icy + dy_i) as f32 - cy;
                    for dx_i in -bound..=bound {
                        let dx = (icx + dx_i) as f32 - cx;
                        let lx = dx * cos_a + dy * sin_a;
                        if lx.abs() > half_len {
                            continue;
                        }
                        let ly = -dx * sin_a + dy * cos_a;
                        let u = (lx * inv_hl).clamp(-1.0, 1.0);
                        let curve = bend * u * u + 0.55 * (3.0 * u + s0 * 5.0).sin();
                        let off_y = ly - curve;
                        let taper = (1.0 - u * u).max(0.0);
                        let rad = (base_rad * taper.sqrt()).max(0.45);
                        if off_y.abs() > rad + 2.4 {
                            continue;
                        }
                        let wx = (icx + dx_i).rem_euclid(TILE_SIZE as i32) as usize;
                        let idx = wy * TILE_SIZE + wx;
                        let ribbon = (1.0 - off_y.abs() / rad).clamp(0.0, 1.0);
                        pulp_h[idx] += ribbon * amp;
                        let occ_arg = (off_y + 1.15) / 1.15;
                        pulp_occ[idx] += (-occ_arg * occ_arg).exp() * taper * 0.14;
                    }
                }
            }
        }

        // Fine curled cotton surface strands
        for i in 0..950u32 {
            let s0 = hash_2i(i as i32, 13, 505);
            let s1 = hash_2i(i as i32 + 19, 29, 606);
            let s2 = hash_2i(i as i32 + 53, 47, 707);
            let s3 = hash_2i(i as i32 + 73, 61, 808);
            let cx = s0 * size_f;
            let cy = s1 * size_f;
            let angle = s2 * TAU;
            let (sin_a, cos_a) = angle.sin_cos();
            let half_len = 3.5 + 6.5 * s3;
            let bend = 0.22 * (s2 - 0.5) * 2.0;
            let strength = 0.25 + 0.75 * s3;
            let bound = (half_len + 2.0).ceil() as i32;
            let icx = cx.floor() as i32;
            let icy = cy.floor() as i32;
            for dy_i in -bound..=bound {
                let wy = (icy + dy_i).rem_euclid(TILE_SIZE as i32) as usize;
                let dy = (icy + dy_i) as f32 - cy;
                for dx_i in -bound..=bound {
                    let dx = (icx + dx_i) as f32 - cx;
                    let lx = dx * cos_a + dy * sin_a;
                    let ly = -dx * sin_a + dy * cos_a + bend * (lx * 0.25) * (lx * 0.25);
                    let ex = (lx.abs() - half_len).max(0.0);
                    let d = (ex * ex + ly * ly).sqrt();
                    if d < 1.35 {
                        let wx = (icx + dx_i).rem_euclid(TILE_SIZE as i32) as usize;
                        let idx = wy * TILE_SIZE + wx;
                        let v = (1.0 - smoothstep(0.25, 1.35, d)) * strength;
                        if v > strands[idx] {
                            strands[idx] = v;
                        }
                    }
                }
            }
        }

        // Normalize pulp_h and pulp_occ cleanly and compute periodic cold-press hills/pits tooth
        let mut max_h = 0.001f32;
        let mut max_occ = 0.001f32;
        for i in 0..len {
            if pulp_h[i] > max_h {
                max_h = pulp_h[i];
            }
            if pulp_occ[i] > max_occ {
                max_occ = pulp_occ[i];
            }
        }

        let mut data = vec![[0.0f32; 4]; len];
        for y in 0..TILE_SIZE {
            let v = y as f32 / size_f;
            for x in 0..TILE_SIZE {
                let u = x as f32 / size_f;
                let idx = y * TILE_SIZE + x;

                // Cold-press hills & pits (seamless periodic fBM)
                let wx = (periodic_noise(u * 16.0, v * 16.0, 16, 901) - 0.5) * 0.018;
                let wy = (periodic_noise(u * 16.0 + 4.0, v * 16.0 + 7.0, 16, 907) - 0.5) * 0.018;
                let wu = u + wx;
                let wv = v + wy;
                let hills = 0.52 * periodic_noise(wu * 24.0, wv * 24.0, 24, 911)
                    + 0.28 * periodic_noise(wu * 48.0, wv * 48.0, 48, 919)
                    + 0.20 * periodic_noise(wu * 96.0, wv * 96.0, 96, 929);
                let pits = periodic_noise(wu * 64.0, wv * 96.0, 64, 937);
                let fine = periodic_noise(wu * 128.0, wv * 128.0, 128, 941);
                let tooth = (0.49 * hills + 0.31 * pits + 0.20 * fine).clamp(0.0, 1.0);

                // Blend splatted ribbons with subtle sheet hills
                let ph = ((pulp_h[idx] / max_h) * 0.78 + tooth * 0.22).clamp(0.0, 1.0);
                let po = (pulp_occ[idx] / max_occ).clamp(0.0, 1.0);
                let st = strands[idx].clamp(0.0, 1.0);
                data[idx] = [ph, po, tooth, st];
            }
        }

        Self { data }
    }

    /// Bilinear lookup into the seamless 512x512 cellulose paper tile.
    #[inline]
    pub(crate) fn sample(&self, x: f32, y: f32) -> [f32; 4] {
        let fx = x.rem_euclid(TILE_SIZE as f32);
        let fy = y.rem_euclid(TILE_SIZE as f32);
        let x0 = (fx.floor() as usize) & TILE_MASK;
        let y0 = (fy.floor() as usize) & TILE_MASK;
        let x1 = (x0 + 1) & TILE_MASK;
        let y1 = (y0 + 1) & TILE_MASK;
        let tx = fx - fx.floor();
        let ty = fy - fy.floor();

        let a = self.data[y0 * TILE_SIZE + x0];
        let b = self.data[y0 * TILE_SIZE + x1];
        let c = self.data[y1 * TILE_SIZE + x0];
        let d = self.data[y1 * TILE_SIZE + x1];

        let mut out = [0.0f32; 4];
        for ch in 0..4 {
            let top = a[ch] + (b[ch] - a[ch]) * tx;
            let bot = c[ch] + (d[ch] - c[ch]) * tx;
            out[ch] = top + (bot - top) * ty;
        }
        out
    }
}

/// Fast separable box blur on a single-channel `f32` buffer (2-pass tent/near-Gaussian).
pub(crate) fn blur_scalar_2pass(src: &[f32], w: usize, h: usize, radius: usize) -> Vec<f32> {
    if radius == 0 || w == 0 || h == 0 {
        return src.to_vec();
    }
    let r = radius.min(64);
    let mut cur = src.to_vec();
    let mut tmp = vec![0.0f32; w * h];

    for _ in 0..2 {
        // Horizontal pass
        tmp.par_chunks_exact_mut(w)
            .enumerate()
            .for_each(|(y, row)| {
                let srow = &cur[y * w..(y + 1) * w];
                let mut acc = 0.0f32;
                let win = (2 * r + 1) as f32;
                for dx in -(r as isize)..=(r as isize) {
                    let sx = dx.clamp(0, (w - 1) as isize) as usize;
                    acc += srow[sx];
                }
                row[0] = acc / win;
                for x in 1..w {
                    let add_x = (x + r).min(w - 1);
                    let sub_x = x.saturating_sub(r + 1);
                    acc += srow[add_x] - srow[sub_x];
                    row[x] = acc / win;
                }
            });

        // Vertical pass
        cur.par_chunks_exact_mut(w)
            .enumerate()
            .for_each(|(y, row)| {
                let y0 = y.saturating_sub(r);
                let y1 = (y + r).min(h - 1);
                let inv = 1.0 / (y1 - y0 + 1) as f32;
                for (x, dst) in row.iter_mut().enumerate() {
                    let mut sum = 0.0f32;
                    for sy in y0..=y1 {
                        sum += tmp[sy * w + x];
                    }
                    *dst = sum * inv;
                }
            });
    }
    cur
}

/// Estimates border paper luminance to distinguish light paper stock vs dark/obsidian canvases.
fn estimate_border_luma(rgba: &[u8], w: usize, h: usize) -> f32 {
    let mut sum = 0.0f32;
    let mut count = 0usize;
    let step_x = (w / 32).max(1);
    let step_y = (h / 32).max(1);
    for x in (0..w).step_by(step_x) {
        for &y in &[0usize, h.saturating_sub(1)] {
            let i = (y * w + x) * 4;
            sum += luminance(
                rgba[i] as f32 / 255.0,
                rgba[i + 1] as f32 / 255.0,
                rgba[i + 2] as f32 / 255.0,
            );
            count += 1;
        }
    }
    for y in (0..h).step_by(step_y) {
        for &x in &[0usize, w.saturating_sub(1)] {
            let i = (y * w + x) * 4;
            sum += luminance(
                rgba[i] as f32 / 255.0,
                rgba[i + 1] as f32 / 255.0,
                rgba[i + 2] as f32 / 255.0,
            );
            count += 1;
        }
    }
    if count == 0 {
        0.5
    } else {
        sum / count as f32
    }
}

/// Premultiplied-alpha bilinear RGBA sample in `0.0..=1.0`.
/// Weighting RGB by alpha before interpolation guarantees transparent pixels' hidden RGB
/// can never bleed across opaque boundaries.
#[inline]
pub(crate) fn sample_rgba_bilinear(src: &[u8], w: usize, h: usize, fx: f32, fy: f32) -> [f32; 4] {
    let x = fx.clamp(0.0, (w - 1) as f32);
    let y = fy.clamp(0.0, (h - 1) as f32);
    let x0 = x.floor() as usize;
    let y0 = y.floor() as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = x - x0 as f32;
    let ty = y - y0 as f32;

    let i00 = (y0 * w + x0) * 4;
    let i10 = (y0 * w + x1) * 4;
    let i01 = (y1 * w + x0) * 4;
    let i11 = (y1 * w + x1) * 4;
    let inv = 1.0 / 255.0;

    let a00 = src[i00 + 3] as f32 * inv;
    let a10 = src[i10 + 3] as f32 * inv;
    let a01 = src[i01 + 3] as f32 * inv;
    let a11 = src[i11 + 3] as f32 * inv;

    let a_top = a00 + (a10 - a00) * tx;
    let a_bot = a01 + (a11 - a01) * tx;
    let out_a = (a_top + (a_bot - a_top) * ty).clamp(0.0, 1.0);
    if out_a <= 1e-5 {
        return [0.0, 0.0, 0.0, 0.0];
    }

    let mut out = [0.0f32; 4];
    for ch in 0..3 {
        let c00 = src[i00 + ch] as f32 * inv * a00;
        let c10 = src[i10 + ch] as f32 * inv * a10;
        let c01 = src[i01 + ch] as f32 * inv * a01;
        let c11 = src[i11 + ch] as f32 * inv * a11;
        let top = c00 + (c10 - c00) * tx;
        let bot = c01 + (c11 - c01) * tx;
        out[ch] = ((top + (bot - top) * ty) / out_a).clamp(0.0, 1.0);
    }
    out[3] = out_a;
    out
}

/// Phase A.2 — Physical Letterpress Impression & Ink Squeeze.
#[allow(clippy::too_many_arguments)]
pub fn apply_letterpress(
    frame: &mut ImageFrame,
    impression: f32,
    meniscus: f32,
    paper_tooth: f32,
    dry_halo: f32,
    light_angle: f32,
    spatial_scale: f32,
) {
    let imp = impression.clamp(0.0, 1.0);
    let men = meniscus.clamp(0.0, 1.0);
    let tooth = paper_tooth.clamp(0.0, 1.0);
    let halo = dry_halo.clamp(0.0, 1.0);
    if imp <= 1e-4 && men <= 1e-4 && tooth <= 1e-4 && halo <= 1e-4 {
        return;
    }

    let w = frame.width as usize;
    let h = frame.height as usize;
    let s = spatial_scale.max(0.05);
    let src = frame.rgba.clone();
    let tile = cellulose_tile();

    // Detect light vs dark stock so dark-canvas prints deboss bright ink cleanly too
    let border_luma = estimate_border_luma(&src, w, h);
    let light_stock = border_luma >= 0.38;

    // Extract continuous ink coverage map (0 = bare paper, 1 = full ink press)
    let mut ink_map = vec![0.0f32; w * h];
    ink_map.par_chunks_exact_mut(w).enumerate().for_each(|(y, row)| {
        for (x, dst) in row.iter_mut().enumerate() {
            let i = (y * w + x) * 4;
            let r = src[i] as f32 / 255.0;
            let g = src[i + 1] as f32 / 255.0;
            let b = src[i + 2] as f32 / 255.0;
            let lum = luminance(r, g, b);
            let max_c = r.max(g).max(b);
            let min_c = r.min(g).min(b);
            let sat = max_c - min_c;
            *dst = if light_stock {
                ((1.0 - lum) * 0.88 + sat * 0.42).clamp(0.0, 1.0)
            } else {
                (lum * 0.90 + sat * 0.35).clamp(0.0, 1.0)
            };
        }
    });

    let r_bite = (2.2 * s).round().clamp(1.0, 18.0) as usize;
    let r_halo = (5.5 * s).round().clamp(2.0, 32.0) as usize;
    let bite_blur = blur_scalar_2pass(&ink_map, w, h, r_bite);
    let halo_blur = blur_scalar_2pass(&ink_map, w, h, r_halo);

    let rad = light_angle.to_radians();
    let lx = rad.cos() * 0.78;
    let ly = rad.sin() * 0.78;
    let lz = 0.62f32;
    let l_len = (lx * lx + ly * ly + lz * lz).sqrt();
    let (lx, ly, lz) = (lx / l_len, ly / l_len, lz / l_len);

    // Paper tone target for fiber breakthrough
    let paper_col = if light_stock {
        [0.955, 0.925, 0.865]
    } else {
        [0.09, 0.09, 0.10]
    };

    let inv_s = 1.0 / s;
    let step = (1.5 * s).round().max(1.0) as usize;

    frame
        .rgba
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let ny = y as f32 * inv_s;
            let ym = y.saturating_sub(step);
            let yp = (y + step).min(h - 1);
            for x in 0..w {
                let i = x * 4;
                let si = (y * w + x) * 4;
                let a = src[si + 3];
                if a == 0 {
                    continue;
                }
                let nx = x as f32 * inv_s;
                let xm = x.saturating_sub(step);
                let xp = (x + step).min(w - 1);

                let pulp = tile.sample(nx * 0.82, ny * 0.82);
                let pulp_px = tile.sample((nx + 1.4) * 0.82, ny * 0.82)[0];
                let pulp_py = tile.sample(nx * 0.82, (ny + 1.4) * 0.82)[0];
                let pulp_h = pulp[0];
                let pulp_occ = pulp[1];

                let idx = y * w + x;
                let ink = ink_map[idx];
                let b_c = bite_blur[idx];
                let b_x = bite_blur[y * w + xp] - bite_blur[y * w + xm];
                let b_y = bite_blur[yp * w + x] - bite_blur[ym * w + x];

                // Deboss surface height: paper pulp rises, inked press bites downward
                let gx = (pulp_px - pulp_h) * tooth * 1.65 - b_x * imp * 3.8;
                let gy = (pulp_py - pulp_h) * tooth * 1.65 - b_y * imp * 3.8;
                let n_len = (gx * gx + gy * gy + 1.0).sqrt();
                let ndl = (-gx * lx - gy * ly + lz) / n_len;
                let shade = 0.72 + 0.44 * ndl;

                // Subtle rim AO inside deep letterpress trough
                let grad_mag = (b_x * b_x + b_y * b_y).sqrt();
                let wall_ao = 1.0 - (imp * 0.24 * grad_mag * (0.35 + 0.65 * ink)).clamp(0.0, 0.35);

                let mut r = src[si] as f32 / 255.0;
                let mut g = src[si + 1] as f32 / 255.0;
                let mut b = src[si + 2] as f32 / 255.0;

                // Apply cellulose pulp relief & occlusion on paper/light regions
                let fiber_mod = 1.0 + tooth * (0.11 * (pulp_h - 0.5) - 0.08 * pulp_occ);
                let light_mod = (1.0 - imp * 0.48 - tooth * 0.22)
                    + (imp * 0.48 + tooth * 0.22) * shade;
                r *= fiber_mod * light_mod * wall_ao;
                g *= fiber_mod * light_mod * wall_ao;
                b *= fiber_mod * light_mod * wall_ao;

                // Edge ink-squeeze meniscus: ink pushed to the perimeter of pressed die
                if men > 1e-4 {
                    let squeeze_rim = ((ink - b_c).max(0.0) * 2.4 + grad_mag * 1.35 * ink)
                        .clamp(0.0, 1.0);
                    let deposit = men * squeeze_rim * (0.75 + 0.5 * (1.0 - pulp_h));
                    if light_stock {
                        // Beer-Lambert darkening along squeezed ink meniscus
                        r *= (-deposit * 0.68).exp();
                        g *= (-deposit * 0.72).exp();
                        b *= (-deposit * 0.76).exp();
                    } else {
                        // On dark stock, squeeze thickens luminous ink ridge
                        r = (r * (1.0 + deposit * 0.34)).min(1.0);
                        g = (g * (1.0 + deposit * 0.34)).min(1.0);
                        b = (b * (1.0 + deposit * 0.34)).min(1.0);
                    }
                }

                // Raised cellulose fiber breakthrough (ink-miss specks on tall fibers)
                if tooth > 1e-4 {
                    let miss = smoothstep(0.68, 0.94, pulp_h) * ink * tooth * 0.36;
                    r = r + (paper_col[0] - r) * miss;
                    g = g + (paper_col[1] - g) * miss;
                    b = b + (paper_col[2] - b) * miss;
                }

                // Bright dry-pressed halo bordering the debossed shoulder
                if halo > 1e-4 {
                    let outer_ring = (halo_blur[idx] - b_c * 0.85).max(0.0) * (1.0 - ink);
                    let lift = (outer_ring * 2.6 * halo).clamp(0.0, 0.28);
                    r += lift * (1.0 - r * 0.6);
                    g += lift * (1.0 - g * 0.6);
                    b += lift * (1.0 - b * 0.6);
                }

                row[i] = to_u8(r);
                row[i + 1] = to_u8(g);
                row[i + 2] = to_u8(b);
                row[i + 3] = a;
            }
        });
}

/// Phase A.3 — Watercolor Pigment Pooling, Backrun Blooms & Valley Granulation.
pub fn apply_pigment_pool(
    frame: &mut ImageFrame,
    edge_gather: f32,
    bloom_amount: f32,
    granulation: f32,
    scale: f32,
    seed: u32,
    spatial_scale: f32,
) {
    let eg = edge_gather.clamp(0.0, 1.0);
    let bl = bloom_amount.clamp(0.0, 1.0);
    let gr = granulation.clamp(0.0, 1.0);
    if eg <= 1e-4 && bl <= 1e-4 && gr <= 1e-4 {
        return;
    }

    let w = frame.width as usize;
    let h = frame.height as usize;
    let s = spatial_scale.max(0.05);
    let sc = scale.clamp(0.3, 3.0);
    let src = frame.rgba.clone();
    let tile = cellulose_tile();

    let border_luma = estimate_border_luma(&src, w, h);
    let light_stock = border_luma >= 0.36;

    // Pigment load scalar map
    let mut pig_map = vec![0.0f32; w * h];
    pig_map.par_chunks_exact_mut(w).enumerate().for_each(|(y, row)| {
        for (x, dst) in row.iter_mut().enumerate() {
            let i = (y * w + x) * 4;
            let r = src[i] as f32 / 255.0;
            let g = src[i + 1] as f32 / 255.0;
            let b = src[i + 2] as f32 / 255.0;
            let lum = luminance(r, g, b);
            let sat = r.max(g).max(b) - r.min(g).min(b);
            *dst = if light_stock {
                ((1.0 - lum) * 0.78 + sat * 0.55).clamp(0.0, 1.0)
            } else {
                (lum * 0.78 + sat * 0.55).clamp(0.0, 1.0)
            };
        }
    });

    let r_wash = (3.4 * sc * s).round().clamp(1.0, 28.0) as usize;
    let wash_blur = blur_scalar_2pass(&pig_map, w, h, r_wash);

    let min_d = (w.min(h).max(1)) as f32;
    let inv_s = 1.0 / s;
    let step = (2.0 * s).round().max(1.0) as usize;

    // Precompute 3 deterministic backrun bloom centers in normalized [-0.7..0.7] space
    let mut lobes = [[0.0f32; 4]; 3];
    for (k, lobe) in lobes.iter_mut().enumerate() {
        let kx = (hash_2i(k as i32, 11, seed) - 0.5) * 1.15;
        let ky = (hash_2i(k as i32, 29, seed) - 0.5) * 0.95;
        let kr = 0.24 + 0.24 * hash_2i(k as i32, 53, seed);
        let ka = hash_2i(k as i32, 79, seed) * TAU;
        *lobe = [kx, ky, kr, ka];
    }

    frame
        .rgba
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let ny = y as f32 * inv_s;
            let py = (y as f32 - 0.5 * h as f32) / min_d;
            let ym = y.saturating_sub(step);
            let yp = (y + step).min(h - 1);
            for x in 0..w {
                let i = x * 4;
                let si = (y * w + x) * 4;
                let a = src[si + 3];
                if a == 0 {
                    continue;
                }
                let nx = x as f32 * inv_s;
                let px = (x as f32 - 0.5 * w as f32) / min_d;
                let xm = x.saturating_sub(step);
                let xp = (x + step).min(w - 1);

                let pulp = tile.sample(nx * (0.72 / sc), ny * (0.72 / sc));
                let tooth = pulp[2];
                let strand = pulp[3];

                let idx = y * w + x;
                let pig = pig_map[idx];
                let wb = wash_blur[idx];
                let gx = wash_blur[y * w + xp] - wash_blur[y * w + xm];
                let gy = wash_blur[yp * w + x] - wash_blur[ym * w + x];
                let edge_grad = (gx * gx + gy * gy).sqrt();

                let flow = fbm_2d(px * (5.2 / sc), py * (5.2 / sc), seed.wrapping_add(17));

                // 1. Capillary drying-edge pigment bead & terrace
                let rim_bead = (edge_grad * 3.8 + (pig - wb).abs() * 1.45)
                    * (0.55 + 0.90 * flow)
                    * (0.75 + 0.35 * strand);
                let gather_amt = eg * rim_bead.clamp(0.0, 1.35);

                // 2. Cauliflower wet-into-wet backrun blooms (pale flooded core + dark stopping bank)
                let mut bloom_pale = 0.0f32;
                let mut bloom_bank = 0.0f32;
                if bl > 1e-4 {
                    let mut min_d_lobe = 9.0f32;
                    for lobe in &lobes {
                        let dx = px - lobe[0];
                        let dy = py - lobe[1];
                        let r = (dx * dx + dy * dy).sqrt();
                        let ang = dy.atan2(dx) + lobe[3];
                        let petal = 0.048 * (ang * 5.0).sin()
                            + 0.032 * (ang * 9.0 + 1.3).cos()
                            + 0.075 * (flow - 0.48)
                            + 0.016 * (tooth - 0.5);
                        let d_lobe = r - lobe[2] * sc.sqrt() + petal;
                        if d_lobe < min_d_lobe {
                            min_d_lobe = d_lobe;
                        }
                    }
                    let inside_bloom = 1.0 - smoothstep(-0.025, 0.015, min_d_lobe);
                    let stopping_rim = (-(min_d_lobe + 0.008).abs() / (0.018 + 0.018 * flow)).exp();
                    let capillary = (-(min_d_lobe - 0.016).abs() / 0.014).exp()
                        * smoothstep(0.35, 0.72, strand + 0.35 * (1.0 - tooth));
                    bloom_pale = bl * inside_bloom * (1.0 - stopping_rim * 0.7) * (0.28 + 0.25 * flow);
                    bloom_bank = bl * (stopping_rim * (0.85 + 0.45 * flow) + capillary * 0.45);
                }

                // 3. Cold-press paper valley granulation
                let valley = 1.0 - smoothstep(0.24, 0.62, tooth);
                let gran_deposit = gr * valley * (0.35 + 0.65 * pig) * (0.55 + 0.65 * flow);
                let hill_lift = gr * smoothstep(0.60, 0.92, tooth) * 0.14;

                let mut r = src[si] as f32 / 255.0;
                let mut g = src[si + 1] as f32 / 255.0;
                let mut b = src[si + 2] as f32 / 255.0;

                // Beer-Lambert subtractive pigment absorption preserves & deepens hue naturally
                let abs_r = (1.0 - r).max(0.08);
                let abs_g = (1.0 - g).max(0.08);
                let abs_b = (1.0 - b).max(0.08);
                let pool_strength = gather_amt * 0.85 + bloom_bank * 0.92 + gran_deposit * 0.52;

                if light_stock {
                    // Wash backrun core pushes pigment out -> lighter pale watercolor wash
                    if bloom_pale > 1e-4 {
                        let lift = bloom_pale * (0.38 + 0.45 * pig);
                        r += (0.955 - r).max(0.0) * lift;
                        g += (0.935 - g).max(0.0) * lift;
                        b += (0.885 - b).max(0.0) * lift;
                    }
                    // Concentrated drying rim & valley granulation deepens pigment via Beer-Lambert
                    r *= (-pool_strength * (0.35 + 0.95 * abs_r)).exp();
                    g *= (-pool_strength * (0.35 + 0.95 * abs_g)).exp();
                    b *= (-pool_strength * (0.35 + 0.95 * abs_b)).exp();
                    // Subtle cold-press hill crest highlight
                    r += hill_lift * (0.97 - r).max(0.0);
                    g += hill_lift * (0.95 - g).max(0.0);
                    b += hill_lift * (0.90 - b).max(0.0);
                } else {
                    // Dark canvas variant: pigment pools intensify chromatic saturation & rim glow
                    let boost = 1.0 + pool_strength * 0.42 - bloom_pale * 0.35;
                    r = (r * boost + hill_lift * 0.12).clamp(0.0, 1.0);
                    g = (g * boost + hill_lift * 0.12).clamp(0.0, 1.0);
                    b = (b * boost + hill_lift * 0.12).clamp(0.0, 1.0);
                }

                row[i] = to_u8(r);
                row[i + 1] = to_u8(g);
                row[i + 2] = to_u8(b);
                row[i + 3] = a;
            }
        });
}

/// Phase A.4 — Graphite Tooth & Dry-Brush Bristle Skips.
pub fn apply_graphite_dry_brush(
    frame: &mut ImageFrame,
    mode: GraphiteBrushMode,
    tooth_scale: f32,
    pressure: f32,
    angle: f32,
    bristle_skip: f32,
    spatial_scale: f32,
) {
    let w = frame.width as usize;
    let h = frame.height as usize;
    let s = spatial_scale.max(0.05);
    let ts = tooth_scale.clamp(0.3, 3.0);
    let press = pressure.clamp(0.08, 1.0);
    let skip = bristle_skip.clamp(0.0, 1.0);
    let rad = angle.to_radians();
    let (sin_a, cos_a) = rad.sin_cos();
    let (sin_b, cos_b) = (rad + 0.48).sin_cos(); // 27.5 deg secondary cross-hatch pass

    let src = frame.rgba.clone();
    let tile = cellulose_tile();
    let border_luma = estimate_border_luma(&src, w, h);
    let light_stock = border_luma >= 0.35;
    let paper_col = if light_stock {
        [0.955, 0.935, 0.885]
    } else {
        [0.06, 0.065, 0.075]
    };

    let inv_s = 1.0 / s;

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

                let pulp = tile.sample(nx * (0.95 / ts), ny * (0.95 / ts));
                let pulp_h = pulp[0];
                let tooth = pulp[2];

                let r0 = src[si] as f32 / 255.0;
                let g0 = src[si + 1] as f32 / 255.0;
                let b0 = src[si + 2] as f32 / 255.0;
                let lum = luminance(r0, g0, b0);
                let tone = if light_stock { 1.0 - lum } else { lum };

                match mode {
                    GraphiteBrushMode::Graphite => {
                        // Two directional graphite stroke grain passes (exact 09_graphite_catching pattern)
                        let u1 = nx * cos_a + ny * sin_a;
                        let v1 = -nx * sin_a + ny * cos_a;
                        let grain1 = value_noise_2d(v1 * (0.42 / ts), u1 * (0.045 / ts), 311);
                        let track1 = smoothstep(0.18, 0.86, grain1);

                        let u2 = nx * cos_b + ny * sin_b;
                        let v2 = -nx * sin_b + ny * cos_b;
                        let grain2 = value_noise_2d(v2 * (0.38 / ts), u2 * (0.055 / ts), 521);
                        let track2 = smoothstep(0.28, 0.90, grain2);

                        // Primary pass catches light-mid tones; cross-hatch engages on deeper shadows
                        let load = (tone * (0.65 + 0.70 * press)).clamp(0.0, 1.25);
                        let threshold = (0.82 - load * 0.72 * (0.55 + 0.45 * press)).clamp(0.06, 0.92);
                        let peak_catch = smoothstep(
                            threshold - 0.16 * (1.0 - skip * 0.55),
                            threshold + 0.22 * (1.0 - skip * 0.45),
                            tooth * 0.74 + pulp_h * 0.26,
                        );
                        let cross = smoothstep(0.45, 0.88, tone) * track2 * 0.55;
                        let deposit = ((peak_catch * (0.55 + 0.45 * track1) + cross) * load)
                            .clamp(0.0, 1.0);

                        // Velvety graphite pigment subtly preserves tint while adding tactile paper tooth
                        let paper_relief = 0.95 + 0.08 * (tooth - 0.5);
                        let pr = paper_col[0] * paper_relief;
                        let pg = paper_col[1] * paper_relief;
                        let pb = paper_col[2] * paper_relief;

                        // Blend between graphite-toned source and bare paper via tooth pickup
                        let graph_r = r0 * 0.72 + (1.0 - tone * 0.85) * 0.28 * 0.95;
                        let graph_g = g0 * 0.72 + (1.0 - tone * 0.85) * 0.28 * 0.96;
                        let graph_b = b0 * 0.72 + (1.0 - tone * 0.85) * 0.28 * 0.99;

                        let out_r = pr + (graph_r - pr) * deposit;
                        let out_g = pg + (graph_g - pg) * deposit;
                        let out_b = pb + (graph_b - pb) * deposit;

                        row[i] = to_u8(out_r);
                        row[i + 1] = to_u8(out_g);
                        row[i + 2] = to_u8(out_b);
                        row[i + 3] = a;
                    }
                    GraphiteBrushMode::DryBrush => {
                        // Directional bristle hairs + clump skipping modulated by paper tooth
                        let along = nx * cos_a + ny * sin_a;
                        let across = -nx * sin_a + ny * cos_a;

                        let hair_fine =
                            value_noise_2d(across * (0.58 / ts), along * (0.022 / ts), 641);
                        let hair_clump =
                            value_noise_2d(across * (0.16 / ts) + 3.1, along * (0.012 / ts), 733);
                        let bristle = hair_fine * 0.58 + hair_clump * 0.42;

                        // Drag paint slightly along stroke direction from nearby pixel
                        let drag_px = (2.5 + 6.5 * (1.0 - skip * 0.35)) * s * (hair_clump - 0.35);
                        let sx = x as f32 - cos_a * drag_px;
                        let sy = y as f32 - sin_a * drag_px;
                        let dragged = sample_rgba_bilinear(&src, w, h, sx, sy);
                        let drag_lum = luminance(dragged[0], dragged[1], dragged[2]);
                        let drag_tone = if light_stock { 1.0 - drag_lum } else { drag_lum };

                        // Gate bristle-skip texture by deposited pigment so empty background stays quiet
                        let pigment_presence = smoothstep(0.06, 0.28, tone.max(drag_tone * 0.75));
                        let brush_load = (0.35 + 0.65 * press) * (0.45 + 0.55 * tone);
                        let skip_gate = smoothstep(
                            0.18 + skip * 0.42 - brush_load * 0.34,
                            0.58 + skip * 0.26 - brush_load * 0.20,
                            bristle * (0.58 + 0.42 * tooth) + pulp_h * 0.18,
                        );
                        let substrate_relief = 1.0 + 0.05 * (pulp_h - 0.5);
                        let pr = if light_stock {
                            paper_col[0] * substrate_relief
                        } else {
                            (r0 * 0.45 + paper_col[0] * 0.55 * pigment_presence) * substrate_relief
                        };
                        let pg = if light_stock {
                            paper_col[1] * substrate_relief
                        } else {
                            (g0 * 0.45 + paper_col[1] * 0.55 * pigment_presence) * substrate_relief
                        };
                        let pb = if light_stock {
                            paper_col[2] * substrate_relief
                        } else {
                            (b0 * 0.45 + paper_col[2] * 0.55 * pigment_presence) * substrate_relief
                        };

                        let paint_r = r0 * 0.58 + dragged[0] * 0.42;
                        let paint_g = g0 * 0.58 + dragged[1] * 0.42;
                        let paint_b = b0 * 0.58 + dragged[2] * 0.42;

                        // Preserve strong midtone silhouette coverage while exposing bristle skips inside painted strokes
                        let stroke_cov = (0.32 + 0.68 * skip_gate) * (0.48 + 0.52 * press);
                        let out_r = r0 + ((pr + (paint_r - pr) * stroke_cov) - r0) * (0.14 + 0.86 * pigment_presence);
                        let out_g = g0 + ((pg + (paint_g - pg) * stroke_cov) - g0) * (0.14 + 0.86 * pigment_presence);
                        let out_b = b0 + ((pb + (paint_b - pb) * stroke_cov) - b0) * (0.14 + 0.86 * pigment_presence);

                        row[i] = to_u8(out_r);
                        row[i + 1] = to_u8(out_g);
                        row[i + 2] = to_u8(out_b);
                        row[i + 3] = a;
                    }
                }
            }
        });
}

/// Phase A.5 — Folded Paper Creases & Torn Cotton Deckle Border.
pub fn apply_paper_fold_edge(
    frame: &mut ImageFrame,
    fold_layout: PaperFoldLayout,
    crease_depth: f32,
    deckle_edge: f32,
    fiber_spread: f32,
    light_angle: f32,
    spatial_scale: f32,
) {
    let cd = crease_depth.clamp(0.0, 1.0);
    let de = deckle_edge.clamp(0.0, 1.0);
    let fs = fiber_spread.clamp(0.0, 1.0);
    if (fold_layout == PaperFoldLayout::None || cd <= 1e-4) && de <= 1e-4 {
        return;
    }

    let w = frame.width as usize;
    let h = frame.height as usize;
    let wf = w.max(1) as f32;
    let hf = h.max(1) as f32;
    let s = spatial_scale.max(0.05);
    let inv_s = 1.0 / s;
    let tile = cellulose_tile();

    let rad = light_angle.to_radians();
    let lx = rad.cos();
    let ly = rad.sin();

    // Vertical & horizontal fold spine coordinates in [0..1]
    let (v_folds, h_folds): (&[f32], &[f32]) = match fold_layout {
        PaperFoldLayout::None => (&[], &[]),
        PaperFoldLayout::Half => (&[0.5], &[]),
        PaperFoldLayout::Quarter => (&[0.5], &[0.5]),
        PaperFoldLayout::Trifold => (&[0.3333, 0.6667], &[]),
    };

    let border_luma = estimate_border_luma(&frame.rgba, w, h);
    let cotton_core = if border_luma >= 0.30 {
        [0.90, 0.86, 0.77]
    } else {
        [0.72, 0.68, 0.60]
    };
    let bench_bg = [0.095f32, 0.092, 0.085];

    frame
        .rgba
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let v = y as f32 / hf;
            let ny = y as f32 * inv_s;
            for x in 0..w {
                let u = x as f32 / wf;
                let nx = x as f32 * inv_s;
                let i = x * 4;
                let a = row[i + 3];
                if a == 0 {
                    continue;
                }

                let pulp = tile.sample(nx * 0.85, ny * 0.85);
                let pulp_h = pulp[0];
                let pulp_occ = pulp[1];
                let strand = pulp[3];

                let mut r = row[i] as f32 / 255.0;
                let mut g = row[i + 1] as f32 / 255.0;
                let mut b = row[i + 2] as f32 / 255.0;

                // 1. Folded paper creases (01_folded_paper_crease_with_sheet_thickness)
                if cd > 1e-4 && (!v_folds.is_empty() || !h_folds.is_empty()) {
                    let mut tilt_x = 0.0f32;
                    let mut tilt_y = 0.0f32;
                    let mut max_stress = 0.0f32;
                    let mut trough = 0.0f32;

                    for (fi, &fx) in v_folds.iter().enumerate() {
                        let wobble = 0.0022 * (v * 9.0 + fi as f32 * 2.1).sin()
                            + 0.0014 * (value_noise_2d(v * 24.0, fi as f32 * 7.0, 41) - 0.5);
                        let d = u - (fx + wobble);
                        let sign = if fi % 2 == 0 { 1.0 } else { -1.0 };
                        let ad = d.abs();
                        // Leaf tilt tapers smoothly away from the fold spine
                        let leaf = sign * d.signum() * (-ad / 0.24).exp();
                        tilt_x += leaf * 0.34 * cd;
                        let stress = (-(ad / 0.011).powi(2)).exp();
                        max_stress = max_stress.max(stress);
                        trough += (-(ad / 0.0042).powi(2)).exp() * 0.24 * cd;
                    }

                    for (fi, &fy) in h_folds.iter().enumerate() {
                        let wobble = 0.0022 * (u * 9.0 + fi as f32 * 1.7).cos()
                            + 0.0014 * (value_noise_2d(u * 24.0, fi as f32 * 11.0, 83) - 0.5);
                        let d = v - (fy + wobble);
                        let ad = d.abs();
                        let leaf = d.signum() * (-ad / 0.24).exp();
                        tilt_y += leaf * 0.32 * cd;
                        let stress = (-(ad / 0.011).powi(2)).exp();
                        max_stress = max_stress.max(stress);
                        trough += (-(ad / 0.0042).powi(2)).exp() * 0.22 * cd;
                    }

                    // Directional light shading across tilted folded panels
                    let panel_shade = 1.0 + (tilt_x * lx + tilt_y * ly) * 0.72 - trough;
                    // Paper fiber highlight along tight ridge
                    let ridge_glint = max_stress * cd * 0.14 * (0.5 + 0.5 * (lx + ly).abs());

                    // Ink-coating cracking along stressed crease revealing warm paper core
                    let craze = value_noise_2d(nx * 0.95, ny * 0.08, 173) * 0.68
                        + value_noise_2d(nx * 0.45, ny * 0.90, 211) * 0.32;
                    let broken = max_stress * smoothstep(0.55, 0.84, craze) * cd * 0.48;

                    r = (r * panel_shade + ridge_glint).clamp(0.0, 1.0);
                    g = (g * panel_shade + ridge_glint * 0.98).clamp(0.0, 1.0);
                    b = (b * panel_shade + ridge_glint * 0.94).clamp(0.0, 1.0);

                    r = r + (cotton_core[0] - r) * broken;
                    g = g + (cotton_core[1] - g) * broken;
                    b = b + (cotton_core[2] - b) * broken;
                }

                // 2. Torn cotton deckle border (04_torn_paper_edge)
                if de > 1e-4 {
                    let margin = 0.018 + 0.055 * de;
                    // Multi-octave organic tear perturbation along each edge
                    let j_left = 0.014 * (fbm_2d(v * 14.0, 1.3, 307) - 0.5) * (0.5 + de)
                        + 0.004 * (value_noise_2d(v * 95.0, 2.7, 313) - 0.5);
                    let j_right = 0.014 * (fbm_2d(v * 14.0 + 9.0, 4.1, 317) - 0.5) * (0.5 + de)
                        + 0.004 * (value_noise_2d(v * 95.0 + 3.0, 5.9, 331) - 0.5);
                    let j_top = 0.014 * (fbm_2d(u * 14.0, 7.3, 337) - 0.5) * (0.5 + de)
                        + 0.004 * (value_noise_2d(u * 95.0, 8.1, 347) - 0.5);
                    let j_bot = 0.014 * (fbm_2d(u * 14.0 + 6.0, 11.2, 349) - 0.5) * (0.5 + de)
                        + 0.004 * (value_noise_2d(u * 95.0 + 5.0, 12.7, 353) - 0.5);

                    let d_left = u - (margin + j_left);
                    let d_right = (1.0 - margin + j_right) - u;
                    let d_top = v - (margin + j_top);
                    let d_bot = (1.0 - margin + j_bot) - v;
                    let d_inside = d_left.min(d_right).min(d_top).min(d_bot);

                    let bevel_w = 0.010 + 0.024 * de;
                    if d_inside < bevel_w {
                        // Delaminated torn cotton bevel + protruding cellulose fibrils
                        let bevel_t = (d_inside / bevel_w).clamp(0.0, 1.0);
                        let bevel_mask = 1.0 - smoothstep(0.0, 0.92, bevel_t);

                        // Inside sheet near edge: raw fluffy cotton cellulose delamination
                        let felt = [
                            (cotton_core[0] * (0.94 + 0.14 * pulp_h - 0.08 * pulp_occ))
                                .clamp(0.0, 1.0),
                            (cotton_core[1] * (0.94 + 0.14 * pulp_h - 0.08 * pulp_occ))
                                .clamp(0.0, 1.0),
                            (cotton_core[2] * (0.94 + 0.14 * pulp_h - 0.08 * pulp_occ))
                                .clamp(0.0, 1.0),
                        ];
                        let edge_mix = bevel_mask * 0.72 * smoothstep(0.22, 0.78, 1.0 - bevel_t + 0.25 * pulp_h);
                        r = r + (felt[0] - r) * edge_mix;
                        g = g + (felt[1] - g) * edge_mix;
                        b = b + (felt[2] - b) * edge_mix;

                        // Outside torn sheet: dark workbench + drop shadow + protruding cotton fibrils
                        let sheet_alpha = smoothstep(-0.0035, 0.0035, d_inside);
                        let shadow = 1.0 - 0.55 * (-((-d_inside).max(0.0) / 0.018).powi(2)).exp();
                        let bg_grain = 0.92 + 0.16 * value_noise_2d(nx * 0.35, ny * 0.35, 367);
                        let bg_r = bench_bg[0] * shadow * bg_grain;
                        let bg_g = bench_bg[1] * shadow * bg_grain;
                        let bg_b = bench_bg[2] * shadow * bg_grain;

                        // Protruding kinked cotton fibrils rooted along the torn edge
                        let fibril_reach = 0.005 + 0.026 * fs * de;
                        let fibril_env = if d_inside <= 0.004 && d_inside >= -fibril_reach {
                            let reach_t = ((-d_inside).max(0.0) / fibril_reach.max(1e-4)).clamp(0.0, 1.0);
                            let fine_strand = smoothstep(0.24 + 0.52 * reach_t, 0.90, strand * 0.72 + pulp_h * 0.35);
                            fine_strand * (1.0 - reach_t * 0.65) * fs
                        } else {
                            0.0
                        };

                        let out_r = bg_r + (r - bg_r) * sheet_alpha;
                        let out_g = bg_g + (g - bg_g) * sheet_alpha;
                        let out_b = bg_b + (b - bg_b) * sheet_alpha;

                        r = out_r + (felt[0] - out_r) * fibril_env;
                        g = out_g + (felt[1] - out_g) * fibril_env;
                        b = out_b + (felt[2] - out_b) * fibril_env;
                    }
                }

                row[i] = to_u8(r);
                row[i + 1] = to_u8(g);
                row[i + 2] = to_u8(b);
                row[i + 3] = a;
            }
        });
}
