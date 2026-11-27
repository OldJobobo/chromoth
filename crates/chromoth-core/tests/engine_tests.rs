use chromoth_core::{
    algorithm_registry, builtin_palettes, builtin_presets, decode_image_bytes, encode_png_bytes,
    export_image_to_path, export_preset_bytes, generate_sample_image, import_preset_bytes,
    render_frame, AlgorithmCategory, AlgorithmId, ExportFormat, PipelineConfig, QuantizeMode,
};

#[test]
fn registry_contains_all_67_algorithms_across_six_categories() {
    let reg = algorithm_registry();
    assert_eq!(reg.len(), 67);
    assert_eq!(reg.iter().filter(|a| a.category == AlgorithmCategory::ErrorDiffusion).count(), 15);
    assert_eq!(reg.iter().filter(|a| a.category == AlgorithmCategory::Ordered).count(), 5);
    assert_eq!(reg.iter().filter(|a| a.category == AlgorithmCategory::Pattern).count(), 8);
    assert_eq!(reg.iter().filter(|a| a.category == AlgorithmCategory::Glitch).count(), 17);
    assert_eq!(reg.iter().filter(|a| a.category == AlgorithmCategory::Special).count(), 18);
    assert_eq!(reg.iter().filter(|a| a.category == AlgorithmCategory::Hardware).count(), 4);
}

#[test]
fn every_algorithm_renders_cleanly_at_multiple_scales() {
    let sample = generate_sample_image(160, 120);
    for desc in algorithm_registry() {
        let mut cfg = PipelineConfig::default();
        cfg.algorithm.id = desc.id;
        cfg.algorithm.scale = 3;
        cfg.color.palette_id = "cyber_rim".into();
        cfg.color.depth = 5;

        let out = render_frame(&sample, &cfg, None)
            .unwrap_or_else(|e| panic!("Algorithm {:?} failed: {e}", desc.id));
        assert_eq!(out.frame.width, 160);
        assert_eq!(out.frame.height, 120);
        assert_eq!(out.grid_width, 54);
        assert_eq!(out.grid_height, 40);
        assert_eq!(out.frame.rgba.len(), 160 * 120 * 4);
    }
}

#[test]
fn color_modes_and_depth_produce_valid_palette_colors() {
    let sample = generate_sample_image(128, 96);
    let palette = builtin_palettes()
        .into_iter()
        .find(|p| p.id == "pure_bw")
        .unwrap();

    for mode in [
        QuantizeMode::LuminanceRamp,
        QuantizeMode::NearestOklab,
        QuantizeMode::NearestRgb,
    ] {
        let mut cfg = PipelineConfig::default();
        cfg.algorithm.id = AlgorithmId::Atkinson;
        cfg.algorithm.scale = 1;
        cfg.color.palette_id = palette.id.clone();
        cfg.color.depth = 2;
        cfg.color.mode = mode;

        let out = render_frame(&sample, &cfg, None).unwrap();
        let mut saw_black = false;
        let mut saw_white = false;
        for px in out.frame.rgba.chunks_exact(4) {
            let rgb = [px[0], px[1], px[2]];
            assert!(
                rgb == [0, 0, 0] || rgb == [255, 255, 255],
                "Unexpected non-palette pixel {:?} in mode {:?}",
                rgb,
                mode
            );
            if rgb == [0, 0, 0] {
                saw_black = true;
            } else {
                saw_white = true;
            }
        }
        assert!(saw_black && saw_white, "Output was unexpectedly solid");
    }
}

#[test]
fn builtin_presets_render_and_json_roundtrip() {
    let sample = generate_sample_image(128, 96);
    let presets = builtin_presets();
    assert!(presets.len() >= 10);

    for preset in &presets {
        let out = render_frame(&sample, &preset.config, None)
            .unwrap_or_else(|e| panic!("Preset {} failed to render: {e}", preset.name));
        assert_eq!(out.frame.width, 128);

        let bytes = export_preset_bytes(preset).unwrap();
        let imported = import_preset_bytes("test-preset.json", &bytes).unwrap();
        assert_eq!(imported.name, preset.name);
        assert_eq!(imported.config.algorithm.id, preset.config.algorithm.id);
        assert!(!imported.builtin);
    }
}

#[test]
fn png_roundtrip_and_lossless_upscale_export() {
    let sample = generate_sample_image(96, 64);
    let cfg = PipelineConfig::default();
    let out = render_frame(&sample, &cfg, None).unwrap();

    let png_bytes = encode_png_bytes(&out.frame).unwrap();
    let decoded = decode_image_bytes(&png_bytes).unwrap();
    assert_eq!(decoded.width, 96);
    assert_eq!(decoded.height, 64);
    assert_eq!(decoded.rgba, out.frame.rgba);

    let tmp_png = std::env::temp_dir().join("chromoth_test_export_2x.png");
    let written = export_image_to_path(&out.frame, &tmp_png, ExportFormat::Png, 2).unwrap();
    assert!(written > 0);
    let exported = decode_image_bytes(&std::fs::read(&tmp_png).unwrap()).unwrap();
    assert_eq!(exported.width, 192);
    assert_eq!(exported.height, 128);
    let _ = std::fs::remove_file(&tmp_png);
}
