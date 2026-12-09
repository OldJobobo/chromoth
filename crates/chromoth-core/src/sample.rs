use std::f32::consts::TAU;
use std::sync::OnceLock;

use image::{imageops::FilterType, ImageBuffer, Rgba};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::types::ImageFrame;

const CHIAROSCURO_BUST_BYTES: &[u8] = include_bytes!("../assets/chiaroscuro_bust.jpg");
const NEON_SKYLINE_BYTES: &[u8] = include_bytes!("../assets/neon_skyline.jpg");
const FIERY_COAST_BYTES: &[u8] = include_bytes!("../assets/fiery_coast.jpg");
const MACRO_TYPOGRAPHY_BYTES: &[u8] = include_bytes!("../assets/macro_typography.jpg");

static CHIAROSCURO_BUST_CACHE: OnceLock<ImageFrame> = OnceLock::new();
static NEON_SKYLINE_CACHE: OnceLock<ImageFrame> = OnceLock::new();
static FIERY_COAST_CACHE: OnceLock<ImageFrame> = OnceLock::new();
static MACRO_TYPOGRAPHY_CACHE: OnceLock<ImageFrame> = OnceLock::new();

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SampleFootageDescriptor {
    pub id: &'static str,
    pub name: &'static str,
    pub short_label: &'static str,
    pub description: &'static str,
    pub animated: bool,
    pub frame_count: u32,
}

pub fn sample_footage_catalog() -> Vec<SampleFootageDescriptor> {
    vec![
        SampleFootageDescriptor {
            id: "chiaroscuro_bust",
            name: "Chiaroscuro Marble Bust",
            short_label: "BUST",
            description: "High-contrast rim-lit classical Carrara marble bust (CC0 Poly Haven scan) for 1x dither, Rutt-Etra scanlines & engraving.",
            animated: false,
            frame_count: 1,
        },
        SampleFootageDescriptor {
            id: "neon_skyline",
            name: "Neon Shanghai Skyline",
            short_label: "NEON",
            description: "Nighttime Pudong neon skyline & boardwalk reflections (CC0 Poly Haven) for anamorphic flares, CRT, halation & color dither.",
            animated: false,
            frame_count: 1,
        },
        SampleFootageDescriptor {
            id: "fiery_coast",
            name: "Crimson Twilight Coast",
            short_label: "SUNSET",
            description: "Blazing crimson-gold ocean sunset & coastal rocks (CC0 Poly Haven) for film stock, risograph, mosaic & palette extraction.",
            animated: false,
            frame_count: 1,
        },
        SampleFootageDescriptor {
            id: "macro_typography",
            name: "Swiss Print Specimen",
            short_label: "TYPE",
            description: "High-contrast Swiss typographic poster with luminance ramp, moire sweep & spot swatches for plotter, riso & letterpress.",
            animated: false,
            frame_count: 1,
        },
        SampleFootageDescriptor {
            id: "kinetic_silhouette",
            name: "Chrome Torus Sculpture Loop",
            short_label: "MOTION",
            description: "48-frame seamlessly looping 3D raymarched chrome & obsidian sculpture with orbiting orbs for Vidicon lag & FeedbackLoop.",
            animated: true,
            frame_count: 48,
        },
        SampleFootageDescriptor {
            id: "broadcast_pattern",
            name: "PM5544 Broadcast Test Card",
            short_label: "SMPTE",
            description: "48-frame PM5544 + SMPTE broadcast calibration card with frequency gratings, color bars & sweeping sync pulse for CRT/VHS.",
            animated: true,
            frame_count: 48,
        },
        SampleFootageDescriptor {
            id: "orbiting_lights",
            name: "Cyber-Noir Specular Stage",
            short_label: "LIGHTS",
            description: "48-frame rain-slicked neon pylon corridor & orbiting cinema practical lights for anamorphic flares, diffraction & bloom.",
            animated: true,
            frame_count: 48,
        },
    ]
}

pub fn generate_sample_footage_frame(
    id: &str,
    width: u32,
    height: u32,
    frame_index: u32,
    total_frames: u32,
) -> ImageFrame {
    let w = width.max(64);
    let h = height.max(64);
    let phase = ((frame_index % total_frames.max(1)) as f32 / total_frames.max(1) as f32) * TAU;
    match id {
        "chiaroscuro_bust" => decode_embedded_plate(&CHIAROSCURO_BUST_CACHE, CHIAROSCURO_BUST_BYTES, w, h, true),
        "neon_skyline" => decode_embedded_plate(&NEON_SKYLINE_CACHE, NEON_SKYLINE_BYTES, w, h, false),
        "fiery_coast" => decode_embedded_plate(&FIERY_COAST_CACHE, FIERY_COAST_BYTES, w, h, false),
        "macro_typography" => decode_embedded_plate(&MACRO_TYPOGRAPHY_CACHE, MACRO_TYPOGRAPHY_BYTES, w, h, true),
        "kinetic_silhouette" => generate_kinetic_silhouette(w, h, phase),
        "broadcast_pattern" => generate_broadcast_pattern(w, h, phase),
        "orbiting_lights" => generate_orbiting_lights(w, h, phase),
        _ => generate_sample_image(w, h),
    }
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

pub fn generate_sample_image(width: u32, height: u32) -> ImageFrame {
    let w = width.max(64);
    let h = height.max(64);
    let mut rgba = vec![0u8; (w * h * 4) as usize];

    let wf = w as f32;
    let hf = h as f32;
    let cx = wf * 0.44;
    let cy = hf * 0.48;
    let radius = wf.min(hf) * 0.30;

    let lx = -0.52f32;
    let ly = -0.55f32;
    let lz = 0.65f32;

    for y in 0..h {
        let yf = y as f32;
        let v = yf / hf;
        for x in 0..w {
            let xf = x as f32;
            let u = xf / wf;

            let bg_v =
                (0.08 + 0.38 * (1.0 - v) + 0.14 * (1.0 - (u - 0.5).abs() * 2.0)).clamp(0.0, 1.0);
            let mut r = bg_v * 0.88;
            let mut g = bg_v * 0.92;
            let mut b = bg_v * 1.05;

            if x % 48 == 0 || y % 48 == 0 {
                r += 0.05;
                g += 0.05;
                b += 0.06;
            }

            if u > 0.80 && u < 0.94 && v > 0.08 && v < 0.92 {
                let t = 1.0 - ((v - 0.08) / 0.84);
                if u < 0.87 {
                    r = t;
                    g = t;
                    b = t;
                } else {
                    r = (t * 1.35).clamp(0.0, 1.0);
                    g = (1.0 - (t - 0.5).abs() * 2.0).clamp(0.0, 1.0) * 0.92;
                    b = ((1.0 - t) * 1.25).clamp(0.0, 1.0);
                }
            }

            let dx = xf - cx;
            let dy = yf - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            if (dist - radius * 1.24).abs() < radius * 0.045 {
                let angle = dy.atan2(dx);
                let rim = 0.5 + 0.5 * (angle * 2.0 - 0.6).cos();
                r = 0.18 + 0.78 * rim;
                g = 0.22 + 0.68 * rim;
                b = 0.26 + 0.55 * rim;
            }

            if dist <= radius {
                let nx = dx / radius;
                let ny = dy / radius;
                let nz = (1.0 - nx * nx - ny * ny).max(0.0).sqrt();

                let ndotl = (nx * lx + ny * ly + nz * lz).max(0.0);
                let hx = lx;
                let hy = ly;
                let hz = lz + 1.0;
                let hlen = (hx * hx + hy * hy + hz * hz).sqrt();
                let spec = ((nx * hx + ny * hy + nz * hz) / hlen).max(0.0).powf(28.0);
                let rim_bounce = (1.0 - nz).powf(2.6) * ((nx * 0.7 + ny * 0.6).max(0.0));

                let base_r = 0.96;
                let base_g = 0.64;
                let base_b = 0.42;

                r = (0.04 + base_r * ndotl * 0.92 + spec * 0.95 + rim_bounce * 0.55)
                    .clamp(0.0, 1.0);
                g = (0.05 + base_g * ndotl * 0.88 + spec * 0.95 + rim_bounce * 0.85)
                    .clamp(0.0, 1.0);
                b = (0.08 + base_b * ndotl * 0.94 + spec * 0.95 + rim_bounce * 0.95)
                    .clamp(0.0, 1.0);
            }

            if v > 0.88 && v < 0.94 && u > 0.06 && u < 0.76 {
                let stripe = ((xf * 0.35).sin() * 0.5 + 0.5).powf(1.5);
                r = stripe;
                g = stripe;
                b = stripe;
            }

            let idx = ((y * w + x) * 4) as usize;
            rgba[idx] = to_u8(r);
            rgba[idx + 1] = to_u8(g);
            rgba[idx + 2] = to_u8(b);
            rgba[idx + 3] = 255;
        }
    }

    ImageFrame {
        width: w,
        height: h,
        rgba,
    }
}

fn decode_embedded_plate(
    cache: &OnceLock<ImageFrame>,
    bytes: &[u8],
    w: u32,
    h: u32,
    contain: bool,
) -> ImageFrame {
    let base = cache.get_or_init(|| {
        let img = image::load_from_memory(bytes)
            .expect("embedded studio plate must decode")
            .to_rgba8();
        let (bw, bh) = img.dimensions();
        ImageFrame {
            width: bw,
            height: bh,
            rgba: img.into_raw(),
        }
    });

    if base.width == w && base.height == h {
        return base.clone();
    }

    let src = ImageBuffer::<Rgba<u8>, _>::from_raw(base.width, base.height, base.rgba.as_slice())
        .expect("cached plate dimensions match buffer");

    if contain {
        let scale = (w as f32 / base.width as f32).min(h as f32 / base.height as f32);
        let fit_w = ((base.width as f32 * scale).round() as u32).clamp(1, w);
        let fit_h = ((base.height as f32 * scale).round() as u32).clamp(1, h);
        let resized = image::imageops::resize(&src, fit_w, fit_h, FilterType::Lanczos3);
        if fit_w == w && fit_h == h {
            return ImageFrame {
                width: w,
                height: h,
                rgba: resized.into_raw(),
            };
        }
        let bg = *resized.get_pixel(0, 0);
        let mut out = ImageBuffer::from_pixel(w, h, bg);
        let ox = (w - fit_w) / 2;
        let oy = (h - fit_h) / 2;
        image::imageops::overlay(&mut out, &resized, ox as i64, oy as i64);
        ImageFrame {
            width: w,
            height: h,
            rgba: out.into_raw(),
        }
    } else {
        let scale = (w as f32 / base.width as f32).max(h as f32 / base.height as f32);
        let cov_w = ((base.width as f32 * scale).round() as u32).max(w);
        let cov_h = ((base.height as f32 * scale).round() as u32).max(h);
        let resized = image::imageops::resize(&src, cov_w, cov_h, FilterType::Lanczos3);
        if cov_w == w && cov_h == h {
            return ImageFrame {
                width: w,
                height: h,
                rgba: resized.into_raw(),
            };
        }
        let ox = (cov_w - w) / 2;
        let oy = (cov_h - h) / 2;
        let cropped = image::imageops::crop_imm(&resized, ox, oy, w, h).to_image();
        ImageFrame {
            width: w,
            height: h,
            rgba: cropped.into_raw(),
        }
    }
}

#[inline]
fn aces_film(v: f32) -> f32 {
    let x = v.max(0.0);
    ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0)
}

#[inline]
fn vec3_norm(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
    [v[0] / l, v[1] / l, v[2] / l]
}

#[inline]
fn vec3_dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn generate_kinetic_silhouette(w: u32, h: u32, phase: f32) -> ImageFrame {
    let wf = w as f32;
    let hf = h as f32;
    let min_d = wf.min(hf);
    let mut rgba = vec![0u8; (w * h * 4) as usize];

    let (sp, cp) = phase.sin_cos();
    let sp2 = (phase * 2.0).sin();

    let orbs: [([f32; 3], [f32; 3], f32); 3] = [
        ([cp * 1.48, sp2 * 0.44 + 0.12, sp * 1.48], [1.0, 0.36, 0.24], 0.22),
        ([(-phase + 2.1).cos() * 1.38, (phase + 0.7).sin() * 0.52 + 0.16, (-phase + 2.1).sin() * 1.38], [0.22, 0.88, 1.0], 0.19),
        ([(phase + 4.1).cos() * 1.18, (-phase * 2.0).sin() * 0.38 + 0.22, (phase + 4.1).sin() * 1.18], [0.84, 1.0, 0.32], 0.15),
    ];

    let map_scene = |p: [f32; 3]| -> (f32, i32) {
        let rx = p[0] * cp + p[2] * sp;
        let rz = -p[0] * sp + p[2] * cp;
        let ry = p[1] - 0.18;
        let tilt = 0.42 + 0.16 * sp;
        let (st, ct) = tilt.sin_cos();
        let ty = ry * ct - rz * st;
        let tz = ry * st + rz * ct;

        let qx = rx.hypot(tz) - 0.76;
        let ang = tz.atan2(rx);
        let twist = ang * 3.0 + phase;
        let (sw, cw) = twist.sin_cos();
        let lx = qx * cw - ty * sw;
        let ly = qx * sw + ty * cw;
        let flute = 0.032 * (ly.atan2(lx) * 4.0).cos();
        let d_torus = lx.hypot(ly) - (0.24 + flute);

        let mut d_min = d_torus;
        let mut mat = 0;

        for (i, &(c, _, rad)) in orbs.iter().enumerate() {
            let ds = ((p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2) + (p[2] - c[2]).powi(2)).sqrt() - rad;
            if ds < d_min {
                d_min = ds;
                mat = (i + 1) as i32;
            }
        }
        (d_min, mat)
    };

    let sample_env = |dir: [f32; 3]| -> [f32; 3] {
        let up = (dir[1] * 0.5 + 0.5).clamp(0.0, 1.0);
        let box1 = smoothstep(0.68, 0.96, vec3_dot(dir, vec3_norm([-0.6, 0.65, 0.46]))) * 2.4;
        let box2 = smoothstep(0.74, 0.98, vec3_dot(dir, vec3_norm([0.78, 0.35, -0.52]))) * 1.9;
        let horizon = (-dir[1].abs() * 14.0).exp() * 0.32;
        [
            0.02 + up * 0.04 + box1 * 1.0 + box2 * 0.32 + horizon * 0.45,
            0.025 + up * 0.05 + box1 * 0.95 + box2 * 0.85 + horizon * 0.65,
            0.04 + up * 0.09 + box1 * 0.90 + box2 * 1.15 + horizon * 0.95,
        ]
    };

    let ro = [0.0f32, 0.42, 3.45];
    let key_l = vec3_norm([-0.65, 0.72, 0.52]);
    let rim_l = vec3_norm([0.82, 0.30, -0.50]);

    rgba.par_chunks_exact_mut((w * 4) as usize)
        .enumerate()
        .for_each(|(y, row)| {
            let py = (hf * 0.5 - (y as f32 + 0.5)) / min_d;
            for x in 0..w as usize {
                let px = ((x as f32 + 0.5) - wf * 0.5) / min_d;
                let rd = vec3_norm([px * 1.15, py * 1.15 - 0.06, -1.0]);

                let mut t = 0.0f32;
                let mut hit_mat = -1;
                for _ in 0..44 {
                    let p = [ro[0] + rd[0] * t, ro[1] + rd[1] * t, ro[2] + rd[2] * t];
                    let (d, m) = map_scene(p);
                    if d < 0.0025 {
                        hit_mat = m;
                        break;
                    }
                    t += d.max(0.01);
                    if t > 8.5 {
                        break;
                    }
                }

                let floor_t = if rd[1] < -0.002 { (-1.12 - ro[1]) / rd[1] } else { 99.0 };
                let hit_floor = floor_t > 0.0 && (hit_mat < 0 || floor_t < t);
                let bg_halo = (-(px * px + py * py) * 2.4).exp() * 0.032;
                let bg_col = [0.005 + bg_halo * 0.55, 0.007 + bg_halo * 0.85, 0.013 + bg_halo * 1.35];

                let col = if hit_floor {
                    let fp = [ro[0] + rd[0] * floor_t, -1.12, ro[2] + rd[2] * floor_t];
                    let dist_fade = (-floor_t * 0.24).exp() * (1.0 - smoothstep(8.0, 20.0, floor_t));
                    let gx = ((fp[0] * 2.2).sin().abs()).powf(28.0);
                    let gz = ((fp[2] * 2.2).sin().abs()).powf(28.0);
                    let grid = (gx.max(gz)) * 0.14 * dist_fade;
                    let mut orb_refl = [0.0f32; 3];
                    for &(oc, ocol, _) in &orbs {
                        let d2 = (fp[0] - oc[0]).powi(2) + (fp[2] - oc[2]).powi(2) + (oc[1] + 1.12).powi(2);
                        let g = 0.28 / (d2 + 0.16);
                        orb_refl[0] += ocol[0] * g;
                        orb_refl[1] += ocol[1] * g;
                        orb_refl[2] += ocol[2] * g;
                    }
                    let fc = [
                        0.005 + grid * 0.55 + orb_refl[0] * dist_fade,
                        0.007 + grid * 0.82 + orb_refl[1] * dist_fade,
                        0.012 + grid * 1.18 + orb_refl[2] * dist_fade,
                    ];
                    let fog = smoothstep(5.5, 18.0, floor_t);
                    [
                        fc[0] * (1.0 - fog) + bg_col[0] * fog,
                        fc[1] * (1.0 - fog) + bg_col[1] * fog,
                        fc[2] * (1.0 - fog) + bg_col[2] * fog,
                    ]
                } else if hit_mat == 0 {
                    let p = [ro[0] + rd[0] * t, ro[1] + rd[1] * t, ro[2] + rd[2] * t];
                    let e = 0.004;
                    let nx = map_scene([p[0] + e, p[1], p[2]]).0 - map_scene([p[0] - e, p[1], p[2]]).0;
                    let ny = map_scene([p[0], p[1] + e, p[2]]).0 - map_scene([p[0], p[1] - e, p[2]]).0;
                    let nz = map_scene([p[0], p[1], p[2] + e]).0 - map_scene([p[0], p[1], p[2] - e]).0;
                    let n = vec3_norm([nx, ny, nz]);
                    let ndv = (-vec3_dot(n, rd)).clamp(0.0, 1.0);
                    let refl = [
                        rd[0] - 2.0 * vec3_dot(rd, n) * n[0],
                        rd[1] - 2.0 * vec3_dot(rd, n) * n[1],
                        rd[2] - 2.0 * vec3_dot(rd, n) * n[2],
                    ];
                    let env = sample_env(refl);
                    let fres = 0.18 + 0.82 * (1.0 - ndv).powf(4.0);
                    let diff_k = vec3_dot(n, key_l).max(0.0);
                    let diff_r = vec3_dot(n, rim_l).max(0.0);
                    let h_k = vec3_norm([key_l[0] - rd[0], key_l[1] - rd[1], key_l[2] - rd[2]]);
                    let spec_k = vec3_dot(n, h_k).max(0.0).powf(42.0) * 1.6;
                    let mut ob = [0.0f32; 3];
                    for &(oc, ocol, _) in &orbs {
                        let to_o = [oc[0] - p[0], oc[1] - p[1], oc[2] - p[2]];
                        let d2 = to_o[0] * to_o[0] + to_o[1] * to_o[1] + to_o[2] * to_o[2];
                        let dl = vec3_dot(n, vec3_norm(to_o)).max(0.0) * (0.45 / (d2 + 0.18));
                        ob[0] += ocol[0] * dl;
                        ob[1] += ocol[1] * dl;
                        ob[2] += ocol[2] * dl;
                    }
                    [
                        env[0] * fres + diff_k * 0.24 + diff_r * 0.12 + spec_k + ob[0],
                        env[1] * fres + diff_k * 0.24 + diff_r * 0.26 + spec_k + ob[1],
                        env[2] * fres + diff_k * 0.26 + diff_r * 0.38 + spec_k + ob[2],
                    ]
                } else if hit_mat > 0 {
                    let (oc, ocol, _) = orbs[(hit_mat - 1) as usize];
                    let p = [ro[0] + rd[0] * t, ro[1] + rd[1] * t, ro[2] + rd[2] * t];
                    let n = vec3_norm([p[0] - oc[0], p[1] - oc[1], p[2] - oc[2]]);
                    let ndv = (-vec3_dot(n, rd)).clamp(0.0, 1.0);
                    let core = 0.55 + 1.45 * ndv.powf(1.4);
                    [ocol[0] * core + 0.22, ocol[1] * core + 0.22, ocol[2] * core + 0.22]
                } else {
                    bg_col
                };

                let idx = x * 4;
                row[idx] = to_u8(aces_film(col[0]).powf(1.0 / 2.2));
                row[idx + 1] = to_u8(aces_film(col[1]).powf(1.0 / 2.2));
                row[idx + 2] = to_u8(aces_film(col[2]).powf(1.0 / 2.2));
                row[idx + 3] = 255;
            }
        });

    ImageFrame {
        width: w,
        height: h,
        rgba,
    }
}

fn generate_broadcast_pattern(w: u32, h: u32, phase: f32) -> ImageFrame {
    let wf = w as f32;
    let hf = h as f32;
    let aspect = wf / hf;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    const TOP_BARS: [[f32; 3]; 7] = [
        [0.78, 0.78, 0.78],
        [0.78, 0.78, 0.00],
        [0.00, 0.78, 0.78],
        [0.00, 0.78, 0.00],
        [0.78, 0.00, 0.78],
        [0.78, 0.00, 0.00],
        [0.00, 0.00, 0.78],
    ];
    let sweep_u = (phase / TAU).rem_euclid(1.0);
    let pulse = 0.5 + 0.5 * phase.sin();

    rgba.par_chunks_exact_mut((w * 4) as usize)
        .enumerate()
        .for_each(|(y, row)| {
            let v = (y as f32 + 0.5) / hf;
            for x in 0..w as usize {
                let u = (x as f32 + 0.5) / wf;
                let cx = (u - 0.5) * aspect;
                let cy = v - 0.5;
                let rad = cx.hypot(cy);

                let gx = ((u * 18.0).fract() - 0.5).abs();
                let gy = ((v * 12.0).fract() - 0.5).abs();
                let on_grid = gx > 0.47 || gy > 0.46;
                let mut rgb = if on_grid { [0.84, 0.84, 0.84] } else { [0.24, 0.25, 0.27] };

                let border_x = u < 0.042 || u > 0.958;
                let border_y = v < 0.056 || v > 0.944;
                if border_x || border_y {
                    let cell = if border_y {
                        ((u * 18.0).floor() as i32) & 1
                    } else {
                        ((v * 12.0).floor() as i32) & 1
                    };
                    rgb = if cell == 0 { [0.92, 0.92, 0.92] } else { [0.05, 0.05, 0.06] };
                } else {
                    if (u > 0.07 && u < 0.14) || (u > 0.86 && u < 0.93) {
                        if v > 0.18 && v < 0.42 {
                            rgb = [0.76, 0.62, 0.12];
                        } else if v >= 0.42 && v < 0.58 {
                            rgb = [0.16, 0.52, 0.78];
                        } else if v >= 0.58 && v < 0.82 {
                            rgb = [0.72, 0.18, 0.48];
                        }
                    }

                    if rad < 0.415 {
                        if cy < -0.25 {
                            let chk = (((cx * 14.0).floor() as i32 + if cy < -0.33 { 1 } else { 0 }) & 1) == 0;
                            rgb = if cy > -0.33 && cy < -0.265 && cx.abs() < 0.22 {
                                [0.06, 0.06, 0.07]
                            } else if chk {
                                [0.92, 0.92, 0.92]
                            } else {
                                [0.08, 0.08, 0.09]
                            };
                        } else if cy < -0.05 {
                            let bar = (((cx + 0.415) / 0.83) * 7.0).floor().clamp(0.0, 6.0) as usize;
                            rgb = TOP_BARS[bar];
                        } else if cy < 0.07 {
                            rgb = [0.06, 0.06, 0.07];
                            let sweep_x = (sweep_u * 2.0 - 1.0) * 0.42;
                            if (cx - sweep_x).abs() < 0.022 {
                                rgb = [0.96, 1.0, 0.55];
                            }
                        } else if cy < 0.22 {
                            let band = (((cx + 0.415) / 0.83) * 5.0).floor().clamp(0.0, 4.0);
                            let freq = 22.0 + band * 34.0;
                            let s = 0.5 + 0.48 * (cx * freq * TAU).sin();
                            rgb = [s, s, s];
                        } else if cy < 0.31 {
                            let step = ((((cx + 0.36) / 0.72) * 6.0).floor() / 5.0).clamp(0.0, 1.0);
                            rgb = [step, step, step];
                        } else {
                            rgb = if cx.abs() < 0.09 {
                                [0.85, 0.08 + 0.14 * pulse, 0.12]
                            } else {
                                [0.86, 0.78, 0.06]
                            };
                        }

                        if (rad - 0.412).abs() < 0.005
                            || (cx.abs() < 0.0035 && cy.abs() < 0.11)
                            || (cy.abs() < 0.0035 && cx.abs() < 0.14)
                        {
                            rgb = [0.96, 0.96, 0.96];
                        }
                    }
                }

                let idx = x * 4;
                row[idx] = to_u8(rgb[0]);
                row[idx + 1] = to_u8(rgb[1]);
                row[idx + 2] = to_u8(rgb[2]);
                row[idx + 3] = 255;
            }
        });

    ImageFrame {
        width: w,
        height: h,
        rgba,
    }
}

fn generate_orbiting_lights(w: u32, h: u32, phase: f32) -> ImageFrame {
    let wf = w as f32;
    let hf = h as f32;
    let min_d = wf.min(hf);
    let mut rgba = vec![0u8; (w * h * 4) as usize];

    let lights: [([f32; 2], [f32; 3], f32); 6] = [
        ([phase.cos() * 0.78, -0.28 + phase.sin() * 0.22], [1.0, 0.68, 0.26], 0.046),
        ([(phase + 2.09).cos() * 0.64, -0.34 + (phase + 2.09).sin() * 0.24], [0.24, 0.86, 1.0], 0.044),
        ([(-phase + 4.18).cos() * 0.84, -0.22 + (-phase * 2.0).sin() * 0.18], [1.0, 0.22, 0.52], 0.040),
        ([(phase * 2.0).cos() * 0.34, -0.44 + (phase + 0.8).sin() * 0.16], [0.98, 0.98, 1.0], 0.036),
        ([(-phase + 1.0).cos() * 0.50, -0.14 + (phase * 2.0).cos() * 0.14], [0.42, 1.0, 0.76], 0.032),
        ([(phase + 3.4).cos() * 0.92, -0.38 + phase.cos() * 0.16], [1.0, 0.45, 0.18], 0.034),
    ];

    let horizon_y = 0.16f32;

    rgba.par_chunks_exact_mut((w * 4) as usize)
        .enumerate()
        .for_each(|(y, row)| {
            let py = (2.0 * (y as f32 + 0.5) - hf) / min_d;
            let is_floor = py > horizon_y;
            for x in 0..w as usize {
                let px = (2.0 * (x as f32 + 0.5) - wf) / min_d;

                let (sample_x, sample_y, refl_att) = if is_floor {
                    let dy = (py - horizon_y).max(0.001);
                    let rip = ((px * 18.0 + phase).sin() * (dy * 42.0 - phase * 2.0).cos()) * (0.012 + dy * 0.032);
                    (px + rip, horizon_y - dy * 0.92, (0.68 / (1.0 + dy * 2.4)))
                } else {
                    (px, py, 1.0)
                };

                let sky_t = ((horizon_y - sample_y) * 0.9).clamp(0.0, 1.0);
                let mist = (-(sample_y - horizon_y).abs() * 6.5).exp();
                let mut r = 0.012 + mist * 0.075 + (1.0 - sky_t) * 0.018;
                let mut g = 0.015 + mist * 0.095 + (1.0 - sky_t) * 0.022;
                let mut b = 0.028 + mist * 0.165 + sky_t * 0.04;

                for side in [-1.0f32, 1.0f32] {
                    for k in 0..5 {
                        let depth_t = ((k as f32 + (phase / TAU)) % 5.0) / 5.0;
                        let z = 0.22 + depth_t * 1.15;
                        let pylon_x = side * (0.28 + z * 0.85);
                        let pylon_h = 0.16 + z * 0.58;
                        let dx = (sample_x - pylon_x).abs();
                        let dy = (sample_y - (horizon_y - pylon_h * 0.5)).abs() - pylon_h * 0.5;
                        let d = dx.max(dy.max(0.0));
                        let glow = (-(d / (0.008 + z * 0.014)).powi(2)).exp() * (0.35 + 0.65 * depth_t);
                        let halo = (-(d / (0.055 + z * 0.06)).powi(2)).exp() * 0.14 * depth_t;
                        let pcol = if side < 0.0 { [0.22, 0.82, 1.0] } else { [1.0, 0.28, 0.56] };
                        r += pcol[0] * (glow + halo);
                        g += pcol[1] * (glow + halo);
                        b += pcol[2] * (glow + halo);
                    }
                }

                for &(lpos, lcol, rad) in &lights {
                    let dx = sample_x - lpos[0];
                    let dy = sample_y - lpos[1];
                    let d = dx.hypot(dy);
                    let core = (-(d / rad).powi(2)).exp() * 1.85;
                    let halo = (-(d / (rad * 4.8)).powi(2)).exp() * 0.28;
                    let streak = (-(dy / (rad * 0.45)).powi(2)).exp() * (-(dx / (rad * 6.5)).powi(2)).exp() * 0.22;
                    r += lcol[0] * (core + halo + streak);
                    g += lcol[1] * (core + halo + streak);
                    b += lcol[2] * (core + halo + streak);
                }

                if is_floor {
                    let dy = (py - horizon_y).max(0.001);
                    let grid_u = ((px / (dy + 0.14)) * 2.4).sin().abs();
                    let grid_v = (1.68 / (dy + 0.08) - phase).sin().abs();
                    let lane = (grid_u.powf(32.0).max(grid_v.powf(32.0))) * 0.09 * (dy * 1.4).min(1.0);
                    r = r * refl_att + lane * 0.45;
                    g = g * refl_att + lane * 0.82;
                    b = b * refl_att + lane * 1.05;
                }

                let idx = x * 4;
                row[idx] = to_u8(aces_film(r).powf(1.0 / 2.2));
                row[idx + 1] = to_u8(aces_film(g).powf(1.0 / 2.2));
                row[idx + 2] = to_u8(aces_film(b).powf(1.0 / 2.2));
                row[idx + 3] = 255;
            }
        });

    ImageFrame {
        width: w,
        height: h,
        rgba,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_catalog_sample_footages_render_distinct_non_blank_frames() {
        let dump_dir = std::env::var("CHROMOTH_DUMP_SAMPLES_DIR").ok();
        let catalog = sample_footage_catalog();
        assert_eq!(catalog.len(), 7);
        for item in catalog {
            let (w, h) = if item.animated { (768, 512) } else { (480, 340) };
            let f0 = generate_sample_footage_frame(item.id, w, h, 0, item.frame_count);
            assert_eq!(f0.width, w);
            assert_eq!(f0.height, h);
            assert_eq!(f0.rgba.len(), (w * h * 4) as usize);
            let mut min_l = 255u8;
            let mut max_l = 0u8;
            for px in f0.rgba.chunks_exact(4) {
                min_l = min_l.min(px[0]).min(px[1]).min(px[2]);
                max_l = max_l.max(px[0]).max(px[1]).max(px[2]);
            }
            assert!(
                max_l.saturating_sub(min_l) > 80,
                "sample {} lacks tonal dynamic range ({min_l}..{max_l})",
                item.id
            );
            if item.animated {
                let f12 = generate_sample_footage_frame(item.id, w, h, 12, item.frame_count);
                assert_ne!(f0.rgba, f12.rgba, "animated sample {} must evolve across frames", item.id);
            }
            if let Some(dir) = &dump_dir {
                let _ = std::fs::create_dir_all(dir);
                let buf = ImageBuffer::<Rgba<u8>, _>::from_raw(w, h, f0.rgba.clone()).unwrap();
                let _ = buf.save(format!("{dir}/{}.png", item.id));
            }
        }
    }
}
