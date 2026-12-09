use chromoth_core::{
    apply_modulators_to_config, build_effect_layer, builtin_presets,
    config_needs_sequential_frames, engine_schema_json, evaluate_modulator, generate_sample_image,
    render_frame, render_frame_at_time, render_frame_with_context, AnimatableParam, AudioBand,
    AudioFrameEnvelope, CompositorBlend, EffectLayer, EffectModParam, EffectParams, ImageFrame,
    LfoSync, LfoWaveform, Modulator, ModulatorSource, ModulatorTarget, PipelineConfig,
    PixelSortAxis, PixelSortKey, SlitScanMode, ThermalPalette, VideoFrameContext,
};

#[test]
fn lfo_modulators_loop_seamlessly_and_drive_params_and_fx_layers() {
    for wf in [
        LfoWaveform::Sine,
        LfoWaveform::Triangle,
        LfoWaveform::Saw,
        LfoWaveform::Square,
        LfoWaveform::RandomStep,
        LfoWaveform::Perlin,
    ] {
        let m = Modulator {
            id: format!("lfo_{wf:?}"),
            enabled: true,
            source: ModulatorSource::Lfo {
                waveform: wf,
                sync: LfoSync::LoopCycles,
                rate: 2.0,
                bpm: 120.0,
                phase: 0.0,
            },
            target: ModulatorTarget::Param {
                param: AnimatableParam::Contrast,
            },
            depth: 0.5,
            bias: 0.0,
        };
        let v0 = evaluate_modulator(&m, 0, 24.0, 48, None);
        let v48 = evaluate_modulator(&m, 48, 24.0, 48, None);
        assert!(
            (v0 - v48).abs() < 1e-4,
            "LFO {wf:?} should loop seamlessly at frame 0 vs 48: {v0} vs {v48}"
        );
    }

    // Patch LFO into Effect layer 0 (Thermal shift) + Audio band into Brightness
    let mut cfg = PipelineConfig::default();
    cfg.effect_stack = vec![EffectLayer {
        id: "fx_th".into(),
        enabled: true,
                        mix: 1.0,
        params: EffectParams::Thermal {
            palette: ThermalPalette::FlirIron,
            shift: 0.0,
            contrast: 1.0,
            contours: 0.3,
            mix: 1.0,
            preserve_black: true,
        },
    }];
    cfg.timeline.modulators = vec![
        Modulator {
            id: "m_fx".into(),
            enabled: true,
            source: ModulatorSource::Lfo {
                waveform: LfoWaveform::Sine,
                sync: LfoSync::LoopCycles,
                rate: 1.0,
                bpm: 120.0,
                phase: 0.0,
            },
            target: ModulatorTarget::EffectParam {
                layer_index: 0,
                param: EffectModParam::Primary,
            },
            depth: 0.6,
            bias: 0.0,
        },
        Modulator {
            id: "m_audio".into(),
            enabled: true,
            source: ModulatorSource::Audio {
                band: AudioBand::Bass,
                gain: 1.0,
                smooth: 0.0,
            },
            target: ModulatorTarget::Param {
                param: AnimatableParam::Brightness,
            },
            depth: 0.5,
            bias: 0.0,
        },
    ];

    let audio = vec![
        AudioFrameEnvelope { bass: 0.0, mid: 0.0, treble: 0.0, rms: 0.0 },
        AudioFrameEnvelope { bass: 0.9, mid: 0.4, treble: 0.2, rms: 0.6 },
    ];
    let mut c12 = cfg.clone();
    apply_modulators_to_config(&mut c12, 12, Some(&audio));
    assert!(c12.pre_adjust.brightness > 0.2, "Audio bass should boost brightness");
    match c12.effect_stack[0].params {
        EffectParams::Thermal { shift, .. } => {
            assert!(shift > 0.3, "Sine LFO at quarter-cycle should drive thermal shift > 0.3, got {shift}");
        }
        _ => panic!("Expected Thermal effect"),
    }
}

#[test]
fn pixel_sort_runs_all_axes_and_preserves_black_voids() {
    let sample = generate_sample_image(96, 72);
    let black = ImageFrame::new(48, 48, vec![0, 0, 0, 255].repeat(48 * 48)).unwrap();

    for axis in [
        PixelSortAxis::Horizontal,
        PixelSortAxis::Vertical,
        PixelSortAxis::Diagonal,
        PixelSortAxis::Radial,
    ] {
        let mut cfg = PipelineConfig::default();
        cfg.color.palette_id = "pure_bw".into();
        cfg.effect_stack = vec![EffectLayer {
            id: "fx_ps".into(),
            enabled: true,
                        mix: 1.0,
            params: EffectParams::PixelSort {
                axis,
                sort_by: PixelSortKey::Luminance,
                low_threshold: 0.15,
                high_threshold: 0.9,
                reverse: false,
                span_break: 0.15,
                drift_speed: 1.0,
                mix: 1.0,
            },
        }];
        let out = render_frame_at_time(&sample, &cfg, &[], 4, None).unwrap();
        assert_eq!(out.frame.width, 96);
        assert_eq!(out.frame.height, 72);

        let out_b = render_frame(&black, &cfg, None).unwrap();
        assert!(out_b
            .frame
            .rgba
            .chunks_exact(4)
            .all(|px| px[0] == 0 && px[1] == 0 && px[2] == 0));
    }
}

#[test]
fn multi_frame_slit_scan_datamosh_and_feedback_loop_work_with_video_context() {
    // Synthesize 4 distinct video frames with a moving bright square
    let frames: Vec<ImageFrame> = (0..4)
        .map(|fi| {
            let mut rgba = vec![0u8; 64 * 64 * 4];
            for y in 0..64 {
                for x in 0..64 {
                    let idx = (y * 64 + x) * 4;
                    let sx = 10 + fi * 10;
                    if x >= sx && x < sx + 18 && y >= 20 && y < 44 {
                        rgba[idx] = 240;
                        rgba[idx + 1] = 180;
                        rgba[idx + 2] = 60;
                    }
                    rgba[idx + 3] = 255;
                }
            }
            ImageFrame::new(64, 64, rgba).unwrap()
        })
        .collect();

    // 1. SlitScan pulls from multiple frames in video_ctx
    let mut ss_cfg = PipelineConfig::default();
    ss_cfg.effect_stack = vec![EffectLayer {
        id: "fx_ss".into(),
        enabled: true,
                        mix: 1.0,
        params: EffectParams::SlitScan {
            mode: SlitScanMode::LinearX,
            time_depth: 1.0,
            frequency: 1.0,
            speed: 0.0,
            mix: 1.0,
        },
    }];
    let vctx = VideoFrameContext {
        video_frames: &frames,
        prev_rendered: None,
        audio: None,
    };
    let ss_out = render_frame_with_context(&frames[3], &ss_cfg, &[], 3, None, Some(&vctx)).unwrap();
    assert_eq!(ss_out.frame.rgba.len(), 64 * 64 * 4);

    // 2. Datamosh + FeedbackLoop trigger sequential rendering flag and use prev_rendered
    let mut dm_cfg = PipelineConfig::default();
    dm_cfg.effect_stack = vec![build_effect_layer("datamosh", "fx_dm".into(), None).unwrap()];
    assert!(config_needs_sequential_frames(&dm_cfg));
    let dm0 = render_frame_with_context(&frames[0], &dm_cfg, &[], 0, None, Some(&vctx)).unwrap();
    let vctx1 = VideoFrameContext {
        video_frames: &frames,
        prev_rendered: Some(&dm0.frame),
        audio: None,
    };
    let dm1 = render_frame_with_context(&frames[1], &dm_cfg, &[], 1, None, Some(&vctx1)).unwrap();
    assert_ne!(dm0.frame.rgba, dm1.frame.rgba);

    // 3. FeedbackLoop blends previous frame with zoom/rotation/hue drift
    let mut fb_cfg = PipelineConfig::default();
    fb_cfg.effect_stack = vec![EffectLayer {
        id: "fx_fb".into(),
        enabled: true,
                        mix: 1.0,
        params: EffectParams::FeedbackLoop {
            decay: 0.8,
            zoom: 0.04,
            rotation: 4.0,
            hue_drift: 0.3,
            blend: CompositorBlend::Screen,
        },
    }];
    assert!(config_needs_sequential_frames(&fb_cfg));
    let fb0 = render_frame_with_context(&frames[0], &fb_cfg, &[], 0, None, None).unwrap();
    let fb_ctx = VideoFrameContext {
        video_frames: &frames,
        prev_rendered: Some(&fb0.frame),
        audio: None,
    };
    let fb1 = render_frame_with_context(&frames[1], &fb_cfg, &[], 1, None, Some(&fb_ctx)).unwrap();
    assert_ne!(fb0.frame.rgba, fb1.frame.rgba);
}

#[test]
fn phase5_presets_and_schema_are_valid() {
    let schema = engine_schema_json();
    let kinds = schema["effectKinds"].as_array().unwrap();
    for k in ["pixel_sort", "slit_scan", "datamosh", "feedback_loop"] {
        assert!(kinds.iter().any(|v| v == k), "Missing effect kind {k}");
    }
    assert_eq!(schema["lfoWaveforms"].as_array().unwrap().len(), 6);
    assert_eq!(schema["audioBands"].as_array().unwrap().len(), 4);

    let sample = generate_sample_image(128, 96);
    let presets = builtin_presets();
    for id in [
        "builtin_masked_pixel_sort",
        "builtin_lfo_breathing_thermal",
        "builtin_optical_feedback_tunnel",
    ] {
        let p = presets
            .iter()
            .find(|p| p.id == id)
            .unwrap_or_else(|| panic!("Missing preset {id}"));
        let out = render_frame_at_time(&sample, &p.config, &[], 8, None).expect("preset render");
        assert_eq!(out.frame.width, 128);
        assert_eq!(out.frame.height, 96);
    }
}

#[test]
fn fx_layer_mix_crossfade_and_compositor_opacity_keyframes_work() {
    use chromoth_core::{Easing, Keyframe, KeyframeTrack};

    let sample = generate_sample_image(64, 48);

    // Dry baseline (no FX)
    let dry_cfg = PipelineConfig::default();
    let dry = render_frame_at_time(&sample, &dry_cfg, &[], 0, None).unwrap();

    // Two distinct FX layers crossfading via AnimatableParam::FxMix + target_fx_id
    let mut cf_cfg = PipelineConfig::default();
    cf_cfg.timeline.total_frames = 48;
    cf_cfg.timeline.trim_end = 47;
    cf_cfg.effect_stack = vec![
        EffectLayer {
            id: "fx_a".into(),
            enabled: true,
            mix: 1.0,
            params: EffectParams::Thermal {
                palette: chromoth_core::ThermalPalette::FlirIron,
                shift: 0.0,
                contrast: 1.2,
                contours: 0.4,
                mix: 1.0,
                preserve_black: true,
            },
        },
        EffectLayer {
            id: "fx_b".into(),
            enabled: true,
            mix: 0.0,
            params: EffectParams::Tint {
                color: [40, 220, 255],
                opacity: 0.85,
                blend: chromoth_core::TintBlendMode::Colorize,
            },
        },
    ];
    cf_cfg.timeline.tracks = vec![
        KeyframeTrack {
            param: AnimatableParam::FxMix,
            target_fx_id: Some("fx_a".into()),
            keyframes: vec![
                Keyframe { frame: 0, value: 0.0, easing: Easing::Linear },
                Keyframe { frame: 24, value: 1.0, easing: Easing::Linear },
                Keyframe { frame: 47, value: 0.0, easing: Easing::Linear },
            ],
        },
        KeyframeTrack {
            param: AnimatableParam::FxMix,
            target_fx_id: Some("fx_b".into()),
            keyframes: vec![
                Keyframe { frame: 0, value: 0.0, easing: Easing::Linear },
                Keyframe { frame: 24, value: 0.0, easing: Easing::Linear },
                Keyframe { frame: 47, value: 1.0, easing: Easing::Linear },
            ],
        },
        KeyframeTrack {
            param: AnimatableParam::CompositorOpacity,
            target_fx_id: None,
            keyframes: vec![
                Keyframe { frame: 0, value: 1.0, easing: Easing::Linear },
                Keyframe { frame: 47, value: 0.5, easing: Easing::Linear },
            ],
        },
    ];

    // At F0, both FX mixes are 0.0 and compositor opacity is 1.0 => exact dry match
    let f0 = render_frame_at_time(&sample, &cf_cfg, &[], 0, None).unwrap();
    assert_eq!(f0.frame.rgba, dry.frame.rgba, "0% FX mix must be dry identity");

    // At F24, FX A is 100%, FX B is 0% => visibly thermal
    let f24 = render_frame_at_time(&sample, &cf_cfg, &[], 24, None).unwrap();
    assert_ne!(f24.frame.rgba, dry.frame.rgba);

    // At F47, FX A is 0%, FX B is 100%, compositor opacity is 0.5 => distinct from both F0 and F24
    let f47 = render_frame_at_time(&sample, &cf_cfg, &[], 47, None).unwrap();
    assert_ne!(f47.frame.rgba, f24.frame.rgba);
    assert_ne!(f47.frame.rgba, f0.frame.rgba);

    // Also verify LFO targeting EffectModParam::Mix modulates layer.mix
    let mut mod_cfg = PipelineConfig::default();
    mod_cfg.effect_stack = vec![EffectLayer {
        id: "fx_m".into(),
        enabled: true,
        mix: 0.5,
        params: EffectParams::Tint {
            color: [255, 80, 120],
            opacity: 0.9,
            blend: chromoth_core::TintBlendMode::Colorize,
        },
    }];
    mod_cfg.timeline.modulators = vec![Modulator {
        id: "m_mix".into(),
        enabled: true,
        source: ModulatorSource::Lfo {
            waveform: LfoWaveform::Sine,
            sync: LfoSync::LoopCycles,
            rate: 1.0,
            bpm: 120.0,
            phase: 0.0,
        },
        target: ModulatorTarget::EffectParam {
            layer_index: 0,
            param: EffectModParam::Mix,
        },
        depth: 0.5,
        bias: 0.0,
    }];
    let m0 = render_frame_at_time(&sample, &mod_cfg, &[], 0, None).unwrap();
    let m12 = render_frame_at_time(&sample, &mod_cfg, &[], 12, None).unwrap();
    assert_ne!(m0.frame.rgba, m12.frame.rgba);
}

#[test]
fn review_regression_ntsc_short_frame_crt_blue_null_params_and_svg_escaping() {
    use chromoth_core::{
        build_effect_layer, export_riso_plates_to_svg, AlgorithmId,
    };

    // 1. NTSC/VHS must not panic on short frames (h = 2..7)
    let strip = ImageFrame::new(32, 5, vec![180u8; 32 * 5 * 4]).unwrap();
    let mut ntsc_cfg = PipelineConfig::default();
    ntsc_cfg.effect_stack = vec![EffectLayer {
        id: "ntsc".into(),
        enabled: true,
        mix: 1.0,
        params: EffectParams::NtscVhs {
            chroma_bleed: 0.5,
            luma_ring: 0.3,
            dot_crawl: 0.3,
            tape_jitter: 0.3,
            head_switch: 0.5,
            snow: 0.1,
            crt_curve: 0.2,
            step_frames: 1,
            carrier_comets: 0.0,
        },
    }];
    let out = render_frame_at_time(&strip, &ntsc_cfg, &[], 0, None).unwrap();
    assert_eq!(out.frame.height, 5);

    // 2. CRT shadow mask at cell_size=2 must preserve blue channel (not drop triad 2)
    let blue_img = ImageFrame::new(
        18,
        12,
        [20u8, 20, 240, 255].repeat(18 * 12),
    )
    .unwrap();
    let mut crt_cfg = PipelineConfig::default();
    crt_cfg.algorithm.id = AlgorithmId::CrtShadowMask;
    crt_cfg.algorithm.cell_size = 2.0;
    crt_cfg.algorithm.scale = 1;
    let crt_out = render_frame_at_time(&blue_img, &crt_cfg, &[], 0, None).unwrap();
    let max_blue = crt_out.frame.rgba.chunks_exact(4).map(|p| p[2]).max().unwrap_or(0);
    assert!(
        max_blue > 180,
        "CRT shadow mask at cell=2 must boost blue triad (got max blue {max_blue})"
    );

    // 3. build_effect_layer with Some(Value::Null) must succeed with defaults
    let layer = build_effect_layer("blur", "fx_null".into(), Some(&serde_json::Value::Null))
        .expect("null params should fall back to defaults");
    assert_eq!(layer.mix, 1.0);

    // 4. Riso SVG export must XML-escape drum names containing quotes/angle brackets
    let mut riso_cfg = PipelineConfig::default();
    riso_cfg.mode = chromoth_core::RenderMode::Risograph;
    riso_cfg.riso.sync_palette = false;
    riso_cfg.riso.drums[0].name = r#"Ink "A" & <B>"#.into();
    let sample = generate_sample_image(64, 48);
    let svg = export_riso_plates_to_svg(&sample, &riso_cfg, false, 2).expect("riso svg");
    assert!(svg.svg.contains("Ink &quot;A&quot; &amp; &lt;B&gt;"));
    assert!(!svg.svg.contains(r#"data-ink="Ink "A""#));
}
