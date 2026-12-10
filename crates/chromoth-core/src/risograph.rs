use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::palette::{luminance, PaletteSampler};
use crate::print_fx::{cellulose_tile, smoothstep};
use crate::types::{
    PipelineConfig, RisoConfig, RisoDrum, RisoPaperStock, RisoPaperTexture, RisoScreenMode,
    RisoSeparationMode,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RisoInkSpec {
    pub id: String,
    pub name: String,
    pub color: [u8; 3],
}

/// Curated catalog of authentic Risograph spot inks.
pub fn riso_ink_catalog() -> Vec<RisoInkSpec> {
    let entries: &[(&str, &str, [u8; 3])] = &[
        ("fluorescent_pink", "Fluorescent Pink", [255, 72, 176]),
        ("federal_blue", "Federal Blue", [61, 85, 136]),
        ("sunflower", "Sunflower", [255, 181, 17]),
        ("bright_red", "Bright Red", [241, 80, 96]),
        ("teal", "Teal", [0, 131, 138]),
        ("mint", "Mint", [130, 216, 213]),
        ("hunter_green", "Hunter Green", [64, 112, 96]),
        ("kelly_green", "Kelly Green", [103, 179, 70]),
        ("cornflower", "Cornflower", [94, 152, 218]),
        ("fluorescent_orange", "Fluorescent Orange", [255, 108, 47]),
        ("violet", "Violet", [118, 91, 167]),
        ("burgundy", "Burgundy", [145, 78, 114]),
        ("metallic_gold", "Metallic Gold", [172, 147, 110]),
        ("medium_blue", "Medium Blue", [50, 85, 164]),
        ("yellow", "Yellow", [255, 232, 0]),
        ("crimson", "Crimson", [228, 93, 80]),
        ("black", "Black", [24, 24, 28]),
        ("white", "White", [246, 244, 238]),
    ];
    entries
        .iter()
        .map(|&(id, name, color)| RisoInkSpec {
            id: id.to_string(),
            name: name.to_string(),
            color,
        })
        .collect()
}

pub fn paper_stock_u8(stock: RisoPaperStock, custom: Option<[u8; 3]>) -> [u8; 3] {
    match stock {
        RisoPaperStock::WarmCream => [245, 239, 224],
        RisoPaperStock::Newsprint => [227, 221, 206],
        RisoPaperStock::PureWhite => [250, 250, 248],
        RisoPaperStock::Kraft => [204, 176, 136],
        RisoPaperStock::Obsidian => [0, 0, 0],
        RisoPaperStock::Custom => custom.unwrap_or([245, 239, 224]),
    }
}

pub fn paper_stock_rgb(stock: RisoPaperStock, custom: Option<[u8; 3]>) -> [f32; 3] {
    let rgb = paper_stock_u8(stock, custom);
    [
        rgb[0] as f32 / 255.0,
        rgb[1] as f32 / 255.0,
        rgb[2] as f32 / 255.0,
    ]
}

#[inline]
fn hash_u32(mut x: u32) -> f32 {
    x = (x ^ 61) ^ (x >> 16);
    x = x.wrapping_add(x << 3);
    x ^= x >> 4;
    x = x.wrapping_mul(0x27d4eb2d);
    x ^= x >> 15;
    (x & 0xFFFF) as f32 / 65535.0
}

#[inline]
fn hash_cell_u32(ix: i32, iy: i32, seed: u32) -> (f32, f32, f32, f32) {
    let base = (ix as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((iy as u32).wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(1_442_695_041));
    let jx = hash_u32(base ^ 0x9E37_79B9);
    let jy = hash_u32(base.wrapping_add(0x85EB_CA6B));
    let j_act = hash_u32(base.wrapping_add(0xC2B2_AE35));
    let j_rad = hash_u32(base.wrapping_add(0x27D4_EB2F));
    (jx, jy, j_act, j_rad)
}

#[inline]
fn ign_noise(x: f32, y: f32, seed: u32) -> f32 {
    let sx = x + (seed as f32 * 17.31);
    let sy = y + (seed as f32 * 29.73);
    (52.9829189 * (0.06711056 * sx + 0.00583715 * sy).fract()).fract()
}

/// Bilinear lookup into `adjusted` (`width * height` RGBA floats).
#[inline]
fn sample_adjusted(adjusted: &[[f32; 4]], w: usize, h: usize, fx: f32, fy: f32) -> [f32; 4] {
    let x = fx.clamp(0.0, (w - 1) as f32);
    let y = fy.clamp(0.0, (h - 1) as f32);
    let x0 = x.floor() as usize;
    let y0 = y.floor() as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = x - x0 as f32;
    let ty = y - y0 as f32;

    let a = adjusted[y0 * w + x0];
    let b = adjusted[y0 * w + x1];
    let c = adjusted[y1 * w + x0];
    let d = adjusted[y1 * w + x1];

    let mut out = [0.0f32; 4];
    for ch in 0..4 {
        let top = a[ch] * (1.0 - tx) + b[ch] * tx;
        let bot = c[ch] * (1.0 - tx) + d[ch] * tx;
        out[ch] = top * (1.0 - ty) + bot * ty;
    }
    out
}

/// Computes per-drum ink coverage weights (`0.0..=1.0`) for a single source RGB pixel.
fn separate_pixel_to_drums(
    rgb: [f32; 3],
    drums: &[&RisoDrum],
    mode: RisoSeparationMode,
    dark_paper: bool,
) -> [f32; 4] {
    let n = drums.len().min(4);
    let mut weights = [0.0f32; 4];
    if n == 0 {
        return weights;
    }
    // Keep pure black void strictly clean on dark Obsidian stock (ignore dark compression noise)
    if dark_paper && luminance(rgb[0], rgb[1], rgb[2]) < 0.025 {
        return weights;
    }

    match mode {
        RisoSeparationMode::AutoSpot => {
            // Subtractive absorption on light paper; emissive brightness on dark paper
            let target = if dark_paper {
                rgb
            } else {
                [1.0 - rgb[0], 1.0 - rgb[1], 1.0 - rgb[2]]
            };

            let mut basis = [[0.0f32; 3]; 4];
            let mut norm2 = [0.0f32; 4];
            for i in 0..n {
                let c = drums[i].color;
                let ink_rgb = [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0];
                basis[i] = if dark_paper {
                    ink_rgb
                } else {
                    [1.0 - ink_rgb[0], 1.0 - ink_rgb[1], 1.0 - ink_rgb[2]]
                };
                norm2[i] = (basis[i][0] * basis[i][0]
                    + basis[i][1] * basis[i][1]
                    + basis[i][2] * basis[i][2])
                    .max(1e-4);
            }

            // Fast non-negative least squares via 6-pass cyclic coordinate descent
            let mut residual = target;
            for _ in 0..6 {
                for i in 0..n {
                    let b = basis[i];
                    let old_w = weights[i];
                    // Add back current drum contribution to residual
                    let rx = residual[0] + old_w * b[0];
                    let ry = residual[1] + old_w * b[1];
                    let rz = residual[2] + old_w * b[2];
                    let dot = rx * b[0] + ry * b[1] + rz * b[2];
                    let new_w = (dot / norm2[i]).clamp(0.0, 1.0);
                    weights[i] = new_w;
                    residual[0] = rx - new_w * b[0];
                    residual[1] = ry - new_w * b[1];
                    residual[2] = rz - new_w * b[2];
                }
            }
        }
        RisoSeparationMode::LuminanceBands => {
            let lum = luminance(rgb[0], rgb[1], rgb[2]);
            let ink_amount = if dark_paper { lum } else { 1.0 - lum };
            if n == 1 {
                weights[0] = ink_amount;
            } else {
                // Smooth overlapping bands: drum 0 owns lighter midtones, last drum anchors deep shadows
                for i in 0..n {
                    let center = (i as f32 + 0.5) / n as f32;
                    let width = 1.15 / n as f32;
                    let dist = ((ink_amount - center) / width).abs();
                    let band = (1.0 - dist).clamp(0.0, 1.0);
                    // Also allow deeper drums to build up progressively toward shadows
                    let floor_ramp = if i == n - 1 {
                        ((ink_amount - 0.45) / 0.55).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    weights[i] = (band * (0.35 + 0.65 * ink_amount)).max(floor_ramp);
                }
            }
        }
        RisoSeparationMode::ChannelRgb => {
            let c = 1.0 - rgb[0];
            let m = 1.0 - rgb[1];
            let y = 1.0 - rgb[2];
            let k = c.min(m).min(y);
            let vals = if dark_paper {
                [rgb[0], rgb[1], rgb[2], luminance(rgb[0], rgb[1], rgb[2])]
            } else {
                [
                    (c - k * 0.5).clamp(0.0, 1.0),
                    (m - k * 0.5).clamp(0.0, 1.0),
                    (y - k * 0.5).clamp(0.0, 1.0),
                    k,
                ]
            };
            for i in 0..n {
                weights[i] = vals[i];
            }
        }
    }

    for i in 0..n {
        weights[i] = (weights[i] * drums[i].density.clamp(0.0, 1.5)).clamp(0.0, 1.0);
    }
    weights
}

/// Evaluates whether ink prints at pixel `(x, y)` for a drum with coverage `cov` (`0..=1`).
/// Returns ink deposit amount in `0.0..=1.0` (continuous subtle grain or crisp dot).
#[inline]
fn screen_ink_deposit(
    x: f32,
    y: f32,
    cov: f32,
    cell_size: f32,
    drum: &RisoDrum,
    drum_idx: u32,
    frame_seed: u32,
    spatial_scale: f32,
) -> f32 {
    if cov <= 0.008 {
        return 0.0;
    }
    let s = spatial_scale.max(0.05);
    let effective_cs = drum.cell_size.unwrap_or(cell_size).clamp(2.0, 24.0);
    let cs = (effective_cs * s).clamp(1.0, 256.0);
    let nx = x / s;
    let ny = y / s;
    let rad = drum.angle.to_radians();
    let (sin_a, cos_a) = rad.sin_cos();
    let rx = x * cos_a - y * sin_a;
    let ry = x * sin_a + y * cos_a;
    let seed = drum_idx.wrapping_mul(193) ^ frame_seed;

    match drum.screen {
        RisoScreenMode::StochasticGrain => {
            // Blue-noise + subtle coarse soy-ink clumping in canonical resolution space
            let fine = ign_noise(nx.floor(), ny.floor(), seed);
            let coarse_cs = effective_cs * 0.38;
            let coarse_x = (nx / coarse_cs).floor() as u32;
            let coarse_y = (ny / coarse_cs).floor() as u32;
            let clump = hash_u32(
                coarse_x
                    .wrapping_mul(374761393)
                    .wrapping_add(coarse_y.wrapping_mul(668265263))
                    .wrapping_add(seed.wrapping_mul(1442695041)),
            );
            let threshold = fine * 0.72 + clump * 0.28;
            if cov > threshold {
                // Slight organic ink-transfer variance characteristic of soy Riso ink
                let transfer = 0.86 + 0.14 * ign_noise(nx * 0.5, ny * 0.5, seed + 71);
                transfer
            } else {
                0.0
            }
        }
        RisoScreenMode::HalftoneDot => {
            let ux = (rx / cs).rem_euclid(1.0) - 0.5;
            let uy = (ry / cs).rem_euclid(1.0) - 0.5;
            let dist = (ux * ux + uy * uy).sqrt();
            // Subtle micro-grain around dot rim so dots feel inked rather than clinical
            let rim_noise = (ign_noise(nx, ny, seed) - 0.5) * 0.07;
            let radius = cov.sqrt() * 0.68 + rim_noise;
            if dist <= radius {
                let edge = ((radius - dist) * cs * 0.65).clamp(0.25, 1.0);
                edge * (0.88 + 0.12 * ign_noise(rx / s, ry / s, seed + 31))
            } else {
                0.0
            }
        }
        RisoScreenMode::HalftoneLine => {
            let u = (ry / cs).rem_euclid(1.0) - 0.5;
            let dist = u.abs();
            let rim_noise = (ign_noise(nx, ny, seed) - 0.5) * 0.06;
            let half_w = cov * 0.48 + rim_noise;
            if dist <= half_w {
                let edge = ((half_w - dist) * cs * 0.7).clamp(0.25, 1.0);
                edge * (0.88 + 0.12 * ign_noise(rx / s, ry / s, seed + 53))
            } else {
                0.0
            }
        }
        RisoScreenMode::Stipple => {
            let gx = rx / cs;
            let gy = ry / cs;
            let ix = gx.floor() as i32;
            let iy = gy.floor() as i32;
            let fx = gx - ix as f32;
            let fy = gy - iy as f32;
            let rim_noise = (ign_noise(nx, ny, seed) - 0.5) * 0.05;
            let transfer = 0.87 + 0.13 * ign_noise(rx / s, ry / s, seed + 97);

            let mut best_deposit = 0.0f32;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let (jx, jy, j_act, j_rad) = hash_cell_u32(ix + dx, iy + dy, seed);
                    let eff_cov =
                        (cov * 1.08 + (j_act - 0.5) * 0.24 * (1.0 - cov)).clamp(0.0, 1.0);
                    if eff_cov <= 0.015 {
                        continue;
                    }
                    let px = dx as f32 + 0.18 + jx * 0.64;
                    let py = dy as f32 + 0.18 + jy * 0.64;
                    let dist = ((fx - px).powi(2) + (fy - py).powi(2)).sqrt();
                    let radius = eff_cov.sqrt() * (0.60 + 0.14 * j_rad) + rim_noise;
                    if dist <= radius {
                        let edge = ((radius - dist) * cs * 0.72).clamp(0.25, 1.0);
                        best_deposit = best_deposit.max(edge * transfer);
                    }
                }
            }
            best_deposit
        }
    }
}

/// Resolves effective Risograph drum definitions.
/// When `riso.sync_palette` is enabled and `palette_colors` is non-empty:
/// - At most the first 4 enabled drums can print; any enabled overflow drums beyond 4 are muted.
/// - Enabled drums with an explicit in-range `palette_slot` use that exact palette swatch;
///   if a later drum pins the same RGB color as an earlier pinned drum, the duplicate is muted so
///   NNLS separation and SVG export never receive duplicate identical plates.
/// - Remaining enabled drums automatically pull distinct, paper-contrasting ink colors from the
///   active palette ramp (avoiding already-pinned colors).
/// - Surplus auto drums beyond the number of distinct contrasting colors are muted.
pub fn resolve_riso_drums(riso: &RisoConfig, palette_colors: &[[u8; 3]]) -> Vec<RisoDrum> {
    if !riso.sync_palette || palette_colors.is_empty() {
        return riso.drums.clone();
    }

    // Exact integer squared RGB distance against active paper stock (avoids f32/f64 tie flips).
    // (0.14 * 255.0)^2 = 1274.49 -> threshold 1275.
    const PAPER_CONTRAST_THRESHOLD2: i32 = 1275;
    let paper_u8 = paper_stock_u8(riso.paper_stock, riso.custom_paper);
    let paper_dist2 = |c: [u8; 3]| -> i32 {
        let dr = c[0] as i32 - paper_u8[0] as i32;
        let dg = c[1] as i32 - paper_u8[1] as i32;
        let db = c[2] as i32 - paper_u8[2] as i32;
        dr * dr + dg * dg + db * db
    };

    // Collect distinct colors explicitly pinned by the first 4 enabled drums
    let mut pinned_colors: Vec<[u8; 3]> = Vec::new();
    let mut auto_count = 0usize;
    let mut seen_enabled = 0usize;
    for d in &riso.drums {
        if !d.enabled || seen_enabled >= 4 {
            continue;
        }
        seen_enabled += 1;
        if let Some(slot) = d.palette_slot.filter(|&s| s < palette_colors.len()) {
            let c = palette_colors[slot];
            if !pinned_colors.contains(&c) {
                pinned_colors.push(c);
            }
        } else {
            auto_count += 1;
        }
    }

    // Skip swatches nearly identical to the paper stock so auto drums don't print invisible ink
    let filtered: Vec<(usize, [u8; 3])> = palette_colors
        .iter()
        .copied()
        .enumerate()
        .filter(|&(_, c)| paper_dist2(c) >= PAPER_CONTRAST_THRESHOLD2)
        .collect();
    let raw_candidates: Vec<(usize, [u8; 3])> = if filtered.is_empty() {
        palette_colors.iter().copied().enumerate().collect()
    } else {
        filtered
    };

    // Deduplicate exact RGB duplicates while preserving palette order & excluding pinned colors
    let mut candidates: Vec<(usize, [u8; 3])> = Vec::with_capacity(raw_candidates.len());
    for (idx, c) in raw_candidates {
        if !pinned_colors.contains(&c) && !candidates.iter().any(|&(_, k)| k == c) {
            candidates.push((idx, c));
        }
    }

    let auto_assign_count = auto_count.min(candidates.len());
    let mut enabled_idx = 0usize;
    let mut auto_idx = 0usize;
    let mut assigned_pinned_colors: Vec<[u8; 3]> = Vec::new();

    riso.drums
        .iter()
        .map(|d| {
            if !d.enabled {
                return d.clone();
            }
            if enabled_idx >= 4 {
                // Explicitly mute 5th+ enabled overflow drums so they cannot bypass palette sync
                return RisoDrum {
                    enabled: false,
                    ..d.clone()
                };
            }
            enabled_idx += 1;

            // Honor explicit user swatch selection first (muting duplicate RGB pins)
            if let Some(slot) = d.palette_slot.filter(|&s| s < palette_colors.len()) {
                let color = palette_colors[slot];
                if assigned_pinned_colors.contains(&color) {
                    return RisoDrum {
                        enabled: false,
                        ink_id: format!("palette_slot_{slot}"),
                        name: format!(
                            "Swatch {} (#{:02X}{:02X}{:02X})",
                            slot + 1,
                            color[0],
                            color[1],
                            color[2]
                        ),
                        color,
                        ..d.clone()
                    };
                }
                assigned_pinned_colors.push(color);
                return RisoDrum {
                    ink_id: format!("palette_slot_{slot}"),
                    name: format!(
                        "Swatch {} (#{:02X}{:02X}{:02X})",
                        slot + 1,
                        color[0],
                        color[1],
                        color[2]
                    ),
                    color,
                    ..d.clone()
                };
            }

            if auto_idx >= auto_assign_count {
                // Disable surplus auto drums so we never duplicate an ink plate or NNLS basis vector
                auto_idx += 1;
                return RisoDrum {
                    enabled: false,
                    ..d.clone()
                };
            }

            let pick_i = if candidates.len() <= 1 {
                0
            } else if auto_assign_count <= 1 {
                // Pick the single highest-contrast color relative to paper (strict '>' keeps FIRST tie)
                let mut best_i = 0usize;
                let mut best_dist = -1i32;
                for (i, &(_, c)) in candidates.iter().enumerate() {
                    let dist = paper_dist2(c);
                    if dist > best_dist {
                        best_dist = dist;
                        best_i = i;
                    }
                }
                best_i
            } else {
                let num = auto_idx * (candidates.len() - 1) + (auto_assign_count - 1) / 2;
                (num / (auto_assign_count - 1)).min(candidates.len() - 1)
            };
            let (slot, color) = candidates[pick_i];
            auto_idx += 1;
            RisoDrum {
                ink_id: format!("palette_slot_{slot}"),
                name: format!(
                    "Swatch {} (#{:02X}{:02X}{:02X})",
                    slot + 1,
                    color[0],
                    color[1],
                    color[2]
                ),
                color,
                ..d.clone()
            }
        })
        .collect()
}

/// Computes the deterministic per-frame grain seed for Risograph screening.
/// Wraps `frame_index` to `timeline.total_frames` first so loops of any length close seamlessly.
fn compute_riso_frame_seed(cfg: &PipelineConfig, frame_index: u32) -> u32 {
    if cfg.temporal.enabled {
        let step_cadence = cfg.riso.step_frames.clamp(1, 4);
        let loop_frames = cfg.timeline.total_frames.max(1);
        let wrapped = frame_index % loop_frames;
        let step_idx = wrapped / step_cadence;
        step_idx
            .wrapping_mul(37)
            .wrapping_add(cfg.temporal.seed)
    } else {
        0
    }
}

/// Computes effective per-drum `(offset_x, offset_y)` including seamless elliptical misregistration drift.
/// Wraps `frame_index` to `timeline.total_frames` before cadence quantization so loops of any length close seamlessly.
fn compute_riso_drum_offsets(
    cfg: &PipelineConfig,
    active_drums: &[&RisoDrum],
    frame_index: u32,
    spatial_scale: f32,
) -> Vec<(f32, f32)> {
    let s = spatial_scale.max(0.05);
    let drift = cfg.riso.misreg_drift.clamp(0.0, 12.0) * s;
    let step_cadence = cfg.riso.step_frames.clamp(1, 4);
    let loop_frames = cfg.timeline.total_frames.max(1);
    let wrapped = frame_index % loop_frames;
    let q_frame = (wrapped / step_cadence) * step_cadence;
    let phase = (q_frame as f32 / loop_frames as f32) * std::f32::consts::TAU;

    active_drums
        .iter()
        .enumerate()
        .map(|(di, drum)| {
            let ox = drum.offset_x * s;
            let oy = drum.offset_y * s;
            if drift <= 1e-4 {
                (ox, oy)
            } else {
                let angle_off = di as f32 * (std::f32::consts::TAU / 3.0); // 120 deg phase spread per drum
                let jx = (phase + angle_off).sin() * drift;
                let jy = (phase + angle_off + std::f32::consts::FRAC_PI_2).sin() * drift * 0.72;
                (ox + jx, oy + jy)
            }
        })
        .collect()
}

/// Renders the multi-drum Risograph engine at full output resolution.
pub fn render_risograph_frame(
    adjusted: &[[f32; 4]],
    width: u32,
    height: u32,
    cfg: &PipelineConfig,
    sampler: &PaletteSampler,
    frame_index: u32,
) -> (Vec<u8>, u32, u32) {
    render_risograph_frame_scaled(adjusted, width, height, cfg, sampler, frame_index, 1.0)
}

/// Resolution-independent multi-drum Risograph renderer scaled by `spatial_scale`.
pub fn render_risograph_frame_scaled(
    adjusted: &[[f32; 4]],
    width: u32,
    height: u32,
    cfg: &PipelineConfig,
    sampler: &PaletteSampler,
    frame_index: u32,
    spatial_scale: f32,
) -> (Vec<u8>, u32, u32) {
    let riso = &cfg.riso;
    let s = spatial_scale.max(0.05);
    let w = width as usize;
    let h = height as usize;
    let paper = paper_stock_rgb(riso.paper_stock, riso.custom_paper);
    let dark_paper = luminance(paper[0], paper[1], paper[2]) < 0.22;
    let resolved_drums = resolve_riso_drums(riso, &sampler.ramp_u8);
    let active_drums: Vec<&RisoDrum> = resolved_drums.iter().filter(|d| d.enabled).take(4).collect();
    let overprint = riso.overprint.clamp(0.0, 1.0);
    let paper_grain = riso.paper_grain.clamp(0.0, 1.0);
    let cell_size = riso.cell_size.clamp(2.0, 24.0);
    let frame_seed = compute_riso_frame_seed(cfg, frame_index);
    let drum_offsets = compute_riso_drum_offsets(cfg, &active_drums, frame_index, s);
    let use_cellulose = riso.paper_texture == RisoPaperTexture::Cellulose;
    let pulp_tile = if use_cellulose {
        Some(cellulose_tile())
    } else {
        None
    };
    let sheet_ox = if cfg.temporal.enabled {
        (frame_seed.wrapping_mul(73) % 512) as f32
    } else {
        0.0
    };
    let sheet_oy = if cfg.temporal.enabled {
        (frame_seed.wrapping_mul(139) % 512) as f32
    } else {
        0.0
    };

    let mut out = vec![0u8; w * h * 4];

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let yf = y as f32;
            let ny = yf / s;
            for x in 0..w {
                let xf = x as f32;
                let nx = xf / s;
                let base_alpha = adjusted[y * w + x][3];
                if cfg.color.preserve_alpha && base_alpha < 0.02 {
                    let i = x * 4;
                    row[i] = 0;
                    row[i + 1] = 0;
                    row[i + 2] = 0;
                    row[i + 3] = 0;
                    continue;
                }

                // Stable uncoated paper fiber texture (never lifts pure black Obsidian void into gray static)
                let paper_lum = luminance(paper[0], paper[1], paper[2]);
                let (mut col, pulp_height_val) = if let Some(tile) = pulp_tile {
                    if paper_grain > 1e-4 && paper_lum > 0.04 {
                        let pulp = tile.sample(nx * 0.82 + sheet_ox, ny * 0.82 + sheet_oy);
                        let ph = pulp[0];
                        let po = pulp[1];
                        let tooth = pulp[2];
                        let relief = ((ph - 0.48) * 0.16 - po * 0.095 + (tooth - 0.5) * 0.065)
                            * paper_grain
                            * paper_lum;
                        (
                            [
                                (paper[0] * (1.0 + relief)).clamp(0.0, 1.0),
                                (paper[1] * (1.0 + relief * 0.97)).clamp(0.0, 1.0),
                                (paper[2] * (1.0 + relief * 0.92)).clamp(0.0, 1.0),
                            ],
                            ph,
                        )
                    } else {
                        (paper, 0.5)
                    }
                } else {
                    let fiber = if paper_grain > 1e-4 && paper_lum > 0.04 {
                        let sheet_salt = if cfg.temporal.enabled {
                            frame_seed.wrapping_mul(2246822519)
                        } else {
                            0
                        };
                        let n1 = hash_u32(
                            (nx.floor() as u32)
                                .wrapping_mul(374761393)
                                .wrapping_add((ny.floor() as u32).wrapping_mul(668265263))
                                .wrapping_add(sheet_salt),
                        ) - 0.5;
                        let weave = ((nx * 0.25 + (ny * 0.08).sin() * 1.5).sin()
                            + (ny * 0.28 + (nx * 0.07).cos() * 1.5).cos())
                            * 0.5;
                        (n1 * 0.085 + weave * 0.025) * paper_grain * paper_lum
                    } else {
                        0.0
                    };
                    (
                        [
                            (paper[0] + fiber).clamp(0.0, 1.0),
                            (paper[1] + fiber * 0.96).clamp(0.0, 1.0),
                            (paper[2] + fiber * 0.90).clamp(0.0, 1.0),
                        ],
                        0.5,
                    )
                };

                // Apply each drum sequentially with its own physical misregistration offset + drift
                for (di, drum) in active_drums.iter().enumerate() {
                    let (ox, oy) = drum_offsets[di];
                    let sx = xf - ox;
                    let sy = yf - oy;
                    let sampled = sample_adjusted(adjusted, w, h, sx, sy);
                    let weights = separate_pixel_to_drums(
                        [sampled[0], sampled[1], sampled[2]],
                        &active_drums,
                        riso.separation,
                        dark_paper,
                    );
                    let cov = weights[di];
                    let mut deposit = screen_ink_deposit(
                        xf,
                        yf,
                        cov,
                        cell_size,
                        drum,
                        di as u32,
                        frame_seed,
                        s,
                    );

                    // Cellulose raised-fiber ink-miss breakthrough (organic soy ink skipping tall fibers)
                    if use_cellulose && paper_grain > 1e-4 && paper_lum > 0.04 && deposit > 1e-4 {
                        let fiber_miss = smoothstep(0.70, 0.95, pulp_height_val) * paper_grain * 0.34;
                        deposit *= 1.0 - fiber_miss;
                    }

                    if deposit > 1e-4 {
                        let ink = [
                            drum.color[0] as f32 / 255.0,
                            drum.color[1] as f32 / 255.0,
                            drum.color[2] as f32 / 255.0,
                        ];
                        let strength = (deposit * 0.92).clamp(0.0, 1.0);
                        for ch in 0..3 {
                            if dark_paper {
                                // Opaque / screen ink over dark obsidian stock
                                let screen = 1.0 - (1.0 - col[ch]) * (1.0 - ink[ch]);
                                let opaque = col[ch] * (1.0 - strength) + ink[ch] * strength;
                                let blended = opaque * (1.0 - overprint) + screen * overprint;
                                col[ch] = col[ch] * (1.0 - strength) + blended * strength;
                            } else {
                                // Realistic translucent subtractive Multiply overprint vs opaque knockout
                                let mult = col[ch] * (1.0 - strength * (1.0 - ink[ch]));
                                let opaque = col[ch] * (1.0 - strength) + ink[ch] * strength;
                                col[ch] = opaque * (1.0 - overprint) + mult * overprint;
                            }
                        }
                    }
                }

                let i = x * 4;
                row[i] = (col[0].clamp(0.0, 1.0) * 255.0).round() as u8;
                row[i + 1] = (col[1].clamp(0.0, 1.0) * 255.0).round() as u8;
                row[i + 2] = (col[2].clamp(0.0, 1.0) * 255.0).round() as u8;
                row[i + 3] = if cfg.color.preserve_alpha {
                    (base_alpha.clamp(0.0, 1.0) * 255.0).round() as u8
                } else {
                    255
                };
            }
        });

    (out, width, height)
}

#[derive(Debug, Clone)]
pub struct RisoPlateMask {
    pub id: String,
    pub name: String,
    pub color: [u8; 3],
    pub mask: Vec<bool>,
}

/// Computes per-drum binary ink masks for true multi-plate Risograph SVG export.
pub fn extract_riso_plate_masks(
    adjusted: &[[f32; 4]],
    width: u32,
    height: u32,
    cfg: &PipelineConfig,
    palette_colors: Option<&[[u8; 3]]>,
    frame_index: u32,
    stride: u32,
) -> (Vec<RisoPlateMask>, usize, usize) {
    extract_riso_plate_masks_scaled(
        adjusted,
        width,
        height,
        cfg,
        palette_colors,
        frame_index,
        stride,
        1.0,
    )
}

/// Resolution-independent per-drum binary ink mask extraction matching `render_risograph_frame_scaled`.
#[allow(clippy::too_many_arguments)]
pub fn extract_riso_plate_masks_scaled(
    adjusted: &[[f32; 4]],
    width: u32,
    height: u32,
    cfg: &PipelineConfig,
    palette_colors: Option<&[[u8; 3]]>,
    frame_index: u32,
    stride: u32,
    spatial_scale: f32,
) -> (Vec<RisoPlateMask>, usize, usize) {
    let riso = &cfg.riso;
    let s = spatial_scale.max(0.05);
    let st = stride.clamp(1, 32) as usize;
    let w = width as usize;
    let h = height as usize;
    let gw = w.div_ceil(st);
    let gh = h.div_ceil(st);
    let paper = paper_stock_rgb(riso.paper_stock, riso.custom_paper);
    let dark_paper = luminance(paper[0], paper[1], paper[2]) < 0.22;
    let resolved_drums = resolve_riso_drums(riso, palette_colors.unwrap_or(&[]));
    let active_drums: Vec<&RisoDrum> = resolved_drums.iter().filter(|d| d.enabled).take(4).collect();
    let cell_size = riso.cell_size.clamp(2.0, 24.0);
    let frame_seed = compute_riso_frame_seed(cfg, frame_index);
    let drum_offsets = compute_riso_drum_offsets(cfg, &active_drums, frame_index, s);

    let plates = active_drums
        .iter()
        .enumerate()
        .map(|(di, drum)| {
            let (ox, oy) = drum_offsets[di];
            let mut mask = vec![false; gw * gh];
            for gy in 0..gh {
                let py = (gy * st).min(h - 1);
                let sy = py as f32;
                for gx in 0..gw {
                    let px = (gx * st).min(w - 1);
                    let sx = px as f32;
                    // Gate transparency on the destination pixel to match `render_risograph_frame` 1:1
                    if cfg.color.preserve_alpha && adjusted[py * w + px][3] < 0.02 {
                        continue;
                    }
                    let sampled = sample_adjusted(adjusted, w, h, sx - ox, sy - oy);
                    let weights = separate_pixel_to_drums(
                        [sampled[0], sampled[1], sampled[2]],
                        &active_drums,
                        riso.separation,
                        dark_paper,
                    );
                    let deposit = screen_ink_deposit(
                        sx,
                        sy,
                        weights[di],
                        cell_size,
                        drum,
                        di as u32,
                        frame_seed,
                        s,
                    );
                    mask[gy * gw + gx] = deposit > 0.32;
                }
            }
            RisoPlateMask {
                id: drum.id.clone(),
                name: drum.name.clone(),
                color: drum.color,
                mask,
            }
        })
        .collect();

    (plates, gw, gh)
}
