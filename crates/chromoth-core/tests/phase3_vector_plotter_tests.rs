use chromoth_core::{
    builtin_presets, engine_schema_json, export_plotter_to_svg,
    export_plotter_to_svg_with_palettes, generate_plotter_drawing, generate_sample_image,
    render_frame, render_frame_at_time, render_frame_with_palettes, resolve_plotter_colors,
    AnimatableParam, Easing, ImageFrame, Keyframe, KeyframeTrack, Palette, PipelineConfig,
    PlotterAlgorithm, PlotterConfig, QuantizeMode, RenderMode, ShapeDistribution,
};

#[test]
fn shape_shifter_v2_renders_all_warped_distributions_and_transforms() {
    let sample = generate_sample_image(128, 96);
    let distributions = [
        ShapeDistribution::Grid,
        ShapeDistribution::Hex,
        ShapeDistribution::Jittered,
        ShapeDistribution::Wave,
        ShapeDistribution::Twist,
        ShapeDistribution::Radial,
        ShapeDistribution::Polar,
        ShapeDistribution::PerlinFlow,
    ];

    let mut base_rgba = Vec::new();
    for dist in distributions {
        let mut cfg = PipelineConfig::default();
        cfg.mode = RenderMode::ShapeShifter;
        cfg.shape_shifter.distribution = dist;
        cfg.shape_shifter.cell_size = 10;
        cfg.shape_shifter.warp_amount = 0.55;
        cfg.shape_shifter.warp_frequency = 2.5;
        cfg.shape_shifter.luma_scale = true;
        cfg.shape_shifter.edge_rotate = true;
        cfg.shape_shifter.bg_color = Some([0, 0, 0]);

        let out = render_frame(&sample, &cfg, None)
            .unwrap_or_else(|e| panic!("ShapeDistribution {dist:?} failed: {e}"));
        assert_eq!(out.frame.width, 128);
        assert_eq!(out.frame.height, 96);
        assert_eq!(out.frame.rgba.len(), 128 * 96 * 4);
        if dist == ShapeDistribution::Grid {
            base_rgba = out.frame.rgba.clone();
        } else if dist == ShapeDistribution::Wave || dist == ShapeDistribution::Radial {
            assert_ne!(
                out.frame.rgba, base_rgba,
                "Warped distribution {dist:?} should differ from plain Grid"
            );
        }
    }
}

#[test]
fn plotter_engine_runs_all_four_algorithms_and_exports_stroke_svg() {
    let sample = generate_sample_image(160, 120);
    let algos = [
        PlotterAlgorithm::LineRaster,
        PlotterAlgorithm::FlowField,
        PlotterAlgorithm::VoronoiStipple,
        PlotterAlgorithm::SquiggleSpiral,
    ];

    for algo in algos {
        let mut cfg = PipelineConfig::default();
        cfg.mode = RenderMode::Plotter;
        cfg.plotter = PlotterConfig {
            algorithm: algo,
            spacing: 7.0,
            min_stroke: 0.6,
            max_stroke: 3.2,
            angle: 18.0,
            curvature: 0.55,
            iterations: 3,
            threshold: 0.08,
            invert_tone: false,
            use_source_color: false,
            sync_palette: true,
            palette_bg: false,
            ink_palette_slot: None,
            ink_color: [20, 20, 24],
            bg_color: Some([245, 242, 232]),
            draw_progress: 1.0,
        };

        let out = render_frame(&sample, &cfg, None)
            .unwrap_or_else(|e| panic!("Plotter {algo:?} render failed: {e}"));
        assert_eq!(out.frame.width, 160);
        assert_eq!(out.frame.height, 120);

        let svg = export_plotter_to_svg(&sample, &cfg, 0);
        assert!(svg.svg.contains("<svg "));
        assert!(svg.layer_count >= 1, "Plotter {algo:?} emitted 0 pen layers");
        assert!(
            svg.contour_count >= 1,
            "Plotter {algo:?} emitted 0 strokes/dots"
        );
        if algo == PlotterAlgorithm::VoronoiStipple {
            assert!(
                svg.svg.contains("<circle "),
                "VoronoiStipple SVG must emit native <circle> primitives"
            );
        } else {
            assert!(
                svg.svg.contains("<path fill=\"none\" stroke="),
                "{algo:?} SVG must emit native stroke <path> primitives"
            );
        }
    }
}

#[test]
fn plotter_draw_progress_keyframe_animation_reveals_progressively() {
    let sample = generate_sample_image(128, 96);
    let mut cfg = PipelineConfig::default();
    cfg.mode = RenderMode::Plotter;
    cfg.plotter.algorithm = PlotterAlgorithm::LineRaster;
    cfg.plotter.spacing = 8.0;
    cfg.timeline.tracks.push(KeyframeTrack {
        param: AnimatableParam::DrawProgress,
        target_fx_id: None,
        keyframes: vec![
            Keyframe {
                frame: 0,
                value: 0.0,
                easing: Easing::Linear,
            },
            Keyframe {
                frame: 24,
                value: 1.0,
                easing: Easing::Linear,
            },
        ],
    });

    let svg_0 = export_plotter_to_svg(&sample, &cfg, 0);
    let svg_12 = export_plotter_to_svg(&sample, &cfg, 12);
    let svg_24 = export_plotter_to_svg(&sample, &cfg, 24);

    assert_eq!(svg_0.contour_count, 0, "Frame 0 draw_progress=0 should draw nothing");
    assert!(
        svg_12.contour_count > 0 && svg_12.contour_count < svg_24.contour_count,
        "Mid-animation strokes ({}) should be between 0 and full ({})",
        svg_12.contour_count,
        svg_24.contour_count
    );

    let f0 = render_frame_at_time(&sample, &cfg, &[], 0, None).unwrap();
    let f24 = render_frame_at_time(&sample, &cfg, &[], 24, None).unwrap();
    assert_ne!(f0.frame.rgba, f24.frame.rgba);
}

#[test]
fn plotter_preserves_pure_black_background_when_inverted_on_obsidian() {
    let black = ImageFrame::new(64, 64, vec![0, 0, 0, 255].repeat(64 * 64)).unwrap();
    let mut cfg = PipelineConfig::default();
    cfg.mode = RenderMode::Plotter;
    cfg.plotter.algorithm = PlotterAlgorithm::FlowField;
    cfg.plotter.invert_tone = true;
    cfg.plotter.threshold = 0.08;
    cfg.plotter.bg_color = Some([0, 0, 0]);

    let out = render_frame(&black, &cfg, None).unwrap();
    assert!(out
        .frame
        .rgba
        .chunks_exact(4)
        .all(|px| px[0] == 0 && px[1] == 0 && px[2] == 0));

    let drawing = generate_plotter_drawing(&vec![[0.0, 0.0, 0.0, 1.0]; 64 * 64], 64, 64, &cfg.plotter);
    assert!(drawing.polylines.is_empty());
    assert!(drawing.circles.is_empty());
}

#[test]
fn phase3_presets_and_schema_are_valid() {
    let schema = engine_schema_json();
    assert!(schema["renderModes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m == "plotter"));
    assert_eq!(
        schema["plotterAlgorithms"].as_array().unwrap().len(),
        4
    );
    assert_eq!(
        schema["shapeDistributions"].as_array().unwrap().len(),
        8
    );

    let sample = generate_sample_image(128, 96);
    let presets = builtin_presets();
    for id in [
        "builtin_plotter_flow_gold",
        "builtin_plotter_stipple",
        "builtin_vectoraster_radial",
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

#[test]
fn plotter_palette_bank_sync_drives_pens_paper_svg_and_overrides() {
    let sample = generate_sample_image(128, 96);
    let custom_pal = Palette {
        id: "user_plotter_neon".into(),
        name: "User Plotter Neon".into(),
        category: "Custom".into(),
        colors: vec![
            [12, 16, 28],
            [255, 64, 160],
            [40, 220, 255],
            [248, 240, 210],
        ],
        builtin: false,
    };
    let extras = vec![custom_pal.clone()];

    // 1. Multi-pen + palette paper resolves palette extremes and contrasting pens
    let mut cfg = PipelineConfig::default();
    cfg.mode = RenderMode::Plotter;
    cfg.color.palette_id = custom_pal.id.clone();
    cfg.color.depth = 4;
    cfg.color.mode = QuantizeMode::NearestOklab;
    cfg.plotter.algorithm = PlotterAlgorithm::LineRaster;
    cfg.plotter.spacing = 6.0;
    cfg.plotter.sync_palette = true;
    cfg.plotter.use_source_color = true;
    cfg.plotter.palette_bg = true;
    cfg.plotter.invert_tone = true;

    let resolved = resolve_plotter_colors(&cfg.plotter, &custom_pal.colors);
    assert_eq!(resolved.bg_color, Some([12, 16, 28]));
    assert!(!resolved.pen_colors.contains(&[12, 16, 28]));
    assert!(resolved.pen_colors.contains(&[255, 64, 160]));
    assert!(resolved.pen_colors.contains(&[40, 220, 255]));
    assert_eq!(resolved.mono_ink, [248, 240, 210]);

    let render_neon = render_frame_with_palettes(&sample, &cfg, &extras, None).unwrap();
    let svg_neon = export_plotter_to_svg_with_palettes(&sample, &cfg, &extras, 0);
    assert!(svg_neon.svg.contains(r##"fill="#0c101c""##));
    assert!(
        svg_neon.svg.contains("#ff40a0")
            || svg_neon.svg.contains("#28dcff")
            || svg_neon.svg.contains("#f8f0d2"),
        "Synced multi-pen SVG should contain active Palette Bank pen hex colors"
    );

    // 2. Switching active palette immediately changes Plotter render and SVG colors
    let mut cfg_other = cfg.clone();
    cfg_other.color.palette_id = "gameboy".into();
    let render_gb = render_frame_with_palettes(&sample, &cfg_other, &extras, None).unwrap();
    assert_ne!(render_neon.frame.rgba, render_gb.frame.rgba);

    // 3. Mono-pen explicit swatch pin uses exact pinned swatch from Palette Bank
    let mut cfg_pin = cfg.clone();
    cfg_pin.plotter.use_source_color = false;
    cfg_pin.plotter.ink_palette_slot = Some(1); // #ff40a0
    let svg_pin = export_plotter_to_svg_with_palettes(&sample, &cfg_pin, &extras, 0);
    assert_eq!(svg_pin.layer_count, 1);
    assert!(svg_pin.svg.contains(r##"stroke="#ff40a0""##));

    // 4. Unlinking sync_palette honors custom ink_color & explicit bg_color overrides
    let mut cfg_unlinked = cfg_pin.clone();
    cfg_unlinked.plotter.sync_palette = false;
    cfg_unlinked.plotter.ink_color = [18, 180, 90];
    cfg_unlinked.plotter.bg_color = Some([246, 242, 232]);
    let svg_unlinked = export_plotter_to_svg_with_palettes(&sample, &cfg_unlinked, &extras, 0);
    assert!(svg_unlinked.svg.contains(r##"fill="#f6f2e8""##));
    assert!(svg_unlinked.svg.contains(r##"stroke="#12b45a""##));
}
