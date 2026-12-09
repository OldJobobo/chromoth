struct ParallelDitherParams {
    width: u32,
    height: u32,
    algo: u32,
    quant_mode: u32,
    depth: u32,
    preserve_alpha: u32,
    _p0: u32,
    _p1: u32,
    bias: f32,
    step_amp: f32,
    cell_size: f32,
    _f3: f32,
    ramp_rgb: array<vec4<f32>, 32>,
    ramp_oklab: array<vec4<f32>, 32>,
}

@group(0) @binding(0) var<uniform> u: ParallelDitherParams;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var dst_tex: texture_storage_2d<rgba16float, write>;

fn srgb_to_lin(c: f32) -> f32 {
    if (c <= 0.04045) {
        return c / 12.92;
    }
    return pow((c + 0.055) / 1.055, 2.4);
}

fn cbrt_pos(x: f32) -> f32 {
    if (x > 0.0) {
        return pow(x, 1.0 / 3.0);
    }
    if (x < 0.0) {
        return -pow(-x, 1.0 / 3.0);
    }
    return 0.0;
}

fn srgb_to_oklab(rgb: vec3<f32>) -> vec3<f32> {
    let lr = srgb_to_lin(clamp(rgb.r, 0.0, 1.0));
    let lg = srgb_to_lin(clamp(rgb.g, 0.0, 1.0));
    let lb = srgb_to_lin(clamp(rgb.b, 0.0, 1.0));
    let l = cbrt_pos(0.4122214708 * lr + 0.5363325363 * lg + 0.0514459929 * lb);
    let m = cbrt_pos(0.2119034982 * lr + 0.6806995451 * lg + 0.1073969566 * lb);
    let s = cbrt_pos(0.0883024619 * lr + 0.2817188376 * lg + 0.6299787005 * lb);
    return vec3<f32>(
        0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s
    );
}

fn bayer_val(x: u32, y: u32, bits: u32) -> f32 {
    var acc = 0u;
    for (var b = 0u; b < bits; b = b + 1u) {
        let bx = (x >> b) & 1u;
        let by = (y >> b) & 1u;
        let q = ((bx ^ by) << 1u) | by;
        acc = (acc << 2u) | q;
    }
    let denom = f32(1u << (bits * 2u));
    return ((f32(acc) + 0.5) / denom) - 0.5;
}

fn stipple_hash2(ix: i32, iy: i32) -> vec2<f32> {
    var n = bitcast<u32>(ix * 374761393 ^ iy * 668265263);
    n = (n ^ (n >> 13u)) * 1274126177u;
    let h1 = f32((n ^ (n >> 16u)) & 0xFFFFu) / 65535.0;
    var m = (bitcast<u32>(ix) * 2246822519u) ^ (bitcast<u32>(iy) * 3266489917u);
    m = (m ^ (m >> 15u)) * 668265263u;
    let h2 = f32((m ^ (m >> 13u)) & 0xFFFFu) / 65535.0;
    return vec2<f32>(h1, h2);
}

fn quantize_color(rgb: vec3<f32>, total_bias: f32) -> vec3<f32> {
    let d_cnt = clamp(u.depth, 2u, 32u);
    if (u.quant_mode == 0u) {
        let lum = lum709(rgb);
        let shifted = clamp(lum + total_bias, 0.0, 1.0);
        let max_idx = f32(d_cnt - 1u);
        let idx = u32(clamp(round(shifted * max_idx), 0.0, max_idx));
        return u.ramp_rgb[idx].rgb;
    }
    let shifted_rgb = clamp(rgb + vec3<f32>(total_bias), vec3<f32>(0.0), vec3<f32>(1.0));
    if (u.quant_mode == 1u) {
        let tgt = srgb_to_oklab(shifted_rgb);
        var best_idx = 0u;
        var best_dist = 1e30;
        for (var i = 0u; i < d_cnt; i = i + 1u) {
            let diff = tgt - u.ramp_oklab[i].xyz;
            let dist = dot(diff, diff);
            if (dist < best_dist) {
                best_dist = dist;
                best_idx = i;
            }
        }
        return u.ramp_rgb[best_idx].rgb;
    }
    var best_idx = 0u;
    var best_dist = 1e30;
    for (var i = 0u; i < d_cnt; i = i + 1u) {
        let diff = shifted_rgb - u.ramp_rgb[i].rgb;
        let dist = dot(diff, diff);
        if (dist < best_dist) {
            best_dist = dist;
            best_idx = i;
        }
    }
    return u.ramp_rgb[best_idx].rgb;
}

@compute @workgroup_size(16, 16, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= u.width || gid.y >= u.height) {
        return;
    }
    let p = vec2<i32>(gid.xy);
    let c0 = textureLoad(src_tex, p, 0);
    let xf = f32(gid.x);
    let yf = f32(gid.y);
    let cs = clamp(u.cell_size, 1.0, 32.0);
    let period = max(cs, 2.0);

    var t = 0.0;
    var black_gate = 1.0;

    if (u.algo <= 3u) {
        let bits = u.algo + 1u;
        let lum6 = lum601(c0.rgb);
        black_gate = clamp((lum6 - 0.008) / 0.032, 0.0, 1.0);
        t = bayer_val(gid.x, gid.y, bits);
    } else if (u.algo == 4u) {
        let hex_w = cs;
        let hex_h = cs * 0.8660254;
        let row_idx = floor(yf / hex_h);
        let ly = (yf - row_idx * hex_h) / hex_h - 0.5;
        let row_offset = select(0.0, 0.5 * hex_w, (i32(row_idx) & 1) == 1);
        let xh = xf + row_offset;
        let col_idx = floor(xh / hex_w);
        let lx = (xh - col_idx * hex_w) / hex_w - 0.5;
        let ax = abs(lx);
        let ay = abs(ly);
        let hex_dist = max(ax * 0.8660254 + ay * 0.5, ay) * 2.0;
        let bm = bayer_val(gid.x, gid.y, 2u);
        let border_pulse = select(0.0, 0.35, hex_dist > 0.78);
        t = clamp((hex_dist - 0.5) * 0.85 + bm * 0.35 + border_pulse - 0.1, -0.5, 0.5);
    } else if (u.algo == 5u) {
        let d1 = abs(rem_euclid_f32((xf + yf) / period, 1.0) - 0.5) * 2.0;
        let d2 = abs(rem_euclid_f32((xf - yf) / period, 1.0) - 0.5) * 2.0;
        t = min(d1 * 0.62 + d2 * 0.38, min(d1, d2) * 0.5 + 0.5 * max(d1, d2)) - 0.5;
    } else if (u.algo == 6u) {
        t = abs(rem_euclid_f32((xf + yf) / period, 1.0) - 0.5) * 2.0 - 0.5;
    } else if (u.algo == 7u) {
        t = abs(rem_euclid_f32(yf / period, 1.0) - 0.5) * 2.0 - 0.5;
    } else if (u.algo == 8u) {
        t = abs(rem_euclid_f32(xf / period, 1.0) - 0.5) * 2.0 - 0.5;
    } else if (u.algo == 9u) {
        let s = 0.70710678;
        let rx = (xf * s - yf * s) / period;
        let ry = (xf * s + yf * s) / period;
        let uu = rem_euclid_f32(rx, 1.0) - 0.5;
        let vv = rem_euclid_f32(ry, 1.0) - 0.5;
        let r = sqrt(uu * uu + vv * vv) * 1.41421356;
        t = clamp(r, 0.0, 1.0) - 0.5;
    } else if (u.algo == 10u) {
        let uu = abs(rem_euclid_f32(xf / period, 1.0) - 0.5);
        let vv = abs(rem_euclid_f32(yf / period, 1.0) - 0.5);
        t = clamp(uu + vv, 0.0, 1.0) - 0.5;
    } else if (u.algo == 11u) {
        let gx = xf / period;
        let gy = yf / period;
        let ix = i32(floor(gx));
        let iy = i32(floor(gy));
        let fx = gx - f32(ix);
        let fy = gy - f32(iy);
        var min_d2 = 4.0;
        for (var dy = -1; dy <= 1; dy = dy + 1) {
            for (var dx = -1; dx <= 1; dx = dx + 1) {
                let jj = stipple_hash2(ix + dx, iy + dy);
                let px_v = f32(dx) + 0.15 + jj.x * 0.70;
                let py_v = f32(dy) + 0.15 + jj.y * 0.70;
                let d2 = (px_v - fx) * (px_v - fx) + (py_v - fy) * (py_v - fy);
                min_d2 = min(min_d2, d2);
            }
        }
        t = clamp(sqrt(min_d2) * 1.18, 0.0, 1.0) - 0.5;
    } else {
        let n1 = fract(52.9829189 * fract(0.06711056 * xf + 0.00583715 * yf));
        let n2 = fract(52.9829189 * fract(0.06711056 * (xf + 17.0) + 0.00583715 * (yf + 31.0)));
        t = (n1 + n2) * 0.5 - 0.5;
    }

    let chosen = quantize_color(c0.rgb, u.bias + t * u.step_amp * black_gate);
    let out_a = select(1.0, c0.a, u.preserve_alpha != 0u);
    textureStore(dst_tex, p, vec4<f32>(chosen, out_a));
}
