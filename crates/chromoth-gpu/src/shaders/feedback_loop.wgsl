struct FeedbackParams {
    width: u32,
    height: u32,
    has_prev: u32,
    blend_mode: u32,
    decay: f32,
    zoom_inv: f32,
    rot_rad: f32,
    hue_rad: f32,
    phase: f32,
    _p0: f32,
    _p1: f32,
    _p2: f32,
}

@group(0) @binding(0) var<uniform> u: FeedbackParams;
@group(0) @binding(1) var cur_tex: texture_2d<f32>;
@group(0) @binding(2) var prev_tex: texture_2d<f32>;
@group(0) @binding(3) var dst_tex: texture_storage_2d<rgba16float, write>;

fn rotate_hue_rgb(rgb: vec3<f32>, ang: f32) -> vec3<f32> {
    if (abs(ang) < 1e-4) {
        return rgb;
    }
    let s = sin(ang);
    let c = cos(ang);
    let k = 1.0 / 3.0;
    let sq = sqrt(1.0 / 3.0);
    let m00 = c + (1.0 - c) * k;
    let m01 = k * (1.0 - c) - sq * s;
    let m02 = k * (1.0 - c) + sq * s;
    let m10 = k * (1.0 - c) + sq * s;
    let m11 = c + (1.0 - c) * k;
    let m12 = k * (1.0 - c) - sq * s;
    let m20 = k * (1.0 - c) - sq * s;
    let m21 = k * (1.0 - c) + sq * s;
    let m22 = c + (1.0 - c) * k;
    return clamp(vec3<f32>(
        rgb.r * m00 + rgb.g * m01 + rgb.b * m02,
        rgb.r * m10 + rgb.g * m11 + rgb.b * m12,
        rgb.r * m20 + rgb.g * m21 + rgb.b * m22
    ), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn blend_comp(a: vec3<f32>, b: vec3<f32>, mode: u32) -> vec3<f32> {
    if (mode == 0u) { return b; }
    if (mode == 1u) { return a * b; }
    if (mode == 2u) { return vec3<f32>(1.0) - (vec3<f32>(1.0) - a) * (vec3<f32>(1.0) - b); }
    if (mode == 3u) { return vec3<f32>(overlay_ch(a.r, b.r), overlay_ch(a.g, b.g), overlay_ch(a.b, b.b)); }
    if (mode == 4u) { return abs(a - b); }
    return a + b - 2.0 * a * b;
}

@compute @workgroup_size(16, 16, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= u.width || gid.y >= u.height) {
        return;
    }
    let w = i32(u.width);
    let h = i32(u.height);
    let wf = f32(u.width);
    let hf = f32(u.height);
    let cx = wf * 0.5;
    let cy = hf * 0.5;
    let p = vec2<i32>(gid.xy);
    let cur_v = textureLoad(cur_tex, p, 0);
    let dx = f32(gid.x) - cx;
    let dy = f32(gid.y) - cy;

    if (u.has_prev != 0u) {
        let sr = sin(u.rot_rad);
        let cr = cos(u.rot_rad);
        let sx = cx + (dx * cr - dy * sr) * u.zoom_inv;
        let sy = cy + (dx * sr + dy * cr) * u.zoom_inv;
        var fb = vec3<f32>(0.0);
        if (sx >= 0.0 && sx < wf && sy >= 0.0 && sy < hf) {
            fb = rotate_hue_rgb(sample_rgb_bilinear(prev_tex, sx, sy, w, h), u.hue_rad);
        }
        let mixed = blend_comp(cur_v.rgb, fb * u.decay, u.blend_mode);
        let eff = select(1.0, u.decay, u.blend_mode == 0u);
        let out_rgb = clamp(mix(cur_v.rgb, mixed, eff), vec3<f32>(0.0), vec3<f32>(1.0));
        textureStore(dst_tex, p, vec4<f32>(out_rgb, cur_v.a));
        return;
    }

    var acc = cur_v.rgb;
    var w_tap = u.decay;
    for (var tap = 1u; tap <= 5u; tap = tap + 1u) {
        let tf = f32(tap);
        let zt = pow(u.zoom_inv, tf);
        let rt = u.rot_rad * tf + u.phase * 0.08 * tf;
        let sr = sin(rt);
        let cr = cos(rt);
        let sx = cx + (dx * cr - dy * sr) * zt;
        let sy = cy + (dx * sr + dy * cr) * zt;
        if (sx >= 0.0 && sx < wf && sy >= 0.0 && sy < hf) {
            let smp = rotate_hue_rgb(sample_rgb_bilinear(cur_tex, sx, sy, w, h), u.hue_rad * tf);
            let mixed = blend_comp(acc, smp * w_tap, u.blend_mode);
            let eff = select(0.85, w_tap * 0.55, u.blend_mode == 0u);
            acc = clamp(mix(acc, mixed, eff), vec3<f32>(0.0), vec3<f32>(1.0));
        }
        w_tap *= u.decay;
    }
    textureStore(dst_tex, p, vec4<f32>(acc, cur_v.a));
}
