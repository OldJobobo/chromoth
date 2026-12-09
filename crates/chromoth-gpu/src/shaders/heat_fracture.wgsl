struct HeatFractureParams {
    width: u32,
    height: u32,
    mode: u32,
    seed: u32,
    amt: f32,
    sc: f32,
    s: f32,
    phase: f32,
    imp_x: f32,
    imp_y: f32,
    glass_lx: f32,
    glass_ly: f32,
    g_seeds: array<vec4<f32>, 22>,
    ray_data: array<vec4<f32>, 7>,
    k_seeds: array<vec4<f32>, 4>,
}

@group(0) @binding(0) var<uniform> params: HeatFractureParams;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var dst_tex: texture_storage_2d<rgba16float, write>;

fn eval_plume(qx: f32, qy: f32, sc: f32, phase: f32, seed: u32) -> f32 {
    let ox = 0.55 * cos(phase);
    let oy = 0.55 * sin(phase);
    let drift_x = (fbm_2d(qx * (1.5 / sc) + ox, qy * (0.85 / sc) + oy, seed) - 0.5) * 0.55;
    let n_lo = fbm_2d((qx + drift_x) * (2.3 / sc) - oy * 0.5, qy * (1.05 / sc) + ox * 0.8, seed + 11u);
    let n_mid = fbm_2d((qx + drift_x * 0.6) * (3.8 / sc) + ox * 0.7, qy * (1.75 / sc) - oy * 0.7, seed + 23u);
    let swell = 0.5 + 0.5 * sin(qy * (4.2 / sc) + phase + n_lo * 2.6);
    return n_lo * 0.54 + n_mid * 0.30 + swell * 0.16;
}

fn get_gseed(idx: u32) -> vec2<f32> {
    let v = params.g_seeds[idx >> 1u];
    return select(v.xy, v.zw, (idx & 1u) != 0u);
}

fn get_kseed(idx: u32) -> vec2<f32> {
    let v = params.k_seeds[idx >> 1u];
    return select(v.xy, v.zw, (idx & 1u) != 0u);
}

@compute @workgroup_size(16, 16, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= params.width || gid.y >= params.height) {
        return;
    }
    let p = vec2<i32>(gid.xy);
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
    let xf = f32(gid.x);
    let yf = f32(gid.y);
    let px = (2.0 * xf - wf) / min_d;
    let py = (2.0 * yf - hf) / min_d;
    let amt = params.amt;
    let sc = params.sc;
    let s = params.s;
    let seed = params.seed;

    if (params.mode == 0u) {
        let eps = 0.035;
        let t0 = eval_plume(px, py, sc, params.phase, seed);
        let gx = (eval_plume(px + eps, py, sc, params.phase, seed) - t0) / eps;
        let gy = (eval_plume(px, py + eps, sc, params.phase, seed) - t0) / eps;
        let plume_col = sstep(0.26, 0.74, t0);
        let vertical_lift = 0.45 + 0.55 * sstep(-1.05, 0.55, py);
        let env = (0.35 + 0.65 * plume_col) * vertical_lift;
        let disp = amt * env * 3.2 * s;
        let dx = clamp(-gx * disp, -10.0 * s, 10.0 * s);
        let dy = clamp(-gy * disp * 0.55, -6.0 * s, 6.0 * s);
        let sr = sample_rgba_bilinear(src_tex, xf + dx * 1.07, yf + dy * 1.07, w, h).r;
        let sg = sample_rgba_bilinear(src_tex, xf + dx, yf + dy, w, h).g;
        let sb = sample_rgba_bilinear(src_tex, xf + dx * 0.93, yf + dy * 0.93, w, h).b;
        let knife = clamp((gx * 0.85 - gy * 0.35) * amt * env * 0.045, -0.07, 0.085);
        let rgb = clamp(vec3<f32>(sr + knife * 1.06, sg + knife, sb + knife * 0.92), vec3<f32>(0.0), vec3<f32>(1.0));
        textureStore(dst_tex, p, vec4<f32>(rgb, c0.a));
        return;
    }

    if (params.mode == 1u) {
        let rx = (px - params.imp_x) / sc;
        let ry = (py - params.imp_y) / sc;
        let r = sqrt(rx * rx + ry * ry);
        let max_r = 0.72 + 1.18 * amt;

        let jag_x = (value_noise_2d(rx * 18.0, ry * 18.0, seed + 13u) - 0.5) * 0.011;
        let jag_y = (value_noise_2d(rx * 18.0 + 9.3, ry * 18.0 + 4.1, seed + 19u) - 0.5) * 0.011;
        let wx = rx + jag_x;
        let wy = ry + jag_y;

        var best_d2 = 1e9;
        var best_id = 0u;
        for (var idx = 0u; idx < 44u; idx = idx + 1u) {
            let gs = get_gseed(idx);
            let dx = wx - gs.x;
            let dy = wy - gs.y;
            let d2 = dx * dx + dy * dy;
            if (d2 < best_d2) {
                best_d2 = d2;
                best_id = idx;
            }
        }
        let s1 = get_gseed(best_id);
        let r1 = s1 - vec2<f32>(wx, wy);

        var bisector_d = 1e9;
        var edge_n = vec2<f32>(0.0, 1.0);
        for (var idx = 0u; idx < 44u; idx = idx + 1u) {
            if (idx == best_id) { continue; }
            let gs = get_gseed(idx);
            let e = gs - s1;
            let elen = max(length(e), 1e-5);
            let n = e / elen;
            let m = 0.5 * (r1 + (gs - vec2<f32>(wx, wy)));
            let d = abs(dot(m, n));
            if (d < bisector_d) {
                bisector_d = d;
                edge_n = n;
            }
        }

        var ray_d = 1e9;
        var ray_n = edge_n;
        for (var k = 0u; k < 7u; k = k + 1u) {
            let rd = params.ray_data[k];
            let sa = rd.x;
            let ca = rd.y;
            let along = rx * ca + ry * sa;
            let rlen = rd.z * (0.65 + 0.55 * amt);
            if (along > -0.01 && along < rlen) {
                let kink = (value_noise_2d(along * 8.5, f32(k) * 5.7, seed + 101u) - 0.5) * (0.022 + 0.038 * along);
                let perp = (-rx * sa + ry * ca) + kink;
                let t_r = along / rlen;
                let d = abs(perp) + (t_r * t_r) * (t_r * t_r) * 0.004;
                if (d < ray_d) {
                    ray_d = d;
                    ray_n = vec2<f32>(-sa, ca);
                }
            }
        }

        let core_zone = 1.0 - sstep(0.02, 0.11 * (0.6 + 0.4 * amt), r);
        var crack_d = bisector_d;
        var cn = edge_n;
        if (ray_d < crack_d) {
            crack_d = ray_d;
            cn = ray_n;
        }
        if (core_zone > 0.05) {
            let fx = rx * 38.0 + jag_x * 24.0;
            let fy = ry * 38.0 + jag_y * 24.0;
            let ix = i32(floor(fx));
            let iy = i32(floor(fy));
            var d1 = 9.0;
            var d2 = 9.0;
            for (var oy = -1; oy <= 1; oy = oy + 1) {
                for (var ox = -1; ox <= 1; ox = ox + 1) {
                    let cx = ix + ox;
                    let cy = iy + oy;
                    let pxc = f32(cx) + 0.12 + 0.76 * hash_2i(cx, cy, seed + 131u) - fx;
                    let pyc = f32(cy) + 0.12 + 0.76 * hash_2i(cx + 19, cy + 7, seed + 137u) - fy;
                    let dd = sqrt(pxc * pxc + pyc * pyc);
                    if (dd < d1) {
                        d2 = d1;
                        d1 = dd;
                    } else if (dd < d2) {
                        d2 = dd;
                    }
                }
            }
            let micro_d = (d2 - d1) / 38.0 / max(core_zone, 0.35);
            if (micro_d < crack_d) {
                crack_d = micro_d;
            }
        }

        let extent = 1.0 - sstep(max_r * 0.78, max_r, r);
        let shard_dist_falloff = 1.0 - sstep(0.10, max_r, r);
        let sid = i32(best_id);
        let tilt_x = (hash_2i(sid, 41, seed + 53u) - 0.5) * 2.0;
        let tilt_y = (hash_2i(sid + 17, 59, seed + 61u) - 0.5) * 2.0;
        let shift = amt * (0.28 + 0.72 * shard_dist_falloff) * extent * 11.5 * s;
        let sx_off = tilt_x * shift;
        let sy_off = tilt_y * shift;
        let refr_r = sample_rgba_bilinear(src_tex, xf + sx_off * 1.14, yf + sy_off * 1.14, w, h).r;
        let refr_g = sample_rgba_bilinear(src_tex, xf + sx_off, yf + sy_off, w, h).g;
        let refr_b = sample_rgba_bilinear(src_tex, xf + sx_off * 0.86, yf + sy_off * 0.86, w, h).b;

        let facet_dot = tilt_x * params.glass_lx + tilt_y * params.glass_ly;
        let facet_sheen = clamp(facet_dot * 0.055 * (0.35 + 0.65 * shard_dist_falloff) * amt * extent, -0.045, 0.075);
        let crack_w = 0.0014 + 0.0010 * amt;
        let dark_seam = exp(-crack_d / crack_w) * extent;
        let edge_lit = abs(cn.x * params.glass_lx + cn.y * params.glass_ly);
        let lit_side = pow((cn.x * params.glass_lx + cn.y * params.glass_ly) * 0.5 + 0.5, 2.2);
        let bevel_glint = exp(-abs(crack_d - crack_w * 0.85) / (crack_w * 0.95)) * (0.14 + 0.86 * lit_side * (0.4 + 0.6 * edge_lit)) * extent;
        let chip_env = (1.0 - sstep(0.012, 0.055 * (0.55 + 0.45 * amt), r)) * amt;
        let chip_facets = (0.35 + 0.65 * exp(-crack_d / 0.003)) * chip_env;
        let shadow = 1.0 - dark_seam * 0.62 * amt;
        let spec = (bevel_glint * 0.82 + chip_facets * 0.58) * amt;

        let rgb = clamp(vec3<f32>(
            refr_r * shadow + facet_sheen + spec * 0.90,
            refr_g * shadow + facet_sheen * 1.03 + spec * 0.95,
            refr_b * shadow + facet_sheen * 1.08 + spec * 1.00
        ), vec3<f32>(0.0), vec3<f32>(1.0));
        textureStore(dst_tex, p, vec4<f32>(rgb, c0.a));
        return;
    }

    let qx = px / sc;
    let qy = py / sc;
    let w1x = (sin(qy * 3.8 + 0.65) + 0.45 * cos(qx * 5.2 - 0.9)) * 0.052;
    let w1y = (cos(qx * 4.1 - 0.45) + 0.45 * sin(qy * 4.9 + 1.1)) * 0.052;
    let w2x = (value_noise_2d(qx * 6.8 + 3.1, qy * 6.8 + 7.4, seed) - 0.5) * 0.054;
    let w2y = (value_noise_2d(qx * 6.8 + 17.8, qy * 6.8 + 2.3, seed + 7u) - 0.5) * 0.054;
    let wx = qx + w1x + w2x;
    let wy = qy + w1y + w2y;

    var best_d2 = 1e9;
    var best_id = 0u;
    for (var idx = 0u; idx < 7u; idx = idx + 1u) {
        let ks = get_kseed(idx);
        let d2 = dot(vec2<f32>(wx, wy) - ks, vec2<f32>(wx, wy) - ks);
        if (d2 < best_d2) {
            best_d2 = d2;
            best_id = idx;
        }
    }
    let s1 = get_kseed(best_id);
    let r1 = s1 - vec2<f32>(wx, wy);

    var bisector_d = 1e9;
    var edge_n = vec2<f32>(0.0, 1.0);
    for (var idx = 0u; idx < 7u; idx = idx + 1u) {
        if (idx == best_id) { continue; }
        let ks = get_kseed(idx);
        let r2 = ks - vec2<f32>(wx, wy);
        let diff = r2 - r1;
        let len = max(length(diff), 1e-5);
        let n = diff / len;
        let mid = 0.5 * (r1 + r2);
        let d_bis = abs(dot(mid, n));
        if (d_bis < bisector_d) {
            bisector_d = d_bis;
            edge_n = n;
        }
    }

    let width_mod = 0.72 + 0.56 * value_noise_2d(qx * 14.0, qy * 14.0, seed + 61u);
    let seam_w = (0.0042 + 0.0092 * amt) * width_mod;
    let sx_off = (hash_2i(i32(best_id), 31, seed) - 0.5) * amt * 4.0 * s;
    let sy_off = (hash_2i(i32(best_id), 47, seed) - 0.5) * amt * 4.0 * s;
    let base = sample_rgba_bilinear(src_tex, xf + sx_off, yf + sy_off, w, h).rgb;
    let lip = exp(-abs(bisector_d - seam_w * 1.15) / max(seam_w * 0.38, 1e-4));
    let gold_mask = 1.0 - sstep(seam_w * 0.78, seam_w * 1.06, bisector_d);
    var rgb = base * (1.0 - 0.72 * lip * amt);
    if (gold_mask > 1e-3) {
        let light_dot = clamp(edge_n.x * -0.62 + edge_n.y * -0.78, -1.0, 1.0);
        let u_fillet = clamp(bisector_d / max(seam_w, 1e-4), 0.0, 1.0);
        let dome_n = sqrt(max(1.0 - u_fillet * u_fillet, 0.0));
        let side_spec = safe_pow(max(light_dot * 0.55 + 0.45, 0.0) * dome_n, 2.4);
        let brush = fbm_2d(qx * 36.0, qy * 36.0, seed + 89u);
        let base_gold = 0.52 + 0.34 * dome_n + 0.22 * (brush - 0.45);
        let glint = side_spec * 0.68;
        let gold_c = clamp(vec3<f32>(0.86 * base_gold + glint, 0.64 * base_gold + 0.86 * glint, 0.16 * base_gold + 0.42 * glint), vec3<f32>(0.0), vec3<f32>(1.0));
        rgb = mix(rgb, gold_c, gold_mask);
    }
    textureStore(dst_tex, p, vec4<f32>(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), c0.a));
}
