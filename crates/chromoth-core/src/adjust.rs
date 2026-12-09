use rayon::prelude::*;

use crate::types::{ImageFrame, PreAdjustConfig};

pub const CANONICAL_REF_DIM: f32 = 1600.0;

#[inline]
pub fn compute_spatial_scale(source_w: u32, source_h: u32, working_w: u32, working_h: u32) -> f32 {
    let source_max = source_w.max(source_h).max(1) as f32;
    let working_max = working_w.max(working_h).max(1) as f32;
    let ref_dim = source_max.min(CANONICAL_REF_DIM);
    (working_max / ref_dim).max(0.05)
}

#[inline]
pub fn canonical_grid_dim(dim: u32, eff_step: f32) -> u32 {
    let d = dim.max(1);
    let step = eff_step.max(1.0);
    (((d as f32 / step) - 1e-4).ceil() as u32).clamp(1, d)
}

pub fn apply_pre_adjust(frame: &ImageFrame, cfg: &PreAdjustConfig) -> Vec<[f32; 4]> {
    let brightness = cfg.brightness.clamp(-1.0, 1.0);
    let contrast = cfg.contrast.clamp(-1.0, 1.0);
    let contrast_factor = ((1.0 + contrast) / (1.0001 - contrast.min(0.98))).clamp(0.05, 16.0);
    let inv_gamma = 1.0 / cfg.gamma.clamp(0.2, 3.0);
    let sat = (1.0 + cfg.saturation.clamp(-1.0, 1.0)).max(0.0);
    let invert = cfg.invert;

    frame
        .rgba
        .par_chunks_exact(4)
        .map(|px| {
            let mut r = px[0] as f32 / 255.0;
            let mut g = px[1] as f32 / 255.0;
            let mut b = px[2] as f32 / 255.0;
            let a = px[3] as f32 / 255.0;

            r += brightness;
            g += brightness;
            b += brightness;

            r = (r - 0.5) * contrast_factor + 0.5;
            g = (g - 0.5) * contrast_factor + 0.5;
            b = (b - 0.5) * contrast_factor + 0.5;

            r = r.clamp(0.0, 1.0);
            g = g.clamp(0.0, 1.0);
            b = b.clamp(0.0, 1.0);

            if (inv_gamma - 1.0).abs() > 1e-4 {
                r = r.powf(inv_gamma);
                g = g.powf(inv_gamma);
                b = b.powf(inv_gamma);
            }

            if (sat - 1.0).abs() > 1e-4 {
                let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                r = (lum + (r - lum) * sat).clamp(0.0, 1.0);
                g = (lum + (g - lum) * sat).clamp(0.0, 1.0);
                b = (lum + (b - lum) * sat).clamp(0.0, 1.0);
            }

            if invert {
                r = 1.0 - r;
                g = 1.0 - g;
                b = 1.0 - b;
            }

            [r, g, b, a]
        })
        .collect()
}

pub fn downscale_virtual_grid(
    pixels: &[[f32; 4]],
    width: u32,
    height: u32,
    scale: u32,
) -> (Vec<[f32; 4]>, u32, u32) {
    let s = scale.clamp(1, 32);
    if s == 1 {
        return (pixels.to_vec(), width, height);
    }

    let gw = width.div_ceil(s);
    let gh = height.div_ceil(s);
    let w = width as usize;
    let h = height as usize;
    let s_usize = s as usize;

    let grid: Vec<[f32; 4]> = (0..gh as usize)
        .into_par_iter()
        .flat_map_iter(|gy| {
            let y0 = gy * s_usize;
            let y1 = (y0 + s_usize).min(h);
            (0..gw as usize).map(move |gx| {
                let x0 = gx * s_usize;
                let x1 = (x0 + s_usize).min(w);
                let mut acc = [0.0f32; 4];
                let mut count = 0.0f32;
                for y in y0..y1 {
                    let row = y * w;
                    for x in x0..x1 {
                        let p = pixels[row + x];
                        acc[0] += p[0];
                        acc[1] += p[1];
                        acc[2] += p[2];
                        acc[3] += p[3];
                        count += 1.0;
                    }
                }
                let inv = if count > 0.0 { 1.0 / count } else { 1.0 };
                [acc[0] * inv, acc[1] * inv, acc[2] * inv, acc[3] * inv]
            })
        })
        .collect();

    (grid, gw, gh)
}

pub fn upscale_nearest(
    grid_rgba: &[u8],
    grid_w: u32,
    grid_h: u32,
    out_w: u32,
    out_h: u32,
    scale: u32,
) -> Vec<u8> {
    if grid_w == out_w && grid_h == out_h && scale <= 1 {
        return grid_rgba.to_vec();
    }

    let gw = grid_w as usize;
    let gh = grid_h as usize;
    let ow = out_w as usize;
    let oh = out_h as usize;
    let s = scale.max(1) as usize;

    let mut out = vec![0u8; ow * oh * 4];
    out.par_chunks_exact_mut(ow * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let gy = (y / s).min(gh - 1);
            let src_row = gy * gw;
            for x in 0..ow {
                let gx = (x / s).min(gw - 1);
                let si = (src_row + gx) * 4;
                let di = x * 4;
                row[di..di + 4].copy_from_slice(&grid_rgba[si..si + 4]);
            }
        });
    out
}

pub fn downscale_virtual_grid_to(
    pixels: &[[f32; 4]],
    width: u32,
    height: u32,
    target_w: u32,
    target_h: u32,
) -> (Vec<[f32; 4]>, u32, u32) {
    let gw = target_w.clamp(1, width.max(1));
    let gh = target_h.clamp(1, height.max(1));
    if gw == width && gh == height {
        return (pixels.to_vec(), gw, gh);
    }

    let w = width as usize;
    let h = height as usize;
    let gw_u = gw as usize;
    let gh_u = gh as usize;

    let grid: Vec<[f32; 4]> = (0..gh_u)
        .into_par_iter()
        .flat_map_iter(|gy| {
            let y0 = (gy * h) / gh_u;
            let y1 = (((gy + 1) * h) / gh_u).max(y0 + 1).min(h);
            (0..gw_u).map(move |gx| {
                let x0 = (gx * w) / gw_u;
                let x1 = (((gx + 1) * w) / gw_u).max(x0 + 1).min(w);
                let mut acc = [0.0f32; 4];
                let mut count = 0.0f32;
                for y in y0..y1 {
                    let row = y * w;
                    for x in x0..x1 {
                        let p = pixels[row + x];
                        acc[0] += p[0];
                        acc[1] += p[1];
                        acc[2] += p[2];
                        acc[3] += p[3];
                        count += 1.0;
                    }
                }
                let inv = if count > 0.0 { 1.0 / count } else { 1.0 };
                [acc[0] * inv, acc[1] * inv, acc[2] * inv, acc[3] * inv]
            })
        })
        .collect();

    (grid, gw, gh)
}

pub fn upscale_nearest_to(
    grid_rgba: &[u8],
    grid_w: u32,
    grid_h: u32,
    out_w: u32,
    out_h: u32,
) -> Vec<u8> {
    if grid_w == out_w && grid_h == out_h {
        return grid_rgba.to_vec();
    }

    let gw = grid_w.max(1) as usize;
    let gh = grid_h.max(1) as usize;
    let ow = out_w.max(1) as usize;
    let oh = out_h.max(1) as usize;

    let mut out = vec![0u8; ow * oh * 4];
    out.par_chunks_exact_mut(ow * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let gy = ((y * gh) / oh).min(gh - 1);
            let src_row = gy * gw;
            for x in 0..ow {
                let gx = ((x * gw) / ow).min(gw - 1);
                let si = (src_row + gx) * 4;
                let di = x * 4;
                row[di..di + 4].copy_from_slice(&grid_rgba[si..si + 4]);
            }
        });
    out
}

pub fn resize_frame_if_needed(frame: &ImageFrame, max_dim: u32) -> ImageFrame {
    let max_side = frame.width.max(frame.height);
    if max_side <= max_dim || max_dim == 0 {
        return frame.clone();
    }
    let ratio = max_dim as f32 / max_side as f32;
    let nw = ((frame.width as f32 * ratio).round() as u32).max(1);
    let nh = ((frame.height as f32 * ratio).round() as u32).max(1);

    let sw = frame.width as usize;
    let sh = frame.height as usize;
    let dw = nw as usize;
    let dh = nh as usize;
    let src = frame.rgba.as_slice();
    let scale_x = sw as f32 / dw as f32;
    let scale_y = sh as f32 / dh as f32;

    let mut out = vec![0u8; dw * dh * 4];
    out.par_chunks_exact_mut(dw * 4)
        .enumerate()
        .for_each(|(dy, row)| {
            let fy0 = dy as f32 * scale_y;
            let fy1 = ((dy + 1) as f32 * scale_y).min(sh as f32);
            let y0 = (fy0.floor() as usize).min(sh - 1);
            let y1 = (fy1.ceil() as usize).clamp(y0 + 1, sh);

            for dx in 0..dw {
                let fx0 = dx as f32 * scale_x;
                let fx1 = ((dx + 1) as f32 * scale_x).min(sw as f32);
                let x0 = (fx0.floor() as usize).min(sw - 1);
                let x1 = (fx1.ceil() as usize).clamp(x0 + 1, sw);

                let mut r = 0.0f32;
                let mut g = 0.0f32;
                let mut b = 0.0f32;
                let mut a = 0.0f32;
                let mut wsum = 0.0f32;

                for sy in y0..y1 {
                    let wy = ((sy + 1) as f32).min(fy1) - (sy as f32).max(fy0);
                    if wy <= 0.0 {
                        continue;
                    }
                    let row_off = sy * sw * 4;
                    for sx in x0..x1 {
                        let wx = ((sx + 1) as f32).min(fx1) - (sx as f32).max(fx0);
                        let w = wx * wy;
                        if w <= 0.0 {
                            continue;
                        }
                        let idx = row_off + sx * 4;
                        r += src[idx] as f32 * w;
                        g += src[idx + 1] as f32 * w;
                        b += src[idx + 2] as f32 * w;
                        a += src[idx + 3] as f32 * w;
                        wsum += w;
                    }
                }

                let inv = if wsum > 0.0 { 1.0 / wsum } else { 1.0 };
                let dst = dx * 4;
                row[dst] = (r * inv).round().clamp(0.0, 255.0) as u8;
                row[dst + 1] = (g * inv).round().clamp(0.0, 255.0) as u8;
                row[dst + 2] = (b * inv).round().clamp(0.0, 255.0) as u8;
                row[dst + 3] = (a * inv).round().clamp(0.0, 255.0) as u8;
            }
        });

    ImageFrame {
        width: nw,
        height: nh,
        rgba: out,
    }
}
