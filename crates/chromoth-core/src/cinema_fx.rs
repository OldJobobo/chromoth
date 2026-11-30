//! Cinema & Film Lab: 35mm/16mm Film Stock + `.cube` 3D LUTs, Anamorphic Lens & Mechanical Iris,
//! Film Noir Atmosphere & Rain-on-Lens, Schlieren Heat Haze / Shattered Glass / Kintsugi,
//! Macro Display & Fiber Optics, and the Camera Motion Stage.
//!
//! Optical, atmospheric, fracture, and display formulas adapted from Gökay Aydoğan's
//! `glsl-studies` (MIT License) and ported to resolution-independent, Rayon-parallelized 2D Rust.

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, OnceLock};

use rayon::prelude::*;

use crate::palette::luminance;
use crate::print_fx::{fbm_2d, hash_2i, sample_rgba_bilinear, smoothstep, value_noise_2d};
use crate::types::{
    AnamorphicFlareTint, CameraConfig, DisplayOpticsMode, FilmGateFormat, FilmStockLook,
    HeatFractureMode, ImageFrame, NoirAtmosphereMode,
};

#[inline]
fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[inline]
fn gauss(x: f32) -> f32 {
    (-x * x).exp()
}

/// Parsed 3D `.cube` Lookup Table with trilinear RGB interpolation.
#[derive(Debug, Clone)]
pub struct Lut3D {
    pub size: usize,
    pub domain_min: [f32; 3],
    pub domain_max: [f32; 3],
    /// Row-major `size^3` entries indexed by `(b * size + g) * size + r` (standard `.cube` red-fastest order).
    pub data: Vec<[f32; 3]>,
}

impl Lut3D {
    /// Parses a standard Adobe / DaVinci `.cube` 3D LUT text file.
    pub fn parse_cube(text: &str) -> Result<Self, String> {
        let mut size: Option<usize> = None;
        let mut domain_min = [0.0f32; 3];
        let mut domain_max = [1.0f32; 3];
        let mut data: Vec<[f32; 3]> = Vec::new();

        for raw_line in text.lines() {
            let line = raw_line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let mut parts = line.split_whitespace();
            let first = match parts.next() {
                Some(tok) => tok,
                None => continue,
            };
            if first.eq_ignore_ascii_case("TITLE") || first.eq_ignore_ascii_case("LUT_1D_SIZE") {
                continue;
            }
            if first.eq_ignore_ascii_case("LUT_3D_SIZE") {
                let n = parts
                    .next()
                    .ok_or_else(|| "Missing LUT_3D_SIZE value".to_string())?
                    .parse::<usize>()
                    .map_err(|e| format!("Invalid LUT_3D_SIZE: {e}"))?;
                if !(2..=65).contains(&n) {
                    return Err(format!("Unsupported LUT_3D_SIZE {n} (expected 2..=65)"));
                }
                size = Some(n);
                data.reserve(n * n * n);
                continue;
            }
            if first.eq_ignore_ascii_case("DOMAIN_MIN") {
                let r = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                let g = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                let b = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                if r.is_finite() && g.is_finite() && b.is_finite() {
                    domain_min = [r, g, b];
                }
                continue;
            }
            if first.eq_ignore_ascii_case("DOMAIN_MAX") {
                let r = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(1.0);
                let g = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(1.0);
                let b = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(1.0);
                if r.is_finite() && g.is_finite() && b.is_finite() {
                    domain_max = [r, g, b];
                }
                continue;
            }
            if let (Ok(r), Some(Ok(g)), Some(Ok(b))) = (
                first.parse::<f32>(),
                parts.next().map(|s| s.parse::<f32>()),
                parts.next().map(|s| s.parse::<f32>()),
            ) {
                if r.is_finite() && g.is_finite() && b.is_finite() {
                    data.push([r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0)]);
                }
            }
        }

        let n = size.ok_or_else(|| "Missing LUT_3D_SIZE header in .cube file".to_string())?;
        let expected = n * n * n;
        if data.len() != expected {
            return Err(format!(
                ".cube entry count mismatch: expected {expected} ({n}^3), found {}",
                data.len()
            ));
        }

        Ok(Self {
            size: n,
            domain_min,
            domain_max,
            data,
        })
    }

    #[inline]
    pub fn sample(&self, rgb: [f32; 3]) -> [f32; 3] {
        let n = self.size;
        let max_i = (n - 1) as f32;
        let nr = ((rgb[0] - self.domain_min[0]) / (self.domain_max[0] - self.domain_min[0]).max(1e-5))
            .clamp(0.0, 1.0)
            * max_i;
        let ng = ((rgb[1] - self.domain_min[1]) / (self.domain_max[1] - self.domain_min[1]).max(1e-5))
            .clamp(0.0, 1.0)
            * max_i;
        let nb = ((rgb[2] - self.domain_min[2]) / (self.domain_max[2] - self.domain_min[2]).max(1e-5))
            .clamp(0.0, 1.0)
            * max_i;

        let r0 = (nr.floor() as usize).min(n - 1);
        let g0 = (ng.floor() as usize).min(n - 1);
        let b0 = (nb.floor() as usize).min(n - 1);
        let r1 = (r0 + 1).min(n - 1);
        let g1 = (g0 + 1).min(n - 1);
        let b1 = (b0 + 1).min(n - 1);
        let fr = nr - r0 as f32;
        let fg = ng - g0 as f32;
        let fb = nb - b0 as f32;

        let idx = |r: usize, g: usize, b: usize| -> [f32; 3] {
            self.data[(b * n + g) * n + r]
        };

        let c000 = idx(r0, g0, b0);
        let c100 = idx(r1, g0, b0);
        let c010 = idx(r0, g1, b0);
        let c110 = idx(r1, g1, b0);
        let c001 = idx(r0, g0, b1);
        let c101 = idx(r1, g0, b1);
        let c011 = idx(r0, g1, b1);
        let c111 = idx(r1, g1, b1);

        let mut out = [0.0f32; 3];
        for ch in 0..3 {
            let c00 = c000[ch] + (c100[ch] - c000[ch]) * fr;
            let c10 = c010[ch] + (c110[ch] - c010[ch]) * fr;
            let c01 = c001[ch] + (c101[ch] - c001[ch]) * fr;
            let c11 = c011[ch] + (c111[ch] - c011[ch]) * fr;
            let c0 = c00 + (c10 - c00) * fg;
            let c1 = c01 + (c11 - c01) * fg;
            out[ch] = (c0 + (c1 - c0) * fb).clamp(0.0, 1.0);
        }
        out
    }
}

static LUT_CACHE: OnceLock<Mutex<HashMap<u64, Option<Arc<Lut3D>>>>> = OnceLock::new();

fn cached_cube_lut(cube_text: &str) -> Option<Arc<Lut3D>> {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    cube_text.hash(&mut hasher);
    let key = hasher.finish();
    let cache = LUT_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(entry) = guard.get(&key) {
            return entry.clone();
        }
    }
    let parsed = Lut3D::parse_cube(cube_text).ok().map(Arc::new);
    if let Ok(mut guard) = cache.lock() {
        if guard.len() > 24 {
            guard.clear();
        }
        guard.insert(key, parsed.clone());
    }
    parsed
}

/// Fast separable 2-pass RGB float box blur (`rx`, `ry` independent for anisotropic anamorphic streaks!).
fn blur_rgb_anisotropic(src: &[[f32; 3]], w: usize, h: usize, rx: usize, ry: usize) -> Vec<[f32; 3]> {
    if (rx == 0 && ry == 0) || w == 0 || h == 0 {
        return src.to_vec();
    }
    let rx = rx.min(180);
    let ry = ry.min(96);
    let mut cur = src.to_vec();
    let mut tmp = vec![[0.0f32; 3]; w * h];

    for _ in 0..2 {
        // Horizontal sliding window
        if rx > 0 {
            tmp.par_chunks_exact_mut(w).enumerate().for_each(|(y, row)| {
                let srow = &cur[y * w..(y + 1) * w];
                let win = (2 * rx + 1) as f32;
                let mut acc = [0.0f32; 3];
                for dx in -(rx as isize)..=(rx as isize) {
                    let sx = dx.clamp(0, (w - 1) as isize) as usize;
                    acc[0] += srow[sx][0];
                    acc[1] += srow[sx][1];
                    acc[2] += srow[sx][2];
                }
                row[0] = [acc[0] / win, acc[1] / win, acc[2] / win];
                for x in 1..w {
                    let add_x = (x + rx).min(w - 1);
                    let sub_x = x.saturating_sub(rx + 1);
                    acc[0] += srow[add_x][0] - srow[sub_x][0];
                    acc[1] += srow[add_x][1] - srow[sub_x][1];
                    acc[2] += srow[add_x][2] - srow[sub_x][2];
                    row[x] = [acc[0] / win, acc[1] / win, acc[2] / win];
                }
            });
        } else {
            tmp.copy_from_slice(&cur);
        }

        // Vertical pass
        if ry > 0 {
            cur.par_chunks_exact_mut(w).enumerate().for_each(|(y, row)| {
                let y0 = y.saturating_sub(ry);
                let y1 = (y + ry).min(h - 1);
                let inv = 1.0 / (y1 - y0 + 1) as f32;
                for (x, dst) in row.iter_mut().enumerate() {
                    let mut acc = [0.0f32; 3];
                    for sy in y0..=y1 {
                        let p = tmp[sy * w + x];
                        acc[0] += p[0];
                        acc[1] += p[1];
                        acc[2] += p[2];
                    }
                    *dst = [acc[0] * inv, acc[1] * inv, acc[2] * inv];
                }
            });
        } else {
            cur.copy_from_slice(&tmp);
        }
    }
    cur
}

/// Cinema Camera Motion Stage: pan, zoom, roll rotation, and handheld micro-drift.
/// Runs on the input frame before dithering/Risograph so stills become smooth cinema loops.
pub fn apply_camera_motion(
    frame: &ImageFrame,
    cam: &CameraConfig,
    frame_index: u32,
    total_frames: u32,
) -> ImageFrame {
    if !cam.enabled {
        return frame.clone();
    }
    let w = frame.width as usize;
    let h = frame.height as usize;
    let wf = w.max(1) as f32;
    let hf = h.max(1) as f32;
    let total = total_frames.max(1) as f32;
    let u_lin = (frame_index % total_frames.max(1)) as f32 / total;
    let speed = cam.speed.clamp(0.0, 4.0);
    let phase = u_lin * TAU * speed;

    // Seamless oscillation vs linear ramp across loop
    let sweep = if cam.seamless_loop {
        0.5 - 0.5 * phase.cos()
    } else {
        (u_lin * speed.max(1.0)).rem_euclid(1.0)
    };

    // Organic multi-harmonic handheld camera breathing (strictly periodic over 0..TAU)
    let hh = cam.handheld.clamp(0.0, 1.0);
    let hh_x = hh * 0.014 * (phase.sin() * 0.65 + (2.0 * phase + 1.1).sin() * 0.35);
    let hh_y = hh * 0.012 * ((phase + 0.8).cos() * 0.60 + (3.0 * phase + 2.3).sin() * 0.40);
    let hh_rot = hh * 1.15 * ((phase + 0.4).sin() * 0.70 + (2.0 * phase - 0.9).cos() * 0.30);

    let zoom = (cam.zoom + cam.zoom_delta * sweep).clamp(0.35, 4.0);
    let inv_zoom = 1.0 / zoom;
    let pan_x = (cam.pan_x + cam.pan_delta_x * sweep + hh_x).clamp(-0.75, 0.75);
    let pan_y = (cam.pan_y + cam.pan_delta_y * sweep + hh_y).clamp(-0.75, 0.75);
    let rot_rad = (cam.rotation + hh_rot).to_radians();
    let (sin_r, cos_r) = rot_rad.sin_cos();

    let cx = 0.5 * wf;
    let cy = 0.5 * hf;
    let mut out = vec![0u8; w * h * 4];

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let dy = y as f32 - cy;
            for x in 0..w {
                let dx = x as f32 - cx;
                let rx = (dx * cos_r - dy * sin_r) * inv_zoom + cx + pan_x * wf;
                let ry = (dx * sin_r + dy * cos_r) * inv_zoom + cy + pan_y * hf;
                let rgba = sample_rgba_bilinear(&frame.rgba, w, h, rx, ry);
                let i = x * 4;
                row[i] = to_u8(rgba[0]);
                row[i + 1] = to_u8(rgba[1]);
                row[i + 2] = to_u8(rgba[2]);
                row[i + 3] = to_u8(rgba[3]);
            }
        });

    ImageFrame {
        width: frame.width,
        height: frame.height,
        rgba: out,
    }
}

/// Applies built-in motion-picture print stock color curve in linear/display RGB.
#[inline]
fn grade_film_stock(rgb: [f32; 3], stock: FilmStockLook) -> [f32; 3] {
    let [mut r, mut g, mut b] = rgb;
    let l = luminance(r, g, b);
    match stock {
        FilmStockLook::None => rgb,
        FilmStockLook::Kodak2383 => {
            // Iconic Kodak 2383 theatrical print: warm golden highlights, cool teal shadows, gentle S-curve
            let sc = |x: f32| -> f32 {
                let c = x.clamp(0.0, 1.0);
                let s = c * c * (3.0 - 2.0 * c);
                c * 0.55 + s * 0.45
            };
            r = sc(r);
            g = sc(g);
            b = sc(b);
            let hi = smoothstep(0.45, 0.95, l);
            let sh = 1.0 - smoothstep(0.05, 0.50, l);
            r = (r * (1.0 + 0.09 * hi - 0.08 * sh) + 0.015 * hi).clamp(0.0, 1.0);
            g = (g * (1.0 + 0.02 * hi + 0.03 * sh)).clamp(0.0, 1.0);
            b = (b * (1.0 - 0.10 * hi + 0.09 * sh) + 0.018 * sh).clamp(0.0, 1.0);
            [r, g, b]
        }
        FilmStockLook::Cinestill800T => {
            // Tungsten-balanced 800T night cinema: cool cyan-blue shadows, crisp neutral-warm highlights
            let sh = 1.0 - smoothstep(0.04, 0.58, l);
            let hi = smoothstep(0.55, 0.96, l);
            r = (r * (0.94 + 0.14 * hi - 0.10 * sh)).clamp(0.0, 1.0);
            g = (g * (1.02 + 0.03 * sh)).clamp(0.0, 1.0);
            b = (b * (1.08 + 0.14 * sh - 0.08 * hi) + 0.024 * sh).clamp(0.0, 1.0);
            [r, g, b]
        }
        FilmStockLook::FujiEterna => {
            // Soft cinema latitude, gentle lifted blacks, pastel emerald-jade mids
            let lift = 0.035;
            r = lift + r * 0.90;
            g = lift + g * 0.95;
            b = lift + b * 0.92;
            let sat = 0.84;
            let nl = luminance(r, g, b);
            [
                (nl + (r - nl) * sat).clamp(0.0, 1.0),
                (nl + (g - nl) * sat + 0.014 * (1.0 - nl)).clamp(0.0, 1.0),
                (nl + (b - nl) * sat + 0.012 * (1.0 - nl)).clamp(0.0, 1.0),
            ]
        }
        FilmStockLook::BleachBypass => {
            // Silver-retained bleach bypass: crushed deep shadows, stark metallic highlights, low saturation
            let sc = |x: f32| -> f32 {
                let c = x.clamp(0.0, 1.0);
                let s = c * c * (3.0 - 2.0 * c);
                c * 0.20 + s * 0.80
            };
            let lr = sc(l);
            let sat = 0.36;
            [
                (lr + (sc(r) - lr) * sat).clamp(0.0, 1.0),
                (lr + (sc(g) - lr) * sat).clamp(0.0, 1.0),
                (lr + (sc(b) - lr) * sat).clamp(0.0, 1.0),
            ]
        }
        FilmStockLook::Technicolor2Strip => {
            // Classic 2-strip Technicolor: red-orange vs emerald-cyan dye transfer
            let red_record = (r * 0.85 + g * 0.15).clamp(0.0, 1.0);
            let cyan_record = (g * 0.55 + b * 0.45).clamp(0.0, 1.0);
            [
                (red_record * 1.06).clamp(0.0, 1.0),
                (cyan_record * 0.92 + red_record * 0.12).clamp(0.0, 1.0),
                (cyan_record * 0.96).clamp(0.0, 1.0),
            ]
        }
        FilmStockLook::TriX400 => {
            // Punchy silver-gelatin B&W film stock with deep blacks & warm paper tone
            let mono = (r * 0.32 + g * 0.54 + b * 0.14).clamp(0.0, 1.0);
            let s = mono * mono * (3.0 - 2.0 * mono);
            let v = (mono * 0.30 + s * 0.70).clamp(0.0, 1.0);
            [
                (v * 1.01).clamp(0.0, 1.0),
                v,
                (v * 0.96).clamp(0.0, 1.0),
            ]
        }
    }
}

/// Cinema FX 1 — 35mm / 16mm Film Stock (Print Emulation, `.cube` 3D LUT, Red-Orange Halation,
/// Silver-Halide Grain, Projector Gate Weave, Split-Toning, and Aspect Gate / Sprockets).
#[allow(clippy::too_many_arguments)]
pub fn apply_film_stock(
    frame: &mut ImageFrame,
    stock: FilmStockLook,
    halation: f32,
    grain: f32,
    gate_weave: f32,
    gate: FilmGateFormat,
    shadow_tint: Option<[u8; 3]>,
    highlight_tint: Option<[u8; 3]>,
    split_balance: f32,
    lut_cube: Option<&str>,
    frame_index: u32,
    total_frames: u32,
    spatial_scale: f32,
) {
    let w = frame.width as usize;
    let h = frame.height as usize;
    let s = spatial_scale.max(0.05);
    let hal = halation.clamp(0.0, 1.0);
    let grn = grain.clamp(0.0, 1.0);
    let weave = gate_weave.clamp(0.0, 1.0);
    let split_w = split_balance.clamp(0.0, 1.0);
    let lut = lut_cube.and_then(|txt| {
        if txt.trim().is_empty() {
            None
        } else {
            cached_cube_lut(txt)
        }
    });

    let total = total_frames.max(1);
    let f_wrap = frame_index % total;
    let phase = (f_wrap as f32 / total as f32) * TAU;

    // Projector gate weave sub-pixel wobble & organic exposure breathing
    let weave_dx = if weave > 1e-4 {
        let jx = (hash_2i(f_wrap as i32, 11, 701) - 0.5) * 2.0 + 0.5 * phase.sin();
        jx * weave * 2.2 * s
    } else {
        0.0
    };
    let weave_dy = if weave > 1e-4 {
        let jy = (hash_2i(f_wrap as i32, 29, 709) - 0.5) * 2.0 + 0.5 * (phase * 2.0).cos();
        jy * weave * 2.6 * s
    } else {
        0.0
    };
    let flicker = if weave > 1e-4 {
        1.0 + (hash_2i(f_wrap as i32, 53, 719) - 0.5) * 0.08 * weave
    } else {
        1.0
    };

    let src = frame.rgba.clone();

    // Precompute physical red-orange halation highlight scatter buffer if enabled
    let halation_buf = if hal > 1e-4 {
        let mut hi = vec![[0.0f32; 3]; w * h];
        hi.par_chunks_exact_mut(w).enumerate().for_each(|(y, row)| {
            for (x, dst) in row.iter_mut().enumerate() {
                let i = (y * w + x) * 4;
                let r = src[i] as f32 / 255.0;
                let g = src[i + 1] as f32 / 255.0;
                let b = src[i + 2] as f32 / 255.0;
                let l = luminance(r, g, b);
                let excess = smoothstep(0.58, 0.94, l);
                *dst = [r * excess, g * excess, b * excess];
            }
        });
        let rad = (11.0 * s).round().clamp(2.0, 48.0) as usize;
        Some(blur_rgb_anisotropic(&hi, w, h, rad, rad))
    } else {
        None
    };

    let sh_col = shadow_tint.map(|c| [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0]);
    let hi_col =
        highlight_tint.map(|c| [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0]);

    let inv_s = 1.0 / s;
    let wf = w as f32;
    let hf = h as f32;
    let frame_seed = f_wrap.wrapping_mul(97).wrapping_add(1337);

    frame
        .rgba
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let yf = y as f32;
            let ny = yf * inv_s;
            let v = yf / hf.max(1.0);
            for x in 0..w {
                let xf = x as f32;
                let nx = xf * inv_s;
                let u = xf / wf.max(1.0);
                let i = x * 4;

                let base = if weave > 1e-4 {
                    sample_rgba_bilinear(&src, w, h, xf + weave_dx, yf + weave_dy)
                } else {
                    let si = (y * w + x) * 4;
                    [
                        src[si] as f32 / 255.0,
                        src[si + 1] as f32 / 255.0,
                        src[si + 2] as f32 / 255.0,
                        src[si + 3] as f32 / 255.0,
                    ]
                };
                if base[3] <= 1e-3 {
                    row[i] = 0;
                    row[i + 1] = 0;
                    row[i + 2] = 0;
                    row[i + 3] = 0;
                    continue;
                }

                // 1. Film stock print grade + optional .cube 3D LUT
                let mut rgb = grade_film_stock([base[0], base[1], base[2]], stock);
                if let Some(ref l3d) = lut {
                    rgb = l3d.sample(rgb);
                }

                // 2. Shadow / Highlight Split-Toning
                if split_w > 1e-4 && (sh_col.is_some() || hi_col.is_some()) {
                    let l = luminance(rgb[0], rgb[1], rgb[2]);
                    if let Some(sc) = sh_col {
                        let sw = (1.0 - smoothstep(0.05, 0.55, l)) * split_w * 0.42;
                        rgb[0] = rgb[0] * (1.0 - sw) + (rgb[0] * 0.45 + sc[0] * 0.55) * sw;
                        rgb[1] = rgb[1] * (1.0 - sw) + (rgb[1] * 0.45 + sc[1] * 0.55) * sw;
                        rgb[2] = rgb[2] * (1.0 - sw) + (rgb[2] * 0.45 + sc[2] * 0.55) * sw;
                    }
                    if let Some(hc) = hi_col {
                        let hw = smoothstep(0.42, 0.95, l) * split_w * 0.42;
                        rgb[0] = rgb[0] * (1.0 - hw) + (rgb[0] * 0.5 + hc[0] * 0.5) * hw;
                        rgb[1] = rgb[1] * (1.0 - hw) + (rgb[1] * 0.5 + hc[1] * 0.5) * hw;
                        rgb[2] = rgb[2] * (1.0 - hw) + (rgb[2] * 0.5 + hc[2] * 0.5) * hw;
                    }
                }

                // 3. Physical red-orange film-base halation around high-contrast highlights
                if let Some(ref hbuf) = halation_buf {
                    let hpx = hbuf[y * w + x];
                    let hl = luminance(hpx[0], hpx[1], hpx[2]);
                    if hl > 1e-4 {
                        // Film-base scatter favors red (deepest penetration) > orange > faint blue
                        let boost = hal * 1.15;
                        rgb[0] = (rgb[0] + hl * boost * 0.92 * (1.0 - rgb[0] * 0.45)).clamp(0.0, 1.0);
                        rgb[1] = (rgb[1] + hl * boost * 0.25 * (1.0 - rgb[1] * 0.55)).clamp(0.0, 1.0);
                        rgb[2] = (rgb[2] + hl * boost * 0.06 * (1.0 - rgb[2] * 0.65)).clamp(0.0, 1.0);
                    }
                }

                // 4. Luminance-weighted silver-halide film grain (clumped in midtones, clean in #000 voids)
                if grn > 1e-4 {
                    let l = luminance(rgb[0], rgb[1], rgb[2]);
                    let mid_weight = (4.0 * l * (1.0 - l)).sqrt() * smoothstep(0.015, 0.08, l);
                    let fine = hash_2i(nx.floor() as i32, ny.floor() as i32, frame_seed) - 0.5;
                    let clump = value_noise_2d(nx * 0.48, ny * 0.48, frame_seed.wrapping_add(41)) - 0.5;
                    let g_val = (fine * 0.58 + clump * 0.42) * grn * 0.26 * (0.28 + 0.72 * mid_weight);
                    rgb[0] = (rgb[0] * flicker + g_val * 1.04).clamp(0.0, 1.0);
                    rgb[1] = (rgb[1] * flicker + g_val).clamp(0.0, 1.0);
                    rgb[2] = (rgb[2] * flicker + g_val * 0.95).clamp(0.0, 1.0);
                } else {
                    rgb[0] = (rgb[0] * flicker).clamp(0.0, 1.0);
                    rgb[1] = (rgb[1] * flicker).clamp(0.0, 1.0);
                    rgb[2] = (rgb[2] * flicker).clamp(0.0, 1.0);
                }

                // 5. Cinema aspect gate / rounded aperture mask / 16mm & 35mm film sprockets
                if gate != FilmGateFormat::None {
                    let aspect = wf / hf.max(1.0);
                    match gate {
                        FilmGateFormat::Scope239
                        | FilmGateFormat::Flat185
                        | FilmGateFormat::Academy43 => {
                            let target_ar = match gate {
                                FilmGateFormat::Scope239 => 2.39,
                                FilmGateFormat::Flat185 => 1.85,
                                FilmGateFormat::Academy43 => 1.37,
                                _ => aspect,
                            };
                            let (hx, hy) = if aspect > target_ar {
                                (0.5 * (target_ar / aspect), 0.5)
                            } else {
                                (0.5, 0.5 * (aspect / target_ar))
                            };
                            let px = (u - 0.5).abs();
                            let py = (v - 0.5).abs();
                            let corner_r = 0.014;
                            let qx = (px - (hx - corner_r)).max(0.0);
                            let qy = (py - (hy - corner_r)).max(0.0);
                            let d = (qx * qx + qy * qy).sqrt() - corner_r;
                            let gate_mask = 1.0 - smoothstep(-0.002, 0.003, d);
                            rgb[0] *= gate_mask;
                            rgb[1] *= gate_mask;
                            rgb[2] *= gate_mask;
                        }
                        FilmGateFormat::Super16Sprockets | FilmGateFormat::Film35Sprockets => {
                            let dual = gate == FilmGateFormat::Film35Sprockets;
                            let margin_l = 0.088;
                            let margin_r = if dual { 0.088 } else { 0.024 };
                            let in_left = u < margin_l;
                            let in_right = dual && u > (1.0 - margin_r);
                            if in_left || in_right {
                                // Dark celluloid film base + bright backlit sprocket perforations
                                let base_cell = [0.055, 0.045, 0.038];
                                let su = if in_left { u / margin_l } else { (1.0 - u) / margin_r };
                                let perfs = if dual { 6.0 } else { 4.0 };
                                let sv = (v * perfs + 0.5).rem_euclid(1.0) - 0.5;
                                let px = (su - 0.48).abs() - 0.21;
                                let py = sv.abs() - 0.22;
                                let qx = px.max(0.0);
                                let qy = py.max(0.0);
                                let d_hole = (qx * qx + qy * qy).sqrt() + px.max(py).min(0.0) - 0.06;
                                let is_hole = 1.0 - smoothstep(-0.015, 0.015, d_hole);
                                // Warm amber edge keycode stripe near image frame
                                let keycode = smoothstep(0.84, 0.90, su) * (1.0 - smoothstep(0.92, 0.97, su)) * 0.28;
                                rgb[0] = base_cell[0] + is_hole * 0.86 + keycode * 0.95;
                                rgb[1] = base_cell[1] + is_hole * 0.84 + keycode * 0.58;
                                rgb[2] = base_cell[2] + is_hole * 0.78 + keycode * 0.16;
                            } else {
                                // Subtle rounded film gate aperture bevel
                                let gx = (u - margin_l) / (1.0 - margin_l - margin_r);
                                let dx = (gx - 0.5).abs() - 0.485;
                                let dy = (v - 0.5).abs() - 0.485;
                                let d_corner = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() - 0.015;
                                let gate_mask = 1.0 - smoothstep(-0.002, 0.004, d_corner);
                                rgb[0] *= gate_mask;
                                rgb[1] *= gate_mask;
                                rgb[2] *= gate_mask;
                            }
                        }
                        FilmGateFormat::None => {}
                    }
                }

                row[i] = to_u8(rgb[0]);
                row[i + 1] = to_u8(rgb[1]);
                row[i + 2] = to_u8(rgb[2]);
                row[i + 3] = to_u8(base[3]);
            }
        });
}

/// Cinema FX 2 — Anamorphic Cinema Lens (Horizontal Streak Flares, Black Pro-Mist Diffusion,
/// Tilt-Shift Oval Bokeh Focus Plane, and 9-Blade Overlapping Mechanical Iris Wipe).
/// Adapted from `optics/10_cylindrical_anamorphic_lens.glsl`, `05_frosted_transmissive_diffuser.glsl`,
/// and `11_overlapping_blades_of_a_variable_iris.glsl` (MIT).
#[allow(clippy::too_many_arguments)]
pub fn apply_anamorphic_lens(
    frame: &mut ImageFrame,
    flare_intensity: f32,
    flare_threshold: f32,
    flare_tint: AnamorphicFlareTint,
    pro_mist: f32,
    tilt_shift: f32,
    focus_y: f32,
    iris_open: f32,
    spatial_scale: f32,
) {
    let flare = flare_intensity.clamp(0.0, 1.5);
    let mist = pro_mist.clamp(0.0, 1.0);
    let ts = tilt_shift.clamp(0.0, 1.0);
    let iris = iris_open.clamp(0.0, 1.0);
    if flare <= 1e-4 && mist <= 1e-4 && ts <= 1e-4 && iris >= 0.999 {
        return;
    }

    let w = frame.width as usize;
    let h = frame.height as usize;
    let wf = w.max(1) as f32;
    let hf = h.max(1) as f32;
    let min_d = wf.min(hf);
    let s = spatial_scale.max(0.05);
    let src = frame.rgba.clone();

    let mut base_rgb = vec![[0.0f32; 3]; w * h];
    base_rgb.par_chunks_exact_mut(w).enumerate().for_each(|(y, row)| {
        for (x, dst) in row.iter_mut().enumerate() {
            let i = (y * w + x) * 4;
            *dst = [
                src[i] as f32 / 255.0,
                src[i + 1] as f32 / 255.0,
                src[i + 2] as f32 / 255.0,
            ];
        }
    });

    // 1. Tilt-shift oval anamorphic bokeh blur buffer (elongated vertically for anamorphic oval bokeh)
    let ts_blur = if ts > 1e-4 {
        let rx = (3.5 * ts * s).round().clamp(1.0, 24.0) as usize;
        let ry = (7.5 * ts * s).round().clamp(2.0, 44.0) as usize;
        Some(blur_rgb_anisotropic(&base_rgb, w, h, rx, ry))
    } else {
        None
    };

    // 2. Black Pro-Mist frosted highlight bloom diffusion (optics/05)
    let mist_buf = if mist > 1e-4 {
        let mut hi = vec![[0.0f32; 3]; w * h];
        hi.par_chunks_exact_mut(w).enumerate().for_each(|(y, row)| {
            for (x, dst) in row.iter_mut().enumerate() {
                let c = base_rgb[y * w + x];
                let l = luminance(c[0], c[1], c[2]);
                let k = smoothstep(0.38, 0.92, l);
                *dst = [c[0] * k, c[1] * k, c[2] * k];
            }
        });
        let r = (10.0 * s).round().clamp(2.0, 42.0) as usize;
        Some(blur_rgb_anisotropic(&hi, w, h, r, r))
    } else {
        None
    };

    // 3. Horizontal Anamorphic Streak Flare (dual-band core + wide horizontal streak of thresholded highlights)
    let flare_buf = if flare > 1e-4 {
        let thresh = flare_threshold.clamp(0.15, 0.98);
        let mut hi = vec![[0.0f32; 3]; w * h];
        hi.par_chunks_exact_mut(w).enumerate().for_each(|(y, row)| {
            for (x, dst) in row.iter_mut().enumerate() {
                let c = base_rgb[y * w + x];
                let l = luminance(c[0], c[1], c[2]);
                let k = smoothstep(thresh - 0.08, (thresh + 0.14).min(1.0), l);
                *dst = [c[0] * k, c[1] * k, c[2] * k];
            }
        });
        let rx_core = (16.0 * s).round().clamp(4.0, 64.0) as usize;
        let rx_wide = (64.0 * s).round().clamp(10.0, 180.0) as usize;
        let ry = (1.5 * s).round().clamp(1.0, 6.0) as usize;
        let core = blur_rgb_anisotropic(&hi, w, h, rx_core, ry);
        let wide = blur_rgb_anisotropic(&hi, w, h, rx_wide, ry);
        let combined: Vec<[f32; 3]> = core
            .into_iter()
            .zip(wide)
            .map(|(a, b)| [a[0] * 0.65 + b[0] * 1.15, a[1] * 0.65 + b[1] * 1.15, a[2] * 0.65 + b[2] * 1.15])
            .collect();
        Some(combined)
    } else {
        None
    };

    let f_tint = match flare_tint {
        AnamorphicFlareTint::CobaltBlue => [0.24f32, 0.58, 1.00],
        AnamorphicFlareTint::WarmAmber => [1.00f32, 0.62, 0.20],
        AnamorphicFlareTint::Natural => [1.00f32, 1.00, 1.00],
    };

    let fy_center = focus_y.clamp(0.0, 1.0);

    frame
        .rgba
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let v = y as f32 / hf;
            let py = (2.0 * y as f32 - hf) / min_d;
            let blur_mask = if ts > 1e-4 {
                smoothstep(0.12, 0.44, (v - fy_center).abs()) * ts
            } else {
                0.0
            };
            for x in 0..w {
                let i = x * 4;
                let a = src[(y * w + x) * 4 + 3];
                if a == 0 {
                    continue;
                }
                let idx = y * w + x;
                let mut rgb = base_rgb[idx];

                // Apply tilt-shift selective focus blur
                if let Some(ref tb) = ts_blur {
                    let bpx = tb[idx];
                    rgb[0] += (bpx[0] - rgb[0]) * blur_mask;
                    rgb[1] += (bpx[1] - rgb[1]) * blur_mask;
                    rgb[2] += (bpx[2] - rgb[2]) * blur_mask;
                }

                // Apply Black Pro-Mist soft highlight bloom (screen blend preserves shadow contrast)
                if let Some(ref mb) = mist_buf {
                    let mpx = mb[idx];
                    let k = mist * 0.62;
                    rgb[0] = (rgb[0] + mpx[0] * k * (1.0 - rgb[0] * 0.55)).clamp(0.0, 1.0);
                    rgb[1] = (rgb[1] + mpx[1] * k * (1.0 - rgb[1] * 0.55)).clamp(0.0, 1.0);
                    rgb[2] = (rgb[2] + mpx[2] * k * (1.0 - rgb[2] * 0.55)).clamp(0.0, 1.0);
                }

                // Apply horizontal anamorphic streak flare
                if let Some(ref fb) = flare_buf {
                    let fpx = fb[idx];
                    let fl = luminance(fpx[0], fpx[1], fpx[2]);
                    let gain = flare * 1.35;
                    let (sr, sg, sb) = if flare_tint == AnamorphicFlareTint::Natural {
                        (fpx[0] * gain, fpx[1] * gain, fpx[2] * gain)
                    } else {
                        (fl * f_tint[0] * gain, fl * f_tint[1] * gain, fl * f_tint[2] * gain)
                    };
                    rgb[0] = (rgb[0] + sr * (1.0 - rgb[0] * 0.35)).clamp(0.0, 1.0);
                    rgb[1] = (rgb[1] + sg * (1.0 - rgb[1] * 0.35)).clamp(0.0, 1.0);
                    rgb[2] = (rgb[2] + sb * (1.0 - rgb[2] * 0.35)).clamp(0.0, 1.0);
                }

                // 9-blade overlapping mechanical variable iris aperture (optics/11_overlapping_blades_of_a_variable_iris.glsl)
                if iris < 0.995 {
                    let px = (2.0 * x as f32 - wf) / min_d;
                    let r = (px * px + py * py).sqrt();
                    let ang = py.atan2(px);
                    let sector = TAU / 9.0;
                    let open_r = iris * 1.48; // 1.48 clears diagonal corners of 16:9 frames
                    let pivot = 0.27 + 0.74 * iris;
                    let local_a = (ang - pivot).rem_euclid(sector) - 0.5 * sector;
                    let poly_d = r * local_a.cos() - open_r;
                    if poly_d > -0.02 {
                        let blade_mask = smoothstep(-0.018, 0.012, poly_d);
                        let circum = (open_r / (0.5 * sector).cos()).max(1e-4);
                        let turn = (open_r / r.max(circum)).clamp(0.0, 1.0).acos() - 0.5 * sector;
                        let sweep = (ang - pivot - turn - 0.13 * (r - circum).max(0.0)) / sector;
                        let leaf_x = sweep.rem_euclid(1.0);
                        let leaf_id = sweep.floor();
                        let sheen = 0.5 + 0.5 * (leaf_id * 0.698 + 0.62).cos();
                        let lip = smoothstep(0.006, 0.065, leaf_x);
                        let metal_r = (0.032 + 0.095 * sheen) * (0.72 + 0.28 * lip);
                        let metal_g = (0.042 + 0.105 * sheen) * (0.72 + 0.28 * lip);
                        let metal_b = (0.052 + 0.112 * sheen) * (0.72 + 0.28 * lip);
                        // Subtle inner bevel highlight along aperture rim
                        let rim_glint = (-poly_d.abs() * 95.0).exp() * 0.16;
                        rgb[0] = rgb[0] * (1.0 - blade_mask) + (metal_r + rim_glint) * blade_mask;
                        rgb[1] = rgb[1] * (1.0 - blade_mask) + (metal_g + rim_glint) * blade_mask;
                        rgb[2] = rgb[2] * (1.0 - blade_mask) + (metal_b + rim_glint) * blade_mask;
                    }
                }

                row[i] = to_u8(rgb[0]);
                row[i + 1] = to_u8(rgb[1]);
                row[i + 2] = to_u8(rgb[2]);
                row[i + 3] = a;
            }
        });
}

/// Cinema FX 3 — Film Noir Atmosphere (`VenetianBlinds`, `Searchlight`, `LightPillars`, `RainLens`, `LightLeak`).
/// Adapted from `volumes/06, 07, 31`, `wear/09`, and `liquids/05` (MIT).
#[allow(clippy::too_many_arguments)]
pub fn apply_noir_atmosphere(
    frame: &mut ImageFrame,
    mode: NoirAtmosphereMode,
    intensity: f32,
    scale: f32,
    angle: f32,
    warmth: f32,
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
    let warm = warmth.clamp(0.0, 1.0);
    let s = spatial_scale.max(0.05);
    let src = frame.rgba.clone();

    let total = total_frames.max(1) as f32;
    let phase = ((frame_index % total_frames.max(1)) as f32 / total) * TAU * speed.clamp(0.0, 4.0);
    let (sin_a, cos_a) = angle.to_radians().sin_cos();

    // Precompute vertical light pillar scatter map for LightPillars mode (volumes/31)
    let pillar_buf = if mode == NoirAtmosphereMode::LightPillars {
        let mut hi = vec![[0.0f32; 3]; w * h];
        hi.par_chunks_exact_mut(w).enumerate().for_each(|(y, row)| {
            for (x, dst) in row.iter_mut().enumerate() {
                let i = (y * w + x) * 4;
                let r = src[i] as f32 / 255.0;
                let g = src[i + 1] as f32 / 255.0;
                let b = src[i + 2] as f32 / 255.0;
                let l = luminance(r, g, b);
                let k = smoothstep(0.45, 0.88, l);
                *dst = [r * k, g * k, b * k];
            }
        });
        let rx = (2.0 * s).round().clamp(1.0, 8.0) as usize;
        let ry_core = (14.0 * sc * s).round().clamp(4.0, 48.0) as usize;
        let ry_tall = (52.0 * sc * s).round().clamp(8.0, 96.0) as usize;
        let core = blur_rgb_anisotropic(&hi, w, h, rx, ry_core);
        let tall = blur_rgb_anisotropic(&hi, w, h, rx, ry_tall);
        let combined: Vec<[f32; 3]> = core
            .into_iter()
            .zip(tall)
            .map(|(a, b)| [a[0] * 0.75 + b[0] * 1.25, a[1] * 0.75 + b[1] * 1.25, a[2] * 0.75 + b[2] * 1.25])
            .collect();
        Some(combined)
    } else {
        None
    };

    // Light temperature tint (cool moonlight/steel vs warm tungsten/amber)
    let lamp_col = [
        0.58 + 0.42 * warm,
        0.74 + 0.08 * warm,
        0.96 - 0.54 * warm,
    ];

    frame
        .rgba
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let yf = y as f32;
            let py = (2.0 * yf - hf) / min_d;
            let v = yf / hf;
            for x in 0..w {
                let xf = x as f32;
                let px = (2.0 * xf - wf) / min_d;
                let u = xf / wf;
                let i = x * 4;
                let si = (y * w + x) * 4;
                let a = src[si + 3];
                if a == 0 {
                    continue;
                }
                let mut r = src[si] as f32 / 255.0;
                let mut g = src[si + 1] as f32 / 255.0;
                let mut b = src[si + 2] as f32 / 255.0;

                match mode {
                    NoirAtmosphereMode::VenetianBlinds => {
                        // Angled slatted window projection + dusty noir room haze (volumes/06)
                        let qx = px * cos_a - py * sin_a;
                        let qy = px * sin_a + py * cos_a;
                        let slat_period = 0.26 / sc;
                        let sway = 0.035 * phase.sin();
                        let slat = ((qy + sway) / slat_period).rem_euclid(1.0);
                        let slat_lit = smoothstep(0.24, 0.34, slat) * (1.0 - smoothstep(0.76, 0.86, slat));
                        // Window frame mullion & soft aperture
                        let mullion = 1.0 - 0.65 * gauss((qx + 0.05) / 0.032);
                        let win_env = (1.0 - smoothstep(0.72, 1.05, qx.abs()))
                            * (1.0 - smoothstep(0.74, 1.05, qy.abs()));
                        let beam_mask = slat_lit * mullion * (0.28 + 0.72 * win_env);

                        let dust = fbm_2d(px * 2.8 + 0.15 * phase.cos(), py * 2.8 + 0.15 * phase.sin(), seed);
                        let shadow_dark = 1.0 - inten * 0.74 * (1.0 - beam_mask);
                        let haze_add = beam_mask * inten * (0.14 + 0.18 * dust);
                        r = (r * shadow_dark + lamp_col[0] * haze_add).clamp(0.0, 1.0);
                        g = (g * shadow_dark + lamp_col[1] * haze_add).clamp(0.0, 1.0);
                        b = (b * shadow_dark + lamp_col[2] * haze_add).clamp(0.0, 1.0);
                    }
                    NoirAtmosphereMode::Searchlight => {
                        // Dual sweeping volumetric searchlight cones cutting through billow haze (volumes/07)
                        let billow = fbm_2d(
                            px * (2.6 / sc) + 0.18 * phase.cos(),
                            py * (2.6 / sc) + 0.18 * phase.sin(),
                            seed,
                        );
                        let eval_cone = |ox: f32, oy: f32, aim_a: f32| -> f32 {
                            let vx = px - ox;
                            let vy = py - oy;
                            let dist = (vx * vx + vy * vy).sqrt().max(0.01);
                            let (sa, ca) = aim_a.sin_cos();
                            let align = (vx * ca + vy * sa) / dist;
                            let cone = 0.28 * smoothstep(0.90, 0.96, align)
                                + 0.72 * smoothstep(0.965, 0.996, align);
                            cone / (0.35 + dist * dist * 0.72)
                        };
                        let base_a = angle.to_radians();
                        let c1 = eval_cone(-1.35, -0.85, base_a * 0.4 + 0.55 + 0.34 * phase.sin());
                        let c2 = eval_cone(1.35, -0.85, PI - base_a * 0.4 - 0.55 + 0.30 * phase.cos());
                        let beams = ((c1 + c2 * 0.85) * (0.55 + 0.85 * billow)).clamp(0.0, 1.4);

                        let dim = 1.0 - inten * 0.48 * (1.0 - beams.clamp(0.0, 1.0));
                        let add = beams * inten * 0.46;
                        r = (r * dim + lamp_col[0] * add).clamp(0.0, 1.0);
                        g = (g * dim + lamp_col[1] * add).clamp(0.0, 1.0);
                        b = (b * dim + lamp_col[2] * add).clamp(0.0, 1.0);
                    }
                    NoirAtmosphereMode::LightPillars => {
                        // Vertical ice-crystal light pillars radiating from bright frame points (volumes/31)
                        if let Some(ref pb) = pillar_buf {
                            let ppx = pb[y * w + x];
                            let shimmer = 0.72
                                + 0.28
                                    * value_noise_2d(
                                        px * 22.0 + 0.55 * phase.cos(),
                                        py * 4.5 + 0.65 * phase.sin(),
                                        seed.wrapping_add(13),
                                    );
                            let gain = inten * 1.45 * shimmer;
                            r = (r + ppx[0] * lamp_col[0] * gain * (1.0 - r * 0.35)).clamp(0.0, 1.0);
                            g = (g + ppx[1] * lamp_col[1] * gain * (1.0 - g * 0.35)).clamp(0.0, 1.0);
                            b = (b + ppx[2] * lamp_col[2] * gain * (1.0 - b * 0.35)).clamp(0.0, 1.0);
                        }
                    }
                    NoirAtmosphereMode::RainLens => {
                        // Rain-cleaned drainage tracks + sliding refractive droplets on misty glass (wear/09 + liquids/05)
                        let rx = px / sc;
                        let ry = py / sc;
                        let coarse = fbm_2d(rx * 5.0, ry * 5.0, seed);
                        let haze = fbm_2d(rx * 2.8, ry * 1.4, seed.wrapping_add(7));
                        let mut clear = 0.0f32;
                        let mut closest_r = 10.0f32;
                        let mut drop_vx = 0.0f32;
                        let mut drop_vy = 0.0f32;

                        let col_pitch = 0.44;
                        let base_col = (rx / col_pitch + 0.5).floor() as i32;
                        for ci in -1..=1i32 {
                            let irow = base_col + ci;
                            let h0 = hash_2i(irow, 41, seed);
                            let h1 = hash_2i(irow, 47, seed);
                            let h2 = hash_2i(irow, 53, seed);
                            let center = irow as f32 * col_pitch + 0.18 * (h1 - 0.5);
                            // Seamless sliding droplet progress along vertical trail
                            let drop_y = -1.25 + ((h2 + (phase / TAU)) % 1.0) * 2.50;
                            let line_x = center
                                + 0.048 * (3.3 * ry + h0 * TAU).sin()
                                + 0.022 * (7.7 * ry + h1 * TAU).sin();
                            let width = 0.022 + 0.024 * h0;
                            let d_track = (rx - line_x).abs() - width;
                            // Clear wake ABOVE the falling drop (ry < drop_y in screen coords where y grows down)
                            let behind_drop = 1.0 - smoothstep(drop_y - 0.06, drop_y + 0.02, ry);
                            let wake_fade = smoothstep(drop_y - 1.35, drop_y - 0.20, ry);
                            clear = clear.max(
                                behind_drop * (0.45 + 0.55 * wake_fade) * (1.0 - smoothstep(-0.008, 0.008, d_track)),
                            );

                            let drop_cx = center
                                + 0.048 * (3.3 * drop_y + h0 * TAU).sin()
                                + 0.022 * (7.7 * drop_y + h1 * TAU).sin();
                            let dvx = (rx - drop_cx) / (width * 1.38);
                            let dvy = (ry - drop_y) / (width * 1.95);
                            let dr = (dvx * dvx + dvy * dvy).sqrt();
                            if dr < closest_r {
                                closest_r = dr;
                                drop_vx = dvx;
                                drop_vy = dvy;
                            }
                        }

                        // Small pinned rain beads in dusty interstices
                        let cell_x = (rx * 9.5).floor() as i32;
                        let cell_y = (ry * 9.5).floor() as i32;
                        let fx = (rx * 9.5).rem_euclid(1.0) - 0.5
                            - 0.52 * (hash_2i(cell_x, cell_y, seed.wrapping_add(19)) - 0.5);
                        let fy = (ry * 9.5).rem_euclid(1.0) - 0.5
                            - 0.52 * (hash_2i(cell_x + 7, cell_y + 13, seed.wrapping_add(23)) - 0.5);
                        let bead_r = 0.06 + 0.16 * hash_2i(cell_x + 3, cell_y + 11, seed.wrapping_add(31)).powi(2);
                        let bead_d = (fx * fx + fy * fy).sqrt() / bead_r;
                        let is_bead = (1.0 - smoothstep(0.75, 1.08, bead_d))
                            * smoothstep(0.55, 0.80, hash_2i(cell_x + 17, cell_y + 5, seed.wrapping_add(37)))
                            * (1.0 - clear);

                        // Misty condensation veil wiped clean along drainage tracks
                        let mist_veil = inten * (0.28 + 0.24 * haze + 0.12 * coarse) * (1.0 - clear * 0.92);
                        let mist_col = [0.62 + 0.12 * warm, 0.66 + 0.04 * warm, 0.70 - 0.08 * warm];
                        r = r * (1.0 - mist_veil) + mist_col[0] * mist_veil;
                        g = g * (1.0 - mist_veil) + mist_col[1] * mist_veil;
                        b = b * (1.0 - mist_veil) + mist_col[2] * mist_veil;

                        // Pinned micro-beads refract slightly & catch glint
                        if is_bead > 1e-3 {
                            let refr = sample_rgba_bilinear(&src, w, h, xf - fx * 28.0 * s, yf - fy * 28.0 * s);
                            let glint = gauss(((fx + 0.03).powi(2) + (fy + 0.03).powi(2)).sqrt() / 0.05) * 0.45;
                            let bw = is_bead * inten * 0.85;
                            r = r * (1.0 - bw) + (refr[0] + glint).clamp(0.0, 1.0) * bw;
                            g = g * (1.0 - bw) + (refr[1] + glint).clamp(0.0, 1.0) * bw;
                            b = b * (1.0 - bw) + (refr[2] + glint).clamp(0.0, 1.0) * bw;
                        }

                        // Large sliding refractive lens drop
                        if closest_r < 1.05 {
                            let in_drop = 1.0 - smoothstep(0.88, 1.03, closest_r);
                            let refr = sample_rgba_bilinear(
                                &src,
                                w,
                                h,
                                xf - drop_vx * 26.0 * sc * s,
                                yf - drop_vy * 32.0 * sc * s,
                            );
                            let spec = gauss(
                                (((drop_vx + 0.30) * 0.75).powi(2) + ((drop_vy + 0.35) * 1.25).powi(2)).sqrt()
                                    / 0.22,
                            ) * 0.72;
                            let rim = gauss((closest_r - 0.86) / 0.10) * 0.25;
                            let dw = in_drop * (0.45 + 0.55 * inten);
                            r = r * (1.0 - dw) + (refr[0] * 0.92 + spec + rim).clamp(0.0, 1.0) * dw;
                            g = g * (1.0 - dw) + (refr[1] * 0.95 + spec + rim).clamp(0.0, 1.0) * dw;
                            b = b * (1.0 - dw) + (refr[2] * 0.98 + spec + rim).clamp(0.0, 1.0) * dw;
                        }
                    }
                    NoirAtmosphereMode::LightLeak => {
                        // Organic animated analog 35mm light leaks & end-of-roll burn glow
                        let qx = (u - 0.5) * cos_a - (v - 0.5) * sin_a + 0.5;
                        let qy = (u - 0.5) * sin_a + (v - 0.5) * cos_a + 0.5;
                        let n1 = fbm_2d(qx * (2.6 / sc) + 0.4 * phase.cos(), qy * (1.8 / sc) + 0.4 * phase.sin(), seed);
                        let n2 = fbm_2d(qx * (4.2 / sc) - 0.3 * phase.sin(), qy * (3.2 / sc) + 0.3 * phase.cos(), seed.wrapping_add(29));
                        let edge_l = (-(qx * (1.9 / sc)).powi(2)).exp() * (0.45 + 0.85 * n1);
                        let edge_r = (-((1.0 - qx) * (2.2 / sc)).powi(2)).exp() * (0.40 + 0.90 * n2);
                        let pulse = 0.68 + 0.32 * phase.sin();

                        let leak1 = edge_l * inten * pulse;
                        let leak2 = edge_r * inten * (0.68 + 0.32 * phase.cos());
                        // Classic orange-red-magenta film-gate leak palette shifted by warmth
                        let lr = leak1 * (1.05 + 0.10 * warm) + leak2 * (0.95 - 0.10 * warm);
                        let lg = leak1 * (0.36 + 0.28 * warm) + leak2 * (0.18 + 0.14 * warm);
                        let lb = leak1 * (0.08 + 0.12 * (1.0 - warm)) + leak2 * (0.52 * (1.0 - warm) + 0.12);

                        // Screen blend adds organic film exposure burn without harsh clipping
                        r = 1.0 - (1.0 - r) * (1.0 - lr.clamp(0.0, 0.92));
                        g = 1.0 - (1.0 - g) * (1.0 - lg.clamp(0.0, 0.92));
                        b = 1.0 - (1.0 - b) * (1.0 - lb.clamp(0.0, 0.92));
                    }
                }

                row[i] = to_u8(r);
                row[i + 1] = to_u8(g);
                row[i + 2] = to_u8(b);
            }
        });
}

/// Cinema FX 4 — Heat Haze & Surface Fracture (`SchlierenHaze`, `ShatteredGlass`, `KintsugiGold`).
/// Adapted from `thermal/07_thermal_schlieren_mirage_plume.glsl`,
/// `ceramics/07_laminated_safety_glass_spiderweb.glsl`, and `ceramics/03_kintsugi_gold_lacquer_seam.glsl` (MIT).
#[allow(clippy::too_many_arguments)]
pub fn apply_heat_fracture(
    frame: &mut ImageFrame,
    mode: HeatFractureMode,
    amount: f32,
    scale: f32,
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
    let s = spatial_scale.max(0.05);
    let src = frame.rgba.clone();

    let total = total_frames.max(1) as f32;
    let phase = ((frame_index % total_frames.max(1)) as f32 / total) * TAU * speed.clamp(0.0, 4.0);

    // Deterministic impact point for ShatteredGlass
    let imp_x = (hash_2i(1, 7, seed) - 0.5) * 0.72;
    let imp_y = (hash_2i(2, 13, seed) - 0.5) * 0.62;

    // 7 deterministic Kintsugi Voronoi shard seeds covering the frame
    let mut k_seeds = [(0.0f32, 0.0f32); 7];
    for (idx, slot) in k_seeds.iter_mut().enumerate() {
        let a = (idx as f32 / 7.0) * TAU + hash_2i(idx as i32, 3, seed) * 0.65;
        let rad = if idx == 0 {
            0.12 * hash_2i(0, 9, seed)
        } else {
            0.48 + 0.42 * hash_2i(idx as i32, 17, seed)
        };
        *slot = (a.cos() * rad, a.sin() * rad);
    }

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

                match mode {
                    HeatFractureMode::SchlierenHaze => {
                        // Buoyant rising convective temperature field -> refractive-index gradient (thermal/07)
                        let eval_temp = |qx: f32, qy: f32| -> f32 {
                            // Seamless circular noise sampling so heat ripples loop with zero jump
                            let ox = 0.65 * phase.cos();
                            let oy = 0.65 * phase.sin();
                            let n1 = fbm_2d(qx * (3.2 / sc) + ox, qy * (2.2 / sc) + oy, seed);
                            let wave = 0.5
                                + 0.5
                                    * (qy * (10.5 / sc) + phase + n1 * 5.2 + (qx * 4.0).sin()).sin();
                            let n2 = fbm_2d(
                                qx * (6.2 / sc) - oy + n1 * 1.1,
                                qy * (4.4 / sc) + ox + n1 * 1.1,
                                seed.wrapping_add(23),
                            );
                            n1 * 0.42 + n2 * 0.38 + wave * 0.20
                        };
                        let eps = 0.018;
                        let t0 = eval_temp(px, py);
                        let gx = (eval_temp(px + eps, py) - t0) / eps;
                        let gy = (eval_temp(px, py + eps) - t0) / eps;
                        let disp = amt * 4.5 * s;
                        let dx = -gx * disp;
                        let dy = -gy * disp;

                        // Slight chromatic dispersion across steep mirage gradients
                        let sr = sample_rgba_bilinear(&src, w, h, xf + dx * 1.14, yf + dy * 1.14)[0];
                        let sg = sample_rgba_bilinear(&src, w, h, xf + dx, yf + dy)[1];
                        let sb = sample_rgba_bilinear(&src, w, h, xf + dx * 0.86, yf + dy * 0.86)[2];
                        row[i] = to_u8(sr);
                        row[i + 1] = to_u8(sg);
                        row[i + 2] = to_u8(sb);
                    }
                    HeatFractureMode::ShatteredGlass => {
                        // Radial spokes + concentric spiderweb fracture rings + crushed Voronoi core (ceramics/07)
                        let dx = (px - imp_x) / sc;
                        let dy = (py - imp_y) / sc;
                        let r = (dx * dx + dy * dy).sqrt();
                        let ang = dy.atan2(dx);
                        let max_r = 0.65 + 1.15 * amt;

                        // 16 irregular radial fracture spokes
                        let n_spokes = 16.0;
                        let spoke_f = ((ang + PI) / TAU) * n_spokes;
                        let spoke_id = spoke_f.floor() as i32;
                        let spoke_jitter = 0.34 * (hash_2i(spoke_id, 5, seed) - 0.5);
                        let kink = 0.045 * (fbm_2d(r * 7.5, spoke_id as f32 * 3.1, seed) - 0.5);
                        let d_spoke = ((spoke_f.rem_euclid(1.0) - 0.5 + spoke_jitter + kink).abs()
                            * (TAU / n_spokes))
                            * r;

                        // Concentric spiderweb rings (tighter near impact core, widening outward)
                        let ring_coord = r.max(0.015).ln() * 4.4 + 0.45 * hash_2i(spoke_id, 19, seed);
                        let ring_id = ring_coord.floor() as i32;
                        let ring_wobble = 0.14 * (value_noise_2d(ang * 3.0, ring_id as f32, seed.wrapping_add(11)) - 0.5);
                        let d_ring = ((ring_coord.rem_euclid(1.0) - 0.5 + ring_wobble).abs()) * (r * 0.24);

                        let crack_d = d_spoke.min(d_ring);
                        let extent = 1.0 - smoothstep(max_r * 0.72, max_r, r);
                        let core_crush = (1.0 - smoothstep(0.03, 0.14 * (0.4 + 0.6 * amt), r)) * amt;

                        // Per-shard refractive shift & tilt
                        let shard_rx = (hash_2i(spoke_id, ring_id, seed.wrapping_add(41)) - 0.5) * 2.0;
                        let shard_ry = (hash_2i(spoke_id + 13, ring_id + 7, seed.wrapping_add(59)) - 0.5) * 2.0;
                        let shift = amt * extent * 10.5 * s;
                        let refr = sample_rgba_bilinear(
                            &src,
                            w,
                            h,
                            xf + shard_rx * shift,
                            yf + shard_ry * shift,
                        );

                        let crack_line = (-crack_d / (0.0038 + 0.0025 * amt)).exp() * extent;
                        let side_glint = (-((crack_d - 0.005).abs()) / 0.0045).exp() * extent;
                        let shadow = 1.0 - crack_line * 0.48 * amt;
                        let spec = (side_glint * 0.78 + core_crush * 0.85) * amt;

                        row[i] = to_u8(refr[0] * shadow + spec * 0.94);
                        row[i + 1] = to_u8(refr[1] * shadow + spec * 0.97);
                        row[i + 2] = to_u8(refr[2] * shadow + spec * 1.00);
                    }
                    HeatFractureMode::KintsugiGold => {
                        // Domain-warped organic stoneware fracture seams filled with 24k brushed gold lacquer (ceramics/03)
                        let qx = px / sc;
                        let qy = py / sc;
                        let w1x = ((qy * 3.8 + 0.65).sin() + 0.45 * (qx * 5.2 - 0.9).cos()) * 0.062;
                        let w1y = ((qx * 4.1 - 0.45).cos() + 0.45 * (qy * 4.9 + 1.1).sin()) * 0.062;
                        let w2x = (value_noise_2d(qx * 6.2 + 3.1, qy * 6.2 + 7.4, seed) - 0.5) * 0.068;
                        let w2y = (value_noise_2d(qx * 6.2 + 17.8, qy * 6.2 + 2.3, seed.wrapping_add(7)) - 0.5) * 0.068;
                        let wx = qx + w1x + w2x;
                        let wy = qy + w1y + w2y;

                        // Distance to nearest Voronoi bisector between shards
                        let mut d1 = 1e9f32;
                        let mut d2 = 1e9f32;
                        let mut best_id = 0usize;
                        for (idx, &(sx, sy)) in k_seeds.iter().enumerate() {
                            let d = ((wx - sx).powi(2) + (wy - sy).powi(2)).sqrt();
                            if d < d1 {
                                d2 = d1;
                                d1 = d;
                                best_id = idx;
                            } else if d < d2 {
                                d2 = d;
                            }
                        }
                        let seam_d = (d2 - d1) * 0.5;
                        let seam_w = 0.008 + 0.022 * amt;

                        // Subtle per-shard height/position shift
                        let sx_off = (hash_2i(best_id as i32, 31, seed) - 0.5) * amt * 5.0 * s;
                        let sy_off = (hash_2i(best_id as i32, 47, seed) - 0.5) * amt * 5.0 * s;
                        let base = sample_rgba_bilinear(&src, w, h, xf + sx_off, yf + sy_off);

                        // Dark urushi lacquer lip bordering the raised molten 24k gold seam
                        let lip = (-((seam_d - seam_w).abs()) / (seam_w * 0.45)).exp();
                        let gold_mask = 1.0 - smoothstep(seam_w * 0.45, seam_w * 1.15, seam_d);

                        let mut r = base[0] * (1.0 - 0.48 * lip * amt);
                        let mut g = base[1] * (1.0 - 0.48 * lip * amt);
                        let mut b = base[2] * (1.0 - 0.48 * lip * amt);

                        if gold_mask > 1e-3 {
                            let sheen_n = fbm_2d(qx * 24.0, qy * 24.0, seed.wrapping_add(89));
                            let ridge = (1.0 - (seam_d / seam_w.max(1e-4)).clamp(0.0, 1.0)).powi(2);
                            let spec = 0.65 + 0.55 * ridge + 0.30 * (sheen_n - 0.45);
                            let gold_r = (0.94 * spec).clamp(0.0, 1.0);
                            let gold_g = (0.74 * spec).clamp(0.0, 1.0);
                            let gold_b = (0.24 * spec + 0.10 * ridge).clamp(0.0, 1.0);
                            r = r * (1.0 - gold_mask) + gold_r * gold_mask;
                            g = g * (1.0 - gold_mask) + gold_g * gold_mask;
                            b = b * (1.0 - gold_mask) + gold_b * gold_mask;
                        }

                        row[i] = to_u8(r);
                        row[i + 1] = to_u8(g);
                        row[i + 2] = to_u8(b);
                    }
                }
            }
        });
}

/// Cinema FX 5 — Macro Display & Fiber Optics (`FiberOptic`, `TrinitronGrille`, `OledPentile`,
/// `EInkStipple`, `DichroicGlass`).
/// Adapted from `electronics/01, 02, 05, 10` and `ceramics/08` (MIT).
pub fn apply_display_optics(
    frame: &mut ImageFrame,
    mode: DisplayOpticsMode,
    pitch: f32,
    intensity: f32,
    angle: f32,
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
    let p_px = (pitch.clamp(4.0, 32.0) * s).max(2.0);
    let src = frame.rgba.clone();
    let (sin_a, cos_a) = angle.to_radians().sin_cos();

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
                let r0 = src[si] as f32 / 255.0;
                let g0 = src[si + 1] as f32 / 255.0;
                let b0 = src[si + 2] as f32 / 255.0;

                let (tr, tg, tb) = match mode {
                    DisplayOpticsMode::FiberOptic => {
                        // Hexagonal close-packed coherent glass fiber-optic faceplate bundle (electronics/10)
                        let s_hex = p_px;
                        let h_y = s_hex * 0.866_025_4;
                        let row_i = (yf / h_y).floor();
                        let mut best_d2 = 1e9f32;
                        let mut best_cx = xf;
                        let mut best_cy = yf;
                        for dr in -1..=1 {
                            let r_idx = row_i + dr as f32;
                            let x_off = if (r_idx.rem_euclid(2.0)) >= 0.5 {
                                0.5 * s_hex
                            } else {
                                0.0
                            };
                            let col_i = ((xf - x_off) / s_hex).floor();
                            for dc in -1..=1 {
                                let cx = (col_i + dc as f32 + 0.5) * s_hex + x_off;
                                let cy = (r_idx + 0.5) * h_y;
                                let d2 = (xf - cx).powi(2) + (yf - cy).powi(2);
                                if d2 < best_d2 {
                                    best_d2 = d2;
                                    best_cx = cx;
                                    best_cy = cy;
                                }
                            }
                        }
                        let dist_n = best_d2.sqrt() / (0.5 * s_hex);
                        // Coherent core carries fiber-averaged color; outer cladding is dark EMA glass
                        let core = sample_rgba_bilinear(&src, w, h, best_cx, best_cy);
                        let core_mask = 1.0 - smoothstep(0.68, 0.94, dist_n);
                        let glass_dome = 0.78 + 0.34 * (1.0 - dist_n * dist_n).max(0.0).sqrt();
                        let rim = gauss((dist_n - 0.86) / 0.12) * 0.08;
                        (
                            (core[0] * glass_dome * core_mask + rim).clamp(0.0, 1.0),
                            (core[1] * glass_dome * core_mask + rim * 1.05).clamp(0.0, 1.0),
                            (core[2] * glass_dome * core_mask + rim * 1.08).clamp(0.0, 1.0),
                        )
                    }
                    DisplayOpticsMode::TrinitronGrille => {
                        // Sony Trinitron vertical R/G/B aperture grille phosphor stripes + damper wires (electronics/02)
                        let cell_x = (xf / p_px).floor() * p_px + 0.5 * p_px;
                        let cell_y = (yf / (p_px * 0.85)).floor() * (p_px * 0.85) + 0.425 * p_px;
                        let sampled = sample_rgba_bilinear(&src, w, h, cell_x, cell_y);
                        let u = (xf / p_px).rem_euclid(1.0);
                        let v_scan = (yf / (p_px * 0.85)).rem_euclid(1.0);

                        let stripe = |center: f32| -> f32 {
                            1.0 - smoothstep(0.10, 0.17, (u - center).abs())
                        };
                        let scan_env = 0.58 + 0.42 * (1.0 - smoothstep(0.32, 0.49, (v_scan - 0.5).abs()));
                        // Iconic Trinitron horizontal stabilizing damper wires at 1/3 and 2/3 screen height
                        let y_norm = yf / hf;
                        let wire = 1.0
                            - 0.45 * (gauss((y_norm - 0.333) / 0.0022) + gauss((y_norm - 0.667) / 0.0022));

                        let gain = 1.75 * scan_env * wire;
                        (
                            (sampled[0] * (0.14 + stripe(0.167) * gain)).clamp(0.0, 1.0),
                            (sampled[1] * (0.14 + stripe(0.500) * gain)).clamp(0.0, 1.0),
                            (sampled[2] * (0.14 + stripe(0.833) * gain)).clamp(0.0, 1.0),
                        )
                    }
                    DisplayOpticsMode::OledPentile => {
                        // Diamond RGBG PenTile OLED subpixel emitters on pure black matrix (electronics/01)
                        let cx_i = (xf / p_px).floor() as i32;
                        let cy_i = (yf / p_px).floor() as i32;
                        let u = (xf / p_px).rem_euclid(1.0) - 0.5;
                        let v = (yf / p_px).rem_euclid(1.0) - 0.5;
                        let sampled = sample_rgba_bilinear(
                            &src,
                            w,
                            h,
                            (cx_i as f32 + 0.5) * p_px,
                            (cy_i as f32 + 0.5) * p_px,
                        );
                        let parity = (cx_i + cy_i).rem_euclid(2) == 0;
                        let d_diamond = |ox: f32, oy: f32, rad: f32| -> f32 {
                            let dd = (u - ox).abs() + (v - oy).abs();
                            1.0 - smoothstep(rad * 0.65, rad, dd)
                        };
                        let g_top = d_diamond(0.0, -0.25, 0.24);
                        let g_bot = d_diamond(0.0, 0.25, 0.24);
                        let rb_left = d_diamond(-0.26, 0.0, 0.28);
                        let rb_right = d_diamond(0.26, 0.0, 0.28);
                        let r_m = if parity { rb_left } else { rb_right };
                        let b_m = if parity { rb_right } else { rb_left };
                        let g_m = g_top.max(g_bot);
                        (
                            (sampled[0] * (0.06 + r_m * 1.85)).clamp(0.0, 1.0),
                            (sampled[1] * (0.06 + g_m * 1.55)).clamp(0.0, 1.0),
                            (sampled[2] * (0.06 + b_m * 1.85)).clamp(0.0, 1.0),
                        )
                    }
                    DisplayOpticsMode::EInkStipple => {
                        // Electrophoretic E-Ink circular microcapsules on warm matte parchment (electronics/05)
                        let cap = (p_px * 0.62).max(2.0);
                        let ix = (xf / cap).floor() as i32;
                        let iy = (yf / cap).floor() as i32;
                        let u = (xf / cap).rem_euclid(1.0) - 0.5;
                        let v = (yf / cap).rem_euclid(1.0) - 0.5;
                        let jx = (hash_2i(ix, iy, 911) - 0.5) * 0.16;
                        let jy = (hash_2i(ix + 13, iy + 7, 919) - 0.5) * 0.16;
                        let d = ((u - jx).powi(2) + (v - jy).powi(2)).sqrt();
                        let sampled = sample_rgba_bilinear(
                            &src,
                            w,
                            h,
                            (ix as f32 + 0.5) * cap,
                            (iy as f32 + 0.5) * cap,
                        );
                        let lum = luminance(sampled[0], sampled[1], sampled[2]);
                        // 16-level E-Ink electrophoretic quantization + capsule rim wall
                        let q = ((lum * 15.0 + (hash_2i(ix, iy, 929) - 0.5) * 0.65).round() / 15.0)
                            .clamp(0.0, 1.0);
                        let rim = smoothstep(0.36, 0.52, d);
                        let paper_v = 0.14 + 0.78 * q - 0.08 * rim;
                        (
                            (paper_v * 0.99).clamp(0.0, 1.0),
                            (paper_v * 0.98).clamp(0.0, 1.0),
                            (paper_v * 0.93).clamp(0.0, 1.0),
                        )
                    }
                    DisplayOpticsMode::DichroicGlass => {
                        // Physically based 4th-order thin-film dielectric stopband: R(lam) = sin^4(PI * opd / lam) (ceramics/08)
                        let qx = px * cos_a - py * sin_a;
                        let qy = px * sin_a + py * cos_a;
                        let lum = luminance(r0, g0, b0);
                        let wave = 0.28 * (qx * 3.4 + 0.4).sin() + 0.20 * (qy * 4.1 - 0.5).cos();
                        let opd = 460.0 + (0.45 * qx + 0.30 * qy + wave + lum * 0.85) * (240.0 + p_px * 12.0);
                        let stopband = |lam: f32| -> f32 {
                            let sn = (PI * opd / lam).sin();
                            let s2 = sn * sn;
                            s2 * s2
                        };
                        let rr = stopband(630.0);
                        let rg = stopband(532.0);
                        let rb = stopband(465.0);
                        // Energy-conserving reflection vs complementary transmission blend
                        let trans_r = r0 * (1.0 - 0.58 * rr) + rr * (0.28 + 0.62 * lum);
                        let trans_g = g0 * (1.0 - 0.58 * rg) + rg * (0.28 + 0.62 * lum);
                        let trans_b = b0 * (1.0 - 0.58 * rb) + rb * (0.28 + 0.62 * lum);
                        (
                            trans_r.clamp(0.0, 1.0),
                            trans_g.clamp(0.0, 1.0),
                            trans_b.clamp(0.0, 1.0),
                        )
                    }
                };

                row[i] = to_u8(r0 + (tr - r0) * inten);
                row[i + 1] = to_u8(g0 + (tg - g0) * inten);
                row[i + 2] = to_u8(b0 + (tb - b0) * inten);
            }
        });
}
