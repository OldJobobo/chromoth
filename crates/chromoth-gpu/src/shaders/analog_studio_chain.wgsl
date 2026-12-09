struct AnalogChainParams {
    width: u32,
    height: u32,
    pass_mode: u32,
    has_prev: u32,
    frame_index: u32,
    delay_px: u32,
    d_edge: u32,
    _p0: u32,
    light: f32,
    lag: f32,
    outline: f32,
    col_mix: f32,
    copies: f32,
    comets: f32,
    lines: f32,
    exp_gain: f32,
    aperture: f32,
    bokeh_r: f32,
    phase: f32,
    spatial_scale: f32,
    stops: array<vec4<f32>, 5>,
}

@group(0) @binding(0) var<uniform> u: AnalogChainParams;
@group(0) @binding(1) var cur_tex: texture_2d<f32>;
@group(0) @binding(2) var aux_tex: texture_2d<f32>;
@group(0) @binding(3) var dst_tex: texture_storage_2d<rgba16float, write>;

fn sample_5stop_ac(t: f32) -> vec3<f32> {
    let x = clamp(t, 0.0, 1.0) * 4.0;
    let idx = min(i32(floor(x)), 3);
    let f = x - f32(idx);
    return mix(u.stops[idx].rgb, u.stops[idx + 1].rgb, f);
}

fn sample_vid_row(fx: f32, y: i32, w: i32) -> vec3<f32> {
    let cx = clamp(fx, 0.0, f32(w - 1));
    let x0 = i32(floor(cx));
    let x1 = min(x0 + 1, w - 1);
    let t = cx - f32(x0);
    let a = textureLoad(cur_tex, vec2<i32>(x0, y), 0).rgb;
    let b = textureLoad(cur_tex, vec2<i32>(x1, y), 0).rgb;
    return mix(a, b, t);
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
    let p = vec2<i32>(gid.xy);
    let xf = f32(gid.x);
    let yf = f32(gid.y);

    if (u.pass_mode == 0u) {
        let c0 = textureLoad(cur_tex, p, 0);
        var col = c0.rgb * u.light;
        col = col / (vec3<f32>(1.0) + col * 0.35);
        if (u.lag > 0.005) {
            if (u.has_prev != 0u) {
                let pr = textureLoad(aux_tex, p, 0).rgb;
                let p_lum = lum709(pr);
                let asym = u.lag * (0.28 + 0.72 * sstep(0.15, 0.85, p_lum));
                let peak = max(col, pr * asym);
                col = peak * 0.72 + mix(col, pr, asym) * 0.28;
            } else {
                let smear_step = max(3.5 * u.spatial_scale, 1.0);
                var trail = vec3<f32>(0.0);
                var wt = u.lag * 0.55;
                for (var k = 1; k <= 6; k = k + 1) {
                    let sx = clamp(xf - f32(k) * smear_step, 0.0, wf - 1.0);
                    let smp = sample_rgba_bilinear(cur_tex, sx, yf, w, h).rgb;
                    let hi = sstep(0.35, 0.92, lum709(smp)) * wt;
                    trail = max(trail, smp * (hi * u.light));
                    wt *= u.lag * 0.85;
                }
                col = min(col + trail * 0.55, vec3<f32>(1.8));
            }
        }
        textureStore(dst_tex, p, vec4<f32>(col, c0.a));
        return;
    }

    if (u.pass_mode == 1u) {
        let y = p.y;
        let x = p.x;
        let row_u = u32(max(floor(yf / u.spatial_scale), 0.0));
        var slip = 0.0;
        if (u.copies > 0.01) {
            let n = (ntsc_hash(row_u, u.frame_index, 811u) - 0.5) * 2.4 + sin(yf / u.spatial_scale * 0.045 + u.phase) * 1.4;
            slip = n * u.copies * 0.85 * u.spatial_scale;
        }
        let chroma_lag = u.copies * 2.2 * u.spatial_scale;
        let base_c = sample_vid_row(xf - slip, y, w);
        let orig_a = textureLoad(cur_tex, p, 0).a;
        let luma = clamp(lum709(base_c), 0.0, 1.5);

        var edge_boost = 0.0;
        if (u.outline > 1e-4) {
            let dl = sample_vid_row(xf - slip - f32(u.delay_px), y, w);
            edge_boost = min(abs(luma - lum709(dl)) * 2.6, 1.2) * u.outline;
        }

        var col = base_c;
        if (u.col_mix > 1e-4) {
            let level_t = clamp(luma * 0.92 + edge_boost * 0.35, 0.0, 1.0);
            let banded = floor(level_t * 5.0) / 4.0 * 0.45 + level_t * 0.55;
            col = mix(col, sample_5stop_ac(banded), u.col_mix);
        }
        if (edge_boost > 1e-4) {
            col += vec3<f32>(0.65, 0.72, 0.80) * edge_boost;
        }
        if (chroma_lag > 0.25) {
            let lag_c = sample_vid_row(xf - slip - chroma_lag, y, w);
            let w_lag = clamp(u.copies * 0.08, 0.0, 0.52);
            col.r = mix(col.r, lag_c.r, w_lag * 0.7);
            col.b = mix(col.b, lag_c.b, w_lag);
        }

        if (u.comets > 0.005) {
            let comet_step = max(2.8 * u.spatial_scale, 1.0);
            var best_c = 0.0;
            var best_t = 0.0;
            for (var k = 1; k <= 14; k = k + 1) {
                let back = i32(round(f32(k) * comet_step));
                if (back > x) { break; }
                let xk = x - back;
                let xk_prev = max(xk - i32(u.d_edge), 0);
                let yk = lum709(textureLoad(cur_tex, vec2<i32>(xk, y), 0).rgb);
                let yp = lum709(textureLoad(cur_tex, vec2<i32>(xk_prev, y), 0).rgb);
                let edge = yk - yp;
                if (yk > 0.48 && edge > 0.14) {
                    let trig = ntsc_hash(row_u, u32(max(floor(f32(xk) / u.spatial_scale), 0.0)), u.frame_index + 919u);
                    if (trig < 0.28 + 0.68 * u.comets) {
                        let tc = f32(k) / 14.0;
                        let dec = exp(-tc * (3.4 - 1.4 * u.comets));
                        let st = min((edge - 0.14) * 2.5, 1.0) * u.comets * dec;
                        if (st > best_c) {
                            best_c = st;
                            best_t = tc;
                        }
                    }
                }
            }
            if (best_c > 0.005) {
                let core = clamp(1.0 - best_t * 2.0, 0.0, 1.0);
                col += vec3<f32>(1.15 + 0.35 * core, 0.28 + 0.92 * core, 0.22 + 0.88 * core) * best_c;
            }
        }

        let scan_pos = (yf / hf) * u.lines;
        let scan_d = abs(rem_euclid_f32(scan_pos, 1.0) - 0.5) * 2.0;
        let lum_c = clamp(lum709(col), 0.0, 2.0);
        let beam = 1.0 - sstep(0.28 + min(lum_c, 1.0) * 0.42, 0.96, scan_d);
        let scan_mul = 0.26 + 0.94 * beam;
        textureStore(dst_tex, p, vec4<f32>(col * (scan_mul * u.exp_gain), orig_a));
        return;
    }

    let c0 = textureLoad(cur_tex, p, 0);
    var res = c0.rgb;
    if (u.bokeh_r >= 0.75) {
        var acc = vec3<f32>(0.0);
        for (var i = 0; i < 32; i = i + 1) {
            let r = sqrt((f32(i) + 0.5) / 32.0) * u.bokeh_r;
            let ang = f32(i) * 2.3999632;
            let sx = i32(round(clamp(xf + cos(ang) * r, 0.0, wf - 1.0)));
            let sy = i32(round(clamp(yf + sin(ang) * r, 0.0, hf - 1.0)));
            acc += textureLoad(cur_tex, vec2<i32>(sx, sy), 0).rgb;
        }
        let b_mix = clamp(0.35 + 0.65 * u.aperture, 0.0, 1.0);
        res = mix(c0.rgb, acc / 32.0, b_mix);
    }
    let out_rgb = clamp(max(res, vec3<f32>(0.0)) / (vec3<f32>(1.0) + max(res, vec3<f32>(0.0)) * 0.48), vec3<f32>(0.0), vec3<f32>(1.0));
    textureStore(dst_tex, p, vec4<f32>(out_rgb, c0.a));
}
