struct OpticsScuffParams {
    width: u32,
    height: u32,
    op: u32,
    mode: u32,
    seed: u32,
    step_px: u32,
    _p0: u32,
    _p1: u32,
    f0: f32,
    f1: f32,
    f2: f32,
    f3: f32,
    f4: f32,
    f5: f32,
    f6: f32,
    f7: f32,
    f8: f32,
    f9: f32,
    f10: f32,
    f11: f32,
}

@group(0) @binding(0) var<uniform> u: OpticsScuffParams;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var dst_tex: texture_storage_2d<rgba16float, write>;

fn spectral_sensitivity(nm: f32) -> vec3<f32> {
    let vr = (nm - 610.0) / 42.0;
    let vg = (nm - 546.0) / 36.0;
    let vb = (nm - 454.0) / 24.0;
    let violet = 0.14 * gauss((nm - 423.0) / 20.0);
    let env = sstep(388.0, 416.0, nm) * (1.0 - sstep(688.0, 717.0, nm));
    return vec3<f32>(
        (exp(-0.5 * vr * vr) + violet) * env,
        exp(-0.5 * vg * vg) * env,
        exp(-0.5 * vb * vb) * env
    );
}

fn stress_dipole(vx: f32, vy: f32) -> vec2<f32> {
    let r = vx * vx + vy * vy + 0.018;
    let inv = abs(vx) / (r * r);
    return vec2<f32>((vx * vx - vy * vy) * inv, (2.0 * vx * vy) * inv);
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
    let min_d = min(wf, hf);
    let p = vec2<i32>(gid.xy);
    let c0 = textureLoad(src_tex, p, 0);
    if (c0.a <= 1e-4) {
        textureStore(dst_tex, p, c0);
        return;
    }
    let xf = f32(gid.x);
    let yf = f32(gid.y);
    let px = (2.0 * xf - wf) / min_d;
    let py = (2.0 * yf - hf) / min_d;

    if (u.op == 0u) {
        let cx = 0.5 * wf;
        let cy = 0.5 * hf;
        let max_r = max(sqrt(cx * cx + cy * cy), 1.0);
        var disp_x = 0.0;
        var disp_y = 0.0;
        var cdx = 0.0;
        var cdy = 0.0;
        var spec_hi = 0.0;
        var seam_shade = 1.0;

        if (u.mode == 0u) {
            let uu = (xf - cx) * u.f4 + (yf - cy) * u.f3;
            let lane = rem_euclid_f32(uu / u.f0, 1.0) - 0.5;
            let slope = lane * 1.15;
            let nz = sqrt(max(1.0 - (slope * 0.72) * (slope * 0.72), 0.25));
            let refr_offset = (slope / nz) * u.f0 * (0.20 + 0.92 * u.f1);
            disp_x = u.f4 * refr_offset;
            disp_y = u.f3 * refr_offset;
            cdx = u.f4 * slope * u.f0 * 0.10 * u.f1;
            cdy = u.f3 * slope * u.f0 * 0.10 * u.f1;
            spec_hi = gauss((lane + 0.28) / 0.12) * 0.26 * u.f2;
            let seam = sstep(0.41, 0.495, abs(lane));
            seam_shade = 1.0 - seam * (0.14 + 0.16 * u.f2);
        } else if (u.mode == 1u) {
            let rx = xf - cx;
            let ry = yf - cy;
            let r = sqrt(rx * rx + ry * ry);
            let inv_r = 1.0 / max(r, 1e-3);
            let ux = rx * inv_r;
            let uy = ry * inv_r;
            let flute = rem_euclid_f32(r / u.f0, 1.0);
            let r_norm = clamp(r / max_r, 0.0, 1.0);
            let facet_slope = 0.14 + r_norm * 1.35;
            let local_shift = (flute - 0.45) * facet_slope * u.f0 * (0.18 + 0.85 * u.f1);
            disp_x = ux * local_shift;
            disp_y = uy * local_shift;
            cdx = ux * facet_slope * u.f0 * 0.08 * u.f1;
            cdy = uy * facet_slope * u.f0 * 0.08 * u.f1;
            let crest = gauss((flute - 0.075) / 0.075);
            let lamp = 0.30 + 0.70 * max(ux * -0.85 + uy * 0.52, 0.0);
            let riser = exp(-abs(flute - 0.98) * 22.0);
            spec_hi = crest * lamp * 0.34 * u.f2;
            seam_shade = 1.0 - riser * (0.18 + 0.14 * u.f2);
        } else {
            let uu = (xf - cx) * u.f4 + (yf - cy) * u.f3;
            let reed = rem_euclid_f32(uu / u.f0 + u.f5, 1.0) - 0.5;
            let theta = reed * PI;
            let normal_x = sin(theta);
            let normal_z = max(cos(theta), 0.18);
            let fresnel = safe_pow(clamp(1.0 - normal_z, 0.0, 1.0), 2.8);
            let refr_offset = (normal_x / normal_z) * u.f0 * (0.16 + 0.88 * u.f1);
            disp_x = u.f4 * refr_offset;
            disp_y = u.f3 * refr_offset;
            cdx = u.f4 * normal_x * u.f0 * 0.14 * u.f1;
            cdy = u.f3 * normal_x * u.f0 * 0.14 * u.f1;
            let ridge_hi = (gauss((reed + 0.32) / 0.11) * 0.28 + fresnel * 0.38) * u.f2;
            let groove_dark = sstep(0.42, 0.50, abs(reed)) * (0.22 + 0.18 * u.f2);
            spec_hi = ridge_hi;
            seam_shade = 1.0 - groove_dark;
        }

        let sr = sample_rgba_bilinear(src_tex, xf + disp_x + cdx, yf + disp_y + cdy, w, h).r;
        let sg = sample_rgba_bilinear(src_tex, xf + disp_x, yf + disp_y, w, h).g;
        let sb = sample_rgba_bilinear(src_tex, xf + disp_x - cdx, yf + disp_y - cdy, w, h).b;
        let out_rgb = clamp(vec3<f32>(
            sr * seam_shade + spec_hi,
            sg * seam_shade + spec_hi * 0.99,
            sb * seam_shade + spec_hi * 1.02
        ), vec3<f32>(0.0), vec3<f32>(1.0));
        textureStore(dst_tex, p, vec4<f32>(out_rgb, c0.a));
        return;
    }

    if (u.op == 1u) {
        let st = i32(max(u.step_px, 1u));
        let xm = max(p.x - st, 0);
        let xp = min(p.x + st, w - 1);
        let ym = max(p.y - st, 0);
        let yp = min(p.y + st, h - 1);
        let lum = lum709(c0.rgb);
        let gx = lum709(textureLoad(src_tex, vec2<i32>(xp, p.y), 0).rgb) - lum709(textureLoad(src_tex, vec2<i32>(xm, p.y), 0).rgb);
        let gy = lum709(textureLoad(src_tex, vec2<i32>(p.x, yp), 0).rgb) - lum709(textureLoad(src_tex, vec2<i32>(p.x, ym), 0).rgb);
        let qx = px * u.f4 - py * u.f3;
        let qy = px * u.f3 + py * u.f4;

        if (u.mode == 0u) {
            let nx = xf * u.f6;
            let ny = yf * u.f6;
            let u_px = nx * u.f4 - ny * u.f3;
            let edge_tilt = (gx * u.f4 - gy * u.f3) * 0.42;
            let diff_ang = 0.165
                + 0.11 * sin(qx * 1.45 * u.f0 + u.f2)
                + 0.065 * cos(qy * 0.9 + u.f2)
                + edge_tilt
                + (lum - 0.5) * 0.075;
            var s_acc = vec3<f32>(0.0);
            for (var m = 1; m <= 2; m = m + 1) {
                let mf = f32(m);
                let nm = abs(diff_ang) * 3400.0 / mf;
                let cont = spectral_sensitivity(nm);
                let l_rgb = vec3<f32>(
                    gauss((nm - 618.0) / 14.0),
                    gauss((nm - 548.0) / 11.0),
                    gauss((nm - 448.0) / 11.0)
                );
                let w_ord = 1.0 / (mf * mf);
                s_acc += (0.72 * cont + 0.48 * l_rgb) * w_ord;
            }
            let ruled = 0.88 + 0.12 * cos(u_px * (0.72 * u.f0));
            let edge_mag = sqrt(gx * gx + gy * gy);
            let resp = clamp(0.28 + 0.72 * lum + 0.65 * edge_mag, 0.0, 1.35);
            let add_c = s_acc * (resp * u.f1 * 0.82);
            let out_rgb = clamp(c0.rgb * ruled + add_c * (vec3<f32>(1.0) - c0.rgb * 0.32), vec3<f32>(0.0), vec3<f32>(1.0));
            textureStore(dst_tex, p, vec4<f32>(out_rgb, c0.a));
        } else {
            let d1 = stress_dipole(qx - 0.82, qy);
            let d2 = stress_dipole(qx + 0.82, qy);
            let sx = d1.x + d2.x + gx * 2.4;
            let sy = d1.y + d2.y + gy * 2.4;
            let stress_mag = sqrt(sx * sx + sy * sy);
            let load_v = (3.6 + 1.15 * sin(u.f2)) * u.f0;
            let ret_base = (stress_mag * 0.65 + lum * 1.45) * load_v;
            let f_rgb = vec3<f32>(
                0.5 - 0.5 * cos(2.0 * ret_base * 0.85),
                0.5 - 0.5 * cos(2.0 * ret_base * 1.00),
                0.5 - 0.5 * cos(2.0 * ret_base * 1.145)
            );
            let iso_ang = atan2(sy, sx) - u.f5 * 0.5;
            let s_iso = sin(iso_ang);
            let isoclinic = 0.25 + 0.75 * (s_iso * s_iso);
            let fringe = clamp(f_rgb * isoclinic * vec3<f32>(0.98, 0.88, 0.94), vec3<f32>(0.0), vec3<f32>(1.0));
            let lum_gate = 0.18 + 0.82 * lum;
            let out_rgb = clamp(c0.rgb * (1.0 - u.f1 * 0.65) + fringe * (lum_gate * u.f1 * 0.95), vec3<f32>(0.0), vec3<f32>(1.0));
            textureStore(dst_tex, p, vec4<f32>(out_rgb, c0.a));
        }
        return;
    }

    if (u.op == 2u) {
        let er = sample_rgba_bilinear(src_tex, xf + u.f0 + u.f2, yf + u.f1 + u.f3, w, h).r;
        let eg = sample_rgba_bilinear(src_tex, xf + u.f0, yf + u.f1, w, h).g;
        let eb = sample_rgba_bilinear(src_tex, xf + u.f0 - u.f2, yf + u.f1 - u.f3, w, h).b;
        let ext = vec3<f32>(1.0 - 0.04 * u.f5, 1.0 - 0.03 * u.f5, 1.0 - 0.07 * u.f5);
        var col = mix(c0.rgb, vec3<f32>(er, eg, eb), u.f4) * ext;
        if (u.f5 > 1e-4) {
            let qx = px * u.f7 - py * u.f6;
            let qy = px * u.f6 + py * u.f7;
            var glint = 0.0;
            for (var j = 0; j < 3; j = j + 1) {
                let offset = -0.34 + 0.34 * f32(j);
                let edge = qx * 0.78 + qy * 0.54 - offset + 0.055 * sin(qy * 6.5 + f32(j));
                glint += exp(-abs(edge) * 88.0) * 0.24;
            }
            let leaf_d = abs(rem_euclid_f32((qy + 0.36 * qx + 0.04 * sin(qx * 3.8)) / 0.28 + 0.5, 1.0) - 0.5) * 0.28;
            let fracture = exp(-leaf_d * 140.0) * 0.14;
            let c_add = (glint + fracture) * u.f5;
            col = clamp(col + vec3<f32>(c_add * 0.92, c_add * 0.90, c_add * 0.78), vec3<f32>(0.0), vec3<f32>(1.0));
        }
        textureStore(dst_tex, p, vec4<f32>(col, c0.a));
        return;
    }

    let pixel = 2.0 / max(min_d, 1.0);
    let qx = px * u.f5 - py * u.f4;
    let qy = px * u.f4 + py * u.f5;
    let seed_off = i32(u.seed % 10000u);
    var groove = 0.0;
    var burr = 0.0;
    var bare = 0.0;

    for (var sp = 0; sp < 4; sp = sp + 1) {
        let k = f32(sp);
        var pang = 0.0;
        if (sp == 1) { pang = 0.055 * (0.4 + 0.9 * u.f3); }
        else if (sp == 2) { pang = 0.11 * (0.4 + 0.9 * u.f3); }
        else if (sp == 3) { pang = 0.68 * (0.35 + 0.75 * u.f3); }
        let sk = sin(pang);
        let ck = cos(pang);
        let sx = qx * ck - qy * sk;
        let sy = qx * sk + qy * ck;
        let arc = (0.02 + 0.085 * u.f3) * (sx + 0.18) * (sx + 0.18) + 0.038 * k * sx;
        let y_curve = sy + arc;
        let axis = select(-0.06 + 0.22 * (k - 1.0), 0.32, sp == 3);
        let band_w = select(0.28 + 0.34 * u.f0, 0.16 + 0.20 * u.f0, sp == 3);
        let band = gauss((y_curve - axis) / band_w);
        if (band < 0.03) { continue; }
        let row_idx = i32(floor((y_curve - axis) * u.f6));
        for (var n = -1; n <= 1; n = n + 1) {
            let rid = row_idx + n;
            let pid = sp * 29 + seed_off;
            let h_keep = hash_2i(rid, pid + 1, u.seed);
            if (h_keep > 0.25 + 0.75 * u.f0) { continue; }
            let s_val = hash_2i(rid, pid + 3, u.seed);
            let x0 = -0.95 + 1.35 * hash_2i(rid, pid + 13, u.seed);
            let end_x = x0 + 0.24 + 1.45 * s_val;
            let extent = sstep(x0 - 0.14, x0 + 0.04, sx) * (1.0 - sstep(end_x - 0.05, end_x + 0.09, sx));
            if (extent < 0.01) { continue; }
            let jitter = 0.84 * hash_2i(rid, pid + 9, u.seed);
            var d = y_curve - axis - (f32(rid) + jitter) / u.f6;
            d += 0.0022 * (value_noise_2d(sx * 14.0, f32(rid) + 90.0 * k, u.seed) - 0.5);
            let w_tr = 0.0012 + 0.0044 * s_val;
            let footprint = max(w_tr, pixel * 0.65);
            let trench = gauss(d / footprint) * (w_tr / footprint);
            let lip_edge = gauss((d - w_tr * 1.45) / footprint);
            let interrupted = 0.62 + 0.38 * sstep(0.20, 0.68, value_noise_2d(sx * 9.0, f32(rid) + 13.0 * k, u.seed + 5u));
            let contact = band * extent * (0.32 + 0.68 * s_val) * interrupted;
            groove = max(groove, trench * contact);
            burr = max(burr, lip_edge * contact);
            bare = max(bare, contact);
        }
    }

    var col = c0.rgb;
    if (groove > 1e-4 || burr > 1e-4) {
        let beam = 0.68 + 0.32 * gauss((qx + 0.36 * qy + 0.34) / 0.55);
        let darken = clamp(1.0 - 0.58 * u.f1 * groove, 0.18, 1.0);
        col *= darken;
        let glint = burr * u.f2 * 0.62 * beam + bare * u.f2 * 0.04;
        col = clamp(col + vec3<f32>(glint * 0.98, glint * 0.96, glint * 0.88), vec3<f32>(0.0), vec3<f32>(1.0));
    }
    textureStore(dst_tex, p, vec4<f32>(col, c0.a));
}
