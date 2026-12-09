struct PrintWearParams {
    width: u32,
    height: u32,
    mode: u32,
    seed: u32,
    amt: f32,
    sc: f32,
    warm: f32,
    ws_ox: f32,
    ws_oy: f32,
    fp1_x: f32,
    fp1_y: f32,
    fp1_s: f32,
    fp1_c: f32,
    fp2_x: f32,
    fp2_y: f32,
    fp2_s: f32,
    fp2_c: f32,
    _p0: f32,
    _p1: f32,
    _p2: f32,
    rings: array<vec4<f32>, 11>,
    ring_w: array<vec4<f32>, 3>,
}

@group(0) @binding(0) var<uniform> u: PrintWearParams;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var dst_tex: texture_storage_2d<rgba16float, write>;

fn eval_water_ring(qx: f32, qy: f32, key: f32, seed: u32, aa: f32) -> f32 {
    let r = sqrt(qx * qx + qy * qy);
    if (r > 1.22) {
        return 0.0;
    }
    let a = atan2(qy, qx + 1e-5);
    let coarse = fbm_2d(qx * 4.0 + key, qy * 4.0 + key * 0.7, seed);
    let fine = value_noise_2d(qx * 64.0 + key, qy * 64.0 + key, seed + 19u);
    let d = r - 1.0 + 0.12 * (coarse - 0.5) + 0.020 * cos(3.0 * a + key);
    let settled = 0.5 + 0.5 * cos(a - 2.17 + key);
    let width_v = 0.020 + 0.058 * settled;
    let border = gauss(d / (width_v + aa * 0.5)) * (0.40 + 0.55 * settled);
    var terrace = 0.0;
    for (var i = 1; i <= 3; i = i + 1) {
        let k = f32(i);
        let dist = d + k * (0.048 + 0.012 * sin(a * 2.0 + key)) + 0.019 * (coarse - 0.5) * k;
        let patch_v = sstep(0.34 + 0.035 * k, 0.65, coarse + 0.12 * sin(a + 2.0 * k));
        terrace += gauss(dist / (0.008 + 0.45 * aa)) * patch_v * 0.35;
    }
    let inner = 1.0 - sstep(-0.045, 0.0, d);
    let crystals = sstep(
        0.55,
        0.85,
        value_noise_2d(qx * 42.0 + key, qy * 42.0 - key, seed + 37u) + 0.18 * (coarse - 0.5)
    ) * sstep(0.20, 0.72, fine) * (0.34 + 0.66 * coarse);
    let rafts = crystals * inner * (0.14 + 0.41 * gauss((r - 0.83) / 0.22)) * (0.5 + 0.5 * fine);
    return clamp((border + terrace) * (0.65 + 0.36 * fine) + rafts + 0.06 * inner, 0.0, 1.0);
}

fn char_cells(px: f32, py: f32, seed: u32) -> vec2<f32> {
    let kx = i32(floor(px));
    let ky = i32(floor(py));
    var first = 9.0;
    var second = 9.0;
    var cell_seed = 0.0;
    for (var dy = -1; dy <= 1; dy = dy + 1) {
        for (var dx = -1; dx <= 1; dx = dx + 1) {
            let ix = kx + dx;
            let iy = ky + dy;
            let rx = hash_2i(ix, iy, seed);
            let ry = hash_2i(ix + 52, iy + 17, seed + 31u);
            let vx = f32(ix) + 0.16 + 0.68 * rx - px;
            let vy = f32(iy) + 0.16 + 0.68 * ry - py;
            let d = vx * vx + vy * vy;
            if (d < first) {
                second = first;
                first = d;
                cell_seed = hash_2i(ix + 4, iy + 9, seed + 73u);
            } else if (d < second) {
                second = d;
            }
        }
    }
    return vec2<f32>(max(sqrt(second) - sqrt(first), 0.0), cell_seed);
}

struct CharSurf {
    height: f32,
    gap: f32,
    cseed: f32,
    ash_n: f32,
    grit: f32,
}

fn eval_char_surface(qx: f32, qy: f32, sc: f32, seed: u32) -> CharSurf {
    let fib = fbm_2d(qx * (4.5 / sc), qy * (26.0 / sc), seed + 11u);
    let ash_n = fbm_2d(qx * (7.2 / sc), qy * (7.2 / sc), seed + 29u);
    let grit = fbm_2d(qx * (48.0 / sc), qy * (48.0 / sc), seed + 43u);
    let cc = char_cells(qx * (8.5 / sc) + 0.42 * fib, qy * (13.5 / sc) + 0.42 * ash_n, seed + 61u);
    let edge_lift = sstep(0.012, 0.22, cc.x);
    let height = 0.024 * edge_lift + 0.011 * grit + 0.005 * (cc.y - 0.5) + 0.004 * fib;
    return CharSurf(height, cc.x, cc.y, ash_n, grit);
}

fn dislocation(qx: f32, qy: f32, sx: f32, sy: f32, ex: f32, ey: f32) -> f32 {
    let ax = qx - sx;
    let ay = qy - sy;
    let bx = qx - ex;
    let by = qy - ey;
    return atan2(ay * bx - ax * by, ax * bx + ay * by + 1e-6);
}

fn eval_fp(fx: f32, fy: f32, exposure: f32, seed: u32) -> vec2<f32> {
    let pad_x = fx * (1.0 + 0.11 * fy);
    let boundary = sqrt((pad_x * 1.02) * (pad_x * 1.02) + (fy * 0.84) * (fy * 0.84));
    if (boundary > 1.25) {
        return vec2<f32>(0.0, 0.0);
    }
    let pressure = 1.0 - sstep(0.64, 1.04, boundary + 0.105 * (fbm_2d(fx * 9.0, fy * 9.0, seed) - 0.5));
    if (pressure <= 1e-4) {
        return vec2<f32>(0.0, 0.0);
    }
    var vx = fx + 0.14;
    let vy = fy - 0.16;
    let min_vy = min(vy, 0.0);
    vx += 0.12 * vy - 0.70 * min_vy * min_vy + 0.128 * sin(2.8 * vy);
    let ly_v = max(vy, 0.0) + 0.13 * min_vy;
    let loop_r = sqrt(vx * vx + ly_v * ly_v);
    let field = loop_r + 0.07 * min_vy * min_vy + 0.046 * sin(3.2 * vy) * vx;
    var phase = field * 112.0 + 0.66 * sin(7.0 * vy)
        + 0.75 * fbm_2d(fx * 18.0, fy * 18.0, seed + 7u)
        + 0.42 * sin(11.0 * fx + 6.0 * fy);
    phase += dislocation(fx, fy, -0.43, 0.14, -0.48, 0.32);
    phase += dislocation(fx, fy, 0.34, -0.18, 0.41, -0.33);
    phase += dislocation(fx, fy, -0.02, 0.51, 0.16, 0.57);
    let ridge = sstep(-0.24, 0.52, cos(phase));
    let pores = value_noise_2d(fx * 110.0 + 2.4 * sin(17.0 * fy), fy * 124.0, seed + 23u);
    let breaks = sstep(0.68, 0.84, pores);
    let transfer = sstep(0.12, 0.66, fbm_2d(fx * 13.0, fy * 13.0, seed + 41u) + 0.12 * value_noise_2d(fx * 72.0, fy * 72.0, seed + 59u));
    let oil = pressure * transfer * ridge * (1.0 - 0.80 * breaks);
    let drag = pressure * 0.085 * sstep(0.31, 0.68, value_noise_2d(fx * 45.0, fy * 4.5, seed + 79u));
    let lamp = gauss((fx - 0.42 * fy + 0.20) / 0.54);
    return vec2<f32>(exposure * (oil * (0.72 + 0.22 * lamp) + drag), lamp);
}

fn ring_weight(idx: i32) -> f32 {
    let v = u.ring_w[idx / 4];
    let lane = idx % 4;
    if (lane == 0) { return v.x; }
    if (lane == 1) { return v.y; }
    if (lane == 2) { return v.z; }
    return v.w;
}

@compute @workgroup_size(16, 16, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= u.width || gid.y >= u.height) {
        return;
    }
    let p = vec2<i32>(gid.xy);
    let c0 = textureLoad(src_tex, p, 0);
    if (c0.a <= 1e-4) {
        textureStore(dst_tex, p, c0);
        return;
    }
    let wf = max(f32(u.width), 1.0);
    let hf = max(f32(u.height), 1.0);
    let min_d = min(wf, hf);
    let pixel = 2.0 / max(min_d, 1.0);
    let px = (2.0 * f32(gid.x) - wf) / min_d;
    let py = (2.0 * f32(gid.y) - hf) / min_d;
    var col = c0.rgb;

    if (u.mode == 0u) {
        let qx_raw = (px - u.ws_ox) / u.sc;
        let qy_raw = (py - u.ws_oy) / u.sc;
        let qx = qx_raw - 0.073 * sin(4.0 * qy_raw) - 0.092 * qy_raw;
        let qy = qy_raw;
        let extent = 0.42 + 0.78 * u.amt;
        let mottling = fbm_2d(px * (6.2 / u.sc), py * (6.2 / u.sc), u.seed);
        let stone_grain = fbm_2d(px * (34.0 / u.sc), py * (34.0 / u.sc), u.seed + 17u);
        let b_x = (qx - 0.06) * 1.02;
        let b_y = (qy + 0.26) * 1.18;
        let basin = sqrt(b_x * b_x + b_y * b_y) - 0.46 * extent;
        let c_x = (qx + 0.10) * 2.5;
        let c_y = (qy + 0.45) * 1.04;
        let channel = sqrt(c_x * c_x + c_y * c_y) - 0.44 * extent;
        let s_x = (qx - 0.28) * 1.52;
        let s_y = (qy + 0.23) * 1.24;
        let side = sqrt(s_x * s_x + s_y * s_y) - 0.30 * extent;
        let edge = min(min(basin, channel), side) + 0.135 * (mottling - 0.48) + 0.015 * (stone_grain - 0.5);
        let inner = edge + 0.115 + 0.042 * sin(5.0 * px + 2.8 * py);
        let recent = edge + 0.23 + 0.08 * px + 0.07 * sin(6.0 * py);
        let ochre = vec3<f32>(0.64 + 0.14 * u.warm, 0.50 + 0.04 * u.warm, 0.36 - 0.12 * u.warm);
        let body_mask = (1.0 - sstep(-0.032, 0.038, edge)) * (0.28 + 0.32 * mottling) * u.amt;
        col = col * (1.0 - body_mask * 0.45) + (col * ochre) * (body_mask * 0.55);
        let outer_rim = exp(-abs(edge) * 92.0) * (0.24 + 0.30 * stone_grain) * u.amt;
        let inner_rim = exp(-abs(inner) * 64.0) * (0.22 + 0.34 * mottling) * u.amt;
        let dark_rim = clamp(outer_rim + inner_rim, 0.0, 0.72);
        col *= vec3<f32>(1.0 - dark_rim * (0.55 - 0.12 * u.warm), 1.0 - dark_rim * (0.64 + 0.04 * u.warm), 1.0 - dark_rim * (0.76 + 0.14 * u.warm));
        let salt = exp(-abs(edge + 0.012) * 46.0) * sstep(0.32, 0.72, stone_grain) * u.amt * 0.24;
        col = clamp(col + vec3<f32>(salt * 0.95, salt * 0.92, salt * 0.84), vec3<f32>(0.0), vec3<f32>(1.0));
        let damp = (1.0 - sstep(-0.055, 0.04, recent)) * 0.26 * u.amt;
        col *= vec3<f32>(1.0 - damp * 0.40, 1.0 - damp * 0.44, 1.0 - damp * 0.50);
    } else if (u.mode == 1u) {
        var film = 0.0;
        for (var i = 0; i < 11; i = i + 1) {
            let sp = u.rings[i];
            let sz = max(sp.z, 0.02);
            let dx = (px - sp.x) / sz;
            let dy = (py - sp.y) / max(sp.z * 0.90, 0.02);
            if (dx * dx + dy * dy < 1.52) {
                film = max(film, eval_water_ring(dx, dy, sp.w, u.seed, pixel / sz) * ring_weight(i));
            }
        }
        if (film > 1e-4) {
            let mix_w = clamp(film * (0.35 + 0.65 * u.amt), 0.0, 0.92);
            let n = fbm_2d(px * 42.0, py * 42.0, u.seed + 91u);
            let dep = vec3<f32>(0.76 + 0.18 * n + 0.06 * u.warm, 0.75 + 0.16 * n - 0.02 * u.warm, 0.72 + 0.10 * n - 0.16 * u.warm);
            col = mix(col, dep, mix_w);
        }
    } else if (u.mode == 2u) {
        let front_pos = -1.25 + u.amt * 2.55;
        let warp_coarse = 0.24 * (fbm_2d(px * (2.8 / u.sc), py * (2.8 / u.sc), u.seed) - 0.5);
        let warp_med = 0.085 * (fbm_2d(px * (9.5 / u.sc), py * (9.5 / u.sc), u.seed + 5u) - 0.5);
        let warp_fine = 0.022 * (value_noise_2d(px * (28.0 / u.sc), py * (28.0 / u.sc), u.seed + 9u) - 0.5);
        let f = (px + 0.24 * py + warp_coarse + warp_med + warp_fine) - front_pos;
        let heat_halo = 1.0 - sstep(-0.01, 0.34, f);
        let scorch_noise = 0.72 + 0.28 * fbm_2d(px * (10.0 / u.sc), py * (10.0 / u.sc), u.seed + 13u);
        let scorch_amt = clamp(heat_halo * scorch_noise, 0.0, 1.0);
        let toasted = vec3<f32>(
            col.r * (1.0 - 0.58 * scorch_amt) + 0.09 * scorch_amt * (1.0 - scorch_amt),
            col.g * (1.0 - 0.72 * scorch_amt) + 0.03 * scorch_amt * (1.0 - scorch_amt),
            col.b * (1.0 - 0.85 * scorch_amt)
        );
        let lip_shadow = 1.0 - 0.42 * (1.0 - sstep(0.002, 0.042, max(f, 0.0))) * sstep(-0.008, 0.004, f);
        col = clamp(toasted * lip_shadow, vec3<f32>(0.0), vec3<f32>(1.0));
        if (f < 0.045) {
            let char_mask = 1.0 - sstep(-0.007, 0.007, f);
            let src_luma = clamp(lum709(col), 0.0, 1.0);
            let eps = max(2.0 / max(min_d, 1.0), 0.0012);
            let s0 = eval_char_surface(px, py, u.sc, u.seed);
            let sx = eval_char_surface(px + eps, py, u.sc, u.seed);
            let sy = eval_char_surface(px, py + eps, u.sc, u.seed);
            let gx = (sx.height - s0.height) / eps;
            let gy = (sy.height - s0.height) / eps;
            let n_inv = 1.0 / sqrt(gx * gx + gy * gy + 1.0);
            let nx = -gx * n_inv;
            let ny = -gy * n_inv;
            let nz = n_inv;
            let diffuse = clamp(nx * -0.52 + ny * 0.62 + nz * 0.59, 0.0, 1.0);
            let spec_ridge = pow(max(nx * -0.35 + ny * 0.42 + nz * 0.84, 0.0), 14.0);
            let crack = exp(-s0.gap * 19.0);
            let deep_fissure = 1.0 - 0.88 * crack;
            let cool_zone = sstep(-0.05, -0.28, f);
            let ash_flake = sstep(0.46, 0.76, s0.ash_n * 0.65 + s0.grit * 0.35 + 0.14 * (s0.cseed - 0.5)) * sstep(0.05, 0.20, s0.gap) * cool_zone;
            let soot_base = 0.048 + 0.052 * src_luma * (1.0 - 0.65 * cool_zone);
            let relief = 0.44 + 0.96 * diffuse + 0.24 * spec_ridge;
            var coal = (vec3<f32>(soot_base, soot_base * 0.96, soot_base * 0.93) * relief
                + vec3<f32>(0.34, 0.32, 0.30) * (ash_flake * (0.60 + 0.40 * diffuse))) * deep_fissure;
            let hot_pocket = sstep(0.28, 0.78, s0.ash_n * 0.65 + s0.grit * 0.35);
            let ember_band = exp(-abs(f + 0.055) * 10.5) * hot_pocket * u.warm;
            let fissure_temp = clamp(safe_pow(crack, 0.85) * ember_band * 1.45, 0.0, 1.35);
            let bb = vec3<f32>(
                min(fissure_temp * 1.35, 1.0),
                safe_pow(fissure_temp - 0.22, 1.35) * 1.15,
                safe_pow(fissure_temp - 0.62, 1.8) * 0.85
            );
            let bounce = exp(-s0.gap * 5.8) * ember_band * (0.28 + 0.42 * diffuse);
            coal = clamp(coal + bb + vec3<f32>(0.52, 0.13, 0.018) * bounce, vec3<f32>(0.0), vec3<f32>(1.0));
            col = mix(col, coal, char_mask);
            let rim_heat = exp(-abs(f) * 135.0) * sstep(0.22, 0.84, s0.grit * 0.6 + s0.ash_n * 0.4) * u.warm;
            let rim_hot = clamp(rim_heat * 1.25, 0.0, 1.0);
            col = clamp(col + vec3<f32>(0.96 * rim_hot, 0.48 * safe_pow(rim_hot, 1.25), 0.14 * rim_hot * rim_hot), vec3<f32>(0.0), vec3<f32>(1.0));
        }
    } else {
        let dx1 = (px - u.fp1_x) * (2.15 / u.sc);
        let dy1 = (py - u.fp1_y) * (2.15 / u.sc);
        let f1 = eval_fp(dx1 * u.fp1_c - dy1 * u.fp1_s, dx1 * u.fp1_s + dy1 * u.fp1_c, 0.92, u.seed);
        let dx2 = (px - u.fp2_x) * (2.65 / u.sc);
        let dy2 = (py - u.fp2_y) * (2.65 / u.sc);
        let f2 = eval_fp(dx2 * u.fp2_c - dy2 * u.fp2_s, dx2 * u.fp2_s + dy2 * u.fp2_c, 0.44, u.seed);
        let oil_mix = clamp(max(f1.x, f2.x) * u.amt * 0.72, 0.0, 0.76);
        if (oil_mix > 1e-4) {
            let lamp = select(f2.y, f1.y, f1.x >= f2.x);
            let lum = lum709(col);
            var tgt = vec3<f32>(0.0);
            if (lum < 0.52) {
                tgt = vec3<f32>(
                    0.38 + 0.44 * lamp * (0.4 + 0.6 * u.warm),
                    0.43 + 0.34 * lamp * (0.4 + 0.6 * u.warm),
                    0.47 + 0.16 * lamp * (1.0 - 0.35 * u.warm)
                );
            } else {
                tgt = col * vec3<f32>(0.56 + 0.16 * u.warm, 0.54 + 0.10 * u.warm, 0.50 - 0.06 * u.warm);
            }
            col = mix(col, tgt, oil_mix);
        }
    }

    textureStore(dst_tex, p, vec4<f32>(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), c0.a));
}
