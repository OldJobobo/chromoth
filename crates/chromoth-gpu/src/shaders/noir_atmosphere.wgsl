struct NoirParams {
    width: u32,
    height: u32,
    mode: u32,
    seed: u32,
    inten: f32,
    sc: f32,
    warm: f32,
    s: f32,
    phase: f32,
    angle_rad: f32,
    sin_a: f32,
    cos_a: f32,
}

@group(0) @binding(0) var<uniform> params: NoirParams;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var aux_tex: texture_2d<f32>;
@group(0) @binding(3) var dst_tex: texture_storage_2d<rgba16float, write>;

fn eval_volumetric_beam(
    px: f32,
    py: f32,
    ox: f32,
    oy: f32,
    aim_a: f32,
    beam_w: f32,
    ray_seed: u32,
    sc: f32,
    phase: f32
) -> vec2<f32> {
    let vx = px - ox;
    let vy = py - oy;
    let dist = max(sqrt(vx * vx + vy * vy), 0.05);
    let ray_a = atan2(vy, vx);
    var da = rem_euclid_f32(ray_a - aim_a, TAU);
    if (da > PI) {
        da -= TAU;
    }
    let dc = da / (beam_w * 0.42);
    let dp = da / (beam_w * 1.15);
    let core = exp(-(dc * dc));
    let penumbra = exp(-(dp * dp));
    let profile = 0.68 * core + 0.32 * penumbra;
    let shafts = 0.54 + 0.46 * fbm_2d(da * (26.0 / sc) + 0.14 * cos(phase), dist * 0.55 - 0.22 * sin(phase), ray_seed);
    let atten = 1.0 / (0.48 + dist * dist * 0.085);
    return vec2<f32>(profile * shafts * atten, core * atten);
}

@compute @workgroup_size(16, 16, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= params.width || gid.y >= params.height) {
        return;
    }
    let p = vec2<i32>(gid.xy);
    if (params.mode == 10u) {
        let a = textureLoad(src_tex, p, 0).rgb;
        let b = textureLoad(aux_tex, p, 0).rgb;
        textureStore(dst_tex, p, vec4<f32>(a * 0.72 + b * 1.35, 1.0));
        return;
    }

    let c0 = textureLoad(src_tex, p, 0);
    if (c0.a <= 1e-4) {
        textureStore(dst_tex, p, c0);
        return;
    }

    let w = i32(params.width);
    let h = i32(params.height);
    let wf = max(f32(params.width), 1.0);
    let hf = max(f32(params.height), 1.0);
    let min_d = min(wf, hf);
    let aspect = wf / max(min_d, 1.0);
    let xf = f32(gid.x);
    let yf = f32(gid.y);
    let px = (2.0 * xf - wf) / min_d;
    let py = (2.0 * yf - hf) / min_d;
    let u = xf / wf;
    let v = yf / hf;
    let lamp_col = vec3<f32>(0.62 + 0.38 * params.warm, 0.76 + 0.08 * params.warm, 0.96 - 0.48 * params.warm);
    let inten = params.inten;
    let sc = params.sc;
    let phase = params.phase;
    let seed = params.seed;
    var rgb = c0.rgb;

    if (params.mode == 0u) {
        let qx = px * params.cos_a - py * params.sin_a;
        let qy = px * params.sin_a + py * params.cos_a;
        let slat_period = 0.25 / sc;
        let sway = 0.032 * sin(phase);
        let slat = rem_euclid_f32((qy + sway) / slat_period, 1.0);
        let penumbra = 0.045 + 0.095 * sstep(-0.9, 1.1, qx);
        let slat_lit = sstep(0.24 - penumbra, 0.24 + penumbra, slat) * (1.0 - sstep(0.76 - penumbra, 0.76 + penumbra, slat));
        let mullion = 1.0 - 0.58 * gauss((qx + 0.08) / (0.028 + 0.018 * penumbra));
        let win_env = (1.0 - sstep(0.78 * aspect, 1.18 * aspect, abs(qx))) * (1.0 - sstep(0.76, 1.14, abs(qy)));
        let beam_mask = slat_lit * mullion * (0.24 + 0.76 * win_env);

        let dust_lo = fbm_2d(px * 2.4 + 0.16 * cos(phase), py * 2.4 + 0.16 * sin(phase), seed);
        let dust_hi = value_noise_2d(qx * 1.8 - 0.12 * cos(phase), qy * 9.5 + 0.12 * sin(phase), seed + 17u);
        let shadow_dark = 1.0 - inten * 0.78 * (1.0 - beam_mask);
        let lit_lift = 1.0 + beam_mask * inten * 0.24;
        let haze = beam_mask * inten * (0.06 + 0.14 * dust_lo * (0.55 + 0.45 * dust_hi));
        let lr = clamp(rgb.r * shadow_dark * lit_lift, 0.0, 1.0);
        let lg = clamp(rgb.g * shadow_dark * lit_lift, 0.0, 1.0);
        let lb = clamp(rgb.b * shadow_dark * lit_lift * (1.0 + 0.08 * (1.0 - beam_mask) * inten), 0.0, 1.0);
        let base_l = vec3<f32>(lr, lg, lb);
        rgb = clamp(base_l + (vec3<f32>(1.0) - base_l) * lamp_col * haze, vec3<f32>(0.0), vec3<f32>(1.0));
    } else if (params.mode == 1u) {
        let smoke_lo = fbm_2d(px * (1.8 / sc) + 0.22 * cos(phase), py * (1.8 / sc) + 0.14 * sin(phase), seed);
        let smoke_hi = fbm_2d(px * (4.4 / sc) - 0.18 * sin(phase) + 0.35 * smoke_lo, py * (4.4 / sc) + 0.18 * cos(phase), seed + 29u);
        let fog_density = 0.42 + 0.68 * smoke_lo + 0.36 * smoke_hi;

        let mx = px * 42.0 + 0.55 * cos(phase);
        let my = py * 42.0 - 0.38 * sin(phase);
        let mcx = i32(floor(mx));
        let mcy = i32(floor(my));
        let mfx = rem_euclid_f32(mx, 1.0) - 0.5 - 0.45 * (hash_2i(mcx, mcy, seed + 71u) - 0.5);
        let mfy = rem_euclid_f32(my, 1.0) - 0.5 - 0.45 * (hash_2i(mcx + 11, mcy + 5, seed + 79u) - 0.5);
        let md = sqrt(mfx * mfx + mfy * mfy);
        let mote_prob = sstep(0.84, 0.97, hash_2i(mcx + 3, mcy + 17, seed + 83u));
        let dust_mote = (1.0 - sstep(0.015, 0.075, md)) * mote_prob;

        let aim1 = clamp(0.56 + params.angle_rad * 0.30 + 0.24 * sin(phase), 0.22, 1.12);
        let res1 = eval_volumetric_beam(px, py, -(aspect + 0.52), -1.36, aim1, 0.23 * sqrt(sc), seed + 11u, sc, phase);
        let aim2 = clamp(PI - 0.58 - params.angle_rad * 0.26 + 0.20 * cos(phase), PI - 1.15, PI - 0.22);
        let res2 = eval_volumetric_beam(px, py, aspect + 0.62, -1.44, aim2, 0.21 * sqrt(sc), seed + 37u, sc, phase);

        let raw_beam = clamp(res1.x * 1.18 + res2.x * 0.64, 0.0, 1.65);
        let core_hit = clamp(res1.y + res2.y * 0.55, 0.0, 1.25);
        let vol_scatter = clamp(raw_beam * fog_density * 0.56, 0.0, 1.2);

        let scene_dim = 1.0 - inten * 0.62 * (1.0 - clamp(raw_beam, 0.0, 1.0));
        let scene_lift = 1.0 + raw_beam * inten * 0.52;
        let lr = clamp(rgb.r * scene_dim * scene_lift, 0.0, 1.0);
        let lg = clamp(rgb.g * scene_dim * scene_lift, 0.0, 1.0);
        let lb = clamp(rgb.b * scene_dim * scene_lift * (1.0 + 0.09 * (1.0 - clamp(raw_beam, 0.0, 1.0)) * inten), 0.0, 1.0);
        let base_l = vec3<f32>(lr, lg, lb);
        let haze = vol_scatter * inten * 0.56 + dust_mote * core_hit * inten * 0.32;
        rgb = clamp(base_l + (vec3<f32>(1.0) - base_l) * lamp_col * haze, vec3<f32>(0.0), vec3<f32>(1.0));
    } else if (params.mode == 2u) {
        let ppx = textureLoad(aux_tex, p, 0).rgb;
        let shimmer = 0.72 + 0.28 * value_noise_2d(px * 22.0 + 0.55 * cos(phase), py * 4.5 + 0.65 * sin(phase), seed + 13u);
        let gain = inten * 1.45 * shimmer;
        rgb = clamp(rgb + ppx * lamp_col * gain * (vec3<f32>(1.0) - rgb * 0.35), vec3<f32>(0.0), vec3<f32>(1.0));
    } else if (params.mode == 3u) {
        let rx = px / sc;
        let ry = py / sc;
        let fog_n = fbm_2d(rx * 3.2, ry * 2.2, seed + 7u);
        let micro_fog = fbm_2d(rx * 14.0, ry * 14.0, seed);
        var clear = 0.0;
        var best_drop_d = 10.0;
        var drop_vx = 0.0;
        var drop_vy = 0.0;
        var drop_scale = 1.0;

        for (var li = 0; li < 2; li = li + 1) {
            let col_pitch = select(0.15, 0.24, li == 0);
            let speed_mul = select(2.0, 1.0, li == 0);
            let size_mul = select(0.62, 1.0, li == 0);
            let lseed = select(109, 41, li == 0);
            let base_col = i32(floor(rx / col_pitch + 0.5));
            for (var ci = -1; ci <= 1; ci = ci + 1) {
                let irow = base_col + ci;
                let h0 = hash_2i(irow, lseed, seed);
                let h1 = hash_2i(irow, lseed + 7, seed);
                let h2 = hash_2i(irow, lseed + 13, seed);
                if (h0 < 0.22) { continue; }
                let center = f32(irow) * col_pitch + col_pitch * 0.34 * (h1 - 0.5);
                let prog = rem_euclid_f32(h2 + (phase / TAU) * speed_mul, 1.0);
                let drop_y = -1.18 + prog * 2.36;
                let line_x = center + (0.022 * size_mul) * sin(4.1 * ry + h0 * TAU) + (0.009 * size_mul) * sin(9.7 * ry + h1 * TAU);
                let drop_w = (0.011 + 0.010 * h0) * size_mul;
                let trail_w = drop_w * 0.72;
                let d_track = abs(rx - line_x) - trail_w;
                let behind = 1.0 - sstep(drop_y - 0.025, drop_y + 0.01, ry);
                let wake_fade = sstep(drop_y - 1.25, drop_y - 0.12, ry);
                clear = max(clear, behind * (0.48 + 0.52 * wake_fade) * (1.0 - sstep(-0.005, 0.006, d_track)));

                let drop_cx = center + (0.022 * size_mul) * sin(4.1 * drop_y + h0 * TAU) + (0.009 * size_mul) * sin(9.7 * drop_y + h1 * TAU);
                let drop_h = drop_w * (1.55 + 0.45 * h1);
                let dvy = (ry - drop_y) / drop_h;
                let taper = max(1.0 + 0.34 * clamp(dvy, -1.0, 1.0), 0.32);
                let dvx = (rx - drop_cx) / (drop_w * taper);
                let dr = sqrt(dvx * dvx + dvy * dvy);
                if (dr < best_drop_d) {
                    best_drop_d = dr;
                    drop_vx = dvx;
                    drop_vy = dvy;
                    drop_scale = size_mul;
                }

                let sat_cell = i32(floor(ry * 16.0));
                let sh = hash_2i(irow * 31 + sat_cell, lseed + 29, seed);
                if (behind > 0.5 && sh > 0.72 && abs(ry - drop_y) > drop_h * 1.4) {
                    let sy = (f32(sat_cell) + 0.25 + 0.5 * hash_2i(sat_cell, irow, seed + 17u)) / 16.0;
                    let sx_m = center + (0.022 * size_mul) * sin(4.1 * sy + h0 * TAU) + (0.009 * size_mul) * sin(9.7 * sy + h1 * TAU);
                    let sx = sx_m + (sh - 0.85) * drop_w * 1.2;
                    let sr = drop_w * (0.34 + 0.28 * (sh - 0.72) / 0.28);
                    let svx = (rx - sx) / sr;
                    let svy = (ry - sy) / (sr * 1.25);
                    let sd = sqrt(svx * svx + svy * svy);
                    if (sd < best_drop_d) {
                        best_drop_d = sd;
                        drop_vx = svx;
                        drop_vy = svy;
                        drop_scale = size_mul * 0.48;
                    }
                }
            }
        }

        let fog_amt = clamp(inten * (0.58 + 0.32 * fog_n) * (1.0 - clear * 0.94), 0.0, 0.92);
        let bp = textureLoad(aux_tex, p, 0).rgb;
        let frost = 0.045 * (micro_fog - 0.5) * fog_amt;
        let mist_c = clamp(vec3<f32>(
            bp.r * (1.0 - 0.14 * fog_amt) + (0.16 + 0.10 * params.warm) * fog_amt + frost,
            bp.g * (1.0 - 0.12 * fog_amt) + (0.20 + 0.05 * params.warm) * fog_amt + frost,
            bp.b * (1.0 - 0.09 * fog_amt) + (0.27 - 0.07 * params.warm) * fog_amt + frost
        ), vec3<f32>(0.0), vec3<f32>(1.0));
        rgb = mix(rgb, mist_c, fog_amt);

        var bead_hit = 0.0;
        var bvx = 0.0;
        var bvy = 0.0;
        for (var bi = 0; bi < 2; bi = bi + 1) {
            let grid_f = select(34.0, 19.0, bi == 0);
            let bseed = select(53u, 19u, bi == 0);
            let thresh = select(0.50, 0.56, bi == 0);
            let cx = i32(floor(rx * grid_f));
            let cy = i32(floor(ry * grid_f));
            let prob = hash_2i(cx + 17, cy + 5, seed + bseed + 11u);
            if (prob > thresh) {
                let fx = rem_euclid_f32(rx * grid_f, 1.0) - 0.5 - 0.52 * (hash_2i(cx, cy, seed + bseed) - 0.5);
                let fy = rem_euclid_f32(ry * grid_f, 1.0) - 0.5 - 0.52 * (hash_2i(cx + 7, cy + 13, seed + bseed + 3u) - 0.5);
                let br = 0.09 + 0.16 * pow((prob - thresh) / (1.0 - thresh), 1.3);
                let bd = sqrt(fx * fx + (fy * 0.88) * (fy * 0.88)) / br;
                if (bd < 1.0 && clear < 0.55) {
                    let mask = (1.0 - sstep(0.65, 1.0, bd)) * (1.0 - clear);
                    if (mask > bead_hit) {
                        bead_hit = mask;
                        bvx = fx / br;
                        bvy = fy / br;
                    }
                }
            }
        }
        if (bead_hit > 1e-3 && best_drop_d >= 1.02) {
            let refr = sample_rgba_bilinear(src_tex, xf - bvx * 14.0 * params.s, yf - bvy * 18.0 * params.s, w, h).rgb;
            let refr_luma = lum709(refr);
            let glint = gauss(sqrt((bvx + 0.32) * (bvx + 0.32) + (bvy + 0.36) * (bvy + 0.36)) / 0.28) * (0.14 + 0.36 * refr_luma);
            let lower_shad = sstep(0.35, 0.95, bvy) * 0.18;
            let bw = bead_hit * inten * 0.85;
            rgb = mix(rgb, clamp(refr * (1.0 - lower_shad) + vec3<f32>(glint), vec3<f32>(0.0), vec3<f32>(1.0)), bw);
        }
        if (best_drop_d < 1.08) {
            let in_drop = 1.0 - sstep(0.84, 1.02, best_drop_d);
            let bottom_shadow = gauss((best_drop_d - 1.0) / 0.06) * sstep(-0.1, 0.75, drop_vy) * 0.28 * inten;
            let lens_k = max(1.0 - best_drop_d * best_drop_d * 0.45, 0.15);
            let refr = sample_rgba_bilinear(
                src_tex,
                xf - drop_vx * (24.0 * drop_scale * sc * params.s * lens_k),
                yf - drop_vy * (30.0 * drop_scale * sc * params.s * lens_k),
                w,
                h
            ).rgb;
            let refr_luma = lum709(refr);
            let spec_d = sqrt(((drop_vx + 0.30) * 1.1) * ((drop_vx + 0.30) * 1.1) + ((drop_vy + 0.35) * 1.25) * ((drop_vy + 0.35) * 1.25));
            let spec = gauss(spec_d / 0.16) * (0.16 + 0.44 * refr_luma);
            let caustic_d = sqrt(((drop_vx - 0.10) * 0.95) * ((drop_vx - 0.10) * 0.95) + ((drop_vy - 0.52) * 1.65) * ((drop_vy - 0.52) * 1.65));
            let caustic = gauss(caustic_d / 0.28) * (0.08 + 0.26 * refr_luma);
            let fresnel_top = gauss((best_drop_d - 0.90) / 0.08) * sstep(0.2, -0.7, drop_vy) * 0.14;
            let lip_dark = 1.0 - gauss((best_drop_d - 0.92) / 0.08) * sstep(-0.2, 0.85, drop_vy) * 0.24;
            let dw = in_drop * (0.65 + 0.35 * inten);
            let drop_c = clamp(refr * lip_dark + lamp_col * spec + (vec3<f32>(0.4) + refr * 0.6) * caustic + vec3<f32>(fresnel_top), vec3<f32>(0.0), vec3<f32>(1.0));
            rgb = mix(rgb * (1.0 - bottom_shadow), drop_c, dw);
        }
    } else {
        let qx = (u - 0.5) * params.cos_a - (v - 0.5) * params.sin_a + 0.5;
        let qy = (u - 0.5) * params.sin_a + (v - 0.5) * params.cos_a + 0.5;
        let n1 = fbm_2d(qx * (3.2 / sc) + 0.4 * cos(phase), qy * (2.2 / sc) + 0.4 * sin(phase), seed);
        let n2 = fbm_2d(qx * (4.6 / sc) - 0.3 * sin(phase), qy * (3.4 / sc) + 0.3 * cos(phase), seed + 29u);
        let el_d = max(qx, 0.0) * (4.2 / sc);
        let er_d = max(1.0 - qx, 0.0) * (4.8 / sc);
        let edge_l = exp(-(el_d * el_d)) * (0.35 + 0.95 * n1) * (0.55 + 0.45 * (1.0 - clamp(qy, 0.0, 1.0)));
        let edge_r = exp(-(er_d * er_d)) * (0.30 + 0.95 * n2) * (0.45 + 0.55 * clamp(qy, 0.0, 1.0));
        let leak1 = edge_l * inten * (0.68 + 0.32 * sin(phase)) * 0.85;
        let leak2 = edge_r * inten * (0.68 + 0.32 * cos(phase)) * 0.78;
        let lr = leak1 * (1.02 + 0.08 * params.warm) + leak2 * (0.92 - 0.10 * params.warm);
        let lg = leak1 * (0.32 + 0.24 * params.warm) + leak2 * (0.16 + 0.14 * params.warm);
        let lb = leak1 * (0.06 + 0.12 * (1.0 - params.warm)) + leak2 * (0.48 * (1.0 - params.warm) + 0.10);
        rgb = vec3<f32>(soft_screen(rgb.r, lr), soft_screen(rgb.g, lg), soft_screen(rgb.b, lb));
    }

    textureStore(dst_tex, p, vec4<f32>(rgb, c0.a));
}
