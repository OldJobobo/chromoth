use rayon::prelude::*;
use serde::Serialize;

use crate::adjust::{
    apply_pre_adjust, canonical_grid_dim, compute_spatial_scale, downscale_virtual_grid,
    downscale_virtual_grid_to,
};
use crate::palette::{luminance, PaletteSampler};
use crate::temporal::{apply_temporal_variation, evaluate_config_at_frame};
use crate::types::{AsciiConfig, DitherError, ImageFrame, PipelineConfig};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AsciiCharset {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub chars: &'static str,
}

/// 48 curated built-in character sets across 11 categories (matching Script Slayer breadth).
pub fn ascii_charsets() -> Vec<AsciiCharset> {
    vec![
        // 1. Classic ASCII (6)
        cs("classic_standard", "Standard Ramp", "Classic ASCII", " .:-=+*#%@"),
        cs("classic_dense", "Dense 16-Step", "Classic ASCII", " .`^\",:;Il!i><~+_-?][}{1)(|/tfjrxnuvczXYUJCLQ0OZmwqpdbkhao*#MW&8%B@$"),
        cs("classic_minimal", "Minimal 5-Step", "Classic ASCII", " .:+@"),
        cs("classic_typewriter", "Typewriter Print", "Classic ASCII", " .,'-:;=/!xX#M"),
        cs("classic_slashes", "Diagonal Slashes", "Classic ASCII", " .-/\\|X#"),
        cs("classic_code", "Source Code", "Classic ASCII", " .;:()[]{}<>+=*#$@"),
        // 2. Shading (5)
        cs("shade_blocks", "Unicode Shade", "Shading", " ░▒▓█"),
        cs("shade_fine", "Shade + Dot", "Shading", " ·░▒▓█"),
        cs("shade_stipple", "Dot Density", "Shading", " ·•●◉█"),
        cs("shade_contrast", "Hard Ink", "Shading", " ░▓█"),
        cs("shade_invert_dot", "Hollow to Solid", "Shading", " ◌○◎●█"),
        // 3. Blocks & Bars (5)
        cs("blocks_vertical", "Vertical Bars", "Blocks", " ▁▂▃▄▅▆▇█"),
        cs("blocks_horizontal", "Horizontal Bars", "Blocks", " ▏▎▍▌▋▊▉█"),
        cs("blocks_quad", "Quadrant Pixels", "Blocks", " ▖▗▘▝▚▞▛▜▟█"),
        cs("blocks_half", "Half Splits", "Blocks", " ▄▀▌▐█"),
        cs("blocks_box", "Box Drawing", "Blocks", " ─│┌┐└┘├┤┬┴┼╬█"),
        // 4. Braille (4)
        cs("braille_8", "Braille Ramp 8", "Braille", " ⠀⠁⠃⠇⠏⠟⠿⣿"),
        cs("braille_fine", "Braille Fine 12", "Braille", " ⠀⠁⠂⠃⠄⠅⠇⠏⠟⠿⡿⣿"),
        cs("braille_diag", "Braille Diagonal", "Braille", " ⠀⠁⠑⠱⠹⠻⠿⣿"),
        cs("braille_sparse", "Braille Sparse", "Braille", " ⠀⠂⠔⠴⠶⣾⣿"),
        // 5. Geometric (5)
        cs("geo_circles", "Circles", "Geometric", " ·∘○◎◉●"),
        cs("geo_squares", "Squares", "Geometric", " ·▪▫▢▣▤▦■"),
        cs("geo_diamonds", "Diamonds", "Geometric", " ·◇◈◆❖█"),
        cs("geo_triangles", "Triangles", "Geometric", " ·△▽▲▼◆█"),
        cs("geo_stars", "Stars & Spark", "Geometric", " ·✦✧✩✪★✶█"),
        // 6. Arrows (4)
        cs("arrows_cardinal", "Cardinal Arrows", "Arrows", " ·←↑→↓↔↕╬"),
        cs("arrows_diag", "Diagonal Vectors", "Arrows", " ·↗↘↙↖⇄⇅█"),
        cs("arrows_bold", "Bold Chevrons", "Arrows", " ·‹›«»◄►▲▼"),
        cs("arrows_flow", "Signal Flow", "Arrows", " -~→⇒⟹▶█"),
        // 7. Symbols & Math (5)
        cs("sym_math", "Math Operators", "Symbols", " ·−+×÷±≈≡∞"),
        cs("sym_logic", "Logic & Set", "Symbols", " ·¬∧∨⊕⊗∀∃■"),
        cs("sym_currency", "Ledger & Mint", "Symbols", " ·¢£¥€$§¶#"),
        cs("sym_astro", "Celestial", "Symbols", " ·☽☾☉☿♀♂♃♄"),
        cs("sym_circuit", "Circuit Glyphs", "Symbols", " ·-+=~^v|#@"),
        // 8. Numbers & Hex (4)
        cs("num_decimal", "Digits 0–9", "Numbers", " 0123456789"),
        cs("num_binary", "Binary Matrix", "Numbers", " .01"),
        cs("num_hex", "Hexadecimal", "Numbers", " 0123456789ABCDEF"),
        cs("num_roman", "Roman Numerals", "Numbers", " ·IIIVXLCDM"),
        // 9. Cards & Games (3)
        cs("cards_suits", "Card Suits", "Cards", " ·♢♡♧♤♦♥♣♠"),
        cs("cards_chess", "Chess Pieces", "Cards", " ·♙♘♗♖♕♔♟♞♝♜♛♚"),
        cs("cards_dice", "Dice Faces", "Cards", " ⚀⚁⚂⚃⚄⚅"),
        // 10. Medieval / Runic / Scripts (4)
        cs("script_runes", "Elder Futhark", "Medieval", " ·ᛁᛏᛉᚱᚦᚹᛟᛝ"),
        cs("script_greek", "Greek Alphabet", "Medieval", " ·ιτνλσδφΩΘ"),
        cs("script_katakana", "Matrix Kana", "Medieval", " ·アイウエオカキクケコサシスセソ"),
        cs("script_alchemy", "Alchemical", "Medieval", " ·†‡§¶⚔⚜✠█"),
        // 11. Decorative Unicode (3)
        cs("deco_weave", "Textile Weave", "Unicode", " ·╱╲╳╬░▒▓█"),
        cs("deco_music", "Musical Notes", "Unicode", " ·♩♪♫♬♭♮♯"),
        cs("deco_weather", "Atmospheric", "Unicode", " ·☁☂☃☄★☀█"),
    ]
}

fn cs(id: &'static str, name: &'static str, category: &'static str, chars: &'static str) -> AsciiCharset {
    AsciiCharset { id, name, category, chars }
}

fn active_glyph_ramp(cfg: &AsciiConfig) -> Vec<char> {
    let raw: Vec<char> = if !cfg.custom_chars.is_empty() {
        cfg.custom_chars.chars().collect()
    } else {
        ascii_charsets()
            .into_iter()
            .find(|c| c.id == cfg.charset_id)
            .map(|c| c.chars.chars().collect())
            .unwrap_or_else(|| " .:-=+*#%@".chars().collect())
    };
    if raw.len() <= 1 {
        return vec![' ', raw.first().copied().unwrap_or('#')];
    }

    let depth = cfg.depth.clamp(2, 32) as usize;
    if depth >= raw.len() {
        raw
    } else {
        let max_src = (raw.len() - 1) as f32;
        let max_dst = (depth - 1).max(1) as f32;
        (0..depth)
            .map(|i| {
                let idx = ((i as f32 / max_dst) * max_src).round() as usize;
                raw[idx.min(raw.len() - 1)]
            })
            .collect()
    }
}

/// Renders the ASCII/Unicode frame directly to RGBA8 pixels at full working resolution,
/// including optional **Neo Glow** animated sweep across fixed characters!
pub fn render_ascii_frame(
    adjusted: &[[f32; 4]],
    width: u32,
    height: u32,
    cfg: &PipelineConfig,
    sampler: &PaletteSampler,
    frame_index: u32,
) -> (Vec<u8>, u32, u32) {
    render_ascii_frame_scaled(adjusted, width, height, cfg, sampler, frame_index, 1.0)
}

/// Resolution-independent ASCII/Unicode renderer scaled by `spatial_scale`.
pub fn render_ascii_frame_scaled(
    adjusted: &[[f32; 4]],
    width: u32,
    height: u32,
    cfg: &PipelineConfig,
    sampler: &PaletteSampler,
    frame_index: u32,
    spatial_scale: f32,
) -> (Vec<u8>, u32, u32) {
    let ac = &cfg.ascii;
    let s = spatial_scale.max(0.05);
    let cell = ac.cell_size.clamp(6, 32);
    let exact_int = (s - 1.0).abs() <= 1e-4;
    let (mut grid, cols, rows) = if exact_int {
        downscale_virtual_grid(adjusted, width, height, cell)
    } else {
        let eff_cell = (cell as f32 * s).max(2.0);
        let target_cols = canonical_grid_dim(width, eff_cell);
        let target_rows = canonical_grid_dim(height, eff_cell);
        downscale_virtual_grid_to(adjusted, width, height, target_cols, target_rows)
    };

    apply_temporal_variation(
        &mut grid,
        cols,
        rows,
        &cfg.temporal,
        frame_index,
        cfg.timeline.fps,
    );

    let ramp = active_glyph_ramp(ac);
    let max_r = (ramp.len() - 1) as f32;
    let offset = ac.char_offset.clamp(-1.0, 1.0);

    // Precompute cell glyph + foreground color (with Neo Glow animated wave modulation)
    let neo = &ac.neo_glow;
    let sweep_rad = neo.direction.to_radians();
    let (s_sin, s_cos) = sweep_rad.sin_cos();
    let phase = (frame_index as f32 / cfg.timeline.fps.max(1.0)) * neo.speed.clamp(0.1, 4.0) * 0.65;
    let sweep_pos = phase.fract(); // 0..1 sweep across projected axis

    let cols_u = cols as usize;
    let rows_u = rows as usize;
    let grid_ref = grid.as_slice();
    let ramp_ref = ramp.as_slice();
    let cell_data: Vec<(char, [u8; 3], u8)> = (0..rows_u)
        .into_par_iter()
        .flat_map_iter(|gy| {
            let v = gy as f32 / rows_u.max(1) as f32;
            (0..cols_u).map(move |gx| {
                let u = gx as f32 / cols_u.max(1) as f32;
                let p = grid_ref[gy * cols_u + gx];
                let lum = luminance(p[0], p[1], p[2]);
                let shifted = (lum + offset).clamp(0.0, 1.0);
                let g_idx = (shifted * max_r).round().clamp(0.0, max_r) as usize;
                let ch = ramp_ref[g_idx];

                let mut fg = if let Some(sc) = ac.single_color {
                    sc
                } else {
                    sampler.quantize([p[0], p[1], p[2]], offset * 0.25).0
                };

                if neo.enabled {
                    // Project normalized coordinate onto sweep direction
                    let proj = ((u - 0.5) * s_cos + (v - 0.5) * s_sin + 0.5).clamp(0.0, 1.0);
                    let mut dist = (proj - sweep_pos).abs();
                    dist = dist.min(1.0 - dist); // seamless loop wrap
                    let half_len = neo.length.clamp(0.04, 0.8) * 0.5;
                    let pulse = (1.0 - (dist / half_len)).clamp(0.0, 1.0);
                    let smooth_pulse = pulse * pulse * (3.0 - 2.0 * pulse);
                    let base_vis = neo.base_visibility.clamp(0.0, 1.0);
                    let boost = base_vis + smooth_pulse * neo.brightness.clamp(0.0, 2.5);

                    let glow_col = neo.color.unwrap_or(fg);
                    let blend = smooth_pulse * 0.78;
                    fg = [
                        (((fg[0] as f32 * (1.0 - blend) + glow_col[0] as f32 * blend) * boost)
                            .clamp(0.0, 255.0)) as u8,
                        (((fg[1] as f32 * (1.0 - blend) + glow_col[1] as f32 * blend) * boost)
                            .clamp(0.0, 255.0)) as u8,
                        (((fg[2] as f32 * (1.0 - blend) + glow_col[2] as f32 * blend) * boost)
                            .clamp(0.0, 255.0)) as u8,
                    ];
                }

                (ch, fg, sampler.alpha_u8(p[3]))
            })
        })
        .collect();

    let w = width as usize;
    let h = height as usize;
    let cell_u = cell as usize;
    let bg = ac.bg_color;
    let mut out = vec![0u8; w * h * 4];

    out.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let (gy, ly) = if exact_int {
                ((y / cell_u).min(rows_u - 1), ((y % cell_u) * 8 / cell_u).min(7))
            } else {
                let gy = ((y * rows_u) / h).min(rows_u - 1);
                let ly = ((((y * rows_u) % h) * 8) / h).min(7);
                (gy, ly)
            };
            for x in 0..w {
                let (gx, lx) = if exact_int {
                    ((x / cell_u).min(cols_u - 1), ((x % cell_u) * 8 / cell_u).min(7))
                } else {
                    let gx = ((x * cols_u) / w).min(cols_u - 1);
                    let lx = ((((x * cols_u) % w) * 8) / w).min(7);
                    (gx, lx)
                };
                let (ch, fg, alpha) = cell_data[gy * cols_u + gx];
                let on = sample_glyph_8x8(ch, lx, ly);
                let di = x * 4;
                if on {
                    row[di] = fg[0];
                    row[di + 1] = fg[1];
                    row[di + 2] = fg[2];
                    row[di + 3] = alpha;
                } else if let Some(bgc) = bg {
                    row[di] = bgc[0];
                    row[di + 1] = bgc[1];
                    row[di + 2] = bgc[2];
                    row[di + 3] = 255;
                } else {
                    row[di] = 0;
                    row[di + 1] = 0;
                    row[di + 2] = 0;
                    row[di + 3] = 0;
                }
            }
        });

    (out, cols, rows)
}

/// Generates a true UTF-8 character-grid `.txt` string for Script Slayer export.
pub fn render_ascii_text(
    source: &ImageFrame,
    config: &PipelineConfig,
    frame_index: u32,
) -> Result<String, DitherError> {
    let mut effective = evaluate_config_at_frame(config, frame_index);
    crate::modulators::apply_modulators_to_config(&mut effective, frame_index, None);
    let generated = if effective.generator.enabled {
        Some(crate::generators::render_generator_frame(
            source.width,
            source.height,
            &effective.generator,
            frame_index,
            effective.timeline.total_frames,
        ))
    } else {
        None
    };
    let working = generated.as_ref().unwrap_or(source);
    let adjusted = apply_pre_adjust(working, &effective.pre_adjust);
    let cell = effective.ascii.cell_size.clamp(6, 32);
    let spatial_scale = compute_spatial_scale(
        source.width,
        source.height,
        working.width,
        working.height,
    );
    let (mut grid, cols, rows) = if (spatial_scale - 1.0).abs() <= 1e-4 {
        downscale_virtual_grid(&adjusted, working.width, working.height, cell)
    } else {
        let eff_cell = (cell as f32 * spatial_scale).max(2.0);
        let target_cols = canonical_grid_dim(working.width, eff_cell);
        let target_rows = canonical_grid_dim(working.height, eff_cell);
        downscale_virtual_grid_to(
            &adjusted,
            working.width,
            working.height,
            target_cols,
            target_rows,
        )
    };

    apply_temporal_variation(
        &mut grid,
        cols,
        rows,
        &effective.temporal,
        frame_index,
        effective.timeline.fps,
    );

    let ramp = active_glyph_ramp(&effective.ascii);
    let max_r = (ramp.len() - 1) as f32;
    let offset = effective.ascii.char_offset.clamp(-1.0, 1.0);

    let mut out = String::with_capacity(((cols + 1) * rows) as usize);
    for y in 0..rows as usize {
        for x in 0..cols as usize {
            let p = grid[y * cols as usize + x];
            let lum = luminance(p[0], p[1], p[2]);
            let idx = ((lum + offset).clamp(0.0, 1.0) * max_r).round() as usize;
            out.push(ramp[idx.min(ramp.len() - 1)]);
        }
        out.push('\n');
    }
    Ok(out)
}

/// Crisp self-contained 8×8 glyph rasterizer supporting ASCII, Unicode shades, blocks,
/// exact Braille bitmasks (`U+2800..U+28FF`), geometric symbols, arrows, and density fallback.
pub(crate) fn sample_glyph_8x8(ch: char, x: usize, y: usize) -> bool {
    let code = ch as u32;
    if ch == ' ' || code == 0x2800 {
        return false;
    }

    // Exact Unicode Braille Patterns U+2800..U+28FF (2×4 dot grid)
    if (0x2800..=0x28FF).contains(&code) {
        let bits = (code - 0x2800) as u8;
        let col = if x < 4 { 0 } else { 1 };
        let row = y / 2; // 0..3
        let bit = match (col, row) {
            (0, 0) => 0x01,
            (0, 1) => 0x02,
            (0, 2) => 0x04,
            (1, 0) => 0x08,
            (1, 1) => 0x10,
            (1, 2) => 0x20,
            (0, 3) => 0x40,
            _ => 0x80,
        };
        let in_dot = (x % 4 == 1 || x % 4 == 2) && (y % 2 == 0 || y % 2 == 1);
        return in_dot && (bits & bit != 0);
    }

    // Unicode Shades & Blocks
    match ch {
        '█' => return true,
        '▓' => return !((x + y) % 4 == 0),
        '▒' => return (x + y) % 2 == 0,
        '░' => return (x % 2 == 0) && (y % 2 == 0),
        '▀' => return y < 4,
        '▄' => return y >= 4,
        '▌' => return x < 4,
        '▐' => return x >= 4,
        '▁' => return y >= 7,
        '▂' => return y >= 6,
        '▃' => return y >= 5,
        '▅' => return y >= 3,
        '▆' => return y >= 2,
        '▇' => return y >= 1,
        '▏' => return x < 1,
        '▎' => return x < 2,
        '▍' => return x < 3,
        '▋' => return x < 5,
        '▊' => return x < 6,
        '▉' => return x < 7,
        '·' | '`' => return x >= 3 && x <= 4 && y >= 5 && y <= 6,
        '─' | '−' => return y == 3 || y == 4,
        '≈' | '≡' => return y == 2 || y == 5,
        '│' | 'ᛁ' => return x == 3 || x == 4,
        '┼' | '╬' | '†' | '‡' => return x == 3 || x == 4 || y == 3 || y == 4,
        '╱' => return (x + y) == 7 || (x + y) == 6,
        '╲' => return x == y || x + 1 == y,
        '×' | '╳' => return x == y || (x + y) == 7,
        '✦' | '✧' | '★' | '✶' => {
            return x == 3 || y == 3 || x == y || (x + y) == 7;
        }
        '○' | '◌' => {
            let dx = x as f32 - 3.5;
            let dy = y as f32 - 3.5;
            let r = (dx * dx + dy * dy).sqrt();
            return (2.0..=3.3).contains(&r);
        }
        '●' | '◉' | '•' => {
            let dx = x as f32 - 3.5;
            let dy = y as f32 - 3.5;
            return (dx * dx + dy * dy).sqrt() <= 3.1;
        }
        '◎' => {
            let dx = x as f32 - 3.5;
            let dy = y as f32 - 3.5;
            let r = (dx * dx + dy * dy).sqrt();
            return r <= 1.2 || (2.4..=3.4).contains(&r);
        }
        '◆' | '♦' | '❖' => return (x as isize - 3).abs() + (y as isize - 3).abs() <= 3,
        '◇' | '♢' => {
            let d = (x as isize - 3).abs() + (y as isize - 3).abs();
            return d == 3;
        }
        '■' | '▪' => return x >= 1 && x <= 6 && y >= 1 && y <= 6,
        '□' | '▫' | '▢' => {
            return (x == 1 || x == 6) && (1..=6).contains(&y)
                || (y == 1 || y == 6) && (1..=6).contains(&x);
        }
        '▲' | '△' => {
            let span = y / 2;
            return (x as isize - 3).abs() as usize <= span && y >= 1 && y <= 6;
        }
        '▼' | '▽' => {
            let span = (7 - y) / 2;
            return (x as isize - 3).abs() as usize <= span && y >= 1 && y <= 6;
        }
        '←' | '◄' => return y == 3 || (x <= 3 && (y as isize - 3).abs() == x as isize),
        '→' | '►' | '⇒' | '▶' => {
            return y == 3 || (x >= 4 && (y as isize - 3).abs() == (7 - x) as isize);
        }
        '↑' => return x == 3 || (y <= 3 && (x as isize - 3).abs() == y as isize),
        '↓' => return x == 3 || (y >= 4 && (x as isize - 3).abs() == (7 - y) as isize),
        _ => {}
    }

    // Crisp deterministic 5×7 bitmap font for all printable ASCII characters (letters, digits,
    // punctuation) so HUD telemetry, ASCII art, and custom tags render cleanly on one baseline.
    let bits = ascii_5x7_rows(ch);
    if let Some(rows) = bits {
        if (1..=5).contains(&x) && (0..7).contains(&y) {
            return (rows[y] >> (5 - x)) & 1 == 1;
        }
        return false;
    }

    // Symmetrical rune-like procedural 6×6 glyph seeded from Unicode codepoint
    if !(1..=6).contains(&x) || !(1..=6).contains(&y) {
        return false;
    }
    let mx = if x > 3 { 7 - x } else { x } - 1; // 0..2 mirror symmetry
    let my = y - 1; // 0..5
    let bit_idx = (my * 3 + mx) as u32;
    let hash = code.wrapping_mul(2654435761) ^ (code >> 3).wrapping_mul(1597334677);
    ((hash >> (bit_idx % 24)) & 1) == 1
}

/// Complete 5×7 bitmap patterns for ASCII letters, digits, and punctuation.
fn ascii_5x7_rows(ch: char) -> Option<[u8; 7]> {
    let rows = match ch.to_ascii_uppercase() {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '0' => [0b01110, 0b10011, 0b10101, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
        '%' => [0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011],
        '$' => [0b00100, 0b01111, 0b10100, 0b01110, 0b00101, 0b11110, 0b00100],
        '@' => [0b01110, 0b10001, 0b10111, 0b10101, 0b10110, 0b10000, 0b01111],
        '#' => [0b01010, 0b01010, 0b11111, 0b01010, 0b11111, 0b01010, 0b01010],
        '&' => [0b01100, 0b10010, 0b10100, 0b01000, 0b10101, 0b10010, 0b01101],
        '*' => [0b00000, 0b00100, 0b10101, 0b01110, 0b10101, 0b00100, 0b00000],
        '+' => [0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        '_' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111],
        '=' => [0b00000, 0b00000, 0b11111, 0b00000, 0b11111, 0b00000, 0b00000],
        '/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        '\\' => [0b10000, 0b01000, 0b01000, 0b00100, 0b00010, 0b00010, 0b00001],
        '|' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        ':' => [0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000],
        ';' => [0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b01000],
        '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00110, 0b00110],
        ',' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00110, 0b00100, 0b01000],
        '\'' => [0b00100, 0b00100, 0b01000, 0b00000, 0b00000, 0b00000, 0b00000],
        '"' => [0b01010, 0b01010, 0b01010, 0b00000, 0b00000, 0b00000, 0b00000],
        '[' => [0b01110, 0b01000, 0b01000, 0b01000, 0b01000, 0b01000, 0b01110],
        ']' => [0b01110, 0b00010, 0b00010, 0b00010, 0b00010, 0b00010, 0b01110],
        '(' => [0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010],
        ')' => [0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000],
        '{' => [0b00110, 0b01000, 0b01000, 0b10000, 0b01000, 0b01000, 0b00110],
        '}' => [0b01100, 0b00010, 0b00010, 0b00001, 0b00010, 0b00010, 0b01100],
        '^' => [0b00100, 0b01010, 0b10001, 0b00000, 0b00000, 0b00000, 0b00000],
        '!' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100],
        '?' => [0b01110, 0b10001, 0b00010, 0b00100, 0b00100, 0b00000, 0b00100],
        '<' => [0b00010, 0b00100, 0b01000, 0b10000, 0b01000, 0b00100, 0b00010],
        '>' => [0b01000, 0b00100, 0b00010, 0b00001, 0b00010, 0b00100, 0b01000],
        '~' => [0b00000, 0b00000, 0b01001, 0b10110, 0b00000, 0b00000, 0b00000],
        _ => return None,
    };
    Some(rows)
}

#[cfg(test)]
mod glyph_tests {
    use super::sample_glyph_8x8;

    fn render_mask(ch: char) -> u64 {
        let mut bits = 0u64;
        for y in 0..8 {
            for x in 0..8 {
                if sample_glyph_8x8(ch, x, y) {
                    bits |= 1u64 << (y * 8 + x);
                }
            }
        }
        bits
    }

    #[test]
    fn hud_letters_digits_and_punctuation_have_distinct_5x7_glyphs() {
        let chars = [
            'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L', 'M', 'N', 'O', 'P', 'Q',
            'R', 'S', 'T', 'U', 'V', 'W', 'X', 'Y', 'Z', '0', '1', '2', '3', '4', '5', '6', '7',
            '8', '9', '%', '$', '@', '#', '[', ']', '(', ')', '_', '-', '.', ',', ':', '/', '+',
        ];
        let mut seen = std::collections::HashSet::new();
        for ch in chars {
            let m = render_mask(ch);
            assert_ne!(m, 0, "Glyph '{ch}' rendered blank");
            assert!(
                seen.insert(m),
                "Glyph '{ch}' collided with another ASCII character bitmap"
            );
        }
    }
}
