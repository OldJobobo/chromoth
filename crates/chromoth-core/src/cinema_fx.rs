//! Cinema & Film Lab: 35mm/16mm Film Stock + `.cube` 3D LUTs, Anamorphic Lens & Mechanical Iris,
//! Film Noir Atmosphere & Rain-on-Lens, Schlieren Heat Haze / Shattered Glass / Kintsugi,
//! Macro Display & Fiber Optics, and the Camera Motion Stage.
//!
//! Optical, atmospheric, fracture, and display formulas adapted from Gökay Aydoğan's
//! `glsl-studies` (MIT License) and ported to resolution-independent, Rayon-parallelized 2D Rust.

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

use rayon::prelude::*;

use crate::palette::luminance;
use crate::pipeline::read_regular_file_bounded;
use crate::print_fx::{fbm_2d, hash_2i, sample_rgba_bilinear, smoothstep, value_noise_2d};
use crate::types::{
    AnamorphicFlareTint, CameraConfig, DisplayOpticsMode, FilmGateFormat, FilmStockLook,
    HeatFractureMode, ImageFrame, NoirAtmosphereMode,
};

/// Hard safety limit for `.cube` 3D LUT text payloads (4 MiB comfortably holds 65^3 LUTs
/// while fitting well inside the 16 MiB `.chromoth` project manifest budget after JSON escaping).
pub const MAX_LUT_CUBE_BYTES: usize = 4 * 1024 * 1024;

#[inline]
fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[inline]
fn gauss(x: f32) -> f32 {
    (-x * x).exp()
}

/// Filmic highlight-preserving soft screen blend: adds radiant optical energy without
/// flat-clipping broad bright details to solid white.
#[inline]
fn soft_screen(base: f32, add: f32) -> f32 {
    if add <= 0.0 {
        return base.clamp(0.0, 1.0);
    }
    let b = base.clamp(0.0, 1.0);
    let shoulder = add / (1.0 + add * 1.15);
    (b + (1.0 - b) * shoulder).clamp(0.0, 1.0)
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
    /// Reads and validates a `.cube` 3D LUT from a regular file on disk with a nonblocking open
    /// and strict streaming byte cap.
    pub fn read_cube_file(path: &Path) -> Result<(Self, String), String> {
        let bytes = read_regular_file_bounded(path, MAX_LUT_CUBE_BYTES as u64)?;
        let text = String::from_utf8(bytes)
            .map_err(|e| format!("LUT .cube file is not valid UTF-8: {e}"))?;
        let parsed = Self::parse_cube(&text)?;
        Ok((parsed, text))
    }

    /// Parses a standard Adobe / DaVinci `.cube` 3D LUT text file with strict bounds validation.
    pub fn parse_cube(text: &str) -> Result<Self, String> {
        if text.len() > MAX_LUT_CUBE_BYTES {
            return Err(format!(
                "LUT .cube text exceeds {} MiB safety limit",
                MAX_LUT_CUBE_BYTES / (1024 * 1024)
            ));
        }
        let mut size: Option<usize> = None;
        let mut expected_cap: usize = 65 * 65 * 65;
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
            if first.eq_ignore_ascii_case("TITLE") {
                continue;
            }
            if first.eq_ignore_ascii_case("LUT_1D_SIZE") {
                return Err("1D .cube LUTs are not supported (expected LUT_3D_SIZE)".to_string());
            }
            if first.eq_ignore_ascii_case("LUT_3D_SIZE") {
                if size.is_some() {
                    return Err("Duplicate LUT_3D_SIZE header in .cube file".to_string());
                }
                let n = parts
                    .next()
                    .ok_or_else(|| "Missing LUT_3D_SIZE value".to_string())?
                    .parse::<usize>()
                    .map_err(|e| format!("Invalid LUT_3D_SIZE: {e}"))?;
                if !(2..=65).contains(&n) {
                    return Err(format!("Unsupported LUT_3D_SIZE {n} (expected 2..=65)"));
                }
                let expected = n * n * n;
                if data.len() > expected {
                    return Err(format!(
                        ".cube entry count exceeds LUT_3D_SIZE^3 ({expected})"
                    ));
                }
                size = Some(n);
                expected_cap = expected;
                data.reserve(expected.saturating_sub(data.len()));
                continue;
            }
            if first.eq_ignore_ascii_case("DOMAIN_MIN") {
                let r = parts
                    .next()
                    .ok_or_else(|| "Incomplete DOMAIN_MIN".to_string())?
                    .parse::<f32>()
                    .map_err(|e| format!("Invalid DOMAIN_MIN R: {e}"))?;
                let g = parts
                    .next()
                    .ok_or_else(|| "Incomplete DOMAIN_MIN".to_string())?
                    .parse::<f32>()
                    .map_err(|e| format!("Invalid DOMAIN_MIN G: {e}"))?;
                let b = parts
                    .next()
                    .ok_or_else(|| "Incomplete DOMAIN_MIN".to_string())?
                    .parse::<f32>()
                    .map_err(|e| format!("Invalid DOMAIN_MIN B: {e}"))?;
                if !(r.is_finite() && g.is_finite() && b.is_finite()) {
                    return Err("Non-finite DOMAIN_MIN in .cube file".to_string());
                }
                domain_min = [r, g, b];
                continue;
            }
            if first.eq_ignore_ascii_case("DOMAIN_MAX") {
                let r = parts
                    .next()
                    .ok_or_else(|| "Incomplete DOMAIN_MAX".to_string())?
                    .parse::<f32>()
                    .map_err(|e| format!("Invalid DOMAIN_MAX R: {e}"))?;
                let g = parts
                    .next()
                    .ok_or_else(|| "Incomplete DOMAIN_MAX".to_string())?
                    .parse::<f32>()
                    .map_err(|e| format!("Invalid DOMAIN_MAX G: {e}"))?;
                let b = parts
                    .next()
                    .ok_or_else(|| "Incomplete DOMAIN_MAX".to_string())?
                    .parse::<f32>()
                    .map_err(|e| format!("Invalid DOMAIN_MAX B: {e}"))?;
                if !(r.is_finite() && g.is_finite() && b.is_finite()) {
                    return Err("Non-finite DOMAIN_MAX in .cube file".to_string());
                }
                domain_max = [r, g, b];
                continue;
            }
            let r = first
                .parse::<f32>()
                .map_err(|_| format!("Unexpected token '{first}' in .cube file"))?;
            let g = parts
                .next()
                .ok_or_else(|| "Incomplete RGB triplet in .cube file".to_string())?
                .parse::<f32>()
                .map_err(|e| format!("Invalid RGB green value in .cube file: {e}"))?;
            let b = parts
                .next()
                .ok_or_else(|| "Incomplete RGB triplet in .cube file".to_string())?
                .parse::<f32>()
                .map_err(|e| format!("Invalid RGB blue value in .cube file: {e}"))?;
            if !(r.is_finite() && g.is_finite() && b.is_finite()) {
                return Err("Non-finite RGB value in .cube file".to_string());
            }
            if data.len() >= expected_cap {
                return Err(format!(
                    ".cube entry count exceeds LUT_3D_SIZE^3 ({expected_cap})"
                ));
            }
            data.push([r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0)]);
        }

        for ch in 0..3 {
            if domain_max[ch] <= domain_min[ch] + 1e-6 {
                return Err(format!(
                    "Invalid .cube domain on channel {ch}: DOMAIN_MIN ({}) must be < DOMAIN_MAX ({})",
                    domain_min[ch], domain_max[ch]
                ));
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

pub(crate) fn cached_cube_lut_with_hash(cube_text: &str) -> Option<(u64, Arc<Lut3D>)> {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    cube_text.hash(&mut hasher);
    let key = hasher.finish();
    let cache = LUT_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(entry) = guard.get(&key) {
            return entry.clone().map(|l| (key, l));
        }
    }
    let parsed = Lut3D::parse_cube(cube_text).ok().map(Arc::new);
    if let Ok(mut guard) = cache.lock() {
        if guard.len() > 24 {
            guard.clear();
        }
        guard.insert(key, parsed.clone());
    }
    parsed.map(|l| (key, l))
}

fn cached_cube_lut(cube_text: &str) -> Option<Arc<Lut3D>> {
    cached_cube_lut_with_hash(cube_text).map(|(_, l)| l)
}

/// Fast O(W*H) separable 2-pass RGB float box blur (`rx`, `ry` independent for anisotropic streaks
/// & vertical light pillars, using O(W) row-major vertical rolling sums so 4K pillars stay fast).
fn blur_rgb_anisotropic(src: &[[f32; 3]], w: usize, h: usize, rx: usize, ry: usize) -> Vec<[f32; 3]> {
    if (rx == 0 && ry == 0) || w == 0 || h == 0 {
        return src.to_vec();
    }
    let rx = rx.min(w.saturating_mul(2).max(1)).min(512);
    let ry = ry.min(h.saturating_mul(2).max(1)).min(512);
    let mut cur = src.to_vec();
    let mut tmp = vec![[0.0f32; 3]; w * h];
    let mut col_acc = vec![[0.0f32; 3]; w];

    for _ in 0..2 {
        // Horizontal O(W*H) sliding window
        if rx > 0 {
            let win = (2 * rx + 1) as f32;
            tmp.par_chunks_exact_mut(w).enumerate().for_each(|(y, row)| {
                let srow = &cur[y * w..(y + 1) * w];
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

        // Vertical O(W*H) row-major rolling sum (cache-friendly, constant cost per pixel regardless of ry)
        if ry > 0 {
            let win = (2 * ry + 1) as f32;
            let inv = 1.0 / win;
            for acc in &mut col_acc {
                *acc = [0.0, 0.0, 0.0];
            }
            for dy in -(ry as isize)..=(ry as isize) {
                let sy = dy.clamp(0, (h - 1) as isize) as usize;
                let srow = &tmp[sy * w..(sy + 1) * w];
                for x in 0..w {
                    col_acc[x][0] += srow[x][0];
                    col_acc[x][1] += srow[x][1];
                    col_acc[x][2] += srow[x][2];
                }
            }
            for x in 0..w {
                cur[x] = [col_acc[x][0] * inv, col_acc[x][1] * inv, col_acc[x][2] * inv];
            }
            for y in 1..h {
                let add_y = (y + ry).min(h - 1);
                let sub_y = y.saturating_sub(ry + 1);
                let add_row = &tmp[add_y * w..(add_y + 1) * w];
                let sub_row = &tmp[sub_y * w..(sub_y + 1) * w];
                let dst_row = &mut cur[y * w..(y + 1) * w];
                for x in 0..w {
                    col_acc[x][0] += add_row[x][0] - sub_row[x][0];
                    col_acc[x][1] += add_row[x][1] - sub_row[x][1];
                    col_acc[x][2] += add_row[x][2] - sub_row[x][2];
                    dst_row[x] = [col_acc[x][0] * inv, col_acc[x][1] * inv, col_acc[x][2] * inv];
                }
            }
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

    // Seamless oscillation vs proportional linear sweep across loop (0 freezes, 0..1 scales proportionally)
    let sweep = if cam.seamless_loop {
        0.5 - 0.5 * phase.cos()
    } else if speed <= 1e-6 {
        0.0
    } else if speed <= 1.0 {
        u_lin * speed
    } else {
        (u_lin * speed).rem_euclid(1.0)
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

    #[cfg(feature = "gpu")]
    if crate::gpu_bridge::should_use_gpu_for_size(frame.width, frame.height) {
        if let Ok(ctx) = chromoth_gpu::GpuContext::try_get() {
            if let Ok(mut batch) =
                chromoth_gpu::GpuBatch::begin(ctx, frame.width, frame.height, &frame.rgba)
            {
                let u = chromoth_gpu::CameraWarpUniform {
                    width: frame.width,
                    height: frame.height,
                    inv_zoom,
                    sin_r,
                    cos_r,
                    pan_x_px: pan_x * wf,
                    pan_y_px: pan_y * hf,
                    _pad: 0.0,
                };
                if batch.run_camera_warp(u).is_ok() {
                    let mut out = vec![0u8; w * h * 4];
                    if batch.finish_readback(&mut out).is_ok() {
                        return ImageFrame {
                            width: frame.width,
                            height: frame.height,
                            rgba: out,
                        };
                    }
                }
            }
        }
    }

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

    // Precompute physical red-orange halation highlight scatter buffer if enabled (alpha-weighted)
    let halation_buf = if hal > 1e-4 {
        let mut hi = vec![[0.0f32; 3]; w * h];
        hi.par_chunks_exact_mut(w).enumerate().for_each(|(y, row)| {
            for (x, dst) in row.iter_mut().enumerate() {
                let i = (y * w + x) * 4;
                let a = src[i + 3] as f32 / 255.0;
                if a <= 1e-4 {
                    *dst = [0.0, 0.0, 0.0];
                    continue;
                }
                let r = src[i] as f32 / 255.0;
                let g = src[i + 1] as f32 / 255.0;
                let b = src[i + 2] as f32 / 255.0;
                let l = luminance(r, g, b);
                let excess = smoothstep(0.60, 0.96, l) * a;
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
                        let boost = hal * 0.92;
                        rgb[0] = soft_screen(rgb[0], hl * boost * 0.88);
                        rgb[1] = soft_screen(rgb[1], hl * boost * 0.24);
                        rgb[2] = soft_screen(rgb[2], hl * boost * 0.05);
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
                    apply_film_gate_rgb(&mut rgb, u, v, wf / hf.max(1.0), gate);
                }

                row[i] = to_u8(rgb[0]);
                row[i + 1] = to_u8(rgb[1]);
                row[i + 2] = to_u8(rgb[2]);
                row[i + 3] = to_u8(base[3]);
            }
        });
}

#[inline]
fn apply_film_gate_rgb(rgb: &mut [f32; 3], u: f32, v: f32, aspect: f32, gate: FilmGateFormat) {
    match gate {
        FilmGateFormat::Scope239 | FilmGateFormat::Flat185 | FilmGateFormat::Academy43 => {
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
                let keycode = smoothstep(0.84, 0.90, su) * (1.0 - smoothstep(0.92, 0.97, su)) * 0.28;
                rgb[0] = base_cell[0] + is_hole * 0.86 + keycode * 0.95;
                rgb[1] = base_cell[1] + is_hole * 0.84 + keycode * 0.58;
                rgb[2] = base_cell[2] + is_hole * 0.78 + keycode * 0.16;
            } else {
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

/// Applies the physical cinema aspect gate / sprocket matte directly to `frame` (used after layer wet/dry blending).
pub fn apply_film_gate(frame: &mut ImageFrame, gate: FilmGateFormat) {
    if gate == FilmGateFormat::None {
        return;
    }
    let w = frame.width as usize;
    let h = frame.height as usize;
    let wf = w.max(1) as f32;
    let hf = h.max(1) as f32;
    let aspect = wf / hf;
    frame
        .rgba
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let v = y as f32 / hf;
            for x in 0..w {
                let i = x * 4;
                if row[i + 3] == 0 {
                    continue;
                }
                let u = x as f32 / wf;
                let mut rgb = [
                    row[i] as f32 / 255.0,
                    row[i + 1] as f32 / 255.0,
                    row[i + 2] as f32 / 255.0,
                ];
                apply_film_gate_rgb(&mut rgb, u, v, aspect, gate);
                row[i] = to_u8(rgb[0]);
                row[i + 1] = to_u8(rgb[1]);
                row[i + 2] = to_u8(rgb[2]);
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
    let mut base_alpha = vec![0.0f32; w * h];
    base_rgb
        .par_chunks_exact_mut(w)
        .zip(base_alpha.par_chunks_exact_mut(w))
        .enumerate()
        .for_each(|(y, (row, arow))| {
            for x in 0..w {
                let i = (y * w + x) * 4;
                let a = src[i + 3] as f32 / 255.0;
                arow[x] = a;
                row[x] = [
                    (src[i] as f32 / 255.0) * a,
                    (src[i + 1] as f32 / 255.0) * a,
                    (src[i + 2] as f32 / 255.0) * a,
                ];
            }
        });

    // 1. Tilt-shift oval anamorphic bokeh blur buffer (elongated vertically for anamorphic oval bokeh)
    // Blur alpha coverage alongside premultiplied RGB so translucent uniform colors never darken!
    let ts_blur = if ts > 1e-4 {
        let rx = (3.5 * ts * s).round().clamp(1.0, 24.0) as usize;
        let ry = (7.5 * ts * s).round().clamp(2.0, 44.0) as usize;
        let rgb_b = blur_rgb_anisotropic(&base_rgb, w, h, rx, ry);
        let alpha_rgb: Vec<[f32; 3]> = base_alpha.iter().map(|&a| [a, 0.0, 0.0]).collect();
        let alpha_b = blur_rgb_anisotropic(&alpha_rgb, w, h, rx, ry);
        let norm_rgb: Vec<[f32; 3]> = rgb_b
            .into_iter()
            .zip(alpha_b)
            .map(|(c, a)| {
                let cov = a[0];
                if cov > 1e-4 {
                    [
                        (c[0] / cov).clamp(0.0, 1.0),
                        (c[1] / cov).clamp(0.0, 1.0),
                        (c[2] / cov).clamp(0.0, 1.0),
                    ]
                } else {
                    [0.0, 0.0, 0.0]
                }
            })
            .collect();
        Some(norm_rgb)
    } else {
        None
    };

    // 2. Black Pro-Mist frosted highlight bloom diffusion (optics/05, alpha-weighted)
    let mist_buf = if mist > 1e-4 {
        let mut hi = vec![[0.0f32; 3]; w * h];
        hi.par_chunks_exact_mut(w).enumerate().for_each(|(y, row)| {
            for (x, dst) in row.iter_mut().enumerate() {
                let idx = y * w + x;
                let a = base_alpha[idx];
                if a <= 1e-4 {
                    *dst = [0.0, 0.0, 0.0];
                    continue;
                }
                let c = base_rgb[idx];
                let l = luminance(c[0], c[1], c[2]);
                let k = smoothstep(0.48, 0.94, l) * a;
                *dst = [c[0] * k, c[1] * k, c[2] * k];
            }
        });
        let r = (10.0 * s).round().clamp(2.0, 42.0) as usize;
        Some(blur_rgb_anisotropic(&hi, w, h, r, r))
    } else {
        None
    };

    // 3. Horizontal Anamorphic Streak Flare (local highlight excess + dual-band core/wide streak, alpha-weighted)
    let flare_buf = if flare > 1e-4 {
        let thresh = flare_threshold.clamp(0.15, 0.98);
        // Coarse local luminance floor so localized bright speculars streak strongly without
        // turning broad light areas into flat clipped white blocks
        let local_r = (18.0 * s).round().clamp(4.0, 56.0) as usize;
        let local_floor = blur_rgb_anisotropic(&base_rgb, w, h, local_r, local_r);
        let mut hi = vec![[0.0f32; 3]; w * h];
        hi.par_chunks_exact_mut(w).enumerate().for_each(|(y, row)| {
            for (x, dst) in row.iter_mut().enumerate() {
                let idx = y * w + x;
                let a = base_alpha[idx];
                if a <= 1e-4 {
                    *dst = [0.0, 0.0, 0.0];
                    continue;
                }
                let c = base_rgb[idx];
                let l = luminance(c[0], c[1], c[2]);
                let lf = local_floor[idx];
                let l_local = luminance(lf[0], lf[1], lf[2]);
                let abs_gate = smoothstep(thresh - 0.06, (thresh + 0.16).min(1.0), l);
                let prominence = (0.35 + 1.45 * (l - l_local * 0.78).max(0.0)).min(1.0);
                let k = abs_gate * prominence * a;
                *dst = [c[0] * k, c[1] * k, c[2] * k];
            }
        });
        let rx_core = (18.0 * s).round().clamp(4.0, 64.0) as usize;
        let rx_wide = (68.0 * s).round().clamp(10.0, 220.0) as usize;
        let ry = (1.5 * s).round().clamp(1.0, 6.0) as usize;
        let core = blur_rgb_anisotropic(&hi, w, h, rx_core, ry);
        let wide = blur_rgb_anisotropic(&hi, w, h, rx_wide, ry);
        let combined: Vec<[f32; 3]> = core
            .into_iter()
            .zip(wide)
            .map(|(a, b)| [a[0] * 0.55 + b[0] * 0.95, a[1] * 0.55 + b[1] * 0.95, a[2] * 0.55 + b[2] * 0.95])
            .collect();
        Some(combined)
    } else {
        None
    };

    let f_tint = match flare_tint {
        AnamorphicFlareTint::CobaltBlue => [0.22f32, 0.56, 1.00],
        AnamorphicFlareTint::WarmAmber => [1.00f32, 0.60, 0.18],
        AnamorphicFlareTint::Natural => [1.00f32, 1.00, 1.00],
    };

    let fy_center = focus_y.clamp(0.0, 1.0);
    // Exact frame corner support in short-side-normalized coordinates so the 9-blade iris clears
    // 16:9, 21:9, and portrait corners smoothly with zero end-of-travel pop.
    let corner_rx = wf / min_d;
    let corner_ry = hf / min_d;
    let max_corner_r = (corner_rx * corner_rx + corner_ry * corner_ry).sqrt();
    let iris_max_open = max_corner_r + 0.03;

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
                let a_u8 = src[(y * w + x) * 4 + 3];
                if a_u8 == 0 {
                    continue;
                }
                let idx = y * w + x;
                let inv_a = 1.0 / (a_u8 as f32 / 255.0).max(1e-4);
                let mut rgb = [
                    (base_rgb[idx][0] * inv_a).clamp(0.0, 1.0),
                    (base_rgb[idx][1] * inv_a).clamp(0.0, 1.0),
                    (base_rgb[idx][2] * inv_a).clamp(0.0, 1.0),
                ];

                // Apply tilt-shift selective focus blur
                if let Some(ref tb) = ts_blur {
                    let bpx = tb[idx];
                    rgb[0] += (bpx[0] - rgb[0]) * blur_mask;
                    rgb[1] += (bpx[1] - rgb[1]) * blur_mask;
                    rgb[2] += (bpx[2] - rgb[2]) * blur_mask;
                }

                // Apply Black Pro-Mist soft highlight bloom with filmic roll-off shoulder
                if let Some(ref mb) = mist_buf {
                    let mpx = mb[idx];
                    let k = mist * 0.46;
                    rgb[0] = soft_screen(rgb[0], mpx[0] * k);
                    rgb[1] = soft_screen(rgb[1], mpx[1] * k);
                    rgb[2] = soft_screen(rgb[2], mpx[2] * k);
                }

                // Apply horizontal anamorphic streak flare with filmic highlight preservation
                if let Some(ref fb) = flare_buf {
                    let fpx = fb[idx];
                    let fl = luminance(fpx[0], fpx[1], fpx[2]);
                    let gain = flare * 1.10;
                    let (sr, sg, sb) = if flare_tint == AnamorphicFlareTint::Natural {
                        (fpx[0] * gain, fpx[1] * gain, fpx[2] * gain)
                    } else {
                        (fl * f_tint[0] * gain, fl * f_tint[1] * gain, fl * f_tint[2] * gain)
                    };
                    rgb[0] = soft_screen(rgb[0], sr);
                    rgb[1] = soft_screen(rgb[1], sg);
                    rgb[2] = soft_screen(rgb[2], sb);
                }

                // 9-blade overlapping mechanical variable iris aperture (optics/11_overlapping_blades_of_a_variable_iris.glsl)
                if iris < 0.999 {
                    let px = (2.0 * x as f32 - wf) / min_d;
                    let r = (px * px + py * py).sqrt();
                    let ang = py.atan2(px);
                    let sector = TAU / 9.0;
                    let open_r = iris * iris_max_open;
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
                        let rim_glint = (-poly_d.abs() * 95.0).exp() * 0.16;
                        rgb[0] = rgb[0] * (1.0 - blade_mask) + (metal_r + rim_glint) * blade_mask;
                        rgb[1] = rgb[1] * (1.0 - blade_mask) + (metal_g + rim_glint) * blade_mask;
                        rgb[2] = rgb[2] * (1.0 - blade_mask) + (metal_b + rim_glint) * blade_mask;
                    }
                }

                row[i] = to_u8(rgb[0]);
                row[i + 1] = to_u8(rgb[1]);
                row[i + 2] = to_u8(rgb[2]);
                row[i + 3] = a_u8;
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

    // Precompute vertical light pillar scatter map for LightPillars mode (volumes/31, alpha-weighted, canonical radius)
    let pillar_buf = if mode == NoirAtmosphereMode::LightPillars {
        let mut hi = vec![[0.0f32; 3]; w * h];
        hi.par_chunks_exact_mut(w).enumerate().for_each(|(y, row)| {
            for (x, dst) in row.iter_mut().enumerate() {
                let i = (y * w + x) * 4;
                let a = src[i + 3] as f32 / 255.0;
                if a <= 1e-4 {
                    *dst = [0.0, 0.0, 0.0];
                    continue;
                }
                let r = src[i] as f32 / 255.0;
                let g = src[i + 1] as f32 / 255.0;
                let b = src[i + 2] as f32 / 255.0;
                let l = luminance(r, g, b);
                let k = smoothstep(0.45, 0.88, l) * a;
                *dst = [r * k, g * k, b * k];
            }
        });
        let rx = (2.0 * s).round().clamp(1.0, 16.0) as usize;
        // Canonical aesthetic limits scaled by spatial_scale so 4K pillars keep full vertical reach
        let ry_core = ((16.0 * sc).clamp(4.0, 64.0) * s).round().max(2.0) as usize;
        let ry_tall = ((64.0 * sc).clamp(8.0, 160.0) * s).round().max(4.0) as usize;
        let core = blur_rgb_anisotropic(&hi, w, h, rx, ry_core);
        let tall = blur_rgb_anisotropic(&hi, w, h, rx, ry_tall);
        let combined: Vec<[f32; 3]> = core
            .into_iter()
            .zip(tall)
            .map(|(a, b)| [a[0] * 0.72 + b[0] * 1.35, a[1] * 0.72 + b[1] * 1.35, a[2] * 0.72 + b[2] * 1.35])
            .collect();
        Some(combined)
    } else {
        None
    };

    // Precompute soft optically blurred condensation buffer for RainLens (premultiplied alpha normalized)
    let rain_blur_buf = if mode == NoirAtmosphereMode::RainLens {
        let mut premul = vec![[0.0f32; 3]; w * h];
        let mut alpha_map = vec![[0.0f32; 3]; w * h];
        premul.par_chunks_exact_mut(w).enumerate().for_each(|(y, row)| {
            for (x, dst) in row.iter_mut().enumerate() {
                let i = (y * w + x) * 4;
                let a = src[i + 3] as f32 / 255.0;
                *dst = [
                    (src[i] as f32 / 255.0) * a,
                    (src[i + 1] as f32 / 255.0) * a,
                    (src[i + 2] as f32 / 255.0) * a,
                ];
            }
        });
        alpha_map.par_chunks_exact_mut(w).enumerate().for_each(|(y, row)| {
            for (x, dst) in row.iter_mut().enumerate() {
                let a = src[(y * w + x) * 4 + 3] as f32 / 255.0;
                *dst = [a, a, a];
            }
        });
        let rad = ((7.5 * (0.45 + 0.55 * inten) * s).round() as usize).clamp(2, 32);
        let b_rgb = blur_rgb_anisotropic(&premul, w, h, rad, rad);
        let b_cov = blur_rgb_anisotropic(&alpha_map, w, h, rad, rad);
        let norm: Vec<[f32; 3]> = b_rgb
            .into_iter()
            .zip(b_cov)
            .map(|(c, a)| {
                let cov = a[0].max(1e-4);
                [
                    (c[0] / cov).clamp(0.0, 1.0),
                    (c[1] / cov).clamp(0.0, 1.0),
                    (c[2] / cov).clamp(0.0, 1.0),
                ]
            })
            .collect();
        Some(norm)
    } else {
        None
    };

    // Light temperature tint (cool moonlight/steel vs warm tungsten/amber)
    let lamp_col = [
        0.62 + 0.38 * warm,
        0.76 + 0.08 * warm,
        0.96 - 0.48 * warm,
    ];
    let aspect = wf / min_d.max(1.0);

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
                        // Angled slatted window gobo projection with optical penumbra & volumetric room dust
                        let qx = px * cos_a - py * sin_a;
                        let qy = px * sin_a + py * cos_a;
                        let slat_period = 0.25 / sc;
                        let sway = 0.032 * phase.sin();
                        let slat = ((qy + sway) / slat_period).rem_euclid(1.0);
                        // Distance-widened optical penumbra (crisper near top-left window, softer deeper in room)
                        let penumbra = 0.045 + 0.095 * smoothstep(-0.9, 1.1, qx);
                        let slat_lit = smoothstep(0.24 - penumbra, 0.24 + penumbra, slat)
                            * (1.0 - smoothstep(0.76 - penumbra, 0.76 + penumbra, slat));
                        // Soft window frame mullion & organic room aperture falloff
                        let mullion = 1.0 - 0.58 * gauss((qx + 0.08) / (0.028 + 0.018 * penumbra));
                        let win_env = (1.0 - smoothstep(0.78 * aspect, 1.18 * aspect, qx.abs()))
                            * (1.0 - smoothstep(0.76, 1.14, qy.abs()));
                        let beam_mask = slat_lit * mullion * (0.24 + 0.76 * win_env);

                        let dust_lo = fbm_2d(
                            px * 2.4 + 0.16 * phase.cos(),
                            py * 2.4 + 0.16 * phase.sin(),
                            seed,
                        );
                        let dust_hi = value_noise_2d(
                            qx * 1.8 - 0.12 * phase.cos(),
                            qy * 9.5 + 0.12 * phase.sin(),
                            seed.wrapping_add(17),
                        );
                        // Rich cool-shadow crush outside slats, warm lit lift + screen-blended dust haze inside slats
                        let shadow_dark = 1.0 - inten * 0.78 * (1.0 - beam_mask);
                        let lit_lift = 1.0 + beam_mask * inten * 0.24;
                        let haze = beam_mask * inten * (0.06 + 0.14 * dust_lo * (0.55 + 0.45 * dust_hi));
                        let lr = (r * shadow_dark * lit_lift).clamp(0.0, 1.0);
                        let lg = (g * shadow_dark * lit_lift).clamp(0.0, 1.0);
                        let lb = (b * shadow_dark * lit_lift * (1.0 + 0.08 * (1.0 - beam_mask) * inten)).clamp(0.0, 1.0);
                        // Screen-blended atmospheric dust preserves deep shadows cleanly
                        r = (lr + (1.0 - lr) * lamp_col[0] * haze).clamp(0.0, 1.0);
                        g = (lg + (1.0 - lg) * lamp_col[1] * haze).clamp(0.0, 1.0);
                        b = (lb + (1.0 - lb) * lamp_col[2] * haze).clamp(0.0, 1.0);
                    }
                    NoirAtmosphereMode::Searchlight => {
                        // Off-frame volumetric Xenon carbon-arc searchlights with radial god-ray shafts & dust scatter
                        let smoke_lo = fbm_2d(
                            px * (1.8 / sc) + 0.22 * phase.cos(),
                            py * (1.8 / sc) + 0.14 * phase.sin(),
                            seed,
                        );
                        let smoke_hi = fbm_2d(
                            px * (4.4 / sc) - 0.18 * phase.sin() + 0.35 * smoke_lo,
                            py * (4.4 / sc) + 0.18 * phase.cos(),
                            seed.wrapping_add(29),
                        );
                        let fog_density = 0.42 + 0.68 * smoke_lo + 0.36 * smoke_hi;

                        // Fine delicate airborne dust specks catching light strictly inside the bright beam core
                        let mx = px * 42.0 + 0.55 * phase.cos();
                        let my = py * 42.0 - 0.38 * phase.sin();
                        let mcx = mx.floor() as i32;
                        let mcy = my.floor() as i32;
                        let mfx = mx.rem_euclid(1.0) - 0.5
                            - 0.45 * (hash_2i(mcx, mcy, seed.wrapping_add(71)) - 0.5);
                        let mfy = my.rem_euclid(1.0) - 0.5
                            - 0.45 * (hash_2i(mcx + 11, mcy + 5, seed.wrapping_add(79)) - 0.5);
                        let md = (mfx * mfx + mfy * mfy).sqrt();
                        let mote_prob = smoothstep(0.84, 0.97, hash_2i(mcx + 3, mcy + 17, seed.wrapping_add(83)));
                        let dust_mote = (1.0 - smoothstep(0.015, 0.075, md)) * mote_prob;

                        // Always anchor lamp origins strictly OUTSIDE the frame boundary for any aspect ratio
                        let eval_volumetric_beam =
                            |ox: f32, oy: f32, aim_a: f32, beam_w: f32, ray_seed: u32| -> (f32, f32) {
                                let vx = px - ox;
                                let vy = py - oy;
                                let dist = (vx * vx + vy * vy).sqrt().max(0.05);
                                let ray_a = vy.atan2(vx);
                                // Shortest signed angular difference
                                let mut da = (ray_a - aim_a).rem_euclid(TAU);
                                if da > PI {
                                    da -= TAU;
                                }
                                // Soft multi-lobe Gaussian volumetric cone (zero hard geometric triangle edges)
                                let core = (-((da / (beam_w * 0.42)).powi(2))).exp();
                                let penumbra = (-((da / (beam_w * 1.15)).powi(2))).exp();
                                let profile = 0.68 * core + 0.32 * penumbra;

                                // Radial god-ray shafts streaming from lamp aperture through air turbulence
                                let shafts = 0.54
                                    + 0.46
                                        * fbm_2d(
                                            da * (26.0 / sc) + 0.14 * phase.cos(),
                                            dist * 0.55 - 0.22 * phase.sin(),
                                            ray_seed,
                                        );
                                let atten = 1.0 / (0.48 + dist * dist * 0.085);
                                let scatter = profile * shafts * atten;
                                (scatter, core * atten)
                            };

                        let base_a = angle.to_radians();
                        // Primary beam sweeping cleanly from upper-left off-frame across the heart of the scene
                        let ox1 = -(aspect + 0.52);
                        let oy1 = -1.36;
                        let aim1 = (0.56 + base_a * 0.30 + 0.24 * phase.sin()).clamp(0.22, 1.12);
                        let (b1, c1) = eval_volumetric_beam(ox1, oy1, aim1, 0.23 * sc.sqrt(), seed.wrapping_add(11));

                        // Secondary subtle counter-beam from upper-right off-frame
                        let ox2 = aspect + 0.62;
                        let oy2 = -1.44;
                        let aim2 = (PI - 0.58 - base_a * 0.26 + 0.20 * phase.cos()).clamp(PI - 1.15, PI - 0.22);
                        let (b2, c2) = eval_volumetric_beam(ox2, oy2, aim2, 0.21 * sc.sqrt(), seed.wrapping_add(37));

                        let raw_beam = (b1 * 1.18 + b2 * 0.64).clamp(0.0, 1.65);
                        let core_hit = (c1 + c2 * 0.55).clamp(0.0, 1.25);
                        let vol_scatter = (raw_beam * fog_density * 0.56).clamp(0.0, 1.2);

                        // Noir contrast: deepen shadows outside beam, genuinely illuminate scene inside beam
                        let scene_dim = 1.0 - inten * 0.62 * (1.0 - raw_beam.clamp(0.0, 1.0));
                        let scene_lift = 1.0 + raw_beam * inten * 0.52;
                        let lr = (r * scene_dim * scene_lift).clamp(0.0, 1.0);
                        let lg = (g * scene_dim * scene_lift).clamp(0.0, 1.0);
                        let lb = (b * scene_dim * scene_lift * (1.0 + 0.09 * (1.0 - raw_beam.clamp(0.0, 1.0)) * inten)).clamp(0.0, 1.0);

                        // Screen-blend atmospheric light scatter + crisp fine dust specks inside beam core
                        let haze = vol_scatter * inten * 0.56 + dust_mote * core_hit * inten * 0.32;
                        r = (lr + (1.0 - lr) * lamp_col[0] * haze).clamp(0.0, 1.0);
                        g = (lg + (1.0 - lg) * lamp_col[1] * haze).clamp(0.0, 1.0);
                        b = (lb + (1.0 - lb) * lamp_col[2] * haze).clamp(0.0, 1.0);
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
                        // Photorealistic wet cinema glass: softly fogged/blurred condensation outside
                        // rain-cleaned drainage streaks, slender gravity-pulled teardrop droplets with
                        // natural convex-lens refraction & subtle scene-lit caustics, and fine micro-beads.
                        let rx = px / sc;
                        let ry = py / sc;
                        let fog_n = fbm_2d(rx * 3.2, ry * 2.2, seed.wrapping_add(7));
                        let micro_fog = fbm_2d(rx * 14.0, ry * 14.0, seed);
                        let mut clear = 0.0f32;
                        let mut best_drop_d = 10.0f32;
                        let mut drop_vx = 0.0f32;
                        let mut drop_vy = 0.0f32;
                        let mut drop_scale = 1.0f32;

                        // Two natural rain-stream layers: primary trails + finer secondary trails
                        let layers: [(f32, f32, f32, u32); 2] = [
                            (0.24, 1.0, 1.0, 41),
                            (0.15, 2.0, 0.62, 109),
                        ];
                        for &(col_pitch, speed_mul, size_mul, lseed) in &layers {
                            let base_col = (rx / col_pitch + 0.5).floor() as i32;
                            for ci in -1..=1i32 {
                                let irow = base_col + ci;
                                let h0 = hash_2i(irow, lseed as i32, seed);
                                let h1 = hash_2i(irow, lseed as i32 + 7, seed);
                                let h2 = hash_2i(irow, lseed as i32 + 13, seed);
                                // Keep natural spacing (not every column active simultaneously)
                                if h0 < 0.22 {
                                    continue;
                                }
                                let center = irow as f32 * col_pitch + col_pitch * 0.34 * (h1 - 0.5);
                                // Seamless sliding droplet progress along vertical meandering track
                                let prog = (h2 + (phase / TAU) * speed_mul).rem_euclid(1.0);
                                let drop_y = -1.18 + prog * 2.36;
                                let meander = |yy: f32| -> f32 {
                                    center
                                        + (0.022 * size_mul) * (4.1 * yy + h0 * TAU).sin()
                                        + (0.009 * size_mul) * (9.7 * yy + h1 * TAU).sin()
                                };
                                let line_x = meander(ry);
                                let drop_w = (0.011 + 0.010 * h0) * size_mul;
                                let trail_w = drop_w * 0.72;
                                let d_track = (rx - line_x).abs() - trail_w;
                                // Rain-cleared wake strictly ABOVE the falling drop (ry < drop_y)
                                let behind = 1.0 - smoothstep(drop_y - 0.025, drop_y + 0.01, ry);
                                let wake_fade = smoothstep(drop_y - 1.25, drop_y - 0.12, ry);
                                clear = clear.max(
                                    behind
                                        * (0.48 + 0.52 * wake_fade)
                                        * (1.0 - smoothstep(-0.005, 0.006, d_track)),
                                );

                                // Gravity-pulled teardrop SDF (heavier rounded bottom, tapered top into trail)
                                let drop_cx = meander(drop_y);
                                let drop_h = drop_w * (1.55 + 0.45 * h1);
                                let dvy = (ry - drop_y) / drop_h;
                                // Taper width narrower at top (dvy < 0) and fuller at bottom (dvy > 0)
                                let taper = (1.0 + 0.34 * dvy.clamp(-1.0, 1.0)).max(0.32);
                                let dvx = (rx - drop_cx) / (drop_w * taper);
                                let dr = (dvx * dvx + dvy * dvy).sqrt();
                                if dr < best_drop_d {
                                    best_drop_d = dr;
                                    drop_vx = dvx;
                                    drop_vy = dvy;
                                    drop_scale = size_mul;
                                }

                                // Trailing satellite micro-droplets left behind in the wake
                                let sat_cell = (ry * 16.0).floor() as i32;
                                let sh = hash_2i(irow * 31 + sat_cell, lseed as i32 + 29, seed);
                                if behind > 0.5 && sh > 0.72 && (ry - drop_y).abs() > drop_h * 1.4 {
                                    let sy = (sat_cell as f32 + 0.25 + 0.5 * hash_2i(sat_cell, irow, seed.wrapping_add(17))) / 16.0;
                                    let sx = meander(sy) + (sh - 0.85) * drop_w * 1.2;
                                    let sr = drop_w * (0.34 + 0.28 * (sh - 0.72) / 0.28);
                                    let svx = (rx - sx) / sr;
                                    let svy = (ry - sy) / (sr * 1.25);
                                    let sd = (svx * svx + svy * svy).sqrt();
                                    if sd < best_drop_d {
                                        best_drop_d = sd;
                                        drop_vx = svx;
                                        drop_vy = svy;
                                        drop_scale = size_mul * 0.48;
                                    }
                                }
                            }
                        }

                        // Fine realistic condensation mist & pinned micro-droplets on untouched glass
                        let fog_amt = (inten * (0.58 + 0.32 * fog_n) * (1.0 - clear * 0.94)).clamp(0.0, 0.92);
                        if let Some(ref blurred) = rain_blur_buf {
                            let bp = blurred[y * w + x];
                            // Micro-texture frostiness inside wet blurred glass
                            let frost = 0.045 * (micro_fog - 0.5) * fog_amt;
                            let mist_r = (bp[0] * (1.0 - 0.14 * fog_amt) + (0.16 + 0.10 * warm) * fog_amt + frost).clamp(0.0, 1.0);
                            let mist_g = (bp[1] * (1.0 - 0.12 * fog_amt) + (0.20 + 0.05 * warm) * fog_amt + frost).clamp(0.0, 1.0);
                            let mist_b = (bp[2] * (1.0 - 0.09 * fog_amt) + (0.27 - 0.07 * warm) * fog_amt + frost).clamp(0.0, 1.0);
                            r = r + (mist_r - r) * fog_amt;
                            g = g + (mist_g - g) * fog_amt;
                            b = b + (mist_b - b) * fog_amt;
                        }

                        // Fine static condensation micro-beads clinging to misted glass (wiped away inside trails!)
                        let mut bead_hit = 0.0f32;
                        let mut bvx = 0.0f32;
                        let mut bvy = 0.0f32;
                        for &(grid_f, bseed, thresh) in &[(19.0f32, 19u32, 0.56f32), (34.0f32, 53u32, 0.50f32)] {
                            let cx = (rx * grid_f).floor() as i32;
                            let cy = (ry * grid_f).floor() as i32;
                            let prob = hash_2i(cx + 17, cy + 5, seed.wrapping_add(bseed + 11));
                            if prob > thresh {
                                let fx = (rx * grid_f).rem_euclid(1.0) - 0.5
                                    - 0.52 * (hash_2i(cx, cy, seed.wrapping_add(bseed)) - 0.5);
                                let fy = (ry * grid_f).rem_euclid(1.0) - 0.5
                                    - 0.52 * (hash_2i(cx + 7, cy + 13, seed.wrapping_add(bseed + 3)) - 0.5);
                                let br = 0.09 + 0.16 * ((prob - thresh) / (1.0 - thresh)).powf(1.3);
                                let bd = (fx * fx + (fy * 0.88).powi(2)).sqrt() / br;
                                if bd < 1.0 && clear < 0.55 {
                                    let mask = (1.0 - smoothstep(0.65, 1.0, bd)) * (1.0 - clear);
                                    if mask > bead_hit {
                                        bead_hit = mask;
                                        bvx = fx / br;
                                        bvy = fy / br;
                                    }
                                }
                            }
                        }

                        if bead_hit > 1e-3 && best_drop_d >= 1.02 {
                            let refr = sample_rgba_bilinear(&src, w, h, xf - bvx * 14.0 * s, yf - bvy * 18.0 * s);
                            let refr_luma = luminance(refr[0], refr[1], refr[2]);
                            // Subtle scene-weighted glint + tiny lower meniscus shadow (no cartoon outlines)
                            let glint = gauss(((bvx + 0.32).powi(2) + (bvy + 0.36).powi(2)).sqrt() / 0.28)
                                * (0.14 + 0.36 * refr_luma);
                            let lower_shad = smoothstep(0.35, 0.95, bvy) * 0.18;
                            let bw = bead_hit * inten * 0.85;
                            r = r * (1.0 - bw) + (refr[0] * (1.0 - lower_shad) + glint).clamp(0.0, 1.0) * bw;
                            g = g * (1.0 - bw) + (refr[1] * (1.0 - lower_shad) + glint).clamp(0.0, 1.0) * bw;
                            b = b * (1.0 - bw) + (refr[2] * (1.0 - lower_shad) + glint).clamp(0.0, 1.0) * bw;
                        }

                        // Sliding teardrop refraction (natural inverted convex lens optics — ZERO thick black/white rings!)
                        if best_drop_d < 1.08 {
                            let in_drop = 1.0 - smoothstep(0.84, 1.02, best_drop_d);
                            // Soft realistic contact shadow strictly under the bottom belly of the drop
                            let bottom_shadow = gauss((best_drop_d - 1.0) / 0.06)
                                * smoothstep(-0.1, 0.75, drop_vy)
                                * 0.28
                                * inten;
                            // Smooth convex-lens refraction sampling the SHARP scene behind the mist
                            let lens_k = (1.0 - best_drop_d * best_drop_d * 0.45).max(0.15);
                            let refr_x = xf - drop_vx * (24.0 * drop_scale * sc * s * lens_k);
                            let refr_y = yf - drop_vy * (30.0 * drop_scale * sc * s * lens_k);
                            let refr = sample_rgba_bilinear(&src, w, h, refr_x, refr_y);
                            let refr_luma = luminance(refr[0], refr[1], refr[2]);

                            // Scene-aware delicate top-left specular pinpoint + warm/cool bottom internal caustic
                            let spec_d = (((drop_vx + 0.30) * 1.1).powi(2) + ((drop_vy + 0.35) * 1.25).powi(2)).sqrt();
                            let spec = gauss(spec_d / 0.16) * (0.16 + 0.44 * refr_luma);
                            let caustic_d = (((drop_vx - 0.10) * 0.95).powi(2) + ((drop_vy - 0.52) * 1.65).powi(2)).sqrt();
                            let caustic = gauss(caustic_d / 0.28) * (0.08 + 0.26 * refr_luma);
                            // Subtle grazing Fresnel edge brightening on top rim, slight darkening at very bottom lip
                            let fresnel_top = gauss((best_drop_d - 0.90) / 0.08) * smoothstep(0.2, -0.7, drop_vy) * 0.14;
                            let lip_dark = 1.0 - gauss((best_drop_d - 0.92) / 0.08) * smoothstep(-0.2, 0.85, drop_vy) * 0.24;

                            let dw = in_drop * (0.65 + 0.35 * inten);
                            let dr_c = (refr[0] * lip_dark + spec * lamp_col[0] + caustic * (0.4 + 0.6 * refr[0]) + fresnel_top).clamp(0.0, 1.0);
                            let dg_c = (refr[1] * lip_dark + spec * lamp_col[1] + caustic * (0.4 + 0.6 * refr[1]) + fresnel_top).clamp(0.0, 1.0);
                            let db_c = (refr[2] * lip_dark + spec * lamp_col[2] + caustic * (0.4 + 0.6 * refr[2]) + fresnel_top).clamp(0.0, 1.0);
                            r = (r * (1.0 - bottom_shadow)) * (1.0 - dw) + dr_c * dw;
                            g = (g * (1.0 - bottom_shadow)) * (1.0 - dw) + dg_c * dw;
                            b = (b * (1.0 - bottom_shadow)) * (1.0 - dw) + db_c * dw;
                        }
                    }
                    NoirAtmosphereMode::LightLeak => {
                        // Localized organic 35mm edge/corner light leaks that frame the subject without washing out center
                        let qx = (u - 0.5) * cos_a - (v - 0.5) * sin_a + 0.5;
                        let qy = (u - 0.5) * sin_a + (v - 0.5) * cos_a + 0.5;
                        let n1 = fbm_2d(qx * (3.2 / sc) + 0.4 * phase.cos(), qy * (2.2 / sc) + 0.4 * phase.sin(), seed);
                        let n2 = fbm_2d(qx * (4.6 / sc) - 0.3 * phase.sin(), qy * (3.4 / sc) + 0.3 * phase.cos(), seed.wrapping_add(29));
                        let edge_l = (-(qx.max(0.0) * (4.2 / sc)).powi(2)).exp()
                            * (0.35 + 0.95 * n1)
                            * (0.55 + 0.45 * (1.0 - qy.clamp(0.0, 1.0)));
                        let edge_r = (-((1.0 - qx).max(0.0) * (4.8 / sc)).powi(2)).exp()
                            * (0.30 + 0.95 * n2)
                            * (0.45 + 0.55 * qy.clamp(0.0, 1.0));
                        let pulse = 0.68 + 0.32 * phase.sin();

                        let leak1 = edge_l * inten * pulse * 0.85;
                        let leak2 = edge_r * inten * (0.68 + 0.32 * phase.cos()) * 0.78;
                        let lr = leak1 * (1.02 + 0.08 * warm) + leak2 * (0.92 - 0.10 * warm);
                        let lg = leak1 * (0.32 + 0.24 * warm) + leak2 * (0.16 + 0.14 * warm);
                        let lb = leak1 * (0.06 + 0.12 * (1.0 - warm)) + leak2 * (0.48 * (1.0 - warm) + 0.10);

                        r = soft_screen(r, lr);
                        g = soft_screen(g, lg);
                        b = soft_screen(b, lb);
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

    // Deterministic impact point for ShatteredGlass (off-center cinematic framing)
    let imp_x = (hash_2i(1, 7, seed) - 0.5) * 0.68;
    let imp_y = (hash_2i(2, 13, seed) - 0.5) * 0.46;

    // 44 radially-clustered Cartesian Voronoi shard sites around the impact point:
    // dense pulverized polygons at impact core -> elongated angular wedges -> big irregular outer glass plates
    // (zero polar spokes, zero concentric circles, zero atan2 branch cut!)
    const SHARD_COUNT: usize = 44;
    let mut g_seeds = [(0.0f32, 0.0f32); SHARD_COUNT];
    const GOLDEN_ANGLE: f32 = 2.399_963_1;
    for (idx, slot) in g_seeds.iter_mut().enumerate() {
        let u_idx = (idx as f32 + 0.5) / SHARD_COUNT as f32;
        // Exponential radial clustering: very dense near impact, sweeping big shards outward
        let base_r = 0.022 + 1.48 * u_idx.powf(2.15);
        let r_jit = base_r * (0.76 + 0.48 * hash_2i(idx as i32, 11, seed.wrapping_add(31)));
        let ang = idx as f32 * GOLDEN_ANGLE
            + (hash_2i(idx as i32, 23, seed.wrapping_add(47)) - 0.5) * 0.62;
        *slot = (ang.cos() * r_jit, ang.sin() * r_jit);
    }

    // 7 asymmetric long-reach primary fracture rays (broken polygonal segments with organic kinks)
    const RAY_COUNT: usize = 7;
    let mut ray_angles = [0.0f32; RAY_COUNT];
    let mut ray_lens = [0.0f32; RAY_COUNT];
    for k in 0..RAY_COUNT {
        let a = (k as f32 / RAY_COUNT as f32) * TAU
            + (hash_2i(k as i32, 5, seed.wrapping_add(89)) - 0.5) * 0.58;
        ray_angles[k] = a;
        ray_lens[k] = 0.52 + 1.12 * hash_2i(k as i32, 19, seed.wrapping_add(97));
    }

    // Grazing light direction for glass cleavage specular glints (rotates seamlessly when speed > 0)
    let light_a = -0.82 + phase;
    let (glass_ly, glass_lx) = light_a.sin_cos();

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
                        // Smooth, vertically elongated buoyant thermal convection plumes (real Schlieren mirage):
                        // zero jagged horizontal sawtooth chewing, fluid rising plumes + subtle knife-edge shimmer.
                        let eval_plume = |qx: f32, qy: f32| -> f32 {
                            // Seamless circular orbit in noise domain so rising plumes loop with zero jump
                            let ox = 0.55 * phase.cos();
                            let oy = 0.55 * phase.sin();
                            // Anisotropic vertical elongation (tall coherent rising columns, soft horizontal waves)
                            let drift_x = (fbm_2d(qx * (1.5 / sc) + ox, qy * (0.85 / sc) + oy, seed) - 0.5) * 0.55;
                            let n_lo = fbm_2d(
                                (qx + drift_x) * (2.3 / sc) - oy * 0.5,
                                qy * (1.05 / sc) + ox * 0.8,
                                seed.wrapping_add(11),
                            );
                            let n_mid = fbm_2d(
                                (qx + drift_x * 0.6) * (3.8 / sc) + ox * 0.7,
                                qy * (1.75 / sc) - oy * 0.7,
                                seed.wrapping_add(23),
                            );
                            // Gentle vertical thermal swell wave (low amplitude, smooth — no ragged biting)
                            let swell = 0.5 + 0.5 * (qy * (4.2 / sc) + phase + n_lo * 2.6).sin();
                            n_lo * 0.54 + n_mid * 0.30 + swell * 0.16
                        };
                        let eps = 0.035;
                        let t0 = eval_plume(px, py);
                        let gx = (eval_plume(px + eps, py) - t0) / eps;
                        let gy = (eval_plume(px, py + eps) - t0) / eps;

                        // Smooth buoyant plume envelope (concentrated in organic rising thermal columns)
                        let plume_col = smoothstep(0.26, 0.74, t0);
                        let vertical_lift = 0.45 + 0.55 * smoothstep(-1.05, 0.55, py);
                        let env = (0.35 + 0.65 * plume_col) * vertical_lift;
                        let disp = amt * env * 3.2 * s;
                        // Smooth clamped refractive displacement (fluid heat shimmer, never jagged tears)
                        let dx = (-gx * disp).clamp(-10.0 * s, 10.0 * s);
                        let dy = (-gy * disp * 0.55).clamp(-6.0 * s, 6.0 * s);

                        // Subtle prismatic dispersion + authentic Schlieren optical density contrast shimmer
                        let sr = sample_rgba_bilinear(&src, w, h, xf + dx * 1.07, yf + dy * 1.07)[0];
                        let sg = sample_rgba_bilinear(&src, w, h, xf + dx, yf + dy)[1];
                        let sb = sample_rgba_bilinear(&src, w, h, xf + dx * 0.93, yf + dy * 0.93)[2];
                        let schlieren_knife = ((gx * 0.85 - gy * 0.35) * amt * env * 0.045).clamp(-0.07, 0.085);
                        row[i] = to_u8(sr + schlieren_knife * 1.06);
                        row[i + 1] = to_u8(sg + schlieren_knife * 1.00);
                        row[i + 2] = to_u8(sb + schlieren_knife * 0.92);
                    }
                    HeatFractureMode::ShatteredGlass => {
                        // Realistic shattered glass: radially-clustered polygonal Voronoi shards,
                        // razor-thin conchoidal cleavage hairlines, directional silver bevel glints,
                        // per-shard 3D tilt refraction + subtle chromatic dispersion & facet sheen.
                        let rx = (px - imp_x) / sc;
                        let ry = (py - imp_y) / sc;
                        let r = (rx * rx + ry * ry).sqrt();
                        let max_r = 0.72 + 1.18 * amt;

                        // Subtle conchoidal micro-jag warp along cleavage lines (sharp, not wavy)
                        let jag_x = (value_noise_2d(rx * 18.0, ry * 18.0, seed.wrapping_add(13)) - 0.5) * 0.011;
                        let jag_y = (value_noise_2d(rx * 18.0 + 9.3, ry * 18.0 + 4.1, seed.wrapping_add(19)) - 0.5) * 0.011;
                        let wx = rx + jag_x;
                        let wy = ry + jag_y;

                        // Pass 1: closest Voronoi glass shard site
                        let mut best_d2 = 1e9f32;
                        let mut best_id = 0usize;
                        for (idx, &(sx, sy)) in g_seeds.iter().enumerate() {
                            let d2 = (wx - sx).powi(2) + (wy - sy).powi(2);
                            if d2 < best_d2 {
                                best_d2 = d2;
                                best_id = idx;
                            }
                        }
                        let (s1x, s1y) = g_seeds[best_id];
                        let r1x = s1x - wx;
                        let r1y = s1y - wy;

                        // Pass 2: true Euclidean distance to nearest polygonal shard bisector + exact edge normal
                        let mut bisector_d = 1e9f32;
                        let mut edge_nx = 0.0f32;
                        let mut edge_ny = 1.0f32;
                        for (idx, &(sx, sy)) in g_seeds.iter().enumerate() {
                            if idx == best_id {
                                continue;
                            }
                            let ex = sx - s1x;
                            let ey = sy - s1y;
                            let elen = (ex * ex + ey * ey).sqrt().max(1e-5);
                            let nx = ex / elen;
                            let ny = ey / elen;
                            let mx = 0.5 * (r1x + (sx - wx));
                            let my = 0.5 * (r1y + (sy - wy));
                            let d = (mx * nx + my * ny).abs();
                            if d < bisector_d {
                                bisector_d = d;
                                edge_nx = nx;
                                edge_ny = ny;
                            }
                        }

                        // Asymmetric long-reach primary fracture rays with jagged kinks
                        let mut ray_d = 1e9f32;
                        let mut ray_nx = edge_nx;
                        let mut ray_ny = edge_ny;
                        for k in 0..RAY_COUNT {
                            let (sa, ca) = ray_angles[k].sin_cos();
                            let along = rx * ca + ry * sa;
                            let rlen = ray_lens[k] * (0.65 + 0.55 * amt);
                            if along > -0.01 && along < rlen {
                                let kink = (value_noise_2d(along * 8.5, k as f32 * 5.7, seed.wrapping_add(101)) - 0.5)
                                    * (0.022 + 0.038 * along);
                                let perp = (-rx * sa + ry * ca) + kink;
                                let d = perp.abs() + (along / rlen).powi(4) * 0.004;
                                if d < ray_d {
                                    ray_d = d;
                                    ray_nx = -sa;
                                    ray_ny = ca;
                                }
                            }
                        }

                        // Tight pulverized micro-splinter cluster strictly at the impact pit (r < 0.11)
                        let core_zone = 1.0 - smoothstep(0.02, 0.11 * (0.6 + 0.4 * amt), r);
                        let mut crack_d = bisector_d;
                        let mut cnx = edge_nx;
                        let mut cny = edge_ny;
                        if ray_d < crack_d {
                            crack_d = ray_d;
                            cnx = ray_nx;
                            cny = ray_ny;
                        }
                        if core_zone > 0.05 {
                            let fx = rx * 38.0 + jag_x * 24.0;
                            let fy = ry * 38.0 + jag_y * 24.0;
                            let ix = fx.floor() as i32;
                            let iy = fy.floor() as i32;
                            let mut d1 = 9.0f32;
                            let mut d2 = 9.0f32;
                            for oy in -1..=1 {
                                for ox in -1..=1 {
                                    let cx = ix + ox;
                                    let cy = iy + oy;
                                    let px_c = cx as f32 + 0.12 + 0.76 * hash_2i(cx, cy, seed.wrapping_add(131)) - fx;
                                    let py_c = cy as f32 + 0.12 + 0.76 * hash_2i(cx + 19, cy + 7, seed.wrapping_add(137)) - fy;
                                    let dd = (px_c * px_c + py_c * py_c).sqrt();
                                    if dd < d1 {
                                        d2 = d1;
                                        d1 = dd;
                                    } else if dd < d2 {
                                        d2 = dd;
                                    }
                                }
                            }
                            let micro_d = (d2 - d1) / 38.0 / core_zone.max(0.35);
                            if micro_d < crack_d {
                                crack_d = micro_d;
                            }
                        }

                        let extent = 1.0 - smoothstep(max_r * 0.78, max_r, r);
                        let shard_dist_falloff = 1.0 - smoothstep(0.10, max_r, r);

                        // Per-shard 3D tilt, refractive shift & subtle prismatic R/G/B dispersion
                        let sid = best_id as i32;
                        let tilt_x = (hash_2i(sid, 41, seed.wrapping_add(53)) - 0.5) * 2.0;
                        let tilt_y = (hash_2i(sid + 17, 59, seed.wrapping_add(61)) - 0.5) * 2.0;
                        let shift = amt * (0.28 + 0.72 * shard_dist_falloff) * extent * 11.5 * s;
                        let sx_off = tilt_x * shift;
                        let sy_off = tilt_y * shift;
                        let refr_r = sample_rgba_bilinear(&src, w, h, xf + sx_off * 1.14, yf + sy_off * 1.14)[0];
                        let refr_g = sample_rgba_bilinear(&src, w, h, xf + sx_off, yf + sy_off)[1];
                        let refr_b = sample_rgba_bilinear(&src, w, h, xf + sx_off * 0.86, yf + sy_off * 0.86)[2];

                        // Subtle angled glass facet reflection (makes broken 3D panes catch light cleanly)
                        let facet_dot = tilt_x * glass_lx + tilt_y * glass_ly;
                        let facet_sheen = (facet_dot * 0.055 * (0.35 + 0.65 * shard_dist_falloff) * amt * extent)
                            .clamp(-0.045, 0.075);

                        // Razor-thin conchoidal glass cleavage hairline + directional silver bevel glint
                        // (crisp 1-2px optical edges — zero glowing fuzzy white tubes!)
                        let crack_w = 0.0014 + 0.0010 * amt;
                        let dark_seam = (-crack_d / crack_w).exp() * extent;
                        // Lit bevel face catches sharp icy-silver internal reflection; unlit side stays dark
                        let edge_lit = (cnx * glass_lx + cny * glass_ly).abs();
                        let lit_side = ((cnx * glass_lx + cny * glass_ly) * 0.5 + 0.5).powf(2.2);
                        let bevel_glint = (-((crack_d - crack_w * 0.85).abs()) / (crack_w * 0.95)).exp()
                            * (0.14 + 0.86 * lit_side * (0.4 + 0.6 * edge_lit))
                            * extent;

                        // Tight pulverized impact chip crater (crisp micro-fracture sparkle, NOT a blurry orb!)
                        let chip_env = (1.0 - smoothstep(0.012, 0.055 * (0.55 + 0.45 * amt), r)) * amt;
                        let chip_facets = (0.35 + 0.65 * (-crack_d / 0.003).exp()) * chip_env;

                        let shadow = 1.0 - dark_seam * 0.62 * amt;
                        let spec = (bevel_glint * 0.82 + chip_facets * 0.58) * amt;

                        row[i] = to_u8(refr_r * shadow + facet_sheen + spec * 0.90);
                        row[i + 1] = to_u8(refr_g * shadow + facet_sheen * 1.03 + spec * 0.95);
                        row[i + 2] = to_u8(refr_b * shadow + facet_sheen * 1.08 + spec * 1.00);
                    }
                    HeatFractureMode::KintsugiGold => {
                        // Domain-warped organic stoneware fracture seams filled with crisp inlaid 24k gold lacquer (ceramics/03)
                        let qx = px / sc;
                        let qy = py / sc;
                        let w1x = ((qy * 3.8 + 0.65).sin() + 0.45 * (qx * 5.2 - 0.9).cos()) * 0.052;
                        let w1y = ((qx * 4.1 - 0.45).cos() + 0.45 * (qy * 4.9 + 1.1).sin()) * 0.052;
                        let w2x = (value_noise_2d(qx * 6.8 + 3.1, qy * 6.8 + 7.4, seed) - 0.5) * 0.054;
                        let w2y = (value_noise_2d(qx * 6.8 + 17.8, qy * 6.8 + 2.3, seed.wrapping_add(7)) - 0.5) * 0.054;
                        let wx = qx + w1x + w2x;
                        let wy = qy + w1y + w2y;

                        // Pass 1: closest Voronoi shard site
                        let mut best_d2 = 1e9f32;
                        let mut best_id = 0usize;
                        for (idx, &(sx, sy)) in k_seeds.iter().enumerate() {
                            let d2 = (wx - sx).powi(2) + (wy - sy).powi(2);
                            if d2 < best_d2 {
                                best_d2 = d2;
                                best_id = idx;
                            }
                        }
                        let (s1x, s1y) = k_seeds[best_id];
                        let r1x = s1x - wx;
                        let r1y = s1y - wy;

                        // Pass 2: true Euclidean distance to the nearest Voronoi bisector (uniform width to frame edges!)
                        let mut bisector_d = 1e9f32;
                        let mut edge_nx = 0.0f32;
                        let mut edge_ny = 1.0f32;
                        for (idx, &(sx, sy)) in k_seeds.iter().enumerate() {
                            if idx == best_id {
                                continue;
                            }
                            let r2x = sx - wx;
                            let r2y = sy - wy;
                            let diff_x = r2x - r1x;
                            let diff_y = r2y - r1y;
                            let len = (diff_x * diff_x + diff_y * diff_y).sqrt().max(1e-5);
                            let nx = diff_x / len;
                            let ny = diff_y / len;
                            let mid_x = 0.5 * (r1x + r2x);
                            let mid_y = 0.5 * (r1y + r2y);
                            let d_bis = (mid_x * nx + mid_y * ny).abs();
                            if d_bis < bisector_d {
                                bisector_d = d_bis;
                                edge_nx = nx;
                                edge_ny = ny;
                            }
                        }

                        // Subtle organic crack width pinch/swell along the fracture line
                        let width_mod = 0.72 + 0.56 * value_noise_2d(qx * 14.0, qy * 14.0, seed.wrapping_add(61));
                        let seam_w = (0.0042 + 0.0092 * amt) * width_mod;

                        // Subtle per-shard height/position micro-shift
                        let sx_off = (hash_2i(best_id as i32, 31, seed) - 0.5) * amt * 4.0 * s;
                        let sy_off = (hash_2i(best_id as i32, 47, seed) - 0.5) * amt * 4.0 * s;
                        let base = sample_rgba_bilinear(&src, w, h, xf + sx_off, yf + sy_off);

                        // Crisp dark urushi lacquer contact shadow bordering the recessed fracture edges
                        let lip = (-((bisector_d - seam_w * 1.15).abs()) / (seam_w * 0.38).max(1e-4)).exp();
                        let gold_mask = 1.0 - smoothstep(seam_w * 0.78, seam_w * 1.06, bisector_d);

                        let mut r = base[0] * (1.0 - 0.72 * lip * amt);
                        let mut g = base[1] * (1.0 - 0.72 * lip * amt);
                        let mut b = base[2] * (1.0 - 0.72 * lip * amt);

                        if gold_mask > 1e-3 {
                            // Directional one-sided specular glint across the domed gold lacquer fillet
                            let light_dot = (edge_nx * -0.62 + edge_ny * -0.78).clamp(-1.0, 1.0);
                            let u_fillet = (bisector_d / seam_w.max(1e-4)).clamp(0.0, 1.0);
                            let dome_n = (1.0 - u_fillet * u_fillet).max(0.0).sqrt();
                            let side_spec = ((light_dot * 0.55 + 0.45).max(0.0) * dome_n).powf(2.4);
                            let brush = fbm_2d(qx * 36.0, qy * 36.0, seed.wrapping_add(89));
                            let base_gold = 0.52 + 0.34 * dome_n + 0.22 * (brush - 0.45);
                            let glint = side_spec * 0.68;
                            let gold_r = (0.86 * base_gold + 1.00 * glint).clamp(0.0, 1.0);
                            let gold_g = (0.64 * base_gold + 0.86 * glint).clamp(0.0, 1.0);
                            let gold_b = (0.16 * base_gold + 0.42 * glint).clamp(0.0, 1.0);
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
    let pitch_canon = pitch.clamp(4.0, 32.0);
    let p_px = (pitch_canon * s).max(2.0);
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
                        // Average underlying color over each emitter cell to avoid dither point-sampling aliasing
                        let cx_i = (xf / p_px).floor() as i32;
                        let cy_i = (yf / p_px).floor() as i32;
                        let u = (xf / p_px).rem_euclid(1.0) - 0.5;
                        let v = (yf / p_px).rem_euclid(1.0) - 0.5;
                        let base_cx = (cx_i as f32 + 0.5) * p_px;
                        let base_cy = (cy_i as f32 + 0.5) * p_px;
                        let tap = p_px * 0.28;
                        let mut avg = [0.0f32; 3];
                        for oy in [-tap, 0.0, tap] {
                            for ox in [-tap, 0.0, tap] {
                                let smp = sample_rgba_bilinear(&src, w, h, base_cx + ox, base_cy + oy);
                                avg[0] += smp[0];
                                avg[1] += smp[1];
                                avg[2] += smp[2];
                            }
                        }
                        avg[0] /= 9.0;
                        avg[1] /= 9.0;
                        avg[2] /= 9.0;

                        let parity = (cx_i + cy_i).rem_euclid(2) == 0;
                        let d_diamond = |ox: f32, oy: f32, rad: f32| -> f32 {
                            let dd = (u - ox).abs() + (v - oy).abs();
                            1.0 - smoothstep(rad * 0.68, rad, dd)
                        };
                        let g_top = d_diamond(0.0, -0.25, 0.25);
                        let g_bot = d_diamond(0.0, 0.25, 0.25);
                        let rb_left = d_diamond(-0.25, 0.0, 0.29);
                        let rb_right = d_diamond(0.25, 0.0, 0.29);
                        let r_m = if parity { rb_left } else { rb_right };
                        let b_m = if parity { rb_right } else { rb_left };
                        let g_m = g_top.max(g_bot);
                        (
                            (avg[0] * (0.04 + r_m * 2.35)).clamp(0.0, 1.0),
                            (avg[1] * (0.04 + g_m * 1.90)).clamp(0.0, 1.0),
                            (avg[2] * (0.04 + b_m * 2.35)).clamp(0.0, 1.0),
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
                        // Uses canonical pitch_canon (not raster p_px) so optical thickness & hue stay identical from preview to 4K!
                        let qx = px * cos_a - py * sin_a;
                        let qy = px * sin_a + py * cos_a;
                        let lum = luminance(r0, g0, b0);
                        let wave = 0.28 * (qx * 3.4 + 0.4).sin() + 0.20 * (qy * 4.1 - 0.5).cos();
                        let opd = 460.0 + (0.45 * qx + 0.30 * qy + wave + lum * 0.85) * (240.0 + pitch_canon * 12.0);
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
