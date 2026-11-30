use chromoth_core::{
    apply_modulators_to_config, build_effect_layer, builtin_presets, engine_schema_json,
    evaluate_config_at_frame, render_frame, render_frame_at_time, snap_config_to_seamless_loop,
    AnamorphicFlareTint, AnimatableParam, CameraConfig, DisplayOpticsMode, Easing, EffectLayer,
    EffectModParam, EffectParams, FilmGateFormat, FilmStockLook, HeatFractureMode, ImageFrame,
    Keyframe, KeyframeTrack, LfoSync, LfoWaveform, Lut3D, Modulator, ModulatorSource,
    ModulatorTarget, NoirAtmosphereMode, PipelineConfig,
};

fn make_rich_cinema_source(w: u32, h: u32) -> ImageFrame {
    let mut data = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let u = x as f32 / w.max(1) as f32;
            let v = y as f32 / h.max(1) as f32;
            let dx = u - 0.5;
            let dy = v - 0.45;
            let dist = (dx * dx + dy * dy).sqrt();
            let hotspot = (1.0 - (dist / 0.16).min(1.0)).powf(2.2);
            let stripe = (((u * 10.0).sin() * 0.5 + 0.5) * 0.35)
                + (((v * 7.0).cos() * 0.5 + 0.5) * 0.25);
            let r = ((0.12 + u * 0.55 + hotspot * 0.95).clamp(0.0, 1.0) * 255.0) as u8;
            let g = ((0.10 + stripe * 0.65 + hotspot * 0.88).clamp(0.0, 1.0) * 255.0) as u8;
            let b = ((0.18 + (1.0 - v) * 0.55 + hotspot * 0.78).clamp(0.0, 1.0) * 255.0) as u8;
            let i = ((y * w + x) * 4) as usize;
            data[i] = r;
            data[i + 1] = g;
            data[i + 2] = b;
            data[i + 3] = 255;
        }
    }
    ImageFrame::new(w, h, data).unwrap()
}

fn mean_abs_diff(a: &ImageFrame, b: &ImageFrame) -> f32 {
    assert_eq!(a.width, b.width);
    assert_eq!(a.height, b.height);
    let mut sum = 0.0f64;
    let n = (a.width * a.height * 3) as f64;
    for (pa, pb) in a.rgba.chunks_exact(4).zip(b.rgba.chunks_exact(4)) {
        sum += (pa[0] as f64 - pb[0] as f64).abs();
        sum += (pa[1] as f64 - pb[1] as f64).abs();
        sum += (pa[2] as f64 - pb[2] as f64).abs();
    }
    (sum / n.max(1.0)) as f32
}

fn base_fx_config() -> PipelineConfig {
    let mut cfg = PipelineConfig::default();
    cfg.algorithm.scale = 1;
    cfg.color.palette_id = "cmyk_print".into();
    cfg.color.depth = 16;
    cfg.compositor.opacity = 1.0;
    cfg
}

fn with_effect_config(effect: EffectParams) -> PipelineConfig {
    let mut cfg = base_fx_config();
    cfg.effect_stack = vec![EffectLayer {
        id: "cinema_fx".into(),
        enabled: true,
        mix: 1.0,
        params: effect,
    }];
    cfg
}

#[test]
fn cinema_enum_serde_matches_schema_strings() {
    let schema = engine_schema_json();

    let stocks = [
        FilmStockLook::Kodak2383,
        FilmStockLook::Cinestill800T,
        FilmStockLook::FujiEterna,
        FilmStockLook::BleachBypass,
        FilmStockLook::Technicolor2Strip,
        FilmStockLook::TriX400,
        FilmStockLook::None,
    ];
    let serialized_stocks: Vec<String> = stocks
        .iter()
        .map(|s| serde_json::to_value(s).unwrap().as_str().unwrap().to_string())
        .collect();
    let schema_stocks: Vec<String> = schema["filmStockLooks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    assert_eq!(serialized_stocks, schema_stocks);

    let gates = [
        FilmGateFormat::None,
        FilmGateFormat::Scope239,
        FilmGateFormat::Flat185,
        FilmGateFormat::Academy43,
        FilmGateFormat::Super16Sprockets,
        FilmGateFormat::Film35Sprockets,
    ];
    let serialized_gates: Vec<String> = gates
        .iter()
        .map(|g| serde_json::to_value(g).unwrap().as_str().unwrap().to_string())
        .collect();
    let schema_gates: Vec<String> = schema["filmGateFormats"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    assert_eq!(serialized_gates, schema_gates);

    let tints = [
        AnamorphicFlareTint::CobaltBlue,
        AnamorphicFlareTint::WarmAmber,
        AnamorphicFlareTint::Natural,
    ];
    let serialized_tints: Vec<String> = tints
        .iter()
        .map(|t| serde_json::to_value(t).unwrap().as_str().unwrap().to_string())
        .collect();
    let schema_tints: Vec<String> = schema["anamorphicFlareTints"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    assert_eq!(serialized_tints, schema_tints);

    let noirs = [
        NoirAtmosphereMode::VenetianBlinds,
        NoirAtmosphereMode::Searchlight,
        NoirAtmosphereMode::LightPillars,
        NoirAtmosphereMode::RainLens,
        NoirAtmosphereMode::LightLeak,
    ];
    let serialized_noirs: Vec<String> = noirs
        .iter()
        .map(|n| serde_json::to_value(n).unwrap().as_str().unwrap().to_string())
        .collect();
    let schema_noirs: Vec<String> = schema["noirAtmosphereModes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    assert_eq!(serialized_noirs, schema_noirs);

    let heats = [
        HeatFractureMode::SchlierenHaze,
        HeatFractureMode::ShatteredGlass,
        HeatFractureMode::KintsugiGold,
    ];
    let serialized_heats: Vec<String> = heats
        .iter()
        .map(|h| serde_json::to_value(h).unwrap().as_str().unwrap().to_string())
        .collect();
    let schema_heats: Vec<String> = schema["heatFractureModes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    assert_eq!(serialized_heats, schema_heats);

    let displays = [
        DisplayOpticsMode::FiberOptic,
        DisplayOpticsMode::TrinitronGrille,
        DisplayOpticsMode::OledPentile,
        DisplayOpticsMode::EInkStipple,
        DisplayOpticsMode::DichroicGlass,
    ];
    let serialized_displays: Vec<String> = displays
        .iter()
        .map(|d| serde_json::to_value(d).unwrap().as_str().unwrap().to_string())
        .collect();
    let schema_displays: Vec<String> = schema["displayOpticsModes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    assert_eq!(serialized_displays, schema_displays);

    assert_eq!(
        serde_json::to_value(AnimatableParam::CameraZoom).unwrap(),
        serde_json::json!("camera_zoom")
    );
}

#[test]
fn lut3d_parses_valid_cube_and_rejects_malformed() {
    // 2x2x2 color-inverting 3D LUT (red varies fastest in .cube spec)
    let invert_cube = r#"
TITLE "Test Invert 2x2x2"
LUT_3D_SIZE 2
DOMAIN_MIN 0.0 0.0 0.0
DOMAIN_MAX 1.0 1.0 1.0
1.0 1.0 1.0
0.0 1.0 1.0
1.0 0.0 1.0
0.0 0.0 1.0
1.0 1.0 0.0
0.0 1.0 0.0
1.0 0.0 0.0
0.0 0.0 0.0
"#;
    let lut = Lut3D::parse_cube(invert_cube).expect("valid 2x2x2 .cube should parse");
    assert_eq!(lut.size, 2);
    let sample = lut.sample([0.25, 0.75, 0.1]);
    assert!((sample[0] - 0.75).abs() < 1e-4);
    assert!((sample[1] - 0.25).abs() < 1e-4);
    assert!((sample[2] - 0.90).abs() < 1e-4);

    // Reject missing size / wrong entry count
    assert!(Lut3D::parse_cube("TITLE \"Broken\"\n0.0 0.0 0.0\n").is_err());
    assert!(Lut3D::parse_cube("LUT_3D_SIZE 2\n0.0 0.0 0.0\n").is_err());
}

#[test]
fn film_stock_looks_gates_split_tone_and_cube_lut_transform_frame() {
    let src = make_rich_cinema_source(160, 120);
    let base = render_frame(&src, &base_fx_config(), None).unwrap().frame;

    for stock in [
        FilmStockLook::Kodak2383,
        FilmStockLook::Cinestill800T,
        FilmStockLook::FujiEterna,
        FilmStockLook::BleachBypass,
        FilmStockLook::Technicolor2Strip,
        FilmStockLook::TriX400,
    ] {
        let cfg = with_effect_config(EffectParams::FilmStock {
            stock,
            halation: 0.55,
            grain: 0.4,
            gate_weave: 0.25,
            gate: FilmGateFormat::Scope239,
            shadow_tint: Some([18, 48, 80]),
            highlight_tint: Some([255, 210, 150]),
            split_balance: 0.35,
            lut_name: None,
            lut_cube: None,
        });
        let out = render_frame(&src, &cfg, None).unwrap();
        assert!(
            mean_abs_diff(&base, &out.frame) > 6.0,
            "FilmStock::{stock:?} should visibly transform frame"
        );
    }

    // Verify aspect mattes and Super16 / 35mm sprocket gates draw visibly
    for gate in [
        FilmGateFormat::Flat185,
        FilmGateFormat::Super16Sprockets,
        FilmGateFormat::Film35Sprockets,
    ] {
        let cfg = with_effect_config(EffectParams::FilmStock {
            stock: FilmStockLook::None,
            halation: 0.0,
            grain: 0.0,
            gate_weave: 0.0,
            gate,
            shadow_tint: None,
            highlight_tint: None,
            split_balance: 0.0,
            lut_name: None,
            lut_cube: None,
        });
        let out = render_frame(&src, &cfg, None).unwrap();
        assert!(
            mean_abs_diff(&base, &out.frame) > 1.0,
            "FilmGateFormat::{gate:?} should draw matte or sprockets"
        );
    }

    // Verify Academy43 pillars on wide 16:9 canvas
    let wide_src = make_rich_cinema_source(192, 108);
    let wide_base = render_frame(&wide_src, &base_fx_config(), None).unwrap().frame;
    let academy_cfg = with_effect_config(EffectParams::FilmStock {
        stock: FilmStockLook::None,
        halation: 0.0,
        grain: 0.0,
        gate_weave: 0.0,
        gate: FilmGateFormat::Academy43,
        shadow_tint: None,
        highlight_tint: None,
        split_balance: 0.0,
        lut_name: None,
        lut_cube: None,
    });
    let academy_out = render_frame(&wide_src, &academy_cfg, None).unwrap();
    assert!(mean_abs_diff(&wide_base, &academy_out.frame) > 5.0);

    // Verify embedded .cube LUT runs cleanly when stock == None
    let invert_cube = "LUT_3D_SIZE 2\n1 1 1\n0 1 1\n1 0 1\n0 0 1\n1 1 0\n0 1 0\n1 0 0\n0 0 0\n";
    let cfg = with_effect_config(EffectParams::FilmStock {
        stock: FilmStockLook::None,
        halation: 0.0,
        grain: 0.0,
        gate_weave: 0.0,
        gate: FilmGateFormat::None,
        shadow_tint: None,
        highlight_tint: None,
        split_balance: 0.0,
        lut_name: Some("invert.cube".into()),
        lut_cube: Some(invert_cube.into()),
    });
    let out = render_frame(&src, &cfg, None).unwrap();
    assert!(mean_abs_diff(&base, &out.frame) > 40.0);
}

#[test]
fn anamorphic_lens_flares_mist_tilt_and_mechanical_iris_wipe() {
    let src = make_rich_cinema_source(128, 96);
    let base = render_frame(&src, &base_fx_config(), None).unwrap().frame;

    for tint in [
        AnamorphicFlareTint::CobaltBlue,
        AnamorphicFlareTint::WarmAmber,
        AnamorphicFlareTint::Natural,
    ] {
        let cfg = with_effect_config(EffectParams::AnamorphicLens {
            flare_intensity: 0.9,
            flare_threshold: 0.6,
            flare_tint: tint,
            pro_mist: 0.45,
            tilt_shift: 0.4,
            focus_y: 0.5,
            iris_open: 1.0,
        });
        let out = render_frame(&src, &cfg, None).unwrap();
        let diff = mean_abs_diff(&base, &out.frame);
        let max_diff = base
            .rgba
            .chunks_exact(4)
            .zip(out.frame.rgba.chunks_exact(4))
            .map(|(a, b)| {
                (a[0] as i32 - b[0] as i32)
                    .abs()
                    .max((a[1] as i32 - b[1] as i32).abs())
                    .max((a[2] as i32 - b[2] as i32).abs())
            })
            .max()
            .unwrap_or(0);
        assert!(
            diff > 1.0 && max_diff >= 18,
            "AnamorphicLens::{tint:?} diff={diff:.3}, max_diff={max_diff}"
        );
    }

    // Closed iris (iris_open = 0.0) should occlude almost the entire frame to near-black
    let closed_cfg = with_effect_config(EffectParams::AnamorphicLens {
        flare_intensity: 0.0,
        flare_threshold: 0.8,
        flare_tint: AnamorphicFlareTint::Natural,
        pro_mist: 0.0,
        tilt_shift: 0.0,
        focus_y: 0.5,
        iris_open: 0.0,
    });
    let closed = render_frame(&src, &closed_cfg, None).unwrap();
    let avg_luma: f32 = closed
        .frame
        .rgba
        .chunks_exact(4)
        .map(|p| (p[0] as f32 + p[1] as f32 + p[2] as f32) / 3.0)
        .sum::<f32>()
        / (closed.frame.width * closed.frame.height) as f32;
    assert!(
        avg_luma < 24.0,
        "Closed 9-blade iris wipe should darken frame strongly (avg_luma={avg_luma:.2})"
    );
}

#[test]
fn noir_atmosphere_and_heat_fracture_all_modes_and_seamless_loops() {
    let src = make_rich_cinema_source(112, 84);
    let base = render_frame(&src, &base_fx_config(), None).unwrap().frame;

    for mode in [
        NoirAtmosphereMode::VenetianBlinds,
        NoirAtmosphereMode::Searchlight,
        NoirAtmosphereMode::LightPillars,
        NoirAtmosphereMode::RainLens,
        NoirAtmosphereMode::LightLeak,
    ] {
        let mut cfg = with_effect_config(EffectParams::NoirAtmosphere {
            mode,
            intensity: 0.78,
            scale: 1.0,
            angle: 20.0,
            warmth: 0.5,
            speed: 1.0,
            seed: 42,
        });
        cfg.timeline.total_frames = 24;
        let f0 = render_frame_at_time(&src, &cfg, &[], 0, None).unwrap().frame;
        let f_mid = render_frame_at_time(&src, &cfg, &[], 6, None).unwrap().frame;
        let f_loop = render_frame_at_time(&src, &cfg, &[], 24, None).unwrap().frame;
        let diff = mean_abs_diff(&base, &f0);
        let max_diff = base
            .rgba
            .chunks_exact(4)
            .zip(f0.rgba.chunks_exact(4))
            .map(|(a, b)| {
                (a[0] as i32 - b[0] as i32)
                    .abs()
                    .max((a[1] as i32 - b[1] as i32).abs())
                    .max((a[2] as i32 - b[2] as i32).abs())
            })
            .max()
            .unwrap_or(0);
        assert!(
            diff > 1.0 && max_diff > 18,
            "NoirAtmosphere::{mode:?} should visibly transform frame (diff={diff:.3}, max_diff={max_diff})"
        );
        assert!(
            mean_abs_diff(&f0, &f_loop) < 0.25,
            "NoirAtmosphere::{mode:?} must loop seamlessly at integer speed"
        );
        if !matches!(mode, NoirAtmosphereMode::VenetianBlinds) {
            assert!(
                mean_abs_diff(&f0, &f_mid) > 0.08,
                "NoirAtmosphere::{mode:?} should animate across the loop"
            );
        }
    }

    for mode in [
        HeatFractureMode::SchlierenHaze,
        HeatFractureMode::ShatteredGlass,
        HeatFractureMode::KintsugiGold,
    ] {
        let mut cfg = with_effect_config(EffectParams::HeatFracture {
            mode,
            amount: 0.72,
            scale: 1.0,
            speed: 1.0,
            seed: 42,
        });
        cfg.timeline.total_frames = 24;
        let f0 = render_frame_at_time(&src, &cfg, &[], 0, None).unwrap().frame;
        let f_loop = render_frame_at_time(&src, &cfg, &[], 24, None).unwrap().frame;
        assert!(
            mean_abs_diff(&base, &f0) > 1.5,
            "HeatFracture::{mode:?} should visibly transform frame"
        );
        assert!(
            mean_abs_diff(&f0, &f_loop) < 0.25,
            "HeatFracture::{mode:?} must loop seamlessly at integer speed"
        );
    }
}

#[test]
fn display_optics_all_modes_render_distinct_structures() {
    let src = make_rich_cinema_source(112, 84);
    let base = render_frame(&src, &base_fx_config(), None).unwrap().frame;
    for mode in [
        DisplayOpticsMode::FiberOptic,
        DisplayOpticsMode::TrinitronGrille,
        DisplayOpticsMode::OledPentile,
        DisplayOpticsMode::EInkStipple,
        DisplayOpticsMode::DichroicGlass,
    ] {
        let cfg = with_effect_config(EffectParams::DisplayOptics {
            mode,
            pitch: 10.0,
            intensity: 0.85,
            angle: 28.0,
        });
        let out = render_frame(&src, &cfg, None).unwrap();
        assert!(
            mean_abs_diff(&base, &out.frame) > 4.0,
            "DisplayOptics::{mode:?} should visibly transform frame"
        );
    }
}

#[test]
fn camera_motion_stage_loops_seamlessly_and_supports_keyframes_and_snap() {
    let src = make_rich_cinema_source(120, 90);
    let base_cfg = base_fx_config();
    let base = render_frame(&src, &base_cfg, None).unwrap().frame;

    let mut cfg = base_fx_config();
    cfg.timeline.total_frames = 24;
    cfg.camera = CameraConfig {
        enabled: true,
        zoom: 1.15,
        zoom_delta: 0.2,
        pan_x: 0.02,
        pan_y: -0.02,
        pan_delta_x: 0.08,
        pan_delta_y: 0.05,
        rotation: 4.0,
        handheld: 0.4,
        speed: 1.0,
        seamless_loop: true,
    };

    let f0 = render_frame_at_time(&src, &cfg, &[], 0, None).unwrap().frame;
    let f12 = render_frame_at_time(&src, &cfg, &[], 12, None).unwrap().frame;
    let f24 = render_frame_at_time(&src, &cfg, &[], 24, None).unwrap().frame;

    assert!(mean_abs_diff(&base, &f0) > 4.0, "Camera zoom/roll should transform frame");
    assert!(mean_abs_diff(&f0, &f12) > 2.0, "Camera motion should animate across frames");
    assert!(
        mean_abs_diff(&f0, &f24) < 0.05,
        "Seamless camera motion must return cleanly to frame 0 at total_frames"
    );

    // Keyframe track for AnimatableParam::CameraZoom
    cfg.timeline.tracks.push(KeyframeTrack {
        param: AnimatableParam::CameraZoom,
        target_fx_id: None,
        keyframes: vec![
            Keyframe { frame: 0, value: 1.0, easing: Easing::Linear },
            Keyframe { frame: 24, value: 2.0, easing: Easing::Linear },
        ],
    });
    let eval_mid = evaluate_config_at_frame(&cfg, 12);
    assert!((eval_mid.camera.zoom - 1.5).abs() < 0.05);

    // snap_config_to_seamless_loop quantizes camera + noir + heat speeds
    let mut dirty = PipelineConfig::default();
    dirty.camera.enabled = true;
    dirty.camera.speed = 1.6;
    dirty.camera.seamless_loop = false;
    dirty.effect_stack = vec![
        build_effect_layer("noir_atmosphere", "n1".into(), Some(&serde_json::json!({ "speed": 2.4 }))).unwrap(),
        build_effect_layer("heat_fracture", "h1".into(), Some(&serde_json::json!({ "speed": 1.3 }))).unwrap(),
    ];
    let changes = snap_config_to_seamless_loop(&mut dirty);
    assert!(changes >= 4);
    assert_eq!(dirty.camera.speed, 2.0);
    assert!(dirty.camera.seamless_loop);
    if let EffectParams::NoirAtmosphere { speed, .. } = dirty.effect_stack[0].params {
        assert_eq!(speed, 2.0);
    }
    if let EffectParams::HeatFracture { speed, .. } = dirty.effect_stack[1].params {
        assert_eq!(speed, 1.0);
    }
}

#[test]
fn v020_json_without_camera_field_deserializes_with_camera_disabled() {
    let mut val = serde_json::to_value(PipelineConfig::default()).unwrap();
    val.as_object_mut().unwrap().remove("camera");
    let decoded: PipelineConfig = serde_json::from_value(val).unwrap();
    assert!(!decoded.camera.enabled);
    assert!((decoded.camera.zoom - 1.0).abs() < 1e-5);
}

#[test]
fn cinema_presets_and_modulators_and_control_builders_work() {
    let presets = builtin_presets();
    assert_eq!(presets.len(), 41);

    let cinema_ids = [
        "builtin_cinestill_anamorphic",
        "builtin_film_noir_blinds",
        "builtin_rain_noir_lens",
        "builtin_kintsugi_gold_press",
        "builtin_shattered_cinema_glass",
        "builtin_fiber_optic_faceplate",
        "builtin_trinitron_macro_dichroic",
    ];
    let src = make_rich_cinema_source(96, 72);
    for id in cinema_ids {
        let preset = presets
            .iter()
            .find(|p| p.id == id)
            .unwrap_or_else(|| panic!("Missing cinema preset {id}"));
        let out = render_frame_at_time(&src, &preset.config, &[], 6, None).unwrap();
        assert_eq!(out.frame.width, 96);
        assert_eq!(out.frame.height, 72);
        assert!(mean_abs_diff(&src, &out.frame) > 2.0, "Preset {id} produced no visible change");
    }

    // Build all 5 cinema FX via control builder & modulate them cleanly
    let mut cfg = PipelineConfig::default();
    for (idx, kind) in [
        "film_stock",
        "anamorphic_lens",
        "noir_atmosphere",
        "heat_fracture",
        "display_optics",
    ]
    .iter()
    .enumerate()
    {
        cfg.effect_stack
            .push(build_effect_layer(kind, format!("fx_{idx}"), None).unwrap());
    }
    cfg.timeline.modulators = vec![
        Modulator {
            id: "m_cam".into(),
            enabled: true,
            source: ModulatorSource::Lfo {
                waveform: LfoWaveform::Sine,
                sync: LfoSync::LoopCycles,
                rate: 1.0,
                bpm: 120.0,
                phase: 0.25,
            },
            target: ModulatorTarget::Param {
                param: AnimatableParam::CameraZoom,
            },
            depth: 0.35,
            bias: 0.0,
        },
        Modulator {
            id: "m_fx".into(),
            enabled: true,
            source: ModulatorSource::Lfo {
                waveform: LfoWaveform::Sine,
                sync: LfoSync::LoopCycles,
                rate: 1.0,
                bpm: 120.0,
                phase: 0.25,
            },
            target: ModulatorTarget::EffectParam {
                layer_index: 1,
                param: EffectModParam::Primary,
            },
            depth: 0.4,
            bias: 0.0,
        },
    ];
    let base_zoom = cfg.camera.zoom;
    apply_modulators_to_config(&mut cfg, 6, None);
    assert!((cfg.camera.zoom - base_zoom).abs() > 0.05);
}

#[test]
fn astra_r1_hud_small_leader_custom_label_bounds_and_zero_alpha_isolation() {
    use chromoth_core::{
        HudBoxStyle, HudDetectMode, HudFillMode, HudProfile, RenderMode, VideoFrameContext,
    };
    use std::time::Instant;

    // A1: Leader reticle on valid short landscape frames (heights 16..31) must never panic
    for h in [16u32, 20, 24, 30] {
        let mut rgba = vec![0u8; (120 * h * 4) as usize];
        for y in 4..(h - 4) {
            for x in 30..60 {
                let i = ((y * 120 + x) * 4) as usize;
                rgba[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
        let src = ImageFrame::new(120, h, rgba).unwrap();
        let mut cfg = PipelineConfig::default();
        cfg.algorithm.scale = 1;
        cfg.effect_stack = vec![EffectLayer {
            id: "hud_leader".into(),
            enabled: true,
            mix: 1.0,
            params: EffectParams::BlobTrack {
                threshold: 0.4,
                min_area: 0.002,
                max_blobs: 6,
                show_boxes: true,
                show_labels: true,
                connect_lines: true,
                color: [208, 255, 68],
                opacity: 1.0,
                detect_mode: HudDetectMode::Luminance,
                hud_profile: HudProfile::Tactical,
                box_style: HudBoxStyle::Leader,
                fill_mode: HudFillMode::None,
                use_raw_source: true,
                target_color: [255, 0, 0],
                custom_labels: "SHORT_FRAME".into(),
                geo_lat: 0.0,
                geo_lon: 0.0,
                accent_color: None,
            },
        }];
        let out = render_frame(&src, &cfg, None).unwrap();
        assert_eq!(out.frame.height, h);
    }

    // A6: Oversized custom_labels pool & very long strings stay bounded and fast
    let huge_labels = (0..400)
        .map(|i| format!("LABEL_{i}_{}", "X".repeat(200)))
        .collect::<Vec<_>>()
        .join(",");
    let src = make_rich_cinema_source(128, 96);
    let cfg = with_effect_config(EffectParams::BlobTrack {
        threshold: 0.35,
        min_area: 0.003,
        max_blobs: 8,
        show_boxes: true,
        show_labels: true,
        connect_lines: false,
        color: [208, 255, 68],
        opacity: 1.0,
        detect_mode: HudDetectMode::Luminance,
        hud_profile: HudProfile::Tactical,
        box_style: HudBoxStyle::Brackets,
        fill_mode: HudFillMode::None,
        use_raw_source: true,
        target_color: [255, 0, 0],
        custom_labels: huge_labels,
        geo_lat: 0.0,
        geo_lon: 0.0,
        accent_color: None,
    });
    let t0 = Instant::now();
    let _ = render_frame(&src, &cfg, None).unwrap();
    assert!(t0.elapsed().as_secs_f32() < 1.5, "HUD huge custom_labels unexpectedly slow");

    // A7: Two sources differing ONLY in RGB beneath alpha == 0 must produce identical visible pixels
    let make_alpha_fixture = |hidden_rgb: [u8; 3]| -> ImageFrame {
        let (w, h) = (96u32, 96u32);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                if (28..68).contains(&x) && (28..68).contains(&y) {
                    rgba[i..i + 4].copy_from_slice(&[90, 120, 160, 255]);
                } else {
                    rgba[i] = hidden_rgb[0];
                    rgba[i + 1] = hidden_rgb[1];
                    rgba[i + 2] = hidden_rgb[2];
                    rgba[i + 3] = 0;
                }
            }
        }
        ImageFrame::new(w, h, rgba).unwrap()
    };
    let alpha_dark = make_alpha_fixture([0, 0, 0]);
    let alpha_bright = make_alpha_fixture([255, 255, 255]);

    for effect in [
        EffectParams::FilmStock {
            stock: FilmStockLook::Cinestill800T,
            halation: 0.8,
            grain: 0.0,
            gate_weave: 0.4,
            gate: FilmGateFormat::None,
            shadow_tint: None,
            highlight_tint: None,
            split_balance: 0.0,
            lut_name: None,
            lut_cube: None,
        },
        EffectParams::AnamorphicLens {
            flare_intensity: 1.0,
            flare_threshold: 0.5,
            flare_tint: AnamorphicFlareTint::CobaltBlue,
            pro_mist: 0.7,
            tilt_shift: 0.0,
            focus_y: 0.5,
            iris_open: 1.0,
        },
        EffectParams::NoirAtmosphere {
            mode: NoirAtmosphereMode::LightPillars,
            intensity: 0.9,
            scale: 1.0,
            angle: 0.0,
            warmth: 0.4,
            speed: 0.0,
            seed: 1,
        },
        EffectParams::BlobTrack {
            threshold: 0.65,
            min_area: 0.005,
            max_blobs: 6,
            show_boxes: true,
            show_labels: true,
            connect_lines: false,
            color: [208, 255, 68],
            opacity: 1.0,
            detect_mode: HudDetectMode::Luminance,
            hud_profile: HudProfile::CvBlob,
            box_style: HudBoxStyle::FullBox,
            fill_mode: HudFillMode::None,
            use_raw_source: true,
            target_color: [255, 0, 0],
            custom_labels: String::new(),
            geo_lat: 0.0,
            geo_lon: 0.0,
            accent_color: None,
        },
    ] {
        let mut c = with_effect_config(effect);
        c.camera.enabled = true;
        c.camera.zoom = 1.1;
        c.camera.pan_x = 0.03;
        c.camera.handheld = 0.0;
        let out_a = render_frame(&alpha_dark, &c, None).unwrap().frame;
        let out_b = render_frame(&alpha_bright, &c, None).unwrap().frame;
        // Compare all opaque pixels (alpha > 0)
        for (pa, pb) in out_a.rgba.chunks_exact(4).zip(out_b.rgba.chunks_exact(4)) {
            assert_eq!(pa[3], pb[3], "Alpha channel mismatch on zero-alpha isolation");
            if pa[3] > 0 {
                assert_eq!(pa, pb, "Hidden RGB beneath alpha=0 leaked into opaque pixels!");
            }
        }
    }

    // A12: Static non-identity camera transform over identical video frames generates ZERO false motion
    let frame_still = make_rich_cinema_source(128, 96);
    let video_frames = vec![frame_still.clone(), frame_still.clone(), frame_still.clone()];
    let mut motion_cfg = PipelineConfig::default();
    motion_cfg.mode = RenderMode::Dither;
    motion_cfg.algorithm.scale = 1;
    motion_cfg.camera = CameraConfig {
        enabled: true,
        zoom: 1.25,
        zoom_delta: 0.0,
        pan_x: 0.08,
        pan_y: -0.05,
        pan_delta_x: 0.0,
        pan_delta_y: 0.0,
        rotation: 8.0,
        handheld: 0.0,
        speed: 0.0,
        seamless_loop: false,
    };
    let base_no_hud = chromoth_core::render_frame_with_context(
        &frame_still,
        &motion_cfg,
        &[],
        1,
        None,
        Some(&VideoFrameContext {
            video_frames: &video_frames,
            prev_rendered: None,
            audio: None,
        }),
    )
    .unwrap()
    .frame;
    motion_cfg.effect_stack = vec![EffectLayer {
        id: "motion_hud".into(),
        enabled: true,
        mix: 1.0,
        params: EffectParams::BlobTrack {
            threshold: 0.2,
            min_area: 0.002,
            max_blobs: 8,
            show_boxes: true,
            show_labels: true,
            connect_lines: false,
            color: [255, 40, 40],
            opacity: 1.0,
            detect_mode: HudDetectMode::Motion,
            hud_profile: HudProfile::Tactical,
            box_style: HudBoxStyle::FullBox,
            fill_mode: HudFillMode::None,
            use_raw_source: true,
            target_color: [255, 0, 0],
            custom_labels: String::new(),
            geo_lat: 0.0,
            geo_lon: 0.0,
            accent_color: None,
        },
    }];
    let with_motion_hud = chromoth_core::render_frame_with_context(
        &frame_still,
        &motion_cfg,
        &[],
        1,
        None,
        Some(&VideoFrameContext {
            video_frames: &video_frames,
            prev_rendered: None,
            audio: None,
        }),
    )
    .unwrap()
    .frame;
    assert_eq!(
        base_no_hud.rgba, with_motion_hud.rgba,
        "Static camera over identical video frames must not trigger false HUD motion targets"
    );
    let _ = cfg;
}

#[test]
fn astra_r1_camera_native_exports_linear_speed_iris_dichroic_lut_and_presets() {
    use chromoth_core::{
        builtin_palettes, export_plotter_to_svg_with_context,
        export_riso_plates_to_svg_with_context, render_ascii_text, validate_pipeline_config,
        RenderMode,
    };

    // A2: Camera framing applies consistently to Plotter SVG, Riso SVG, and ASCII text exports
    let mut rgba = vec![0u8; 96 * 96 * 4];
    for y in 10..36 {
        for x in 10..36 {
            let i = ((y * 96 + x) * 4) as usize;
            rgba[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
        }
    }
    let landmark = ImageFrame::new(96, 96, rgba).unwrap();

    let mut cam_cfg = PipelineConfig::default();
    cam_cfg.timeline.total_frames = 24;
    cam_cfg.camera = CameraConfig {
        enabled: false,
        zoom: 1.35,
        zoom_delta: 0.0,
        pan_x: -0.22,
        pan_y: -0.22,
        pan_delta_x: 0.0,
        pan_delta_y: 0.0,
        rotation: 0.0,
        handheld: 0.0,
        speed: 1.0,
        seamless_loop: true,
    };
    let ascii_off = render_ascii_text(&landmark, &cam_cfg, 6).unwrap();
    let plotter_off = export_plotter_to_svg_with_context(&landmark, &cam_cfg, &[], 6, None).svg;
    let riso_off =
        export_riso_plates_to_svg_with_context(&landmark, &cam_cfg, &[], 6, None, false, 2)
            .unwrap()
            .svg;

    cam_cfg.camera.enabled = true;
    let ascii_on = render_ascii_text(&landmark, &cam_cfg, 6).unwrap();
    let plotter_on = export_plotter_to_svg_with_context(&landmark, &cam_cfg, &[], 6, None).svg;
    let riso_on =
        export_riso_plates_to_svg_with_context(&landmark, &cam_cfg, &[], 6, None, false, 2)
            .unwrap()
            .svg;
    assert_ne!(ascii_off, ascii_on, "ASCII .txt export must honor active CameraConfig");
    assert_ne!(plotter_off, plotter_on, "Plotter SVG export must honor active CameraConfig");
    assert_ne!(riso_off, riso_on, "Riso SVG export must honor active CameraConfig");

    // A4: Strict .cube validation rejects invalid domain, excess rows, LUT_1D_SIZE, and config validation catches bad embedded LUTs
    assert!(Lut3D::parse_cube("LUT_1D_SIZE 2\n0 0 0\n1 1 1\n").is_err());
    assert!(Lut3D::parse_cube(
        "LUT_3D_SIZE 2\nDOMAIN_MIN 1.0 0.0 0.0\nDOMAIN_MAX 0.5 1.0 1.0\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n"
    )
    .is_err());
    assert!(Lut3D::parse_cube(
        "LUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n0.5 0.5 0.5\n"
    )
    .is_err());
    let bad_lut_cfg = with_effect_config(EffectParams::FilmStock {
        stock: FilmStockLook::None,
        halation: 0.0,
        grain: 0.0,
        gate_weave: 0.0,
        gate: FilmGateFormat::None,
        shadow_tint: None,
        highlight_tint: None,
        split_balance: 0.0,
        lut_name: Some("broken.cube".into()),
        lut_cube: Some("LUT_3D_SIZE 2\n0 0 0\n".into()),
    });
    assert!(
        validate_pipeline_config(&bad_lut_cfg).is_err(),
        "validate_pipeline_config must reject malformed embedded .cube LUT"
    );

    // A8: Widescreen 16:9 and portrait 9:16 mechanical iris closes smoothly with ZERO pop at 0.99 -> 1.0
    for (w, h) in [(192u32, 108u32), (108u32, 192u32)] {
        let src_ar = make_rich_cinema_source(w, h);
        let mk = |iris_open: f32| {
            let cfg = with_effect_config(EffectParams::AnamorphicLens {
                flare_intensity: 0.0,
                flare_threshold: 0.9,
                flare_tint: AnamorphicFlareTint::Natural,
                pro_mist: 0.0,
                tilt_shift: 0.0,
                focus_y: 0.5,
                iris_open,
            });
            render_frame(&src_ar, &cfg, None).unwrap().frame
        };
        let f96 = mk(0.96);
        let f99 = mk(0.99);
        let f100 = mk(1.0);
        let final_step = mean_abs_diff(&f99, &f100);
        let prev_step = mean_abs_diff(&f96, &f99);
        assert!(
            final_step < 1.5 && final_step <= prev_step + 0.5,
            "Iris popped at end of travel on {w}x{h}: final_step={final_step:.3}, prev_step={prev_step:.3}"
        );
    }

    // A9: Dichroic glass produces identical RGB hue at matching normalized coordinates across spatial scales
    let make_flat = |w: u32, h: u32| -> ImageFrame {
        let mut data = vec![0u8; (w * h * 4) as usize];
        for px in data.chunks_exact_mut(4) {
            px.copy_from_slice(&[140, 140, 140, 255]);
        }
        ImageFrame::new(w, h, data).unwrap()
    };
    let mut f_lo = make_flat(384, 256);
    let mut f_hi = make_flat(1536, 1024);
    chromoth_core::cinema_fx::apply_display_optics(
        &mut f_lo,
        DisplayOpticsMode::DichroicGlass,
        14.0,
        0.85,
        24.0,
        0.5,
    );
    chromoth_core::cinema_fx::apply_display_optics(
        &mut f_hi,
        DisplayOpticsMode::DichroicGlass,
        14.0,
        0.85,
        24.0,
        2.0,
    );
    let p_lo = &f_lo.rgba[((128 * 384 + 192) * 4)..((128 * 384 + 192) * 4 + 3)];
    let p_hi = &f_hi.rgba[((512 * 1536 + 768) * 4)..((512 * 1536 + 768) * 4 + 3)];
    for ch in 0..3 {
        assert!(
            (p_lo[ch] as i32 - p_hi[ch] as i32).abs() <= 2,
            "Dichroic hue drifted across resolution scales: lo={p_lo:?} vs hi={p_hi:?}"
        );
    }

    // A13: Every single built-in preset references a valid shipped palette ID and validates cleanly
    let valid_palettes: std::collections::HashSet<String> =
        builtin_palettes().into_iter().map(|p| p.id).collect();
    for preset in builtin_presets() {
        assert!(
            valid_palettes.contains(&preset.config.color.palette_id),
            "Built-in preset '{}' references unknown palette_id '{}'",
            preset.id,
            preset.config.color.palette_id
        );
        validate_pipeline_config(&preset.config).unwrap_or_else(|e| {
            panic!("Built-in preset '{}' failed validation: {e}", preset.id)
        });
    }

    // A14: Linear camera speed respects 0 (freeze) and 0..1 fractional speed proportionally
    let src = make_rich_cinema_source(120, 90);
    let mk_cam = |speed: f32| CameraConfig {
        enabled: true,
        zoom: 1.0,
        zoom_delta: 0.4,
        pan_x: 0.0,
        pan_y: 0.0,
        pan_delta_x: 0.2,
        pan_delta_y: 0.0,
        rotation: 0.0,
        handheld: 0.0,
        speed,
        seamless_loop: false,
    };
    let c0_f0 = chromoth_core::apply_camera_motion(&src, &mk_cam(0.0), 0, 24);
    let c0_f12 = chromoth_core::apply_camera_motion(&src, &mk_cam(0.0), 12, 24);
    assert_eq!(c0_f0.rgba, c0_f12.rgba, "Linear camera speed=0 must freeze across frames");

    let c25_f12 = chromoth_core::apply_camera_motion(&src, &mk_cam(0.25), 12, 24);
    let c100_f12 = chromoth_core::apply_camera_motion(&src, &mk_cam(1.0), 12, 24);
    assert!(mean_abs_diff(&c0_f0, &c25_f12) > 1.0, "Linear speed=0.25 must advance");
    assert!(
        mean_abs_diff(&c25_f12, &c100_f12) > 2.0,
        "Linear speed=0.25 and speed=1.0 must produce distinct sweep amounts"
    );

    // B-Shattered05: FilmStock Scope239 matte stays pure #000000 black even when layer mix < 1.0
    let mut mix_cfg = with_effect_config(EffectParams::FilmStock {
        stock: FilmStockLook::BleachBypass,
        halation: 0.2,
        grain: 0.2,
        gate_weave: 0.0,
        gate: FilmGateFormat::Scope239,
        shadow_tint: None,
        highlight_tint: None,
        split_balance: 0.0,
        lut_name: None,
        lut_cube: None,
    });
    mix_cfg.effect_stack[0].mix = 0.85;
    let sq_src = make_rich_cinema_source(128, 128);
    let sq_out = render_frame(&sq_src, &mix_cfg, None).unwrap().frame;
    let top_bar_idx = (4 * 128 + 64) * 4;
    assert_eq!(
        &sq_out.rgba[top_bar_idx..top_bar_idx + 3],
        &[0, 0, 0],
        "Scope239 letterbox bar must be pure black even when FilmStock mix < 1.0"
    );
    let _ = RenderMode::Dither;
}

#[test]
fn astra_r2_preset_import_tiltshift_alpha_kintsugi_held_motion_matte_edge_and_fifo() {
    use chromoth_core::{
        import_preset_bytes, read_regular_file_bounded, render_frame_with_context,
        validate_pipeline_config, HudBoxStyle, HudDetectMode, HudFillMode, HudProfile,
        VideoFrameContext,
    };

    // 1. Both Preset-envelope AND raw PipelineConfig imports reject malformed or oversized LUTs
    let bad_cfg = with_effect_config(EffectParams::FilmStock {
        stock: FilmStockLook::None,
        halation: 0.0,
        grain: 0.0,
        gate_weave: 0.0,
        gate: FilmGateFormat::None,
        shadow_tint: None,
        highlight_tint: None,
        split_balance: 0.0,
        lut_name: Some("bad.cube".into()),
        lut_cube: Some("LUT_3D_SIZE 2\n0 0 0\n".into()),
    });
    let raw_json = serde_json::to_vec(&bad_cfg).unwrap();
    assert!(
        import_preset_bytes("raw_bad.json", &raw_json).is_err(),
        "Raw PipelineConfig preset import must reject invalid embedded .cube LUT"
    );
    let env_json = serde_json::to_vec(&serde_json::json!({
        "id": "bad_env",
        "name": "Bad Envelope",
        "category": "Test",
        "description": "Invalid LUT",
        "config": bad_cfg,
        "builtin": false
    }))
    .unwrap();
    assert!(
        import_preset_bytes("env_bad.json", &env_json).is_err(),
        "Preset envelope import must reject invalid embedded .cube LUT"
    );

    // Oversized whitespace-only LUT must also be rejected before whitespace shortcut
    let ws_cfg = with_effect_config(EffectParams::FilmStock {
        stock: FilmStockLook::None,
        halation: 0.0,
        grain: 0.0,
        gate_weave: 0.0,
        gate: FilmGateFormat::None,
        shadow_tint: None,
        highlight_tint: None,
        split_balance: 0.0,
        lut_name: Some("huge_ws.cube".into()),
        lut_cube: Some(" ".repeat(chromoth_core::cinema_fx::MAX_LUT_CUBE_BYTES + 16)),
    });
    assert!(
        validate_pipeline_config(&ws_cfg).is_err(),
        "Oversized whitespace-only LUT string must be rejected by validate_pipeline_config"
    );

    // 2. Half-alpha constant white Tilt-Shift must stay constant white (zero dark gray band!)
    let (tw, th) = (96u32, 96u32);
    let mut half_alpha = ImageFrame::new(
        tw,
        th,
        [255u8, 255, 255, 128].repeat((tw * th) as usize),
    )
    .unwrap();
    chromoth_core::cinema_fx::apply_anamorphic_lens(
        &mut half_alpha,
        0.0,
        0.95,
        AnamorphicFlareTint::Natural,
        0.0,
        1.0, // full tilt-shift defocus outside focal band
        0.5,
        1.0,
        1.0,
    );
    for px in half_alpha.rgba.chunks_exact(4) {
        assert_eq!(px[3], 128, "Alpha must remain 128 on translucent tilt-shift");
        assert!(
            px[0] >= 253 && px[1] >= 253 && px[2] >= 253,
            "Constant 50%-alpha white darkened under tilt-shift: got {px:?}"
        );
    }

    // 3. Kintsugi seams facing away from light retain diffuse gold (never NaN/black)
    let mut flat_dark = ImageFrame::new(128, 128, [24u8, 24, 28, 255].repeat(128 * 128)).unwrap();
    chromoth_core::cinema_fx::apply_heat_fracture(
        &mut flat_dark,
        HeatFractureMode::KintsugiGold,
        0.85,
        1.0,
        0.0,
        42,
        0,
        24,
        1.0,
    );
    let gold_pixels = flat_dark
        .rgba
        .chunks_exact(4)
        .filter(|p| p[0] > 90 && p[1] > 60 && p[0] > p[2] + 30)
        .count();
    assert!(gold_pixels > 200, "Kintsugi must render crisp diffuse+specular gold seams");
    let zero_black_seam_artifacts = flat_dark
        .rgba
        .chunks_exact(4)
        .filter(|p| p[0] == 0 && p[1] == 0 && p[2] == 0)
        .count();
    assert_eq!(
        zero_black_seam_artifacts, 0,
        "Kintsugi away-from-light seams must never produce NaN-zero black pixels"
    );

    // 4. Held-last-frame motion detection: 2-frame clip [A, B] detects movement on 0->1, NONE on 1->2
    // Verify with BOTH camera disabled (default) AND static non-identity camera enabled!
    let make_box_frame = |bx: u32| -> ImageFrame {
        let mut d = vec![0u8; 96 * 96 * 4];
        for y in 24..72 {
            for x in bx..(bx + 24) {
                let i = ((y * 96 + x) * 4) as usize;
                d[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
        ImageFrame::new(96, 96, d).unwrap()
    };
    let clip = vec![make_box_frame(12), make_box_frame(56)];
    let ctx = VideoFrameContext {
        video_frames: &clip,
        prev_rendered: None,
        audio: None,
    };
    for cam_enabled in [false, true] {
        let mut m_cfg = PipelineConfig::default();
        m_cfg.algorithm.scale = 1;
        m_cfg.camera = CameraConfig {
            enabled: cam_enabled,
            zoom: 1.05,
            zoom_delta: 0.0,
            pan_x: 0.0,
            pan_y: 0.0,
            pan_delta_x: 0.0,
            pan_delta_y: 0.0,
            rotation: 0.0,
            handheld: 0.0,
            speed: 0.0,
            seamless_loop: false,
        };
        let plain_f1 = render_frame_with_context(&clip[1], &m_cfg, &[], 1, None, Some(&ctx))
            .unwrap()
            .frame;
        let plain_f2 = render_frame_with_context(&clip[1], &m_cfg, &[], 2, None, Some(&ctx))
            .unwrap()
            .frame;
        m_cfg.effect_stack = vec![EffectLayer {
            id: "mot".into(),
            enabled: true,
            mix: 1.0,
            params: EffectParams::BlobTrack {
                threshold: 0.25,
                min_area: 0.004,
                max_blobs: 6,
                show_boxes: true,
                show_labels: true,
                connect_lines: false,
                color: [255, 40, 40],
                opacity: 1.0,
                detect_mode: HudDetectMode::Motion,
                hud_profile: HudProfile::Tactical,
                box_style: HudBoxStyle::FullBox,
                fill_mode: HudFillMode::None,
                use_raw_source: true,
                target_color: [255, 0, 0],
                custom_labels: String::new(),
                geo_lat: 0.0,
                geo_lon: 0.0,
                accent_color: None,
            },
        }];
        let hud_f1 = render_frame_with_context(&clip[1], &m_cfg, &[], 1, None, Some(&ctx))
            .unwrap()
            .frame;
        let hud_f2 = render_frame_with_context(&clip[1], &m_cfg, &[], 2, None, Some(&ctx))
            .unwrap()
            .frame;
        assert_ne!(
            plain_f1.rgba, hud_f1.rgba,
            "Movement from frame 0 -> 1 must draw motion HUD (camera={cam_enabled})"
        );
        assert_eq!(
            plain_f2.rgba, hud_f2.rgba,
            "Held last frame (frame 1 -> 2, both showing B) must report ZERO motion (camera={cam_enabled})"
        );

        // One-frame video clip [A] at timeline frame 1 must also compare A vs A (ZERO motion)
        let one_clip = vec![make_box_frame(12)];
        let one_ctx = VideoFrameContext {
            video_frames: &one_clip,
            prev_rendered: None,
            audio: None,
        };
        let mut plain_cfg = m_cfg.clone();
        plain_cfg.effect_stack.clear();
        let one_plain = render_frame_with_context(&one_clip[0], &plain_cfg, &[], 1, None, Some(&one_ctx))
            .unwrap()
            .frame;
        let one_hud = render_frame_with_context(&one_clip[0], &m_cfg, &[], 1, None, Some(&one_ctx))
            .unwrap()
            .frame;
        assert_eq!(
            one_plain.rgba, one_hud.rgba,
            "One-frame video clip at timeline frame 1 must report ZERO motion (camera={cam_enabled})"
        );
    }

    // One-frame video clip [A] with animated camera pan at timeline frame 1 MUST detect camera-induced motion
    {
        let one_clip = vec![make_box_frame(12)];
        let one_ctx = VideoFrameContext {
            video_frames: &one_clip,
            prev_rendered: None,
            audio: None,
        };
        let mut pan_cfg = PipelineConfig::default();
        pan_cfg.algorithm.scale = 1;
        pan_cfg.color.palette_id = "graphite_5".into();
        pan_cfg.color.depth = 16;
        pan_cfg.camera = CameraConfig {
            enabled: true,
            zoom: 1.05,
            zoom_delta: 0.0,
            pan_x: 0.0,
            pan_y: 0.0,
            pan_delta_x: 0.45,
            pan_delta_y: 0.0,
            rotation: 0.0,
            handheld: 0.0,
            speed: 1.0,
            seamless_loop: false,
        };
        let pan_plain = render_frame_with_context(&one_clip[0], &pan_cfg, &[], 1, None, Some(&one_ctx))
            .unwrap()
            .frame;
        pan_cfg.effect_stack = vec![EffectLayer {
            id: "hud_motion_pan".into(),
            enabled: true,
            mix: 1.0,
            params: EffectParams::BlobTrack {
                threshold: 0.2,
                min_area: 0.002,
                max_blobs: 6,
                show_boxes: true,
                show_labels: true,
                connect_lines: false,
                color: [255, 40, 40],
                opacity: 1.0,
                detect_mode: HudDetectMode::Motion,
                hud_profile: HudProfile::Tactical,
                box_style: HudBoxStyle::FullBox,
                fill_mode: HudFillMode::None,
                use_raw_source: true,
                target_color: [255, 0, 0],
                custom_labels: String::new(),
                geo_lat: 0.0,
                geo_lon: 0.0,
                accent_color: None,
            },
        }];
        let pan_hud = render_frame_with_context(&one_clip[0], &pan_cfg, &[], 1, None, Some(&one_ctx))
            .unwrap()
            .frame;
        assert_ne!(
            pan_plain.rgba, pan_hud.rgba,
            "One-frame video clip with animated camera pan must detect camera-induced motion"
        );
    }

    // 4b. export_preset_bytes enforces the same 8 MiB serialized limit as import_preset_bytes
    let mut big_cube = String::from("LUT_3D_SIZE 48\n");
    for _ in 0..(48 * 48 * 48) {
        big_cube.push_str("0.500000 0.500000 0.500000\n");
    }
    assert!(big_cube.len() < chromoth_core::cinema_fx::MAX_LUT_CUBE_BYTES);
    let mut huge_cfg = PipelineConfig::default();
    for i in 0..3 {
        huge_cfg.effect_stack.push(EffectLayer {
            id: format!("fs_{i}"),
            enabled: true,
            mix: 1.0,
            params: EffectParams::FilmStock {
                stock: FilmStockLook::None,
                halation: 0.0,
                grain: 0.0,
                gate_weave: 0.0,
                gate: FilmGateFormat::None,
                shadow_tint: None,
                highlight_tint: None,
                split_balance: 0.0,
                lut_name: Some(format!("lut_{i}.cube")),
                lut_cube: Some(big_cube.clone()),
            },
        });
    }
    let huge_preset = chromoth_core::Preset {
        id: "huge_export".into(),
        name: "Huge Export".into(),
        category: "Test".into(),
        description: "Exceeds 8 MiB".into(),
        config: huge_cfg,
        builtin: false,
    };
    assert!(
        chromoth_core::export_preset_bytes(&huge_preset).is_err(),
        "export_preset_bytes must reject presets exceeding MAX_PRESET_FILE_BYTES (8 MiB)"
    );

    // 5. FilmStock feathered matte-edge profile is identical at mix=0.85 and mix=1.0 (gate applied ONCE)
    let flat_mid = ImageFrame::new(160, 160, [180u8, 180, 180, 255].repeat(160 * 160)).unwrap();
    let mk_gate_cfg = |mix: f32| {
        let mut c = PipelineConfig::default();
        c.algorithm.scale = 1;
        c.color.palette_id = "graphite_5".into();
        c.color.depth = 16;
        c.effect_stack = vec![EffectLayer {
            id: "gate_only".into(),
            enabled: true,
            mix,
            params: EffectParams::FilmStock {
                stock: FilmStockLook::None,
                halation: 0.0,
                grain: 0.0,
                gate_weave: 0.0,
                gate: FilmGateFormat::Scope239,
                shadow_tint: None,
                highlight_tint: None,
                split_balance: 0.0,
                lut_name: None,
                lut_cube: None,
            },
        }];
        c
    };
    let gate_85 = render_frame(&flat_mid, &mk_gate_cfg(0.85), None).unwrap().frame;
    let gate_100 = render_frame(&flat_mid, &mk_gate_cfg(1.0), None).unwrap().frame;
    assert_eq!(
        gate_85.rgba, gate_100.rgba,
        "Neutral FilmStock Scope239 matte-edge profile must be identical at mix=0.85 and mix=1.0"
    );

    // 6. Non-blocking FIFO rejection on Unix
    #[cfg(unix)]
    {
        let fifo = std::env::temp_dir().join(format!("chromoth_test_fifo_{}", std::process::id()));
        let _ = std::fs::remove_file(&fifo);
        let st = std::process::Command::new("mkfifo").arg(&fifo).status();
        if st.is_ok_and(|s| s.success()) {
            let res = read_regular_file_bounded(&fifo, 1024);
            let _ = std::fs::remove_file(&fifo);
            assert!(res.is_err(), "FIFO must be rejected immediately without blocking");
        }
    }
}
