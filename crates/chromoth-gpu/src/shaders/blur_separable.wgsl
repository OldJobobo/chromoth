struct BlurParams {
    width: u32,
    height: u32,
    mode: u32,
    radius: u32,
    sigma: f32,
    threshold: f32,
    soft_knee: f32,
    gain: f32,
}

@group(0) @binding(0) var<uniform> params: BlurParams;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var dst_tex: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(16, 16, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= params.width || gid.y >= params.height) {
        return;
    }
    let w = i32(params.width);
    let h = i32(params.height);
    let p = vec2<i32>(gid.xy);

    if (params.mode == 2u) {
        let c = textureLoad(src_tex, p, 0);
        let luma = dot(c.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
        let lo = params.threshold;
        let hi = max(params.soft_knee, lo + 1e-4);
        let t = clamp((luma - lo) / (hi - lo), 0.0, 1.0);
        let k = t * t * (3.0 - 2.0 * t) * c.a * params.gain;
        textureStore(dst_tex, p, vec4<f32>(c.rgb * k, c.a));
        return;
    }

    if (params.mode == 6u) {
        let c = textureLoad(src_tex, p, 0);
        textureStore(dst_tex, p, vec4<f32>(c.rgb * c.a, c.a));
        return;
    }

    if (params.mode == 7u) {
        let c = textureLoad(src_tex, p, 0);
        let cov = max(c.a, 1e-4);
        let rgb = select(vec3<f32>(0.0), clamp(c.rgb / cov, vec3<f32>(0.0), vec3<f32>(1.0)), c.a > 1e-4);
        textureStore(dst_tex, p, vec4<f32>(rgb, c.a));
        return;
    }

    if (params.mode == 3u) {
        let r = max(f32(params.radius), 1.0);
        let taps = 48;
        var acc = vec4<f32>(0.0);
        var wsum = 0.0;
        let golden = 2.39996323;
        for (var i = 0; i < taps; i = i + 1) {
            let fi = (f32(i) + 0.5) / f32(taps);
            let rad = sqrt(fi) * r;
            let ang = f32(i) * golden;
            let sx = clamp(i32(round(f32(p.x) + cos(ang) * rad)), 0, w - 1);
            let sy = clamp(i32(round(f32(p.y) + sin(ang) * rad)), 0, h - 1);
            let s = textureLoad(src_tex, vec2<i32>(sx, sy), 0);
            let lum_boost = 1.0 + max(dot(s.rgb, vec3<f32>(0.299, 0.587, 0.114)) - 0.75, 0.0) * params.gain;
            let wt = s.a * lum_boost;
            acc += vec4<f32>(s.rgb * wt, s.a);
            wsum += wt;
        }
        let out_rgb = select(vec3<f32>(0.0), acc.rgb / wsum, wsum > 1e-5);
        textureStore(dst_tex, p, vec4<f32>(out_rgb, acc.a / f32(taps)));
        return;
    }

    if (params.mode == 4u || params.mode == 5u) {
        let rad = i32(min(params.radius, 512u));
        if (rad <= 0) {
            textureStore(dst_tex, p, textureLoad(src_tex, p, 0));
            return;
        }
        let step = max(1, rad / 48);
        var acc = vec4<f32>(0.0);
        var cnt = 0.0;
        for (var k = -rad; k <= rad; k = k + step) {
            let sp = select(
                vec2<i32>(p.x, clamp(p.y + k, 0, h - 1)),
                vec2<i32>(clamp(p.x + k, 0, w - 1), p.y),
                params.mode == 4u
            );
            acc += textureLoad(src_tex, sp, 0);
            cnt += 1.0;
        }
        textureStore(dst_tex, p, acc / max(cnt, 1.0));
        return;
    }

    let rad = i32(min(params.radius, 96u));
    if (rad <= 0) {
        textureStore(dst_tex, p, textureLoad(src_tex, p, 0));
        return;
    }
    let sigma = max(params.sigma, f32(rad) * 0.42);
    let inv2s2 = 1.0 / (2.0 * sigma * sigma);
    var acc_rgb = vec3<f32>(0.0);
    var acc_a = 0.0;
    var w_rgb = 0.0;
    var w_a = 0.0;
    for (var k = -rad; k <= rad; k = k + 1) {
        let g = exp(-f32(k * k) * inv2s2);
        let sp = select(
            vec2<i32>(p.x, clamp(p.y + k, 0, h - 1)),
            vec2<i32>(clamp(p.x + k, 0, w - 1), p.y),
            params.mode == 0u
        );
        let c = textureLoad(src_tex, sp, 0);
        let pa = g * c.a;
        acc_rgb += c.rgb * pa;
        w_rgb += pa;
        acc_a += c.a * g;
        w_a += g;
    }
    let out_rgb = select(vec3<f32>(0.0), acc_rgb / w_rgb, w_rgb > 1e-5);
    let out_a = select(0.0, acc_a / w_a, w_a > 1e-5);
    textureStore(dst_tex, p, vec4<f32>(out_rgb, out_a));
}
