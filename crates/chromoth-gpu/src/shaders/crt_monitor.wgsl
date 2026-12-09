struct CrtMonitorParams {
    width: u32,
    height: u32,
    _p0: u32,
    _p1: u32,
    bul: f32,
    yaw: f32,
    pitch: f32,
    s_size: f32,
    phos: f32,
    fringe: f32,
    scans: f32,
    r_bar: f32,
    roll_phase: f32,
    _f1: f32,
    _f2: f32,
    _f3: f32,
}

@group(0) @binding(0) var<uniform> u: CrtMonitorParams;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var dst_tex: texture_storage_2d<rgba16float, write>;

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
        textureStore(dst_tex, p, vec4<f32>(4.0 / 255.0, 4.0 / 255.0, 5.0 / 255.0, orig_a));
        return;
    }
    let sc_p = 1.0 / denom;
    let pu = (sx * sc_p / max(cos(u.yaw), 0.35)) / u.s_size;
    let pv = (sy * sc_p / max(cos(u.pitch), 0.35)) / u.s_size;
    let r2 = pu * pu + pv * pv;
    let warp = 1.0 + u.bul * 0.24 * r2;
    let cu = pu * warp;
    let cv = pv * warp;

    let cu2 = cu * cu;
    let cv2 = cv * cv;
    let bx = cu2 * cu2 * cu2;
    let by = cv2 * cv2 * cv2;
    let bezel_r = safe_pow(bx + by, 1.0 / 6.0);
    if (bezel_r > 1.02 || abs(cu) > 1.02 || abs(cv) > 1.02) {
        let rim_glint = gauss((bezel_r - 1.05) / 0.045) * (0.04 + 0.08 * clamp((-pu - pv) * 0.5 + 0.5, 0.0, 1.0));
        textureStore(dst_tex, p, vec4<f32>(
            clamp(0.022 + rim_glint * 0.85, 0.0, 1.0),
            clamp(0.024 + rim_glint * 0.90, 0.0, 1.0),
            clamp(0.028 + rim_glint, 0.0, 1.0),
            orig_a
        ));
        return;
    }

    let edge_mask = 1.0 - sstep(0.955, 1.015, bezel_r);
    let f_off = r2 * u.fringe * 0.022;
    let sr = sample_rgba_bilinear(src_tex, ((cu + pu * f_off) * 0.5 + 0.5) * (wf - 1.0), ((cv + pv * f_off) * 0.5 + 0.5) * (hf - 1.0), w, h).r;
    let sg = sample_rgba_bilinear(src_tex, (cu * 0.5 + 0.5) * (wf - 1.0), (cv * 0.5 + 0.5) * (hf - 1.0), w, h).g;
    let sb = sample_rgba_bilinear(src_tex, ((cu - pu * f_off) * 0.5 + 0.5) * (wf - 1.0), ((cv - pv * f_off) * 0.5 + 0.5) * (hf - 1.0), w, h).b;
    let lum = lum709(vec3<f32>(sr, sg, sb));

    let scan_pos = (cv * 0.5 + 0.5) * u.scans;
    let scan_d = abs(rem_euclid_f32(scan_pos, 1.0) - 0.5) * 2.0;
    let beam_env = 1.0 - sstep(0.32 + lum * 0.36, 0.96, scan_d);
    let scan_mul = 1.0 - u.phos * 0.52 * (1.0 - beam_env);

    let triad_pos = rem_euclid_f32((cu * 0.5 + 0.5) * (u.scans * 1.35), 1.0);
    let tr = 0.72 + 0.58 * gauss((triad_pos - 0.167) / 0.22);
    let tg = 0.72 + 0.58 * gauss((triad_pos - 0.500) / 0.22);
    let tb = 0.72 + 0.58 * gauss((triad_pos - 0.833) / 0.22);
    let ph_rgb = vec3<f32>(sr, sg, sb) * (vec3<f32>(1.0 - u.phos * 0.45) + vec3<f32>(tr, tg, tb) * (u.phos * 0.45));

    var hum = 1.0;
    if (u.r_bar > 1e-4) {
        let bar_y = rem_euclid_f32((cv * 0.5 + 0.5) - u.roll_phase, 1.0);
        hum = 1.0 - u.r_bar * 0.46 * gauss(abs(bar_y - 0.5) / 0.13);
    }

    let gx_r = (pu + 0.48) * 1.15;
    let gy_r = (pv + 0.46) * 1.55;
    let glass_refl = gauss(sqrt(gx_r * gx_r + gy_r * gy_r) / 0.42) * (0.04 + 0.08 * u.bul);
    let vig = (1.0 - (0.14 + 0.22 * u.bul) * min(r2 * 0.45, 1.0)) * edge_mask;
    let gain = scan_mul * hum * vig * (1.0 + u.phos * 0.24);
    let out_rgb = clamp(ph_rgb * gain + vec3<f32>(1.0, 1.02, 1.08) * (glass_refl * edge_mask), vec3<f32>(0.0), vec3<f32>(1.0));
    textureStore(dst_tex, p, vec4<f32>(out_rgb, orig_a));
}
