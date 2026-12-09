struct FilmStockParams {
    width: u32,
    height: u32,
    stock: u32,
    gate: u32,
    halation: f32,
    grain: f32,
    weave_dx: f32,
    weave_dy: f32,
    flicker: f32,
    inv_s: f32,
    split_w: f32,
    flags: u32,
    shadow_r: f32,
    shadow_g: f32,
    shadow_b: f32,
    frame_seed: u32,
    highlight_r: f32,
    highlight_g: f32,
    highlight_b: f32,
    lut_size: f32,
    dom_min_r: f32,
    dom_min_g: f32,
    dom_min_b: f32,
    _pad0: f32,
    dom_max_r: f32,
    dom_max_g: f32,
    dom_max_b: f32,
    _pad1: f32,
}

@group(0) @binding(0) var<uniform> params: FilmStockParams;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var hal_tex: texture_2d<f32>;
@group(0) @binding(3) var lut_tex: texture_3d<f32>;
@group(0) @binding(4) var lut_sampler: sampler;
@group(0) @binding(5) var dst_tex: texture_storage_2d<rgba16float, write>;

fn grade_film_stock(rgb_in: vec3<f32>, stock: u32) -> vec3<f32> {
    var r = rgb_in.r;
    var g = rgb_in.g;
    var b = rgb_in.b;
    let l = lum709(rgb_in);
    if (stock == 1u) {
        let cr = clamp(r, 0.0, 1.0);
        let cg = clamp(g, 0.0, 1.0);
        let cb = clamp(b, 0.0, 1.0);
        r = cr * 0.55 + (cr * cr * (3.0 - 2.0 * cr)) * 0.45;
        g = cg * 0.55 + (cg * cg * (3.0 - 2.0 * cg)) * 0.45;
        b = cb * 0.55 + (cb * cb * (3.0 - 2.0 * cb)) * 0.45;
        let hi = sstep(0.45, 0.95, l);
        let sh = 1.0 - sstep(0.05, 0.50, l);
        return clamp(vec3<f32>(
            r * (1.0 + 0.09 * hi - 0.08 * sh) + 0.015 * hi,
            g * (1.0 + 0.02 * hi + 0.03 * sh),
            b * (1.0 - 0.10 * hi + 0.09 * sh) + 0.018 * sh
        ), vec3<f32>(0.0), vec3<f32>(1.0));
    }
    if (stock == 2u) {
        let sh = 1.0 - sstep(0.04, 0.58, l);
        let hi = sstep(0.55, 0.96, l);
        return clamp(vec3<f32>(
            r * (0.94 + 0.14 * hi - 0.10 * sh),
            g * (1.02 + 0.03 * sh),
            b * (1.08 + 0.14 * sh - 0.08 * hi) + 0.024 * sh
        ), vec3<f32>(0.0), vec3<f32>(1.0));
    }
    if (stock == 3u) {
        let lift = 0.035;
        r = lift + r * 0.90;
        g = lift + g * 0.95;
        b = lift + b * 0.92;
        let nl = lum709(vec3<f32>(r, g, b));
        return clamp(vec3<f32>(
            nl + (r - nl) * 0.84,
            nl + (g - nl) * 0.84 + 0.014 * (1.0 - nl),
            nl + (b - nl) * 0.84 + 0.012 * (1.0 - nl)
        ), vec3<f32>(0.0), vec3<f32>(1.0));
    }
    if (stock == 4u) {
        let cl = clamp(l, 0.0, 1.0);
        let lr = cl * 0.20 + (cl * cl * (3.0 - 2.0 * cl)) * 0.80;
        let cr = clamp(r, 0.0, 1.0);
        let cg = clamp(g, 0.0, 1.0);
        let cb = clamp(b, 0.0, 1.0);
        let sr = cr * 0.20 + (cr * cr * (3.0 - 2.0 * cr)) * 0.80;
        let sg = cg * 0.20 + (cg * cg * (3.0 - 2.0 * cg)) * 0.80;
        let sb = cb * 0.20 + (cb * cb * (3.0 - 2.0 * cb)) * 0.80;
        return clamp(vec3<f32>(
            lr + (sr - lr) * 0.36,
            lr + (sg - lr) * 0.36,
            lr + (sb - lr) * 0.36
        ), vec3<f32>(0.0), vec3<f32>(1.0));
    }
    if (stock == 5u) {
        let red_rec = clamp(r * 0.85 + g * 0.15, 0.0, 1.0);
        let cyan_rec = clamp(g * 0.55 + b * 0.45, 0.0, 1.0);
        return clamp(vec3<f32>(
            red_rec * 1.06,
            cyan_rec * 0.92 + red_rec * 0.12,
            cyan_rec * 0.96
        ), vec3<f32>(0.0), vec3<f32>(1.0));
    }
    if (stock == 6u) {
        let mono = clamp(r * 0.32 + g * 0.54 + b * 0.14, 0.0, 1.0);
        let s = mono * mono * (3.0 - 2.0 * mono);
        let v = clamp(mono * 0.30 + s * 0.70, 0.0, 1.0);
        return clamp(vec3<f32>(v * 1.01, v, v * 0.96), vec3<f32>(0.0), vec3<f32>(1.0));
    }
    return rgb_in;
}

fn apply_film_gate_rgb(rgb_in: vec3<f32>, u: f32, v: f32, aspect: f32, gate: u32) -> vec3<f32> {
    var rgb = rgb_in;
    if (gate == 1u || gate == 2u || gate == 3u) {
        var target_ar = aspect;
        if (gate == 1u) { target_ar = 2.39; }
        else if (gate == 2u) { target_ar = 1.85; }
        else if (gate == 3u) { target_ar = 1.37; }
        let hx = select(0.5, 0.5 * (target_ar / aspect), aspect > target_ar);
        let hy = select(0.5 * (aspect / target_ar), 0.5, aspect > target_ar);
        let px = abs(u - 0.5);
        let py = abs(v - 0.5);
        let corner_r = 0.014;
        let qx = max(px - (hx - corner_r), 0.0);
        let qy = max(py - (hy - corner_r), 0.0);
        let d = sqrt(qx * qx + qy * qy) - corner_r;
        let gate_mask = 1.0 - sstep(-0.002, 0.003, d);
        return rgb * gate_mask;
    }
    if (gate == 4u || gate == 5u) {
        let dual = gate == 5u;
        let margin_l = 0.088;
        let margin_r = select(0.024, 0.088, dual);
        let in_left = u < margin_l;
        let in_right = dual && u > (1.0 - margin_r);
        if (in_left || in_right) {
            let base_cell = vec3<f32>(0.055, 0.045, 0.038);
            let su = select((1.0 - u) / margin_r, u / margin_l, in_left);
            let perfs = select(4.0, 6.0, dual);
            let sv = rem_euclid_f32(v * perfs + 0.5, 1.0) - 0.5;
            let px = abs(su - 0.48) - 0.21;
            let py = abs(sv) - 0.22;
            let qx = max(px, 0.0);
            let qy = max(py, 0.0);
            let d_hole = sqrt(qx * qx + qy * qy) + min(max(px, py), 0.0) - 0.06;
            let is_hole = 1.0 - sstep(-0.015, 0.015, d_hole);
            let keycode = sstep(0.84, 0.90, su) * (1.0 - sstep(0.92, 0.97, su)) * 0.28;
            return base_cell + vec3<f32>(is_hole * 0.86 + keycode * 0.95, is_hole * 0.84 + keycode * 0.58, is_hole * 0.78 + keycode * 0.16);
        } else {
            let gx = (u - margin_l) / (1.0 - margin_l - margin_r);
            let dx = max(abs(gx - 0.5) - 0.485, 0.0);
            let dy = max(abs(v - 0.5) - 0.485, 0.0);
            let d_corner = sqrt(dx * dx + dy * dy) - 0.015;
            let gate_mask = 1.0 - sstep(-0.002, 0.004, d_corner);
            return rgb * gate_mask;
        }
    }
    return rgb;
}

@compute @workgroup_size(16, 16, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= params.width || gid.y >= params.height) {
        return;
    }
    let w = i32(params.width);
    let h = i32(params.height);
    let wf = max(f32(params.width), 1.0);
    let hf = max(f32(params.height), 1.0);
    let xf = f32(gid.x);
    let yf = f32(gid.y);
    let u = xf / wf;
    let v = yf / hf;
    let p = vec2<i32>(gid.xy);

    if ((params.flags & 8u) != 0u) {
        let cur = textureLoad(src_tex, p, 0);
        if (cur.a <= 1e-3) {
            textureStore(dst_tex, p, cur);
            return;
        }
        let gated = apply_film_gate_rgb(cur.rgb, u, v, wf / hf, params.gate);
        textureStore(dst_tex, p, vec4<f32>(gated, cur.a));
        return;
    }

    let has_weave = abs(params.weave_dx) > 1e-4 || abs(params.weave_dy) > 1e-4;
    var base: vec4<f32>;
    if (has_weave) {
        base = sample_rgba_bilinear(src_tex, xf + params.weave_dx, yf + params.weave_dy, w, h);
    } else {
        base = textureLoad(src_tex, p, 0);
    }
    if (base.a <= 1e-3) {
        textureStore(dst_tex, p, vec4<f32>(0.0));
        return;
    }

    var rgb = grade_film_stock(base.rgb, params.stock);

    if ((params.flags & 4u) != 0u && params.lut_size >= 2.0) {
        let dmin = vec3<f32>(params.dom_min_r, params.dom_min_g, params.dom_min_b);
        let dmax = vec3<f32>(params.dom_max_r, params.dom_max_g, params.dom_max_b);
        let norm = clamp((rgb - dmin) / max(dmax - dmin, vec3<f32>(1e-5)), vec3<f32>(0.0), vec3<f32>(1.0));
        let uvw = (norm * (params.lut_size - 1.0) + 0.5) / params.lut_size;
        rgb = textureSampleLevel(lut_tex, lut_sampler, uvw, 0.0).rgb;
    }

    if (params.split_w > 1e-4 && ((params.flags & 3u) != 0u)) {
        let l = lum709(rgb);
        if ((params.flags & 1u) != 0u) {
            let sw = (1.0 - sstep(0.05, 0.55, l)) * params.split_w * 0.42;
            let sc = vec3<f32>(params.shadow_r, params.shadow_g, params.shadow_b);
            rgb = rgb * (1.0 - sw) + (rgb * 0.45 + sc * 0.55) * sw;
        }
        if ((params.flags & 2u) != 0u) {
            let hw = sstep(0.42, 0.95, l) * params.split_w * 0.42;
            let hc = vec3<f32>(params.highlight_r, params.highlight_g, params.highlight_b);
            rgb = rgb * (1.0 - hw) + (rgb * 0.50 + hc * 0.50) * hw;
        }
    }

    if (params.halation > 1e-4) {
        let hpx = textureLoad(hal_tex, p, 0).rgb;
        let hl = lum709(hpx);
        if (hl > 1e-4) {
            let boost = params.halation * 0.92;
            rgb = vec3<f32>(
                soft_screen(rgb.r, hl * boost * 0.88),
                soft_screen(rgb.g, hl * boost * 0.24),
                soft_screen(rgb.b, hl * boost * 0.05)
            );
        }
    }

    if (params.grain > 1e-4) {
        let nx = xf * params.inv_s;
        let ny = yf * params.inv_s;
        let l = lum709(rgb);
        let mid_weight = sqrt(max(4.0 * l * (1.0 - l), 0.0)) * sstep(0.015, 0.08, l);
        let fine = hash_2i(i32(floor(nx)), i32(floor(ny)), params.frame_seed) - 0.5;
        let clump = value_noise_2d(nx * 0.48, ny * 0.48, params.frame_seed + 41u) - 0.5;
        let g_val = (fine * 0.58 + clump * 0.42) * params.grain * 0.26 * (0.28 + 0.72 * mid_weight);
        rgb = clamp(rgb * params.flicker + vec3<f32>(g_val * 1.04, g_val, g_val * 0.95), vec3<f32>(0.0), vec3<f32>(1.0));
    } else {
        rgb = clamp(rgb * params.flicker, vec3<f32>(0.0), vec3<f32>(1.0));
    }

    if (params.gate != 0u) {
        rgb = apply_film_gate_rgb(rgb, u, v, wf / hf, params.gate);
    }

    textureStore(dst_tex, p, vec4<f32>(rgb, base.a));
}
