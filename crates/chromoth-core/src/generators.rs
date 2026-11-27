use rayon::prelude::*;

use crate::types::{GeneratorConfig, GeneratorKind, ImageFrame, KineticTypeLayout};

/// Synthesizes a full-resolution procedural or kinetic typography canvas frame
/// seamlessly looping over `total_frames` with zero external font dependencies.
pub fn render_generator_frame(
    width: u32,
    height: u32,
    cfg: &GeneratorConfig,
    frame_index: u32,
    total_frames: u32,
) -> ImageFrame {
    let w = width.max(64) as usize;
    let h = height.max(64) as usize;
    let total = total_frames.max(1) as f32;
    let t = ((frame_index % total_frames.max(1)) as f32 / total) * std::f32::consts::TAU;

    let rgba = match cfg.kind {
        GeneratorKind::KineticType => render_kinetic_type(w, h, cfg, t),
        GeneratorKind::MeshGradient => render_mesh_gradient(w, h, cfg, t),
        GeneratorKind::SimplexNoise => render_simplex_noise(w, h, cfg, t),
        GeneratorKind::OpticalMoire => render_optical_moire(w, h, cfg, t),
    };

    ImageFrame {
        width: w as u32,
        height: h as u32,
        rgba,
    }
}

#[inline]
fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[inline]
fn rgb_f(c: [u8; 3]) -> [f32; 3] {
    [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0]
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

#[inline]
fn hash_2d(ix: i32, iy: i32, seed: u32) -> f32 {
    let mut n = (ix.wrapping_mul(374_761_393) as u32)
        ^ (iy.wrapping_mul(668_265_263) as u32)
        ^ seed.wrapping_mul(2_147_483_647);
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    n ^= n >> 16;
    (n & 0xFFFF) as f32 / 65535.0
}

#[inline]
fn value_noise(x: f32, y: f32, seed: u32) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let a = hash_2d(ix, iy, seed);
    let b = hash_2d(ix + 1, iy, seed);
    let c = hash_2d(ix, iy + 1, seed);
    let d = hash_2d(ix + 1, iy + 1, seed);
    let top = a + (b - a) * ux;
    let bot = c + (d - c) * ux;
    top + (bot - top) * uy
}

#[inline]
fn fbm(mut x: f32, mut y: f32, seed: u32) -> f32 {
    let mut sum = 0.0f32;
    let mut amp = 0.52f32;
    for oct in 0..4u32 {
        sum += value_noise(x, y, seed.wrapping_add(oct * 31)) * amp;
        x = x * 2.04 + 13.7;
        y = y * 2.04 - 9.2;
        amp *= 0.5;
    }
    sum
}

/// Resolution-independent geometric bold grotesque SDF glyph evaluator in local box `[-0.5..0.5, -0.5..0.5]`.
/// Returns signed distance (negative = inside stroke).
#[inline]
fn sd_seg(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let h = ((pax * bax + pay * bay) / (bax * bax + bay * bay).max(1e-6)).clamp(0.0, 1.0);
    let dx = pax - bax * h;
    let dy = pay - bay * h;
    (dx * dx + dy * dy).sqrt()
}

#[inline]
fn sd_box_outline(px: f32, py: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = px.abs() - hx + r;
    let qy = py.abs() - hy + r;
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let inside = qx.max(qy).min(0.0);
    (outside + inside - r).abs()
}

/// Evaluates distance to the centerline of bold geometric display character `ch` in `[-0.5..0.5]^2`.
fn glyph_center_dist(ch: char, x: f32, y: f32) -> f32 {
    let c = ch.to_ascii_uppercase();
    let mut d = 10.0f32;
    let mut box_d = 10.0f32;
    let mut add = |ax: f32, ay: f32, bx: f32, by: f32| {
        d = d.min(sd_seg(x, y, ax, ay, bx, by));
    };

    const L: f32 = -0.34;
    const R: f32 = 0.34;
    const T: f32 = -0.42;
    const B: f32 = 0.42;
    const M: f32 = 0.0;

    match c {
        'A' => {
            add(L, B, 0.0, T);
            add(0.0, T, R, B);
            add(-0.20, 0.14, 0.20, 0.14);
        }
        'B' => {
            add(L, T, L, B);
            add(L, T, 0.18, T);
            add(0.18, T, R, -0.26);
            add(R, -0.26, 0.18, -0.02);
            add(L, -0.02, 0.20, -0.02);
            add(0.20, -0.02, R, 0.20);
            add(R, 0.20, 0.18, B);
            add(L, B, 0.18, B);
        }
        'C' => {
            let rd = sd_box_outline(x, y, 0.34, 0.42, 0.20);
            if x > 0.16 && y.abs() < 0.20 {
                add(0.22, -0.22, R, -0.22);
                add(0.22, 0.22, R, 0.22);
            } else {
                box_d = box_d.min(rd);
            }
        }
        'D' => {
            add(L, T, L, B);
            add(L, T, 0.12, T);
            add(0.12, T, R, -0.18);
            add(R, -0.18, R, 0.18);
            add(R, 0.18, 0.12, B);
            add(L, B, 0.12, B);
        }
        'E' => {
            add(L, T, L, B);
            add(L, T, R, T);
            add(L, M, 0.22, M);
            add(L, B, R, B);
        }
        'F' => {
            add(L, T, L, B);
            add(L, T, R, T);
            add(L, M, 0.22, M);
        }
        'G' => {
            let rd = sd_box_outline(x, y, 0.34, 0.42, 0.20);
            if !(x > 0.16 && y < 0.04 && y > -0.20) {
                box_d = box_d.min(rd);
            }
            add(0.04, 0.05, R, 0.05);
            add(R, 0.05, R, 0.32);
        }
        'H' => {
            add(L, T, L, B);
            add(R, T, R, B);
            add(L, M, R, M);
        }
        'I' => {
            add(0.0, T, 0.0, B);
            add(-0.20, T, 0.20, T);
            add(-0.20, B, 0.20, B);
        }
        'J' => {
            add(0.22, T, 0.22, 0.22);
            add(0.22, 0.22, 0.04, B);
            add(0.04, B, -0.18, B);
            add(-0.18, B, L, 0.24);
            add(-0.10, T, R, T);
        }
        'K' => {
            add(L, T, L, B);
            add(R, T, L + 0.04, 0.04);
            add(-0.08, -0.05, R, B);
        }
        'L' => {
            add(L, T, L, B);
            add(L, B, R, B);
        }
        'M' => {
            add(L, B, L, T);
            add(L, T, 0.0, 0.12);
            add(0.0, 0.12, R, T);
            add(R, T, R, B);
        }
        'N' => {
            add(L, B, L, T);
            add(L, T, R, B);
            add(R, B, R, T);
        }
        'O' | '0' => {
            box_d = box_d.min(sd_box_outline(x, y, 0.34, 0.42, 0.22));
            if c == '0' {
                add(-0.18, 0.20, 0.18, -0.20);
            }
        }
        'P' => {
            add(L, T, L, B);
            add(L, T, 0.18, T);
            add(0.18, T, R, -0.24);
            add(R, -0.24, 0.18, 0.02);
            add(L, 0.02, 0.18, 0.02);
        }
        'Q' => {
            box_d = box_d.min(sd_box_outline(x, y, 0.34, 0.42, 0.22));
            add(0.08, 0.16, 0.38, 0.46);
        }
        'R' => {
            add(L, T, L, B);
            add(L, T, 0.18, T);
            add(0.18, T, R, -0.24);
            add(R, -0.24, 0.18, 0.02);
            add(L, 0.02, 0.18, 0.02);
            add(0.06, 0.02, R, B);
        }
        'S' => {
            add(R, -0.26, 0.18, T);
            add(0.18, T, -0.18, T);
            add(-0.18, T, L, -0.24);
            add(L, -0.24, -0.16, -0.02);
            add(-0.16, -0.02, 0.18, 0.04);
            add(0.18, 0.04, R, 0.24);
            add(R, 0.24, 0.18, B);
            add(0.18, B, -0.18, B);
            add(-0.18, B, L, 0.26);
        }
        'T' => {
            add(L - 0.04, T, R + 0.04, T);
            add(0.0, T, 0.0, B);
        }
        'U' => {
            add(L, T, L, 0.22);
            add(L, 0.22, -0.14, B);
            add(-0.14, B, 0.14, B);
            add(0.14, B, R, 0.22);
            add(R, 0.22, R, T);
        }
        'V' => {
            add(L, T, 0.0, B);
            add(0.0, B, R, T);
        }
        'W' => {
            add(L - 0.02, T, -0.18, B);
            add(-0.18, B, 0.0, 0.0);
            add(0.0, 0.0, 0.18, B);
            add(0.18, B, R + 0.02, T);
        }
        'X' => {
            add(L, T, R, B);
            add(R, T, L, B);
        }
        'Y' => {
            add(L, T, 0.0, 0.02);
            add(R, T, 0.0, 0.02);
            add(0.0, 0.02, 0.0, B);
        }
        'Z' => {
            add(L, T, R, T);
            add(R, T, L, B);
            add(L, B, R, B);
        }
        '1' => {
            add(0.04, T, 0.04, B);
            add(-0.18, -0.22, 0.04, T);
            add(-0.20, B, 0.24, B);
        }
        '2' => {
            add(L, -0.22, -0.14, T);
            add(-0.14, T, 0.18, T);
            add(0.18, T, R, -0.20);
            add(R, -0.20, L, B);
            add(L, B, R, B);
        }
        '3' => {
            add(L, -0.28, -0.12, T);
            add(-0.12, T, 0.18, T);
            add(0.18, T, R, -0.22);
            add(R, -0.22, 0.16, -0.02);
            add(-0.08, -0.02, 0.16, -0.02);
            add(0.16, -0.02, R, 0.22);
            add(R, 0.22, 0.16, B);
            add(0.16, B, -0.16, B);
            add(-0.16, B, L, 0.26);
        }
        '4' => {
            add(0.18, T, 0.18, B);
            add(0.18, T, L, 0.14);
            add(L, 0.14, R + 0.04, 0.14);
        }
        '5' => {
            add(R, T, L, T);
            add(L, T, L, -0.04);
            add(L, -0.04, 0.18, -0.04);
            add(0.18, -0.04, R, 0.18);
            add(R, 0.18, 0.16, B);
            add(0.16, B, -0.18, B);
            add(-0.18, B, L, 0.28);
        }
        '6' => {
            add(0.24, -0.32, 0.0, T);
            add(0.0, T, L, -0.12);
            add(L, -0.12, L, 0.24);
            add(L, 0.24, -0.12, B);
            add(-0.12, B, 0.18, B);
            add(0.18, B, R, 0.22);
            add(R, 0.22, 0.18, 0.0);
            add(0.18, 0.0, L, 0.0);
        }
        '7' => {
            add(L, T, R, T);
            add(R, T, -0.08, B);
        }
        '8' => {
            box_d = box_d.min(sd_box_outline(x, y + 0.21, 0.30, 0.21, 0.14));
            box_d = box_d.min(sd_box_outline(x, y - 0.21, 0.34, 0.21, 0.14));
        }
        '9' => {
            add(L, 0.32, 0.0, B);
            add(0.0, B, R, 0.12);
            add(R, 0.12, R, -0.24);
            add(R, -0.24, 0.12, T);
            add(0.12, T, -0.18, T);
            add(-0.18, T, L, -0.22);
            add(L, -0.22, -0.18, 0.0);
            add(-0.18, 0.0, R, 0.0);
        }
        '-' => add(-0.24, 0.0, 0.24, 0.0),
        '/' => add(-0.24, B, 0.24, T),
        ':' => {
            add(0.0, -0.18, 0.0, -0.14);
            add(0.0, 0.18, 0.0, 0.22);
        }
        '.' => add(0.0, 0.34, 0.0, 0.38),
        '!' => {
            add(0.0, T, 0.0, 0.14);
            add(0.0, 0.36, 0.0, 0.40);
        }
        '+' => {
            add(-0.26, 0.0, 0.26, 0.0);
            add(0.0, -0.26, 0.0, 0.26);
        }
        '*' => {
            add(-0.24, -0.20, 0.24, 0.20);
            add(0.24, -0.20, -0.24, 0.20);
            add(0.0, -0.28, 0.0, 0.28);
        }
        _ => {}
    }
    drop(add);
    d.min(box_d)
}

/// Evaluates anti-aliased SDF coverage (`0.0..=1.0`) for a text string centered at `(0, 0)`
/// in normalized coordinates where each glyph occupies `1.0 × 1.0` units.
#[inline]
fn sample_text_line(chars: &[char], x: f32, y: f32, stroke: f32, aa: f32) -> f32 {
    if chars.is_empty() || y.abs() > 0.62 {
        return 0.0;
    }
    let advance = 0.96f32;
    let total_w = chars.len() as f32 * advance;
    let shifted = x + total_w * 0.5;
    if shifted < -0.2 || shifted > total_w + 0.2 {
        return 0.0;
    }
    let idx = (shifted / advance).floor() as isize;
    if idx < 0 || idx as usize >= chars.len() {
        return 0.0;
    }
    let ch = chars[idx as usize];
    if ch == ' ' {
        return 0.0;
    }
    let lx = shifted - (idx as f32 + 0.5) * advance;
    let dist = glyph_center_dist(ch, lx, y) - stroke;
    ((aa - dist) / (2.0 * aa).max(1e-4)).clamp(0.0, 1.0)
}

/// 1. Kinetic Typography Canvas (Wave, Ribbon/Cylinder, Repeat Grid, Swiss Poster).
fn render_kinetic_type(w: usize, h: usize, cfg: &GeneratorConfig, t: f32) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let text_str = if cfg.text.trim().is_empty() {
        "CHROMOTH"
    } else {
        cfg.text.trim()
    };
    let main_chars: Vec<char> = text_str.chars().take(24).collect();
    let sub_chars: Vec<char> = cfg.subtext.trim().chars().take(32).collect();

    let col_a = rgb_f(cfg.color_a);
    let col_b = rgb_f(cfg.color_b);
    let bg = rgb_f(cfg.bg_color);
    let scale = cfg.scale.clamp(0.25, 3.0);
    let speed = cfg.speed.clamp(0.0, 4.0);
    let dist_amt = cfg.distortion.clamp(0.0, 1.0);
    let phase = t * speed;
    let angle_rad = cfg.angle.to_radians();
    let (sin_a, cos_a) = angle_rad.sin_cos();

    let wf = w as f32;
    let hf = h as f32;
    let min_d = wf.min(hf);
    let n_chars = main_chars.len().max(1) as f32;

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let yn = (y as f32 / hf) * 2.0 - 1.0;
            for x in 0..w {
                let xn = (x as f32 / wf) * 2.0 - 1.0;
                // Aspect-corrected centered coordinates
                let ax = xn * (wf / min_d);
                let ay = yn * (hf / min_d);

                let rgb = match cfg.layout {
                    KineticTypeLayout::Wave => {
                        let rx = ax * cos_a - ay * sin_a;
                        let ry = ax * sin_a + ay * cos_a;
                        let rows = 5;
                        let row_pitch = 0.34 / scale.sqrt();
                        let glyph_sz = (1.65 / (n_chars * 0.96).max(3.5)) * scale;
                        let mut col = bg;

                        for r in 0..rows {
                            let ri = r as f32 - (rows as f32 - 1.0) * 0.5;
                            let wave = (rx * (2.6 + dist_amt * 2.4) + phase + ri * 0.85).sin()
                                * (0.04 + dist_amt * 0.14);
                            let drift = ((phase / std::f32::consts::TAU) * if r % 2 == 0 { 1.0 } else { -1.0 })
                                * (n_chars * 0.96)
                                * 0.5;
                            let ty = (ry - ri * row_pitch - wave) / glyph_sz;
                            if ty.abs() < 0.7 {
                                let period = (n_chars + 1.5) * 0.96;
                                let tx_raw = rx / glyph_sz + drift;
                                let tx = (tx_raw + period * 0.5).rem_euclid(period) - period * 0.5;
                                let cov = sample_text_line(&main_chars, tx, ty, 0.095, 0.025);
                                if cov > 0.005 {
                                    let mix_t = (r as f32 / (rows - 1).max(1) as f32
                                        + 0.25 * (rx * 1.5 + phase).sin())
                                    .clamp(0.0, 1.0);
                                    let fg = lerp3(col_a, col_b, mix_t);
                                    col = lerp3(col, fg, cov);
                                }
                            }
                        }
                        col
                    }
                    KineticTypeLayout::Ribbon => {
                        // 3D-shaded rotating cylinder / kinetic type ribbon
                        let rx = ax * cos_a - ay * sin_a;
                        let ry = ax * sin_a + ay * cos_a;
                        let cyl_r = 0.72 * scale.clamp(0.6, 1.4);
                        let mut col = bg;

                        if ry.abs() < cyl_r {
                            let sin_phi = (ry / cyl_r).clamp(-0.999, 0.999);
                            let phi = sin_phi.asin(); // -PI/2 .. PI/2
                            let cos_phi = phi.cos().max(0.06); // foreshortening & cylindrical shading
                            let band_v = phi * (2.2 + dist_amt * 1.8) + phase;
                            let band_idx = band_v.floor();
                            let local_y = ((band_v - band_idx) - 0.5) * 1.35;

                            let glyph_sz = (1.55 / (n_chars * 0.96).max(3.5)) * scale;
                            let scroll = (phase / std::f32::consts::TAU)
                                * (n_chars + 1.5)
                                * 0.96
                                * if (band_idx as i32) & 1 == 0 { 1.0 } else { -1.0 };
                            let period = (n_chars + 1.5) * 0.96;
                            let tx = ((rx / glyph_sz) + scroll + period * 0.5).rem_euclid(period)
                                - period * 0.5;

                            let cov = sample_text_line(&main_chars, tx, local_y, 0.10, 0.03);
                            if cov > 0.005 {
                                let shade = 0.16 + 0.84 * cos_phi.powf(0.85);
                                let base_fg = if (band_idx as i32) & 1 == 0 { col_a } else { col_b };
                                let lit = [
                                    base_fg[0] * shade,
                                    base_fg[1] * shade,
                                    base_fg[2] * shade,
                                ];
                                col = lerp3(col, lit, cov);
                            }
                        }
                        col
                    }
                    KineticTypeLayout::RepeatGrid => {
                        // Brutalist perspective / echo repeat stack
                        let cols_rep = 2.0f32;
                        let rows_rep = 7.0f32;
                        let cell_w = (2.0 / cols_rep) / scale.clamp(0.5, 2.0);
                        let cell_h = (2.0 / rows_rep) / scale.clamp(0.5, 2.0);
                        let shift_x = ((ay * 1.8 + phase).sin() * dist_amt * 0.25)
                            + (phase / std::f32::consts::TAU) * cell_w;
                        let gx = ((ax + shift_x) / cell_w).rem_euclid(1.0) - 0.5;
                        let row_i = ((ay + 1.0) / cell_h).floor() as i32;
                        let gy = ((ay + 1.0) / cell_h).rem_euclid(1.0) - 0.5;

                        let glyph_sz = (cell_w * 0.92 / (n_chars * 0.96).max(3.0)).min(cell_h * 0.78);
                        let tx = (gx * cell_w) / glyph_sz;
                        let ty = (gy * cell_h) / glyph_sz;
                        let cov = sample_text_line(&main_chars, tx, ty, 0.095, 0.025);
                        let pulse = 0.5 + 0.5 * (row_i as f32 * 0.9 - phase).sin();
                        let fg = lerp3(col_a, col_b, pulse);
                        lerp3(bg, fg, cov)
                    }
                    KineticTypeLayout::SwissPoster => {
                        // International Typographic Style poster: bold headline + geometric orb + rules + subtext
                        let mut col = bg;

                        // Subtle animated geometric Swiss orb in upper-center
                        let orb_x = (phase.cos() * 0.08 * dist_amt) + 0.0;
                        let orb_y = -0.06 + (phase.sin() * 0.05 * dist_amt);
                        let orb_r = 0.44 * scale.clamp(0.6, 1.3);
                        let d_orb = ((ax - orb_x).powi(2) + (ay - orb_y).powi(2)).sqrt();
                        if d_orb <= orb_r {
                            // 3D shaded orb
                            let nx = (ax - orb_x) / orb_r;
                            let ny = (ay - orb_y) / orb_r;
                            let nz = (1.0 - nx * nx - ny * ny).max(0.0).sqrt();
                            let lit = (nx * -0.45 + ny * -0.5 + nz * 0.74).max(0.0);
                            let orb_c = lerp3(bg, col_b, 0.22 + 0.78 * lit.powf(0.8));
                            let edge_aa = ((orb_r - d_orb) * 80.0).clamp(0.0, 1.0);
                            col = lerp3(col, orb_c, edge_aa);
                        }

                        // Crisp Swiss hairline horizontal dividers
                        if (ay - 0.56).abs() < 0.005 || (ay + 0.58).abs() < 0.005 {
                            col = lerp3(col, col_a, 0.75);
                        }

                        // Primary display headline centered across the orb
                        let main_sz = (1.72 / (n_chars * 0.96).max(3.5)) * scale;
                        let wave_y = (ax * 3.2 + phase).sin() * 0.03 * dist_amt;
                        let cov_main = sample_text_line(
                            &main_chars,
                            ax / main_sz,
                            (ay - wave_y) / main_sz,
                            0.105,
                            0.02,
                        );
                        if cov_main > 0.005 {
                            col = lerp3(col, col_a, cov_main);
                        }

                        // Secondary caption strip near bottom
                        if !sub_chars.is_empty() {
                            let sub_sz = (1.45 / (sub_chars.len() as f32 * 0.96).max(8.0))
                                .min(0.11)
                                * scale.clamp(0.7, 1.3);
                            let cov_sub = sample_text_line(
                                &sub_chars,
                                ax / sub_sz,
                                (ay - 0.74) / sub_sz,
                                0.09,
                                0.03,
                            );
                            if cov_sub > 0.005 {
                                col = lerp3(col, col_b, cov_sub);
                            }
                        }
                        col
                    }
                };

                let di = x * 4;
                row[di] = to_u8(rgb[0]);
                row[di + 1] = to_u8(rgb[1]);
                row[di + 2] = to_u8(rgb[2]);
                row[di + 3] = 255;
            }
        });

    out
}

/// 2. Animated Multi-Stop Silk Mesh Gradient.
fn render_mesh_gradient(w: usize, h: usize, cfg: &GeneratorConfig, t: f32) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let c0 = rgb_f(cfg.bg_color);
    let c1 = rgb_f(cfg.color_a);
    let c2 = rgb_f(cfg.color_b);
    // Synthesize a complementary 4th mesh pole
    let c3 = [
        (c1[0] * 0.4 + c2[2] * 0.6).clamp(0.0, 1.0),
        (c1[1] * 0.3 + c2[0] * 0.7).clamp(0.0, 1.0),
        (c2[1] * 0.6 + c1[2] * 0.4).clamp(0.0, 1.0),
    ];

    let speed = cfg.speed.clamp(0.0, 4.0);
    let phase = t * speed;
    let warp = 0.25 + cfg.distortion.clamp(0.0, 1.0) * 0.95;
    let scale = cfg.scale.clamp(0.25, 3.0);

    // 4 smoothly orbiting mesh control points (loop seamlessly!)
    let pts = [
        [0.25 + 0.22 * phase.cos(), 0.28 + 0.22 * phase.sin()],
        [0.75 + 0.20 * (phase + 2.1).cos(), 0.30 + 0.20 * (phase + 1.3).sin()],
        [0.32 + 0.22 * (phase + 4.2).cos(), 0.76 + 0.18 * (phase + 3.0).sin()],
        [0.74 + 0.20 * (-phase + 0.8).cos(), 0.72 + 0.20 * (-phase + 2.4).sin()],
    ];
    let cols = [c0, c1, c2, c3];
    let wf = (w - 1).max(1) as f32;
    let hf = (h - 1).max(1) as f32;

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let v = y as f32 / hf;
            for x in 0..w {
                let u = x as f32 / wf;
                let wu = u + (v * 4.0 * scale + phase).sin() * 0.08 * warp;
                let wv = v + (u * 4.0 * scale - phase).cos() * 0.08 * warp;

                let mut acc = [0.0f32; 3];
                let mut w_sum = 0.0f32;
                for i in 0..4 {
                    let dx = wu - pts[i][0];
                    let dy = wv - pts[i][1];
                    let d2 = dx * dx + dy * dy + 0.06 / scale;
                    let wt = 1.0 / (d2 * d2);
                    acc[0] += cols[i][0] * wt;
                    acc[1] += cols[i][1] * wt;
                    acc[2] += cols[i][2] * wt;
                    w_sum += wt;
                }
                let inv = 1.0 / w_sum.max(1e-6);
                let di = x * 4;
                row[di] = to_u8(acc[0] * inv);
                row[di + 1] = to_u8(acc[1] * inv);
                row[di + 2] = to_u8(acc[2] * inv);
                row[di + 3] = 255;
            }
        });

    out
}

/// 3. Domain-Warped Organic Simplex / Liquid Marble Noise Field.
fn render_simplex_noise(w: usize, h: usize, cfg: &GeneratorConfig, t: f32) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let bg = rgb_f(cfg.bg_color);
    let ca = rgb_f(cfg.color_a);
    let cb = rgb_f(cfg.color_b);
    let scale = 2.6 * cfg.scale.clamp(0.25, 3.0);
    let dist = 0.25 + cfg.distortion.clamp(0.0, 1.0) * 1.85;
    let phase = t * cfg.speed.clamp(0.0, 4.0);
    let ox = phase.cos() * 0.85;
    let oy = phase.sin() * 0.85;
    let seed = cfg.seed;

    let min_d = w.min(h).max(1) as f32;

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let py = (y as f32 / min_d) * scale;
            for x in 0..w {
                let px = (x as f32 / min_d) * scale;
                let qx = fbm(px + ox, py + oy, seed);
                let qy = fbm(px - oy + 5.2, py + ox + 1.3, seed.wrapping_add(17));
                let val = fbm(px + dist * qx, py + dist * qy, seed.wrapping_add(43));
                // Sculpted marble ridges
                let ridge = ((val - 0.18) / 0.68).clamp(0.0, 1.0);
                let rgb = if ridge < 0.5 {
                    lerp3(bg, cb, ridge * 2.0)
                } else {
                    lerp3(cb, ca, (ridge - 0.5) * 2.0)
                };
                let di = x * 4;
                row[di] = to_u8(rgb[0]);
                row[di + 1] = to_u8(rgb[1]);
                row[di + 2] = to_u8(rgb[2]);
                row[di + 3] = 255;
            }
        });

    out
}

/// 4. Hypnotic Optical Concentric & Dual-Interference Moire Field.
fn render_optical_moire(w: usize, h: usize, cfg: &GeneratorConfig, t: f32) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let bg = rgb_f(cfg.bg_color);
    let ca = rgb_f(cfg.color_a);
    let cb = rgb_f(cfg.color_b);
    let freq = 24.0 * cfg.scale.clamp(0.25, 3.0);
    let dist = cfg.distortion.clamp(0.0, 1.0);
    let phase = t * cfg.speed.clamp(0.0, 4.0);
    let ang = cfg.angle.to_radians();

    // Two orbiting interference centers
    let sep = 0.08 + dist * 0.28;
    let c1x = (phase + ang).cos() * sep;
    let c1y = (phase + ang).sin() * sep;
    let c2x = -(phase + ang).cos() * sep;
    let c2y = -(phase + ang).sin() * sep;

    let wf = w as f32;
    let hf = h as f32;
    let min_d = wf.min(hf).max(1.0);

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let ay = ((y as f32 / hf) * 2.0 - 1.0) * (hf / min_d);
            for x in 0..w {
                let ax = ((x as f32 / wf) * 2.0 - 1.0) * (wf / min_d);
                let r1 = ((ax - c1x).powi(2) + (ay - c1y).powi(2)).sqrt();
                let r2 = ((ax - c2x).powi(2) + (ay - c2y).powi(2)).sqrt();
                let w1 = (r1 * freq - phase * 2.0).sin();
                let w2 = (r2 * freq + phase * 2.0).cos();
                let beat = (w1 * w2 * 0.5 + 0.5).clamp(0.0, 1.0);
                // Crisp op-art radial vignette so edges drop cleanly into bg
                let rad_env = (1.0 - ((ax * ax + ay * ay).sqrt() - 0.65).max(0.0) * 1.1).clamp(0.0, 1.0);
                let v = beat * (0.35 + 0.65 * rad_env);
                let rgb = if v < 0.5 {
                    lerp3(bg, cb, v * 2.0)
                } else {
                    lerp3(cb, ca, (v - 0.5) * 2.0)
                };
                let di = x * 4;
                row[di] = to_u8(rgb[0]);
                row[di + 1] = to_u8(rgb[1]);
                row[di + 2] = to_u8(rgb[2]);
                row[di + 3] = 255;
            }
        });

    out
}
