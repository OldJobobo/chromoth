struct IoParams {
    width: u32,
    height: u32,
    mix_amount: f32,
    _pad: u32,
}

@group(0) @binding(0) var<uniform> io_params: IoParams;
@group(0) @binding(1) var src_hdr: texture_2d<f32>;
@group(0) @binding(2) var<storage, read_write> dst_packed: array<u32>;

@compute @workgroup_size(16, 16, 1)
fn pack_hdr_to_rgba8(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= io_params.width || gid.y >= io_params.height) {
        return;
    }
    let c = textureLoad(src_hdr, vec2<i32>(gid.xy), 0);
    let r = u32(clamp(round(c.r * 255.0), 0.0, 255.0));
    let g = u32(clamp(round(c.g * 255.0), 0.0, 255.0));
    let b = u32(clamp(round(c.b * 255.0), 0.0, 255.0));
    let a = u32(clamp(round(c.a * 255.0), 0.0, 255.0));
    let idx = gid.y * io_params.width + gid.x;
    dst_packed[idx] = r | (g << 8u) | (b << 16u) | (a << 24u);
}
