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
fn chromoth_project_bundle_preserves_tri_state_dither_fade_metadata() {
    let sample = generate_sample_image(32, 32);

    // 1. Legacy project (ditherFade omitted) stays omitted after roundtrip
    let mut legacy_val = serde_json::to_value(PipelineConfig::default()).unwrap();
    legacy_val
        .get_mut("timeline")
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove("ditherFade");
    let legacy_cfg: PipelineConfig = serde_json::from_value(legacy_val).unwrap();
    assert!(legacy_cfg.timeline.dither_fade.is_none());
    let legacy_bytes = save_project_bytes(&sample, "legacy", &legacy_cfg, None).unwrap();
    let legacy_loaded = load_project_bytes(&legacy_bytes).unwrap();
    assert!(legacy_loaded.config.timeline.dither_fade.is_none());
    let legacy_out = serde_json::to_value(&legacy_loaded.config).unwrap();
    assert!(legacy_out["timeline"].get("ditherFade").is_none());

    // 2. Current project with fades explicitly disabled (ditherFade: null) preserves null
    let disabled_cfg = PipelineConfig::default();
    assert!(matches!(disabled_cfg.timeline.dither_fade, Some(None)));
    let disabled_bytes = save_project_bytes(&sample, "disabled", &disabled_cfg, None).unwrap();
    let disabled_loaded = load_project_bytes(&disabled_bytes).unwrap();
    assert!(matches!(disabled_loaded.config.timeline.dither_fade, Some(None)));
    let disabled_out = serde_json::to_value(&disabled_loaded.config).unwrap();
    assert_eq!(disabled_out["timeline"].get("ditherFade"), Some(&serde_json::Value::Null));

    // 3. Active fade metadata roundtrips intact
    let mut active_val = serde_json::to_value(PipelineConfig::default()).unwrap();
    active_val["timeline"]["ditherFade"] = serde_json::json!({
        "inEnabled": true,
        "outEnabled": false,
        "fadeFrames": 12,
        "brightnessFrames": [0, 12],
        "scaleFrames": [0, 12],
        "replacedBrightness": [],
        "replacedScale": []
    });
    let active_cfg: PipelineConfig = serde_json::from_value(active_val).unwrap();
    let active_bytes = save_project_bytes(&sample, "active", &active_cfg, None).unwrap();
    let active_loaded = load_project_bytes(&active_bytes).unwrap();
    let st = active_loaded
        .config
        .timeline
        .dither_fade
        .as_ref()
        .and_then(|inner| inner.as_ref())
        .expect("active ditherFade state");
    assert!(st.in_enabled);
    assert!(!st.out_enabled);
    assert_eq!(st.fade_frames, Some(12));
    assert_eq!(st.brightness_frames, vec![0, 12]);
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

#[test]
fn non_finite_config_and_unsupported_project_versions_are_rejected() {
    use chromoth_core::{apply_config_patch, load_project_bytes, validate_pipeline_config};
    use std::io::Write;

    let base = PipelineConfig::default();

    // 1. JSON number overflowing f32 (1e100 -> f32::INFINITY) must be rejected by apply_config_patch
    let err = apply_config_patch(&base, &serde_json::json!({ "preAdjust": { "brightness": 1e100 } }))
        .expect_err("1e100 brightness must be rejected");
    assert!(
        err.to_string().contains("non-finite") || err.to_string().contains("Invalid"),
        "unexpected error: {err}"
    );

    // 2. Direct NaN config must fail validation and save_project_bytes
    let mut bad = base.clone();
    bad.pre_adjust.brightness = f32::NAN;
    assert!(validate_pipeline_config(&bad).is_err());
    let sample = generate_sample_image(16, 16);
    assert!(save_project_bytes(&sample, "bad", &bad, None).is_err());

    // 2b. Finite config whose serialized manifest exceeds 16 MiB must be rejected at save time
    let mut huge_cfg = base.clone();
    huge_cfg.shape_shifter.custom_shapes = (0..1100)
        .map(|i| chromoth_core::CustomShape {
            id: format!("mask_{i}"),
            name: format!("Mask {i}"),
            size: 32,
            mask: vec![255u8; 32 * 32],
        })
        .collect();
    assert!(
        save_project_bytes(&sample, "huge", &huge_cfg, None).is_err(),
        "manifest > 16 MiB must be rejected by save_project_bytes"
    );

    // 3. Unsupported format ID and future version 999 must be rejected by load_project_bytes
    for (fmt, ver) in [("unknown_format", 2u32), ("chromoth_project", 999u32)] {
        let mut cur = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut cur);
            let opts = zip::write::SimpleFileOptions::default();
            z.start_file("project.json", opts).unwrap();
            let manifest = serde_json::json!({
                "format": fmt,
                "version": ver,
                "sourceName": "test.png",
                "config": PipelineConfig::default(),
                "embeddedPalette": null
            });
            z.write_all(manifest.to_string().as_bytes()).unwrap();
            z.start_file("source.png", opts).unwrap();
            z.write_all(&encode_png_bytes(&sample).unwrap()).unwrap();
            z.finish().unwrap();
        }
        assert!(
            load_project_bytes(&cur.into_inner()).is_err(),
            "format={fmt} version={ver} must be rejected"
        );
    }
}

#[test]
fn plotter_svg_ascii_txt_use_generator_and_svg_strips_xml_control_chars() {
    use chromoth_core::{
        export_plotter_to_svg, export_riso_plates_to_svg, render_ascii_text, AlgorithmId,
        ImageFrame, RenderMode,
    };

    let solid_black = ImageFrame::new(64, 64, vec![0u8; 64 * 64 * 4]).unwrap();
    let solid_white = ImageFrame::new(64, 64, vec![255u8; 64 * 64 * 4]).unwrap();

    // 1. With generator enabled, two totally different same-size sources must yield identical Plotter SVG and ASCII TXT
    let mut cfg = PipelineConfig::default();
    cfg.generator.enabled = true;
    cfg.mode = RenderMode::Plotter;
    let svg_a = export_plotter_to_svg(&solid_black, &cfg, 0);
    let svg_b = export_plotter_to_svg(&solid_white, &cfg, 0);
    assert_eq!(svg_a.svg, svg_b.svg, "Plotter SVG must sample generator output");

    cfg.mode = RenderMode::Ascii;
    let txt_a = render_ascii_text(&solid_black, &cfg, 0).unwrap();
    let txt_b = render_ascii_text(&solid_white, &cfg, 0).unwrap();
    assert_eq!(txt_a, txt_b, "ASCII TXT must sample generator output");

    // 2. XML 1.0 illegal control characters in Riso ink names must be stripped cleanly
    let mut riso_cfg = PipelineConfig::default();
    riso_cfg.mode = RenderMode::Risograph;
    riso_cfg.riso.sync_palette = false;
    riso_cfg.riso.drums[0].ink_id = "custom".into();
    riso_cfg.riso.drums[0].name = "Bad\u{0007}Ink\u{0000}Name".into();
    let riso_svg = export_riso_plates_to_svg(&generate_sample_image(48, 48), &riso_cfg, false, 1).unwrap();
    assert!(!riso_svg.svg.contains('\u{0007}'));
    assert!(!riso_svg.svg.contains('\u{0000}'));
    assert!(riso_svg.svg.contains("BadInkName"));

    // 3. Narrow strip with Riemersma completes rapidly via pruned Hilbert traversal
    let strip = ImageFrame::new(4096, 1, vec![128u8; 4096 * 4]).unwrap();
    let mut riem_cfg = PipelineConfig::default();
    riem_cfg.algorithm.id = AlgorithmId::Riemersma;
    riem_cfg.algorithm.scale = 1;
    let t0 = std::time::Instant::now();
    let out = render_frame(&strip, &riem_cfg, None).unwrap();
    assert_eq!(out.frame.width, 4096);
    assert_eq!(out.frame.height, 1);
    assert!(
        t0.elapsed().as_secs_f32() < 2.0,
        "pruned Riemersma on 4096x1 strip took {:?}",
        t0.elapsed()
    );
}
