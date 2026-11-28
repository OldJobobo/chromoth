use rayon::prelude::*;

use crate::adjust::{
    canonical_grid_dim, downscale_virtual_grid, downscale_virtual_grid_to, resize_frame_if_needed,
};
use crate::palette::{luminance, PaletteSampler};
use crate::palette_io::slugify_id;
use crate::temporal::apply_temporal_variation;
use crate::types::{
    BuiltinShape, CustomShape, ImageFrame, PipelineConfig, ShapeDistribution,
};

/// Imports any decoded image as a normalized 32×32 grayscale shape mask for Shape Shifter.
pub fn import_shape_mask_from_image(frame: &ImageFrame, name: &str) -> CustomShape {
    let size = 32u32;
    let small = resize_frame_if_needed(frame, size);
    let mut mask = vec![0u8; (size * size) as usize];
    for y in 0..size {
        let sy = ((y as f32 / size as f32) * small.height as f32)
            .floor()
            .min((small.height - 1) as f32) as u32;
        for x in 0..size {
            let sx = ((x as f32 / size as f32) * small.width as f32)
                .floor()
                .min((small.width - 1) as f32) as u32;
            let idx = ((sy * small.width + sx) * 4) as usize;
            let a = small.rgba[idx + 3] as f32 / 255.0;
            let lum = luminance(
                small.rgba[idx] as f32 / 255.0,
                small.rgba[idx + 1] as f32 / 255.0,
                small.rgba[idx + 2] as f32 / 255.0,
            );
            let val = if a < 0.95 { a } else { lum };
            mask[(y * size + x) as usize] = (val.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }

    CustomShape {
        id: format!("shape_{}", slugify_id(name)),
        name: name.to_string(),
        size,
        mask,
    }
}

#[inline]
fn hash_cell(cx: i32, cy: i32) -> (f32, f32) {
    let mut n = (cx.wrapping_mul(374_761_393) ^ cy.wrapping_mul(668_265_263)) as u32;
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    let jx = ((n ^ (n >> 16)) & 0xFFFF) as f32 / 65535.0;
    let jy = (((n >> 7) ^ (n >> 21)) & 0xFFFF) as f32 / 65535.0;
    (jx - 0.5, jy - 0.5)
}

#[inline]
fn hash_f(ix: i32, iy: i32, seed: i32) -> f32 {
    let mut n = (ix.wrapping_mul(374_761_393)
        ^ iy.wrapping_mul(668_265_263)
        ^ seed.wrapping_mul(2_147_483_647)) as u32;
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    n ^= n >> 16;
    (n & 0xFFFF) as f32 / 65535.0 * 2.0 - 1.0
}

#[inline]
fn value_noise_2d(x: f32, y: f32, seed: i32) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);

    let a = hash_f(ix, iy, seed);
    let b = hash_f(ix + 1, iy, seed);
    let c = hash_f(ix, iy + 1, seed);
    let d = hash_f(ix + 1, iy + 1, seed);
    let top = a + (b - a) * ux;
    let bot = c + (d - c) * ux;
    top + (bot - top) * uy
}

#[inline]
fn fbm_flow(x: f32, y: f32, seed: i32) -> f32 {
    value_noise_2d(x, y, seed) * 0.65 + value_noise_2d(x * 2.03 + 11.7, y * 2.03 - 5.3, seed + 17) * 0.35
}

/// Renders Shape Shifter v2 (classic + Vectoraster warped grids, continuous luma scaling & Sobel edge rotation).
pub fn render_shape_shifter_frame(
    adjusted: &[[f32; 4]],
    width: u32,
    height: u32,
    cfg: &PipelineConfig,
    sampler: &PaletteSampler,
    frame_index: u32,
) -> (Vec<u8>, u32, u32) {
    render_shape_shifter_frame_scaled(adjusted, width, height, cfg, sampler, frame_index, 1.0)
}

/// Resolution-independent Shape Shifter renderer scaled by `spatial_scale`.
pub fn render_shape_shifter_frame_scaled(
    adjusted: &[[f32; 4]],
    width: u32,
    height: u32,
    cfg: &PipelineConfig,
    sampler: &PaletteSampler,
    frame_index: u32,
    spatial_scale: f32,
) -> (Vec<u8>, u32, u32) {
    let ss = &cfg.shape_shifter;
    let s = spatial_scale.max(0.05);
    let cell = ss.cell_size.clamp(4, 48);
    let exact_int = (s - 1.0).abs() <= 1e-4;
    let (mut grid, cols, rows, cell_f) = if exact_int {
        let (g, c, r) = downscale_virtual_grid(adjusted, width, height, cell);
        (g, c, r, cell as f32)
    } else {
        let eff_cell = (cell as f32 * s).max(2.0);
        let target_cols = canonical_grid_dim(width, eff_cell);
        let target_rows = canonical_grid_dim(height, eff_cell);
        let (g, c, r) = downscale_virtual_grid_to(adjusted, width, height, target_cols, target_rows);
        (g, c, r, eff_cell)
    };

    apply_temporal_variation(
        &mut grid,
        cols,
        rows,
        &cfg.temporal,
        frame_index,
        cfg.timeline.fps,
    );

    let w = width as usize;
    let h = height as usize;
    let cols_u = cols as usize;
    let rows_u = rows as usize;
    let bg = ss.bg_color;
    let bands = &ss.bands;
    let custom_shapes = &ss.custom_shapes;
    let dist = ss.distribution;
    let jitter = ss.jitter.clamp(0.0, 1.0);
    let warp_amt = ss.warp_amount.clamp(0.0, 1.0);
    let warp_freq = ss.warp_frequency.clamp(0.2, 8.0);
    let luma_scale = ss.luma_scale;
    let edge_rotate = ss.edge_rotate;

    // Precompute Sobel contour-tangent angle per downscaled cell when edge_rotate is enabled
    let edge_angles: Option<Vec<f32>> = if edge_rotate {
        let lums: Vec<f32> = grid
            .iter()
            .map(|p| luminance(p[0], p[1], p[2]))
            .collect();
        let mut angles = vec![0.0f32; cols_u * rows_u];
        for gy in 0..rows_u {
            let ym = gy.saturating_sub(1);
            let yp = (gy + 1).min(rows_u - 1);
            for gx in 0..cols_u {
                let xm = gx.saturating_sub(1);
                let xp = (gx + 1).min(cols_u - 1);
                let gx_v = -lums[ym * cols_u + xm] + lums[ym * cols_u + xp]
                    - 2.0 * lums[gy * cols_u + xm]
                    + 2.0 * lums[gy * cols_u + xp]
                    - lums[yp * cols_u + xm]
                    + lums[yp * cols_u + xp];
                let gy_v = -lums[ym * cols_u + xm] - 2.0 * lums[ym * cols_u + gx]
                    - lums[ym * cols_u + xp]
                    + lums[yp * cols_u + xm]
                    + 2.0 * lums[yp * cols_u + gx]
                    + lums[yp * cols_u + xp];
                // Tangent angle perpendicular to gradient
                angles[gy * cols_u + gx] = gy_v.atan2(gx_v) + std::f32::consts::FRAC_PI_2;
            }
        }
        Some(angles)
    } else {
        None
    };

    let wf = w as f32;
    let hf = h as f32;
    let cx0 = wf * 0.5;
    let cy0 = hf * 0.5;
    let max_r = (cx0 * cx0 + cy0 * cy0).sqrt().max(1.0);
    let min_dim = wf.min(hf).max(1.0);
    let amp_px = warp_amt * cell_f * 2.6;

    let mut out = vec![0u8; w * h * 4];

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let yf = y as f32;
            for x in 0..w {
                let xf = x as f32;

                // Resolve (sample_gx, sample_gy, local_x, local_y, extra_rot_rad)
                let (sample_gx, sample_gy, mut lx, mut ly, dist_rot) = match dist {
                    ShapeDistribution::Grid => {
                        let gy = ((yf / cell_f).floor() as usize).min(rows_u - 1);
                        let gx = ((xf / cell_f).floor() as usize).min(cols_u - 1);
                        let lx = ((xf - gx as f32 * cell_f) / cell_f - 0.5) * 2.0;
                        let ly = ((yf - gy as f32 * cell_f) / cell_f - 0.5) * 2.0;
                        (gx, gy, lx, ly, 0.0f32)
                    }
                    ShapeDistribution::Hex => {
                        let gy = ((yf / cell_f).floor() as usize).min(rows_u - 1);
                        let hex_shift = if gy % 2 == 1 { cell_f * 0.5 } else { 0.0 };
                        let sxf = xf + hex_shift;
                        let gx = ((sxf / cell_f).floor() as usize).min(cols_u - 1);
                        let lx = ((sxf - gx as f32 * cell_f) / cell_f - 0.5) * 2.0;
                        let ly = ((yf - gy as f32 * cell_f) / cell_f - 0.5) * 2.0;
                        (gx, gy, lx, ly, 0.0f32)
                    }
                    ShapeDistribution::Jittered => {
                        let gy = ((yf / cell_f).floor() as usize).min(rows_u - 1);
                        let gx = ((xf / cell_f).floor() as usize).min(cols_u - 1);
                        let mut lx = ((xf - gx as f32 * cell_f) / cell_f - 0.5) * 2.0;
                        let mut ly = ((yf - gy as f32 * cell_f) / cell_f - 0.5) * 2.0;
                        let (jx, jy) = hash_cell(gx as i32, gy as i32);
                        lx -= jx * jitter * 0.7;
                        ly -= jy * jitter * 0.7;
                        (gx, gy, lx, ly, 0.0f32)
                    }
                    ShapeDistribution::Wave => {
                        let nx = (yf / min_dim) * std::f32::consts::TAU * warp_freq;
                        let ny = (xf / min_dim) * std::f32::consts::TAU * warp_freq;
                        let wx = xf + nx.sin() * amp_px;
                        let wy = yf + ny.cos() * amp_px;
                        let gxi = (wx / cell_f).floor();
                        let gyi = (wy / cell_f).floor();
                        let lx = (wx / cell_f - gxi - 0.5) * 2.0;
                        let ly = (wy / cell_f - gyi - 0.5) * 2.0;
                        // Approximate cell center back in unwarped image space
                        let ccx = (gxi + 0.5) * cell_f - nx.sin() * amp_px;
                        let ccy = (gyi + 0.5) * cell_f - ny.cos() * amp_px;
                        let gx = ((ccx / cell_f).floor().clamp(0.0, (cols_u - 1) as f32)) as usize;
                        let gy = ((ccy / cell_f).floor().clamp(0.0, (rows_u - 1) as f32)) as usize;
                        (gx, gy, lx, ly, 0.0f32)
                    }
                    ShapeDistribution::Twist => {
                        let dx = xf - cx0;
                        let dy = yf - cy0;
                        let r = (dx * dx + dy * dy).sqrt();
                        let twist = (-r / (max_r * 0.65)).exp() * warp_amt * warp_freq * 1.45;
                        let (st, ct) = twist.sin_cos();
                        let wx = cx0 + dx * ct - dy * st;
                        let wy = cy0 + dx * st + dy * ct;
                        let gxi = (wx / cell_f).floor();
                        let gyi = (wy / cell_f).floor();
                        let lx = (wx / cell_f - gxi - 0.5) * 2.0;
                        let ly = (wy / cell_f - gyi - 0.5) * 2.0;
                        // Inverse-rotate cell center for clean image sampling
                        let cdx = (gxi + 0.5) * cell_f - cx0;
                        let cdy = (gyi + 0.5) * cell_f - cy0;
                        let ix = cx0 + cdx * ct + cdy * st;
                        let iy = cy0 - cdx * st + cdy * ct;
                        let gx = ((ix / cell_f).floor().clamp(0.0, (cols_u - 1) as f32)) as usize;
                        let gy = ((iy / cell_f).floor().clamp(0.0, (rows_u - 1) as f32)) as usize;
                        (gx, gy, lx, ly, -twist)
                    }
                    ShapeDistribution::Radial => {
                        let dx = xf - cx0;
                        let dy = yf - cy0;
                        let r = (dx * dx + dy * dy).sqrt();
                        let ring_f = r / cell_f;
                        let ring = ring_f.floor();
                        let theta = dy.atan2(dx).rem_euclid(std::f32::consts::TAU);
                        if ring < 1.0 {
                            let gx = ((cx0 / cell_f).floor().clamp(0.0, (cols_u - 1) as f32)) as usize;
                            let gy = ((cy0 / cell_f).floor().clamp(0.0, (rows_u - 1) as f32)) as usize;
                            let lx = dx / cell_f;
                            let ly = dy / cell_f;
                            (gx, gy, lx, ly, 0.0f32)
                        } else {
                            let n_cells = (std::f32::consts::TAU * (ring + 0.5)).round().max(6.0);
                            let ang_step = std::f32::consts::TAU / n_cells;
                            let ring_shift = (ring * 0.45 * warp_freq).sin() * warp_amt * ang_step * 1.5;
                            let adj_theta = (theta + ring_shift).rem_euclid(std::f32::consts::TAU);
                            let sector = (adj_theta / ang_step).floor();
                            let cell_theta = (sector + 0.5) * ang_step - ring_shift;
                            let cell_r = (ring + 0.5) * cell_f;
                            let lx = (ring_f - ring - 0.5) * 2.0;
                            let ly = (adj_theta / ang_step - sector - 0.5) * 2.0;
                            let ix = cx0 + cell_r * cell_theta.cos();
                            let iy = cy0 + cell_r * cell_theta.sin();
                            let gx = ((ix / cell_f).floor().clamp(0.0, (cols_u - 1) as f32)) as usize;
                            let gy = ((iy / cell_f).floor().clamp(0.0, (rows_u - 1) as f32)) as usize;
                            (gx, gy, lx, ly, cell_theta)
                        }
                    }
                    ShapeDistribution::Polar => {
                        let dx = xf - cx0;
                        let dy = yf - cy0;
                        let r = (dx * dx + dy * dy).sqrt();
                        let ring_f = r / cell_f;
                        let ring = ring_f.floor();
                        let n_spokes = (18.0 + warp_freq * 10.0).round().clamp(12.0, 96.0);
                        let spoke_step = std::f32::consts::TAU / n_spokes;
                        let swirl = (r / max_r) * warp_amt * warp_freq * 1.6;
                        let theta = (dy.atan2(dx) + swirl).rem_euclid(std::f32::consts::TAU);
                        let spoke = (theta / spoke_step).floor();
                        let cell_theta = (spoke + 0.5) * spoke_step - swirl;
                        let cell_r = (ring + 0.5) * cell_f;
                        let lx = (ring_f - ring - 0.5) * 2.0;
                        let ly = (theta / spoke_step - spoke - 0.5) * 2.0;
                        let ix = cx0 + cell_r * cell_theta.cos();
                        let iy = cy0 + cell_r * cell_theta.sin();
                        let gx = ((ix / cell_f).floor().clamp(0.0, (cols_u - 1) as f32)) as usize;
                        let gy = ((iy / cell_f).floor().clamp(0.0, (rows_u - 1) as f32)) as usize;
                        (gx, gy, lx, ly, cell_theta)
                    }
                    ShapeDistribution::PerlinFlow => {
                        let sc = warp_freq * 2.4 / min_dim;
                        let ox = fbm_flow(xf * sc, yf * sc, 41) * amp_px * 1.35;
                        let oy = fbm_flow(xf * sc + 19.3, yf * sc - 7.1, 89) * amp_px * 1.35;
                        let wx = xf + ox;
                        let wy = yf + oy;
                        let gxi = (wx / cell_f).floor();
                        let gyi = (wy / cell_f).floor();
                        let lx = (wx / cell_f - gxi - 0.5) * 2.0;
                        let ly = (wy / cell_f - gyi - 0.5) * 2.0;
                        let ccx = (gxi + 0.5) * cell_f - ox;
                        let ccy = (gyi + 0.5) * cell_f - oy;
                        let gx = ((ccx / cell_f).floor().clamp(0.0, (cols_u - 1) as f32)) as usize;
                        let gy = ((ccy / cell_f).floor().clamp(0.0, (rows_u - 1) as f32)) as usize;
                        (gx, gy, lx, ly, 0.0f32)
                    }
                };

                // Optional subtle jitter layered on top of warped grids when jitter > 0 & dist == Jittered already applied
                let p = grid[sample_gy * cols_u + sample_gx];
                let lum = luminance(p[0], p[1], p[2]);

                let matched_band = bands
                    .iter()
                    .find(|b| lum >= b.min_lum && lum <= b.max_lum + 1e-4)
                    .or_else(|| bands.last());

                let mut hit = false;
                let mut color = sampler.quantize([p[0], p[1], p[2]], 0.0).0;

                if let Some(band) = matched_band {
                    // Continuous luminance-driven scale interpolation when luma_scale is enabled
                    let base_sz = if luma_scale {
                        if lum < 0.02 {
                            0.0
                        } else {
                            (0.14 + lum * 1.06) * band.weight
                        }
                    } else {
                        band.size * band.weight
                    };

                    if base_sz > 0.04 {
                        let sz = base_sz.clamp(0.08, 2.2);
                        let edge_rot = edge_angles
                            .as_ref()
                            .map(|arr| arr[sample_gy * cols_u + sample_gx])
                            .unwrap_or(0.0);
                        let rad = band.rotation.to_radians() + edge_rot + dist_rot;
                        let (sin_a, cos_a) = rad.sin_cos();
                        // Prevent extreme clipping on polar/radial cells
                        lx = lx.clamp(-1.5, 1.5);
                        ly = ly.clamp(-1.5, 1.5);
                        let rx = (lx * cos_a - ly * sin_a) / sz;
                        let ry = (lx * sin_a + ly * cos_a) / sz;

                        if let Some(cid) = &band.custom_shape_id {
                            if let Some(custom) = custom_shapes.iter().find(|c| &c.id == cid) {
                                hit = sample_custom_mask(custom, rx, ry);
                            } else {
                                hit = sample_builtin_shape(band.shape, rx, ry);
                            }
                        } else {
                            hit = sample_builtin_shape(band.shape, rx, ry);
                        }

                        if let Some(override_col) = band.color {
                            color = override_col;
                        }
                    }
                }

                let di = x * 4;
                if hit {
                    row[di] = color[0];
                    row[di + 1] = color[1];
                    row[di + 2] = color[2];
                    row[di + 3] = sampler.alpha_u8(p[3]);
                } else if let Some(bgc) = bg {
                    row[di] = bgc[0];
                    row[di + 1] = bgc[1];
                    row[di + 2] = bgc[2];
                    row[di + 3] = 255;
                } else {
                    row[di] = 0;
                    row[di + 1] = 0;
                    row[di + 2] = 0;
                    row[di + 3] = 0;
                }
            }
        });

    (out, cols, rows)
}

#[inline]
fn sample_custom_mask(shape: &CustomShape, x: f32, y: f32) -> bool {
    if x < -1.0 || x > 1.0 || y < -1.0 || y > 1.0 || shape.size == 0 {
        return false;
    }
    let u = ((x * 0.5 + 0.5) * shape.size as f32).floor() as usize;
    let v = ((y * 0.5 + 0.5) * shape.size as f32).floor() as usize;
    let s = shape.size as usize;
    let idx = v.min(s - 1) * s + u.min(s - 1);
    shape.mask.get(idx).copied().unwrap_or(0) >= 115
}

#[inline]
fn sample_builtin_shape(shape: BuiltinShape, x: f32, y: f32) -> bool {
    let ax = x.abs();
    let ay = y.abs();
    match shape {
        BuiltinShape::Dot => (x * x + y * y) <= 0.82,
        BuiltinShape::Ring => {
            let r = (x * x + y * y).sqrt();
            (0.45..=0.88).contains(&r)
        }
        BuiltinShape::Square => ax <= 0.82 && ay <= 0.82,
        BuiltinShape::HollowSquare => ax <= 0.85 && ay <= 0.85 && (ax >= 0.52 || ay >= 0.52),
        BuiltinShape::Diamond => (ax + ay) <= 0.92,
        BuiltinShape::TriangleUp => y <= 0.78 && y >= -0.82 && ax <= (y + 0.82) * 0.58,
        BuiltinShape::TriangleDown => y >= -0.78 && y <= 0.82 && ax <= (0.82 - y) * 0.58,
        BuiltinShape::Cross => {
            ((x - y).abs() <= 0.28 || (x + y).abs() <= 0.28) && ax <= 0.82 && ay <= 0.82
        }
        BuiltinShape::Plus => (ax <= 0.25 && ay <= 0.86) || (ay <= 0.25 && ax <= 0.86),
        BuiltinShape::Star4 => (ax.powf(0.55) + ay.powf(0.55)) <= 0.96,
        BuiltinShape::Star5 => {
            let r = (x * x + y * y).sqrt();
            let a = y.atan2(x);
            let spikes = 0.58 + 0.34 * (a * 5.0 - std::f32::consts::FRAC_PI_2).cos();
            r <= spikes
        }
        BuiltinShape::Hexagon => (ax * 0.8660254 + ay * 0.5).max(ay) <= 0.84,
        BuiltinShape::Slash => (x + y).abs() <= 0.26 && ax <= 0.9 && ay <= 0.9,
        BuiltinShape::Backslash => (x - y).abs() <= 0.26 && ax <= 0.9 && ay <= 0.9,
        BuiltinShape::Heart => {
            let hx = x * 1.15;
            let hy = -y * 1.15 - 0.12;
            let t = hx * hx + hy * hy - 0.55;
            t * t * t - hx * hx * hy * hy * hy <= 0.0
        }
        BuiltinShape::Skull => {
            let cranium = x * x * 1.1 + (y + 0.18) * (y + 0.18) <= 0.56;
            let jaw = ax <= 0.40 && y >= 0.20 && y <= 0.78;
            let left_eye = (x + 0.25) * (x + 0.25) + (y + 0.05) * (y + 0.05) <= 0.036;
            let right_eye = (x - 0.25) * (x - 0.25) + (y + 0.05) * (y + 0.05) <= 0.036;
            let nose = ax <= 0.07 && y >= 0.12 && y <= 0.28;
            (cranium || jaw) && !left_eye && !right_eye && !nose
        }
    }
}
