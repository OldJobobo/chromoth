use rayon::prelude::*;

use crate::types::{ImageFrame, PreAdjustConfig};

/// Applies pre-dither tonal adjustments to an RGBA8 frame, returning normalized `[r, g, b, a]` floats in `0.0..=1.0`.
pub fn apply_pre_adjust(frame: &ImageFrame, cfg: &PreAdjustConfig) -> Vec<[f32; 4]> {
    let brightness = cfg.brightness.clamp(-1.0, 1.0);
    let contrast = cfg.contrast.clamp(-1.0, 1.0);
    // Smooth, responsive contrast curve (matches creative photo tools)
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

            // Brightness
            r += brightness;
            g += brightness;
            b += brightness;

            // Contrast around 0.5 midpoint
            r = (r - 0.5) * contrast_factor + 0.5;
            g = (g - 0.5) * contrast_factor + 0.5;
            b = (b - 0.5) * contrast_factor + 0.5;

            r = r.clamp(0.0, 1.0);
            g = g.clamp(0.0, 1.0);
            b = b.clamp(0.0, 1.0);

            // Gamma
            if (inv_gamma - 1.0).abs() > 1e-4 {
                r = r.powf(inv_gamma);
                g = g.powf(inv_gamma);
                b = b.powf(inv_gamma);
            }

            // Saturation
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

/// Area-averages an image onto a virtual dither grid (`ceil(w / scale) x ceil(h / scale)`).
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

/// Crisp nearest-neighbor upscale from the virtual dither grid back to full output resolution.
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

/// Simple bilinear resize for preview capping (keeps previews snappy on huge 4K/8K sources).
pub fn resize_frame_if_needed(frame: &ImageFrame, max_dim: u32) -> ImageFrame {
    let max_side = frame.width.max(frame.height);
    if max_side <= max_dim || max_dim == 0 {
        return frame.clone();
    }
    let ratio = max_dim as f32 / max_side as f32;
    let nw = ((frame.width as f32 * ratio).round() as u32).max(1);
    let nh = ((frame.height as f32 * ratio).round() as u32).max(1);

    let img = image::RgbaImage::from_raw(frame.width, frame.height, frame.rgba.clone())
        .expect("validated ImageFrame");
    let resized = image::imageops::resize(&img, nw, nh, image::imageops::FilterType::Triangle);
    ImageFrame {
        width: nw,
        height: nh,
        rgba: resized.into_raw(),
    }
}
