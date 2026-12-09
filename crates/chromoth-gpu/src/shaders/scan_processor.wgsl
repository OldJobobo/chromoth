struct ScanProcessorParams {
    width: u32,
    height: u32,
    is_vertical: u32,
    n_lines: u32,
    color_mode: u32,
    max_ahead: i32,
    _p0: u32,
    _p1: u32,
    yaw: f32,
    pitch: f32,
    line_step: f32,
    beam_w: f32,
    halo_w: f32,
    disp_gain: f32,
    glow: f32,
    occ: f32,
    bg_k: f32,
    _f1: f32,
    _f2: f32,
    _f3: f32,
    stops: array<vec4<f32>, 5>,
}

@group(0) @binding(0) var<uniform> u: ScanProcessorParams;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var dst_tex: texture_storage_2d<rgba16float, write>;

fn sample_5stop_sp(t: f32) -> vec3<f32> {
    let x = clamp(t, 0.0, 1.0) * 4.0;
    let idx = min(i32(floor(x)), 3);
    let f = x - f32(idx);
    return mix(u.stops[idx].rgb, u.stops[idx + 1].rgb, f);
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
    let orig_a = textureLoad(src_tex, p, 0).a;
    let sx = (f32(gid.x) / max(wf - 1.0, 1.0)) * 2.0 - 1.0;
    let sy = (f32(gid.y) / max(hf - 1.0, 1.0)) * 2.0 - 1.0;

    let ty = tan(u.yaw) * 0.58;
    let tp = tan(u.pitch) * 0.58;
    let denom = 1.0 - (sx * ty + sy * tp) / 2.6;
    if (denom <= 0.12) {
        textureStore(dst_tex, p, vec4<f32>(0.0, 0.0, 0.0, orig_a));
        return;
    }
    let sc_p = 1.0 / denom;
    let pu = sx * sc_p / max(cos(u.yaw), 0.35);
    let pv = sy * sc_p / max(cos(u.pitch), 0.35);
    if (abs(pu) > 1.04 || abs(pv) > 1.04) {
        textureStore(dst_tex, p, vec4<f32>(0.0, 0.0, 0.0, orig_a));
        return;
    }

    let along = select(pu, pv, u.is_vertical != 0u);
    let across = select(pv, pu, u.is_vertical != 0u);
    var acc = vec3<f32>(0.0);
    if (u.bg_k > 1e-4 && abs(pu) <= 1.0 && abs(pv) <= 1.0) {
        let u_tex = clamp((pu * 0.5 + 0.5) * (wf - 1.0), 0.0, wf - 1.0);
        let v_tex = clamp((pv * 0.5 + 0.5) * (hf - 1.0), 0.0, hf - 1.0);
        acc = sample_rgba_bilinear(src_tex, u_tex, v_tex, w, h).rgb * (u.bg_k * 0.35);
    }

    let k_center = i32(floor((across + 1.0) / u.line_step - 0.5));
    let k_min = max(k_center - 2, 0);
    let k_max = min(k_center + u.max_ahead, i32(u.n_lines) - 1);
    var horizon = 9.0;

    for (var k = k_max; k >= k_min; k = k - 1) {
        let base_k = -1.0 + (f32(k) + 0.5) * u.line_step;
        var sx_k = 0.0;
        var sy_k = 0.0;
        if (u.is_vertical != 0u) {
            sx_k = clamp((base_k * 0.5 + 0.5) * (wf - 1.0), 0.0, wf - 1.0);
            sy_k = clamp((along * 0.5 + 0.5) * (hf - 1.0), 0.0, hf - 1.0);
        } else {
            sx_k = clamp((along * 0.5 + 0.5) * (wf - 1.0), 0.0, wf - 1.0);
            sy_k = clamp((base_k * 0.5 + 0.5) * (hf - 1.0), 0.0, hf - 1.0);
        }
        let smp = sample_rgba_bilinear(src_tex, sx_k, sy_k, w, h);
        let lum = lum709(smp.rgb) * smp.a;
        let proj = base_k - lum * u.disp_gain;
        let vis = select(1.0, 1.0 - u.occ, proj > horizon);
        if (proj < horizon) {
            horizon = proj;
        }
        let dist = abs(across - proj);
        if (dist < u.halo_w * 3.0) {
            let core = gauss(dist / u.beam_w);
            let halo = gauss(dist / u.halo_w) * 0.28 * u.glow;
            let energy = (core + halo) * vis * (0.20 + 0.95 * lum);
            var col = smp.rgb;
            if (u.color_mode == 1u) {
                let hot = clamp(lum * 1.15, 0.0, 1.0);
                col = vec3<f32>(0.18 + 0.82 * hot * hot, 0.78 + 0.22 * hot, 0.94 + 0.06 * hot);
            } else if (u.color_mode == 2u) {
                col = sample_5stop_sp(lum);
            }
            acc += col * energy;
        }
    }

    let out_rgb = clamp(max(acc, vec3<f32>(0.0)) / (vec3<f32>(1.0) + max(acc, vec3<f32>(0.0)) * 0.42), vec3<f32>(0.0), vec3<f32>(1.0));
    textureStore(dst_tex, p, vec4<f32>(out_rgb, orig_a));
}
