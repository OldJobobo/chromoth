pub mod error_diffusion;
pub mod glitch;
pub mod hardware;
pub mod ordered;
pub mod pattern;
pub mod special;

use serde::Serialize;

use crate::palette::PaletteSampler;
use crate::types::{AlgorithmCategory, AlgorithmConfig, AlgorithmId};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlgorithmDescriptor {
    pub id: AlgorithmId,
    pub name: &'static str,
    pub category: AlgorithmCategory,
    pub description: &'static str,
    pub supports_cell_size: bool,
    pub supports_serpentine: bool,
    pub supports_diffusion_strength: bool,
    pub supports_pattern_spread: bool,
    pub supports_glitch_amount: bool,
    pub supports_glitch_frequency: bool,
    pub supports_angle: bool,
}

pub fn algorithm_registry() -> Vec<AlgorithmDescriptor> {
    vec![
        // ================= Error Diffusion (15) =================
        ed_desc(AlgorithmId::FloydSteinberg, "Floyd-Steinberg", "Classic 4-neighbor error diffusion balancing crisp detail and smooth gradients."),
        ed_desc(AlgorithmId::FalseFloydSteinberg, "False Floyd-Steinberg", "Compact 3-neighbor forward diffusion with subtle diagonal grain."),
        ed_desc(AlgorithmId::Atkinson, "Atkinson", "Original Macintosh 6/8 error diffusion producing punchy, high-contrast 1-bit tones."),
        ed_desc(AlgorithmId::JarvisJudiceNinke, "Jarvis-Judice-Ninke", "Wide 12-neighbor 3-row kernel with velvety tonal transitions and crisp edges."),
        ed_desc(AlgorithmId::Stucki, "Stucki", "Sharpened 3-row kernel inspired by JJN with cleaner highlight separation."),
        ed_desc(AlgorithmId::Burkes, "Burkes", "Fast 2-row 7-neighbor simplification of Stucki with tight micro-texture."),
        ed_desc(AlgorithmId::Sierra3, "Sierra 3-Row", "Balanced 10-neighbor 3-row kernel minimizing directional worm artifacts."),
        ed_desc(AlgorithmId::SierraTwoRow, "Two-Row Sierra", "Crisp 2-row diffusion variant with lighter midtone clustering."),
        ed_desc(AlgorithmId::SierraLite, "Sierra Lite", "Minimal 3-neighbor diffusion yielding airy, gritty retro pixel texture."),
        ed_desc(AlgorithmId::StevensonArce, "Stevenson-Arce", "Wide hexagonal-offset 12-neighbor kernel with very low visual banding."),
        ed_desc(AlgorithmId::ShiauFan4, "Shiau-Fan (4)", "Asymmetric 4-weight kernel designed to break up 50% checkerboard artifacts."),
        ed_desc(AlgorithmId::ShiauFan5, "Shiau-Fan (5)", "Extended 5-weight asymmetric diffusion with smoother low-key shadows."),
        ed_desc(AlgorithmId::Fan, "Fan", "Asymmetric 4-neighbor kernel accentuating delicate diagonal dot chains."),
        desc(AlgorithmId::Riemersma, "Riemersma (Hilbert)", AlgorithmCategory::ErrorDiffusion, "Space-filling Hilbert curve diffusion with organic, isotropic texture and zero scanline bias.", false, false, true, false, false, false, false),
        ed_desc(AlgorithmId::VariableDiffusion, "Variable (Ostromoukhov)", "Tone-adaptive diffusion weights tuned by local luminance to eliminate midtone worms."),

        // ================= Ordered Dithering (5) =================
        ord_desc(AlgorithmId::Bayer2x2, "Bayer 2×2", "Chunky 4-level ordered threshold matrix for bold 8-bit graphic texture.", false),
        ord_desc(AlgorithmId::Bayer4x4, "Bayer 4×4", "Iconic 16-level crosshatch ordered matrix for classic arcade and print styles.", false),
        ord_desc(AlgorithmId::Bayer8x8, "Bayer 8×8", "Fine 64-level ordered matrix balancing temporal stability and smooth tones.", false),
        ord_desc(AlgorithmId::Bayer16x16, "Bayer 16×16", "Ultra-fine 256-level ordered matrix for high-detail photographic dithering.", false),
        ord_desc(AlgorithmId::Beehive, "Beehive", "Hexagonal cell-grid ordered dither with decoupled Cell Size—push low to break cells into dotted glitch grids.", true),

        // ================= Pattern Dithering (8) =================
        pat_desc(AlgorithmId::Crosshatch, "Crosshatch", "Engraving-style dual-diagonal hatch strokes layered by shadow density.", true),
        pat_desc(AlgorithmId::DiagonalHatch, "Diagonal Hatch", "Crisp 45-degree linear engraving lines modulated by tone.", true),
        pat_desc(AlgorithmId::HorizontalLines, "Horizontal Lines", "Variable-thickness horizontal scanline pattern with woodcut contrast.", true),
        pat_desc(AlgorithmId::VerticalLines, "Vertical Lines", "Variable-thickness vertical pinstripe pattern driven by luminance.", true),
        pat_desc(AlgorithmId::HalftoneDots, "Halftone Dots", "Clustered-dot circular screen pattern inspired by newsprint and zines.", true),
        pat_desc(AlgorithmId::DiamondGrid, "Diamond Grid", "45-degree rotated diamond halftone lattice transitioning cleanly through midtones.", true),
        pat_desc(AlgorithmId::Stipple, "Organic Stipple", "Jittered cell-center ink stippling evoking pen-and-ink illustration.", true),
        pat_desc(AlgorithmId::BlueNoise, "Blue Noise", "High-frequency aperiodic threshold field with fine film-grain smoothness.", false),

        // ================= Glitch Dithering (17) =================
        desc(AlgorithmId::UniformModulationX, "Uniform Modulation X", AlgorithmCategory::Glitch, "Pulls bright highlights into crisp horizontal scanline strings with resonant carrier carry.", false, false, true, false, true, true, false),
        desc(AlgorithmId::UniformModulationY, "Uniform Modulation Y", AlgorithmCategory::Glitch, "Vertical carrier modulation connecting highlights into dripping column filaments.", false, false, true, false, true, true, false),
        desc(AlgorithmId::ModulationLines, "Modulation Lines", AlgorithmCategory::Glitch, "Analog FM video-synth scanlines whose carrier phase warps with luminance.", true, false, false, true, true, true, true),
        desc(AlgorithmId::WaveDither, "Wave Dither", AlgorithmCategory::Glitch, "Sinusoidal coordinate-warped Bayer threshold for liquid signal distortion.", false, false, false, true, true, true, true),
        desc(AlgorithmId::ErrorOverflow, "Error Overflow", AlgorithmCategory::Glitch, "Over-driven >125% energy error diffusion producing electric highlight halos.", false, true, true, false, true, false, false),
        desc(AlgorithmId::DirectionalBleedX, "Directional Bleed X", AlgorithmCategory::Glitch, "Long-tail horizontal diffusion streak bleeding shadows and highlights sideways.", false, false, true, false, true, false, false),
        desc(AlgorithmId::DirectionalBleedY, "Directional Bleed Y", AlgorithmCategory::Glitch, "Long-tail vertical drip diffusion cascading error downward.", false, false, true, false, true, false, false),
        desc(AlgorithmId::ScanlineDrift, "Scanline Drift", AlgorithmCategory::Glitch, "Per-row horizontal CRT sync slips and line-level threshold jitter.", false, false, false, true, true, true, false),
        desc(AlgorithmId::RowSortDither, "Row Sort Dither", AlgorithmCategory::Glitch, "Threshold-gated horizontal pixel-sorting intervals combined with ordered dithering.", false, false, false, true, true, false, false),
        desc(AlgorithmId::ChannelDesync, "Channel Desync", AlgorithmCategory::Glitch, "Spatially offsets RGB channels before error diffusion for chromatic misregistration.", false, false, true, false, true, false, true),
        desc(AlgorithmId::ThresholdWrap, "Threshold Wrap", AlgorithmCategory::Glitch, "Modulo-wrapped solarization banding fed into ordered threshold quantization.", false, false, false, true, true, false, false),
        desc(AlgorithmId::BitCrushDiffusion, "Bit-Crush Diffusion", AlgorithmCategory::Glitch, "Hard bit-plane truncation mid-diffusion producing jagged 4-bit console staircases.", false, false, true, false, true, false, false),
        desc(AlgorithmId::BlockCorrupt, "Block Corrupt", AlgorithmCategory::Glitch, "Macroblock-aligned offset jumps simulating corrupted MPEG/JPEG packets.", true, false, false, true, true, false, false),
        desc(AlgorithmId::SignalInterference, "Signal Interference", AlgorithmCategory::Glitch, "Beat-frequency RF carrier moiré static overlaid on ordered quantization.", false, false, false, true, true, true, false),
        desc(AlgorithmId::FeedbackEcho, "Feedback Echo", AlgorithmCategory::Glitch, "Multi-tap long-delay horizontal error diffusion producing ghosted analog echoes.", false, false, true, false, true, true, false),
        desc(AlgorithmId::PixelTear, "Pixel Tear", AlgorithmCategory::Glitch, "Horizontal VHS tearing bands slicing across scanlines.", true, false, false, true, true, false, false),
        desc(AlgorithmId::BitplaneXor, "Bitplane XOR", AlgorithmCategory::Glitch, "Fractal bitwise XOR coordinate pattern ('Munching Squares') threshold modulation.", false, false, false, true, true, true, false),

        // ================= Special & Halftone (18) =================
        desc(AlgorithmId::CmykHalftone, "CMYK Halftone", AlgorithmCategory::Special, "Authentic 4-channel angled subtractive CMYK rosette halftone plate (15°/75°/0°/45°).", true, false, false, true, false, false, true),
        desc(AlgorithmId::MonoHalftoneCircle, "Halftone Circle", AlgorithmCategory::Special, "Rotatable circular print halftone screen with area-accurate dot growth.", true, false, false, true, false, false, true),
        desc(AlgorithmId::HalftoneEllipse, "Halftone Ellipse", AlgorithmCategory::Special, "Elliptical offset print screen transitioning smoothly through 50% midtones.", true, false, false, true, false, false, true),
        desc(AlgorithmId::HalftoneLineScreen, "Halftone Line Screen", AlgorithmCategory::Special, "Rotatable anti-aliased shape-bent copperplate engraving line screen.", true, false, false, true, true, false, true),
        desc(AlgorithmId::HalftoneSquare, "Halftone Square", AlgorithmCategory::Special, "Sharp rotatable square-dot mosaic halftone screen.", true, false, false, true, false, false, true),
        desc(AlgorithmId::ConcentricRings, "Concentric Rings", AlgorithmCategory::Special, "Radial bullseye engraving rings expanding from canvas center.", true, false, false, true, false, false, false),
        desc(AlgorithmId::SpiralHalftone, "Spiral Halftone", AlgorithmCategory::Special, "Archimedean continuous spiral line engraving inspired by vintage banknotes.", true, false, false, true, false, true, false),
        desc(AlgorithmId::ContourEdgeDither, "Contour Edge Dither", AlgorithmCategory::Special, "Sobel edge-weighted diffusion reinforcing crisp ink outlines around subjects.", false, true, true, false, true, false, false),
        desc(AlgorithmId::CrtPhosphorMask, "CRT Aperture Grille", AlgorithmCategory::Special, "Vertical RGB phosphor subpixel triads with scanline attenuation.", true, false, false, false, true, false, false),
        desc(AlgorithmId::CrtShadowMask, "CRT Shadow Mask", AlgorithmCategory::Special, "Staggered delta-triad CRT shadow mask for retro broadcast monitors.", true, false, false, false, true, false, false),
        desc(AlgorithmId::WoodcutEngraving, "Woodcut Engraving", AlgorithmCategory::Special, "Hand-carved relief grooves with secondary shadow cross-cuts.", true, false, false, true, true, false, true),
        desc(AlgorithmId::MezzotintGrain, "Mezzotint Grain", AlgorithmCategory::Special, "Directional copperplate burin-scratched intaglio grain texture.", true, false, false, true, false, false, true),
        desc(AlgorithmId::RisoDuotone, "Riso Duotone", AlgorithmCategory::Special, "Two-plate angled risograph overprint using dark and accent swatches from your palette.", true, false, false, false, false, false, true),
        desc(AlgorithmId::VoronoiMosaic, "Voronoi Mosaic", AlgorithmCategory::Special, "Cellular Voronoi facet dithering with edge-weighted stipple contours.", true, false, false, true, false, false, false),
        desc(AlgorithmId::ReactionStripes, "Reaction Stripes", AlgorithmCategory::Special, "Organic Turing-inspired labyrinth and zebra threshold waves.", false, false, false, true, true, true, false),
        desc(AlgorithmId::OpticalMoire, "Optical Moiré", AlgorithmCategory::Special, "Dual rotated interference gratings producing hypnotic op-art moiré beats.", true, false, false, true, true, false, true),
        desc(AlgorithmId::LissajousWeave, "Lissajous Weave", AlgorithmCategory::Special, "Harmonic orthogonal sine-lattice evoking woven jacquard and embroidery stitches.", true, false, false, true, false, true, false),
        desc(AlgorithmId::XeroxGrain, "Xerox Grain", AlgorithmCategory::Special, "Gritty photocopy toner scatter noise threshold for zine and punk print art.", false, false, false, true, false, false, false),

        // ================= Vintage Hardware (4) =================
        desc(AlgorithmId::ZxSpectrumClash, "ZX Spectrum Clash", AlgorithmCategory::Hardware, "Authentic 8×8 attribute-clash blocks limited to 2 colors (Ink + Paper) from the 15-color Sinclair palette.", false, false, false, true, true, false, false),
        desc(AlgorithmId::C64Multicolor, "C64 Multicolor", AlgorithmCategory::Hardware, "Double-wide 4×8 Commodore 64 multicolor cells using the 16-color Pepto palette (1 global bg + 3 cell colors).", false, false, false, true, false, false, false),
        desc(AlgorithmId::GameBoyDmg, "Game Boy DMG LCD", AlgorithmCategory::Hardware, "4-shade reflective olive-green DMG-01 dot matrix with physical subpixel gap and crystal drop-shadow.", true, false, false, true, true, false, false),
        desc(AlgorithmId::Apple2Artifact, "Apple II Artifact", AlgorithmCategory::Hardware, "1-bit Hi-Res scanlines demodulated into authentic Violet/Green and Blue/Orange NTSC artifact chroma fringes.", false, false, false, true, true, false, false),
    ]
}

#[allow(clippy::too_many_arguments)]
fn desc(
    id: AlgorithmId,
    name: &'static str,
    category: AlgorithmCategory,
    description: &'static str,
    supports_cell_size: bool,
    supports_serpentine: bool,
    supports_diffusion_strength: bool,
    supports_pattern_spread: bool,
    supports_glitch_amount: bool,
    supports_glitch_frequency: bool,
    supports_angle: bool,
) -> AlgorithmDescriptor {
    AlgorithmDescriptor {
        id,
        name,
        category,
        description,
        supports_cell_size,
        supports_serpentine,
        supports_diffusion_strength,
        supports_pattern_spread,
        supports_glitch_amount,
        supports_glitch_frequency,
        supports_angle,
    }
}

fn ed_desc(id: AlgorithmId, name: &'static str, description: &'static str) -> AlgorithmDescriptor {
    desc(id, name, AlgorithmCategory::ErrorDiffusion, description, false, true, true, false, false, false, false)
}

fn ord_desc(
    id: AlgorithmId,
    name: &'static str,
    description: &'static str,
    supports_cell_size: bool,
) -> AlgorithmDescriptor {
    desc(id, name, AlgorithmCategory::Ordered, description, supports_cell_size, false, false, true, false, false, false)
}

fn pat_desc(
    id: AlgorithmId,
    name: &'static str,
    description: &'static str,
    supports_cell_size: bool,
) -> AlgorithmDescriptor {
    desc(id, name, AlgorithmCategory::Pattern, description, supports_cell_size, false, false, true, false, false, false)
}

pub fn dispatch_algorithm(
    pixels: &[[f32; 4]],
    width: u32,
    height: u32,
    cfg: &AlgorithmConfig,
    sampler: &PaletteSampler,
) -> Vec<u8> {
    match cfg.id {
        AlgorithmId::FloydSteinberg
        | AlgorithmId::FalseFloydSteinberg
        | AlgorithmId::Atkinson
        | AlgorithmId::JarvisJudiceNinke
        | AlgorithmId::Stucki
        | AlgorithmId::Burkes
        | AlgorithmId::Sierra3
        | AlgorithmId::SierraTwoRow
        | AlgorithmId::SierraLite
        | AlgorithmId::StevensonArce
        | AlgorithmId::ShiauFan4
        | AlgorithmId::ShiauFan5
        | AlgorithmId::Fan
        | AlgorithmId::Riemersma
        | AlgorithmId::VariableDiffusion => {
            error_diffusion::run_error_diffusion(pixels, width, height, cfg, sampler)
        }
        AlgorithmId::Bayer2x2
        | AlgorithmId::Bayer4x4
        | AlgorithmId::Bayer8x8
        | AlgorithmId::Bayer16x16
        | AlgorithmId::Beehive => {
            #[cfg(feature = "gpu")]
            if crate::gpu_bridge::should_use_gpu_for_size(width, height) {
                if let Ok(out) = crate::gpu_bridge::run_gpu_parallel_dither(
                    pixels, width, height, cfg, sampler,
                ) {
                    return out;
                }
            }
            ordered::run_ordered(pixels, width, height, cfg, sampler)
        }
        AlgorithmId::Crosshatch
        | AlgorithmId::DiagonalHatch
        | AlgorithmId::HorizontalLines
        | AlgorithmId::VerticalLines
        | AlgorithmId::HalftoneDots
        | AlgorithmId::DiamondGrid
        | AlgorithmId::Stipple
        | AlgorithmId::BlueNoise => {
            #[cfg(feature = "gpu")]
            if crate::gpu_bridge::should_use_gpu_for_size(width, height) {
                if let Ok(out) = crate::gpu_bridge::run_gpu_parallel_dither(
                    pixels, width, height, cfg, sampler,
                ) {
                    return out;
                }
            }
            pattern::run_pattern(pixels, width, height, cfg, sampler)
        }
        AlgorithmId::UniformModulationX
        | AlgorithmId::UniformModulationY
        | AlgorithmId::ModulationLines
        | AlgorithmId::WaveDither
        | AlgorithmId::ErrorOverflow
        | AlgorithmId::DirectionalBleedX
        | AlgorithmId::DirectionalBleedY
        | AlgorithmId::ScanlineDrift
        | AlgorithmId::RowSortDither
        | AlgorithmId::ChannelDesync
        | AlgorithmId::ThresholdWrap
        | AlgorithmId::BitCrushDiffusion
        | AlgorithmId::BlockCorrupt
        | AlgorithmId::SignalInterference
        | AlgorithmId::FeedbackEcho
        | AlgorithmId::PixelTear
        | AlgorithmId::BitplaneXor => glitch::run_glitch(pixels, width, height, cfg, sampler),
        AlgorithmId::CmykHalftone
        | AlgorithmId::MonoHalftoneCircle
        | AlgorithmId::HalftoneEllipse
        | AlgorithmId::HalftoneLineScreen
        | AlgorithmId::HalftoneSquare
        | AlgorithmId::ConcentricRings
        | AlgorithmId::SpiralHalftone
        | AlgorithmId::ContourEdgeDither
        | AlgorithmId::CrtPhosphorMask
        | AlgorithmId::CrtShadowMask
        | AlgorithmId::WoodcutEngraving
        | AlgorithmId::MezzotintGrain
        | AlgorithmId::RisoDuotone
        | AlgorithmId::VoronoiMosaic
        | AlgorithmId::ReactionStripes
        | AlgorithmId::OpticalMoire
        | AlgorithmId::LissajousWeave
        | AlgorithmId::XeroxGrain => special::run_special(pixels, width, height, cfg, sampler),
        AlgorithmId::ZxSpectrumClash
        | AlgorithmId::C64Multicolor
        | AlgorithmId::GameBoyDmg
        | AlgorithmId::Apple2Artifact => hardware::run_hardware(pixels, width, height, cfg),
    }
}
