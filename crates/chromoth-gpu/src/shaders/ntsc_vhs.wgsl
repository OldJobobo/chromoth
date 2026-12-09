struct NtscParams {
    width: u32,
    height: u32,
    pass_mode: u32,
    stepped: u32,
    bleed: f32,
    ring: f32,
    crawl: f32,
    jitter: f32,
    head: f32,
    snow_amt: f32,
    curve: f32,
    comets: f32,
    phase: f32,
    subcarrier_step: f32,
    spatial_scale: f32,
    res_scale: f32,
    i_radius: u32,
    q_radius: u32,
    chroma_lag: i32,
    head_rows: u32,
    seam_h: u32,
    tear_center: i32,
    dc_step: u32,
    d1: u32,
    d2: u32,
    _p0: u32,
    _p1: u32,
    _p2: u32,
}

@group(0) @binding(0) var<uniform> u: NtscParams;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var dst_tex: texture_storage_2d<rgba16float, write>;

fn rgb_to_yiq(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        0.299 * c.r + 0.587 * c.g + 0.114 * c.b,
        0.5959 * c.r - 0.2746 * c.g - 0.3213 * c.b,
        0.2115 * c.r - 0.5227 * c.g + 0.3112 * c.b
    );
}

fn yiq_to_rgb(yiq: vec3<f32>) -> vec3<f32> {
    return clamp(vec3<f32>(
        yiq.x + 0.9563 * yiq.y + 0.6210 * yiq.z,
        yiq.x - 0.2721 * yiq.y - 0.6474 * yiq.z,
        yiq.x - 1.1070 * yiq.y + 1.7046 * yiq.z
    ), vec3<f32>(0.0), vec3<f32>(1.0));
}

@compute @workgroup_size(16, 16, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= u.width || gid.y >= u.height) {
        return;
    }
    let w = i32(u.width);
    let h = i32(u.height);
    let p = vec2<i32>(gid.xy);
    let x = i32(gid.x);
    let y = i32(gid.y);
    let xf = f32(gid.x);
    let yf = f32(gid.y);

    if (u.pass_mode == 0u) {
        let yf_n = yf / u.spatial_scale;
        let vhs_row = u32(max(floor(yf_n), 0.0));
        var shift_x = 0.0;
        if (u.jitter > 0.001) {
            let slow_wave = sin(yf_n * 0.024 + u.phase) * 2.2 + sin(yf_n * 0.071 - u.phase * 2.0) * 1.1;
            let line_noise = (ntsc_hash(vhs_row, u.stepped, 101u) - 0.5) * 3.6;
            let dist_tear = f32(abs(y - u.tear_center));
            let tear_env = max(1.0 - dist_tear / (14.0 * u.res_scale), 0.0);
            let tear_kick = tear_env * tear_env * (ntsc_hash(vhs_row, u.stepped, 211u) - 0.35) * 18.0;
            shift_x += (slow_wave + line_noise + tear_kick) * u.jitter * u.res_scale;
        }
        if (u.head > 0.001 && gid.y + u.head_rows >= u.height) {
            let from_bottom = u.height - 1u - gid.y;
            let norm = 1.0 - (f32(from_bottom) / f32(max(u.head_rows, 1u)));
            let pull = (norm * norm * 24.0 + (ntsc_hash(vhs_row, u.stepped, 307u) - 0.5) * 6.0) * u.head * u.res_scale;
            shift_x += pull;
        }
        let sx = clamp(xf - shift_x, 0.0, f32(w - 1));
        let x0 = i32(floor(sx));
        let x1 = min(x0 + 1, w - 1);
        let fx = sx - f32(x0);
        let p0 = textureLoad(src_tex, vec2<i32>(x0, y), 0);
        let p1 = textureLoad(src_tex, vec2<i32>(x1, y), 0);
        let rgb = mix(p0.rgb, p1.rgb, fx);
        let yiq = rgb_to_yiq(rgb);
        let alpha_orig = textureLoad(src_tex, p, 0).a;
        textureStore(dst_tex, p, vec4<f32>(yiq, alpha_orig));
        return;
    }

    if (u.pass_mode == 1u) {
        let yf_n = yf / u.spatial_scale;
        let xf_n = xf / u.spatial_scale;
        let vhs_row = u32(max(floor(yf_n), 0.0));
        let vhs_col = u32(max(floor(xf_n), 0.0));
        let yiq0 = textureLoad(src_tex, p, 0);
        var yv = yiq0.x;
        var iv = yiq0.y;
        var qv = yiq0.z;

        if (u.i_radius > 0u) {
            let cx = clamp(x - u.chroma_lag, 0, w - 1);
            let il = max(cx - i32(u.i_radius), 0);
            let ir = min(cx + i32(u.i_radius), w - 1);
            let ql = max(cx - i32(u.q_radius), 0);
            let qr = min(cx + i32(u.q_radius), w - 1);
            let i_span = max(ir - il, 1);
            let i_step = max(i_span / 24, 1);
            var sum_i = 0.0;
            var cnt_i = 0.0;
            for (var xi = il; xi <= ir; xi = xi + i_step) {
                sum_i += textureLoad(src_tex, vec2<i32>(xi, y), 0).y;
                cnt_i += 1.0;
            }
            let ib = sum_i / max(cnt_i, 1.0);

            let q_span = max(qr - ql, 1);
            let q_step = max(q_span / 28, 1);
            var sum_q = 0.0;
            var cnt_q = 0.0;
            for (var xq = ql; xq <= qr; xq = xq + q_step) {
                sum_q += textureLoad(src_tex, vec2<i32>(xq, y), 0).z;
                cnt_q += 1.0;
            }
            let qb = sum_q / max(cnt_q, 1.0);
            iv = mix(iv, ib, u.bleed * 0.85);
            qv = mix(qv, qb, u.bleed * 0.92);
        }

        if (u.ring > 0.001) {
            let xl1 = max(x - i32(u.d1), 0);
            let xr1 = min(x + i32(u.d1), w - 1);
            let xl2 = max(x - i32(u.d2), 0);
            let xr2 = min(x + i32(u.d2), w - 1);
            let avg1 = 0.5 * (textureLoad(src_tex, vec2<i32>(xl1, y), 0).x + textureLoad(src_tex, vec2<i32>(xr1, y), 0).x);
            let avg2 = 0.5 * (textureLoad(src_tex, vec2<i32>(xl2, y), 0).x + textureLoad(src_tex, vec2<i32>(xr2, y), 0).x);
            let overshoot = (yv - avg1) * 0.52 - (yv - avg2) * 0.24;
            yv = clamp(yv + overshoot * u.ring, 0.0, 1.0);
        }

        if (u.crawl > 0.001) {
            let xm = max(x - i32(u.dc_step), 0);
            let xp = min(x + i32(u.dc_step), w - 1);
            let sm = textureLoad(src_tex, vec2<i32>(xm, y), 0);
            let sp = textureLoad(src_tex, vec2<i32>(xp, y), 0);
            let c_edge = abs(sp.y - sm.y) + abs(sp.z - sm.z) + abs(sp.x - sm.x) * 0.55;
            if (c_edge > 0.025) {
                let carrier = sin(xf_n * (PI * 0.5) + yf_n * (PI * 0.5) + u.subcarrier_step);
                let mod_amt = min(c_edge * 1.6, 1.0) * u.crawl;
                yv = clamp(yv + carrier * 0.14 * mod_amt, 0.0, 1.0);
                iv += carrier * 0.10 * mod_amt;
                qv -= carrier * 0.08 * mod_amt;
            }
        }

        if (u.head > 0.001 && gid.y + u.head_rows >= u.height) {
            let from_bottom = u.height - 1u - gid.y;
            if (from_bottom + u.seam_h >= u.head_rows) {
                let head_static = u.head * 0.55;
                let h_n = ntsc_hash(vhs_col, vhs_row, u.stepped + 509u);
                if (h_n > 0.62) {
                    yv = clamp(yv + (h_n - 0.5) * head_static, 0.0, 1.0);
                    iv *= 0.25;
                    qv *= 0.25;
                }
            }
        }

        if (u.snow_amt > 0.005) {
            let dropout_active = u.snow_amt > 0.02 && ntsc_hash(vhs_row, u.stepped, 419u) < u.snow_amt * 0.055;
            let dropout_start = u32(ntsc_hash(vhs_row, u.stepped, 431u) * f32(u.width));
            let dropout_len = u32((6.0 + ntsc_hash(vhs_row, u.stepped, 443u) * 38.0) * u.res_scale);
            let dropout_bright = ntsc_hash(vhs_row, u.stepped, 457u) > 0.35;
            if (dropout_active && gid.x >= dropout_start && gid.x < dropout_start + dropout_len) {
                let t = f32(gid.x - dropout_start) / f32(max(dropout_len, 1u));
                let env = pow(max(1.0 - t, 0.0), 0.6);
                if (dropout_bright) {
                    yv = clamp(yv + env * (0.55 + u.snow_amt * 0.45), 0.0, 1.0);
                    iv *= 1.0 - env * 0.8;
                    qv *= 1.0 - env * 0.8;
                } else {
                    yv *= 1.0 - env * 0.85;
                }
            } else if (yv > 0.015 || u.snow_amt > 0.35) {
                let gate = select(min(yv * 5.0, 1.0), max((u.snow_amt - 0.35) / 0.65, min(yv * 5.0, 1.0)), u.snow_amt > 0.35);
                let n = (ntsc_hash(vhs_col, vhs_row, u.stepped + 613u) - 0.5) * 0.16 * u.snow_amt * gate;
                yv = clamp(yv + n, 0.0, 1.0);
            }
        }

        if (u.comets > 0.001) {
            let comet_step = max(2.75 * u.res_scale, 1.0);
            var best_comet = 0.0;
            var best_decay = 0.0;
            for (var k = 1; k <= 16; k = k + 1) {
                let back = i32(round(f32(k) * comet_step));
                if (back > x) {
                    break;
                }
                let xk = x - back;
                let xk_prev = max(xk - i32(u.d1), 0);
                let yk = textureLoad(src_tex, vec2<i32>(xk, y), 0).x;
                let edge = yk - textureLoad(src_tex, vec2<i32>(xk_prev, y), 0).x;
                if (yk > 0.52 && edge > 0.14) {
                    let trigger = ntsc_hash(vhs_row, u32(max(floor(f32(xk) / u.spatial_scale), 0.0)), u.stepped + 733u);
                    if (trigger < 0.25 + 0.70 * u.comets) {
                        let t_c = f32(k) / 16.0;
                        let decay = exp(-t_c * (3.6 - 1.5 * u.comets));
                        let strength = min((edge - 0.14) * 2.4, 1.0) * u.comets * decay;
                        if (strength > best_comet) {
                            best_comet = strength;
                            best_decay = t_c;
                        }
                    }
                }
            }
            if (best_comet > 0.005) {
                let core = clamp(1.0 - best_decay * 2.2, 0.0, 1.0);
                yv = clamp(yv + best_comet * (0.72 + 0.28 * core), 0.0, 1.0);
                iv += best_comet * 0.34 * (1.0 - core * 0.75);
                qv += best_comet * 0.14 * (1.0 - core * 0.75);
            }
        }

        let rgb = yiq_to_rgb(vec3<f32>(yv, iv, qv));
        textureStore(dst_tex, p, vec4<f32>(rgb, yiq0.a));
        return;
    }

    let wf = max(f32(u.width - 1u), 1.0);
    let hf = max(f32(u.height - 1u), 1.0);
    let k = u.curve * 0.18;
    let scan_depth = u.curve * 0.28;
    let vig_strength = u.curve * 0.42;
    let scan_div = max(u.spatial_scale, 1.0);
    let uu = (xf / wf) * 2.0 - 1.0;
    let vv = (yf / hf) * 2.0 - 1.0;
    let r2 = uu * uu + vv * vv;
    let sc_v = 1.0 + k * r2;
    let su = uu * sc_v;
    let sv = vv * sc_v;
    let orig_a = textureLoad(src_tex, p, 0).a;
    if (abs(su) > 1.0 || abs(sv) > 1.0) {
        textureStore(dst_tex, p, vec4<f32>(0.0, 0.0, 0.0, orig_a));
        return;
    }
    let sx = (su * 0.5 + 0.5) * wf;
    let sy = (sv * 0.5 + 0.5) * hf;
    let rgb = sample_rgb_bilinear(src_tex, sx, sy, w, h);
    let edge_x = min(1.0 - abs(su), 1.0);
    let edge_y = min(1.0 - abs(sv), 1.0);
    let bezel = sqrt(min(edge_x * 16.0, 1.0) * min(edge_y * 16.0, 1.0));
    let vig = (1.0 - vig_strength * min(r2 * 0.42, 1.0)) * bezel;
    let scan_wave = 0.5 + 0.5 * cos((yf / scan_div) * PI);
    let scan_mul = 1.0 - scan_depth * (1.0 - scan_wave);
    let lum = lum709(rgb);
    let eff_scan = scan_mul + (1.0 - scan_mul) * lum * 0.45;
    let gain = eff_scan * vig * (1.0 + u.curve * 0.08);
    textureStore(dst_tex, p, vec4<f32>(clamp(rgb * gain, vec3<f32>(0.0), vec3<f32>(1.0)), orig_a));
}
