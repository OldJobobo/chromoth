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
            diff > 1.5 && max_diff > 20,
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
