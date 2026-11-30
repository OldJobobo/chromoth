use std::time::Instant;

use chromoth_core::{
    apply_modulators_to_config, build_effect_layer, builtin_presets, engine_schema_json,
    generate_sample_image, render_frame, render_frame_at_time, render_generator_frame,
    snap_config_to_seamless_loop, validate_pipeline_config, DiffractionMode, EffectLayer,
    EffectModParam, EffectParams, GeneratorConfig, GeneratorKind, GraphiteBrushMode, ImageFrame,
    LenticularMode, LfoSync, LfoWaveform, Modulator, ModulatorSource, ModulatorTarget,
    PaperFoldLayout, PipelineConfig, PrintWearMode, RenderMode, RisoConfig, RisoPaperStock,
    RisoPaperTexture, StrataLayout,
};

fn mean_abs_diff(a: &[u8], b: &[u8]) -> f32 {
    assert_eq!(a.len(), b.len());
    let sum: u64 = a
        .iter()
        .zip(b.iter())
        .map(|(&x, &y)| x.abs_diff(y) as u64)
        .sum();
    sum as f32 / a.len().max(1) as f32
}

fn downsample_2x(frame: &ImageFrame) -> ImageFrame {
    let nw = frame.width / 2;
    let nh = frame.height / 2;
    let mut rgba = vec![0u8; (nw * nh * 4) as usize];
    for y in 0..nh {
        for x in 0..nw {
            let mut acc = [0u32; 4];
            for dy in 0..2 {
                for dx in 0..2 {
                    let si = (((y * 2 + dy) * frame.width + (x * 2 + dx)) * 4) as usize;
                    for ch in 0..4 {
                        acc[ch] += frame.rgba[si + ch] as u32;
                    }
                }
            }
            let di = ((y * nw + x) * 4) as usize;
            for ch in 0..4 {
                rgba[di + ch] = (acc[ch] / 4) as u8;
            }
        }
    }
    ImageFrame::new(nw, nh, rgba).unwrap()
}

#[test]
fn riso_cellulose_paper_texture_preserves_classic_and_obsidian_black() {
    let src = generate_sample_image(180, 180);

    // Classic default vs Cellulose differ visibly on WarmCream
    let mut cfg_classic = PipelineConfig::default();
    cfg_classic.mode = RenderMode::Risograph;
    cfg_classic.riso.paper_stock = RisoPaperStock::WarmCream;
    cfg_classic.riso.paper_grain = 0.65;
    cfg_classic.riso.paper_texture = RisoPaperTexture::Classic;

    let mut cfg_cell = cfg_classic.clone();
    cfg_cell.riso.paper_texture = RisoPaperTexture::Cellulose;

    let out_classic = render_frame(&src, &cfg_classic, None).unwrap();
    let out_cell = render_frame(&src, &cfg_cell, None).unwrap();
    let diff = mean_abs_diff(&out_classic.frame.rgba, &out_cell.frame.rgba);
    assert!(
        diff > 0.35,
        "Cellulose pulp texture should visibly differ from Classic grain (diff={diff})"
    );

    // Obsidian pure black void must stay strictly #000000 even with Cellulose pulp enabled
    let black = ImageFrame::new(64, 64, vec![0, 0, 0, 255].repeat(64 * 64)).unwrap();
    let mut cfg_obs = PipelineConfig::default();
    cfg_obs.mode = RenderMode::Risograph;
    cfg_obs.riso = RisoConfig {
        paper_stock: RisoPaperStock::Obsidian,
        paper_grain: 0.9,
        paper_texture: RisoPaperTexture::Cellulose,
        ..RisoConfig::default()
    };
    let out_obs = render_frame(&black, &cfg_obs, None).unwrap();
    assert!(
        out_obs
            .frame
            .rgba
            .chunks_exact(4)
            .all(|px| px[0] == 0 && px[1] == 0 && px[2] == 0 && px[3] == 255),
        "Obsidian pure black void must never lift to gray noise with Cellulose paper"
    );
}

#[test]
fn all_nine_v030_post_fx_render_and_transform_visibly() {
    let src = generate_sample_image(200, 200);
    let mut base_cfg = PipelineConfig::default();
    base_cfg.mode = RenderMode::Risograph;
    base_cfg.riso.paper_stock = RisoPaperStock::WarmCream;
    let baseline = render_frame(&src, &base_cfg, None).unwrap().frame.rgba;

    let cases: Vec<(&str, EffectParams)> = vec![
        (
            "letterpress",
            EffectParams::Letterpress {
                impression: 0.75,
                meniscus: 0.65,
                paper_tooth: 0.55,
                dry_halo: 0.50,
                light_angle: 315.0,
            },
        ),
        (
            "pigment_pool",
            EffectParams::PigmentPool {
                edge_gather: 0.72,
                bloom_amount: 0.55,
                granulation: 0.58,
                scale: 1.0,
                seed: 42,
            },
        ),
        (
            "graphite",
            EffectParams::GraphiteDryBrush {
                mode: GraphiteBrushMode::Graphite,
                tooth_scale: 1.0,
                pressure: 0.65,
                angle: 30.0,
                bristle_skip: 0.55,
            },
        ),
        (
            "dry_brush",
            EffectParams::GraphiteDryBrush {
                mode: GraphiteBrushMode::DryBrush,
                tooth_scale: 1.0,
                pressure: 0.68,
                angle: 20.0,
                bristle_skip: 0.60,
            },
        ),
        (
            "paper_fold_edge",
            EffectParams::PaperFoldEdge {
                fold_layout: PaperFoldLayout::Quarter,
                crease_depth: 0.70,
                deckle_edge: 0.55,
                fiber_spread: 0.65,
                light_angle: 320.0,
            },
        ),
        (
            "scuff_scratches",
            EffectParams::ScuffScratches {
                density: 0.65,
                depth: 0.65,
                angle: 22.0,
                curvature: 0.45,
                burr_sheen: 0.70,
                seed: 42,
            },
        ),
        (
            "wear_water_stain",
            EffectParams::PrintWear {
                mode: PrintWearMode::WaterStain,
                amount: 0.65,
                scale: 1.0,
                warmth: 0.70,
                seed: 42,
            },
        ),
        (
            "wear_water_rings",
            EffectParams::PrintWear {
                mode: PrintWearMode::WaterRings,
                amount: 0.70,
                scale: 1.0,
                warmth: 0.60,
                seed: 42,
            },
        ),
        (
            "wear_char_front",
            EffectParams::PrintWear {
                mode: PrintWearMode::CharFront,
                amount: 0.55,
                scale: 1.0,
                warmth: 0.85,
                seed: 42,
            },
        ),
        (
            "wear_fingerprint",
            EffectParams::PrintWear {
                mode: PrintWearMode::Fingerprint,
                amount: 0.75,
                scale: 1.0,
                warmth: 0.60,
                seed: 42,
            },
        ),
        (
            "lenticular",
            EffectParams::Lenticular {
                mode: LenticularMode::Lenticular,
                pitch: 16.0,
                refraction: 0.65,
                angle: 0.0,
                sheen: 0.60,
            },
        ),
        (
            "fresnel",
            EffectParams::Lenticular {
                mode: LenticularMode::Fresnel,
                pitch: 18.0,
                refraction: 0.65,
                angle: 0.0,
                sheen: 0.60,
            },
        ),
        (
            "diffraction_grating",
            EffectParams::Diffraction {
                mode: DiffractionMode::Grating,
                pitch: 1.2,
                intensity: 0.75,
                angle: 20.0,
                phase: 0.1,
                speed: 1.0,
            },
        ),
        (
            "diffraction_polarizer",
            EffectParams::Diffraction {
                mode: DiffractionMode::PolarizerStress,
                pitch: 1.2,
                intensity: 0.75,
                angle: 25.0,
                phase: 0.1,
                speed: 1.0,
            },
        ),
        (
            "calcite_split",
            EffectParams::CalciteSplit {
                separation: 16.0,
                angle: 30.0,
                balance: 0.50,
                dispersion: 0.65,
            },
        ),
    ];

    for (name, params) in cases {
        let mut cfg = base_cfg.clone();
        cfg.effect_stack = vec![EffectLayer {
            id: format!("fx_{name}"),
            enabled: true,
            mix: 1.0,
            params,
        }];
        validate_pipeline_config(&cfg).expect(name);
        let out = render_frame(&src, &cfg, None).expect(name);
        let diff = mean_abs_diff(&baseline, &out.frame.rgba);
        assert!(
            diff > 0.8,
            "Effect {name} should noticeably modify frame (mean abs diff={diff})"
        );
    }
}

#[test]
fn generators_and_diffraction_loop_seamlessly() {
    let total = 24u32;

    for (label, gen_cfg) in [
        (
            "combed_marbling",
            GeneratorConfig {
                enabled: true,
                kind: GeneratorKind::CombedMarbling,
                scale: 1.1,
                speed: 1.0,
                distortion: 0.6,
                angle: 15.0,
                ..GeneratorConfig::default()
            },
        ),
        (
            "contour_strata_damascus",
            GeneratorConfig {
                enabled: true,
                kind: GeneratorKind::ContourStrata,
                strata_layout: StrataLayout::Damascus,
                scale: 1.1,
                speed: 1.0,
                distortion: 0.55,
                angle: 12.0,
                ..GeneratorConfig::default()
            },
        ),
        (
            "contour_strata_agate",
            GeneratorConfig {
                enabled: true,
                kind: GeneratorKind::ContourStrata,
                strata_layout: StrataLayout::AgateCavity,
                scale: 1.0,
                speed: 1.0,
                distortion: 0.5,
                angle: 20.0,
                ..GeneratorConfig::default()
            },
        ),
    ] {
        let f0 = render_generator_frame(160, 160, &gen_cfg, 0, total);
        let fmid = render_generator_frame(160, 160, &gen_cfg, total / 2, total);
        let fend = render_generator_frame(160, 160, &gen_cfg, total, total);
        assert_eq!(f0.rgba, fend.rgba, "{label} must close loop seamlessly at frame == total");
        assert_ne!(f0.rgba, fmid.rgba, "{label} must animate across the loop");
    }

    // Diffraction seamless loop + snap_config_to_seamless_loop
    let src = generate_sample_image(128, 128);
    let mut cfg = PipelineConfig::default();
    cfg.timeline.total_frames = total;
    cfg.effect_stack = vec![EffectLayer {
        id: "fx_diff".into(),
        enabled: true,
        mix: 1.0,
        params: EffectParams::Diffraction {
            mode: DiffractionMode::Grating,
            pitch: 1.2,
            intensity: 0.75,
            angle: 18.0,
            phase: 0.0,
            speed: 1.37,
        },
    }];
    let changes = snap_config_to_seamless_loop(&mut cfg);
    assert!(changes >= 1, "snap_config_to_seamless_loop should snap fractional diffraction speed");
    let r0 = render_frame_at_time(&src, &cfg, &[], 0, None).unwrap();
    let r1 = render_frame_at_time(&src, &cfg, &[], 1, None).unwrap();
    let rmid = render_frame_at_time(&src, &cfg, &[], total / 2, None).unwrap();
    let rlast = render_frame_at_time(&src, &cfg, &[], total - 1, None).unwrap();
    let rend = render_frame_at_time(&src, &cfg, &[], total, None).unwrap();
    assert_eq!(r0.frame.rgba, rend.frame.rgba, "Diffraction must loop seamlessly");
    assert_ne!(r0.frame.rgba, rmid.frame.rgba, "Diffraction should animate when speed > 0");
    // Verify true seam continuity across the displayed wrap (frame N-1 -> frame 0) vs adjacent step (0 -> 1)
    let adj_delta = mean_abs_diff(&r0.frame.rgba, &r1.frame.rgba);
    let seam_delta = mean_abs_diff(&rlast.frame.rgba, &r0.frame.rgba);
    assert!(
        seam_delta <= adj_delta * 1.6 + 0.5,
        "Diffraction Grating jumped at loop seam: seam_delta={seam_delta:.3} vs adj_delta={adj_delta:.3}"
    );
}

#[test]
fn wysiwyg_resolution_independence_across_spatial_tiers() {
    use chromoth_core::effects::apply_effect_stack_with_scale;

    let src_hi = generate_sample_image(640, 640);
    let src_lo = downsample_2x(&src_hi);

    for (name, params) in [
        (
            "letterpress",
            EffectParams::Letterpress {
                impression: 0.7,
                meniscus: 0.6,
                paper_tooth: 0.45,
                dry_halo: 0.4,
                light_angle: 315.0,
            },
        ),
        (
            "pigment_pool",
            EffectParams::PigmentPool {
                edge_gather: 0.65,
                bloom_amount: 0.45,
                granulation: 0.50,
                scale: 1.0,
                seed: 42,
            },
        ),
        (
            "lenticular",
            EffectParams::Lenticular {
                mode: LenticularMode::Lenticular,
                pitch: 24.0,
                refraction: 0.6,
                angle: 0.0,
                sheen: 0.5,
            },
        ),
        (
            "diffraction",
            EffectParams::Diffraction {
                mode: DiffractionMode::Grating,
                pitch: 1.15,
                intensity: 0.65,
                angle: 18.0,
                phase: 0.2,
                speed: 0.0,
            },
        ),
        (
            "calcite_split",
            EffectParams::CalciteSplit {
                separation: 16.0,
                angle: 25.0,
                balance: 0.45,
                dispersion: 0.5,
            },
        ),
    ] {
        let stack = vec![EffectLayer {
            id: format!("fx_wysiwyg_{name}"),
            enabled: true,
            mix: 1.0,
            params,
        }];

        let mut out_hi = src_hi.clone();
        apply_effect_stack_with_scale(&mut out_hi, &stack, 0, 48, 2, 1.0, None);
        let out_hi_down = downsample_2x(&out_hi);

        let mut out_lo = src_lo.clone();
        apply_effect_stack_with_scale(&mut out_lo, &stack, 0, 48, 2, 0.5, None);

        let diff = mean_abs_diff(&out_hi_down.rgba, &out_lo.rgba);
        assert!(
            diff < 8.5,
            "WYSIWYG parity for {name} across 2x spatial tier drifted too far (diff={diff})"
        );
    }
}

#[test]
fn backward_compat_v020_json_and_control_modulators_presets() {
    // Legacy v0.2.0 config JSON omitting `paperTexture` and `strataLayout`
    let mut v020_val = serde_json::to_value(PipelineConfig::default()).unwrap();
    v020_val["riso"].as_object_mut().unwrap().remove("paperTexture");
    v020_val["generator"].as_object_mut().unwrap().remove("strataLayout");
    let parsed: PipelineConfig = serde_json::from_value(v020_val).unwrap();
    assert_eq!(parsed.riso.paper_texture, RisoPaperTexture::Classic);
    assert_eq!(parsed.generator.strata_layout, StrataLayout::Damascus);

    // Control API build_effect_layer & engine_schema_json
    let schema = engine_schema_json();
    let effect_kinds = schema["effectKinds"].as_array().unwrap();
    let new_kinds = [
        "letterpress",
        "pigment_pool",
        "graphite_dry_brush",
        "paper_fold_edge",
        "scuff_scratches",
        "print_wear",
        "lenticular",
        "diffraction",
        "calcite_split",
    ];
    for kind in new_kinds {
        assert!(
            effect_kinds.iter().any(|v| v.as_str() == Some(kind)),
            "engine_schema_json missing effect kind {kind}"
        );
        let layer = build_effect_layer(kind, format!("id_{kind}"), None).unwrap();
        let mut cfg = PipelineConfig::default();
        cfg.effect_stack = vec![layer];
        cfg.timeline.modulators = vec![Modulator {
            id: format!("mod_{kind}"),
            enabled: true,
            source: ModulatorSource::Lfo {
                waveform: LfoWaveform::Sine,
                sync: LfoSync::LoopCycles,
                rate: 1.0,
                bpm: 120.0,
                phase: 0.25,
            },
            target: ModulatorTarget::EffectParam {
                layer_index: 0,
                param: EffectModParam::Primary,
            },
            depth: 0.5,
            bias: 0.0,
        }];
        apply_modulators_to_config(&mut cfg, 6, None);
        validate_pipeline_config(&cfg).unwrap();
    }

    // All new Milestone 2 built-in presets render cleanly
    let src = generate_sample_image(128, 128);
    let presets = builtin_presets();
    for pid in [
        "builtin_letterpress_zine",
        "builtin_ebru_marbled_press",
        "builtin_watercolor_riso",
        "builtin_graphite_study",
        "builtin_damascus_plotter",
        "builtin_charred_archive",
        "builtin_lenticular_signal",
        "builtin_diffraction_chrome",
        "builtin_calcite_prism",
    ] {
        let p = presets
            .iter()
            .find(|p| p.id == pid)
            .unwrap_or_else(|| panic!("Missing built-in preset {pid}"));
        let out = render_frame(&src, &p.config, None).unwrap();
        assert_eq!(out.frame.width, 128);
    }

    // Performance smoke check: 800x800 single-pass Letterpress should stay fast
    let big = generate_sample_image(800, 800);
    let mut perf_cfg = PipelineConfig::default();
    perf_cfg.effect_stack = vec![build_effect_layer("letterpress", "lp".into(), None).unwrap()];
    let t0 = Instant::now();
    let _ = render_frame(&big, &perf_cfg, None).unwrap();
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    assert!(
        elapsed_ms < 1500.0,
        "Letterpress 800x800 render unexpectedly slow: {elapsed_ms:.1} ms"
    );
}
