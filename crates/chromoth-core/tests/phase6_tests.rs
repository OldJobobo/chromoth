use chromoth_core::{
    ascii_charsets, generate_sample_image, import_shape_mask_from_image, render_ascii_text,
    render_frame_at_time, BuiltinShape, PipelineConfig, RenderMode, ShapeDistribution,
};

#[test]
fn ascii_engine_has_48_charsets_neo_glow_and_true_txt_export() {
    let sets = ascii_charsets();
    assert_eq!(sets.len(), 48);

    let sample = generate_sample_image(160, 120);
    let mut cfg = PipelineConfig::default();
    cfg.mode = RenderMode::Ascii;
    cfg.ascii.charset_id = "braille_8".into();
    cfg.ascii.cell_size = 8;
    cfg.ascii.neo_glow.enabled = true;

    let f0 = render_frame_at_time(&sample, &cfg, &[], 0, None).unwrap();
    let f6 = render_frame_at_time(&sample, &cfg, &[], 6, None).unwrap();
    assert_eq!(f0.frame.width, 160);
    assert_eq!(f0.frame.height, 120);
    // Neo Glow sweep animates over frames
    assert_ne!(f0.frame.rgba, f6.frame.rgba);

    // Custom character injection + true character-grid .txt export
    cfg.ascii.custom_chars = " .CHROMOTH".into();
    let txt = render_ascii_text(&sample, &cfg, 0).unwrap();
    let lines: Vec<&str> = txt.lines().collect();
    assert_eq!(lines.len(), 15); // 120 / 8
    assert_eq!(lines[0].chars().count(), 20); // 160 / 8
}

#[test]
fn shape_shifter_renders_all_distributions_and_custom_masks() {
    let sample = generate_sample_image(128, 96);
    let custom = import_shape_mask_from_image(&sample, "Test Mask");
    assert_eq!(custom.size, 32);
    assert_eq!(custom.mask.len(), 1024);

    for dist in [
        ShapeDistribution::Grid,
        ShapeDistribution::Hex,
        ShapeDistribution::Jittered,
    ] {
        let mut cfg = PipelineConfig::default();
        cfg.mode = RenderMode::ShapeShifter;
        cfg.shape_shifter.distribution = dist;
        cfg.shape_shifter.custom_shapes = vec![custom.clone()];
        cfg.shape_shifter.bands[2].shape = BuiltinShape::Skull;
        cfg.shape_shifter.bands[3].custom_shape_id = Some(custom.id.clone());

        let out = render_frame_at_time(&sample, &cfg, &[], 0, None).unwrap();
        assert_eq!(out.frame.width, 128);
        assert_eq!(out.frame.height, 96);
    }
}
