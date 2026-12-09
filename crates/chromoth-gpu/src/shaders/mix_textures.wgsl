struct MixParams {
    width: u32,
    height: u32,
    mix_amount: f32,
    _pad: u32,
}

@group(0) @binding(0) var<uniform> params: MixParams;
@group(0) @binding(1) var dry_tex: texture_2d<f32>;
@group(0) @binding(2) var wet_tex: texture_2d<f32>;
@group(0) @binding(3) var dst_tex: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(16, 16, 1)
fn mix_textures(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= params.width || gid.y >= params.height) {
        return;
    }
    let p = vec2<i32>(gid.xy);
    let d = textureLoad(dry_tex, p, 0);
    let w = textureLoad(wet_tex, p, 0);
    textureStore(dst_tex, p, mix(d, w, clamp(params.mix_amount, 0.0, 1.0)));
}
