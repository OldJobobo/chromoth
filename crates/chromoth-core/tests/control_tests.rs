use chromoth_core::{
    apply_config_patch, build_effect_layer, engine_schema_json, validate_pipeline_config,
    AlgorithmId, AnalogSynthMode, CmykScreenMode, DarkroomProcess, EffectLayer, EffectParams, LichtenbergLayout, LichtenbergStyle,
    EngineTrackSource, LenticularMode, MotionBlurMode, MosaicStyle, PipelineConfig,
    PlotterAlgorithm, RenderMode, ScanAxis, ScanColorMode, SignalFaultMode,
};
use serde_json::json;

#[test]
fn config_merge_patch_updates_nested_fields_preserving_others() {
    let base = PipelineConfig::default();
    let patch = json!({
        "mode": "ascii",
        "preAdjust": { "contrast": 0.42 },
        "algorithm": { "id": "cmyk_halftone", "scale": 4 },
        "ascii": { "cellSize": 12, "neoGlow": { "enabled": true } }
    });

    let updated = apply_config_patch(&base, &patch).unwrap();
    assert_eq!(updated.mode, RenderMode::Ascii);
    assert!((updated.pre_adjust.contrast - 0.42).abs() < 1e-5);
    assert_eq!(updated.pre_adjust.gamma, base.pre_adjust.gamma);
    assert_eq!(updated.algorithm.id, AlgorithmId::CmykHalftone);
    assert_eq!(updated.algorithm.scale, 4);
    assert_eq!(updated.ascii.cell_size, 12);
    assert!(updated.ascii.neo_glow.enabled);
}

#[test]
fn build_effect_layer_merges_overrides_and_rejects_unknown_kind() {
    let layer = build_effect_layer(
        "epsilon_glow",
        "fx_1".into(),
        Some(&json!({ "threshold": 0.85, "radius": 32.0 })),
    )
    .unwrap();
    match layer.params {
        EffectParams::EpsilonGlow {
            threshold,
            radius,
            intensity,
            ..
        } => {
            assert!((threshold - 0.85).abs() < 1e-5);
            assert!((radius - 32.0).abs() < 1e-5);
            assert!((intensity - 1.35).abs() < 1e-5);
        }
        other => panic!("Unexpected effect variant: {other:?}"),
    }

    assert!(build_effect_layer("not_an_effect", "fx_2".into(), None).is_err());
}

#[test]
fn schema_exposes_full_agent_capabilities() {
    let schema = engine_schema_json();
    assert_eq!(schema["algorithms"].as_array().unwrap().len(), 67);
    assert_eq!(schema["asciiCharsets"].as_array().unwrap().len(), 48);
    assert_eq!(schema["temporalPatterns"].as_array().unwrap().len(), 9);
    assert_eq!(schema["effectKinds"].as_array().unwrap().len(), 56);
    assert_eq!(schema["generatorKinds"].as_array().unwrap().len(), 7);
    assert_eq!(schema["builtinPalettes"].as_array().unwrap().len(), 24);
    assert_eq!(schema["filmStockLooks"].as_array().unwrap().len(), 7);
    assert_eq!(schema["filmGateFormats"].as_array().unwrap().len(), 6);
    assert_eq!(schema["anamorphicFlareTints"].as_array().unwrap().len(), 3);
    assert_eq!(schema["noirAtmosphereModes"].as_array().unwrap().len(), 5);
    assert_eq!(schema["heatFractureModes"].as_array().unwrap().len(), 3);
    assert_eq!(schema["displayOpticsModes"].as_array().unwrap().len(), 5);
    assert_eq!(schema["renderModes"].as_array().unwrap().len(), 9);
    assert_eq!(schema["plotterAlgorithms"].as_array().unwrap().len(), 5);
    assert_eq!(schema["builtinPresets"].as_array().unwrap().len(), 55);
}

#[test]
fn v040_schema_enums_and_effect_kinds_roundtrip_serde() {
    let schema = engine_schema_json();

    fn assert_enum_list<T: serde::de::DeserializeOwned + serde::Serialize>(
        schema: &serde_json::Value,
        key: &str,
    ) {
        let arr = schema[key]
            .as_array()
            .unwrap_or_else(|| panic!("missing schema array '{key}'"));
        assert!(!arr.is_empty(), "empty schema array '{key}'");
        for item in arr {
            let parsed: T = serde_json::from_value(item.clone())
                .unwrap_or_else(|e| panic!("schema '{key}' entry {item} failed deserialize: {e}"));
            let roundtrip = serde_json::to_value(&parsed).unwrap();
            assert_eq!(&roundtrip, item, "schema '{key}' entry roundtrip mismatch");
        }
    }

    assert_enum_list::<RenderMode>(&schema, "renderModes");
    assert_enum_list::<PlotterAlgorithm>(&schema, "plotterAlgorithms");
    assert_enum_list::<LenticularMode>(&schema, "lenticularModes");
    assert_enum_list::<AnalogSynthMode>(&schema, "analogSynthModes");
    assert_enum_list::<CmykScreenMode>(&schema, "cmykScreenModes");
    assert_enum_list::<MosaicStyle>(&schema, "mosaicStyles");
    assert_enum_list::<EngineTrackSource>(&schema, "engineTrackSources");
    assert_enum_list::<ScanAxis>(&schema, "scanAxes");
    assert_enum_list::<ScanColorMode>(&schema, "scanColorModes");
    assert_enum_list::<SignalFaultMode>(&schema, "signalFaultModes");

    for kind in schema["effectKinds"].as_array().unwrap() {
        let kind_str = kind.as_str().unwrap();
        build_effect_layer(kind_str, format!("test_{kind_str}"), None)
            .unwrap_or_else(|e| panic!("effectKinds entry '{kind_str}' failed to build: {e}"));
    }

    let svg_mode: chromoth_core::SvgExportMode =
        serde_json::from_value(json!({ "mode": "mosaic_polygons" })).unwrap();
    assert_eq!(svg_mode, chromoth_core::SvgExportMode::MosaicPolygons);

    let batch_fmt: chromoth_core::BatchOutputFormat =
        serde_json::from_value(json!({ "format": "svg_mosaic" })).unwrap();
    assert_eq!(batch_fmt, chromoth_core::BatchOutputFormat::SvgMosaic);
    assert_eq!(schema["darkroomProcesses"].as_array().unwrap().len(), 5);
    assert_eq!(schema["motionBlurModes"].as_array().unwrap().len(), 3);
    assert_eq!(schema["lichtenbergStyles"].as_array().unwrap().len(), 3);
    assert_eq!(schema["lichtenbergLayouts"].as_array().unwrap().len(), 3);

    let effect_kinds: Vec<&str> = schema["effectKinds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    for expected in [
        "darkroom_print",
        "vignette",
        "lens_distortion",
        "motion_blur",
        "selective_color",
    ] {
        assert!(
            effect_kinds.contains(&expected),
            "Missing '{expected}' in schema effectKinds"
        );
    }
    assert!(
        effect_kinds.contains(&"oil_slick"),
        "Missing 'oil_slick' in schema effectKinds"
    );
    assert!(
        effect_kinds.contains(&"lichtenberg"),
        "Missing 'lichtenberg' in schema effectKinds"
    );

    let gen_kinds: Vec<&str> = schema["generatorKinds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert!(
        gen_kinds.contains(&"lichtenberg"),
        "Schema generatorKinds missing 'lichtenberg'"
    );
}

#[test]
fn darkroom_and_optical_fx_nan_validation() {
    let nan_effects = [
        EffectParams::DarkroomPrint {
            process: DarkroomProcess::Cyanotype,
            exposure: f32::NAN,
            contrast: 0.2,
            chemistry: 0.5,
            paper_tooth: 0.4,
            warmth: 0.0,
            seed: 1,
        },
        EffectParams::Vignette {
            amount: f32::NAN,
            midpoint: 0.5,
            roundness: 0.3,
            feather: 0.4,
            color: None,
        },
        EffectParams::LensDistortion {
            strength: f32::NAN,
            fisheye: 0.2,
            zoom: 1.0,
            chromatic: 0.2,
        },
        EffectParams::MotionBlur {
            mode: MotionBlurMode::Linear,
            amount: f32::NAN,
            angle: 0.0,
            center_x: 0.5,
            center_y: 0.5,
            samples: 8,
        },
        EffectParams::SelectiveColor {
            target_color: [230, 35, 40],
            tolerance: f32::NAN,
            softness: 0.15,
            desaturate_bg: 1.0,
            boost_target: 0.0,
            invert: false,
        },
    ];

    for (idx, bad_fx) in nan_effects.into_iter().enumerate() {
        let mut cfg = PipelineConfig::default();
        cfg.effect_stack = vec![EffectLayer {
            id: format!("nan_fx_{idx}"),
            enabled: true,
            mix: 1.0,
            params: bad_fx,
        }];
        assert!(
            validate_pipeline_config(&cfg).is_err(),
            "validate_pipeline_config should reject f32::NAN in new effect case {idx}"
        );
    }
}

#[test]
fn oil_slick_nan_validation() {
    let mut cfg = PipelineConfig::default();
    cfg.effect_stack = vec![EffectLayer {
        id: "nan_fx_oil_slick".into(),
        enabled: true,
        mix: 1.0,
        params: EffectParams::OilSlick {
            thickness: f32::NAN,
            swirl: 0.6,
            scale: 1.0,
            iridescence: 0.8,
            edge_flow: 0.5,
            wet_contrast: 0.4,
            speed: 1.0,
            seed: 42,
        },
    }];
    assert!(
        validate_pipeline_config(&cfg).is_err(),
        "validate_pipeline_config should reject f32::NAN in EffectParams::OilSlick"
    );
}

#[test]
fn lichtenberg_nan_validation() {
    let mut cfg = PipelineConfig::default();
    cfg.effect_stack = vec![EffectLayer {
        id: "nan_lichtenberg".into(),
        enabled: true,
        mix: 1.0,
        params: EffectParams::Lichtenberg {
            style: LichtenbergStyle::PlasmaArc,
            layout: LichtenbergLayout::Radial,
            branching: 0.65,
            thickness: f32::NAN,
            growth: 1.0,
            image_guide: 0.5,
            glow: 0.8,
            speed: 1.0,
            color: None,
            seed: 42,
        },
    }];
    assert!(
        validate_pipeline_config(&cfg).is_err(),
        "validate_pipeline_config should reject f32::NAN in EffectParams::Lichtenberg"
    );
}
