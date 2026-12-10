use chromoth_core::{
    adjust::resize_frame_if_needed, build_effect_layer, compute_spatial_scale,
    generate_sample_image, render_frame, render_frame_at_time, AlgorithmId, EffectLayer,
    EffectParams, ImageFrame, PipelineConfig, PixelSortAxis, PixelSortKey, RenderMode,
    RisoScreenMode, TintBlendMode, CANONICAL_REF_DIM,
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

fn mean_abs_rgb_diff(a: &ImageFrame, b: &ImageFrame) -> f32 {
    assert_eq!(a.width, b.width);
    assert_eq!(a.height, b.height);
    let mut sum = 0.0f64;
    let count = (a.width as usize * a.height as usize * 3) as f64;
    for (pa, pb) in a.rgba.chunks_exact(4).zip(b.rgba.chunks_exact(4)) {
        sum += (pa[0] as f64 - pb[0] as f64).abs();
        sum += (pa[1] as f64 - pb[1] as f64).abs();
        sum += (pa[2] as f64 - pb[2] as f64).abs();
    }
    (sum / count) as f32
}

#[test]
fn spatial_scale_preserves_small_sources_and_unifies_4k_tiers() {
    assert!((compute_spatial_scale(128, 96, 128, 96) - 1.0).abs() < 1e-6);
    assert!((compute_spatial_scale(960, 680, 960, 680) - 1.0).abs() < 1e-6);
    assert!((compute_spatial_scale(960, 680, 768, 544) - 0.8).abs() < 1e-6);

    let s_play = compute_spatial_scale(3840, 2160, 768, 432);
    let s_pause = compute_spatial_scale(3840, 2160, 1600, 900);
    let s_4k = compute_spatial_scale(3840, 2160, 3840, 2160);
    assert!((s_pause - 1.0).abs() < 1e-6);
    assert!(((s_play / 768.0) - (1.0 / CANONICAL_REF_DIM)).abs() < 1e-6);
    assert!(((s_pause / 1600.0) - (1.0 / CANONICAL_REF_DIM)).abs() < 1e-6);
    assert!(((s_4k / 3840.0) - (1.0 / CANONICAL_REF_DIM)).abs() < 1e-6);
}

#[test]
fn wysiwyg_parity_between_preview_playback_and_full_res_export() {
    // High-res (> 1600px) source exercising playback (768), paused preview (1600), and full-res export (2400)
    let src = generate_sample_image(2400, 1350);

    let full_stack = vec![
        EffectLayer {
            id: "ps".into(),
            enabled: true,
            mix: 1.0,
            params: EffectParams::PixelSort {
                axis: PixelSortAxis::Horizontal,
                sort_by: PixelSortKey::Luminance,
                low_threshold: 0.25,
                high_threshold: 0.85,
                reverse: false,
                span_break: 0.22,
                drift_speed: 0.0,
                mix: 0.65,
            },
        },
        EffectLayer {
            id: "ca".into(),
            enabled: true,
            mix: 1.0,
            params: EffectParams::ChromaticAberration {
                offset_x: 12.0,
                offset_y: 2.0,
                radial: 0.35,
                mix: 1.0,
            },
        },
        EffectLayer {
            id: "glow".into(),
            enabled: true,
            mix: 1.0,
            params: EffectParams::EpsilonGlow {
                threshold: 0.55,
                intensity: 1.5,
                radius: 24.0,
                soft_knee: 0.12,
                tint: None,
            },
        },
        EffectLayer {
            id: "vhs".into(),
            enabled: true,
            mix: 1.0,
            params: EffectParams::NtscVhs {
                chroma_bleed: 0.7,
                luma_ring: 0.5,
                dot_crawl: 0.4,
                tape_jitter: 0.35,
                head_switch: 0.5,
                snow: 0.15,
                crt_curve: 0.25,
                step_frames: 2,
                carrier_comets: 0.0,
            },
        },
    ];

    // 1. Ordered dithering (Bayer4x4) + full FX stack: strict pixel-level & perceptual parity
    let mut bayer_cfg = PipelineConfig::default();
    bayer_cfg.algorithm.id = AlgorithmId::Bayer4x4;
    bayer_cfg.algorithm.scale = 4;
    bayer_cfg.effect_stack = full_stack.clone();

    let playback = render_frame_at_time(&src, &bayer_cfg, &[], 12, Some(768)).unwrap();
    let paused = render_frame_at_time(&src, &bayer_cfg, &[], 12, Some(1600)).unwrap();
    let full = render_frame_at_time(&src, &bayer_cfg, &[], 12, None).unwrap();

    assert_eq!((paused.grid_width, paused.grid_height), (full.grid_width, full.grid_height));
    assert_eq!((playback.grid_width, playback.grid_height), (paused.grid_width, paused.grid_height));

    let paused_thumb = resize_frame_if_needed(&paused.frame, 160);
    let play_thumb = resize_frame_if_needed(&playback.frame, 160);
    let full_thumb = resize_frame_if_needed(&full.frame, 160);
    let diff_bayer_pause = mean_abs_rgb_diff(&paused_thumb, &full_thumb);
    let diff_bayer_play = mean_abs_rgb_diff(&play_thumb, &full_thumb);
    assert!(
        diff_bayer_pause < 6.0,
        "Expected Bayer paused (1600px) and full (2400px) perceptual parity, got MAD={diff_bayer_pause:.2}"
    );
    assert!(
        diff_bayer_play < 9.0,
        "Expected Bayer playback (768px) and full (2400px) perceptual parity, got MAD={diff_bayer_play:.2}"
    );

    // 2. Error-diffusion (Atkinson) + full FX stack: identical canonical grid & perceptual parity
    let mut atk_cfg = PipelineConfig::default();
    atk_cfg.algorithm.id = AlgorithmId::Atkinson;
    atk_cfg.algorithm.scale = 4;
    atk_cfg.effect_stack = full_stack;

    let atk_play = render_frame_at_time(&src, &atk_cfg, &[], 12, Some(768)).unwrap();
    let atk_pause = render_frame_at_time(&src, &atk_cfg, &[], 12, Some(1600)).unwrap();
    let atk_full = render_frame_at_time(&src, &atk_cfg, &[], 12, None).unwrap();

    assert_eq!((atk_pause.grid_width, atk_pause.grid_height), (atk_full.grid_width, atk_full.grid_height));
    assert_eq!((atk_play.grid_width, atk_play.grid_height), (atk_pause.grid_width, atk_pause.grid_height));

    let atk_pause_t = resize_frame_if_needed(&atk_pause.frame, 160);
    let atk_play_t = resize_frame_if_needed(&atk_play.frame, 160);
    let atk_full_t = resize_frame_if_needed(&atk_full.frame, 160);
    let diff_atk_pause = mean_abs_rgb_diff(&atk_pause_t, &atk_full_t);
    let diff_atk_play = mean_abs_rgb_diff(&atk_play_t, &atk_full_t);
    assert!(
        diff_atk_pause < 6.0,
        "Expected Atkinson paused (1600px) and full (2400px) perceptual parity, got MAD={diff_atk_pause:.2}"
    );
    assert!(
        diff_atk_play < 9.0,
        "Expected Atkinson playback (768px) and full (2400px) perceptual parity, got MAD={diff_atk_play:.2}"
    );
}

#[test]
fn wysiwyg_grid_parity_for_ascii_shape_shifter_riso_and_plotter() {
    let src = generate_sample_image(2400, 1350);

    for mode in [RenderMode::Ascii, RenderMode::ShapeShifter] {
        let mut cfg = PipelineConfig::default();
        cfg.mode = mode;
        cfg.ascii.cell_size = 12;
        cfg.shape_shifter.cell_size = 12;

        let play = render_frame(&src, &cfg, Some(768)).unwrap();
        let pause = render_frame(&src, &cfg, Some(1600)).unwrap();
        let full = render_frame(&src, &cfg, None).unwrap();

        assert_eq!(
            (pause.grid_width, pause.grid_height),
            (full.grid_width, full.grid_height),
            "Mode {mode:?} paused vs full grid mismatch"
        );
        assert_eq!(
            (play.grid_width, play.grid_height),
            (pause.grid_width, pause.grid_height),
            "Mode {mode:?} playback vs paused grid mismatch"
        );
    }

    for mode in [RenderMode::Risograph, RenderMode::Plotter] {
        let mut cfg = PipelineConfig::default();
        cfg.mode = mode;
        let pause = render_frame(&src, &cfg, Some(1600)).unwrap();
        let full = render_frame(&src, &cfg, None).unwrap();
        let p_thumb = resize_frame_if_needed(&pause.frame, 160);
        let f_thumb = resize_frame_if_needed(&full.frame, 160);
        let mad = mean_abs_rgb_diff(&p_thumb, &f_thumb);
        assert!(
            mad < 10.0,
            "Mode {mode:?} paused (1600px) vs full (2400px) perceptual drift too high: MAD={mad:.2}"
        );
    }

    // Risograph Stipple screen + mixed per-drum cell_size overrides maintains WYSIWYG parity
    let mut stipple_cfg = PipelineConfig::default();
    stipple_cfg.mode = RenderMode::Risograph;
    stipple_cfg.riso.sync_palette = false;
    stipple_cfg.riso.drums[0].screen = RisoScreenMode::Stipple;
    stipple_cfg.riso.drums[0].cell_size = Some(4.0);
    stipple_cfg.riso.drums[1].screen = RisoScreenMode::Stipple;
    stipple_cfg.riso.drums[1].cell_size = Some(11.0);
    stipple_cfg.riso.drums[2].screen = RisoScreenMode::Stipple;
    stipple_cfg.riso.drums[2].cell_size = None;
    let stipple_pause = render_frame(&src, &stipple_cfg, Some(1600)).unwrap();
    let stipple_full = render_frame(&src, &stipple_cfg, None).unwrap();
    let stipple_p_thumb = resize_frame_if_needed(&stipple_pause.frame, 160);
    let stipple_f_thumb = resize_frame_if_needed(&stipple_full.frame, 160);
    let stipple_mad = mean_abs_rgb_diff(&stipple_p_thumb, &stipple_f_thumb);
    println!("Riso Stipple mixed cell_size WYSIWYG MAD (1600px vs 2400px): {stipple_mad:.4}");
    assert!(
        stipple_mad < 10.0,
        "Risograph Stipple paused (1600px) vs full (2400px) perceptual drift too high: MAD={stipple_mad:.2}"
    );
}
