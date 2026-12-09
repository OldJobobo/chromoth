struct SurfacePackParams {
    width: u32,
    height: u32,
    op: u32,
    seed: u32,
    step_px: u32,
    has_color: u32,
    _p0: u32,
    _p1: u32,
    f0: f32,
    f1: f32,
    f2: f32,
    f3: f32,
    f4: f32,
    f5: f32,
    f6: f32,
    f7: f32,
    c_r: f32,
    c_g: f32,
    c_b: f32,
    _c_pad: f32,
}

@group(0) @binding(0) var<uniform> u: SurfacePackParams;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var dst_tex: texture_storage_2d<rgba16float, write>;

fn caustic_voronoi(x: f32, y: f32, phase: f32, seed: u32) -> f32 {
    let kx = i32(floor(x));
    let ky = i32(floor(y));
    var f1 = 9.0;
    var f2 = 9.0;
    for (var dy = -1; dy <= 1; dy = dy + 1) {
        for (var dx = -1; dx <= 1; dx = dx + 1) {
            let ix = kx + dx;
            let iy = ky + dy;
            let h1 = hash_2i(ix, iy, seed);
            let h2 = hash_2i(ix + 19, iy + 37, seed + 11u);
            let ang = h1 * TAU + phase;
            let ox = 0.5 + 0.34 * cos(ang);
            let oy = 0.5 + 0.34 * sin(ang + h2 * 2.1);
            let vx = f32(ix) + ox - x;
            let vy = f32(iy) + oy - y;
            let d = sqrt(vx * vx + vy * vy);
            if (d < f1) {
                f2 = f1;
                f1 = d;
            } else if (d < f2) {
                f2 = d;
            }
        }
    }
    return max(f2 - f1, 0.0);
}

fn liquid_h(qx: f32, qy: f32, sc: f32, phase: f32, seed: u32) -> f32 {
    let uu = qx * (2.8 * sc);
    let vv = qy * (2.8 * sc);
    let w1 = fbm_2d(uu + cos(phase) * 0.55, vv + sin(phase) * 0.55, seed);
    let w2 = fbm_2d(uu - sin(phase) * 0.55 + 3.4, vv + cos(phase) * 0.55 - 2.1, seed + 23u);
    let wave = sin(uu * 1.9 + w1 * 4.2 + phase) * 0.5 + cos(vv * 2.1 - w2 * 3.8 - phase) * 0.5;
    return 0.55 * w1 + 0.30 * w2 + 0.25 * wave;
}

fn crumple_h(x: f32, y: f32, seed: u32) -> vec2<f32> {
    let kx = i32(floor(x));
    let ky = i32(floor(y));
    var f1 = 9.0;
    var f2 = 9.0;
    for (var dy = -1; dy <= 1; dy = dy + 1) {
        for (var dx = -1; dx <= 1; dx = dx + 1) {
            let ix = kx + dx;
            let iy = ky + dy;
            let rx = hash_2i(ix, iy, seed);
            let ry = hash_2i(ix + 31, iy + 13, seed + 7u);
            let vx = f32(ix) + 0.12 + 0.76 * rx - x;
            let vy = f32(iy) + 0.12 + 0.76 * ry - y;
            let d = sqrt(vx * vx + vy * vy);
            if (d < f1) {
                f2 = f1;
                f1 = d;
            } else if (d < f2) {
                f2 = d;
            }
        }
    }
    let ridge = max(f2 - f1, 0.0);
    let h_val = f1 * 0.68 + 0.18 * value_noise_2d(x * 3.5, y * 3.5, seed + 41u);
    return vec2<f32>(h_val, ridge);
}

fn eval_topo_elev(xi: i32, yi: i32, wf: f32, hf: f32, min_d: f32, warp: f32, phase: f32) -> f32 {
    let lum = lum709(textureLoad(src_tex, vec2<i32>(xi, yi), 0).rgb);
    if (warp > 1e-4) {
        let px = (2.0 * f32(xi) - wf) / min_d;
        let py = (2.0 * f32(yi) - hf) / min_d;
        let n = fbm_2d(px * 2.4 + cos(phase) * 0.35, py * 2.4 + sin(phase) * 0.35, 311u);
        return clamp(lum * (1.0 - warp * 0.55) + n * (warp * 0.65), 0.0, 1.0);
    }
    return lum;
}

fn bayer4_val(x: u32, y: u32) -> f32 {
    var acc = 0u;
    for (var b = 0u; b < 2u; b = b + 1u) {
        let bx = (x >> b) & 1u;
        let by = (y >> b) & 1u;
        let q = ((bx ^ by) << 1u) | by;
        acc = (acc << 2u) | q;
    }
    return ((f32(acc) + 0.5) / 16.0) - 0.5;
}

@compute @workgroup_size(16, 16, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= u.width || gid.y >= u.height) {
        return;
    }
    let w = i32(u.width);
    let h = i32(u.height);
    let wf = max(f32(u.width), 1.0);
    let hf = max(f32(u.height), 1.0);
    let min_d = min(wf, hf);
    let p = vec2<i32>(gid.xy);
    let c0 = textureLoad(src_tex, p, 0);
    if (c0.a <= 1e-4) {
        textureStore(dst_tex, p, c0);
        return;
    }
    let xf = f32(gid.x);
    let yf = f32(gid.y);
    let px = (2.0 * xf - wf) / min_d;
    let py = (2.0 * yf - hf) / min_d;

    if (u.op == 0u) {
        let uu = px * (3.6 * u.f1);
        let vv = py * (3.6 * u.f1);
        let w1 = caustic_voronoi(uu, vv, u.f3, u.seed);
        let w2 = caustic_voronoi(uu * 1.42 + 2.3, vv * 1.42 - 1.7, -u.f3, u.seed + 53u);
        let web_r = clamp(exp(-w1 * 7.5) * 0.65 + exp(-w2 * 8.2) * 0.55, 0.0, 1.5);
        let web_g = clamp(exp(-caustic_voronoi(uu + 0.04 * u.f2, vv, u.f3, u.seed) * 7.5) * 0.65 + exp(-w2 * 8.2) * 0.55, 0.0, 1.5);
        let web_b = clamp(exp(-caustic_voronoi(uu - 0.05 * u.f2, vv + 0.03 * u.f2, u.f3, u.seed) * 7.5) * 0.65 + exp(-w2 * 8.2) * 0.55, 0.0, 1.5);
        let dx = (fbm_2d(uu * 0.65 + cos(u.f3) * 0.4, vv * 0.65 + sin(u.f3) * 0.4, u.seed + 7u) - 0.5) * u.f4;
        let dy = (fbm_2d(uu * 0.65 - sin(u.f3) * 0.4 + 4.1, vv * 0.65 + cos(u.f3) * 0.4, u.seed + 19u) - 0.5) * u.f4;
        let s_r = sample_rgba_bilinear(src_tex, xf + dx * (1.0 + 0.28 * u.f2), yf + dy, w, h).r;
        let s_g = sample_rgba_bilinear(src_tex, xf + dx, yf + dy, w, h).g;
        let s_b = sample_rgba_bilinear(src_tex, xf + dx * (1.0 - 0.28 * u.f2), yf + dy, w, h).b;
        let env = 0.28 + 0.72 * lum709(vec3<f32>(s_r, s_g, s_b));
        let out_rgb = clamp(vec3<f32>(
            s_r + web_r * 0.52 * u.f0 * env,
            s_g + web_g * 0.64 * u.f0 * env,
            s_b + web_b * 0.76 * u.f0 * env
        ), vec3<f32>(0.0), vec3<f32>(1.0));
        textureStore(dst_tex, p, vec4<f32>(out_rgb, c0.a));
        return;
    }

    if (u.op == 1u) {
        let eps = 0.008;
        let h0 = liquid_h(px, py, u.f1, u.f3, u.seed);
        let hx = liquid_h(px + eps, py, u.f1, u.f3, u.seed);
        let hy = liquid_h(px, py + eps, u.f1, u.f3, u.seed);
        let gx = (hx - h0) / eps;
        let gy = (hy - h0) / eps;
        let inv_n = 1.0 / sqrt(gx * gx + gy * gy + 1.0);
        let nx = -gx * inv_n;
        let ny = -gy * inv_n;
        let nz = inv_n;
        let refr = sample_rgba_bilinear(src_tex, xf + nx * u.f4, yf + ny * u.f4, w, h).rgb;
        let base_lum = lum709(refr);
        let env_y = clamp(ny * 0.72 + nx * 0.35 + base_lum * 0.55, -1.0, 1.0);
        let band = safe_pow(0.5 + 0.5 * cos(env_y * 7.5 + h0 * 3.0), 1.8);
        let rim = safe_pow(clamp(1.0 - nz, 0.0, 1.0), 2.2);
        let spec_hi = safe_pow(nx * -0.45 + ny * -0.55 + nz * 0.70, 12.0) * u.f2;
        let metal = clamp(0.14 + 0.78 * band + 0.42 * rim * u.f2 + spec_hi, 0.0, 1.35);
        let tint_v = vec3<f32>(u.c_r, u.c_g, u.c_b);
        let chr = clamp(refr * 0.38 + tint_v * (metal * 0.78) + vec3<f32>(0.14, 0.10, 0.18) * rim, vec3<f32>(0.0), vec3<f32>(1.0));
        textureStore(dst_tex, p, vec4<f32>(mix(c0.rgb, chr, u.f0), c0.a));
        return;
    }

    if (u.op == 2u) {
        let st = i32(max(u.step_px, 1u));
        let xm = max(p.x - st, 0);
        let xp = min(p.x + st, w - 1);
        let ym = max(p.y - st, 0);
        let yp = min(p.y + st, h - 1);
        let e0 = eval_topo_elev(p.x, p.y, wf, hf, min_d, u.f2, u.f3) * u.f0 + (u.f3 / TAU);
        let ex = eval_topo_elev(xp, p.y, wf, hf, min_d, u.f2, u.f3) * u.f0 + (u.f3 / TAU);
        let ey = eval_topo_elev(p.x, yp, wf, hf, min_d, u.f2, u.f3) * u.f0 + (u.f3 / TAU);
        let emx = eval_topo_elev(xm, p.y, wf, hf, min_d, u.f2, u.f3) * u.f0 + (u.f3 / TAU);
        let emy = eval_topo_elev(p.x, ym, wf, hf, min_d, u.f2, u.f3) * u.f0 + (u.f3 / TAU);
        let dx_e = (ex - emx) * 0.5;
        let dy_e = (ey - emy) * 0.5;
        let grad = max(sqrt(dx_e * dx_e + dy_e * dy_e), 0.015);
        let dist_to_line = abs(rem_euclid_f32(e0, 1.0) - 0.5);
        let aa_dist = dist_to_line / (grad * 1.15 + 0.08);
        let stroke = 1.0 - sstep(u.f1 * 0.5, u.f1 * 1.45, aa_dist);
        var line_col = vec3<f32>(u.c_r, u.c_g, u.c_b);
        if (u.has_color == 0u) {
            let lum = lum709(c0.rgb);
            line_col = select(vec3<f32>(0.94, 0.96, 0.92), vec3<f32>(0.06, 0.07, 0.09), lum > 0.5);
        }
        textureStore(dst_tex, p, vec4<f32>(mix(c0.rgb, line_col, stroke * u.f4), c0.a));
        return;
    }

    if (u.op == 3u) {
        let uu = px * (2.2 * u.f1);
        let vv = py * (2.2 * u.f1);
        let qx = fbm_2d(uu + u.f3, vv + u.f4, u.seed);
        let qy = fbm_2d(uu - u.f4 + 5.2, vv + u.f3 + 1.3, u.seed + 17u);
        let amp = 1.2 + 2.4 * u.f2;
        let rx = fbm_2d(uu + amp * qx + 1.7, vv + amp * qy + 9.2, u.seed + 37u);
        let ry = fbm_2d(uu + amp * qx + 8.3, vv + amp * qy + 2.8, u.seed + 59u);
        let f = fbm_2d(uu + 1.8 * rx, vv + 1.8 * ry, u.seed + 83u);
        let plume = sstep(0.24, 0.82, f) * u.f0;
        let sc_v = vec3<f32>(u.c_r * (0.68 + 0.36 * rx), u.c_g * (0.68 + 0.36 * f), u.c_b * (0.72 + 0.34 * ry));
        let out_rgb = clamp(c0.rgb * (1.0 - plume * 0.65) + sc_v * plume, vec3<f32>(0.0), vec3<f32>(1.0));
        textureStore(dst_tex, p, vec4<f32>(out_rgb, c0.a));
        return;
    }

    if (u.op == 4u) {
        let uu = px * (3.2 * u.f1);
        let vv = py * (3.2 * u.f1);
        let eps = 0.025;
        let hr0 = crumple_h(uu, vv, u.seed);
        let hrx = crumple_h(uu + eps, vv, u.seed);
        let hry = crumple_h(uu, vv + eps, u.seed);
        let gx = (hrx.x - hr0.x) / eps;
        let gy = (hry.x - hr0.x) / eps;
        let inv_n = 1.0 / sqrt(gx * gx + gy * gy + 1.0);
        let nx = -gx * inv_n;
        let ny = -gy * inv_n;
        let nz = inv_n;
        let smp = sample_rgba_bilinear(src_tex, xf + nx * u.f6, yf + ny * u.f6, w, h).rgb;
        let ndl = clamp(nx * u.f2 + ny * u.f3 + nz * u.f4, 0.0, 1.0);
        let shade = 1.0 - u.f0 * 0.48 + u.f0 * 0.72 * ndl;
        let crease_hi = exp(-hr0.y * 22.0) * (0.14 + 0.34 * u.f5) * u.f0;
        let out_rgb = clamp(smp * shade + vec3<f32>(crease_hi * 0.98, crease_hi * 0.96, crease_hi * 0.92), vec3<f32>(0.0), vec3<f32>(1.0));
        textureStore(dst_tex, p, vec4<f32>(out_rgb, c0.a));
        return;
    }

    let d_off = (bayer4_val(gid.x, gid.y) * u.f1) / u.f0;
    var q = round(clamp(c0.rgb + vec3<f32>(d_off), vec3<f32>(0.0), vec3<f32>(1.0)) * u.f0) / u.f0;
    if (u.f2 > 1e-4) {
        let xp = min(p.x + 1, w - 1);
        let yp = min(p.y + 1, h - 1);
        let l0 = round(lum709(c0.rgb) * u.f0);
        let lx = round(lum709(textureLoad(src_tex, vec2<i32>(xp, p.y), 0).rgb) * u.f0);
        let ly = round(lum709(textureLoad(src_tex, vec2<i32>(p.x, yp), 0).rgb) * u.f0);
        if (abs(l0 - lx) > 0.5 || abs(l0 - ly) > 0.5) {
            q *= (1.0 - u.f2 * 0.62);
        }
    }
    textureStore(dst_tex, p, vec4<f32>(mix(c0.rgb, q, u.f3), c0.a));
}
