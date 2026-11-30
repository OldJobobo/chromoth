use chromoth_core::{
    apply_config_patch, build_effect_layer, engine_schema_json, AlgorithmId, EffectParams,
    PipelineConfig, RenderMode,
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
    assert_eq!(schema["effectKinds"].as_array().unwrap().len(), 38);
    assert_eq!(schema["generatorKinds"].as_array().unwrap().len(), 6);
    assert_eq!(schema["builtinPalettes"].as_array().unwrap().len(), 24);
    assert_eq!(schema["filmStockLooks"].as_array().unwrap().len(), 7);
    assert_eq!(schema["filmGateFormats"].as_array().unwrap().len(), 6);
    assert_eq!(schema["anamorphicFlareTints"].as_array().unwrap().len(), 3);
    assert_eq!(schema["noirAtmosphereModes"].as_array().unwrap().len(), 5);
    assert_eq!(schema["heatFractureModes"].as_array().unwrap().len(), 3);
    assert_eq!(schema["displayOpticsModes"].as_array().unwrap().len(), 5);
}
