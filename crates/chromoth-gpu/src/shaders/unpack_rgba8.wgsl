struct IoParams {
    width: u32,
    height: u32,
    mix_amount: f32,
    _pad: u32,
}

@group(0) @binding(0) var<uniform> io_params: IoParams;
@group(0) @binding(1) var<storage, read> src_packed: array<u32>;
@group(0) @binding(2) var dst_hdr: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(16, 16, 1)
fn unpack_rgba8_to_hdr(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= io_params.width || gid.y >= io_params.height) {
        return;
    }
    let idx = gid.y * io_params.width + gid.x;
    let p = src_packed[idx];
    let r = f32(p & 0xFFu) / 255.0;
    let g = f32((p >> 8u) & 0xFFu) / 255.0;
    let b = f32((p >> 16u) & 0xFFu) / 255.0;
    let a = f32((p >> 24u) & 0xFFu) / 255.0;
    textureStore(dst_hdr, vec2<i32>(gid.xy), vec4<f32>(r, g, b, a));
}
