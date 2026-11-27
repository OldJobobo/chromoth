use crate::adjust::resize_frame_if_needed;
use crate::palette::{luminance_u8, oklab_to_srgb_u8, srgb_to_oklab};
use crate::types::{DitherError, ImageFrame, PaletteExtractionMethod};

/// Sorts RGB swatches from darkest to brightest by perceptual luminance.
pub fn sort_colors_by_luminance(colors: &mut [[u8; 3]]) {
    colors.sort_by(|a, b| {
        luminance_u8(*a)
            .partial_cmp(&luminance_u8(*b))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
}

/// Extracts a curated retro palette of `count` (`2..=16`) colors from an image.
pub fn extract_palette(
    frame: &ImageFrame,
    count: u32,
    method: PaletteExtractionMethod,
) -> Result<Vec<[u8; 3]>, DitherError> {
    let k = count.clamp(2, 16) as usize;
    let small = resize_frame_if_needed(frame, 180);

    let mut samples_rgb: Vec<[u8; 3]> = Vec::with_capacity((small.width * small.height) as usize);
    for px in small.rgba.chunks_exact(4) {
        if px[3] >= 16 {
            samples_rgb.push([px[0], px[1], px[2]]);
        }
    }

    if samples_rgb.is_empty() {
        return Ok(vec![[10, 11, 14], [244, 245, 242]]);
    }

    let mut result = match method {
        PaletteExtractionMethod::OklabKMeans => extract_oklab_kmeans(&samples_rgb, k),
        PaletteExtractionMethod::MedianCut => extract_median_cut(&samples_rgb, k),
        PaletteExtractionMethod::RetroContrast => extract_retro_contrast(&samples_rgb, k),
    };

    sort_colors_by_luminance(&mut result);
    Ok(result)
}

#[inline]
fn lab_dist2(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dl = a[0] - b[0];
    let da = a[1] - b[1];
    let db = a[2] - b[2];
    dl * dl + da * da + db * db
}

fn to_oklab_samples(rgb: &[[u8; 3]]) -> Vec<[f32; 3]> {
    rgb.iter()
        .map(|c| srgb_to_oklab(c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0))
        .collect()
}

/// Deterministic farthest-point seeding + Lloyd iterations in perceptual OKLab space.
fn extract_oklab_kmeans(samples_rgb: &[[u8; 3]], k: usize) -> Vec<[u8; 3]> {
    let labs = to_oklab_samples(samples_rgb);
    let centroids = run_oklab_kmeans(&labs, k, 18);
    centroids.into_iter().map(oklab_to_srgb_u8).collect()
}

fn run_oklab_kmeans(labs: &[[f32; 3]], k: usize, iters: usize) -> Vec<[f32; 3]> {
    if labs.is_empty() {
        return vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
    }

    // Deterministic seeding: pick darkest pixel first, then iteratively pick farthest OKLab sample
    let mut centroids: Vec<[f32; 3]> = Vec::with_capacity(k);
    let first = labs
        .iter()
        .copied()
        .min_by(|a, b| a[0].partial_cmp(&b[0]).unwrap_or(std::cmp::Ordering::Equal))
        .unwrap();
    centroids.push(first);

    let mut min_d2 = vec![f32::MAX; labs.len()];
    while centroids.len() < k {
        let last = *centroids.last().unwrap();
        let mut best_idx = 0usize;
        let mut best_d = -1.0f32;
        for (i, &pt) in labs.iter().enumerate() {
            let d = lab_dist2(pt, last);
            if d < min_d2[i] {
                min_d2[i] = d;
            }
            if min_d2[i] > best_d {
                best_d = min_d2[i];
                best_idx = i;
            }
        }
        if best_d <= 1e-7 {
            break;
        }
        centroids.push(labs[best_idx]);
    }

    let c_len = centroids.len();
    let mut sums = vec![[0.0f64; 3]; c_len];
    let mut counts = vec![0usize; c_len];

    for _ in 0..iters {
        for s in &mut sums {
            *s = [0.0; 3];
        }
        for c in &mut counts {
            *c = 0;
        }

        for &pt in labs {
            let mut best = 0usize;
            let mut best_d = f32::MAX;
            for (ci, &cen) in centroids.iter().enumerate() {
                let d = lab_dist2(pt, cen);
                if d < best_d {
                    best_d = d;
                    best = ci;
                }
            }
            sums[best][0] += pt[0] as f64;
            sums[best][1] += pt[1] as f64;
            sums[best][2] += pt[2] as f64;
            counts[best] += 1;
        }

        let mut moved = 0.0f32;
        for ci in 0..c_len {
            if counts[ci] > 0 {
                let inv = 1.0 / counts[ci] as f64;
                let next = [
                    (sums[ci][0] * inv) as f32,
                    (sums[ci][1] * inv) as f32,
                    (sums[ci][2] * inv) as f32,
                ];
                moved += lab_dist2(centroids[ci], next);
                centroids[ci] = next;
            }
        }
        if moved < 1e-6 {
            break;
        }
    }

    centroids
}

/// Classic Median Cut quantization splitting color boxes along their widest RGB channel.
fn extract_median_cut(samples_rgb: &[[u8; 3]], k: usize) -> Vec<[u8; 3]> {
    let mut buckets: Vec<Vec<[u8; 3]>> = vec![samples_rgb.to_vec()];

    while buckets.len() < k {
        // Choose bucket with largest population-weighted range
        let mut best_idx = None;
        let mut best_score = 0u64;
        let mut best_channel = 0usize;

        for (i, b) in buckets.iter().enumerate() {
            if b.len() < 2 {
                continue;
            }
            let (ch, range) = widest_channel(b);
            let score = (range as u64) * (b.len() as u64);
            if score > best_score {
                best_score = score;
                best_idx = Some(i);
                best_channel = ch;
            }
        }

        let Some(idx) = best_idx else {
            break;
        };

        let mut bucket = buckets.swap_remove(idx);
        bucket.sort_unstable_by_key(|c| c[best_channel]);
        let mid = bucket.len() / 2;
        let right = bucket.split_off(mid);
        buckets.push(bucket);
        buckets.push(right);
    }

    buckets
        .into_iter()
        .filter(|b| !b.is_empty())
        .map(|b| {
            let mut r = 0u64;
            let mut g = 0u64;
            let mut bl = 0u64;
            for c in &b {
                r += c[0] as u64;
                g += c[1] as u64;
                bl += c[2] as u64;
            }
            let n = b.len() as u64;
            [(r / n) as u8, (g / n) as u8, (bl / n) as u8]
        })
        .collect()
}

fn widest_channel(bucket: &[[u8; 3]]) -> (usize, u8) {
    let mut min = [255u8; 3];
    let mut max = [0u8; 3];
    for c in bucket {
        for ch in 0..3 {
            if c[ch] < min[ch] {
                min[ch] = c[ch];
            }
            if c[ch] > max[ch] {
                max[ch] = c[ch];
            }
        }
    }
    let ranges = [max[0] - min[0], max[1] - min[1], max[2] - min[2]];
    if ranges[0] >= ranges[1] && ranges[0] >= ranges[2] {
        (0, ranges[0])
    } else if ranges[1] >= ranges[2] {
        (1, ranges[1])
    } else {
        (2, ranges[2])
    }
}

/// Retro High-Contrast extractor: over-clusters in OKLab, anchors deepest dark & brightest highlight,
/// then greedily picks remaining swatches maximizing perceptual separation + vibrant chroma accents.
fn extract_retro_contrast(samples_rgb: &[[u8; 3]], k: usize) -> Vec<[u8; 3]> {
    let labs = to_oklab_samples(samples_rgb);
    let over_k = (k * 3).clamp(10, 32);
    let candidates = run_oklab_kmeans(&labs, over_k, 14);
    if candidates.len() <= k {
        return candidates.into_iter().map(oklab_to_srgb_u8).collect();
    }

    let mut chosen: Vec<[f32; 3]> = Vec::with_capacity(k);

    // Anchor darkest & brightest candidate for strong retro print/CRT dynamic range
    let darkest = *candidates
        .iter()
        .min_by(|a, b| a[0].partial_cmp(&b[0]).unwrap_or(std::cmp::Ordering::Equal))
        .unwrap();
    let brightest = *candidates
        .iter()
        .max_by(|a, b| a[0].partial_cmp(&b[0]).unwrap_or(std::cmp::Ordering::Equal))
        .unwrap();

    chosen.push(darkest);
    if k >= 2 && lab_dist2(darkest, brightest) > 1e-5 {
        chosen.push(brightest);
    }

    while chosen.len() < k {
        let mut best_cand = None;
        let mut best_score = -1.0f32;
        for &cand in &candidates {
            let min_dist = chosen
                .iter()
                .map(|&c| lab_dist2(cand, c).sqrt())
                .fold(f32::MAX, f32::min);
            if min_dist < 1e-4 {
                continue;
            }
            let chroma = (cand[1] * cand[1] + cand[2] * cand[2]).sqrt();
            // Boost chroma slightly so vibrant retro accent tones survive quantization
            let score = min_dist * (1.0 + chroma * 2.2);
            if score > best_score {
                best_score = score;
                best_cand = Some(cand);
            }
        }
        let Some(pick) = best_cand else {
            break;
        };
        chosen.push(pick);
    }

    // Subtle contrast stretch on endpoints for punchy retro shading
    chosen
        .into_iter()
        .map(|mut lab| {
            lab[0] = ((lab[0] - 0.5) * 1.08 + 0.5).clamp(0.0, 1.0);
            lab[1] *= 1.12;
            lab[2] *= 1.12;
            oklab_to_srgb_u8(lab)
        })
        .collect()
}
