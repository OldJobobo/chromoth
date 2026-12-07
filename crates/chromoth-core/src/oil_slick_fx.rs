//! Phase 1 Procedural Optics Module: Oil Slick Thin-Film Interference.
//!
//! `apply_oil_slick`: Domain-warped hydrodynamic film thickness with multi-order
//! Newton thin-film spectral interference on glossy dark or image-guided substrates.

use std::f32::consts::TAU;

use rayon::prelude::*;

use crate::palette::luminance;
use crate::print_fx::{fbm_2d, smoothstep, value_noise_2d};
use crate::types::ImageFrame;

#[inline]
fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Evaluates physically inspired multi-order Newton thin-film interference RGB reflectance
/// for optical path difference `opd_nm` (typically `100..2200 nm`) with smooth high-order pastel decay.
#[inline]
fn newton_thin_film_rgb(opd_nm: f32) -> [f32; 3] {
    // Cauchy-slightly-dispersed RGB wavelengths with pi phase shift at air->oil boundary
    const LAMBDA_R: f32 = 648.0;
    const LAMBDA_G: f32 = 532.0;
    const LAMBDA_B: f32 = 456.0;
    const PI: f32 = std::f32::consts::PI;

    let band = |lam: f32| -> f32 {
        let phase = (2.0 * PI * opd_nm) / lam;
        let order = opd_nm / lam;
        // Coherence envelope: rich saturated 1st..3rd orders -> softer opalescent higher orders
        let coh = (-0.085 * (order - 0.5).max(0.0)).exp();
        let mod_val = 0.5 - 0.5 * phase.cos();
        (0.5 + (mod_val - 0.5) * coh).clamp(0.0, 1.0)
    };

    [band(LAMBDA_R), band(LAMBDA_G), band(LAMBDA_B)]
}

/// Post-FX: Swirling Thin-Film Hydrocarbon / Soap-Bubble Oil Slick Interference.
#[allow(clippy::too_many_arguments)]
pub fn apply_oil_slick(
    frame: &mut ImageFrame,
    frame_index: u32,
    total_frames: u32,
    thickness: f32,
    swirl: f32,
    scale: f32,
    iridescence: f32,
    edge_flow: f32,
    wet_contrast: f32,
    speed: f32,
    seed: u32,
    spatial_scale: f32,
) {
    let irid = iridescence.clamp(0.0, 1.0);
    let wet = wet_contrast.clamp(0.0, 1.0);
    if irid <= 1e-4 && wet <= 1e-4 {
        return;
    }

    let w = frame.width as usize;
    let h = frame.height as usize;
    let wf = w.max(1) as f32;
    let hf = h.max(1) as f32;
    let min_d = wf.min(hf).max(1.0);

    let total = total_frames.max(1);
    let u_lin = (frame_index % total) as f32 / total as f32;
    let phase = u_lin * TAU * speed.clamp(0.0, 4.0);
    let (sp, cp) = phase.sin_cos();

    let thk = thickness.clamp(0.2, 3.0);
    let sw = swirl.clamp(0.0, 1.0);
    let sc = scale.clamp(0.3, 3.0);
    let ef = edge_flow.clamp(0.0, 1.0);
    let step = (spatial_scale.max(0.05) * 1.5).round().max(1.0) as usize;
    let src = frame.rgba.clone();

    frame
        .rgba
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let py = (2.0 * y as f32 - hf) / min_d;
            let ym = y.saturating_sub(step);
            let yp = (y + step).min(h - 1);

            for x in 0..w {
                let si = (y * w + x) * 4;
                if src[si + 3] == 0 {
                    continue;
                }
                let xm = x.saturating_sub(step);
                let xp = (x + step).min(w - 1);
                let px = (2.0 * x as f32 - wf) / min_d;

                let r0 = src[si] as f32 / 255.0;
                let g0 = src[si + 1] as f32 / 255.0;
                let b0 = src[si + 2] as f32 / 255.0;
                let lum = luminance(r0, g0, b0);

                // Local image gradient + luminance slope pools oil film along physical edges
                let lx0 = luminance(
                    src[(y * w + xm) * 4] as f32 / 255.0,
                    src[(y * w + xm) * 4 + 1] as f32 / 255.0,
                    src[(y * w + xm) * 4 + 2] as f32 / 255.0,
                );
                let lx1 = luminance(
                    src[(y * w + xp) * 4] as f32 / 255.0,
                    src[(y * w + xp) * 4 + 1] as f32 / 255.0,
                    src[(y * w + xp) * 4 + 2] as f32 / 255.0,
                );
                let ly0 = luminance(
                    src[(ym * w + x) * 4] as f32 / 255.0,
                    src[(ym * w + x) * 4 + 1] as f32 / 255.0,
                    src[(ym * w + x) * 4 + 2] as f32 / 255.0,
                );
                let ly1 = luminance(
                    src[(yp * w + x) * 4] as f32 / 255.0,
                    src[(yp * w + x) * 4 + 1] as f32 / 255.0,
                    src[(yp * w + x) * 4 + 2] as f32 / 255.0,
                );
                let gx = lx1 - lx0;
                let gy = ly1 - ly0;
                let edge_mag = (gx * gx + gy * gy).sqrt();

                let qx = px * sc * 1.45 + gx * ef * 0.85;
                let qy = py * sc * 1.45 + gy * ef * 0.85;

                // Two-stage seamless looping hydrodynamic curl/fBm swirl
                let loop_x = cp * 0.32;
                let loop_y = sp * 0.32;
                let wx = fbm_2d(qx + loop_x, qy + loop_y, seed) - 0.5;
                let wy = fbm_2d(qx - loop_y + 3.7, qy + loop_x + 5.1, seed.wrapping_add(17)) - 0.5;
                let adv_x = qx + wx * (0.45 + 1.65 * sw);
                let adv_y = qy + wy * (0.45 + 1.65 * sw);

                let f2 = fbm_2d(
                    adv_x * 1.7 - loop_x * 0.8,
                    adv_y * 1.7 + loop_y * 0.8,
                    seed.wrapping_add(43),
                );
                let micro_ripple = value_noise_2d(adv_x * 4.2, adv_y * 4.2, seed.wrapping_add(89));

                // Film optical path difference (OPD) in nanometers
                let opd = (140.0
                    + thk
                        * (420.0 * f2
                            + 240.0 * micro_ripple
                            + 260.0 * ef * (lum + edge_mag * 1.2)))
                    .clamp(80.0, 2400.0);
                let film_rgb = newton_thin_film_rgb(opd);

                // Wet asphalt / glossy dielectric darkening + grazing Fresnel specular sheen
                let wet_darken = 1.0 - wet * 0.52 * (1.0 - lum * 0.65);
                let base_r = r0 * wet_darken;
                let base_g = g0 * wet_darken;
                let base_b = b0 * wet_darken;

                // Specular gloss highlights along film vortex crests & bright edges
                let crest = smoothstep(0.62, 0.92, f2 * 0.72 + micro_ripple * 0.28);
                let sheen = wet * 0.18 * crest;

                // Blend iridescent film via screen-like energy exchange over wet substrate
                let blend_w = irid * (0.35 + 0.65 * (0.28 + 0.55 * lum + 0.45 * edge_mag).min(1.0));
                let out_r = (base_r * (1.0 - blend_w * 0.38) + film_rgb[0] * blend_w * 0.95 + sheen)
                    .clamp(0.0, 1.0);
                let out_g = (base_g * (1.0 - blend_w * 0.38) + film_rgb[1] * blend_w * 0.95 + sheen)
                    .clamp(0.0, 1.0);
                let out_b = (base_b * (1.0 - blend_w * 0.38) + film_rgb[2] * blend_w * 0.95 + sheen)
                    .clamp(0.0, 1.0);

                row[x * 4] = to_u8(out_r);
                row[x * 4 + 1] = to_u8(out_g);
                row[x * 4 + 2] = to_u8(out_b);
            }
        });
}
