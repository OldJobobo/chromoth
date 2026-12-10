use chromoth_core::{
    build_effect_layer, builtin_presets, engine_schema_json, generate_sample_image, render_frame,
    render_frame_at_time, render_frame_with_context, render_generator_frame, DisplacementMode,
    EffectLayer, EffectParams, GeneratorConfig, GeneratorKind, HudBoxStyle, HudDetectMode,
    HudFillMode, HudProfile, ImageFrame, KineticTypeLayout, LichtenbergLayout, PipelineConfig,
    ThermalPalette, VideoFrameContext,
};
use serde_json::json;

#[test]
fn blob_track_hud_tracks_subjects_and_handles_black_frames() {
    let sample = generate_sample_image(160, 120);
    let layer = build_effect_layer(
        "blob_track",
        "fx_blob".into(),
        Some(&json!({ "threshold": 0.45, "maxBlobs": 8 })),
    )
    .expect("build blob_track");

    let mut cfg = PipelineConfig::default();
    let base = render_frame(&sample, &cfg, None).unwrap();
    cfg.effect_stack = vec![layer];
    let tracked = render_frame(&sample, &cfg, None).unwrap();
    assert_ne!(base.frame.rgba, tracked.frame.rgba);

    // Empty pure-black frame yields zero blobs and stays pure #000000
    let black = ImageFrame::new(64, 64, vec![0, 0, 0, 255].repeat(64 * 64)).unwrap();
    cfg.color.palette_id = "pure_bw".into();
    let tracked_black = render_frame(&black, &cfg, None).unwrap();
    assert!(tracked_black
        .frame
        .rgba
        .chunks_exact(4)
        .all(|px| px[0] == 0 && px[1] == 0 && px[2] == 0));
}

#[test]
fn displacement_renders_all_four_modes_and_animates() {
    let sample = generate_sample_image(128, 96);
    for mode in [
        DisplacementMode::FlutedGlass,
        DisplacementMode::Liquid,
        DisplacementMode::Ripple,
        DisplacementMode::Kaleidoscope,
    ] {
        let mut cfg = PipelineConfig::default();
        cfg.effect_stack = vec![EffectLayer {
            id: "fx_disp".into(),
            enabled: true,
                        mix: 1.0,
            params: EffectParams::Displacement {
                mode,
                strength: 0.65,
                scale: 20.0,
                angle: 15.0,
                speed: 1.0,
                refract_chroma: 0.5,
            },
        }];

        let f0 = render_frame_at_time(&sample, &cfg, &[], 0, None).unwrap();
        let f12 = render_frame_at_time(&sample, &cfg, &[], 12, None).unwrap();
        assert_eq!(f0.frame.rgba.len(), 128 * 96 * 4);
        assert_ne!(
            f0.frame.rgba, f12.frame.rgba,
            "Displacement mode {mode:?} should animate across frames"
        );
    }
}

#[test]
fn thermal_and_low_poly_render_and_preserve_black_voids() {
    let sample = generate_sample_image(128, 96);
    let black = ImageFrame::new(64, 64, vec![0, 0, 0, 255].repeat(64 * 64)).unwrap();

    for palette in [
        ThermalPalette::FlirIron,
        ThermalPalette::Infrared,
        ThermalPalette::AcidChrome,
        ThermalPalette::Solarize,
        ThermalPalette::CobaltHeat,
    ] {
        let mut cfg = PipelineConfig::default();
        cfg.color.palette_id = "pure_bw".into();
        cfg.effect_stack = vec![EffectLayer {
            id: "fx_th".into(),
            enabled: true,
                        mix: 1.0,
            params: EffectParams::Thermal {
                palette,
                shift: 0.0,
                contrast: 1.2,
                contours: 0.4,
                mix: 1.0,
                preserve_black: true,
            },
        }];
        let out = render_frame(&sample, &cfg, None).unwrap();
        assert_eq!(out.frame.width, 128);

        let black_out = render_frame(&black, &cfg, None).unwrap();
        assert!(black_out
            .frame
            .rgba
            .chunks_exact(4)
            .all(|px| px[0] == 0 && px[1] == 0 && px[2] == 0));
    }

    let mut poly_cfg = PipelineConfig::default();
    poly_cfg.effect_stack = vec![build_effect_layer("low_poly", "fx_lp".into(), None).unwrap()];
    let poly_out = render_frame(&sample, &poly_cfg, None).unwrap();
    assert_eq!(poly_out.frame.width, 128);
    assert_eq!(poly_out.frame.height, 96);
}

#[test]
fn procedural_and_kinetic_type_generators_synthesize_and_animate() {
    // Test all 4 Kinetic Type layouts
    for layout in [
        KineticTypeLayout::Wave,
        KineticTypeLayout::Ribbon,
        KineticTypeLayout::RepeatGrid,
        KineticTypeLayout::SwissPoster,
    ] {
        let gen_cfg = GeneratorConfig {
            enabled: true,
            kind: GeneratorKind::KineticType,
            layout,
            strata_layout: chromoth_core::StrataLayout::Damascus,
            text: "CHROMOTH".into(),
            subtext: "PHASE 4".into(),
            scale: 1.0,
            speed: 1.0,
            distortion: 0.5,
            angle: 8.0,
            color_a: [240, 240, 240],
            color_b: [208, 255, 68],
            bg_color: [0, 0, 0],
            seed: 42,
            ..GeneratorConfig::default()
        };
        let f0 = render_generator_frame(160, 160, &gen_cfg, 0, 48);
        let f12 = render_generator_frame(160, 160, &gen_cfg, 12, 48);
        assert_eq!(f0.width, 160);
        assert_eq!(f0.height, 160);
        assert_ne!(f0.rgba, f12.rgba, "KineticType {layout:?} should animate");
        assert!(
            f0.rgba.chunks_exact(4).any(|px| px[0] > 100 || px[1] > 100),
            "KineticType {layout:?} should draw visible glyphs"
        );
    }

    // Test MeshGradient, SimplexNoise, OpticalMoire through full render_frame_at_time pipeline
    let dummy = ImageFrame::new(128, 128, vec![0, 0, 0, 255].repeat(128 * 128)).unwrap();
    for kind in [
        GeneratorKind::MeshGradient,
        GeneratorKind::SimplexNoise,
        GeneratorKind::OpticalMoire,
    ] {
        let mut cfg = PipelineConfig::default();
        cfg.generator.enabled = true;
        cfg.generator.kind = kind;
        let out0 = render_frame_at_time(&dummy, &cfg, &[], 0, None).unwrap();
        let out12 = render_frame_at_time(&dummy, &cfg, &[], 12, None).unwrap();
        assert_ne!(out0.frame.rgba, out12.frame.rgba);
    }
}

#[test]
fn phase4_presets_and_schema_are_valid() {
    let schema = engine_schema_json();
    let kinds = schema["effectKinds"].as_array().unwrap();
    for k in ["blob_track", "displacement", "thermal", "low_poly"] {
        assert!(kinds.iter().any(|v| v == k), "Missing effect kind {k}");
    }
    assert_eq!(schema["generatorKinds"].as_array().unwrap().len(), 7);
    assert_eq!(schema["kineticTypeLayouts"].as_array().unwrap().len(), 4);

    let sample = generate_sample_image(128, 96);
    let presets = builtin_presets();
    for id in [
        "builtin_brutalist_cv_hud",
        "builtin_fluted_thermal_glass",
        "builtin_kinetic_swiss_poster",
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
fn cv_hud_v2_supports_all_detectors_profiles_styles_fills_and_legacy_json() {
    let sample = generate_sample_image(200, 150);
    let base = render_frame(&sample, &PipelineConfig::default(), None).unwrap();

    // 1. Legacy v0.2.0 BlobTrack JSON without new fields deserializes cleanly with defaults
    let legacy_json = json!({
        "id": "fx_legacy_hud",
        "enabled": true,
        "mix": 1.0,
        "params": {
            "kind": "blob_track",
            "threshold": 0.42,
            "minArea": 0.004,
            "maxBlobs": 8,
            "showBoxes": true,
            "showLabels": true,
            "connectLines": true,
            "color": [208, 255, 68],
            "opacity": 0.9
        }
    });
    let legacy_layer: EffectLayer = serde_json::from_value(legacy_json).expect("legacy deserialize");
    match &legacy_layer.params {
        EffectParams::BlobTrack {
            detect_mode,
            hud_profile,
            box_style,
            fill_mode,
            ..
        } => {
            assert_eq!(*detect_mode, HudDetectMode::Luminance);
            assert_eq!(*hud_profile, HudProfile::CvBlob);
            assert_eq!(*box_style, HudBoxStyle::Brackets);
            assert_eq!(*fill_mode, HudFillMode::None);
        }
        other => panic!("Unexpected params: {other:?}"),
    }

    // 2. All 8 detect modes & all 5 HUD profiles + box styles + fills render cleanly
    let combos: Vec<(HudDetectMode, HudProfile, HudBoxStyle, HudFillMode)> = vec![
        (HudDetectMode::Luminance, HudProfile::CvBlob, HudBoxStyle::Brackets, HudFillMode::None),
        (HudDetectMode::DarkBlobs, HudProfile::LocationId, HudBoxStyle::Leader, HudFillMode::Tint),
        (HudDetectMode::Edges, HudProfile::Tactical, HudBoxStyle::Circle, HudFillMode::Scanlines),
        (HudDetectMode::Color, HudProfile::Tactical, HudBoxStyle::Diamond, HudFillMode::None),
        (HudDetectMode::TextLines, HudProfile::OcrScan, HudBoxStyle::FullBox, HudFillMode::Tint),
        (HudDetectMode::Faces, HudProfile::FaceId, HudBoxStyle::Brackets, HudFillMode::Pixelate),
        (HudDetectMode::Objects, HudProfile::Tactical, HudBoxStyle::Crosshair, HudFillMode::Scanlines),
    ];
    for (dm, prof, bs, fm) in combos {
        let mut cfg = PipelineConfig::default();
        cfg.effect_stack = vec![EffectLayer {
            id: "fx_hud_v2".into(),
            enabled: true,
            mix: 1.0,
            params: EffectParams::BlobTrack {
                threshold: 0.35,
                min_area: 0.002,
                max_blobs: 6,
                show_boxes: true,
                show_labels: true,
                connect_lines: true,
                color: [208, 255, 68],
                opacity: 0.92,
                detect_mode: dm,
                hud_profile: prof,
                box_style: bs,
                fill_mode: fm,
                use_raw_source: true,
                target_color: [220, 90, 60],
                custom_labels: "SHIBUYA, VIP, GATE-04".into(),
                geo_lat: 35.6762,
                geo_lon: 139.6503,
                accent_color: Some([255, 72, 96]),
            },
        }];
        let out = render_frame(&sample, &cfg, None).unwrap();
        assert_eq!(out.frame.width, 200);
        assert_eq!(out.frame.height, 150);
        if !matches!(dm, HudDetectMode::Faces | HudDetectMode::Objects) {
            assert_ne!(
                out.frame.rgba, base.frame.rgba,
                "HUD mode {dm:?}/{prof:?} should draw overlay"
            );
        }
    }

    // 3. Motion mode tracks a moving bright block across 2 video frames
    let mut f0_rgba = vec![10u8; 128 * 96 * 4];
    let mut f1_rgba = vec![10u8; 128 * 96 * 4];
    for i in (3..f0_rgba.len()).step_by(4) {
        f0_rgba[i] = 255;
        f1_rgba[i] = 255;
    }
    for y in 30..58 {
        for x in 20..48 {
            let idx = (y * 128 + x) * 4;
            f0_rgba[idx..idx + 3].copy_from_slice(&[240, 240, 240]);
        }
        for x in 42..70 {
            let idx = (y * 128 + x) * 4;
            f1_rgba[idx..idx + 3].copy_from_slice(&[240, 240, 240]);
        }
    }
    let vf0 = ImageFrame::new(128, 96, f0_rgba).unwrap();
    let vf1 = ImageFrame::new(128, 96, f1_rgba).unwrap();
    let frames = vec![vf0, vf1.clone()];
    let vctx = VideoFrameContext {
        video_frames: &frames,
        prev_rendered: None,
        audio: None,
    };
    let mut mcfg = PipelineConfig::default();
    let base_f1 = render_frame_with_context(&vf1, &mcfg, &[], 1, None, Some(&vctx)).unwrap();
    mcfg.effect_stack = vec![build_effect_layer(
        "blob_track",
        "fx_motion".into(),
        Some(&json!({
            "detectMode": "motion",
            "hudProfile": "tactical",
            "threshold": 0.25,
            "useRawSource": true,
            "customLabels": "DRONE-1"
        })),
    )
    .unwrap()];
    let tracked_f1 = render_frame_with_context(&vf1, &mcfg, &[], 1, None, Some(&vctx)).unwrap();
    assert_ne!(base_f1.frame.rgba, tracked_f1.frame.rgba);

    // 4. Schema exposes all new HUD enums
    let schema = engine_schema_json();
    assert_eq!(schema["hudDetectModes"].as_array().unwrap().len(), 8);
    assert_eq!(schema["hudProfiles"].as_array().unwrap().len(), 5);
    assert_eq!(schema["hudBoxStyles"].as_array().unwrap().len(), 6);
    assert_eq!(schema["hudFillModes"].as_array().unwrap().len(), 4);
}

#[test]
fn lichtenberg_generator_layouts_determinism_loop_and_legacy_json() {
    let layouts = [
        LichtenbergLayout::Radial,
        LichtenbergLayout::Bipolar,
        LichtenbergLayout::Cascade,
    ];
    let mut gen_outputs = Vec::with_capacity(layouts.len());

    for layout in layouts {
        let gen_cfg = GeneratorConfig {
            enabled: true,
            kind: GeneratorKind::Lichtenberg,
            lichtenberg_layout: layout,
            scale: 1.0,
            speed: 1.0,
            distortion: 0.65,
            angle: 0.0,
            color_a: [245, 250, 255],
            color_b: [95, 190, 255],
            bg_color: [0, 0, 0],
            seed: 42,
            ..GeneratorConfig::default()
        };

        let f0 = render_generator_frame(160, 120, &gen_cfg, 0, 24);
        let f0_repeat = render_generator_frame(160, 120, &gen_cfg, 0, 24);
        let f24 = render_generator_frame(160, 120, &gen_cfg, 24, 24);

        assert_eq!(f0.width, 160);
        assert_eq!(f0.height, 120);
        assert_eq!(
            f0.rgba, f0_repeat.rgba,
            "Lichtenberg generator ({layout:?}) must be seed-deterministic"
        );
        assert_eq!(
            f0.rgba, f24.rgba,
            "Lichtenberg generator ({layout:?}) must loop seamlessly at frame 24 == frame 0"
        );
        assert!(
            f0.rgba
                .chunks_exact(4)
                .any(|px| px[0] > 40 || px[1] > 40 || px[2] > 40),
            "Lichtenberg generator ({layout:?}) output must not be blank"
        );
        gen_outputs.push(f0);
    }

    for i in 0..gen_outputs.len() {
        for j in (i + 1)..gen_outputs.len() {
            let sum: f64 = gen_outputs[i]
                .rgba
                .chunks_exact(4)
                .zip(gen_outputs[j].rgba.chunks_exact(4))
                .map(|(pa, pb)| {
                    (pa[0] as f64 - pb[0] as f64).abs()
                        + (pa[1] as f64 - pb[1] as f64).abs()
                        + (pa[2] as f64 - pb[2] as f64).abs()
                })
                .sum();
            let diff = (sum / (gen_outputs[i].width * gen_outputs[i].height * 3) as f64) as f32;
            assert!(
                diff > 0.5,
                "Layouts {:?} and {:?} must be mutually distinct (MAD={diff:.2})",
                layouts[i],
                layouts[j]
            );
        }
    }

    // Legacy GeneratorConfig JSON (missing lichtenbergLayout) deserializes cleanly
    let legacy_gen_json = json!({
        "enabled": true,
        "kind": "kinetic_type",
        "layout": "wave",
        "text": "CHROMOTH",
        "subtext": "LEGACY",
        "scale": 1.0,
        "speed": 1.0,
        "distortion": 0.45,
        "angle": 12.0,
        "colorA": [244, 244, 240],
        "colorB": [208, 255, 68],
        "bgColor": [0, 0, 0],
        "seed": 42
    });
    let legacy_gen: GeneratorConfig =
        serde_json::from_value(legacy_gen_json).expect("legacy GeneratorConfig deserialize");
    assert_eq!(legacy_gen.lichtenberg_layout, LichtenbergLayout::Radial);
}
