use rayon::prelude::*;

use crate::types::{
    GeneratorConfig, GeneratorKind, ImageFrame, KineticTypeLayout, StrataLayout,
};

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

    #[cfg(feature = "gpu")]
    if cfg.kind != GeneratorKind::KineticType
        && crate::gpu_bridge::should_use_gpu_for_size(w as u32, h as u32)
    {
        if let Ok(rgba) = crate::gpu_bridge::run_gpu_generator(w as u32, h as u32, cfg, t) {
            return ImageFrame {
                width: w as u32,
                height: h as u32,
                rgba,
            };
        }
    }

    let rgba = match cfg.kind {
        GeneratorKind::KineticType => render_kinetic_type(w, h, cfg, t),
        GeneratorKind::MeshGradient => render_mesh_gradient(w, h, cfg, t),
        GeneratorKind::SimplexNoise => render_simplex_noise(w, h, cfg, t),
        GeneratorKind::OpticalMoire => render_optical_moire(w, h, cfg, t),
        GeneratorKind::CombedMarbling => render_combed_marbling(w, h, cfg, t),
        GeneratorKind::ContourStrata => render_contour_strata(w, h, cfg, t),
        GeneratorKind::Lichtenberg => {
            crate::lichtenberg::render_lichtenberg_generator(w, h, cfg, t)
        }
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

#[inline]
fn smoothstep_gen(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 5. Ebru / Book-Endpaper Combed Marbling (adapted from `11_combed_marbling_bands.glsl`, MIT).
/// Uses alternating periodic rake-comb shear (`exp(-5 * |fract(t + 0.5) - 0.5|)`) with
/// bath flow distortion and delicate metallic lamina veins. Loops seamlessly over `0..TAU`.
fn render_combed_marbling(w: usize, h: usize, cfg: &GeneratorConfig, t: f32) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let bg = rgb_f(cfg.bg_color);
    let ca = rgb_f(cfg.color_a);
    let cb = rgb_f(cfg.color_b);
    let mid = [
        (bg[0] * 0.45 + cb[0] * 0.35 + ca[0] * 0.20).clamp(0.0, 1.0),
        (bg[1] * 0.45 + cb[1] * 0.35 + ca[1] * 0.20).clamp(0.0, 1.0),
        (bg[2] * 0.45 + cb[2] * 0.35 + ca[2] * 0.20).clamp(0.0, 1.0),
    ];
    let vein_col = [
        (ca[0] * 0.72 + 0.28).clamp(0.0, 1.0),
        (ca[1] * 0.68 + 0.26).clamp(0.0, 1.0),
        (ca[2] * 0.56 + 0.18).clamp(0.0, 1.0),
    ];

    let scale = cfg.scale.clamp(0.25, 3.0);
    let dist = cfg.distortion.clamp(0.0, 1.0);
    let phase = t * cfg.speed.clamp(0.0, 4.0);
    let (sin_a, cos_a) = cfg.angle.to_radians().sin_cos();
    let seed = cfg.seed;

    let loop_dx = phase.cos() * 0.18;
    let loop_dy = phase.sin() * 0.18;
    let rake_amp = 0.14 + 0.34 * dist;
    let comb_freq = 3.2 * scale;

    let wf = w as f32;
    let hf = h as f32;
    let min_d = wf.min(hf).max(1.0);

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let py = (y as f32 - 0.5 * hf) / min_d;
            for x in 0..w {
                let px = (x as f32 - 0.5 * wf) / min_d;
                let mut qx = px * cos_a - py * sin_a;
                let mut qy = px * sin_a + py * cos_a;

                // Gentle fluid bath eddy before combing
                let swirl_x = fbm(qx * 2.1 + loop_dx, qy * 2.1 + loop_dy, seed) - 0.5;
                let swirl_y =
                    fbm(qx * 2.1 - loop_dy + 4.3, qy * 2.1 + loop_dx + 2.7, seed.wrapping_add(19))
                        - 0.5;
                qx += swirl_x * (0.16 + 0.24 * dist);
                qy += swirl_y * (0.16 + 0.24 * dist);

                // Pass 1: Alternating fine Ebru comb along X driven by Y tines
                let tine1 = qy * comb_freq + 0.12 * phase.sin();
                let parity1 = if (tine1.floor() as i32) & 1 == 0 {
                    1.0
                } else {
                    -1.0
                };
                let tooth1 = ((tine1 + 0.5).rem_euclid(1.0) - 0.5).abs();
                let rake1 = (-5.2 * tooth1).exp();
                qx += parity1 * rake_amp * rake1 * (0.82 + 0.28 * (qy * 5.0 + phase).sin());

                // Pass 2: Cross-rake stylus sweep along Y creating scalloped Nonpareil plumes
                let tine2 = qx * (comb_freq * 0.65) - 0.14 * phase.cos();
                let parity2 = if (tine2.floor() as i32) & 1 == 0 {
                    1.0
                } else {
                    -1.0
                };
                let tooth2 = ((tine2 + 0.5).rem_euclid(1.0) - 0.5).abs();
                let rake2 = (-4.8 * tooth2).exp();
                qy += parity2 * (rake_amp * 0.72) * rake2;

                // Pass 3: Subtle secondary fine comb drag
                let tine3 = (qx * 0.5 + qy * 0.866) * (comb_freq * 1.15);
                let tooth3 = ((tine3 + 0.5).rem_euclid(1.0) - 0.5).abs();
                let rake3 = (-6.0 * tooth3).exp();
                qx -= rake3 * (0.08 + 0.12 * dist);

                let fine_flow = fbm(qx * 3.8 + 1.9, qy * 3.8 - 2.3, seed.wrapping_add(47));
                let band_coord = (qy * 4.4 * scale.sqrt()
                    + 0.42 * (qx * 3.6 + phase).sin()
                    + 0.55 * (fine_flow - 0.5))
                    .rem_euclid(1.0);

                let mut col = if band_coord < 0.28 {
                    let k = smoothstep_gen(0.0, 0.28, band_coord);
                    lerp3(bg, mid, k)
                } else if band_coord < 0.56 {
                    let k = smoothstep_gen(0.28, 0.56, band_coord);
                    lerp3(mid, cb, k)
                } else if band_coord < 0.82 {
                    let k = smoothstep_gen(0.56, 0.82, band_coord);
                    lerp3(cb, ca, k)
                } else {
                    let k = smoothstep_gen(0.82, 1.0, band_coord);
                    lerp3(ca, bg, k)
                };

                let boundary_d = ((band_coord - 0.56).abs())
                    .min((band_coord - 0.82).abs())
                    .min(band_coord.min(1.0 - band_coord));
                let lamina = (-boundary_d * 34.0).exp() * (0.35 + 0.65 * rake1.max(rake2));
                col = lerp3(col, vein_col, (lamina * 0.52).clamp(0.0, 0.68));

                let sheen = 0.94 + 0.10 * (fine_flow - 0.5);
                let di = x * 4;
                row[di] = to_u8(col[0] * sheen);
                row[di + 1] = to_u8(col[1] * sheen);
                row[di + 2] = to_u8(col[2] * sheen);
                row[di + 3] = 255;
            }
        });

    out
}

/// Closed-form integral of a periodic pulse train `[a, b]` on `[x - W/2, x + W/2]`
/// (from `19_damascus.glsl`, MIT — analytic anti-aliasing with zero moiré).
#[inline]
fn damascus_prim(x: f32, a: f32, b: f32) -> f32 {
    x.floor() * (b - a) + (x.rem_euclid(1.0) - a).clamp(0.0, b - a)
}

#[inline]
fn damascus_box(x: f32, a: f32, b: f32, w: f32) -> f32 {
    let ww = w.max(1e-4);
    (damascus_prim(x + 0.5 * ww, a, b) - damascus_prim(x - 0.5 * ww, a, b)) / ww
}

/// 6. Contour Strata Generator: Pattern-Welded Damascus Steel (`19_damascus.glsl`)
/// or Inward-Growing Agate Mineral Cavity (`01_agate_slice_with_bands_growing_inward_from_a_cavity.glsl`).
fn render_contour_strata(w: usize, h: usize, cfg: &GeneratorConfig, t: f32) -> Vec<u8> {
    match cfg.strata_layout {
        StrataLayout::Damascus => render_damascus_strata(w, h, cfg, t),
        StrataLayout::AgateCavity => render_agate_cavity_strata(w, h, cfg, t),
    }
}

fn render_damascus_strata(w: usize, h: usize, cfg: &GeneratorConfig, t: f32) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let dark_steel = rgb_f(cfg.bg_color);
    let bright_nickel = rgb_f(cfg.color_a);
    let decarb_col = rgb_f(cfg.color_b);

    let scale = cfg.scale.clamp(0.25, 3.0);
    let dist = cfg.distortion.clamp(0.0, 1.0);
    let phase = t * cfg.speed.clamp(0.0, 4.0);
    let (sin_a, cos_a) = cfg.angle.to_radians().sin_cos();
    let seed = cfg.seed;

    let bars = 3.0f32;
    let bar_w = 0.55f32;
    let layer_thick = 0.045 / scale;
    let twist_turns = 0.55 + 1.85 * dist;
    let raindrop_push = 0.42 * dist;
    let ladder_push = 0.32 * dist;
    let nickel_duty = 0.46f32;
    let y_cut = 0.08 + 0.14 * phase.sin();
    let twist_shift = 0.22 * phase.cos();

    let wf = w as f32;
    let hf = h as f32;
    let min_d = wf.min(hf).max(1.0);
    let footprint = 2.0 / min_d;

    let eval_layer = |bx: f32, bz: f32| -> (f32, f32) {
        let ld = 0.35f32;
        let fx = bx + 0.14 * ld * (2.0 * value_noise(bx / ld + 1.7, 2.3, seed) - 1.0);
        let fz = bz
            + 0.12
                * bar_w
                * (2.0 * value_noise(bx / ld * 0.7 + 7.7, bz / bar_w * 1.1, seed.wrapping_add(13))
                    - 1.0);

        let b_pos = fz / bar_w + 0.5 * bars;
        let k = b_pos.floor().clamp(0.0, bars - 1.0);
        let j = (b_pos + 0.5).floor();
        let seam_d = if j >= 1.0 && j <= bars - 1.0 {
            (b_pos - j).abs() * bar_w
        } else {
            10.0
        };
        let zc = (k - 0.5 * (bars - 1.0)) * bar_w;

        let mut push = 0.0f32;
        if ladder_push > 1e-4 {
            let c = 0.5 + 0.5 * (std::f32::consts::TAU * fx / 0.32).cos();
            push += ladder_push * c * c * c;
        }
        if raindrop_push > 1e-4 {
            let sp = 0.28f32;
            let cx = sp;
            let cy = sp * 1.732_050_8;
            let ax = fx.rem_euclid(cx) - 0.5 * cx;
            let ay = fz.rem_euclid(cy) - 0.5 * cy;
            let bx2 = (fx + 0.5 * cx).rem_euclid(cx) - 0.5 * cx;
            let by2 = (fz + 0.5 * cy).rem_euclid(cy) - 0.5 * cy;
            let d = (ax * ax + ay * ay)
                .sqrt()
                .min((bx2 * bx2 + by2 * by2).sqrt());
            let r = 1.0 - smoothstep_gen(0.0, 0.42 * sp, d);
            push += raindrop_push * r * r;
        }
        let y_eff = y_cut * (1.0 - push.min(0.88));
        let flatten = 0.68f32;
        let cx = y_eff / flatten;
        let cz = (fz - zc) * flatten;

        let sg = if (k as i32) & 1 == 1 { -1.0 } else { 1.0 };
        let bar_phase = hash_2d(k as i32, 7, seed) * std::f32::consts::TAU;
        let uneven = 0.75
            * (2.0 * value_noise(fx * twist_turns * 0.8 + k * 5.3, 3.3, seed.wrapping_add(29))
                - 1.0);
        let theta = sg
            * (std::f32::consts::TAU * (fx * twist_turns + twist_shift) + bar_phase + uneven);
        let (st, ct) = (-theta).sin_cos();
        let rx = cx * ct - cz * st;
        let ry = cx * st + cz * ct;

        let plx = fx * 4.5 + k * 11.3;
        let ply = ry * 6.5 + k * 5.7;
        let wv = (2.0 * value_noise(plx, ply, seed.wrapping_add(53)) - 1.0)
            + 0.45
                * (2.0
                    * value_noise(plx * 2.3 + 5.1, ply * 2.3 - 3.7, seed.wrapping_add(71))
                    - 1.0);
        let l = (rx + 1.45 * layer_thick * wv) / layer_thick + 0.5 * nickel_duty;
        (l, seam_d)
    };

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let py = (2.0 * y as f32 - hf) / min_d;
            for x in 0..w {
                let px = (2.0 * x as f32 - wf) / min_d;
                let bx = px * cos_a - py * sin_a;
                let bz = px * sin_a + py * cos_a;

                let (l0, seam_d) = eval_layer(bx, bz);
                let eps = 0.0045f32;
                let (lx, _) = eval_layer(bx + eps, bz);
                let (lz, _) = eval_layer(bx, bz + eps);
                let grad = (((lx - l0) / eps).powi(2) + ((lz - l0) / eps).powi(2)).sqrt();

                let filter_w = ((footprint * grad).powi(2) + 0.06 * 0.06).sqrt();
                let alloy = damascus_box(l0, 0.0, nickel_duty, filter_w);
                let lw = 0.08f32;
                let decarb = (damascus_box(l0, nickel_duty, nickel_duty + lw, filter_w)
                    + damascus_box(l0, 1.0 - lw, 1.0, filter_w))
                .clamp(0.0, 1.0);
                let weld = 1.0 - smoothstep_gen(0.004, 0.014, seam_d);

                let base = lerp3(dark_steel, decarb_col, decarb * 0.72);
                let mut col = lerp3(base, bright_nickel, alloy);
                col = lerp3(col, dark_steel, weld * 0.45);

                let sheen = 0.92 + 0.12 * ((bx * 0.6 - bz * 0.8).cos() * 0.5 + 0.5);
                let di = x * 4;
                row[di] = to_u8(col[0] * sheen);
                row[di + 1] = to_u8(col[1] * sheen);
                row[di + 2] = to_u8(col[2] * sheen);
                row[di + 3] = 255;
            }
        });

    out
}

fn render_agate_cavity_strata(w: usize, h: usize, cfg: &GeneratorConfig, t: f32) -> Vec<u8> {
    // Full-frame polished fortification agate mineral slab:
    // multi-lobe smooth-min fortification banding filling 100% of the canvas edge-to-edge,
    // translucent chalcedony quartz veins, radial needle fibers, and a sparkling drusy crystal heart.
    let mut out = vec![0u8; w * h * 4];
    let bg = rgb_f(cfg.bg_color);
    let ca = rgb_f(cfg.color_a);
    let cb = rgb_f(cfg.color_b);
    let deep_mineral = lerp3(bg, cb, 0.26);
    let mid_chalcedony = lerp3(cb, ca, 0.48);
    let milky_quartz = [
        (ca[0] * 0.75 + 0.25).clamp(0.0, 1.0),
        (ca[1] * 0.75 + 0.25).clamp(0.0, 1.0),
        (ca[2] * 0.72 + 0.24).clamp(0.0, 1.0),
    ];

    let scale = cfg.scale.clamp(0.25, 3.0);
    let dist = cfg.distortion.clamp(0.0, 1.0);
    let phase = t * cfg.speed.clamp(0.0, 4.0);
    let (sin_a, cos_a) = cfg.angle.to_radians().sin_cos();
    let seed = cfg.seed;

    // Seamless closed-loop breathing of fortification growth bands
    let growth = 0.065 * (1.0 - phase.cos());
    let band_freq = 36.0 * scale;

    let wf = w as f32;
    let hf = h as f32;
    let min_d = wf.min(hf).max(1.0);

    // Polynomial smooth-min so multiple fortification cavities merge organically across the whole slab
    let smin = |a: f32, b: f32, k: f32| -> f32 {
        let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
        b * (1.0 - h) + a * h - k * h * (1.0 - h)
    };

    // 5 deterministic mineral fortification lobes tiling the full 16:9 / 1:1 / portrait slab
    let lobes: [(f32, f32, f32, f32, f32); 5] = [
        (0.06, -0.04, 0.23, 1.12, 0.88),   // Primary central drusy crystal cavity
        (-1.18, -0.58, 0.20, 0.96, 1.08),  // Upper-left secondary fortification node
        (1.22, -0.52, 0.19, 1.05, 0.92),   // Upper-right secondary node
        (-1.08, 0.68, 0.22, 1.15, 0.90),   // Lower-left mineral pocket
        (1.12, 0.66, 0.21, 0.94, 1.06),    // Lower-right mineral pocket
    ];

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let py = (2.0 * y as f32 - hf) / min_d;
            for x in 0..w {
                let px = (2.0 * x as f32 - wf) / min_d;
                let rx = px * cos_a - py * sin_a;
                let ry = px * sin_a + py * cos_a;

                // Multi-scale domain warp mimicking real undulating chalcedony deposition fronts
                let w_lo = fbm(rx * 1.9 + 1.3, ry * 1.9 - 0.7, seed) - 0.5;
                let w_hi = fbm(rx * 5.8 + 4.1, ry * 5.8 + 2.9, seed.wrapping_add(17)) - 0.5;
                let grit = fbm(rx * 32.0, ry * 32.0, seed.wrapping_add(23));
                let wx = rx + (0.16 * dist + 0.06) * w_lo + 0.032 * w_hi;
                let wy = ry + (0.16 * dist + 0.06) * (fbm(rx * 1.9 - 3.7, ry * 1.9 + 5.1, seed.wrapping_add(5)) - 0.5) + 0.032 * w_hi;

                // Evaluate combined smooth-min distance field across all fortification cavities
                let mut field = 9.0f32;
                let mut primary_vug = 9.0f32;
                let mut primary_ang = 0.0f32;
                for (idx, &(cx, cy, rad, sx_k, sy_k)) in lobes.iter().enumerate() {
                    let dx = (wx - cx) * sx_k;
                    let dy = (wy - cy) * sy_k;
                    let ang = dy.atan2(dx);
                    // Characteristic scalloped fortification agate polygon lobes
                    let lobe_r = rad
                        + (0.048 + 0.038 * dist) * (3.0 * ang + idx as f32 * 1.3).cos()
                        + 0.026 * (5.0 * ang - idx as f32 * 0.9).sin()
                        + 0.014 * (7.0 * ang + idx as f32 * 2.1).cos();
                    let d = (dx * dx + dy * dy).sqrt() - lobe_r + growth;
                    if idx == 0 {
                        primary_vug = d;
                        primary_ang = ang;
                    }
                    field = smin(field, d, 0.24);
                }

                // Subtle fibrous radial chalcedony crystal needles
                let needles = 0.5 + 0.5 * (primary_ang * 28.0 + w_hi * 4.5).sin();
                let d_band = field.max(0.0);

                // Layered mineral composition across the entire full-frame slab
                let f = d_band + 0.015 * (17.0 * d_band + w_lo * 5.0).sin() + 0.010 * w_hi;
                let macro_zone = smoothstep_gen(
                    0.22,
                    0.78,
                    value_noise(6.8 * f + 0.4, 2.3, seed.wrapping_add(41)),
                );
                let fine_strata = value_noise(28.0 * f, 11.7, seed.wrapping_add(67));
                let micro_hair = (0.5 + 0.5 * (f * band_freq * 2.1 + 1.6 * (52.0 * f).sin()).cos()).powi(7);
                let major_band = (0.5 + 0.5 * (f * band_freq + 1.4 * (31.0 * f).sin()).cos()).powi(4);

                // Rich mineral palette progression: deep matrix -> carnelian/cb -> chalcedony -> milky quartz veins
                let mut col = lerp3(deep_mineral, cb, 0.28 + 0.72 * macro_zone);
                col = lerp3(col, mid_chalcedony, 0.52 * fine_strata);
                col = lerp3(col, milky_quartz, (major_band * 0.62 + micro_hair * 0.55).clamp(0.0, 0.88));
                // Subtle dark fortification crease hairlines separating mineral depositions
                let crease = (0.5 + 0.5 * (f * band_freq * 0.5 + 0.9).cos()).powi(16);
                col = lerp3(col, bg, crease * 0.42);
                // Delicate translucent fibrous sheen
                let fiber_mod = 0.93 + 0.11 * needles + 0.06 * grit;
                col = [col[0] * fiber_mod, col[1] * fiber_mod, col[2] * fiber_mod];

                // Sparkling drusy crystalline quartz heart inside any cavity (field < 0)
                if field < 0.0 {
                    let vug_d = (-field * 5.8).clamp(0.0, 1.0);
                    // Faceted crystalline micro-glints inside the hollow crystal pocket
                    let facet = value_noise(rx * 52.0 + 3.0 * w_hi, ry * 52.0 - 3.0 * w_hi, seed.wrapping_add(91));
                    let glint = smoothstep_gen(0.66, 0.94, facet) * 0.42;
                    let edge_rim = (-field.abs() * 34.0).exp() * 0.26;
                    let base_q = lerp3(milky_quartz, deep_mineral, 0.22 + 0.62 * vug_d);
                    col = [
                        (base_q[0] + glint + edge_rim).clamp(0.0, 1.0),
                        (base_q[1] + glint + edge_rim).clamp(0.0, 1.0),
                        (base_q[2] + glint * 1.05 + edge_rim).clamp(0.0, 1.0),
                    ];
                } else if primary_vug < 0.04 {
                    // Crisp white-quartz halo rim directly surrounding the central crystal vug
                    let rim = 1.0 - smoothstep_gen(0.0, 0.04, primary_vug);
                    col = lerp3(col, milky_quartz, rim * 0.55);
                }

                // Polished lapidary stone specular glaze across the full slab
                let glaze = (-((py + 0.34 * px - 0.22) * 2.6).powi(2)).exp() * 0.09;
                let di = x * 4;
                row[di] = to_u8(col[0] + glaze);
                row[di + 1] = to_u8(col[1] + glaze);
                row[di + 2] = to_u8(col[2] + glaze);
                row[di + 3] = 255;
            }
        });

    out
}
