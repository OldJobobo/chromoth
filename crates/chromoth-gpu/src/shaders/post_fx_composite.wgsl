struct GlowCompParams {
    width: u32,
    height: u32,
    mode: u32,
    _pad: u32,
    gain: f32,
    _p1: f32,
    _p2: f32,
    _p3: f32,
}

@group(0) @binding(0) var<uniform> u: GlowCompParams;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var aux1_tex: texture_2d<f32>;
@group(0) @binding(3) var aux2_tex: texture_2d<f32>;
@group(0) @binding(4) var aux3_tex: texture_2d<f32>;
@group(0) @binding(5) var dst_tex: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(16, 16, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= u.width || gid.y >= u.height) {
        return;
    }
    let p = vec2<i32>(gid.xy);
    let src = textureLoad(src_tex, p, 0);
    if (u.mode == 0u) {
        let b1 = textureLoad(aux1_tex, p, 0).rgb;
        let b2 = textureLoad(aux2_tex, p, 0).rgb;
        let b3 = textureLoad(aux3_tex, p, 0).rgb;
        let glow = (b1 * 0.45 + b2 * 0.35 + b3 * 0.30) * u.gain;
        let added = clamp(src.rgb + glow * (vec3<f32>(1.0) - src.rgb * 0.35), vec3<f32>(0.0), vec3<f32>(1.0));
        textureStore(dst_tex, p, vec4<f32>(added, src.a));
    } else {
        let bl = textureLoad(aux1_tex, p, 0).rgb;
        let sharp = clamp(src.rgb + (src.rgb - bl) * u.gain, vec3<f32>(0.0), vec3<f32>(1.0));
        textureStore(dst_tex, p, vec4<f32>(sharp, src.a));
    }
}
