//! Physical surface wear (scuff scratches, water stains, hard-water rings, charring front,
//! greasy fingerprints) and optical/diffraction (lenticular, Fresnel, ruled grating,
//! crossed-polarizer stress fringes, calcite double-imaging) Post-FX.
//!
//! Procedural formulas adapted from Gökay Aydoğan's `glsl-studies` (MIT License)
//! and ported to resolution-independent, Rayon-parallelized 2D Rust.

use std::f32::consts::TAU;

use rayon::prelude::*;

use crate::palette::luminance;
use crate::print_fx::{fbm_2d, hash_2i, sample_rgba_bilinear, smoothstep, value_noise_2d};
use crate::types::{DiffractionMode, ImageFrame, LenticularMode, PrintWearMode};

#[inline]
fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[inline]
fn gauss(x: f32) -> f32 {
    (-x * x).exp()
}

/// Phase C.1 — Directional Abrasive Scuff Scratches with Raised Plough Burrs.
/// Adapted from `01_directional_scuff_scratches.glsl` (MIT).
#[allow(clippy::too_many_arguments)]
pub fn apply_scuff_scratches(
    frame: &mut ImageFrame,
    density: f32,
    depth: f32,
    angle: f32,
    curvature: f32,
    burr_sheen: f32,
    seed: u32,
    spatial_scale: f32,
) {
    let dens = density.clamp(0.0, 1.0);
    let dep = depth.clamp(0.0, 1.0);
    let sheen = burr_sheen.clamp(0.0, 1.0);
    if dens <= 1e-4 || (dep <= 1e-4 && sheen <= 1e-4) {
        return;
    }

    let w = frame.width as usize;
    let h = frame.height as usize;
    let wf = w.max(1) as f32;
    let hf = h.max(1) as f32;
    let min_d = wf.min(hf);
    let pixel = 2.0 / min_d.max(1.0);
    let curv = curvature.clamp(0.0, 1.0);
    let _ = spatial_scale; // Normalized [-1..1] coordinates are inherently resolution-independent

    let base_rad = angle.to_radians();
    let (sin_base, cos_base) = base_rad.sin_cos();

    // 4 swipe passes: 3 primary directional swipes + 1 late cross-cut pass
    let pass_angles = [
        0.0f32,
        0.055 * (0.4 + 0.9 * curv),
        0.11 * (0.4 + 0.9 * curv),
        0.68 * (0.35 + 0.75 * curv),
    ];
    let pass_rot: [(f32, f32); 4] = [
        pass_angles[0].sin_cos(),
        pass_angles[1].sin_cos(),
        pass_angles[2].sin_cos(),
        pass_angles[3].sin_cos(),
    ];

    let track_freq = 36.0 + 48.0 * dens;
    let seed_off = (seed % 10_000) as i32;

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
                let qx = px * cos_base - py * sin_base;
                let qy = px * sin_base + py * cos_base;

                let mut groove = 0.0f32;
                let mut burr = 0.0f32;
                let mut bare = 0.0f32;

                for (pass, &(sk, ck)) in pass_rot.iter().enumerate() {
                    let k = pass as f32;
                    let sx = qx * ck - qy * sk;
                    let sy = qx * sk + qy * ck;

                    let arc = (0.02 + 0.085 * curv) * (sx + 0.18).powi(2) + 0.038 * k * sx;
                    let y_curve = sy + arc;
                    let axis = if pass == 3 {
                        0.32
                    } else {
                        -0.06 + 0.22 * (k - 1.0)
                    };
                    let band_w = if pass == 3 {
                        0.16 + 0.20 * dens
                    } else {
                        0.28 + 0.34 * dens
                    };
                    let band = gauss((y_curve - axis) / band_w);
                    if band < 0.03 {
                        continue;
                    }

                    let row_idx = ((y_curve - axis) * track_freq).floor() as i32;
                    for n in -1..=1i32 {
                        let rid = row_idx + n;
                        let pass_id = (pass as i32) * 29 + seed_off;
                        let h_keep = hash_2i(rid, pass_id + 1, seed);
                        if h_keep > 0.25 + 0.75 * dens {
                            continue;
                        }
                        let s_val = hash_2i(rid, pass_id + 3, seed);
                        let x0 = -0.95 + 1.35 * hash_2i(rid, pass_id + 13, seed);
                        let end = x0 + 0.24 + 1.45 * s_val;
                        let extent = smoothstep(x0 - 0.14, x0 + 0.04, sx)
                            * (1.0 - smoothstep(end - 0.05, end + 0.09, sx));
                        if extent < 0.01 {
                            continue;
                        }

                        let jitter = 0.84 * hash_2i(rid, pass_id + 9, seed);
                        let mut d = y_curve - axis - (rid as f32 + jitter) / track_freq;
                        d += 0.0022
                            * (value_noise_2d(sx * 14.0, rid as f32 + 90.0 * k, seed) - 0.5);

                        let w_tr = 0.0012 + 0.0044 * s_val;
                        let footprint = w_tr.max(pixel * 0.65);
                        let trench = gauss(d / footprint) * (w_tr / footprint);
                        let lip_edge = gauss((d - w_tr * 1.45) / footprint);
                        let interrupted = 0.62
                            + 0.38
                                * smoothstep(
                                    0.20,
                                    0.68,
                                    value_noise_2d(sx * 9.0, rid as f32 + 13.0 * k, seed.wrapping_add(5)),
                                );
                        let contact = band * extent * (0.32 + 0.68 * s_val) * interrupted;
                        groove = groove.max(trench * contact);
                        burr = burr.max(lip_edge * contact);
                        bare = bare.max(contact);
                    }
                }

                if groove > 1e-4 || burr > 1e-4 {
                    let mut r = row[i] as f32 / 255.0;
                    let mut g = row[i + 1] as f32 / 255.0;
                    let mut b = row[i + 2] as f32 / 255.0;

                    let beam = 0.68 + 0.32 * gauss((qx + 0.36 * qy + 0.34) / 0.55);
                    let darken = (1.0 - 0.58 * dep * groove).clamp(0.18, 1.0);
                    r *= darken;
                    g *= darken;
                    b *= darken;

                    let glint = burr * sheen * 0.62 * beam + bare * sheen * 0.04;
                    r = (r + glint * 0.98).clamp(0.0, 1.0);
                    g = (g + glint * 0.96).clamp(0.0, 1.0);
                    b = (b + glint * 0.88).clamp(0.0, 1.0);

                    row[i] = to_u8(r);
                    row[i + 1] = to_u8(g);
                    row[i + 2] = to_u8(b);
                }
            }
        });
}

/// Helper: single pinned hard-water mineral stain ring (from `07_hard_water_rings.glsl`, MIT).
#[inline]
fn eval_water_ring(qx: f32, qy: f32, key: f32, seed: u32, aa: f32) -> f32 {
    let r = (qx * qx + qy * qy).sqrt();
    if r > 1.22 {
        return 0.0;
    }
    let a = qy.atan2(qx + 1e-5);
    let coarse = fbm_2d(qx * 4.0 + key, qy * 4.0 + key * 0.7, seed);
    let fine = value_noise_2d(qx * 64.0 + key, qy * 64.0 + key, seed.wrapping_add(19));
    let d = r - 1.0 + 0.12 * (coarse - 0.5) + 0.020 * (3.0 * a + key).cos();
    let settled = 0.5 + 0.5 * (a - 2.17 + key).cos();
    let width = 0.020 + 0.058 * settled;
    let border = gauss(d / (width + aa * 0.5)) * (0.40 + 0.55 * settled);

    let mut terrace = 0.0f32;
    for i in 1..=3 {
        let k = i as f32;
        let dist = d + k * (0.048 + 0.012 * (a * 2.0 + key).sin()) + 0.019 * (coarse - 0.5) * k;
        let patch = smoothstep(0.34 + 0.035 * k, 0.65, coarse + 0.12 * (a + 2.0 * k).sin());
        terrace += gauss(dist / (0.008 + 0.45 * aa)) * patch * 0.35;
    }
    let inner = 1.0 - smoothstep(-0.045, 0.0, d);
    let crystals = smoothstep(
        0.55,
        0.85,
        value_noise_2d(qx * 42.0 + key, qy * 42.0 - key, seed.wrapping_add(37))
            + 0.18 * (coarse - 0.5),
    ) * smoothstep(0.20, 0.72, fine)
        * (0.34 + 0.66 * coarse);
    let rafts = crystals * inner * (0.14 + 0.41 * gauss((r - 0.83) / 0.22)) * (0.5 + 0.5 * fine);
    ((border + terrace) * (0.65 + 0.36 * fine) + rafts + 0.06 * inner).clamp(0.0, 1.0)
}

/// Helper: Voronoi charcoal crack cell distance (from `15_charring_front.glsl`, MIT).
#[inline]
fn char_cells(px: f32, py: f32, seed: u32) -> (f32, f32) {
    let kx = px.floor() as i32;
    let ky = py.floor() as i32;
    let mut first = 9.0f32;
    let mut second = 9.0f32;
    let mut cell_seed = 0.0f32;
    for dy in -1..=1i32 {
        for dx in -1..=1i32 {
            let ix = kx + dx;
            let iy = ky + dy;
            let rx = hash_2i(ix, iy, seed);
            let ry = hash_2i(ix + 52, iy + 17, seed.wrapping_add(31));
            let vx = ix as f32 + 0.16 + 0.68 * rx - px;
            let vy = iy as f32 + 0.16 + 0.68 * ry - py;
            let d = vx * vx + vy * vy;
            if d < first {
                second = first;
                first = d;
                cell_seed = hash_2i(ix + 4, iy + 9, seed.wrapping_add(73));
            } else if d < second {
                second = d;
            }
        }
    }
    ((second.sqrt() - first.sqrt()).max(0.0), cell_seed)
}

/// Helper: fingerprint ridge dislocation defect (from `08_greasy_fingerprint_ridges.glsl`, MIT).
#[inline]
fn dislocation(qx: f32, qy: f32, sx: f32, sy: f32, ex: f32, ey: f32) -> f32 {
    let ax = qx - sx;
    let ay = qy - sy;
    let bx = qx - ex;
    let by = qy - ey;
    (ay * bx - ax * by).atan2(ax * bx + ay * by + 1e-6)
}

/// Phase C.2 — Physical Print Wear (`WaterStain`, `WaterRings`, `CharFront`, `Fingerprint`).
pub fn apply_print_wear(
    frame: &mut ImageFrame,
    mode: PrintWearMode,
    amount: f32,
    scale: f32,
    warmth: f32,
    seed: u32,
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
    let pixel = 2.0 / min_d.max(1.0);
    let sc = scale.clamp(0.3, 3.0);
    let warm = warmth.clamp(0.0, 1.0);
    let _ = spatial_scale;

    // Precompute deterministic ring centers for WaterRings
    let mut ring_specs = [(0.0f32, 0.0f32, 0.2f32, 0.0f32, 1.0f32); 11];
    if mode == PrintWearMode::WaterRings {
        ring_specs[0] = (
            (hash_2i(0, 1, seed) - 0.5) * 0.75,
            (hash_2i(0, 2, seed) - 0.5) * 0.55,
            0.46 * sc.sqrt(),
            2.0,
            1.0,
        );
        ring_specs[1] = (
            (hash_2i(1, 1, seed) - 0.5) * 1.1,
            (hash_2i(1, 2, seed) - 0.5) * 0.85,
            0.30 * sc.sqrt(),
            7.0,
            0.88,
        );
        ring_specs[2] = (
            (hash_2i(2, 1, seed) - 0.5) * 1.2,
            (hash_2i(2, 2, seed) - 0.5) * 0.9,
            0.26 * sc.sqrt(),
            4.0,
            0.78,
        );
        for (offset, spec) in ring_specs.iter_mut().enumerate().skip(3) {
            let i = offset;
            let lane = hash_2i(i as i32, 6, seed);
            let sz = (0.045 + 0.14 * hash_2i(i as i32, 8, seed).powi(2)) * sc.sqrt();
            let cx = -1.15 + lane * 2.30;
            let cy = 0.52 - 0.52 * lane + 0.48 * (hash_2i(i as i32, 4, seed) - 0.5);
            *spec = (cx, cy, sz, i as f32 + 11.0, 0.78);
        }
    }

    // Deterministic fingerprint placements
    let fp1_x = (hash_2i(10, 1, seed) - 0.5) * 0.55;
    let fp1_y = (hash_2i(10, 2, seed) - 0.5) * 0.45;
    let fp1_ang = (hash_2i(10, 3, seed) - 0.5) * 1.1 - 0.34;
    let (fp1_s, fp1_c) = fp1_ang.sin_cos();

    let fp2_x = fp1_x + if fp1_x > 0.0 { -0.68 } else { 0.68 };
    let fp2_y = fp1_y + if fp1_y > 0.0 { -0.46 } else { 0.46 };
    let fp2_ang = fp1_ang + 0.72;
    let (fp2_s, fp2_c) = fp2_ang.sin_cos();

    // WaterStain basin origin
    let ws_ox = (hash_2i(20, 1, seed) - 0.5) * 0.55;
    let ws_oy = (hash_2i(20, 2, seed) - 0.5) * 0.45;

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
                let mut r = row[i] as f32 / 255.0;
                let mut g = row[i + 1] as f32 / 255.0;
                let mut b = row[i + 2] as f32 / 255.0;

                match mode {
                    PrintWearMode::WaterStain => {
                        let qx_raw = (px - ws_ox) / sc;
                        let qy_raw = (py - ws_oy) / sc;
                        let qx = qx_raw - 0.073 * (4.0 * qy_raw).sin() - 0.092 * qy_raw;
                        let qy = qy_raw;
                        let extent = 0.42 + 0.78 * amt;
                        let mottling = fbm_2d(px * (6.2 / sc), py * (6.2 / sc), seed);
                        let stone_grain = fbm_2d(px * (34.0 / sc), py * (34.0 / sc), seed.wrapping_add(17));

                        let basin = (((qx - 0.06) * 1.02).powi(2) + ((qy + 0.26) * 1.18).powi(2)).sqrt()
                            - 0.46 * extent;
                        let channel = (((qx + 0.10) * 2.5).powi(2) + ((qy + 0.45) * 1.04).powi(2)).sqrt()
                            - 0.44 * extent;
                        let side = (((qx - 0.28) * 1.52).powi(2) + ((qy + 0.23) * 1.24).powi(2)).sqrt()
                            - 0.30 * extent;
                        let edge = basin.min(channel).min(side)
                            + 0.135 * (mottling - 0.48)
                            + 0.015 * (stone_grain - 0.5);
                        let inner = edge + 0.115 + 0.042 * (5.0 * px + 2.8 * py).sin();
                        let recent = edge + 0.23 + 0.08 * px + 0.07 * (6.0 * py).sin();

                        // Ochre/tea-stain tint modulated by warmth
                        let ochre = [
                            0.64 + 0.14 * warm,
                            0.50 + 0.04 * warm,
                            0.36 - 0.12 * warm,
                        ];
                        let body_mask = (1.0 - smoothstep(-0.032, 0.038, edge)) * (0.28 + 0.32 * mottling) * amt;
                        r = r * (1.0 - body_mask * 0.45) + (r * ochre[0]) * (body_mask * 0.55);
                        g = g * (1.0 - body_mask * 0.45) + (g * ochre[1]) * (body_mask * 0.55);
                        b = b * (1.0 - body_mask * 0.45) + (b * ochre[2]) * (body_mask * 0.55);

                        // Dark retreating capillary tideline rims (edge & inner)
                        let outer_rim = (-(edge.abs()) * 92.0).exp() * (0.24 + 0.30 * stone_grain) * amt;
                        let inner_rim = (-(inner.abs()) * 64.0).exp() * (0.22 + 0.34 * mottling) * amt;
                        let dark_rim = (outer_rim + inner_rim).clamp(0.0, 0.72);
                        r *= 1.0 - dark_rim * (0.55 - 0.12 * warm);
                        g *= 1.0 - dark_rim * (0.64 + 0.04 * warm);
                        b *= 1.0 - dark_rim * (0.76 + 0.14 * warm);

                        // Mineral efflorescence salt crust just inside rim
                        let salt = (-((edge + 0.012).abs()) * 46.0).exp()
                            * smoothstep(0.32, 0.72, stone_grain)
                            * amt
                            * 0.24;
                        r = (r + salt * 0.95).clamp(0.0, 1.0);
                        g = (g + salt * 0.92).clamp(0.0, 1.0);
                        b = (b + salt * 0.84).clamp(0.0, 1.0);

                        // Darker damp core
                        let damp = (1.0 - smoothstep(-0.055, 0.04, recent)) * 0.26 * amt;
                        r *= 1.0 - damp * 0.40;
                        g *= 1.0 - damp * 0.44;
                        b *= 1.0 - damp * 0.50;
                    }
                    PrintWearMode::WaterRings => {
                        let mut film = 0.0f32;
                        for &(cx, cy, sz, key, weight) in &ring_specs {
                            let dx = (px - cx) / sz.max(0.02);
                            let dy = (py - cy) / (sz * 0.90).max(0.02);
                            if dx * dx + dy * dy < 1.52 {
                                film = film.max(eval_water_ring(dx, dy, key, seed, pixel / sz.max(0.02)) * weight);
                            }
                        }
                        if film > 1e-4 {
                            let mix_w = (film * (0.35 + 0.65 * amt)).clamp(0.0, 0.92);
                            let n = fbm_2d(px * 42.0, py * 42.0, seed.wrapping_add(91));
                            let dep_r = 0.76 + 0.18 * n + 0.06 * warm;
                            let dep_g = 0.75 + 0.16 * n - 0.02 * warm;
                            let dep_b = 0.72 + 0.10 * n - 0.16 * warm;
                            r = r + (dep_r - r) * mix_w;
                            g = g + (dep_g - g) * mix_w;
                            b = b + (dep_b - b) * mix_w;
                        }
                    }
                    PrintWearMode::CharFront => {
                        // Organic multi-octave ragged pyrolysis front with 3D bump-lit alligator charcoal,
                        // curled paper drop-shadow, flaky grey ash dusting, and true blackbody embers.
                        let front_pos = -1.25 + amt * 2.55;
                        let warp_coarse = 0.24 * (fbm_2d(px * (2.8 / sc), py * (2.8 / sc), seed) - 0.5);
                        let warp_med = 0.085 * (fbm_2d(px * (9.5 / sc), py * (9.5 / sc), seed.wrapping_add(5)) - 0.5);
                        let warp_fine = 0.022 * (value_noise_2d(px * (28.0 / sc), py * (28.0 / sc), seed.wrapping_add(9)) - 0.5);
                        let f = (px + 0.24 * py + warp_coarse + warp_med + warp_fine) - front_pos;

                        // Zone 1: Rich sepia-amber heat scorch & toasted paper halo ahead of burn lip (f > 0)
                        let heat_halo = 1.0 - smoothstep(-0.01, 0.34, f);
                        let scorch_noise = 0.72 + 0.28 * fbm_2d(px * (10.0 / sc), py * (10.0 / sc), seed.wrapping_add(13));
                        let scorch_amt = (heat_halo * scorch_noise).clamp(0.0, 1.0);
                        // Warm toasted sepia/umber browning (NOT flat murky grey)
                        let toasted_r = r * (1.0 - 0.58 * scorch_amt) + 0.09 * scorch_amt * (1.0 - scorch_amt);
                        let toasted_g = g * (1.0 - 0.72 * scorch_amt) + 0.03 * scorch_amt * (1.0 - scorch_amt);
                        let toasted_b = b * (1.0 - 0.85 * scorch_amt);
                        // Subtle drop-shadow cast onto surviving paper right beside the curling burnt edge
                        let lip_shadow = 1.0 - 0.42 * (1.0 - smoothstep(0.002, 0.042, f.max(0.0))) * smoothstep(-0.008, 0.004, f);
                        r = (toasted_r * lip_shadow).clamp(0.0, 1.0);
                        g = (toasted_g * lip_shadow).clamp(0.0, 1.0);
                        b = (toasted_b * lip_shadow).clamp(0.0, 1.0);

                        if f < 0.045 {
                            let char_mask = 1.0 - smoothstep(-0.007, 0.007, f);
                            let src_luma = (0.2126 * r + 0.7152 * g + 0.0722 * b).clamp(0.0, 1.0);

                            // Helper evaluating tactile 3D alligator-charcoal surface height at (qx, qy)
                            let eval_char_surface = |qx: f32, qy: f32| -> (f32, f32, f32, f32, f32) {
                                let fib = fbm_2d(qx * (4.5 / sc), qy * (26.0 / sc), seed.wrapping_add(11));
                                let ash_n = fbm_2d(qx * (7.2 / sc), qy * (7.2 / sc), seed.wrapping_add(29));
                                let grit = fbm_2d(qx * (48.0 / sc), qy * (48.0 / sc), seed.wrapping_add(43));
                                let (gap, cseed) = char_cells(
                                    qx * (8.5 / sc) + 0.42 * fib,
                                    qy * (13.5 / sc) + 0.42 * ash_n,
                                    seed.wrapping_add(61),
                                );
                                // Raised curled alligator-charcoal scale profile + micro carbon grit
                                let edge_lift = smoothstep(0.012, 0.22, gap);
                                let height = 0.024 * edge_lift + 0.011 * grit + 0.005 * (cseed - 0.5) + 0.004 * fib;
                                (height, gap, cseed, ash_n, grit)
                            };

                            let eps = (2.0 / min_d.max(1.0)).max(0.0012);
                            let (h0, gap, cseed, ash, grit) = eval_char_surface(px, py);
                            let (hx, _, _, _, _) = eval_char_surface(px + eps, py);
                            let (hy, _, _, _, _) = eval_char_surface(px, py + eps);
                            let gx = (hx - h0) / eps;
                            let gy = (hy - h0) / eps;
                            // True 3D directional grazing light across raised charcoal scales
                            let n_inv = (gx * gx + gy * gy + 1.0).sqrt().recip();
                            let nx = -gx * n_inv;
                            let ny = -gy * n_inv;
                            let nz = n_inv;
                            let diffuse = (nx * -0.52 + ny * 0.62 + nz * 0.59).clamp(0.0, 1.0);
                            // Crisp matte-carbon grazing specular sheen on raised scale ridges
                            let spec_ridge = (nx * -0.35 + ny * 0.42 + nz * 0.84).max(0.0).powf(14.0);

                            let crack = (-gap * 19.0).exp();
                            let deep_fissure = 1.0 - 0.88 * crack;

                            // Cooling pale-grey wood-ash dusting on raised crowns well behind active burn front
                            let cool_zone = smoothstep(-0.05, -0.28, f);
                            let ash_flake = smoothstep(0.46, 0.76, ash * 0.65 + grit * 0.35 + 0.14 * (cseed - 0.5))
                                * smoothstep(0.05, 0.20, gap)
                                * cool_zone;

                            // Base velvet soot + ghosted burnt ink trace + 3D relief lighting + pale ash flecks
                            let soot_base = 0.048 + 0.052 * src_luma * (1.0 - 0.65 * cool_zone);
                            let relief = 0.44 + 0.96 * diffuse + 0.24 * spec_ridge;
                            let mut coal_r = (soot_base * relief + 0.34 * ash_flake * (0.60 + 0.40 * diffuse)) * deep_fissure;
                            let mut coal_g = (soot_base * 0.96 * relief + 0.32 * ash_flake * (0.60 + 0.40 * diffuse)) * deep_fissure;
                            let mut coal_b = (soot_base * 0.93 * relief + 0.30 * ash_flake * (0.60 + 0.40 * diffuse)) * deep_fissure;

                            // True Blackbody incandescent embers strictly inside hot fissures & leading pyrolysis lip
                            let hot_pocket = smoothstep(0.28, 0.78, ash * 0.65 + grit * 0.35);
                            let ember_band = (-(f + 0.055).abs() * 10.5).exp() * hot_pocket * warm;
                            let fissure_temp = (crack.powf(0.85) * ember_band * 1.45).clamp(0.0, 1.35);
                            // Blackbody ramp: cherry red -> molten orange -> white-yellow incandescent core
                            let bb_r = (fissure_temp * 1.35).min(1.0);
                            let bb_g = (fissure_temp - 0.22).max(0.0).powf(1.35) * 1.15;
                            let bb_b = (fissure_temp - 0.62).max(0.0).powf(1.8) * 0.85;
                            // Warm orange bounce light spilling onto the curled edges of adjacent 3D scales
                            let bounce = (-gap * 5.8).exp() * ember_band * (0.28 + 0.42 * diffuse);

                            coal_r = (coal_r + bb_r + 0.52 * bounce).clamp(0.0, 1.0);
                            coal_g = (coal_g + bb_g + 0.13 * bounce).clamp(0.0, 1.0);
                            coal_b = (coal_b + bb_b + 0.018 * bounce).clamp(0.0, 1.0);

                            r = r + (coal_r - r) * char_mask;
                            g = g + (coal_g - g) * char_mask;
                            b = b + (coal_b - b) * char_mask;

                            // Crisp white-hot / orange leading pyrolysis edge sparks right along f == 0
                            let rim_heat = (-f.abs() * 135.0).exp() * smoothstep(0.22, 0.84, grit * 0.6 + ash * 0.4) * warm;
                            let rim_hot = (rim_heat * 1.25).clamp(0.0, 1.0);
                            r = (r + 0.96 * rim_hot).clamp(0.0, 1.0);
                            g = (g + 0.48 * rim_hot.powf(1.25)).clamp(0.0, 1.0);
                            b = (b + 0.14 * rim_hot.powf(2.0)).clamp(0.0, 1.0);
                        }
                    }
                    PrintWearMode::Fingerprint => {
                        let eval_fp = |fx: f32, fy: f32, exposure: f32| -> (f32, f32) {
                            let pad_x = fx * (1.0 + 0.11 * fy);
                            let boundary = ((pad_x * 1.02).powi(2) + (fy * 0.84).powi(2)).sqrt();
                            if boundary > 1.25 {
                                return (0.0, 0.0);
                            }
                            let pressure = 1.0
                                - smoothstep(
                                    0.64,
                                    1.04,
                                    boundary + 0.105 * (fbm_2d(fx * 9.0, fy * 9.0, seed) - 0.5),
                                );
                            if pressure <= 1e-4 {
                                return (0.0, 0.0);
                            }
                            let mut vx = fx + 0.14;
                            let vy = fy - 0.16;
                            let min_vy = vy.min(0.0);
                            vx += 0.12 * vy - 0.70 * min_vy * min_vy + 0.128 * (2.8 * vy).sin();
                            let loop_r =
                                (vx * vx + (vy.max(0.0) + 0.13 * min_vy).powi(2)).sqrt();
                            let field =
                                loop_r + 0.07 * min_vy * min_vy + 0.046 * (3.2 * vy).sin() * vx;
                            let mut phase = field * 112.0
                                + 0.66 * (7.0 * vy).sin()
                                + 0.75 * fbm_2d(fx * 18.0, fy * 18.0, seed.wrapping_add(7))
                                + 0.42 * (11.0 * fx + 6.0 * fy).sin();
                            phase += dislocation(fx, fy, -0.43, 0.14, -0.48, 0.32);
                            phase += dislocation(fx, fy, 0.34, -0.18, 0.41, -0.33);
                            phase += dislocation(fx, fy, -0.02, 0.51, 0.16, 0.57);

                            let ridge = smoothstep(-0.24, 0.52, phase.cos());
                            let pores = value_noise_2d(
                                fx * 110.0 + 2.4 * (17.0 * fy).sin(),
                                fy * 124.0,
                                seed.wrapping_add(23),
                            );
                            let breaks = smoothstep(0.68, 0.84, pores);
                            let transfer = smoothstep(
                                0.12,
                                0.66,
                                fbm_2d(fx * 13.0, fy * 13.0, seed.wrapping_add(41))
                                    + 0.12 * value_noise_2d(fx * 72.0, fy * 72.0, seed.wrapping_add(59)),
                            );
                            let oil = pressure * transfer * ridge * (1.0 - 0.80 * breaks);
                            let drag = pressure
                                * 0.085
                                * smoothstep(
                                    0.31,
                                    0.68,
                                    value_noise_2d(fx * 45.0, fy * 4.5, seed.wrapping_add(79)),
                                );
                            let lamp = gauss((fx - 0.42 * fy + 0.20) / 0.54);
                            (exposure * (oil * (0.72 + 0.22 * lamp) + drag), lamp)
                        };

                        // Localized authentic thumbprint + secondary faint edge smudge (keeps central subject readable)
                        let dx1 = (px - fp1_x) * (2.15 / sc);
                        let dy1 = (py - fp1_y) * (2.15 / sc);
                        let (m1, l1) = eval_fp(dx1 * fp1_c - dy1 * fp1_s, dx1 * fp1_s + dy1 * fp1_c, 0.92);

                        let dx2 = (px - fp2_x) * (2.65 / sc);
                        let dy2 = (py - fp2_y) * (2.65 / sc);
                        let (m2, l2) = eval_fp(dx2 * fp2_c - dy2 * fp2_s, dx2 * fp2_s + dy2 * fp2_c, 0.44);

                        let oil_mix = ((m1.max(m2)) * amt * 0.72).clamp(0.0, 0.76);
                        if oil_mix > 1e-4 {
                            let lamp = if m1 >= m2 { l1 } else { l2 };
                            let lum = luminance(r, g, b);
                            // On dark glass/print: bright sebaceous sheen; on light paper: warm smudged oil darken
                            let (target_r, target_g, target_b) = if lum < 0.52 {
                                let rr = 0.38 + 0.44 * lamp * (0.4 + 0.6 * warm);
                                let rg = 0.43 + 0.34 * lamp * (0.4 + 0.6 * warm);
                                let rb = 0.47 + 0.16 * lamp * (1.0 - 0.35 * warm);
                                (rr, rg, rb)
                            } else {
                                let dr = 0.56 + 0.16 * warm;
                                let dg = 0.54 + 0.10 * warm;
                                let db = 0.50 - 0.06 * warm;
                                (r * dr, g * dg, b * db)
                            };
                            r = r + (target_r - r) * oil_mix;
                            g = g + (target_g - g) * oil_mix;
                            b = b + (target_b - b) * oil_mix;
                        }
                    }
                }

                row[i] = to_u8(r);
                row[i + 1] = to_u8(g);
                row[i + 2] = to_u8(b);
            }
        });
}

/// Phase D.1 — Lenticular Sheet & Concentric Fresnel Lens Grooves.
/// Adapted from `02_lenticular_view_selector_sheet.glsl` & `01_fresnel_lens_grooves.glsl` (MIT).
pub fn apply_lenticular(
    frame: &mut ImageFrame,
    mode: LenticularMode,
    pitch: f32,
    refraction: f32,
    angle: f32,
    sheen: f32,
    phase_slide: f32,
    spatial_scale: f32,
) {
    let ref_amt = refraction.clamp(0.0, 1.0);
    let sh = sheen.clamp(0.0, 1.0);
    if ref_amt <= 1e-4 && sh <= 1e-4 {
        return;
    }

    let w = frame.width as usize;
    let h = frame.height as usize;
    let wf = w as f32;
    let hf = h as f32;
    let s = spatial_scale.max(0.05);
    let pitch_px = (pitch.clamp(6.0, 64.0) * s).max(2.0);
    let src = frame.rgba.clone();

    let (sin_a, cos_a) = angle.to_radians().sin_cos();
    let cx = 0.5 * wf;
    let cy = 0.5 * hf;
    let max_r = (cx * cx + cy * cy).sqrt().max(1.0);

    frame
        .rgba
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let yf = y as f32;
            for x in 0..w {
                let xf = x as f32;
                let i = x * 4;
                let a = src[(y * w + x) * 4 + 3];
                if a == 0 {
                    continue;
                }

                let (disp_x, disp_y, chroma_dx, chroma_dy, spec_hi, seam_shade) = match mode {
                    LenticularMode::Lenticular => {
                        // Ribbed extruded cylindrical lenses along rotated axis
                        let u = (xf - cx) * cos_a + (yf - cy) * sin_a;
                        let lane = (u / pitch_px).rem_euclid(1.0) - 0.5;
                        // Snell cylindrical refraction through PMMA (IOR = 1.57)
                        let slope = lane * 1.15;
                        let nz = (1.0 - (slope * 0.72).powi(2)).max(0.25).sqrt();
                        let refr_offset = (slope / nz) * pitch_px * (0.20 + 0.92 * ref_amt);
                        let dx = cos_a * refr_offset;
                        let dy = sin_a * refr_offset;
                        let cdx = cos_a * slope * pitch_px * 0.10 * ref_amt;
                        let cdy = sin_a * slope * pitch_px * 0.10 * ref_amt;

                        let ridge = gauss((lane + 0.28) / 0.12) * 0.26 * sh;
                        let seam = smoothstep(0.41, 0.495, lane.abs());
                        let shade = 1.0 - seam * (0.14 + 0.16 * sh);
                        (dx, dy, cdx, cdy, ridge, shade)
                    }
                    LenticularMode::Fresnel => {
                        // Concentric sawtooth Fresnel grooves around frame center
                        let rx = xf - cx;
                        let ry = yf - cy;
                        let r = (rx * rx + ry * ry).sqrt();
                        let inv_r = 1.0 / r.max(1e-3);
                        let ux = rx * inv_r;
                        let uy = ry * inv_r;
                        let flute = (r / pitch_px).rem_euclid(1.0);
                        // Facet slope increases radially outward like a real PMMA Fresnel condenser
                        let r_norm = (r / max_r).clamp(0.0, 1.0);
                        let facet_slope = 0.14 + r_norm * 1.35;
                        let local_shift = (flute - 0.45) * facet_slope * pitch_px * (0.18 + 0.85 * ref_amt);
                        let dx = ux * local_shift;
                        let dy = uy * local_shift;
                        let cdx = ux * facet_slope * pitch_px * 0.08 * ref_amt;
                        let cdy = uy * facet_slope * pitch_px * 0.08 * ref_amt;

                        // Directional crest glint + stepped riser shadow (01_fresnel_lens_grooves.glsl)
                        let crest = gauss((flute - 0.075) / 0.075);
                        let lamp = 0.30 + 0.70 * (ux * -0.85 + uy * 0.52).max(0.0);
                        let riser = (-((flute - 0.98).abs()) * 22.0).exp();
                        let spec = crest * lamp * 0.34 * sh;
                        let shade = 1.0 - riser * (0.18 + 0.14 * sh);
                        (dx, dy, cdx, cdy, spec, shade)
                    }
                    LenticularMode::FlutedGlass => {
                        // Cylindrical reeded glass with Fresnel ridge highlight & 1-flute-per-loop slide (Apache-2.0 inspired)
                        let u = (xf - cx) * cos_a + (yf - cy) * sin_a;
                        let reed = (u / pitch_px + phase_slide).rem_euclid(1.0) - 0.5;
                        let theta = reed * std::f32::consts::PI;
                        let normal_x = theta.sin();
                        let normal_z = theta.cos().max(0.18);
                        let fresnel = (1.0 - normal_z).clamp(0.0, 1.0).powf(2.8);
                        let refr_offset = (normal_x / normal_z) * pitch_px * (0.16 + 0.88 * ref_amt);
                        let dx = cos_a * refr_offset;
                        let dy = sin_a * refr_offset;
                        let cdx = cos_a * normal_x * pitch_px * 0.14 * ref_amt;
                        let cdy = sin_a * normal_x * pitch_px * 0.14 * ref_amt;
                        let ridge_hi = (gauss((reed + 0.32) / 0.11) * 0.28 + fresnel * 0.38) * sh;
                        let groove_dark = smoothstep(0.42, 0.50, reed.abs()) * (0.22 + 0.18 * sh);
                        (dx, dy, cdx, cdy, ridge_hi, 1.0 - groove_dark)
                    }
                };

                let sample_r = sample_rgba_bilinear(&src, w, h, xf + disp_x + chroma_dx, yf + disp_y + chroma_dy);
                let sample_g = sample_rgba_bilinear(&src, w, h, xf + disp_x, yf + disp_y);
                let sample_b = sample_rgba_bilinear(&src, w, h, xf + disp_x - chroma_dx, yf + disp_y - chroma_dy);

                let out_r = (sample_r[0] * seam_shade + spec_hi).clamp(0.0, 1.0);
                let out_g = (sample_g[1] * seam_shade + spec_hi * 0.99).clamp(0.0, 1.0);
                let out_b = (sample_b[2] * seam_shade + spec_hi * 1.02).clamp(0.0, 1.0);

                row[i] = to_u8(out_r);
                row[i + 1] = to_u8(out_g);
                row[i + 2] = to_u8(out_b);
                row[i + 3] = a;
            }
        });
}

/// Spectral wavelength sensitivity curve over 388..717 nm (from `03_ruled_diffraction_grating.glsl`, MIT).
#[inline]
fn spectral_sensitivity(nm: f32) -> [f32; 3] {
    let vr = (nm - 610.0) / 42.0;
    let vg = (nm - 546.0) / 36.0;
    let vb = (nm - 454.0) / 24.0;
    let violet = 0.14 * gauss((nm - 423.0) / 20.0);
    let env = smoothstep(388.0, 416.0, nm) * (1.0 - smoothstep(688.0, 717.0, nm));
    [
        ((-0.5 * vr * vr).exp() + violet) * env,
        (-0.5 * vg * vg).exp() * env,
        (-0.5 * vb * vb).exp() * env,
    ]
}

/// Photoelastic stress dipole field (from `06_stress_fringes_between_crossed_polarizers.glsl`, MIT).
#[inline]
fn stress_dipole(vx: f32, vy: f32) -> (f32, f32) {
    let r = vx * vx + vy * vy + 0.018;
    let inv = vx.abs() / (r * r);
    ((vx * vx - vy * vy) * inv, (2.0 * vx * vy) * inv)
}

/// Phase D.2 — Ruled Diffraction Grating & Crossed-Polarizer Stress Fringes.
/// Adapted from `03_ruled_diffraction_grating.glsl` & `06_stress_fringes_between_crossed_polarizers.glsl` (MIT).
#[allow(clippy::too_many_arguments)]
pub fn apply_diffraction(
    frame: &mut ImageFrame,
    mode: DiffractionMode,
    pitch: f32,
    intensity: f32,
    angle: f32,
    phase: f32,
    speed: f32,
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
    let s = spatial_scale.max(0.05);
    let inv_s = 1.0 / s;
    let p_scale = pitch.clamp(0.3, 3.0);
    let src = frame.rgba.clone();

    let total = total_frames.max(1) as f32;
    let t_loop = ((frame_index % total_frames.max(1)) as f32 / total) * TAU;
    let anim_phase = phase * TAU + t_loop * speed.clamp(0.0, 4.0);

    let rad = angle.to_radians();
    let (sin_a, cos_a) = rad.sin_cos();
    let step = (2.0 * s).round().max(1.0) as usize;

    frame
        .rgba
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let py = (2.0 * y as f32 - hf) / min_d;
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
                let px = (2.0 * x as f32 - wf) / min_d;
                let nx = x as f32 * inv_s;
                let xm = x.saturating_sub(step);
                let xp = (x + step).min(w - 1);

                let r0 = src[si] as f32 / 255.0;
                let g0 = src[si + 1] as f32 / 255.0;
                let b0 = src[si + 2] as f32 / 255.0;
                let lum = luminance(r0, g0, b0);

                // Local image gradient drives optical surface tilt / stress concentration
                let lx0 = luminance(
                    src[(y * w + xm) * 4] as f32 / 255.0,
                    src[(y * w + xm) * 4 + 1] as f32 / 255.0,
                    src[(y * w + xm) * 4 + 2] as f32 / 255.0,
                );
                let lx1 = luminance(
                    src[(y * w + xp) * 4] as f32 / 255.0,
                    src[(y * w + xp) * 4 + 1] as f32 / 255.0,
                    src[(y * w + xp) * 4 + 2] as f32 / 255.0,
                );
                let ly0 = luminance(
                    src[(ym * w + x) * 4] as f32 / 255.0,
                    src[(ym * w + x) * 4 + 1] as f32 / 255.0,
                    src[(ym * w + x) * 4 + 2] as f32 / 255.0,
                );
                let ly1 = luminance(
                    src[(yp * w + x) * 4] as f32 / 255.0,
                    src[(yp * w + x) * 4 + 1] as f32 / 255.0,
                    src[(yp * w + x) * 4 + 2] as f32 / 255.0,
                );
                let gx = lx1 - lx0;
                let gy = ly1 - ly0;

                match mode {
                    DiffractionMode::Grating => {
                        let qx = px * cos_a - py * sin_a;
                        let qy = px * sin_a + py * cos_a;
                        let u_px = nx * cos_a - ny * sin_a;

                        // Incident viewing angle modulated by image luminance/edges & seamless integer-harmonic phase
                        let edge_tilt = (gx * cos_a - gy * sin_a) * 0.42;
                        let diff_ang = 0.165
                            + 0.11 * (qx * 1.45 * p_scale + anim_phase).sin()
                            + 0.065 * (qy * 0.9 + anim_phase).cos()
                            + edge_tilt
                            + (lum - 0.5) * 0.075;

                        // Sum m=1 and m=2 diffraction orders (03_ruled_diffraction_grating.glsl)
                        let mut sr = 0.0f32;
                        let mut sg = 0.0f32;
                        let mut sb = 0.0f32;
                        for m in 1..=2 {
                            let mf = m as f32;
                            let nm = diff_ang.abs() * 3400.0 / mf;
                            let cont = spectral_sensitivity(nm);
                            let lr = gauss((nm - 618.0) / 14.0);
                            let lg = gauss((nm - 548.0) / 11.0);
                            let lb = gauss((nm - 448.0) / 11.0);
                            let w_ord = 1.0 / (mf * mf);
                            sr += (0.72 * cont[0] + 0.48 * lr) * w_ord;
                            sg += (0.72 * cont[1] + 0.48 * lg) * w_ord;
                            sb += (0.72 * cont[2] + 0.48 * lb) * w_ord;
                        }

                        // Fine ruled micro-grooves across the surface
                        let groove_freq = 0.72 * p_scale;
                        let ruled = 0.88 + 0.12 * (u_px * groove_freq).cos();
                        let edge_mag = (gx * gx + gy * gy).sqrt();
                        let response = (0.28 + 0.72 * lum + 0.65 * edge_mag).clamp(0.0, 1.35);

                        // Additive/screen holographic diffraction sheen
                        let add_r = sr * response * inten * 0.82;
                        let add_g = sg * response * inten * 0.82;
                        let add_b = sb * response * inten * 0.82;
                        let out_r = (r0 * ruled + add_r * (1.0 - r0 * 0.32)).clamp(0.0, 1.0);
                        let out_g = (g0 * ruled + add_g * (1.0 - g0 * 0.32)).clamp(0.0, 1.0);
                        let out_b = (b0 * ruled + add_b * (1.0 - b0 * 0.32)).clamp(0.0, 1.0);

                        row[i] = to_u8(out_r);
                        row[i + 1] = to_u8(out_g);
                        row[i + 2] = to_u8(out_b);
                    }
                    DiffractionMode::PolarizerStress => {
                        let qx = px * cos_a - py * sin_a;
                        let qy = px * sin_a + py * cos_a;

                        // Dual opposing stress-pin dipoles + image contour stress perturbation
                        let (sx1, sy1) = stress_dipole(qx - 0.82, qy);
                        let (sx2, sy2) = stress_dipole(qx + 0.82, qy);
                        let sx = sx1 + sx2 + gx * 2.4;
                        let sy = sy1 + sy2 + gy * 2.4;
                        let stress_mag = (sx * sx + sy * sy).sqrt();

                        // Photoelastic optical retardation per RGB wavelength
                        let load = (3.6 + 1.15 * anim_phase.sin()) * p_scale;
                        let ret_base = (stress_mag * 0.65 + lum * 1.45) * load;
                        let ret_r = ret_base * 0.85;
                        let ret_g = ret_base * 1.00;
                        let ret_b = ret_base * 1.145;

                        let fr = 0.5 - 0.5 * (2.0 * ret_r).cos();
                        let fg = 0.5 - 0.5 * (2.0 * ret_g).cos();
                        let fb = 0.5 - 0.5 * (2.0 * ret_b).cos();

                        // Isoclinic extinction cross between crossed polarizers
                        let iso_ang = sy.atan2(sx) - rad * 0.5;
                        let isoclinic = 0.25 + 0.75 * iso_ang.sin().powi(2);

                        let fringe_r = (fr * isoclinic * 0.98).clamp(0.0, 1.0);
                        let fringe_g = (fg * isoclinic * 0.88).clamp(0.0, 1.0);
                        let fringe_b = (fb * isoclinic * 0.94).clamp(0.0, 1.0);

                        // Blend photoelastic birefringence cleanly with source luminance structure
                        let lum_gate = 0.18 + 0.82 * lum;
                        let out_r = r0 * (1.0 - inten * 0.65) + fringe_r * lum_gate * inten * 0.95;
                        let out_g = g0 * (1.0 - inten * 0.65) + fringe_g * lum_gate * inten * 0.95;
                        let out_b = b0 * (1.0 - inten * 0.65) + fringe_b * lum_gate * inten * 0.95;

                        row[i] = to_u8(out_r);
                        row[i + 1] = to_u8(out_g);
                        row[i + 2] = to_u8(out_b);
                    }
                }
            }
        });
}

/// Phase D.3 — Calcite Crystal Birefringent Double-Imaging (O-ray + E-ray walk-off + cleavage glints).
/// Adapted from `07_calcite_double_imaging.glsl` (MIT).
pub fn apply_calcite_split(
    frame: &mut ImageFrame,
    separation: f32,
    angle: f32,
    balance: f32,
    dispersion: f32,
    spatial_scale: f32,
) {
    let sep = separation.clamp(0.0, 48.0) * spatial_scale.max(0.05);
    let disp = dispersion.clamp(0.0, 1.0);
    if sep <= 1e-3 && disp <= 1e-4 {
        return;
    }

    let w = frame.width as usize;
    let h = frame.height as usize;
    let wf = w.max(1) as f32;
    let hf = h.max(1) as f32;
    let min_d = wf.min(hf);
    let src = frame.rgba.clone();

    let bal = balance.clamp(0.0, 1.0);
    let rad = angle.to_radians();
    let (sin_a, cos_a) = rad.sin_cos();

    // Walk-off vector along crystal optical axis
    let wx = cos_a * sep;
    let wy = sin_a * sep;
    // Slight perpendicular dispersion spread across R/G/B for E-ray birefringence
    let disp_x = cos_a * sep * 0.14 * disp - sin_a * sep * 0.05 * disp;
    let disp_y = sin_a * sep * 0.14 * disp + cos_a * sep * 0.05 * disp;

    // Subtle Iceland spar warm-ivory crystal extinction tint
    let ext_r = 1.0 - 0.04 * disp;
    let ext_g = 1.0 - 0.03 * disp;
    let ext_b = 1.0 - 0.07 * disp;

    frame
        .rgba
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let yf = y as f32;
            let py = (2.0 * yf - hf) / min_d;
            for x in 0..w {
                let xf = x as f32;
                let px = (2.0 * xf - wf) / min_d;
                let i = x * 4;
                let si = (y * w + x) * 4;
                let a = src[si + 3];
                if a == 0 {
                    continue;
                }

                // Ordinary ray (O-ray, unshifted)
                let or = src[si] as f32 / 255.0;
                let og = src[si + 1] as f32 / 255.0;
                let ob = src[si + 2] as f32 / 255.0;

                // Extraordinary ray (E-ray, birefringent walk-off + chromatic prism spread)
                let er = sample_rgba_bilinear(&src, w, h, xf + wx + disp_x, yf + wy + disp_y)[0];
                let eg = sample_rgba_bilinear(&src, w, h, xf + wx, yf + wy)[1];
                let eb = sample_rgba_bilinear(&src, w, h, xf + wx - disp_x, yf + wy - disp_y)[2];

                let mut r = (or * (1.0 - bal) + er * bal) * ext_r;
                let mut g = (og * (1.0 - bal) + eg * bal) * ext_g;
                let mut b = (ob * (1.0 - bal) + eb * bal) * ext_b;

                // Internal crystal cleavage planes (from 07_calcite_double_imaging.glsl)
                if disp > 1e-4 {
                    let qx = px * cos_a - py * sin_a;
                    let qy = px * sin_a + py * cos_a;
                    let mut glint = 0.0f32;
                    for j in 0..3 {
                        let offset = -0.34 + 0.34 * j as f32;
                        let edge = qx * 0.78 + qy * 0.54 - offset + 0.055 * (qy * 6.5 + j as f32).sin();
                        glint += (-edge.abs() * 88.0).exp() * 0.24;
                    }
                    let leaf_d = (((qy + 0.36 * qx + 0.04 * (qx * 3.8).sin()) / 0.28 + 0.5)
                        .rem_euclid(1.0)
                        - 0.5)
                        .abs()
                        * 0.28;
                    let fracture = (-leaf_d * 140.0).exp() * 0.14;
                    let c_add = (glint + fracture) * disp;
                    r = (r + c_add * 0.92).clamp(0.0, 1.0);
                    g = (g + c_add * 0.90).clamp(0.0, 1.0);
                    b = (b + c_add * 0.78).clamp(0.0, 1.0);
                }

                row[i] = to_u8(r);
                row[i + 1] = to_u8(g);
                row[i + 2] = to_u8(b);
                row[i + 3] = a;
            }
        });
}
