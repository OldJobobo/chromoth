struct DisplayOpticsParams {
    width: u32,
    height: u32,
    mode: u32,
    _pad: u32,
    pitch_canon: f32,
    p_px: f32,
    intensity: f32,
    sin_a: f32,
    cos_a: f32,
    _pad1: f32,
    _pad2: f32,
    _pad3: f32,
}

@group(0) @binding(0) var<uniform> params: DisplayOpticsParams;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var dst_tex: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(16, 16, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= params.width || gid.y >= params.height) {
        return;
    }
    let w = i32(params.width);
    let h = i32(params.height);
    let wf = max(f32(params.width), 1.0);
    let hf = max(f32(params.height), 1.0);
    let min_d = min(wf, hf);
    let p = vec2<i32>(gid.xy);
    let c0 = textureLoad(src_tex, p, 0);
    if (c0.a <= 1e-4 || params.intensity <= 1e-4) {
        textureStore(dst_tex, p, c0);
        return;
    }

    let xf = f32(gid.x);
    let yf = f32(gid.y);
    let px = (2.0 * xf - wf) / min_d;
    let py = (2.0 * yf - hf) / min_d;
    let p_px = params.p_px;
    var out_col = c0.rgb;

    if (params.mode == 0u) {
        let s_hex = p_px;
        let h_y = s_hex * 0.8660254;
        let row_i = floor(yf / h_y);
        var best_d2 = 1e9;
        var best_cx = xf;
        var best_cy = yf;
        for (var dr = -1; dr <= 1; dr = dr + 1) {
            let r_idx = row_i + f32(dr);
            let x_off = select(0.0, 0.5 * s_hex, rem_euclid_f32(r_idx, 2.0) >= 0.5);
            let col_i = floor((xf - x_off) / s_hex);
            for (var dc = -1; dc <= 1; dc = dc + 1) {
                let cx = (col_i + f32(dc) + 0.5) * s_hex + x_off;
                let cy = (r_idx + 0.5) * h_y;
                let dx = xf - cx;
                let dy = yf - cy;
                let d2 = dx * dx + dy * dy;
                if (d2 < best_d2) {
                    best_d2 = d2;
                    best_cx = cx;
                    best_cy = cy;
                }
            }
        }
        let dist_n = sqrt(best_d2) / (0.5 * s_hex);
        let core = sample_rgba_bilinear(src_tex, best_cx, best_cy, w, h).rgb;
        let core_mask = 1.0 - sstep(0.68, 0.94, dist_n);
        let glass_dome = 0.78 + 0.34 * sqrt(max(1.0 - dist_n * dist_n, 0.0));
        let rim = gauss((dist_n - 0.86) / 0.12) * 0.08;
        out_col = clamp(core * glass_dome * core_mask + vec3<f32>(rim, rim * 1.05, rim * 1.08), vec3<f32>(0.0), vec3<f32>(1.0));
    } else if (params.mode == 1u) {
        let cell_x = floor(xf / p_px) * p_px + 0.5 * p_px;
        let cell_y = floor(yf / (p_px * 0.85)) * (p_px * 0.85) + 0.425 * p_px;
        let sampled = sample_rgba_bilinear(src_tex, cell_x, cell_y, w, h).rgb;
        let u = rem_euclid_f32(xf / p_px, 1.0);
        let v_scan = rem_euclid_f32(yf / (p_px * 0.85), 1.0);
        let sr = 1.0 - sstep(0.10, 0.17, abs(u - 0.167));
        let sg = 1.0 - sstep(0.10, 0.17, abs(u - 0.500));
        let sb = 1.0 - sstep(0.10, 0.17, abs(u - 0.833));
        let scan_env = 0.58 + 0.42 * (1.0 - sstep(0.32, 0.49, abs(v_scan - 0.5)));
        let y_norm = yf / hf;
        let wire = 1.0 - 0.45 * (gauss((y_norm - 0.333) / 0.0022) + gauss((y_norm - 0.667) / 0.0022));
        let gain = 1.75 * scan_env * wire;
        out_col = clamp(sampled * (vec3<f32>(0.14) + vec3<f32>(sr, sg, sb) * gain), vec3<f32>(0.0), vec3<f32>(1.0));
    } else if (params.mode == 2u) {
        let cx_i = i32(floor(xf / p_px));
        let cy_i = i32(floor(yf / p_px));
        let u = rem_euclid_f32(xf / p_px, 1.0) - 0.5;
        let v = rem_euclid_f32(yf / p_px, 1.0) - 0.5;
        let base_cx = (f32(cx_i) + 0.5) * p_px;
        let base_cy = (f32(cy_i) + 0.5) * p_px;
        let tap = p_px * 0.28;
        var avg = vec3<f32>(0.0);
        for (var oy = -1; oy <= 1; oy = oy + 1) {
            for (var ox = -1; ox <= 1; ox = ox + 1) {
                avg += sample_rgba_bilinear(src_tex, base_cx + f32(ox) * tap, base_cy + f32(oy) * tap, w, h).rgb;
            }
        }
        avg = avg / 9.0;
        let parity = (((cx_i + cy_i) % 2) + 2) % 2 == 0;
        let g_top = 1.0 - sstep(0.25 * 0.68, 0.25, abs(u) + abs(v + 0.25));
        let g_bot = 1.0 - sstep(0.25 * 0.68, 0.25, abs(u) + abs(v - 0.25));
        let rb_left = 1.0 - sstep(0.29 * 0.68, 0.29, abs(u + 0.25) + abs(v));
        let rb_right = 1.0 - sstep(0.29 * 0.68, 0.29, abs(u - 0.25) + abs(v));
        let r_m = select(rb_right, rb_left, parity);
        let b_m = select(rb_left, rb_right, parity);
        let g_m = max(g_top, g_bot);
        out_col = clamp(vec3<f32>(
            avg.r * (0.04 + r_m * 2.35),
            avg.g * (0.04 + g_m * 1.90),
            avg.b * (0.04 + b_m * 2.35)
        ), vec3<f32>(0.0), vec3<f32>(1.0));
    } else if (params.mode == 3u) {
        let cap = max(p_px * 0.62, 2.0);
        let ix = i32(floor(xf / cap));
        let iy = i32(floor(yf / cap));
        let u = rem_euclid_f32(xf / cap, 1.0) - 0.5;
        let v = rem_euclid_f32(yf / cap, 1.0) - 0.5;
        let jx = (hash_2i(ix, iy, 911u) - 0.5) * 0.16;
        let jy = (hash_2i(ix + 13, iy + 7, 919u) - 0.5) * 0.16;
        let d = sqrt((u - jx) * (u - jx) + (v - jy) * (v - jy));
        let sampled = sample_rgba_bilinear(src_tex, (f32(ix) + 0.5) * cap, (f32(iy) + 0.5) * cap, w, h).rgb;
        let lum = lum709(sampled);
        let q = clamp(round(lum * 15.0 + (hash_2i(ix, iy, 929u) - 0.5) * 0.65) / 15.0, 0.0, 1.0);
        let rim = sstep(0.36, 0.52, d);
        let paper_v = 0.14 + 0.78 * q - 0.08 * rim;
        out_col = clamp(vec3<f32>(paper_v * 0.99, paper_v * 0.98, paper_v * 0.93), vec3<f32>(0.0), vec3<f32>(1.0));
    } else {
        let qx = px * params.cos_a - py * params.sin_a;
        let qy = px * params.sin_a + py * params.cos_a;
        let lum = lum709(c0.rgb);
        let wave = 0.28 * sin(qx * 3.4 + 0.4) + 0.20 * cos(qy * 4.1 - 0.5);
        let opd = 460.0 + (0.45 * qx + 0.30 * qy + wave + lum * 0.85) * (240.0 + params.pitch_canon * 12.0);
        let sr = sin(PI * opd / 630.0);
        let sg = sin(PI * opd / 532.0);
        let sb = sin(PI * opd / 465.0);
        let rr = (sr * sr) * (sr * sr);
        let rg = (sg * sg) * (sg * sg);
        let rb = (sb * sb) * (sb * sb);
        let refl = vec3<f32>(rr, rg, rb);
        out_col = clamp(c0.rgb * (vec3<f32>(1.0) - 0.58 * refl) + refl * (0.28 + 0.62 * lum), vec3<f32>(0.0), vec3<f32>(1.0));
    }

    let out_rgb = mix(c0.rgb, out_col, params.intensity);
    textureStore(dst_tex, p, vec4<f32>(out_rgb, c0.a));
}
