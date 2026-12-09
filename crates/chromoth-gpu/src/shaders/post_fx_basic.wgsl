struct BasicFxParams {
    width: u32,
    height: u32,
    op: u32,
    mode: u32,
    p0: f32,
    p1: f32,
    p2: f32,
    p3: f32,
    p4: f32,
    p5: f32,
    p6: f32,
    p7: f32,
}

@group(0) @binding(0) var<uniform> u: BasicFxParams;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var dst_tex: texture_storage_2d<rgba16float, write>;

fn disp_value_noise(x: f32, y: f32, seed: u32) -> f32 {
    let ix = i32(floor(x));
    let iy = i32(floor(y));
    let fx = x - f32(ix);
    let fy = y - f32(iy);
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let a = ntsc_hash(bitcast<u32>(ix), bitcast<u32>(iy), seed);
    let b = ntsc_hash(bitcast<u32>(ix + 1), bitcast<u32>(iy), seed);
    let c = ntsc_hash(bitcast<u32>(ix), bitcast<u32>(iy + 1), seed);
    let d = ntsc_hash(bitcast<u32>(ix + 1), bitcast<u32>(iy + 1), seed);
    let top = a + (b - a) * ux;
    let bot = c + (d - c) * ux;
    return (top + (bot - top) * uy) * 2.0 - 1.0;
}

fn sample_ramp_5(s0: vec3<f32>, s1: vec3<f32>, s2: vec3<f32>, s3: vec3<f32>, s4: vec3<f32>, t: f32) -> vec3<f32> {
    let x = clamp(t, 0.0, 1.0) * 4.0;
    let idx = min(i32(floor(x)), 3);
    let f = x - f32(idx);
    if (idx == 0) { return mix(s0, s1, f); }
    if (idx == 1) { return mix(s1, s2, f); }
    if (idx == 2) { return mix(s2, s3, f); }
    return mix(s3, s4, f);
}

@compute @workgroup_size(16, 16, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= u.width || gid.y >= u.height) {
        return;
    }
    let w = i32(u.width);
    let h = i32(u.height);
    let p = vec2<i32>(gid.xy);
    let c0 = textureLoad(src_tex, p, 0);
    let xf = f32(gid.x);
    let yf = f32(gid.y);

    if (u.op == 0u) {
        let cx = f32(u.width) * 0.5;
        let cy = f32(u.height) * 0.5;
        let dx_n = (xf - cx) / max(cx, 1.0);
        let dy_n = (yf - cy) / max(cy, 1.0);
        let sx = u.p0 + dx_n * u.p2;
        let sy = u.p1 + dy_n * u.p2;
        let r = sample_rgb_bilinear(src_tex, xf + sx, yf + sy, w, h).r;
        let g = c0.g;
        let b = sample_rgb_bilinear(src_tex, xf - sx, yf - sy, w, h).b;
        let out_rgb = mix(c0.rgb, vec3<f32>(r, g, b), u.p3);
        textureStore(dst_tex, p, vec4<f32>(out_rgb, c0.a));
        return;
    }

    if (u.op == 1u) {
        let tr = vec3<f32>(u.p0, u.p1, u.p2);
        var blended = c0.rgb;
        if (u.mode == 0u) {
            let lum = lum709(c0.rgb);
            blended = tr * (lum * 1.4);
        } else if (u.mode == 1u) {
            blended = c0.rgb * tr;
        } else if (u.mode == 2u) {
            blended = vec3<f32>(1.0) - (vec3<f32>(1.0) - c0.rgb) * (vec3<f32>(1.0) - tr);
        } else {
            blended = vec3<f32>(
                overlay_ch(c0.r, tr.r),
                overlay_ch(c0.g, tr.g),
                overlay_ch(c0.b, tr.b)
            );
        }
        let out_rgb = mix(c0.rgb, clamp(blended, vec3<f32>(0.0), vec3<f32>(1.0)), u.p3);
        textureStore(dst_tex, p, vec4<f32>(out_rgb, c0.a));
        return;
    }

    if (u.op == 2u) {
        let lum = lum709(c0.rgb);
        let void_gate = select(1.0, clamp((lum - 0.012) / 0.045, 0.0, 1.0), u.p4 > 0.5);
        if (void_gate <= 1e-4) {
            textureStore(dst_tex, p, c0);
            return;
        }
        let temp_raw = clamp((lum - 0.5) * u.p1 + 0.5 + u.p0 * 0.5, 0.0, 1.0);
        var mapped = vec3<f32>(0.0);
        if (u.mode == 0u) {
            mapped = sample_ramp_5(
                vec3<f32>(0.04, 0.02, 0.18), vec3<f32>(0.36, 0.05, 0.56),
                vec3<f32>(0.82, 0.14, 0.24), vec3<f32>(0.99, 0.62, 0.06),
                vec3<f32>(1.00, 0.98, 0.88), temp_raw
            );
        } else if (u.mode == 1u) {
            mapped = sample_ramp_5(
                vec3<f32>(0.02, 0.04, 0.24), vec3<f32>(0.02, 0.58, 0.92),
                vec3<f32>(0.14, 0.92, 0.36), vec3<f32>(0.98, 0.94, 0.12),
                vec3<f32>(0.98, 0.14, 0.16), temp_raw
            );
        } else if (u.mode == 2u) {
            mapped = sample_ramp_5(
                vec3<f32>(0.03, 0.04, 0.06), vec3<f32>(0.24, 0.30, 0.38),
                vec3<f32>(0.86, 0.90, 0.94), vec3<f32>(0.82, 1.00, 0.26),
                vec3<f32>(1.00, 1.00, 1.00), temp_raw
            );
        } else if (u.mode == 3u) {
            mapped = sample_ramp_5(
                vec3<f32>(0.02, 0.04, 0.14), vec3<f32>(0.08, 0.24, 0.72),
                vec3<f32>(0.18, 0.82, 0.96), vec3<f32>(0.98, 0.66, 0.42),
                vec3<f32>(1.00, 0.96, 0.78), temp_raw
            );
        } else {
            let fold = abs(sin(temp_raw * TAU));
            mapped = clamp(vec3<f32>(
                fold * 1.15,
                abs(sin(temp_raw * TAU + 1.1)) * 0.95,
                abs(cos(temp_raw * TAU + 2.3)) * 1.1
            ), vec3<f32>(0.0), vec3<f32>(1.0));
        }
        if (u.p2 > 0.01) {
            let band_pos = fract(temp_raw * 9.0);
            let edge = clamp((0.06 - min(band_pos, 1.0 - band_pos)) / 0.06, 0.0, 1.0);
            let line_v = edge * u.p2;
            mapped *= (1.0 - line_v * 0.72);
        }
        let eff = u.p3 * void_gate;
        let out_rgb = clamp(mix(c0.rgb, mapped, eff), vec3<f32>(0.0), vec3<f32>(1.0));
        textureStore(dst_tex, p, vec4<f32>(out_rgb, c0.a));
        return;
    }

    if (u.op == 3u) {
        let cx = f32(u.width) * 0.5;
        let cy = f32(u.height) * 0.5;
        var dx = 0.0;
        var dy = 0.0;
        var flute_spec = 0.0;
        if (u.mode == 0u) {
            let uu = (xf - cx) * u.p5 + (yf - cy) * u.p4;
            let fphase = rem_euclid_f32(uu / u.p1 + u.p3 / TAU, 1.0);
            let lens = sin(fphase * TAU - PI);
            let off = lens * u.p1 * u.p0 * 0.62;
            let a_diff = abs(fphase - 0.5);
            flute_spec = a_diff * a_diff * a_diff * a_diff * 0.35 * u.p0;
            dx = off * u.p5;
            dy = off * u.p4;
        } else if (u.mode == 1u) {
            let inv_s = 1.0 / (u.p1 * 1.4);
            let ox = cos(u.p3) * 0.65;
            let oy = sin(u.p3) * 0.65;
            let n1 = disp_value_noise(xf * inv_s + ox, yf * inv_s + oy, 31u);
            let n2 = disp_value_noise(xf * inv_s - oy + 11.4, yf * inv_s + ox - 5.2, 73u);
            let amp = u.p1 * u.p0 * 0.85;
            dx = n1 * amp;
            dy = n2 * amp;
        } else if (u.mode == 2u) {
            let rx = xf - cx;
            let ry = yf - cy;
            let r = max(sqrt(rx * rx + ry * ry), 1.0);
            let wave = sin(r / u.p1 * TAU - u.p3);
            let amp = wave * u.p1 * u.p0 * 0.36;
            dx = (rx / r) * amp;
            dy = (ry / r) * amp;
        } else {
            let rx = xf - cx;
            let ry = yf - cy;
            let r = sqrt(rx * rx + ry * ry);
            let sectors = clamp(round(u.p2 / 6.0), 3.0, 16.0);
            let wedge = TAU / sectors;
            var theta = rem_euclid_f32(atan2(ry, rx) + u.p6 + u.p3 * 0.25, wedge);
            if (theta > wedge * 0.5) {
                theta = wedge - theta;
            }
            let kx = cx + r * cos(theta - u.p6);
            let ky = cy + r * sin(theta - u.p6);
            dx = (kx - xf) * u.p0;
            dy = (ky - yf) * u.p0;
        }
        var col = vec3<f32>(0.0);
        if (u.p7 > 0.01) {
            let spread = 1.0 + u.p7 * 0.45;
            let cr = sample_rgb_bilinear(src_tex, xf + dx * spread, yf + dy * spread, w, h).r;
            let cg = sample_rgb_bilinear(src_tex, xf + dx, yf + dy, w, h).g;
            let cb = sample_rgb_bilinear(src_tex, xf + dx / spread, yf + dy / spread, w, h).b;
            col = vec3<f32>(cr, cg, cb);
        } else {
            col = sample_rgb_bilinear(src_tex, xf + dx, yf + dy, w, h);
        }
        if (flute_spec > 0.002) {
            let lum = lum709(col);
            let boost = flute_spec * min(lum * 2.4, 1.0);
            col = clamp(col + vec3<f32>(boost), vec3<f32>(0.0), vec3<f32>(1.0));
        }
        textureStore(dst_tex, p, vec4<f32>(col, c0.a));
        return;
    }

    let lum = lum709(c0.rgb);
    let t = clamp((lum - (u.p0 - u.p1)) / (2.0 * u.p1), 0.0, 1.0);
    let mask = t * t * (3.0 - 2.0 * t);
    var emit = vec3<f32>(0.0);
    if (mask > 1e-4) {
        if (u.p2 > 0.5) {
            emit = vec3<f32>(u.p3, u.p4, u.p5) * (mask * lum);
        } else {
            emit = c0.rgb * mask;
        }
    }
    textureStore(dst_tex, p, vec4<f32>(emit, c0.a));
}
