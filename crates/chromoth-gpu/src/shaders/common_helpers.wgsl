const PI: f32 = 3.14159265358979323846;
const TAU: f32 = 6.28318530717958647692;

fn lum709(rgb: vec3<f32>) -> f32 {
    return dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn lum601(rgb: vec3<f32>) -> f32 {
    return dot(rgb, vec3<f32>(0.299, 0.587, 0.114));
}

fn gauss(x: f32) -> f32 {
    return exp(-x * x);
}

fn rem_euclid_f32(a: f32, b: f32) -> f32 {
    let r = a - floor(a / b) * b;
    return select(r, r + b, r < 0.0);
}

fn sstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let diff = edge1 - edge0;
    if (abs(diff) < 1e-6) {
        return select(0.0, 1.0, x >= edge1);
    }
    let t = clamp((x - edge0) / diff, 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn safe_pow(x: f32, y: f32) -> f32 {
    if (x <= 0.0) {
        return 0.0;
    }
    return pow(x, y);
}

fn soft_screen(base: f32, add_val: f32) -> f32 {
    if (add_val <= 0.0) {
        return clamp(base, 0.0, 1.0);
    }
    let b = clamp(base, 0.0, 1.0);
    let shoulder = add_val / (1.0 + add_val * 1.15);
    return clamp(b + (1.0 - b) * shoulder, 0.0, 1.0);
}

fn hash_2i(ix: i32, iy: i32, seed: u32) -> f32 {
    let ux = bitcast<u32>(ix) + seed * 747796405u;
    let uy = bitcast<u32>(iy) + seed * 2891336453u;
    var n = (ux * 1597334677u) ^ (uy * 3812015801u);
    n = (n ^ (n >> 16u)) * 2246822519u;
    n = (n ^ (n >> 13u)) * 3266489917u;
    return f32((n ^ (n >> 16u)) >> 8u) * (1.0 / 16777216.0);
}

fn value_noise_2d(x: f32, y: f32, seed: u32) -> f32 {
    let ix = i32(floor(x));
    let iy = i32(floor(y));
    let fx = x - f32(ix);
    let fy = y - f32(iy);
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);

    let a = hash_2i(ix, iy, seed);
    let b = hash_2i(ix + 1, iy, seed);
    let c = hash_2i(ix, iy + 1, seed);
    let d = hash_2i(ix + 1, iy + 1, seed);
    let top = a + (b - a) * ux;
    let bot = c + (d - c) * ux;
    return top + (bot - top) * uy;
}

fn fbm_2d(x_in: f32, y_in: f32, seed: u32) -> f32 {
    var x = x_in;
    var y = y_in;
    var sum = 0.0;
    var amp = 0.52;
    for (var oct = 0u; oct < 4u; oct = oct + 1u) {
        sum += amp * value_noise_2d(x, y, seed + oct * 37u);
        let nx = 1.67 * x + 1.21 * y + 5.1;
        let ny = -1.21 * x + 1.67 * y + 7.6;
        x = nx;
        y = ny;
        amp *= 0.48;
    }
    return sum;
}

fn sample_rgba_bilinear(tex: texture_2d<f32>, fx: f32, fy: f32, w: i32, h: i32) -> vec4<f32> {
    return sample_bilinear_premul(tex, fx, fy, w, h);
}

fn sample_bilinear_premul(tex: texture_2d<f32>, fx: f32, fy: f32, w: i32, h: i32) -> vec4<f32> {
    let cx = clamp(fx, 0.0, f32(w - 1));
    let cy = clamp(fy, 0.0, f32(h - 1));
    let x0 = i32(floor(cx));
    let y0 = i32(floor(cy));
    let x1 = min(x0 + 1, w - 1);
    let y1 = min(y0 + 1, h - 1);
    let tx = cx - f32(x0);
    let ty = cy - f32(y0);

    let c00 = textureLoad(tex, vec2<i32>(x0, y0), 0);
    let c10 = textureLoad(tex, vec2<i32>(x1, y0), 0);
    let c01 = textureLoad(tex, vec2<i32>(x0, y1), 0);
    let c11 = textureLoad(tex, vec2<i32>(x1, y1), 0);

    let p00 = vec4<f32>(c00.rgb * c00.a, c00.a);
    let p10 = vec4<f32>(c10.rgb * c10.a, c10.a);
    let p01 = vec4<f32>(c01.rgb * c01.a, c01.a);
    let p11 = vec4<f32>(c11.rgb * c11.a, c11.a);

    let res = mix(mix(p00, p10, tx), mix(p01, p11, tx), ty);
    if (res.a > 1e-4) {
        return vec4<f32>(res.rgb / res.a, res.a);
    }
    return vec4<f32>(0.0, 0.0, 0.0, 0.0);
}

fn sample_rgb_bilinear(tex: texture_2d<f32>, fx: f32, fy: f32, w: i32, h: i32) -> vec3<f32> {
    let cx = clamp(fx, 0.0, f32(w - 1));
    let cy = clamp(fy, 0.0, f32(h - 1));
    let x0 = i32(floor(cx));
    let y0 = i32(floor(cy));
    let x1 = min(x0 + 1, w - 1);
    let y1 = min(y0 + 1, h - 1);
    let tx = cx - f32(x0);
    let ty = cy - f32(y0);
    let c00 = textureLoad(tex, vec2<i32>(x0, y0), 0).rgb;
    let c10 = textureLoad(tex, vec2<i32>(x1, y0), 0).rgb;
    let c01 = textureLoad(tex, vec2<i32>(x0, y1), 0).rgb;
    let c11 = textureLoad(tex, vec2<i32>(x1, y1), 0).rgb;
    return mix(mix(c00, c10, tx), mix(c01, c11, tx), ty);
}

fn ntsc_hash(a: u32, b: u32, seed: u32) -> f32 {
    var x = a * 374761393u + b * 668265263u + seed * 2147483647u;
    x = (x ^ (x >> 13u)) * 1274126177u;
    x = x ^ (x >> 16u);
    return f32(x & 0x00FFFFFFu) / 16777215.0;
}

fn overlay_ch(base_v: f32, blend_v: f32) -> f32 {
    return select(1.0 - 2.0 * (1.0 - base_v) * (1.0 - blend_v), 2.0 * base_v * blend_v, base_v < 0.5);
}
