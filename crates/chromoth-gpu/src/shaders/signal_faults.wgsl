struct SignalFaultsParams {
    width: u32,
    height: u32,
    mode: u32,
    seed: u32,
    frame_index: u32,
    _p0: u32,
    _p1: u32,
    _p2: u32,
    amt: f32,
    sc: f32,
    rad: f32,
    sin_a: f32,
    cos_a: f32,
    speed: f32,
    t_norm: f32,
    phase: f32,
    spatial_scale: f32,
    _f1: f32,
    _f2: f32,
    _f3: f32,
}

@group(0) @binding(0) var<uniform> u: SignalFaultsParams;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var dst_tex: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(16, 16, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= u.width || gid.y >= u.height) {
        return;
    }
    let w = i32(u.width);
    let h = i32(u.height);
    let wf = max(f32(u.width), 1.0);
    let hf = max(f32(u.height), 1.0);
    let min_d = max(min(wf, hf), 1.0);
    let p = vec2<i32>(gid.xy);
    let orig_a = textureLoad(src_tex, p, 0).a;
    let xf = f32(gid.x);
    let yf = f32(gid.y);
    let uu = xf / max(wf - 1.0, 1.0);
    let vv = yf / max(hf - 1.0, 1.0);
    let px = (2.0 * xf - wf) / min_d;
    let py = (2.0 * yf - hf) / min_d;
    var out_rgb = vec3<f32>(0.0);

    if (u.mode == 0u) {
        let r = sqrt(px * px + py * py);
        let ang = atan2(py, px);
        let wave = sin(r * (9.5 * u.sc) - u.phase * 2.0 + sin(ang * 2.0) * 0.6);
        let env = exp(-r * 1.15) * u.amt;
        let shift = wave * env * 28.0 * u.spatial_scale;
        let ux = select(1.0, px / r, r > 1e-4);
        let uy = select(0.0, py / r, r > 1e-4);
        let sr = sample_rgba_bilinear(src_tex, xf + ux * shift * 1.35, yf + uy * shift * 1.35, w, h).r;
        let sg = sample_rgba_bilinear(src_tex, xf + ux * shift, yf + uy * shift, w, h).g;
        let sb = sample_rgba_bilinear(src_tex, xf + ux * shift * 0.65, yf + uy * shift * 0.65, w, h).b;
        let p_ang = r * (7.0 * u.sc) + u.phase + ang;
        let p_rgb = vec3<f32>(0.5 + 0.5 * sin(p_ang), 0.5 + 0.5 * sin(p_ang + 2.094), 0.5 + 0.5 * sin(p_ang + 4.188));
        let purity = u.amt * 0.55 * (0.25 + 0.75 * min(r, 1.0));
        let s_rgb = vec3<f32>(sr, sg, sb);
        out_rgb = clamp(s_rgb * (1.0 - purity * 0.45) + s_rgb * p_rgb * (purity * 1.1) + p_rgb * (0.14 * purity), vec3<f32>(0.0), vec3<f32>(1.0));
    } else if (u.mode == 1u) {
        let p_y = (vv - 0.5) * 2.0;
        let p_x = (uu - 0.5) * 2.0;
        let vert_scale = max(1.0 - min(u.amt / 0.78, 1.0), 0.008);
        let horiz_scale = select(1.0, max(1.0 - min((u.amt - 0.72) / 0.28, 1.0), 0.015), u.amt > 0.72);
        let sv = p_y / vert_scale;
        let su = p_x / horiz_scale;
        let beam_line = gauss(p_y / (0.012 + 0.035 * vert_scale)) * (1.0 - sstep(horiz_scale * 0.85, horiz_scale * 1.05, abs(p_x)));
        let center_dot = gauss(sqrt(p_x * p_x + p_y * p_y) / (0.025 + 0.045 * horiz_scale));
        let flash = u.amt * (0.75 * beam_line + 1.15 * center_dot * sstep(0.55, 0.95, u.amt));
        if (abs(su) <= 1.0 && abs(sv) <= 1.0) {
            let smp = sample_rgba_bilinear(src_tex, (su * 0.5 + 0.5) * (wf - 1.0), (sv * 0.5 + 0.5) * (hf - 1.0), w, h).rgb;
            out_rgb = clamp(smp * (1.0 + u.amt * 1.4) + vec3<f32>(1.0, 0.96, 1.05) * flash, vec3<f32>(0.0), vec3<f32>(1.0));
        } else {
            out_rgb = clamp(vec3<f32>(0.96, 0.98, 1.05) * flash, vec3<f32>(0.0), vec3<f32>(1.0));
        }
    } else if (u.mode == 2u) {
        let roll_off = rem_euclid_f32(u.t_norm * max(u.speed, 1.0) + u.amt * 0.5, 1.0);
        let rv = rem_euclid_f32(vv + roll_off, 1.0);
        let bar_h = 0.05 + u.amt * 0.07;
        if (rv < bar_h) {
            let edge = gauss((rv - bar_h * 0.5) / (bar_h * 0.35));
            let jn = ntsc_hash(gid.x / 2u, gid.y, u.seed + u.frame_index);
            let sync_pulse = select(0.0, 0.22 * u.amt, rv < bar_h * 0.25 && jn > 0.72);
            let vc = (0.02 + sync_pulse) * (1.0 - edge * 0.5);
            out_rgb = vec3<f32>(vc);
        } else {
            let mapped_v = (rv - bar_h) / max(1.0 - bar_h, 0.01);
            let edge_near = (1.0 - sstep(0.0, 0.08, rv - bar_h)) + sstep(0.92, 1.0, rv);
            let h_jit = (ntsc_hash(gid.y, u.frame_index, u.seed + 17u) - 0.5) * 22.0 * u.amt * edge_near * u.spatial_scale;
            out_rgb = sample_rgba_bilinear(src_tex, xf + h_jit, mapped_v * (hf - 1.0), w, h).rgb;
        }
    } else if (u.mode == 3u) {
        let hook = safe_pow(1.0 - sstep(0.0, 0.24, vv), 1.8) * 78.0 * u.amt * u.spatial_scale;
        let slip_slope = vv * wf * (0.28 * u.amt * u.sc) + (u.phase / TAU) * wf * u.amt;
        let tb_s = sin(vv * 6.0 * u.sc + u.phase);
        let tear_band = (tb_s * tb_s * tb_s * tb_s * tb_s) * 42.0 * u.amt * u.spatial_scale;
        let sx = rem_euclid_f32(xf + hook + slip_slope + tear_band, wf);
        out_rgb = sample_rgba_bilinear(src_tex, sx, yf, w, h).rgb;
    } else if (u.mode == 4u) {
        let base = sample_rgba_bilinear(src_tex, xf, yf, w, h).rgb;
        let step_d = (14.0 + 28.0 * u.sc) * u.amt * u.spatial_scale;
        let g1 = sample_rgba_bilinear(src_tex, xf - u.cos_a * step_d, yf - u.sin_a * step_d, w, h).rgb;
        let g2 = sample_rgba_bilinear(src_tex, xf - u.cos_a * step_d * 2.1, yf - u.sin_a * step_d * 2.1, w, h).rgb;
        let g3 = sample_rgba_bilinear(src_tex, xf - u.cos_a * step_d * 3.3, yf - u.sin_a * step_d * 3.3, w, h).rgb;
        let w1 = 0.44 * u.amt;
        let w2 = 0.24 * u.amt;
        let w3 = 0.12 * u.amt;
        let norm = 1.0 / (1.0 + w1 + w2 + w3);
        out_rgb = clamp((base + g1 * vec3<f32>(1.12, 0.95, 0.88) * w1 + g2 * vec3<f32>(0.90, 1.08, 1.15) * w2 + g3 * w3) * norm, vec3<f32>(0.0), vec3<f32>(1.0));
    } else if (u.mode == 5u) {
        let c = sample_rgba_bilinear(src_tex, xf, yf, w, h).rgb;
        let bang = vv * TAU * (2.5 * u.sc) + u.phase + u.rad;
        let ca = cos(bang);
        let sa = sin(bang);
        let k = 1.0 / 3.0;
        let sq = sqrt(1.0 / 3.0);
        let rot = clamp(vec3<f32>(
            c.r * (ca + (1.0 - ca) * k) + c.g * (k * (1.0 - ca) - sq * sa) + c.b * (k * (1.0 - ca) + sq * sa),
            c.r * (k * (1.0 - ca) + sq * sa) + c.g * (ca + (1.0 - ca) * k) + c.b * (k * (1.0 - ca) - sq * sa),
            c.r * (k * (1.0 - ca) - sq * sa) + c.g * (k * (1.0 - ca) + sq * sa) + c.b * (ca + (1.0 - ca) * k)
        ), vec3<f32>(0.0), vec3<f32>(1.0));
        let bt = vec3<f32>(0.5 + 0.5 * sin(bang), 0.5 + 0.5 * sin(bang + 2.094), 0.5 + 0.5 * sin(bang + 4.188));
        let lum = lum709(c);
        out_rgb = clamp(mix(c, rot * 0.72 + bt * (lum * 0.55), u.amt), vec3<f32>(0.0), vec3<f32>(1.0));
    } else {
        let grid = clamp(round(1.5 + u.sc * 1.4), 2.0, 5.0);
        let gu = uu * grid;
        let gv = vv * grid;
        let cx_i = u32(floor(gu));
        let cy_i = u32(floor(gv));
        let lu = fract(gu);
        let lv = fract(gv);
        let bezel = 0.045;
        if (lu < bezel || lu > 1.0 - bezel || lv < bezel || lv > 1.0 - bezel) {
            out_rgb = vec3<f32>(0.035, 0.038, 0.042);
        } else {
            let su = (lu - bezel) / (1.0 - 2.0 * bezel);
            let sv = (lv - bezel) / (1.0 - 2.0 * bezel);
            let h_gain = 0.84 + 0.32 * ntsc_hash(cx_i, cy_i, u.seed + 31u);
            let h_rgb = vec3<f32>(
                1.0 + (ntsc_hash(cx_i, cy_i, u.seed + 41u) - 0.5) * 0.28 * u.amt,
                1.0 + (ntsc_hash(cx_i, cy_i, u.seed + 53u) - 0.5) * 0.20 * u.amt,
                1.0 + (ntsc_hash(cx_i, cy_i, u.seed + 67u) - 0.5) * 0.32 * u.amt
            );
            let smp = sample_rgba_bilinear(src_tex, su * (wf - 1.0), sv * (hf - 1.0), w, h).rgb;
            let scan = 0.88 + 0.12 * cos(sv * 72.0 * PI);
            let gain = (1.0 - u.amt * 0.35 + u.amt * 0.35 * h_gain) * scan;
            out_rgb = clamp(smp * gain * h_rgb, vec3<f32>(0.0), vec3<f32>(1.0));
        }
    }

    textureStore(dst_tex, p, vec4<f32>(out_rgb, orig_a));
}
