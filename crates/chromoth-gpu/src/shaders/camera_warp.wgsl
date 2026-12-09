struct CameraWarpParams {
    width: u32,
    height: u32,
    inv_zoom: f32,
    sin_r: f32,
    cos_r: f32,
    pan_x_px: f32,
    pan_y_px: f32,
    _pad: f32,
}

@group(0) @binding(0) var<uniform> params: CameraWarpParams;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var dst_tex: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(16, 16, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= params.width || gid.y >= params.height) {
        return;
    }
    let w = i32(params.width);
    let h = i32(params.height);
    let cx = 0.5 * f32(params.width);
    let cy = 0.5 * f32(params.height);
    let dx = f32(gid.x) - cx;
    let dy = f32(gid.y) - cy;
    let rx = (dx * params.cos_r - dy * params.sin_r) * params.inv_zoom + cx + params.pan_x_px;
    let ry = (dx * params.sin_r + dy * params.cos_r) * params.inv_zoom + cy + params.pan_y_px;
    let c = sample_rgba_bilinear(src_tex, rx, ry, w, h);
    textureStore(dst_tex, vec2<i32>(gid.xy), c);
}
