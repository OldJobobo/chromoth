use std::collections::HashSet;

use chromoth_core::{
    build_effect_layer, builtin_presets, engine_schema_json, generate_sample_image, render_frame,
    render_frame_at_time, AlgorithmId, EffectLayer, EffectParams, ImageFrame, PipelineConfig,
};
use serde_json::json;

#[test]
fn zx_spectrum_enforces_two_colors_per_8x8_block_and_clean_black() {
    let sample = generate_sample_image(128, 96);
    let mut cfg = PipelineConfig::default();
    cfg.algorithm.id = AlgorithmId::ZxSpectrumClash;
    cfg.algorithm.scale = 1;

    let out = render_frame(&sample, &cfg, None).expect("zx spectrum render");
    assert_eq!(out.frame.width, 128);
    assert_eq!(out.frame.height, 96);

    // Every 8x8 cell must contain at most 2 distinct RGB colors (Ink + Paper)
    for by in 0..(96 / 8) {
        for bx in 0..(128 / 8) {
            let mut colors = HashSet::new();
            for dy in 0..8 {
                for dx in 0..8 {
                    let idx = ((by * 8 + dy) * 128 + (bx * 8 + dx)) * 4;
                    colors.insert((
                        out.frame.rgba[idx],
                        out.frame.rgba[idx + 1],
                        out.frame.rgba[idx + 2],
                    ));
                }
            }
            assert!(
                colors.len() <= 2,
                "8x8 block ({bx},{by}) had {} colors (expected <= 2)",
                colors.len()
            );
        }
    }

    // Pure black input must remain pure #000000
    let black = ImageFrame::new(32, 32, vec![0, 0, 0, 255].repeat(32 * 32)).unwrap();
    let out_black = render_frame(&black, &cfg, None).unwrap();
    assert!(out_black
        .frame
        .rgba
        .chunks_exact(4)
        .all(|px| px[0] == 0 && px[1] == 0 && px[2] == 0));
}

#[test]
fn c64_multicolor_uses_double_wide_pixels_and_max_four_colors_per_cell() {
    let sample = generate_sample_image(128, 96);
    let mut cfg = PipelineConfig::default();
    cfg.algorithm.id = AlgorithmId::C64Multicolor;
    cfg.algorithm.scale = 1;

    let out = render_frame(&sample, &cfg, None).expect("c64 multicolor render");

    // Adjacent even/odd horizontal pixels must match (2:1 double-wide pixel aspect)
    for y in 0..96 {
        for x in (0..128).step_by(2) {
            let i0 = (y * 128 + x) * 4;
            let i1 = (y * 128 + x + 1) * 4;
            assert_eq!(
                &out.frame.rgba[i0..i0 + 3],
                &out.frame.rgba[i1..i1 + 3],
                "C64 pixel pair ({x},{y}) not double-wide"
            );
        }
    }

    // Every 8x8 cell (4x8 double-wide) has at most 4 unique colors
    for by in 0..(96 / 8) {
        for bx in 0..(128 / 8) {
            let mut colors = HashSet::new();
            for dy in 0..8 {
                for dx in 0..8 {
                    let idx = ((by * 8 + dy) * 128 + (bx * 8 + dx)) * 4;
                    colors.insert((
                        out.frame.rgba[idx],
                        out.frame.rgba[idx + 1],
                        out.frame.rgba[idx + 2],
                    ));
                }
            }
            assert!(
                colors.len() <= 4,
                "C64 cell ({bx},{by}) had {} colors (expected <= 4)",
                colors.len()
            );
        }
    }
}

#[test]
fn gameboy_dmg_and_apple2_artifact_render_authentically() {
    let sample = generate_sample_image(128, 96);

    // Game Boy DMG LCD
    let mut gb_cfg = PipelineConfig::default();
    gb_cfg.algorithm.id = AlgorithmId::GameBoyDmg;
    gb_cfg.algorithm.scale = 1;
    gb_cfg.algorithm.cell_size = 4.0;
    let gb_out = render_frame(&sample, &gb_cfg, None).expect("gameboy dmg render");
    assert_eq!(gb_out.frame.rgba.len(), 128 * 96 * 4);
    // Authentic DMG olive LCD always has G >= R and G > B across the matrix
    assert!(gb_out
        .frame
        .rgba
        .chunks_exact(4)
        .all(|px| px[1] >= px[0] && px[1] > px[2]));

    // Apple II Artifact Chroma
    let mut a2_cfg = PipelineConfig::default();
    a2_cfg.algorithm.id = AlgorithmId::Apple2Artifact;
    a2_cfg.algorithm.scale = 1;
    a2_cfg.algorithm.glitch_amount = 0.0;
    let a2_out = render_frame(&sample, &a2_cfg, None).expect("apple2 artifact render");
    let unique: HashSet<(u8, u8, u8)> = a2_out
        .frame
        .rgba
        .chunks_exact(4)
        .map(|px| (px[0], px[1], px[2]))
        .collect();
    assert!(
        unique.len() >= 3 && unique.len() <= 6,
        "Apple II pure artifact should yield 3..=6 colors, got {}",
        unique.len()
    );

    // Pure black stays #000000 in Apple II mode
    let black = ImageFrame::new(32, 32, vec![0, 0, 0, 255].repeat(32 * 32)).unwrap();
    let a2_black = render_frame(&black, &a2_cfg, None).unwrap();
    assert!(a2_black
        .frame
        .rgba
        .chunks_exact(4)
        .all(|px| px[0] == 0 && px[1] == 0 && px[2] == 0));
}

#[test]
fn ntsc_vhs_effect_animates_deterministically_and_builds_via_control() {
    let sample = generate_sample_image(160, 120);
    let layer = build_effect_layer(
        "ntsc_vhs",
        "fx_ntsc".into(),
        Some(&json!({ "chromaBleed": 0.65, "crtCurve": 0.45, "snow": 0.25 })),
    )
    .expect("build ntsc_vhs layer");

    match &layer.params {
        EffectParams::NtscVhs {
            chroma_bleed,
            crt_curve,
            snow,
            ..
        } => {
            assert!((*chroma_bleed - 0.65).abs() < 1e-5);
            assert!((*crt_curve - 0.45).abs() < 1e-5);
            assert!((*snow - 0.25).abs() < 1e-5);
        }
        other => panic!("Expected NtscVhs, got {other:?}"),
    }

    let mut cfg = PipelineConfig::default();
    cfg.effect_stack = vec![layer];

    let f0_a = render_frame_at_time(&sample, &cfg, &[], 0, None).unwrap();
    let f0_b = render_frame_at_time(&sample, &cfg, &[], 0, None).unwrap();
    let f12 = render_frame_at_time(&sample, &cfg, &[], 12, None).unwrap();

    // Deterministic per frame
    assert_eq!(f0_a.frame.rgba, f0_b.frame.rgba);
    // Animates across frames (dot crawl / tape jitter / head switch)
    assert_ne!(f0_a.frame.rgba, f12.frame.rgba);

    // Curved CRT corner pixel (0,0) should be black bezel
    assert_eq!(&f0_a.frame.rgba[0..3], &[0, 0, 0]);

    // Clean-black void test with snow = 0 and crt_curve = 0
    let mut black_cfg = PipelineConfig::default();
    black_cfg.color.palette_id = "pure_bw".into();
    black_cfg.effect_stack = vec![EffectLayer {
        id: "fx_ntsc_clean".into(),
        enabled: true,
                        mix: 1.0,
        params: EffectParams::NtscVhs {
            chroma_bleed: 0.6,
            luma_ring: 0.5,
            dot_crawl: 0.5,
            tape_jitter: 0.3,
            head_switch: 0.0,
            snow: 0.0,
            crt_curve: 0.0,
            step_frames: 1,
            carrier_comets: 0.0,
        },
    }];
    let black = ImageFrame::new(64, 64, vec![0, 0, 0, 255].repeat(64 * 64)).unwrap();
    let black_out = render_frame(&black, &black_cfg, None).unwrap();
    assert!(black_out
        .frame
        .rgba
        .chunks_exact(4)
        .all(|px| px[0] == 0 && px[1] == 0 && px[2] == 0));
}

#[test]
fn phase2_presets_and_schema_are_valid() {
    let schema = engine_schema_json();
    assert!(schema["effectKinds"]
        .as_array()
        .unwrap()
        .iter()
        .any(|k| k == "ntsc_vhs"));

    let sample = generate_sample_image(128, 96);
    let presets = builtin_presets();
    for id in [
        "builtin_zx_spectrum_clash",
        "builtin_gameboy_dmg",
        "builtin_ntsc_vhs_broadcast",
    ] {
        let p = presets
            .iter()
            .find(|p| p.id == id)
            .unwrap_or_else(|| panic!("Missing preset {id}"));
        let out = render_frame(&sample, &p.config, None).expect("preset render");
        assert_eq!(out.frame.width, 128);
        assert_eq!(out.frame.height, 96);
    }
}
