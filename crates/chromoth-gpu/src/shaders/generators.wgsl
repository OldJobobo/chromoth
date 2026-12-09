struct GeneratorParams {
    width: u32,
    height: u32,
    kind: u32,
    seed: u32,
    bg_r: f32,
    bg_g: f32,
    bg_b: f32,
    scale: f32,
    ca_r: f32,
    ca_g: f32,
    ca_b: f32,
    distortion: f32,
    cb_r: f32,
    cb_g: f32,
    cb_b: f32,
    phase: f32,
    angle_rad: f32,
    sin_a: f32,
    cos_a: f32,
    _p0: f32,
}

@group(0) @binding(0) var<uniform> u: GeneratorParams;
@group(0) @binding(1) var dst_tex: texture_storage_2d<rgba16float, write>;

fn gen_hash_2d(ix: i32, iy: i32, seed: u32) -> f32 {
    var n = (bitcast<u32>(ix) * 374761393u)
        ^ (bitcast<u32>(iy) * 668265263u)
        ^ (seed * 2147483647u);
    n = (n ^ (n >> 13u)) * 1274126177u;
    n = n ^ (n >> 16u);
    return f32(n & 0xFFFFu) / 65535.0;
}

fn gen_value_noise(x: f32, y: f32, seed: u32) -> f32 {
    let ix = i32(floor(x));
    let iy = i32(floor(y));
    let fx = x - f32(ix);
    let fy = y - f32(iy);
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let a = gen_hash_2d(ix, iy, seed);
    let b = gen_hash_2d(ix + 1, iy, seed);
    let c = gen_hash_2d(ix, iy + 1, seed);
    let d = gen_hash_2d(ix + 1, iy + 1, seed);
    return mix(mix(a, b, ux), mix(c, d, ux), uy);
}

fn gen_fbm(x_in: f32, y_in: f32, seed: u32) -> f32 {
    var x = x_in;
    var y = y_in;
    var sum = 0.0;
    var amp = 0.52;
    for (var oct = 0u; oct < 4u; oct = oct + 1u) {
        sum += gen_value_noise(x, y, seed + oct * 31u) * amp;
        x = x * 2.04 + 13.7;
        y = y * 2.04 - 9.2;
        amp *= 0.5;
    }
    return sum;
}

fn damascus_prim(x: f32, a: f32, b: f32) -> f32 {
    return floor(x) * (b - a) + clamp(rem_euclid_f32(x, 1.0) - a, 0.0, b - a);
}

fn damascus_box(x: f32, a: f32, b: f32, w: f32) -> f32 {
    let ww = max(w, 1e-4);
    return (damascus_prim(x + 0.5 * ww, a, b) - damascus_prim(x - 0.5 * ww, a, b)) / ww;
}

fn eval_damascus_layer(bx: f32, bz: f32, layer_thick: f32, twist_turns: f32, raindrop_push: f32, ladder_push: f32, y_cut: f32, twist_shift: f32, seed: u32) -> vec2<f32> {
    let bars = 3.0;
    let bar_w = 0.55;
    let nickel_duty = 0.46;
    let ld = 0.35;
    let fx = bx + 0.14 * ld * (2.0 * gen_value_noise(bx / ld + 1.7, 2.3, seed) - 1.0);
    let fz = bz + 0.12 * bar_w * (2.0 * gen_value_noise(bx / ld * 0.7 + 7.7, bz / bar_w * 1.1, seed + 13u) - 1.0);
    let b_pos = fz / bar_w + 0.5 * bars;
    let k = clamp(floor(b_pos), 0.0, bars - 1.0);
    let j = floor(b_pos + 0.5);
    let seam_d = select(10.0, abs(b_pos - j) * bar_w, j >= 1.0 && j <= bars - 1.0);
    let zc = (k - 0.5 * (bars - 1.0)) * bar_w;
    var push = 0.0;
    if (ladder_push > 1e-4) {
        let c = 0.5 + 0.5 * cos(TAU * fx / 0.32);
        push += ladder_push * c * c * c;
    }
    if (raindrop_push > 1e-4) {
        let sp = 0.28;
        let cx = sp;
        let cy = sp * 1.7320508;
        let ax = rem_euclid_f32(fx, cx) - 0.5 * cx;
        let ay = rem_euclid_f32(fz, cy) - 0.5 * cy;
        let bx2 = rem_euclid_f32(fx + 0.5 * cx, cx) - 0.5 * cx;
        let by2 = rem_euclid_f32(fz + 0.5 * cy, cy) - 0.5 * cy;
        let d = min(sqrt(ax * ax + ay * ay), sqrt(bx2 * bx2 + by2 * by2));
        let r = 1.0 - sstep(0.0, 0.42 * sp, d);
        push += raindrop_push * r * r;
    }
    let y_eff = y_cut * (1.0 - min(push, 0.88));
    let flatten = 0.68;
    let cx = y_eff / flatten;
    let cz = (fz - zc) * flatten;
    let sg = select(1.0, -1.0, (i32(k) & 1) == 1);
    let bar_phase = gen_hash_2d(i32(k), 7, seed) * TAU;
    let uneven = 0.75 * (2.0 * gen_value_noise(fx * twist_turns * 0.8 + k * 5.3, 3.3, seed + 29u) - 1.0);
    let theta = sg * (TAU * (fx * twist_turns + twist_shift) + bar_phase + uneven);
    let st = sin(-theta);
    let ct = cos(-theta);
    let rx = cx * ct - cz * st;
    let ry = cx * st + cz * ct;
    let plx = fx * 4.5 + k * 11.3;
    let ply = ry * 6.5 + k * 5.7;
    let wv = (2.0 * gen_value_noise(plx, ply, seed + 53u) - 1.0)
        + 0.45 * (2.0 * gen_value_noise(plx * 2.3 + 5.1, ply * 2.3 - 3.7, seed + 71u) - 1.0);
    let l = (rx + 1.45 * layer_thick * wv) / layer_thick + 0.5 * nickel_duty;
    return vec2<f32>(l, seam_d);
}

fn smin_poly(a: f32, b: f32, k: f32) -> f32 {
    let h = clamp(0.5 + 0.5 * (b - a) / k, 0.0, 1.0);
    return b * (1.0 - h) + a * h - k * h * (1.0 - h);
}

@compute @workgroup_size(16, 16, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= u.width || gid.y >= u.height) {
        return;
    }
    let p = vec2<i32>(gid.xy);
    let xf = f32(gid.x);
    let yf = f32(gid.y);
    let wf = f32(u.width);
    let hf = f32(u.height);
    let min_d = max(min(wf, hf), 1.0);
    let bg = vec3<f32>(u.bg_r, u.bg_g, u.bg_b);
    let ca = vec3<f32>(u.ca_r, u.ca_g, u.ca_b);
    let cb = vec3<f32>(u.cb_r, u.cb_g, u.cb_b);

    if (u.kind == 0u) {
        let c3 = clamp(vec3<f32>(ca.r * 0.4 + cb.b * 0.6, ca.g * 0.3 + cb.r * 0.7, cb.g * 0.6 + ca.b * 0.4), vec3<f32>(0.0), vec3<f32>(1.0));
        let warp = 0.25 + u.distortion * 0.95;
        let uu = xf / max(wf - 1.0, 1.0);
        let vv = yf / max(hf - 1.0, 1.0);
        let wu = uu + sin(vv * 4.0 * u.scale + u.phase) * 0.08 * warp;
        let wv = vv + cos(uu * 4.0 * u.scale - u.phase) * 0.08 * warp;
        let pts = array<vec2<f32>, 4>(
            vec2<f32>(0.25 + 0.22 * cos(u.phase), 0.28 + 0.22 * sin(u.phase)),
            vec2<f32>(0.75 + 0.20 * cos(u.phase + 2.1), 0.30 + 0.20 * sin(u.phase + 1.3)),
            vec2<f32>(0.32 + 0.22 * cos(u.phase + 4.2), 0.76 + 0.18 * sin(u.phase + 3.0)),
            vec2<f32>(0.74 + 0.20 * cos(-u.phase + 0.8), 0.72 + 0.20 * sin(-u.phase + 2.4))
        );
        let cols = array<vec3<f32>, 4>(bg, ca, cb, c3);
        var acc = vec3<f32>(0.0);
        var w_sum = 0.0;
        for (var i = 0; i < 4; i = i + 1) {
            let d = vec2<f32>(wu, wv) - pts[i];
            let d2 = dot(d, d) + 0.06 / u.scale;
            let wt = 1.0 / (d2 * d2);
            acc += cols[i] * wt;
            w_sum += wt;
        }
        textureStore(dst_tex, p, vec4<f32>(clamp(acc / max(w_sum, 1e-6), vec3<f32>(0.0), vec3<f32>(1.0)), 1.0));
        return;
    }

    if (u.kind == 1u) {
        let sc = 2.6 * u.scale;
        let dist = 0.25 + u.distortion * 1.85;
        let ox = cos(u.phase) * 0.85;
        let oy = sin(u.phase) * 0.85;
        let px = (xf / min_d) * sc;
        let py = (yf / min_d) * sc;
        let qx = gen_fbm(px + ox, py + oy, u.seed);
        let qy = gen_fbm(px - oy + 5.2, py + ox + 1.3, u.seed + 17u);
        let val = gen_fbm(px + dist * qx, py + dist * qy, u.seed + 43u);
        let ridge = clamp((val - 0.18) / 0.68, 0.0, 1.0);
        let rgb = select(mix(cb, ca, (ridge - 0.5) * 2.0), mix(bg, cb, ridge * 2.0), ridge < 0.5);
        textureStore(dst_tex, p, vec4<f32>(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0));
        return;
    }

    if (u.kind == 2u) {
        let freq = 24.0 * u.scale;
        let sep = 0.08 + u.distortion * 0.28;
        let c1x = cos(u.phase + u.angle_rad) * sep;
        let c1y = sin(u.phase + u.angle_rad) * sep;
        let ax = ((xf / wf) * 2.0 - 1.0) * (wf / min_d);
        let ay = ((yf / hf) * 2.0 - 1.0) * (hf / min_d);
        let r1 = sqrt((ax - c1x) * (ax - c1x) + (ay - c1y) * (ay - c1y));
        let r2 = sqrt((ax + c1x) * (ax + c1x) + (ay + c1y) * (ay + c1y));
        let beat = clamp(sin(r1 * freq - u.phase * 2.0) * cos(r2 * freq + u.phase * 2.0) * 0.5 + 0.5, 0.0, 1.0);
        let rad_env = clamp(1.0 - max(sqrt(ax * ax + ay * ay) - 0.65, 0.0) * 1.1, 0.0, 1.0);
        let v = beat * (0.35 + 0.65 * rad_env);
        let rgb = select(mix(cb, ca, (v - 0.5) * 2.0), mix(bg, cb, v * 2.0), v < 0.5);
        textureStore(dst_tex, p, vec4<f32>(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0));
        return;
    }

    if (u.kind == 3u) {
        let mid_c = clamp(bg * 0.45 + cb * 0.35 + ca * 0.20, vec3<f32>(0.0), vec3<f32>(1.0));
        let vein_c = clamp(ca * vec3<f32>(0.72, 0.68, 0.56) + vec3<f32>(0.28, 0.26, 0.18), vec3<f32>(0.0), vec3<f32>(1.0));
        let loop_dx = cos(u.phase) * 0.18;
        let loop_dy = sin(u.phase) * 0.18;
        let rake_amp = 0.14 + 0.34 * u.distortion;
        let comb_freq = 3.2 * u.scale;
        let px = (xf - 0.5 * wf) / min_d;
        let py = (yf - 0.5 * hf) / min_d;
        var qx = px * u.cos_a - py * u.sin_a;
        var qy = px * u.sin_a + py * u.cos_a;
        let swirl_x = gen_fbm(qx * 2.1 + loop_dx, qy * 2.1 + loop_dy, u.seed) - 0.5;
        let swirl_y = gen_fbm(qx * 2.1 - loop_dy + 4.3, qy * 2.1 + loop_dx + 2.7, u.seed + 19u) - 0.5;
        qx += swirl_x * (0.16 + 0.24 * u.distortion);
        qy += swirl_y * (0.16 + 0.24 * u.distortion);
        let tine1 = qy * comb_freq + 0.12 * sin(u.phase);
        let parity1 = select(-1.0, 1.0, (i32(floor(tine1)) & 1) == 0);
        let tooth1 = abs(rem_euclid_f32(tine1 + 0.5, 1.0) - 0.5);
        let rake1 = exp(-5.2 * tooth1);
        qx += parity1 * rake_amp * rake1 * (0.82 + 0.28 * sin(qy * 5.0 + u.phase));
        let tine2 = qx * (comb_freq * 0.65) - 0.14 * cos(u.phase);
        let parity2 = select(-1.0, 1.0, (i32(floor(tine2)) & 1) == 0);
        let tooth2 = abs(rem_euclid_f32(tine2 + 0.5, 1.0) - 0.5);
        let rake2 = exp(-4.8 * tooth2);
        qy += parity2 * (rake_amp * 0.72) * rake2;
        let tine3 = (qx * 0.5 + qy * 0.866) * (comb_freq * 1.15);
        let tooth3 = abs(rem_euclid_f32(tine3 + 0.5, 1.0) - 0.5);
        qx -= exp(-6.0 * tooth3) * (0.08 + 0.12 * u.distortion);
        let fine_flow = gen_fbm(qx * 3.8 + 1.9, qy * 3.8 - 2.3, u.seed + 47u);
        let bc = rem_euclid_f32(qy * 4.4 * sqrt(u.scale) + 0.42 * sin(qx * 3.6 + u.phase) + 0.55 * (fine_flow - 0.5), 1.0);
        var col = bg;
        if (bc < 0.28) { col = mix(bg, mid_c, sstep(0.0, 0.28, bc)); }
        else if (bc < 0.56) { col = mix(mid_c, cb, sstep(0.28, 0.56, bc)); }
        else if (bc < 0.82) { col = mix(cb, ca, sstep(0.56, 0.82, bc)); }
        else { col = mix(ca, bg, sstep(0.82, 1.0, bc)); }
        let bd = min(min(abs(bc - 0.56), abs(bc - 0.82)), min(bc, 1.0 - bc));
        let lamina = exp(-bd * 34.0) * (0.35 + 0.65 * max(rake1, rake2));
        col = mix(col, vein_c, clamp(lamina * 0.52, 0.0, 0.68));
        let sheen = 0.94 + 0.10 * (fine_flow - 0.5);
        textureStore(dst_tex, p, vec4<f32>(clamp(col * sheen, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0));
        return;
    }

    if (u.kind == 4u) {
        let layer_thick = 0.045 / u.scale;
        let twist_turns = 0.55 + 1.85 * u.distortion;
        let raindrop_push = 0.42 * u.distortion;
        let ladder_push = 0.32 * u.distortion;
        let y_cut = 0.08 + 0.14 * sin(u.phase);
        let twist_shift = 0.22 * cos(u.phase);
        let footprint = 2.0 / min_d;
        let px = (2.0 * xf - wf) / min_d;
        let py = (2.0 * yf - hf) / min_d;
        let bx = px * u.cos_a - py * u.sin_a;
        let bz = px * u.sin_a + py * u.cos_a;
        let r0 = eval_damascus_layer(bx, bz, layer_thick, twist_turns, raindrop_push, ladder_push, y_cut, twist_shift, u.seed);
        let eps = 0.0045;
        let rx = eval_damascus_layer(bx + eps, bz, layer_thick, twist_turns, raindrop_push, ladder_push, y_cut, twist_shift, u.seed);
        let rz = eval_damascus_layer(bx, bz + eps, layer_thick, twist_turns, raindrop_push, ladder_push, y_cut, twist_shift, u.seed);
        let dlx = (rx.x - r0.x) / eps;
        let dlz = (rz.x - r0.x) / eps;
        let grad = sqrt(dlx * dlx + dlz * dlz);
        let fw = sqrt((footprint * grad) * (footprint * grad) + 0.06 * 0.06);
        let alloy = damascus_box(r0.x, 0.0, 0.46, fw);
        let lw = 0.08;
        let decarb = clamp(damascus_box(r0.x, 0.46, 0.46 + lw, fw) + damascus_box(r0.x, 1.0 - lw, 1.0, fw), 0.0, 1.0);
        let weld = 1.0 - sstep(0.004, 0.014, r0.y);
        var col = mix(bg, cb, decarb * 0.72);
        col = mix(col, ca, alloy);
        col = mix(col, bg, weld * 0.45);
        let sheen = 0.92 + 0.12 * (cos(bx * 0.6 - bz * 0.8) * 0.5 + 0.5);
        textureStore(dst_tex, p, vec4<f32>(clamp(col * sheen, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0));
        return;
    }

    let deep_mineral = mix(bg, cb, 0.26);
    let mid_chalcedony = mix(cb, ca, 0.48);
    let milky_quartz = clamp(vec3<f32>(ca.r * 0.75 + 0.25, ca.g * 0.75 + 0.25, ca.b * 0.72 + 0.24), vec3<f32>(0.0), vec3<f32>(1.0));
    let growth = 0.065 * (1.0 - cos(u.phase));
    let band_freq = 36.0 * u.scale;
    let px = (2.0 * xf - wf) / min_d;
    let py = (2.0 * yf - hf) / min_d;
    let rx = px * u.cos_a - py * u.sin_a;
    let ry = px * u.sin_a + py * u.cos_a;
    let w_lo = gen_fbm(rx * 1.9 + 1.3, ry * 1.9 - 0.7, u.seed) - 0.5;
    let w_hi = gen_fbm(rx * 5.8 + 4.1, ry * 5.8 + 2.9, u.seed + 17u) - 0.5;
    let grit = gen_fbm(rx * 32.0, ry * 32.0, u.seed + 23u);
    let wx = rx + (0.16 * u.distortion + 0.06) * w_lo + 0.032 * w_hi;
    let wy = ry + (0.16 * u.distortion + 0.06) * (gen_fbm(rx * 1.9 - 3.7, ry * 1.9 + 5.1, u.seed + 5u) - 0.5) + 0.032 * w_hi;

    let l_cx = array<f32, 5>(0.06, -1.18, 1.22, -1.08, 1.12);
    let l_cy = array<f32, 5>(-0.04, -0.58, -0.52, 0.68, 0.66);
    let l_rd = array<f32, 5>(0.23, 0.20, 0.19, 0.22, 0.21);
    let l_sx = array<f32, 5>(1.12, 0.96, 1.05, 1.15, 0.94);
    let l_sy = array<f32, 5>(0.88, 1.08, 0.92, 0.90, 1.06);
    var field = 9.0;
    var primary_vug = 9.0;
    var primary_ang = 0.0;
    for (var i = 0; i < 5; i = i + 1) {
        let dx = (wx - l_cx[i]) * l_sx[i];
        let dy = (wy - l_cy[i]) * l_sy[i];
        let ang = atan2(dy, dx);
        let fi = f32(i);
        let lobe_r = l_rd[i]
            + (0.048 + 0.038 * u.distortion) * cos(3.0 * ang + fi * 1.3)
            + 0.026 * sin(5.0 * ang - fi * 0.9)
            + 0.014 * cos(7.0 * ang + fi * 2.1);
        let d = sqrt(dx * dx + dy * dy) - lobe_r + growth;
        if (i == 0) {
            primary_vug = d;
            primary_ang = ang;
        }
        field = smin_poly(field, d, 0.24);
    }
    let needles = 0.5 + 0.5 * sin(primary_ang * 28.0 + w_hi * 4.5);
    let d_band = max(field, 0.0);
    let f = d_band + 0.015 * sin(17.0 * d_band + w_lo * 5.0) + 0.010 * w_hi;
    let macro_zone = sstep(0.22, 0.78, gen_value_noise(6.8 * f + 0.4, 2.3, u.seed + 41u));
    let fine_strata = gen_value_noise(28.0 * f, 11.7, u.seed + 67u);
    let mh_b = 0.5 + 0.5 * cos(f * band_freq * 2.1 + 1.6 * sin(52.0 * f));
    let micro_hair = pow(mh_b, 7.0);
    let mb_b = 0.5 + 0.5 * cos(f * band_freq + 1.4 * sin(31.0 * f));
    let major_band = pow(mb_b, 4.0);
    var col = mix(deep_mineral, cb, 0.28 + 0.72 * macro_zone);
    col = mix(col, mid_chalcedony, 0.52 * fine_strata);
    col = mix(col, milky_quartz, clamp(major_band * 0.62 + micro_hair * 0.55, 0.0, 0.88));
    let cr_b = 0.5 + 0.5 * cos(f * band_freq * 0.5 + 0.9);
    let crease = pow(cr_b, 16.0);
    col = mix(col, bg, crease * 0.42);
    col *= (0.93 + 0.11 * needles + 0.06 * grit);
    if (field < 0.0) {
        let vug_d = clamp(-field * 5.8, 0.0, 1.0);
        let facet = gen_value_noise(rx * 52.0 + 3.0 * w_hi, ry * 52.0 - 3.0 * w_hi, u.seed + 91u);
        let glint = sstep(0.66, 0.94, facet) * 0.42;
        let edge_rim = exp(-abs(field) * 34.0) * 0.26;
        let base_q = mix(milky_quartz, deep_mineral, 0.22 + 0.62 * vug_d);
        col = clamp(base_q + vec3<f32>(glint + edge_rim, glint + edge_rim, glint * 1.05 + edge_rim), vec3<f32>(0.0), vec3<f32>(1.0));
    } else if (primary_vug < 0.04) {
        let rim = 1.0 - sstep(0.0, 0.04, primary_vug);
        col = mix(col, milky_quartz, rim * 0.55);
    }
    let gz = (py + 0.34 * px - 0.22) * 2.6;
    let glaze = exp(-gz * gz) * 0.09;
    textureStore(dst_tex, p, vec4<f32>(clamp(col + vec3<f32>(glaze), vec3<f32>(0.0), vec3<f32>(1.0)), 1.0));
}
