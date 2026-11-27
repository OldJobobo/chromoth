use chromoth_core::{
    blend_frames_rgba, clear_fx_timeline_targets, effective_loop_blend, evaluate_config_at_frame,
    generate_sample_image, ping_pong_sequence, remap_timeline_on_fx_move,
    remap_timeline_on_fx_remove, render_frame_at_time, sample_track, seamless_blend_weight,
    snap_config_to_seamless_loop, AnimatableParam, Easing, EffectLayer, EffectModParam,
    EffectParams, ImageFrame, Keyframe, KeyframeTrack, LfoSync, LfoWaveform, Modulator,
    ModulatorSource, ModulatorTarget, PipelineConfig, TemporalPattern,
};

#[test]
fn all_nine_temporal_patterns_animate_across_frames() {
    let sample = generate_sample_image(96, 64);
    let patterns = [
        TemporalPattern::BlueNoiseShift,
        TemporalPattern::BayerPhaseOffset,
        TemporalPattern::CrtScanlineRoll,
        TemporalPattern::InterlacedFlicker,
        TemporalPattern::AnalogFilmGrain,
        TemporalPattern::SimplexDrift,
        TemporalPattern::WaveInterference,
        TemporalPattern::CheckerStrobe,
        TemporalPattern::SeededJitter,
    ];

    for pat in patterns {
        let mut cfg = PipelineConfig::default();
        cfg.temporal.enabled = true;
        cfg.temporal.pattern = pat;
        cfg.temporal.amount = 0.55;
        cfg.temporal.speed = 1.0;

        let f0 = render_frame_at_time(&sample, &cfg, &[], 0, None).unwrap();
        let f5 = render_frame_at_time(&sample, &cfg, &[], 5, None).unwrap();
        assert_ne!(
            f0.frame.rgba, f5.frame.rgba,
            "Temporal pattern {:?} did not animate between frame 0 and frame 5",
            pat
        );
    }
}

#[test]
fn keyframe_tracks_interpolate_dither_in_out_cleanly() {
    let mut cfg = PipelineConfig::default();
    cfg.timeline.tracks = vec![
        KeyframeTrack {
            param: AnimatableParam::Brightness,
        target_fx_id: None,
            keyframes: vec![
                Keyframe { frame: 0, value: -0.8, easing: Easing::Linear },
                Keyframe { frame: 20, value: 0.0, easing: Easing::Linear },
            ],
        },
        KeyframeTrack {
            param: AnimatableParam::Depth,
        target_fx_id: None,
            keyframes: vec![
                Keyframe { frame: 0, value: 2.0, easing: Easing::Linear },
                Keyframe { frame: 20, value: 8.0, easing: Easing::Linear },
            ],
        },
    ];

    let start = evaluate_config_at_frame(&cfg, 0);
    let mid = evaluate_config_at_frame(&cfg, 10);
    let end = evaluate_config_at_frame(&cfg, 20);

    assert!((start.pre_adjust.brightness - (-0.8)).abs() < 1e-4);
    assert!((mid.pre_adjust.brightness - (-0.4)).abs() < 1e-4);
    assert!((end.pre_adjust.brightness - 0.0).abs() < 1e-4);
    assert_eq!(start.color.depth, 2);
    assert_eq!(mid.color.depth, 5);
    assert_eq!(end.color.depth, 8);
}

#[test]
fn step_interior_boundary_and_smoothstep_ease_match_frontend() {
    let step_kfs = vec![
        Keyframe { frame: 0, value: 0.0, easing: Easing::Step },
        Keyframe { frame: 10, value: 1.0, easing: Easing::Step },
        Keyframe { frame: 20, value: 0.25, easing: Easing::Step },
    ];
    assert_eq!(sample_track(&step_kfs, 0), Some(0.0));
    assert_eq!(sample_track(&step_kfs, 9), Some(0.0));
    // Exact interior keyframe MUST resolve to its own value (1.0), not hold previous segment's 0.0
    assert_eq!(sample_track(&step_kfs, 10), Some(1.0));
    assert_eq!(sample_track(&step_kfs, 19), Some(1.0));
    assert_eq!(sample_track(&step_kfs, 20), Some(0.25));

    let ease_kfs = vec![
        Keyframe { frame: 0, value: 0.0, easing: Easing::EaseInOut },
        Keyframe { frame: 20, value: 1.0, easing: Easing::Linear },
    ];
    // Smoothstep at t = 0.25: 0.25^2 * (3 - 0.5) = 0.15625
    let q = sample_track(&ease_kfs, 5).unwrap();
    assert!((q - 0.15625).abs() < 1e-5, "expected 0.15625, got {q}");
}

#[test]
fn fx_modulator_and_track_remapping_keeps_targets_aligned() {
    let mut cfg = PipelineConfig::default();
    let mk_mod = |id: &str, li: usize| Modulator {
        id: id.into(),
        enabled: true,
        source: ModulatorSource::Lfo {
            waveform: LfoWaveform::Sine,
            sync: LfoSync::LoopCycles,
            rate: 1.0,
            bpm: 120.0,
            phase: 0.0,
        },
        target: ModulatorTarget::EffectParam {
            layer_index: li,
            param: EffectModParam::Primary,
        },
        depth: 0.5,
        bias: 0.0,
    };
    cfg.timeline.modulators = vec![mk_mod("m0", 0), mk_mod("m1", 1), mk_mod("m2", 2)];
    cfg.timeline.tracks = vec![
        KeyframeTrack {
            param: AnimatableParam::FxMix,
            target_fx_id: Some("fx_a".into()),
            keyframes: vec![],
        },
        KeyframeTrack {
            param: AnimatableParam::FxMix,
            target_fx_id: Some("fx_b".into()),
            keyframes: vec![],
        },
    ];

    // Move index 0 -> index 2: 0->2, 1->0, 2->1
    remap_timeline_on_fx_move(&mut cfg.timeline, 0, 2);
    let idx_of = |tl: &chromoth_core::TimelineConfig, id: &str| match &tl
        .modulators
        .iter()
        .find(|m| m.id == id)
        .unwrap()
        .target
    {
        ModulatorTarget::EffectParam { layer_index, .. } => *layer_index,
        _ => panic!("expected effect target"),
    };
    assert_eq!(idx_of(&cfg.timeline, "m0"), 2);
    assert_eq!(idx_of(&cfg.timeline, "m1"), 0);
    assert_eq!(idx_of(&cfg.timeline, "m2"), 1);

    // Remove index 0 ("fx_a"): m1 removed, m2 shifts 1->0, m0 shifts 2->1; fx_a track removed
    remap_timeline_on_fx_remove(&mut cfg.timeline, 0, "fx_a");
    assert_eq!(cfg.timeline.modulators.len(), 2);
    assert_eq!(idx_of(&cfg.timeline, "m2"), 0);
    assert_eq!(idx_of(&cfg.timeline, "m0"), 1);
    assert_eq!(cfg.timeline.tracks.len(), 1);
    assert_eq!(cfg.timeline.tracks[0].target_fx_id.as_deref(), Some("fx_b"));

    clear_fx_timeline_targets(&mut cfg.timeline);
    assert!(cfg.timeline.modulators.is_empty());
    assert!(cfg.timeline.tracks.is_empty());
}

#[test]
fn seamless_loop_helpers_ping_pong_blend_and_snap_work() {
    // 1. Ping-pong sequence never duplicates turnaround endpoints
    assert_eq!(ping_pong_sequence(0, 4), vec![0, 1, 2, 3, 4, 3, 2, 1]);
    assert_eq!(ping_pong_sequence(2, 3), vec![2, 3]);
    assert_eq!(ping_pong_sequence(5, 5), vec![5]);

    // 2. Effective blend length respects video vs still caps and smoothstep bounds
    assert_eq!(effective_loop_blend(48, 16, false), 16);
    assert_eq!(effective_loop_blend(24, 20, true), 8);
    let w0 = seamless_blend_weight(0, 8);
    let w_last = seamless_blend_weight(7, 8);
    assert!(w0 > 0.0 && w0 < 0.2);
    assert!(w_last > 0.8 && w_last < 1.0);

    // 3. Frame RGBA blending interpolates smoothly
    let a = ImageFrame::new(2, 2, vec![0; 16]).unwrap();
    let b = ImageFrame::new(2, 2, vec![200; 16]).unwrap();
    let mid = blend_frames_rgba(&a, &b, 0.5);
    assert_eq!(mid.rgba, vec![100; 16]);

    // 4. Snap Loop quantizes LFOs, FX speeds, and closes open keyframe tracks
    let mut cfg = PipelineConfig::default();
    cfg.timeline.total_frames = 48;
    cfg.timeline.modulators.push(Modulator {
        id: "lfo1".into(),
        enabled: true,
        source: ModulatorSource::Lfo {
            waveform: LfoWaveform::Sine,
            sync: LfoSync::FreeHz,
            rate: 1.7,
            bpm: 120.0,
            phase: 0.0,
        },
        target: ModulatorTarget::Param {
            param: AnimatableParam::Brightness,
        },
        depth: 0.3,
        bias: 0.0,
    });
    cfg.effect_stack.push(EffectLayer {
        id: "fx1".into(),
        enabled: true,
        mix: 1.0,
        params: EffectParams::CoronaPulse {
            intensity: 1.0,
            radius: 20.0,
            threshold: 0.5,
            rings: 3.0,
            speed: 1.4,
            tint: None,
        },
    });
    cfg.timeline.tracks.push(KeyframeTrack {
        param: AnimatableParam::Threshold,
        target_fx_id: None,
        keyframes: vec![
            Keyframe { frame: 0, value: -0.2, easing: Easing::Linear },
            Keyframe { frame: 47, value: 0.3, easing: Easing::Linear },
        ],
    });

    let changes = snap_config_to_seamless_loop(&mut cfg);
    assert!(changes >= 4);
    match &cfg.timeline.modulators[0].source {
        ModulatorSource::Lfo { sync, rate, .. } => {
            assert_eq!(*sync, LfoSync::LoopCycles);
            assert_eq!(*rate, 2.0);
        }
        _ => panic!("expected lfo"),
    }
    match &cfg.effect_stack[0].params {
        EffectParams::CoronaPulse { speed, .. } => assert_eq!(*speed, 1.0),
        _ => panic!("expected corona"),
    }
    let track = &cfg.timeline.tracks[0];
    assert_eq!(track.keyframes.first().unwrap().value, -0.2);
    assert_eq!(track.keyframes.last().unwrap().frame, 47);
    assert_eq!(track.keyframes.last().unwrap().value, -0.2);
    // Peak preserved before closing return
    assert_eq!(track.keyframes.len(), 3);
    assert_eq!(track.keyframes[1].value, 0.3);
}
