struct AnamorphicParams {
    width: u32,
    height: u32,
    pass_mode: u32,
    flare_tint_mode: u32,
    flare: f32,
    flare_thresh: f32,
    mist: f32,
    ts: f32,
    focus_y: f32,
    iris: f32,
    iris_max_open: f32,
    flags: u32,
}

@group(0) @binding(0) var<uniform> params: AnamorphicParams;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var aux1_tex: texture_2d<f32>;
@group(0) @binding(3) var aux2_tex: texture_2d<f32>;
@group(0) @binding(4) var aux3_tex: texture_2d<f32>;
@group(0) @binding(5) var dst_tex: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(16, 16, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= params.width || gid.y >= params.height) {
        return;
    }
    let p = vec2<i32>(gid.xy);

    if (params.pass_mode == 0u) {
        let c = textureLoad(src_tex, p, 0);
        if (c.a <= 1e-4) {
            textureStore(dst_tex, p, vec4<f32>(0.0));
            return;
        }
        let premul = c.rgb * c.a;
        let l = lum709(premul);
        let lf = textureLoad(aux1_tex, p, 0).rgb;
        let l_local = lum709(lf);
        let thresh = clamp(params.flare_thresh, 0.15, 0.98);
        let abs_gate = sstep(thresh - 0.06, min(thresh + 0.16, 1.0), l);
        let prominence = min(0.35 + 1.45 * max(l - l_local * 0.78, 0.0), 1.0);
        let k = abs_gate * prominence * c.a;
        textureStore(dst_tex, p, vec4<f32>(premul * k, c.a));
        return;
    }

    if (params.pass_mode == 1u) {
        let a = textureLoad(aux1_tex, p, 0).rgb;
        let b = textureLoad(aux2_tex, p, 0).rgb;
        textureStore(dst_tex, p, vec4<f32>(a * 0.55 + b * 0.95, 1.0));
        return;
    }

    let c0 = textureLoad(src_tex, p, 0);
    if (c0.a <= 1e-4) {
        textureStore(dst_tex, p, c0);
        return;
    }
    let wf = max(f32(params.width), 1.0);
    let hf = max(f32(params.height), 1.0);
    let min_d = min(wf, hf);
    let xf = f32(gid.x);
    let yf = f32(gid.y);
    let v = yf / hf;
    var rgb = clamp(c0.rgb, vec3<f32>(0.0), vec3<f32>(1.0));

    if ((params.flags & 1u) != 0u) {
        let blur_mask = sstep(0.12, 0.44, abs(v - params.focus_y)) * params.ts;
        let bpx = textureLoad(aux1_tex, p, 0).rgb;
        rgb = mix(rgb, bpx, blur_mask);
    }

    if ((params.flags & 2u) != 0u) {
        let mpx = textureLoad(aux2_tex, p, 0).rgb;
        let k = params.mist * 0.46;
        rgb = vec3<f32>(
            soft_screen(rgb.r, mpx.r * k),
            soft_screen(rgb.g, mpx.g * k),
            soft_screen(rgb.b, mpx.b * k)
        );
    }

    if ((params.flags & 4u) != 0u) {
        let fpx = textureLoad(aux3_tex, p, 0).rgb;
        let fl = lum709(fpx);
        let gain = params.flare * 1.10;
        var sr: vec3<f32>;
        if (params.flare_tint_mode == 2u) {
            sr = fpx * gain;
        } else if (params.flare_tint_mode == 1u) {
            sr = vec3<f32>(1.00, 0.60, 0.18) * (fl * gain);
        } else {
            sr = vec3<f32>(0.22, 0.56, 1.00) * (fl * gain);
        }
        rgb = vec3<f32>(
            soft_screen(rgb.r, sr.r),
            soft_screen(rgb.g, sr.g),
            soft_screen(rgb.b, sr.b)
        );
    }

    if (params.iris < 0.999) {
        let px = (2.0 * xf - wf) / min_d;
        let py = (2.0 * yf - hf) / min_d;
        let r = sqrt(px * px + py * py);
        let ang = atan2(py, px);
        let sector = TAU / 9.0;
        let open_r = params.iris * params.iris_max_open;
        let pivot = 0.27 + 0.74 * params.iris;
        let local_a = rem_euclid_f32(ang - pivot, sector) - 0.5 * sector;
        let poly_d = r * cos(local_a) - open_r;
        if (poly_d > -0.02) {
            let blade_mask = sstep(-0.018, 0.012, poly_d);
            let circum = max(open_r / cos(0.5 * sector), 1e-4);
            let turn = acos(clamp(open_r / max(r, circum), 0.0, 1.0)) - 0.5 * sector;
            let sweep = (ang - pivot - turn - 0.13 * max(r - circum, 0.0)) / sector;
            let leaf_x = rem_euclid_f32(sweep, 1.0);
            let leaf_id = floor(sweep);
            let sheen = 0.5 + 0.5 * cos(leaf_id * 0.698 + 0.62);
            let lip = sstep(0.006, 0.065, leaf_x);
            let metal = vec3<f32>(0.032 + 0.095 * sheen, 0.042 + 0.105 * sheen, 0.052 + 0.112 * sheen) * (0.72 + 0.28 * lip);
            let rim_glint = exp(-abs(poly_d) * 95.0) * 0.16;
            rgb = mix(rgb, metal + vec3<f32>(rim_glint), blade_mask);
        }
    }

    textureStore(dst_tex, p, vec4<f32>(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), c0.a));
}
