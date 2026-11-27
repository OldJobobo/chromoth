use chromoth_core::{
    build_effect_layer, generate_sample_image, render_frame, render_frame_at_time, AlgorithmId,
    EffectLayer, EffectParams, ImageFrame, PipelineConfig, TintBlendMode,
};

#[test]
fn all_eight_post_effects_render_and_stack_order_matters() {
    let sample = generate_sample_image(128, 96);

    let stack = vec![
        EffectLayer {
            id: "fx_1".into(),
            enabled: true,
                        mix: 1.0,
            params: EffectParams::EpsilonGlow {
                threshold: 0.65,
                intensity: 1.4,
                radius: 14.0,
                soft_knee: 0.08,
                tint: None,
            },
        },
        EffectLayer {
            id: "fx_2".into(),
            enabled: true,
                        mix: 1.0,
            params: EffectParams::ChromaticAberration {
                offset_x: 3.0,
                offset_y: 1.0,
                radial: 0.2,
                mix: 0.85,
            },
        },
        EffectLayer {
            id: "fx_3".into(),
            enabled: true,
                        mix: 1.0,
            params: EffectParams::JpegGlitch {
                amount: 0.55,
                corrupt: 0.35,
                chroma_bleed: 0.6,
            },
        },
        EffectLayer {
            id: "fx_4".into(),
            enabled: true,
                        mix: 1.0,
            params: EffectParams::Blur {
                radius: 3.0,
                mix: 0.4,
            },
        },
        EffectLayer {
            id: "fx_5".into(),
            enabled: true,
                        mix: 1.0,
            params: EffectParams::Sharpen {
                amount: 0.8,
                radius: 1.5,
            },
        },
        EffectLayer {
            id: "fx_6".into(),
            enabled: true,
                        mix: 1.0,
            params: EffectParams::Tint {
                color: [200, 255, 61],
                opacity: 0.35,
                blend: TintBlendMode::Overlay,
            },
        },
        EffectLayer {
            id: "fx_7".into(),
            enabled: true,
                        mix: 1.0,
            params: EffectParams::Lick {
                strength: 0.45,
                length: 10.0,
                angle: 35.0,
            },
        },
        EffectLayer {
            id: "fx_8".into(),
            enabled: true,
                        mix: 1.0,
            params: EffectParams::StressRelief {
                strength: 0.5,
                scale: 4.0,
                grain: 0.4,
            },
        },
    ];

    let mut cfg = PipelineConfig::default();
    cfg.effect_stack = stack.clone();
    let out_a = render_frame(&sample, &cfg, None).unwrap();
    assert_eq!(out_a.frame.rgba.len(), 128 * 96 * 4);

    // Reordering the stack produces a genuinely different output
    let mut cfg_rev = PipelineConfig::default();
    cfg_rev.effect_stack = stack.into_iter().rev().collect();
    let out_b = render_frame(&sample, &cfg_rev, None).unwrap();
    assert_ne!(out_a.frame.rgba, out_b.frame.rgba);

    // Disabled layers are bypassed completely
    let mut cfg_disabled = PipelineConfig::default();
    let base_out = render_frame(&sample, &cfg_disabled, None).unwrap();
    cfg_disabled.effect_stack = vec![EffectLayer {
        id: "off".into(),
        enabled: false,
                        mix: 1.0,
        params: EffectParams::EpsilonGlow {
            threshold: 0.1,
            intensity: 2.5,
            radius: 20.0,
            soft_knee: 0.1,
            tint: Some([255, 0, 0]),
        },
    }];
    let bypassed_out = render_frame(&sample, &cfg_disabled, None).unwrap();
    assert_eq!(base_out.frame.rgba, bypassed_out.frame.rgba);
}

#[test]
fn pixel_disintegrate_drifts_upward_steps_on_twos_and_loops_seamlessly() {
    // Create a 128x128 black frame with a bright horizontal band in the lower half (y=80..112)
    let w = 128u32;
    let h = 128u32;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
            let bright = (80..112).contains(&y) && (24..104).contains(&x);
            let v = if bright { 255u8 } else { 0u8 };
            rgba[idx] = v;
            rgba[idx + 1] = v;
            rgba[idx + 2] = v;
            rgba[idx + 3] = 255;
        }
    }
    let src = ImageFrame::new(w, h, rgba).unwrap();

    let fx = build_effect_layer("pixel_disintegrate", "fx_dis".into(), None).unwrap();
    let mut cfg = PipelineConfig::default();
    cfg.algorithm.id = AlgorithmId::Bayer4x4;
    cfg.algorithm.scale = 2;
    cfg.color.palette_id = "pure_bw".into();
    cfg.effect_stack = vec![fx];

    let f0 = render_frame_at_time(&src, &cfg, &[], 0, None).unwrap();
    let f1 = render_frame_at_time(&src, &cfg, &[], 1, None).unwrap();
    let f4 = render_frame_at_time(&src, &cfg, &[], 4, None).unwrap();
    let f48 = render_frame_at_time(&src, &cfg, &[], 48, None).unwrap();

    // step_frames=2 holds identical output on frames 0 and 1 (12 fps retro boil)
    assert_eq!(f0.frame.rgba, f1.frame.rgba);
    // Frame 4 advances particles visibly
    assert_ne!(f0.frame.rgba, f4.frame.rgba);
    // At speed=1.0, step_frames=2, 48 frames (24 steps) loops seamlessly back to frame 0
    assert_eq!(f0.frame.rgba, f48.frame.rgba);

    // Count bright sparks that drifted UPWARD into the upper dark void (y=24..76)
    let mut rising_sparks = 0usize;
    for y in 24..76 {
        for x in 24..104 {
            let idx = ((y * w + x) * 4) as usize;
            if f0.frame.rgba[idx] > 200 {
                rising_sparks += 1;
            }
        }
    }
    assert!(
        rising_sparks > 20,
        "Expected bright pixel blocks to disintegrate upward into the dark void, got {rising_sparks}"
    );
}

#[test]
fn corona_pulse_scanline_melt_and_echo_trail_animate_and_loop_seamlessly() {
    let sample = generate_sample_image(128, 96);
    for kind in ["corona_pulse", "scanline_melt", "echo_trail", "ascii_overlay"] {
        let fx = build_effect_layer(kind, format!("fx_{kind}"), None).unwrap();
        let mut cfg = PipelineConfig::default();
        cfg.algorithm.id = AlgorithmId::Bayer4x4;
        cfg.algorithm.scale = 2;
        cfg.effect_stack = vec![fx];

        let f0 = render_frame_at_time(&sample, &cfg, &[], 0, None).unwrap();
        let f12 = render_frame_at_time(&sample, &cfg, &[], 12, None).unwrap();
        let f48 = render_frame_at_time(&sample, &cfg, &[], 48, None).unwrap();

        assert_ne!(
            f0.frame.rgba, f12.frame.rgba,
            "Expected {kind} to animate between frame 0 and frame 12"
        );
        assert_eq!(
            f0.frame.rgba, f48.frame.rgba,
            "Expected {kind} to loop seamlessly over 48 frames at speed=1.0"
        );
    }
}
