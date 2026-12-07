//! Shared Dielectric Breakdown Lichtenberg Figure Solver & Renderer.
//!
//! Used by both `GeneratorKind::Lichtenberg` (procedural generator) and
//! `EffectParams::Lichtenberg` (image-guided Post-FX overlay).
//!
//! Solves a fast electrostatic-screening dendritic tree in canonical normalized
//! aspect-preserved coordinates, computes Horton–Strahler subtree mass tapering
//! and cumulative arc distances for smooth `growth`, then bins segments into a
//! flat CSR spatial grid for fast Rayon row-parallel rasterization.

use std::f32::consts::TAU;

use rayon::prelude::*;

use crate::palette::luminance;
use crate::print_fx::{fbm_2d, smoothstep};
use crate::types::{GeneratorConfig, ImageFrame, LichtenbergLayout, LichtenbergStyle};

const GRID_W: usize = 48;
const GRID_H: usize = 48;
const GUIDE_N: usize = 64;

#[derive(Clone, Copy)]
struct SegNode {
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    parent: Option<usize>,
    /// Cumulative topological arc length from root electrode to `(x0, y0)`
    dist_start: f32,
    /// Cumulative topological arc length from root electrode to `(x1, y1)`
    dist_end: f32,
    /// Normalized Horton–Strahler trunk factor in `0.16..=1.0`
    radius_factor: f32,
}

#[derive(Clone, Copy)]
struct FrontierTip {
    node_idx: usize,
    dir_x: f32,
    dir_y: f32,
    x: f32,
    y: f32,
    score: f32,
    depth: u16,
}

#[inline]
fn xorshift64(state: &mut u64) -> u64 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    if x == 0 {
        x = 0x9E37_79B9_7F4A_7C15;
    }
    *state = x;
    x
}

#[inline]
fn rand_f32(state: &mut u64) -> f32 {
    ((xorshift64(state) >> 40) as f32) * (1.0 / 16_777_216.0)
}

#[inline]
fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[inline]
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let k = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * k,
        a[1] + (b[1] - a[1]) * k,
        a[2] + (b[2] - a[2]) * k,
    ]
}

fn build_image_guidance_grid(frame: &ImageFrame) -> Vec<f32> {
    let w = frame.width.max(1) as usize;
    let h = frame.height.max(1) as usize;
    let rgba = &frame.rgba;
    let mut lums = vec![0.0f32; GUIDE_N * GUIDE_N];
    for gy in 0..GUIDE_N {
        let sy = ((gy * h) / GUIDE_N).min(h - 1);
        for gx in 0..GUIDE_N {
            let sx = ((gx * w) / GUIDE_N).min(w - 1);
            let idx = (sy * w + sx) * 4;
            lums[gy * GUIDE_N + gx] = luminance(
                rgba[idx] as f32 / 255.0,
                rgba[idx + 1] as f32 / 255.0,
                rgba[idx + 2] as f32 / 255.0,
            );
        }
    }

    let mut guide = vec![0.0f32; GUIDE_N * GUIDE_N];
    for gy in 0..GUIDE_N {
        let ym = gy.saturating_sub(1);
        let yp = (gy + 1).min(GUIDE_N - 1);
        for gx in 0..GUIDE_N {
            let xm = gx.saturating_sub(1);
            let xp = (gx + 1).min(GUIDE_N - 1);
            let dx = lums[gy * GUIDE_N + xp] - lums[gy * GUIDE_N + xm];
            let dy = lums[yp * GUIDE_N + gx] - lums[ym * GUIDE_N + gx];
            let edge = (dx * dx + dy * dy).sqrt() * 2.2;
            let lum = lums[gy * GUIDE_N + gx];
            guide[gy * GUIDE_N + gx] = (edge * 0.72 + lum * 0.35).clamp(0.0, 1.0);
        }
    }
    guide
}

#[inline]
fn sample_guide(guide: Option<&[f32]>, x: f32, y: f32, bound_x: f32, bound_y: f32) -> f32 {
    let Some(g) = guide else {
        return 0.0;
    };
    let u = ((x + bound_x) / (2.0 * bound_x.max(1e-4))).clamp(0.0, 1.0) * (GUIDE_N - 1) as f32;
    let v = ((y + bound_y) / (2.0 * bound_y.max(1e-4))).clamp(0.0, 1.0) * (GUIDE_N - 1) as f32;
    let x0 = (u.floor() as usize).min(GUIDE_N - 1);
    let y0 = (v.floor() as usize).min(GUIDE_N - 1);
    let x1 = (x0 + 1).min(GUIDE_N - 1);
    let y1 = (y0 + 1).min(GUIDE_N - 1);
    let tx = u - x0 as f32;
    let ty = v - y0 as f32;
    let top = g[y0 * GUIDE_N + x0] + (g[y0 * GUIDE_N + x1] - g[y0 * GUIDE_N + x0]) * tx;
    let bot = g[y1 * GUIDE_N + x0] + (g[y1 * GUIDE_N + x1] - g[y1 * GUIDE_N + x0]) * tx;
    top + (bot - top) * ty
}

/// Computes electrostatic + topological target bias vector for growth from `(x, y)`.
#[inline]
fn target_field_dir(
    layout: LichtenbergLayout,
    x: f32,
    y: f32,
    bound_x: f32,
    bound_y: f32,
    leader_dx: f32,
    leader_dy: f32,
) -> (f32, f32) {
    match layout {
        LichtenbergLayout::Radial => {
            let r = (x * x + y * y).sqrt();
            if r > 0.04 {
                (x / r, y / r)
            } else {
                (leader_dx, leader_dy)
            }
        }
        LichtenbergLayout::Bipolar => {
            // Opposing pole attraction toward opposite X hemisphere + gentle vertical fan
            let pole_x = if leader_dx >= 0.0 {
                0.76 * bound_x
            } else {
                -0.76 * bound_x
            };
            let to_pole_x = pole_x - x;
            let to_pole_y = -y * 0.35;
            let len = (to_pole_x * to_pole_x + to_pole_y * to_pole_y).sqrt().max(1e-4);
            let bx = to_pole_x / len * 0.65 + leader_dx * 0.35;
            let by = to_pole_y / len * 0.65 + leader_dy * 0.35;
            let bl = (bx * bx + by * by).sqrt().max(1e-4);
            (bx / bl, by / bl)
        }
        LichtenbergLayout::Cascade => {
            // Downward dielectric breakdown across height with mild horizontal spread
            let down_x = (x / bound_x.max(1e-4)) * 0.22 + leader_dx * 0.45;
            let down_y = 0.85 + 0.15 * (1.0 - (y / bound_y.max(1e-4)).abs());
            let dl = (down_x * down_x + down_y * down_y).sqrt().max(1e-4);
            (down_x / dl, down_y / dl)
        }
    }
}

/// Generates a canonical-space dielectric breakdown tree with normalized Horton–Strahler widths
/// and cumulative path distances ready for smooth growth clipping.
fn build_lichtenberg_tree(
    layout: LichtenbergLayout,
    bound_x: f32,
    bound_y: f32,
    branching: f32,
    guide: Option<&[f32]>,
    guide_strength: f32,
    seed: u32,
) -> Vec<SegNode> {
    let br = branching.clamp(0.1, 1.0);
    let target_segs = (150.0 + br * 680.0).round() as usize;
    let step_len = 0.056 - 0.014 * br;
    let fork_prob = 0.14 + 0.24 * br;
    let g_str = guide_strength.clamp(0.0, 1.0);

    let mut rng = (seed as u64).wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_041);
    let _ = xorshift64(&mut rng);

    // 48x48 electrostatic screening charge grid reduces potential around existing branches
    let mut charge = vec![0.0f32; GRID_W * GRID_H];
    let stamp_charge = |grid: &mut [f32], x: f32, y: f32, amount: f32| {
        let u = ((x + bound_x) / (2.0 * bound_x.max(1e-4))).clamp(0.0, 0.9999);
        let v = ((y + bound_y) / (2.0 * bound_y.max(1e-4))).clamp(0.0, 0.9999);
        let cx = (u * GRID_W as f32) as isize;
        let cy = (v * GRID_H as f32) as isize;
        for dy in -1isize..=1 {
            let ny = cy + dy;
            if ny < 0 || ny >= GRID_H as isize {
                continue;
            }
            for dx in -1isize..=1 {
                let nx = cx + dx;
                if nx < 0 || nx >= GRID_W as isize {
                    continue;
                }
                let w = if dx == 0 && dy == 0 { 1.0 } else { 0.42 };
                let idx = (ny as usize) * GRID_W + (nx as usize);
                grid[idx] = (grid[idx] + amount * w).min(3.5);
            }
        }
    };
    let read_charge = |grid: &[f32], x: f32, y: f32| -> f32 {
        let u = ((x + bound_x) / (2.0 * bound_x.max(1e-4))).clamp(0.0, 0.9999);
        let v = ((y + bound_y) / (2.0 * bound_y.max(1e-4))).clamp(0.0, 0.9999);
        let cx = ((u * GRID_W as f32) as usize).min(GRID_W - 1);
        let cy = ((v * GRID_H as f32) as usize).min(GRID_H - 1);
        grid[cy * GRID_W + cx]
    };

    let mut nodes: Vec<SegNode> = Vec::with_capacity(target_segs * 2);
    let mut frontier: Vec<FrontierTip> = Vec::with_capacity(256);

    // Helper to seed initial leader tips at an electrode origin
    let mut add_seed_leaders = |ox: f32, oy: f32, angles: &[f32], rng_state: &mut u64| {
        stamp_charge(&mut charge, ox, oy, 1.5);
        for &ang in angles {
            let jitter = (rand_f32(rng_state) - 0.5) * 0.24;
            let a = ang + jitter;
            let (sa, ca) = a.sin_cos();
            let nx = ox + ca * step_len;
            let ny = oy + sa * step_len;
            let idx = nodes.len();
            nodes.push(SegNode {
                x0: ox,
                y0: oy,
                x1: nx,
                y1: ny,
                parent: None,
                dist_start: 0.0,
                dist_end: step_len,
                radius_factor: 1.0,
            });
            stamp_charge(&mut charge, nx, ny, 0.9);
            frontier.push(FrontierTip {
                node_idx: idx,
                dir_x: ca,
                dir_y: sa,
                x: nx,
                y: ny,
                score: 1.0 + rand_f32(rng_state) * 0.25,
                depth: 1,
            });
        }
    };

    match layout {
        LichtenbergLayout::Radial => {
            let n_arms = if br > 0.65 { 7 } else { 5 };
            let offset = rand_f32(&mut rng) * TAU;
            let mut angles = Vec::with_capacity(n_arms);
            for i in 0..n_arms {
                angles.push(offset + (i as f32 / n_arms as f32) * TAU);
            }
            add_seed_leaders(0.0, 0.0, &angles, &mut rng);
        }
        LichtenbergLayout::Bipolar => {
            let pole_x = 0.76 * bound_x;
            let left_y = (rand_f32(&mut rng) - 0.5) * 0.14 * bound_y;
            let right_y = (rand_f32(&mut rng) - 0.5) * 0.14 * bound_y;
            let left_angles = [-0.45, -0.08, 0.32, 2.75, -2.75];
            let right_angles = [
                std::f32::consts::PI - 0.35,
                std::f32::consts::PI + 0.08,
                std::f32::consts::PI + 0.42,
                0.45,
                -0.45,
            ];
            add_seed_leaders(-pole_x, left_y, &left_angles, &mut rng);
            add_seed_leaders(pole_x, right_y, &right_angles, &mut rng);
        }
        LichtenbergLayout::Cascade => {
            let start_x = (rand_f32(&mut rng) - 0.5) * 0.32 * bound_x;
            let start_y = -0.94 * bound_y;
            let angles = [1.22, 1.57, 1.92, 0.78, 2.36];
            add_seed_leaders(start_x, start_y, &angles, &mut rng);
        }
    }

    let margin_x = bound_x * 0.985;
    let margin_y = bound_y * 0.985;

    while nodes.len() < target_segs && !frontier.is_empty() {
        // Pick highest-potential frontier candidate among up to 32 active tips
        let sample_n = frontier.len().min(32);
        let mut best_pos = frontier.len() - 1;
        let mut best_score = -1e9f32;
        let start_scan = frontier.len() - sample_n;
        for i in start_scan..frontier.len() {
            let s = frontier[i].score;
            if s > best_score {
                best_score = s;
                best_pos = i;
            }
        }
        let tip = frontier.swap_remove(best_pos);

        // Evaluate 3 candidate heading angles and pick the strongest uncharged direction
        let mut chosen = None;
        let mut best_cand_val = -1e9f32;
        let (fx, fy) = target_field_dir(
            layout,
            tip.x,
            tip.y,
            bound_x,
            bound_y,
            tip.dir_x,
            tip.dir_y,
        );

        let cur_ang = (tip.dir_y * 0.7 + fy * 0.3).atan2(tip.dir_x * 0.7 + fx * 0.3);
        for probe in 0..3 {
            let sweep = match probe {
                0 => (rand_f32(&mut rng) - 0.5) * 0.42,
                1 => 0.25 + rand_f32(&mut rng) * 0.52,
                _ => -(0.25 + rand_f32(&mut rng) * 0.52),
            };
            let cand_ang = cur_ang + sweep;
            let (sa, ca) = cand_ang.sin_cos();
            let step = step_len * (0.78 + 0.44 * rand_f32(&mut rng));
            let nx = tip.x + ca * step;
            let ny = tip.y + sa * step;
            if nx.abs() > margin_x || ny.abs() > margin_y {
                continue;
            }
            let local_charge = read_charge(&charge, nx, ny);
            let look_x = (nx + ca * step).clamp(-margin_x, margin_x);
            let look_y = (ny + sa * step).clamp(-margin_y, margin_y);
            let ahead_charge = read_charge(&charge, look_x, look_y);
            let guide_val = sample_guide(guide, nx, ny, bound_x, bound_y);
            let clearance = 1.0 / (1.0 + local_charge * 1.4 + ahead_charge * 0.9);
            let alignment = 0.65 + 0.35 * (ca * fx + sa * fy).max(-0.2);
            let val = clearance * alignment + guide_val * g_str * 1.35 + rand_f32(&mut rng) * 0.18;
            if val > best_cand_val {
                best_cand_val = val;
                chosen = Some((nx, ny, ca, sa, step, clearance, guide_val));
            }
        }

        let Some((nx, ny, ca, sa, step, clearance, guide_val)) = chosen else {
            continue;
        };

        let parent_dist = nodes[tip.node_idx].dist_end;
        let next_idx = nodes.len();
        nodes.push(SegNode {
            x0: tip.x,
            y0: tip.y,
            x1: nx,
            y1: ny,
            parent: Some(tip.node_idx),
            dist_start: parent_dist,
            dist_end: parent_dist + step,
            radius_factor: 1.0,
        });
        stamp_charge(&mut charge, nx, ny, 0.75 + 0.15 * (1.0 - br));

        // Continue forward leader if inside active dielectric bounds
        let depth_penalty = 1.0 / (1.0 + tip.depth as f32 * 0.032);
        let cont_score = clearance * (0.75 + depth_penalty * 0.5)
            + guide_val * g_str * 0.9
            + rand_f32(&mut rng) * 0.25;
        frontier.push(FrontierTip {
            node_idx: next_idx,
            dir_x: ca,
            dir_y: sa,
            x: nx,
            y: ny,
            score: cont_score,
            depth: tip.depth.saturating_add(1),
        });

        // Side fork bifurcation: spawns an angled twig into lower-charge side space
        if nodes.len() + frontier.len() < target_segs * 2
            && rand_f32(&mut rng) < fork_prob * (0.65 + 0.35 * clearance)
        {
            let side_sign = if rand_f32(&mut rng) < 0.5 { 1.0 } else { -1.0 };
            let base_ang = sa.atan2(ca);
            let fork_ang = base_ang + side_sign * (0.42 + rand_f32(&mut rng) * 0.52);
            let (fsa, fca) = fork_ang.sin_cos();
            let f_step = step_len * (0.62 + 0.30 * rand_f32(&mut rng));
            let fx_p = nx + fca * f_step;
            let fy_p = ny + fsa * f_step;
            if fx_p.abs() <= margin_x && fy_p.abs() <= margin_y {
                let f_charge = read_charge(&charge, fx_p, fy_p);
                if f_charge < 1.85 {
                    let f_idx = nodes.len();
                    nodes.push(SegNode {
                        x0: nx,
                        y0: ny,
                        x1: fx_p,
                        y1: fy_p,
                        parent: Some(next_idx),
                        dist_start: parent_dist + step,
                        dist_end: parent_dist + step + f_step,
                        radius_factor: 1.0,
                    });
                    stamp_charge(&mut charge, fx_p, fy_p, 0.6);
                    frontier.push(FrontierTip {
                        node_idx: f_idx,
                        dir_x: fca,
                        dir_y: fsa,
                        x: fx_p,
                        y: fy_p,
                        score: cont_score * 0.72 + rand_f32(&mut rng) * 0.22,
                        depth: tip.depth.saturating_add(2),
                    });
                }
            }
        }
    }

    if nodes.is_empty() {
        return nodes;
    }

    // Bottom-up subtree mass aggregation (parent index is always < child index)
    let n = nodes.len();
    let mut mass = vec![1u32; n];
    let mut root_max_mass = 1u32;
    for i in (0..n).rev() {
        if let Some(p) = nodes[i].parent {
            mass[p] = mass[p].saturating_add(mass[i]);
        }
        if mass[i] > root_max_mass {
            root_max_mass = mass[i];
        }
    }

    let mut max_dist = 1e-4f32;
    for node in &nodes {
        if node.dist_end > max_dist {
            max_dist = node.dist_end;
        }
    }
    let root_f = (root_max_mass as f32).max(1.0);
    for (i, node) in nodes.iter_mut().enumerate() {
        node.dist_start /= max_dist;
        node.dist_end /= max_dist;
        node.radius_factor = (mass[i] as f32 / root_f).powf(0.36).clamp(0.18, 1.0);
    }

    // One-pass jagged electrical midpoint subdivision for authentic lightning zigzags
    let mut final_segs = Vec::with_capacity(nodes.len() * 2);
    for (i, node) in nodes.iter().enumerate() {
        let dx = node.x1 - node.x0;
        let dy = node.y1 - node.y0;
        let len = (dx * dx + dy * dy).sqrt();
        if len > 0.014 {
            let nx = -dy / len;
            let ny = dx / len;
            let jitter = (fbm_2d(node.x0 * 9.0 + i as f32 * 0.37, node.y0 * 9.0, seed.wrapping_add(71)) - 0.5)
                * len
                * (0.48 + 0.35 * (1.0 - node.radius_factor));
            let mx = 0.5 * (node.x0 + node.x1) + nx * jitter;
            let my = 0.5 * (node.y0 + node.y1) + ny * jitter;
            let mid_d = 0.5 * (node.dist_start + node.dist_end);
            final_segs.push(SegNode {
                x0: node.x0,
                y0: node.y0,
                x1: mx,
                y1: my,
                parent: None,
                dist_start: node.dist_start,
                dist_end: mid_d,
                radius_factor: node.radius_factor,
            });
            final_segs.push(SegNode {
                x0: mx,
                y0: my,
                x1: node.x1,
                y1: node.y1,
                parent: None,
                dist_start: mid_d,
                dist_end: node.dist_end,
                radius_factor: node.radius_factor,
            });
        } else {
            final_segs.push(*node);
        }
    }

    final_segs
}

/// Builds active `growth`-clipped segments and packs them into a CSR `48x48` spatial grid.
struct RasterGrid {
    segs: Vec<SegNode>,
    cell_offsets: Vec<u32>,
    cell_indices: Vec<u16>,
    bound_x: f32,
    bound_y: f32,
    pad_norm: f32,
}

fn build_raster_grid(
    all_segs: Vec<SegNode>,
    growth: f32,
    bound_x: f32,
    bound_y: f32,
    pad_norm: f32,
) -> RasterGrid {
    let g = growth.clamp(0.05, 1.0);
    let mut segs = Vec::with_capacity(all_segs.len());
    for mut s in all_segs {
        if s.dist_start >= g {
            continue;
        }
        if s.dist_end > g {
            let span = (s.dist_end - s.dist_start).max(1e-5);
            let frac = ((g - s.dist_start) / span).clamp(0.0, 1.0);
            s.x1 = s.x0 + (s.x1 - s.x0) * frac;
            s.y1 = s.y0 + (s.y1 - s.y0) * frac;
            s.dist_end = g;
        }
        segs.push(s);
    }

    let n_cells = GRID_W * GRID_H;
    let mut counts = vec![0u32; n_cells];
    let inv_w = GRID_W as f32 / (2.0 * bound_x.max(1e-4));
    let inv_h = GRID_H as f32 / (2.0 * bound_y.max(1e-4));

    let seg_bounds: Vec<(usize, usize, usize, usize)> = segs
        .iter()
        .map(|s| {
            let min_x = s.x0.min(s.x1) - pad_norm;
            let max_x = s.x0.max(s.x1) + pad_norm;
            let min_y = s.y0.min(s.y1) - pad_norm;
            let max_y = s.y0.max(s.y1) + pad_norm;
            let gx0 = (((min_x + bound_x) * inv_w).floor() as isize).clamp(0, GRID_W as isize - 1) as usize;
            let gx1 = (((max_x + bound_x) * inv_w).floor() as isize).clamp(0, GRID_W as isize - 1) as usize;
            let gy0 = (((min_y + bound_y) * inv_h).floor() as isize).clamp(0, GRID_H as isize - 1) as usize;
            let gy1 = (((max_y + bound_y) * inv_h).floor() as isize).clamp(0, GRID_H as isize - 1) as usize;
            for gy in gy0..=gy1 {
                for gx in gx0..=gx1 {
                    counts[gy * GRID_W + gx] += 1;
                }
            }
            (gx0, gx1, gy0, gy1)
        })
        .collect();

    let mut cell_offsets = vec![0u32; n_cells + 1];
    for i in 0..n_cells {
        cell_offsets[i + 1] = cell_offsets[i] + counts[i];
    }
    let total_entries = cell_offsets[n_cells] as usize;
    let mut cell_indices = vec![0u16; total_entries];
    let mut cursor = cell_offsets[..n_cells].to_vec();

    for (seg_i, &(gx0, gx1, gy0, gy1)) in seg_bounds.iter().enumerate() {
        let idx16 = seg_i as u16;
        for gy in gy0..=gy1 {
            for gx in gx0..=gx1 {
                let cell = gy * GRID_W + gx;
                let pos = cursor[cell] as usize;
                cell_indices[pos] = idx16;
                cursor[cell] += 1;
            }
        }
    }

    RasterGrid {
        segs,
        cell_offsets,
        cell_indices,
        bound_x,
        bound_y,
        pad_norm,
    }
}

#[inline]
fn eval_pixel_field(
    grid: &RasterGrid,
    px: f32,
    py: f32,
    core_norm: f32,
    halo_norm: f32,
    phase: f32,
) -> (f32, f32) {
    let gx = ((((px + grid.bound_x) / (2.0 * grid.bound_x.max(1e-4))) * GRID_W as f32) as isize)
        .clamp(0, GRID_W as isize - 1) as usize;
    let gy = ((((py + grid.bound_y) / (2.0 * grid.bound_y.max(1e-4))) * GRID_H as f32) as isize)
        .clamp(0, GRID_H as isize - 1) as usize;
    let cell = gy * GRID_W + gx;
    let start = grid.cell_offsets[cell] as usize;
    let end = grid.cell_offsets[cell + 1] as usize;
    if start == end {
        return (0.0, 0.0);
    }

    let mut min_core_u = 1e6f32;
    let mut best_pulse = 1.0f32;
    let mut halo_acc = 0.0f32;

    for &seg_i in &grid.cell_indices[start..end] {
        let s = &grid.segs[seg_i as usize];
        let abx = s.x1 - s.x0;
        let aby = s.y1 - s.y0;
        let apx = px - s.x0;
        let apy = py - s.y0;
        let ab_len2 = abx * abx + aby * aby;
        let proj = if ab_len2 > 1e-10 {
            ((apx * abx + apy * aby) / ab_len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let cx = s.x0 + abx * proj;
        let cy = s.y0 + aby * proj;
        let dx = px - cx;
        let dy = py - cy;
        let dist = (dx * dx + dy * dy).sqrt();

        let seg_r = core_norm * s.radius_factor;
        let core_u = dist / seg_r.max(1e-5);
        let seg_arc = s.dist_start + (s.dist_end - s.dist_start) * proj;
        let pulse = 0.72 + 0.28 * (seg_arc * 10.0 - phase).sin();

        if core_u < min_core_u {
            min_core_u = core_u;
            best_pulse = pulse;
        }
        if halo_norm > 1e-5 && dist < grid.pad_norm {
            let hw = halo_norm * (0.42 + 0.58 * s.radius_factor);
            let window = 1.0 - smoothstep(grid.pad_norm * 0.45, grid.pad_norm, dist);
            let h_val =
                (1.0 / (1.0 + (dist / hw).powi(2))) * window * s.radius_factor.sqrt() * pulse;
            halo_acc = halo_acc.max(h_val);
        }
    }

    let core = (1.0 - smoothstep(0.65, 1.38, min_core_u)) * best_pulse.max(0.65);
    (core.clamp(0.0, 1.0), halo_acc.clamp(0.0, 1.0))
}

/// Standalone procedural Lichtenberg Generator rendered directly onto the generator canvas.
pub fn render_lichtenberg_generator(
    w: usize,
    h: usize,
    cfg: &GeneratorConfig,
    t: f32,
) -> Vec<u8> {
    let wf = w.max(1) as f32;
    let hf = h.max(1) as f32;
    let min_d = wf.min(hf).max(1.0);
    let scale = cfg.scale.clamp(0.25, 3.0);
    let branching = (0.20 + 0.80 * cfg.distortion.clamp(0.0, 1.0)).clamp(0.1, 1.0);
    let phase = t * cfg.speed.clamp(0.0, 4.0);
    let (sin_a, cos_a) = cfg.angle.to_radians().sin_cos();

    // Rotate frame corners to size normalized solver bounds safely at any generator angle
    let hx = wf / min_d;
    let hy = hf / min_d;
    let bound_x = ((hx * cos_a.abs() + hy * sin_a.abs()) / scale).max(0.5);
    let bound_y = ((hx * sin_a.abs() + hy * cos_a.abs()) / scale).max(0.5);

    let s_gen = (w.max(h) as f32 / 960.0).max(0.25);
    let core_norm = ((1.8 * s_gen) / (0.5 * min_d * scale)).max(0.8 / (0.5 * min_d * scale));
    let halo_norm = ((16.0 * s_gen) / (0.5 * min_d * scale)).max(core_norm * 4.0);

    let segs = build_lichtenberg_tree(
        cfg.lichtenberg_layout,
        bound_x,
        bound_y,
        branching,
        None,
        0.0,
        cfg.seed,
    );
    let grid = build_raster_grid(segs, 1.0, bound_x, bound_y, halo_norm * 3.4);

    let bg = [
        cfg.bg_color[0] as f32 / 255.0,
        cfg.bg_color[1] as f32 / 255.0,
        cfg.bg_color[2] as f32 / 255.0,
    ];
    let cb = [
        cfg.color_b[0] as f32 / 255.0,
        cfg.color_b[1] as f32 / 255.0,
        cfg.color_b[2] as f32 / 255.0,
    ];
    let ca = [
        cfg.color_a[0] as f32 / 255.0,
        cfg.color_a[1] as f32 / 255.0,
        cfg.color_a[2] as f32 / 255.0,
    ];

    let mut out = vec![0u8; w * h * 4];
    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let sy = (2.0 * y as f32 - hf) / min_d;
            for x in 0..w {
                let sx = (2.0 * x as f32 - wf) / min_d;
                let px = (sx * cos_a - sy * sin_a) / scale;
                let py = (sx * sin_a + sy * cos_a) / scale;
                let (core, halo) = eval_pixel_field(&grid, px, py, core_norm, halo_norm, phase);

                let halo_mix = halo.powf(0.85);
                let mut col = lerp3(bg, cb, halo_mix);
                col = lerp3(col, ca, core);

                let di = x * 4;
                row[di] = to_u8(col[0]);
                row[di + 1] = to_u8(col[1]);
                row[di + 2] = to_u8(col[2]);
                row[di + 3] = 255;
            }
        });

    out
}

/// Image-guided Lichtenberg Dielectric Discharge Post-FX (`PlasmaArc`, `WoodBurn`, `InkCrack`).
#[allow(clippy::too_many_arguments)]
pub fn apply_lichtenberg_fx(
    frame: &mut ImageFrame,
    frame_index: u32,
    total_frames: u32,
    style: LichtenbergStyle,
    layout: LichtenbergLayout,
    branching: f32,
    thickness: f32,
    growth: f32,
    image_guide: f32,
    glow: f32,
    speed: f32,
    color: Option<[u8; 3]>,
    seed: u32,
    spatial_scale: f32,
) {
    let g_amt = growth.clamp(0.05, 1.0);
    let w = frame.width as usize;
    let h = frame.height as usize;
    let wf = w.max(1) as f32;
    let hf = h.max(1) as f32;
    let min_d = wf.min(hf).max(1.0);
    let bound_x = wf / min_d;
    let bound_y = hf / min_d;

    let total = total_frames.max(1);
    let u_lin = (frame_index % total) as f32 / total as f32;
    let phase = u_lin * TAU * speed.clamp(0.0, 4.0);

    let s = spatial_scale.max(0.05);
    let base_px = thickness.clamp(0.5, 6.0) * 0.9 * s;
    let core_norm = (base_px / (0.5 * min_d)).max(0.75 / (0.5 * min_d));
    let glow_amt = glow.clamp(0.0, 1.5);
    let halo_px = (5.0 + 18.0 * glow_amt) * s;
    let halo_norm = if style == LichtenbergStyle::InkCrack || glow_amt <= 1e-4 {
        core_norm * 1.35
    } else {
        (halo_px / (0.5 * min_d)).max(core_norm * 2.0)
    };

    let guide_str = image_guide.clamp(0.0, 1.0);
    let guide_grid = if guide_str > 0.01 {
        Some(build_image_guidance_grid(frame))
    } else {
        None
    };

    let segs = build_lichtenberg_tree(
        layout,
        bound_x,
        bound_y,
        branching,
        guide_grid.as_deref(),
        guide_str,
        seed,
    );
    let pad_norm = if style == LichtenbergStyle::InkCrack {
        (halo_norm * 3.0).max(core_norm * 2.8)
    } else {
        (halo_norm * 3.4).max(core_norm * 3.0)
    };
    let grid = build_raster_grid(segs, g_amt, bound_x, bound_y, pad_norm);

    let src = frame.rgba.clone();
    let custom_rgb = color.map(|c| [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0]);

    frame
        .rgba
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let py = (2.0 * y as f32 - hf) / min_d;
            let row_off = y * w * 4;
            for x in 0..w {
                let px = (2.0 * x as f32 - wf) / min_d;
                let (core, halo) = eval_pixel_field(&grid, px, py, core_norm, halo_norm, phase);
                if core <= 1e-4 && halo <= 1e-4 {
                    continue;
                }

                let i = x * 4;
                let si = row_off + i;
                let r0 = src[si] as f32 / 255.0;
                let g0 = src[si + 1] as f32 / 255.0;
                let b0 = src[si + 2] as f32 / 255.0;

                let (out_r, out_g, out_b) = match style {
                    LichtenbergStyle::PlasmaArc => {
                        let corona_c = custom_rgb.unwrap_or([0.38, 0.52, 1.0]);
                        let core_c = lerp3(corona_c, [0.98, 0.99, 1.0], 0.78);
                        let glow_w = (halo * (0.45 + 0.55 * glow_amt.min(1.2))).clamp(0.0, 1.0);
                        // Screen-blend electric corona halo without washing out black background
                        let sr = 1.0 - (1.0 - r0) * (1.0 - corona_c[0] * glow_w);
                        let sg = 1.0 - (1.0 - g0) * (1.0 - corona_c[1] * glow_w);
                        let sb = 1.0 - (1.0 - b0) * (1.0 - corona_c[2] * glow_w);
                        let out = lerp3([sr, sg, sb], core_c, core);
                        (out[0], out[1], out[2])
                    }
                    LichtenbergStyle::WoodBurn => {
                        let scorch_tint = custom_rgb.unwrap_or([0.52, 0.24, 0.08]);
                        let char_core = [0.055, 0.035, 0.025];
                        let scorch_w = (halo * (0.42 + 0.45 * glow_amt.min(1.2))).clamp(0.0, 0.92);
                        // Darken & warm-tint along resin scorch zone, then etch deep carbonized trench
                        let burned_r = r0 * (1.0 - scorch_w * (1.0 - scorch_tint[0]));
                        let burned_g = g0 * (1.0 - scorch_w * (1.0 - scorch_tint[1]));
                        let burned_b = b0 * (1.0 - scorch_w * (1.0 - scorch_tint[2]));
                        let out = lerp3([burned_r, burned_g, burned_b], char_core, core * 0.96);
                        (out[0], out[1], out[2])
                    }
                    LichtenbergStyle::InkCrack => {
                        let ink_c = custom_rgb.unwrap_or([0.05, 0.05, 0.07]);
                        let w_ink = (core.max(halo * 0.22)).clamp(0.0, 1.0);
                        let out = lerp3([r0, g0, b0], ink_c, w_ink);
                        (out[0], out[1], out[2])
                    }
                };

                row[i] = to_u8(out_r);
                row[i + 1] = to_u8(out_g);
                row[i + 2] = to_u8(out_b);
            }
        });
}
