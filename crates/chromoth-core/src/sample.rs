use crate::types::ImageFrame;

/// Generates a crisp studio optical test card (3D shaded sphere, smooth ramp,
/// color bars, and fine calibration lines) so users can explore algorithms immediately.
pub fn generate_sample_image(width: u32, height: u32) -> ImageFrame {
    let w = width.max(64);
    let h = height.max(64);
    let mut rgba = vec![0u8; (w * h * 4) as usize];

    let wf = w as f32;
    let hf = h as f32;
    let cx = wf * 0.44;
    let cy = hf * 0.48;
    let radius = wf.min(hf) * 0.30;

    // Light direction (normalized)
    let lx = -0.52f32;
    let ly = -0.55f32;
    let lz = 0.65f32;

    for y in 0..h {
        let yf = y as f32;
        let v = yf / hf;
        for x in 0..w {
            let xf = x as f32;
            let u = xf / wf;

            // Background studio radial gradient + subtle horizon band
            let bg_v = (0.08 + 0.38 * (1.0 - v) + 0.14 * (1.0 - (u - 0.5).abs() * 2.0)).clamp(0.0, 1.0);
            let mut r = bg_v * 0.88;
            let mut g = bg_v * 0.92;
            let mut b = bg_v * 1.05;

            // Fine calibration grid in background
            if x % 48 == 0 || y % 48 == 0 {
                r += 0.05;
                g += 0.05;
                b += 0.06;
            }

            // Right-side vertical tonal & chroma ramp strip
            if u > 0.80 && u < 0.94 && v > 0.08 && v < 0.92 {
                let t = 1.0 - ((v - 0.08) / 0.84);
                if u < 0.87 {
                    // Pure grayscale ramp
                    r = t;
                    g = t;
                    b = t;
                } else {
                    // Warm-to-cool chroma ramp
                    r = (t * 1.35).clamp(0.0, 1.0);
                    g = (1.0 - (t - 0.5).abs() * 2.0).clamp(0.0, 1.0) * 0.92;
                    b = ((1.0 - t) * 1.25).clamp(0.0, 1.0);
                }
            }

            // Secondary metallic ring / halo behind sphere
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

            // Shaded primary optical sphere
            if dist <= radius {
                let nx = dx / radius;
                let ny = dy / radius;
                let nz = (1.0 - nx * nx - ny * ny).max(0.0).sqrt();

                let ndotl = (nx * lx + ny * ly + nz * lz).max(0.0);
                // Blinn-Phong specular highlight
                let hx = lx;
                let hy = ly;
                let hz = lz + 1.0;
                let hlen = (hx * hx + hy * hy + hz * hz).sqrt();
                let spec = ((nx * hx + ny * hy + nz * hz) / hlen).max(0.0).powf(28.0);
                // Warm rim bounce on opposite side
                let rim_bounce = (1.0 - nz).powf(2.6) * ((nx * 0.7 + ny * 0.6).max(0.0));

                let base_r = 0.96;
                let base_g = 0.64;
                let base_b = 0.42;

                r = (0.04 + base_r * ndotl * 0.92 + spec * 0.95 + rim_bounce * 0.55).clamp(0.0, 1.0);
                g = (0.05 + base_g * ndotl * 0.88 + spec * 0.95 + rim_bounce * 0.85).clamp(0.0, 1.0);
                b = (0.08 + base_b * ndotl * 0.94 + spec * 0.95 + rim_bounce * 0.95).clamp(0.0, 1.0);
            }

            // Bottom fine-detail high-frequency bar
            if v > 0.88 && v < 0.94 && u > 0.06 && u < 0.76 {
                let stripe = ((xf * 0.35).sin() * 0.5 + 0.5).powf(1.5);
                r = stripe;
                g = stripe;
                b = stripe;
            }

            let idx = ((y * w + x) * 4) as usize;
            rgba[idx] = (r.clamp(0.0, 1.0) * 255.0).round() as u8;
            rgba[idx + 1] = (g.clamp(0.0, 1.0) * 255.0).round() as u8;
            rgba[idx + 2] = (b.clamp(0.0, 1.0) * 255.0).round() as u8;
            rgba[idx + 3] = 255;
        }
    }

    ImageFrame {
        width: w,
        height: h,
        rgba,
    }
}
