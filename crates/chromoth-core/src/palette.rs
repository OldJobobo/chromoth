use crate::types::{ColorConfig, DitherError, Palette, QuantizeMode, RampBehavior};

#[inline]
pub fn luminance(r: f32, g: f32, b: f32) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

#[inline]
pub fn luminance_u8(rgb: [u8; 3]) -> f32 {
    luminance(
        rgb[0] as f32 / 255.0,
        rgb[1] as f32 / 255.0,
        rgb[2] as f32 / 255.0,
    )
}

#[inline]
fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
fn linear_to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// Converts normalized sRGB `[0..1]` to OKLab `[L, a, b]` for perceptual color distance.
#[inline]
pub fn srgb_to_oklab(r: f32, g: f32, b: f32) -> [f32; 3] {
    let lr = srgb_to_linear(r.clamp(0.0, 1.0));
    let lg = srgb_to_linear(g.clamp(0.0, 1.0));
    let lb = srgb_to_linear(b.clamp(0.0, 1.0));

    let l = (0.4122214708 * lr + 0.5363325363 * lg + 0.0514459929 * lb).cbrt();
    let m = (0.2119034982 * lr + 0.6806995451 * lg + 0.1073969566 * lb).cbrt();
    let s = (0.0883024619 * lr + 0.2817188376 * lg + 0.6299787005 * lb).cbrt();

    [
        0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
    ]
}

/// Converts OKLab `[L, a, b]` back to `u8` sRGB `[r, g, b]`.
#[inline]
pub fn oklab_to_srgb_u8(lab: [f32; 3]) -> [u8; 3] {
    let l_ = lab[0] + 0.3963377774 * lab[1] + 0.2158037573 * lab[2];
    let m_ = lab[0] - 0.1055613458 * lab[1] - 0.0638541728 * lab[2];
    let s_ = lab[0] - 0.0894841775 * lab[1] - 1.2914855480 * lab[2];

    let l = l_ * l_ * l_;
    let m = m_ * m_ * m_;
    let s = s_ * s_ * s_;

    let lr = 4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s;
    let lg = -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s;
    let lb = -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s;

    [
        (linear_to_srgb(lr) * 255.0).round() as u8,
        (linear_to_srgb(lg) * 255.0).round() as u8,
        (linear_to_srgb(lb) * 255.0).round() as u8,
    ]
}

#[derive(Debug, Clone)]
pub struct PaletteSampler {
    pub mode: QuantizeMode,
    pub depth: usize,
    pub preserve_alpha: bool,
    /// Ordered active colors as normalized RGB `[0..1]`.
    pub ramp_rgb: Vec<[f32; 3]>,
    /// Ordered active colors as `u8` RGB.
    pub ramp_u8: Vec<[u8; 3]>,
    /// Precomputed OKLab values matching `ramp_rgb`.
    pub ramp_oklab: Vec<[f32; 3]>,
}

impl PaletteSampler {
    pub fn from_config(cfg: &ColorConfig) -> Result<Self, DitherError> {
        Self::from_config_with_palettes(cfg, &[])
    }

    pub fn from_config_with_palettes(
        cfg: &ColorConfig,
        extra_palettes: &[Palette],
    ) -> Result<Self, DitherError> {
        let mut base_colors: Vec<[u8; 3]> = if let Some(custom) = &cfg.custom_colors {
            custom.clone()
        } else {
            find_palette_in(&cfg.palette_id, extra_palettes)
                .map(|p| p.colors)
                .unwrap_or_else(|| vec![[0, 0, 0], [255, 255, 255]])
        };

        if base_colors.is_empty() {
            return Err(DitherError::EmptyPalette);
        }

        if cfg.reverse_ramp {
            base_colors.reverse();
        }

        let depth = cfg.depth.clamp(2, 32) as usize;
        let ramp_u8 = build_ramp(&base_colors, depth, cfg.mode, cfg.ramp_behavior);
        let ramp_rgb: Vec<[f32; 3]> = ramp_u8
            .iter()
            .map(|c| [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0])
            .collect();
        let ramp_oklab: Vec<[f32; 3]> = ramp_rgb
            .iter()
            .map(|c| srgb_to_oklab(c[0], c[1], c[2]))
            .collect();

        Ok(Self {
            mode: cfg.mode,
            depth: ramp_u8.len(),
            preserve_alpha: cfg.preserve_alpha,
            ramp_rgb,
            ramp_u8,
            ramp_oklab,
        })
    }

    /// Quantizes a color `[r, g, b]` with optional additive threshold/pattern offset `bias`.
    /// Returns `(chosen_u8, error_rgb)` where `error_rgb` is `(target - chosen)` in `0..1` space.
    #[inline]
    pub fn quantize(&self, rgb: [f32; 3], bias: f32) -> ([u8; 3], [f32; 3]) {
        match self.mode {
            QuantizeMode::LuminanceRamp => {
                let lum = luminance(rgb[0], rgb[1], rgb[2]);
                let shifted = (lum + bias).clamp(0.0, 1.0);
                let max_idx = (self.depth - 1) as f32;
                let idx = (shifted * max_idx).round().clamp(0.0, max_idx) as usize;
                let chosen_u8 = self.ramp_u8[idx];
                let q_lum = idx as f32 / max_idx.max(1.0);
                let err_l = lum - q_lum;
                (chosen_u8, [err_l, err_l, err_l])
            }
            QuantizeMode::NearestOklab => {
                let tr = (rgb[0] + bias).clamp(0.0, 1.0);
                let tg = (rgb[1] + bias).clamp(0.0, 1.0);
                let tb = (rgb[2] + bias).clamp(0.0, 1.0);
                let target = srgb_to_oklab(tr, tg, tb);

                let mut best_idx = 0usize;
                let mut best_dist = f32::MAX;
                for (i, lab) in self.ramp_oklab.iter().enumerate() {
                    let dl = target[0] - lab[0];
                    let da = target[1] - lab[1];
                    let db = target[2] - lab[2];
                    let d = dl * dl + da * da + db * db;
                    if d < best_dist {
                        best_dist = d;
                        best_idx = i;
                    }
                }
                let chosen_rgb = self.ramp_rgb[best_idx];
                (
                    self.ramp_u8[best_idx],
                    [
                        rgb[0] - chosen_rgb[0],
                        rgb[1] - chosen_rgb[1],
                        rgb[2] - chosen_rgb[2],
                    ],
                )
            }
            QuantizeMode::NearestRgb => {
                let tr = (rgb[0] + bias).clamp(0.0, 1.0);
                let tg = (rgb[1] + bias).clamp(0.0, 1.0);
                let tb = (rgb[2] + bias).clamp(0.0, 1.0);

                let mut best_idx = 0usize;
                let mut best_dist = f32::MAX;
                for (i, c) in self.ramp_rgb.iter().enumerate() {
                    let dr = tr - c[0];
                    let dg = tg - c[1];
                    let db = tb - c[2];
                    let d = dr * dr + dg * dg + db * db;
                    if d < best_dist {
                        best_dist = d;
                        best_idx = i;
                    }
                }
                let chosen_rgb = self.ramp_rgb[best_idx];
                (
                    self.ramp_u8[best_idx],
                    [
                        rgb[0] - chosen_rgb[0],
                        rgb[1] - chosen_rgb[1],
                        rgb[2] - chosen_rgb[2],
                    ],
                )
            }
        }
    }

    #[inline]
    pub fn alpha_u8(&self, a: f32) -> u8 {
        if self.preserve_alpha {
            (a.clamp(0.0, 1.0) * 255.0).round() as u8
        } else {
            255
        }
    }
}

fn build_ramp(
    base: &[[u8; 3]],
    depth: usize,
    mode: QuantizeMode,
    behavior: RampBehavior,
) -> Vec<[u8; 3]> {
    if base.len() == 1 {
        return vec![base[0]; depth.max(2)];
    }

    match mode {
        QuantizeMode::LuminanceRamp => {
            if depth == base.len() {
                return base.to_vec();
            }
            match behavior {
                RampBehavior::CycleMismatch => {
                    // Intentional depth-vs-palette-size mismatch: wraps through swatches
                    // creating banded retro hardware color glitches!
                    (0..depth).map(|i| base[i % base.len()]).collect()
                }
                RampBehavior::Interpolate => {
                    let max_src = base.len() - 1;
                    let max_dst = (depth - 1).max(1);
                    (0..depth)
                        .map(|i| {
                            let num = i * max_src;
                            let lo = num / max_dst;
                            let rem = num % max_dst;
                            let hi = (lo + 1).min(max_src);
                            let inv = max_dst - rem;
                            let mix = |a: u8, b: u8| -> u8 {
                                (((a as usize * inv + b as usize * rem) * 2 + max_dst)
                                    / (2 * max_dst)) as u8
                            };
                            [
                                mix(base[lo][0], base[hi][0]),
                                mix(base[lo][1], base[hi][1]),
                                mix(base[lo][2], base[hi][2]),
                            ]
                        })
                        .collect()
                }
            }
        }
        QuantizeMode::NearestOklab | QuantizeMode::NearestRgb => {
            if depth >= base.len() {
                if base.len() == 2 && depth > 2 {
                    return build_ramp(
                        base,
                        depth,
                        QuantizeMode::LuminanceRamp,
                        RampBehavior::Interpolate,
                    );
                }
                base.to_vec()
            } else {
                let max_src = base.len() - 1;
                let max_dst = (depth - 1).max(1);
                (0..depth)
                    .map(|i| {
                        let idx = (i * max_src * 2 + max_dst) / (2 * max_dst);
                        base[idx.min(max_src)]
                    })
                    .collect()
            }
        }
    }
}

fn pal(id: &str, name: &str, category: &str, colors: Vec<[u8; 3]>) -> Palette {
    Palette {
        id: id.into(),
        name: name.into(),
        category: category.into(),
        colors,
        builtin: true,
    }
}

pub fn builtin_palettes() -> Vec<Palette> {
    vec![
        // Monochrome
        pal("monochrome_1bit", "Obsidian / Paper (1-Bit)", "Monochrome", vec![[10, 11, 14], [244, 245, 242]]),
        pal("pure_bw", "Pure Black & White", "Monochrome", vec![[0, 0, 0], [255, 255, 255]]),
        pal("graphite_5", "Graphite Scale", "Monochrome", vec![[12, 13, 16], [56, 60, 68], [116, 122, 132], [184, 189, 196], [242, 244, 246]]),
        // Print / Zine
        pal("newsprint_4", "Newsprint Quad", "Print", vec![[18, 17, 16], [84, 82, 76], [168, 164, 152], [239, 234, 222]]),
        pal("riso_crimson", "Riso Crimson & Ink", "Print", vec![[16, 15, 20], [186, 26, 44], [244, 239, 228]]),
        pal("mac_cobalt", "Blueprint Cobalt", "Print", vec![[12, 26, 68], [40, 88, 186], [134, 184, 240], [242, 248, 255]]),
        pal("xerox_punk", "Xerox Red / Paper", "Print", vec![[14, 12, 14], [218, 24, 42], [248, 246, 240]]),
        pal("riso_fluo", "Riso Teal & Coral", "Print", vec![[14, 24, 34], [0, 131, 138], [255, 108, 92], [248, 242, 228]]),
        // Retro Handheld
        pal("pocket_dmg", "Pocket LCD (DMG-01)", "Retro Handheld", vec![[15, 56, 15], [48, 98, 48], [139, 172, 15], [155, 188, 15]]),
        pal("pocket_gbp", "Pocket Silver", "Retro Handheld", vec![[22, 26, 22], [86, 94, 82], [164, 172, 154], [218, 224, 208]]),
        pal("virtual_crimson", "Virtual Red LED", "Retro Handheld", vec![[10, 0, 2], [96, 0, 12], [204, 10, 24], [255, 68, 72]]),
        // Retro Computer
        pal("cga_cyan_magenta", "CGA Mode 4", "Retro Computer", vec![[0, 0, 0], [255, 85, 255], [85, 255, 255], [255, 255, 255]]),
        pal("c64_dusk", "C64 Dusk", "Retro Computer", vec![[24, 20, 37], [62, 49, 162], [124, 112, 218], [122, 191, 199], [238, 238, 119]]),
        pal("pico_studio", "PICO-8 Core", "Retro Computer", vec![[0, 0, 0], [29, 43, 83], [126, 37, 83], [255, 0, 77], [0, 135, 81], [171, 82, 54], [255, 163, 0], [255, 241, 232]]),
        // Optical Lab
        pal("phosphor_amber", "Amber Phosphor CRT", "Optical Lab", vec![[14, 9, 4], [96, 48, 8], [214, 126, 22], [255, 214, 102]]),
        pal("phosphor_lime", "Oscilloscope Lime", "Optical Lab", vec![[9, 13, 10], [34, 88, 38], [122, 204, 52], [208, 255, 92]]),
        pal("matrix_signal", "Moody Matrix", "Optical Lab", vec![[5, 10, 8], [14, 54, 34], [38, 146, 78], [134, 242, 146], [236, 255, 238]]),
        // Cyberpunk
        pal("cyber_rim", "Cyber Rim Accent", "Cyberpunk", vec![[10, 11, 16], [38, 42, 54], [214, 62, 34], [255, 146, 36], [250, 248, 240]]),
        pal("acid_thermal", "Thermal Spectrum", "Cyberpunk", vec![[14, 10, 34], [66, 22, 128], [198, 34, 116], [255, 132, 34], [245, 252, 140]]),
        pal("neon_miami", "Paradise Dusk", "Cyberpunk", vec![[16, 12, 36], [88, 28, 120], [236, 64, 142], [58, 226, 214], [252, 246, 232]]),
        // Medieval / Oil Painting
        pal("parchment_codex", "Codex Illumination", "Medieval", vec![[22, 17, 14], [94, 52, 34], [174, 124, 56], [218, 194, 144], [246, 238, 214]]),
        pal("cathedral_oil", "Cathedral Fresco", "Medieval", vec![[18, 20, 26], [56, 64, 82], [132, 74, 54], [196, 152, 92], [236, 224, 198]]),
        // Pastel
        pal("pastel_velvet", "Velvet Pastel", "Pastel", vec![[30, 26, 40], [112, 88, 138], [214, 146, 174], [244, 212, 186], [252, 248, 242]]),
        pal("pastel_mint", "Ceramic Mint", "Pastel", vec![[26, 36, 38], [86, 134, 130], [164, 206, 194], [236, 218, 196], [250, 248, 244]]),
    ]
}

pub fn find_palette(id: &str) -> Option<Palette> {
    builtin_palettes().into_iter().find(|p| p.id == id)
}

pub fn find_palette_in(id: &str, extra_palettes: &[Palette]) -> Option<Palette> {
    extra_palettes
        .iter()
        .find(|p| p.id == id)
        .cloned()
        .or_else(|| find_palette(id))
}
