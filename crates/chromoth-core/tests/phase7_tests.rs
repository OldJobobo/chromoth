use chromoth_core::{
    builtin_palettes, encode_png_bytes, export_frame_to_svg, generate_sample_image,
    load_project_bytes, render_frame, run_batch_processing, save_project_bytes, BatchOutputFormat,
    BatchResizeMode, PipelineConfig, SvgExportMode,
};

#[test]
fn vector_svg_export_merges_contours_for_embroidery_and_color_layers() {
    let sample = generate_sample_image(96, 64);
    let mut cfg = PipelineConfig::default();
    cfg.algorithm.scale = 4;
    cfg.color.palette_id = "riso_crimson".into();
    cfg.color.depth = 3;

    let out = render_frame(&sample, &cfg, None).unwrap();

    // Black print / embroidery vector export
    let mono = export_frame_to_svg(
        &out.frame,
        SvgExportMode::BlackEmbroidery {
            threshold: 0.5,
            invert: false,
        },
        cfg.algorithm.scale,
    );
    assert_eq!(mono.layer_count, 1);
    assert!(mono.contour_count > 0);
    assert!(mono.svg.contains(r##"fill="#000000""##));
    assert!(mono.svg.contains(r#"fill-rule="evenodd""#));

    // Multi-layer color SVG export
    let color = export_frame_to_svg(&out.frame, SvgExportMode::ColorLayers, cfg.algorithm.scale);
    assert_eq!(color.layer_count, 3);
    assert!(color.contour_count >= 3);
}

#[test]
fn chromoth_project_bundle_roundtrips_media_config_and_palette() {
    let sample = generate_sample_image(80, 64);
    let mut cfg = PipelineConfig::default();
    cfg.algorithm.scale = 3;
    cfg.pre_adjust.contrast = 0.25;
    let pal = builtin_palettes()[4].clone();

    let bytes = save_project_bytes(&sample, "Hero Skull", &cfg, Some(pal.clone())).unwrap();
    let loaded = load_project_bytes(&bytes).unwrap();

    assert_eq!(loaded.source_name, "Hero Skull");
    assert_eq!(loaded.source.width, 80);
    assert_eq!(loaded.source.height, 64);
    assert_eq!(loaded.source.rgba, sample.rgba);
    assert_eq!(loaded.config.algorithm.scale, 3);
    assert_eq!(loaded.embedded_palette.unwrap().id, pal.id);
}

#[test]
fn batch_processor_handles_multiple_images_and_formats() {
    let dir = std::env::temp_dir().join("chromoth_batch_test");
    let out_dir = dir.join("out");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let img1 = generate_sample_image(64, 48);
    let img2 = generate_sample_image(80, 60);
    let p1 = dir.join("a.png");
    let p2 = dir.join("b.png");
    std::fs::write(&p1, encode_png_bytes(&img1).unwrap()).unwrap();
    std::fs::write(&p2, encode_png_bytes(&img2).unwrap()).unwrap();

    let cfg = PipelineConfig::default();
    let report = run_batch_processing(
        &[p1, p2],
        &out_dir,
        &cfg,
        &[],
        BatchResizeMode::NormalizeMaxDim { max_dim: 64 },
        BatchOutputFormat::SvgBlack,
        1,
    )
    .unwrap();

    assert_eq!(report.processed, 2);
    assert_eq!(report.failed, 0);
    assert!(report.total_bytes > 0);
    assert!(out_dir.join("a-chromoth.svg").exists());
    assert!(out_dir.join("b-chromoth.svg").exists());

    let _ = std::fs::remove_dir_all(&dir);
}
