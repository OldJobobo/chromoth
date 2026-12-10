use chromoth_core::{
    adjust::resize_frame_if_needed, apply_modulators_to_config, build_effect_layer,
    compute_spatial_scale, effects::apply_effect_stack, generate_sample_image, render_frame,
    render_frame_at_time, snap_config_to_seamless_loop, AlgorithmId, DarkroomProcess,
    EffectLayer, EffectModParam, EffectParams, ImageFrame, LfoSync, LfoWaveform, LichtenbergLayout, LichtenbergStyle, Modulator,
    ModulatorSource, ModulatorTarget, MotionBlurMode, PipelineConfig, PixelSortAxis,
    PixelSortKey, RenderMode, TintBlendMode, CANONICAL_REF_DIM,
};
use serde_json::json;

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
}

fn make_rich_test_source(w: u32, h: u32) -> ImageFrame {
    let mut data = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let u = x as f32 / w.max(1) as f32;
            let v = y as f32 / h.max(1) as f32;
            let dx = u - 0.5;
            let dy = v - 0.45;
            let dist = (dx * dx + dy * dy).sqrt();
            let hotspot = (1.0 - (dist / 0.18).min(1.0)).powf(2.0);
            let stripe =
                (((u * 10.0).sin() * 0.5 + 0.5) * 0.35) + (((v * 7.0).cos() * 0.5 + 0.5) * 0.25);
            let r = ((0.12 + u * 0.55 + hotspot * 0.90).clamp(0.0, 1.0) * 255.0) as u8;
            let g = ((0.10 + stripe * 0.65 + hotspot * 0.85).clamp(0.0, 1.0) * 255.0) as u8;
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

fn base_fx_config() -> PipelineConfig {
    let mut cfg = PipelineConfig::default();
    cfg.algorithm.scale = 1;
    cfg.color.palette_id = "cmyk_print".into();
    cfg.color.depth = 16;
    cfg.compositor.opacity = 1.0;
    cfg.timeline.total_frames = 24;
    cfg
}

fn with_effect_config(effect: EffectParams) -> PipelineConfig {
    let mut cfg = base_fx_config();
    cfg.effect_stack = vec![EffectLayer {
        id: "fx_layer".into(),
        enabled: true,
        mix: 1.0,
        params: effect,
    }];
    cfg
}

fn make_layer(id: &str, params: EffectParams) -> EffectLayer {
    EffectLayer {
        id: id.into(),
        enabled: true,
        mix: 1.0,
        params,
    }
}

#[test]
fn darkroom_print_all_processes_and_alpha_preservation() {
    let src = make_rich_test_source(96, 72);

    // Build an image with a transparent outer ring (alpha == 0) and opaque inner region (alpha == 255)
    let mut alpha_src = src.clone();
    for y in 0..alpha_src.height {
        for x in 0..alpha_src.width {
            if x < 12 || x >= 84 || y < 10 || y >= 62 {
                let i = ((y * alpha_src.width + x) * 4) as usize;
                alpha_src.rgba[i + 3] = 0;
            }
        }
    }

    let processes = [
        DarkroomProcess::Cyanotype,
        DarkroomProcess::LithPrint,
        DarkroomProcess::GumBichromate,
        DarkroomProcess::SepiaTone,
        DarkroomProcess::SeleniumTone,
    ];

    let mut outputs: Vec<ImageFrame> = Vec::with_capacity(processes.len());
    for process in processes {
        let cfg = with_effect_config(EffectParams::DarkroomPrint {
            process,
            exposure: 0.05,
            contrast: 0.35,
            chemistry: 0.65,
            paper_tooth: 0.5,
            warmth: 0.15,
            seed: 77,
        });

        let out = render_frame(&src, &cfg, None)
            .unwrap_or_else(|e| panic!("DarkroomPrint {process:?} failed: {e}"));
        assert_eq!(out.frame.width, src.width);
        assert_eq!(out.frame.height, src.height);
        let diff = mean_abs_rgb_diff(&src, &out.frame);
        assert!(
            diff > 5.0,
            "DarkroomPrint {process:?} did not visibly transform the image (MAD={diff:.2})"
        );
        outputs.push(out.frame);

        // Verify alpha == 0 preservation through full render pipeline and direct effect stack
        let out_alpha = render_frame(&alpha_src, &cfg, None).unwrap();
        let mut direct_alpha = alpha_src.clone();
        apply_effect_stack(&mut direct_alpha, &cfg.effect_stack);

        for (idx, ((s_px, r_px), d_px)) in alpha_src
            .rgba
            .chunks_exact(4)
            .zip(out_alpha.frame.rgba.chunks_exact(4))
            .zip(direct_alpha.rgba.chunks_exact(4))
            .enumerate()
        {
            if s_px[3] == 0 {
                assert_eq!(
                    r_px[3], 0,
                    "render_frame leaked alpha on transparent pixel {idx} for {process:?}"
                );
                assert_eq!(
                    d_px[3], 0,
                    "apply_effect_stack leaked alpha on transparent pixel {idx} for {process:?}"
                );
            }
        }
    }

    // All 5 DarkroomPrint processes must produce mutually distinct outputs
    for i in 0..outputs.len() {
        for j in (i + 1)..outputs.len() {
            let pair_diff = mean_abs_rgb_diff(&outputs[i], &outputs[j]);
            assert!(
                pair_diff > 2.0,
                "Processes {:?} and {:?} produced insufficiently distinct outputs (MAD={pair_diff:.2})",
                processes[i],
                processes[j]
            );
        }
    }

    // Verify build_effect_layer works for "darkroom_print" and all aliases
    let expected_aliases = [
        ("darkroom_print", DarkroomProcess::Cyanotype),
        ("darkroom", DarkroomProcess::Cyanotype),
        ("cyanotype", DarkroomProcess::Cyanotype),
        ("lith", DarkroomProcess::LithPrint),
        ("lith_print", DarkroomProcess::LithPrint),
        ("gum_bichromate", DarkroomProcess::GumBichromate),
        ("gum", DarkroomProcess::GumBichromate),
        ("sepia", DarkroomProcess::SepiaTone),
        ("selenium", DarkroomProcess::SeleniumTone),
    ];
    for (alias, expected_proc) in expected_aliases {
        let layer = build_effect_layer(alias, format!("id_{alias}"), None)
            .unwrap_or_else(|e| panic!("build_effect_layer failed for '{alias}': {e}"));
        match layer.params {
            EffectParams::DarkroomPrint { process, .. } => {
                assert_eq!(
                    process, expected_proc,
                    "Alias '{alias}' mapped to {process:?}, expected {expected_proc:?}"
                );
            }
            other => panic!("Alias '{alias}' built wrong variant: {other:?}"),
        }
    }
}

#[test]
fn optical_and_selective_color_fx_behavior() {
    // 1. Vignette: darkens corners vs center, custom warm color shifts corners toward warm hue
    let (vw, vh) = (96u32, 72u32);
    let uniform = ImageFrame::new(
        vw,
        vh,
        vec![220u8; (vw * vh * 4) as usize]
            .into_iter()
            .enumerate()
            .map(|(i, v)| if i % 4 == 3 { 255 } else { v })
            .collect(),
    )
    .unwrap();

    let mut vig_dark = uniform.clone();
    apply_effect_stack(
        &mut vig_dark,
        &[make_layer(
            "vig_dark",
            EffectParams::Vignette {
                amount: 0.9,
                midpoint: 0.45,
                roundness: 0.3,
                feather: 0.35,
                color: None,
            },
        )],
    );
    let center_idx = (((vh / 2) * vw + (vw / 2)) * 4) as usize;
    let corner_idx = 0usize;
    let center_luma = vig_dark.rgba[center_idx] as i32
        + vig_dark.rgba[center_idx + 1] as i32
        + vig_dark.rgba[center_idx + 2] as i32;
    let corner_luma = vig_dark.rgba[corner_idx] as i32
        + vig_dark.rgba[corner_idx + 1] as i32
        + vig_dark.rgba[corner_idx + 2] as i32;
    assert!(
        center_luma > corner_luma + 150,
        "Vignette should darken corners significantly relative to center: center={center_luma}, corner={corner_luma}"
    );

    let mut vig_warm = uniform.clone();
    apply_effect_stack(
        &mut vig_warm,
        &[make_layer(
            "vig_warm",
            EffectParams::Vignette {
                amount: 0.95,
                midpoint: 0.45,
                roundness: 0.3,
                feather: 0.35,
                color: Some([180, 40, 20]),
            },
        )],
    );
    let cr = vig_warm.rgba[corner_idx];
    let cg = vig_warm.rgba[corner_idx + 1];
    let cb = vig_warm.rgba[corner_idx + 2];
    assert!(
        cr > cg + 60 && cr > cb + 70,
        "Warm custom vignette color should shift corners toward warm red/orange: got [{cr}, {cg}, {cb}]"
    );

    // 2. LensDistortion: barrel, pincushion, fisheye, and lateral chromatic dispersion
    let mut checker = ImageFrame::new(96, 72, vec![0u8; 96 * 72 * 4]).unwrap();
    for y in 0..72u32 {
        for x in 0..96u32 {
            let i = ((y * 96 + x) * 4) as usize;
            let on = ((x / 8) + (y / 8)) % 2 == 0;
            let val = if on { 235 } else { 25 };
            checker.rgba[i] = val;
            checker.rgba[i + 1] = val;
            checker.rgba[i + 2] = val;
            checker.rgba[i + 3] = 255;
        }
    }
    let lens_cases = [
        EffectParams::LensDistortion {
            strength: -0.45,
            fisheye: 0.0,
            zoom: 1.0,
            chromatic: 0.0,
        },
        EffectParams::LensDistortion {
            strength: 0.45,
            fisheye: 0.0,
            zoom: 1.0,
            chromatic: 0.0,
        },
        EffectParams::LensDistortion {
            strength: 0.0,
            fisheye: 0.7,
            zoom: 1.0,
            chromatic: 0.0,
        },
        EffectParams::LensDistortion {
            strength: -0.25,
            fisheye: 0.0,
            zoom: 1.0,
            chromatic: 0.5,
        },
    ];
    let mut lens_outs = Vec::new();
    for (idx, params) in lens_cases.iter().enumerate() {
        let mut out_a = checker.clone();
        let mut out_b = checker.clone();
        apply_effect_stack(&mut out_a, &[make_layer(&format!("lens_{idx}"), params.clone())]);
        apply_effect_stack(&mut out_b, &[make_layer(&format!("lens_{idx}"), params.clone())]);
        assert_eq!(out_a.rgba, out_b.rgba, "LensDistortion case {idx} must be deterministic");
        assert!(
            mean_abs_rgb_diff(&checker, &out_a) > 3.0,
            "LensDistortion case {idx} did not transform pixels"
        );
        lens_outs.push(out_a);
    }
    for i in 0..lens_outs.len() {
        for j in (i + 1)..lens_outs.len() {
            assert!(
                mean_abs_rgb_diff(&lens_outs[i], &lens_outs[j]) > 2.0,
                "LensDistortion cases {i} and {j} were not distinct"
            );
        }
    }
    // Verify lateral chromatic dispersion actually separates R and B on neutral grayscale input
    let chromatic_out = &lens_outs[3];
    let has_chroma_fringe = chromatic_out
        .rgba
        .chunks_exact(4)
        .any(|px| (px[0] as i32 - px[2] as i32).abs() > 25);
    assert!(
        has_chroma_fringe,
        "Lateral chromatic=0.5 should induce R/B color fringing along high-contrast edges"
    );

    // 3. MotionBlur: Linear, RadialZoom, and RadialSpin blur sharp edges and differ from each other
    let mut sharp = ImageFrame::new(96, 72, vec![0u8; 96 * 72 * 4]).unwrap();
    for y in 0..72u32 {
        for x in 0..96u32 {
            let i = ((y * 96 + x) * 4) as usize;
            let lit = ((x as i32 - 48).abs() <= 4) || ((y as i32 - 36).abs() <= 4);
            let v = if lit { 250 } else { 10 };
            sharp.rgba[i] = v;
            sharp.rgba[i + 1] = v;
            sharp.rgba[i + 2] = v;
            sharp.rgba[i + 3] = 255;
        }
    }
    let mut blur_outs = Vec::new();
    for mode in [
        MotionBlurMode::Linear,
        MotionBlurMode::RadialZoom,
        MotionBlurMode::RadialSpin,
    ] {
        let mut frame = sharp.clone();
        apply_effect_stack(
            &mut frame,
            &[make_layer(
                "mblur",
                EffectParams::MotionBlur {
                    mode,
                    amount: 0.7,
                    angle: 25.0,
                    center_x: 0.5,
                    center_y: 0.5,
                    samples: 16,
                },
            )],
        );
        let diff = mean_abs_rgb_diff(&sharp, &frame);
        assert!(
            diff > 3.0,
            "MotionBlur {mode:?} failed to blur sharp edges (MAD={diff:.2})"
        );
        blur_outs.push(frame);
    }
    for i in 0..blur_outs.len() {
        for j in (i + 1)..blur_outs.len() {
            assert!(
                mean_abs_rgb_diff(&blur_outs[i], &blur_outs[j]) > 2.0,
                "MotionBlur modes {i} and {j} did not produce distinct blur signatures"
            );
        }
    }

    // 4. SelectiveColor: red [230, 35, 40], blue [30, 70, 225], neutral gray [140, 140, 140]
    let (sw, sh) = (90u32, 30u32);
    let mut tri = ImageFrame::new(sw, sh, vec![0u8; (sw * sh * 4) as usize]).unwrap();
    for y in 0..sh {
        for x in 0..sw {
            let i = ((y * sw + x) * 4) as usize;
            let rgb = if x < 30 {
                [230, 35, 40]
            } else if x < 60 {
                [30, 70, 225]
            } else {
                [140, 140, 140]
            };
            tri.rgba[i] = rgb[0];
            tri.rgba[i + 1] = rgb[1];
            tri.rgba[i + 2] = rgb[2];
            tri.rgba[i + 3] = 255;
        }
    }
    let red_sample = ((15 * sw + 15) * 4) as usize;
    let blue_sample = ((15 * sw + 45) * 4) as usize;
    let gray_sample = ((15 * sw + 75) * 4) as usize;

    let mut sel_keep_red = tri.clone();
    apply_effect_stack(
        &mut sel_keep_red,
        &[make_layer(
            "sel_red",
            EffectParams::SelectiveColor {
                target_color: [230, 35, 40],
                tolerance: 0.25,
                softness: 0.12,
                desaturate_bg: 1.0,
                boost_target: 0.0,
                invert: false,
            },
        )],
    );
    let r_minus_b_red =
        sel_keep_red.rgba[red_sample] as i32 - sel_keep_red.rgba[red_sample + 2] as i32;
    let r_minus_b_blue_abs =
        (sel_keep_red.rgba[blue_sample] as i32 - sel_keep_red.rgba[blue_sample + 2] as i32).abs();
    let gray_spread = (sel_keep_red.rgba[gray_sample] as i32
        - sel_keep_red.rgba[gray_sample + 2] as i32)
    .abs();
    assert!(
        r_minus_b_red > 120,
        "Selected red region should stay saturated (R - B = {r_minus_b_red})"
    );
    assert!(
        r_minus_b_blue_abs < 15,
        "Non-selected blue region should be desaturated (|R - B| = {r_minus_b_blue_abs})"
    );
    assert!(
        gray_spread < 5,
        "Neutral gray region should stay neutral (|R - B| = {gray_spread})"
    );

    let mut sel_inverted = tri.clone();
    apply_effect_stack(
        &mut sel_inverted,
        &[make_layer(
            "sel_inv",
            EffectParams::SelectiveColor {
                target_color: [230, 35, 40],
                tolerance: 0.25,
                softness: 0.12,
                desaturate_bg: 1.0,
                boost_target: 0.0,
                invert: true,
            },
        )],
    );
    let inv_red_diff =
        (sel_inverted.rgba[red_sample] as i32 - sel_inverted.rgba[red_sample + 2] as i32).abs();
    let inv_blue_diff =
        sel_inverted.rgba[blue_sample + 2] as i32 - sel_inverted.rgba[blue_sample] as i32;
    assert!(
        inv_red_diff < 15,
        "Inverted SelectiveColor should desaturate target red region (|R - B| = {inv_red_diff})"
    );
    assert!(
        inv_blue_diff > 120,
        "Inverted SelectiveColor should retain blue region saturation (B - R = {inv_blue_diff})"
    );

    // 5. build_effect_layer works for all new optical FX kinds and aliases
    for (kind, check) in [
        ("vignette", "Vignette"),
        ("lens_distortion", "LensDistortion"),
        ("fisheye", "LensDistortion"),
        ("motion_blur", "MotionBlur"),
        ("radial_blur", "MotionBlur"),
        ("spin_blur", "MotionBlur"),
        ("selective_color", "SelectiveColor"),
        ("color_splash", "SelectiveColor"),
    ] {
        let layer = build_effect_layer(kind, format!("build_{kind}"), None)
            .unwrap_or_else(|e| panic!("build_effect_layer failed for '{kind}': {e}"));
        let matches_variant = matches!(
            (&layer.params, check),
            (EffectParams::Vignette { .. }, "Vignette")
                | (EffectParams::LensDistortion { .. }, "LensDistortion")
                | (EffectParams::MotionBlur { .. }, "MotionBlur")
                | (EffectParams::SelectiveColor { .. }, "SelectiveColor")
        );
        assert!(matches_variant, "'{kind}' produced unexpected variant: {:?}", layer.params);
        if kind == "radial_blur" {
            assert!(matches!(
                layer.params,
                EffectParams::MotionBlur {
                    mode: MotionBlurMode::RadialZoom,
                    ..
                }
            ));
        } else if kind == "spin_blur" {
            assert!(matches!(
                layer.params,
                EffectParams::MotionBlur {
                    mode: MotionBlurMode::RadialSpin,
                    ..
                }
            ));
        }
    }
}

#[test]
fn darkroom_and_optical_fx_wysiwyg_and_modulators() {
    let full_src = make_rich_test_source(2400, 1350);

    let fx_cases = [
        (
            "DarkroomPrint",
            EffectParams::DarkroomPrint {
                process: DarkroomProcess::LithPrint,
                exposure: 0.0,
                contrast: 0.35,
                chemistry: 0.65,
                paper_tooth: 0.45,
                warmth: 0.1,
                seed: 42,
            },
        ),
        (
            "Vignette",
            EffectParams::Vignette {
                amount: 0.75,
                midpoint: 0.5,
                roundness: 0.35,
                feather: 0.45,
                color: None,
            },
        ),
        (
            "LensDistortion",
            EffectParams::LensDistortion {
                strength: -0.35,
                fisheye: 0.25,
                zoom: 1.05,
                chromatic: 0.35,
            },
        ),
        (
            "MotionBlur",
            EffectParams::MotionBlur {
                mode: MotionBlurMode::RadialZoom,
                amount: 0.55,
                angle: 0.0,
                center_x: 0.5,
                center_y: 0.5,
                samples: 14,
            },
        ),
        (
            "SelectiveColor",
            EffectParams::SelectiveColor {
                target_color: [230, 50, 60],
                tolerance: 0.35,
                softness: 0.2,
                desaturate_bg: 0.9,
                boost_target: 0.2,
                invert: false,
            },
        ),
    ];

    for (name, params) in &fx_cases {
        let cfg = with_effect_config(params.clone());
        let pause = render_frame(&full_src, &cfg, Some(1600)).unwrap();
        let full = render_frame(&full_src, &cfg, None).unwrap();
        let p_thumb = resize_frame_if_needed(&pause.frame, 160);
        let f_thumb = resize_frame_if_needed(&full.frame, 160);
        let mad = mean_abs_rgb_diff(&p_thumb, &f_thumb);
        assert!(
            mad < 10.0,
            "WYSIWYG parity drift too high for {name} (1600px vs 2400px): MAD={mad:.2}"
        );
    }

    // LFO modulation across timeline frames for all 5 new FX
    let mut mod_cfg = base_fx_config();
    mod_cfg.effect_stack = fx_cases
        .iter()
        .enumerate()
        .map(|(idx, (_, params))| make_layer(&format!("mod_fx_{idx}"), params.clone()))
        .collect();
    mod_cfg.timeline.modulators = (0..fx_cases.len())
        .map(|layer_index| Modulator {
            id: format!("lfo_{layer_index}"),
            enabled: true,
            source: ModulatorSource::Lfo {
                waveform: LfoWaveform::Sine,
                sync: LfoSync::LoopCycles,
                rate: 1.0,
                bpm: 120.0,
                phase: 0.0,
            },
            target: ModulatorTarget::EffectParam {
                layer_index,
                param: EffectModParam::Primary,
            },
            depth: 0.5,
            bias: 0.0,
        })
        .collect();

    let mut cfg_f0 = mod_cfg.clone();
    let mut cfg_f6 = mod_cfg.clone();
    apply_modulators_to_config(&mut cfg_f0, 0, None);
    apply_modulators_to_config(&mut cfg_f6, 6, None);

    for idx in 0..fx_cases.len() {
        let v0 = serde_json::to_value(&cfg_f0.effect_stack[idx].params).unwrap();
        let v6 = serde_json::to_value(&cfg_f6.effect_stack[idx].params).unwrap();
        assert_ne!(
            v0, v6,
            "LFO modulator should mutate {} between frame 0 and frame 6",
            fx_cases[idx].0
        );
    }
}

fn has_non_uniform_variance(frame: &ImageFrame) -> bool {
    let mut min_l = 255u16;
    let mut max_l = 0u16;
    for px in frame.rgba.chunks_exact(4) {
        let l = px[0] as u16 + px[1] as u16 + px[2] as u16;
        min_l = min_l.min(l);
        max_l = max_l.max(l);
    }
    max_l.saturating_sub(min_l) > 40
}

#[test]
fn oil_slick_transforms_image_and_loops_seamlessly() {
    let sample = generate_sample_image(128, 96);
    let base_cfg = base_fx_config();
    let baseline = render_frame_at_time(&sample, &base_cfg, &[], 0, None).unwrap();

    let mut cfg = base_fx_config();
    cfg.effect_stack = vec![build_effect_layer("oil_slick", "fx_oil".into(), None).unwrap()];

    let f0 = render_frame_at_time(&sample, &cfg, &[], 0, None).unwrap();
    let f6 = render_frame_at_time(&sample, &cfg, &[], 6, None).unwrap();
    let f24 = render_frame_at_time(&sample, &cfg, &[], 24, None).unwrap();

    let mad_base = mean_abs_rgb_diff(&baseline.frame, &f0.frame);
    assert!(
        mad_base > 2.0,
        "OilSlick should visibly transform the image (MAD={mad_base:.2})"
    );
    assert_ne!(
        f0.frame.rgba, f6.frame.rgba,
        "OilSlick must animate between frame 0 and frame 6"
    );
    assert_eq!(
        f0.frame.rgba, f24.frame.rgba,
        "OilSlick at speed=1.0 must close seamlessly at frame 24 == frame 0"
    );

    // edge_flow: 0.0 vs 1.0 should differ on a textured sample image
    let mut cfg_ef0 = base_fx_config();
    cfg_ef0.effect_stack = vec![build_effect_layer(
        "oil_slick",
        "fx_oil_ef0".into(),
        Some(&json!({ "edgeFlow": 0.0 })),
    )
    .unwrap()];
    let mut cfg_ef1 = base_fx_config();
    cfg_ef1.effect_stack = vec![build_effect_layer(
        "oil_slick",
        "fx_oil_ef1".into(),
        Some(&json!({ "edgeFlow": 1.0 })),
    )
    .unwrap()];
    let out_ef0 = render_frame_at_time(&sample, &cfg_ef0, &[], 0, None).unwrap();
    let out_ef1 = render_frame_at_time(&sample, &cfg_ef1, &[], 0, None).unwrap();
    assert_ne!(
        out_ef0.frame.rgba, out_ef1.frame.rgba,
        "edge_flow=0.0 vs 1.0 should produce distinct film pooling"
    );

    // Spatial parity check: 160x120 preview vs 320x240 full render downsampled to 160x120
    let sample_hd = generate_sample_image(320, 240);
    let preview = render_frame_at_time(&sample_hd, &cfg, &[], 0, Some(160)).unwrap();
    let full = render_frame_at_time(&sample_hd, &cfg, &[], 0, None).unwrap();
    let full_down = resize_frame_if_needed(&full.frame, 160);
    assert_eq!(preview.frame.width, 160);
    assert_eq!(preview.frame.height, 120);
    assert_eq!(full_down.width, 160);
    assert_eq!(full_down.height, 120);
    let parity_mad = mean_abs_rgb_diff(&preview.frame, &full_down);
    assert!(
        parity_mad < 24.0,
        "Preview (160x120) and downsampled full-res (320x240) should have close spatial parity (MAD={parity_mad:.2})"
    );
    assert!(
        has_non_uniform_variance(&preview.frame),
        "OilSlick preview should have non-zero structural coverage"
    );
}

#[test]
fn oil_slick_control_modulators_and_loop_snap() {
    // 1. Aliases in build_effect_layer
    for kind in ["oil_slick", "oil"] {
        let layer = build_effect_layer(kind, "fx_o".into(), None).unwrap();
        assert!(
            matches!(layer.params, EffectParams::OilSlick { .. }),
            "Expected OilSlick for alias '{kind}'"
        );
    }

    // 2. Modulators targeting OilSlick Secondary / swirl
    let mut mod_cfg = PipelineConfig::default();
    mod_cfg.timeline.total_frames = 24;
    mod_cfg.effect_stack = vec![build_effect_layer("oil_slick", "fx_0".into(), None).unwrap()];
    mod_cfg.timeline.modulators = vec![Modulator {
        id: "mod_oil".into(),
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
            param: EffectModParam::Secondary,
        },
        depth: 0.5,
        bias: 0.0,
    }];

    let mut modulated = mod_cfg.clone();
    apply_modulators_to_config(&mut modulated, 0, None);

    match (&mod_cfg.effect_stack[0].params, &modulated.effect_stack[0].params) {
        (
            EffectParams::OilSlick { swirl: s0, .. },
            EffectParams::OilSlick { swirl: s1, .. },
        ) => assert!((s1 - s0).abs() > 0.1, "OilSlick swirl should be modulated"),
        other => panic!("Unexpected OilSlick variants: {other:?}"),
    }

    // 3. snap_config_to_seamless_loop snaps fractional speed 1.4 -> 1.0 on OilSlick
    let mut snap_cfg = PipelineConfig::default();
    snap_cfg.timeline.total_frames = 24;
    snap_cfg.effect_stack = vec![
        build_effect_layer("oil_slick", "s_0".into(), Some(&json!({ "speed": 1.4 }))).unwrap(),
    ];
    let changes = snap_config_to_seamless_loop(&mut snap_cfg);
    assert!(changes >= 1, "Expected at least 1 snapped speed, got {changes}");
    match snap_cfg.effect_stack[0].params {
        EffectParams::OilSlick { speed, .. } => {
            assert!(
                (speed - 1.0).abs() < 1e-5,
                "Expected snapped speed 1.0, got {speed}"
            );
        }
        ref other => panic!("Unexpected effect variant: {other:?}"),
    }
}

fn count_modified_pixels(base: &ImageFrame, modified: &ImageFrame) -> usize {
    assert_eq!(base.width, modified.width);
    assert_eq!(base.height, modified.height);
    base.rgba
        .chunks_exact(4)
        .zip(modified.rgba.chunks_exact(4))
        .filter(|(a, b)| a[0] != b[0] || a[1] != b[1] || a[2] != b[2])
        .count()
}

#[test]
fn lichtenberg_fx_styles_growth_guide_and_row_regression() {
    let w = 160u32;
    let h = 120u32;
    let uniform_gray = ImageFrame::new(w, h, [48u8, 48, 48, 255].repeat((w * h) as usize)).unwrap();

    // 1. Image-guided Post-FX across all 3 LichtenbergStyle variants on uniform dark gray
    let styles = [
        LichtenbergStyle::PlasmaArc,
        LichtenbergStyle::WoodBurn,
        LichtenbergStyle::InkCrack,
    ];
    let mut style_outputs = Vec::with_capacity(styles.len());

    for style in styles {
        let mut frame = uniform_gray.clone();
        let layer = make_layer(
            "fx_lich",
            EffectParams::Lichtenberg {
                style,
                layout: LichtenbergLayout::Radial,
                branching: 0.7,
                thickness: 2.0,
                growth: 1.0,
                image_guide: 0.0,
                glow: 0.85,
                speed: 1.0,
                color: None,
                seed: 77,
            },
        );
        apply_effect_stack(&mut frame, &[layer]);
        assert_ne!(
            frame.rgba, uniform_gray.rgba,
            "Lichtenberg FX {style:?} must modify uniform gray frame"
        );
        style_outputs.push(frame);
    }

    for i in 0..style_outputs.len() {
        for j in (i + 1)..style_outputs.len() {
            let diff = mean_abs_rgb_diff(&style_outputs[i], &style_outputs[j]);
            assert!(
                diff > 0.5,
                "Styles {:?} and {:?} must be mutually distinct (MAD={diff:.2})",
                styles[i],
                styles[j]
            );
        }
    }

    // 2. Growth monotonicity: growth=0.25 vs growth=1.0
    let mut f_g25 = uniform_gray.clone();
    apply_effect_stack(
        &mut f_g25,
        &[make_layer(
            "fx_g25",
            EffectParams::Lichtenberg {
                style: LichtenbergStyle::PlasmaArc,
                layout: LichtenbergLayout::Radial,
                branching: 0.75,
                thickness: 2.0,
                growth: 0.25,
                image_guide: 0.0,
                glow: 0.7,
                speed: 1.0,
                color: None,
                seed: 42,
            },
        )],
    );
    let mut f_g100 = uniform_gray.clone();
    apply_effect_stack(
        &mut f_g100,
        &[make_layer(
            "fx_g100",
            EffectParams::Lichtenberg {
                style: LichtenbergStyle::PlasmaArc,
                layout: LichtenbergLayout::Radial,
                branching: 0.75,
                thickness: 2.0,
                growth: 1.0,
                image_guide: 0.0,
                glow: 0.7,
                speed: 1.0,
                color: None,
                seed: 42,
            },
        )],
    );
    let mod_25 = count_modified_pixels(&uniform_gray, &f_g25);
    let mod_100 = count_modified_pixels(&uniform_gray, &f_g100);
    assert!(mod_25 > 0, "growth=0.25 should still draw partial discharge");
    assert!(
        mod_100 > mod_25,
        "growth=1.0 ({mod_100} px) must modify strictly more pixels than growth=0.25 ({mod_25} px)"
    );

    // 3. image_guide: 1.0 vs 0.0 differs on a frame with a bright high-contrast half/circle
    let mut contrast_rgba = vec![20u8; (w * h * 4) as usize];
    for i in (3..contrast_rgba.len()).step_by(4) {
        contrast_rgba[i] = 255;
    }
    for y in 0..h {
        for x in 0..w {
            let dx = x as f32 - 115.0;
            let dy = y as f32 - 36.0;
            if x > (w / 2) && (dx * dx + dy * dy).sqrt() < 28.0 {
                let idx = ((y * w + x) * 4) as usize;
                contrast_rgba[idx] = 245;
                contrast_rgba[idx + 1] = 245;
                contrast_rgba[idx + 2] = 245;
            }
        }
    }
    let contrast_src = ImageFrame::new(w, h, contrast_rgba).unwrap();

    let mut guide_0 = contrast_src.clone();
    apply_effect_stack(
        &mut guide_0,
        &[build_effect_layer(
            "lichtenberg",
            "fx_ig0".into(),
            Some(&json!({ "imageGuide": 0.0, "seed": 19 })),
        )
        .unwrap()],
    );
    let mut guide_1 = contrast_src.clone();
    apply_effect_stack(
        &mut guide_1,
        &[build_effect_layer(
            "lichtenberg",
            "fx_ig1".into(),
            Some(&json!({ "imageGuide": 1.0, "seed": 19 })),
        )
        .unwrap()],
    );
    assert_ne!(
        guide_0.rgba, guide_1.rgba,
        "image_guide=1.0 vs 0.0 should steer discharge differently on high-contrast targets"
    );

    // 4. Row-index regression: bright red top row y=0 must never leak into lower gray rows inside grid cells
    let mut striped_rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
            if y < 4 {
                striped_rgba[idx] = 255;
                striped_rgba[idx + 1] = 0;
                striped_rgba[idx + 2] = 0;
            } else {
                striped_rgba[idx] = 120;
                striped_rgba[idx + 1] = 120;
                striped_rgba[idx + 2] = 120;
            }
            striped_rgba[idx + 3] = 255;
        }
    }
    let mut striped_out = ImageFrame::new(w, h, striped_rgba).unwrap();
    apply_effect_stack(
        &mut striped_out,
        &[build_effect_layer(
            "wood_burn",
            "fx_burn_row".into(),
            Some(&json!({ "glow": 1.2, "seed": 42 })),
        )
        .unwrap()],
    );
    for y in (h / 3)..(h - 8) {
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
            let r = striped_out.rgba[idx] as i32;
            let b = striped_out.rgba[idx + 2] as i32;
            assert!(
                r <= 125 && (r - b).abs() < 60,
                "WoodBurn leaked row-0 red into ({x},{y}): rgb=({}, {}, {})",
                striped_out.rgba[idx],
                striped_out.rgba[idx + 1],
                striped_out.rgba[idx + 2]
            );
        }
    }
}

#[test]
fn lichtenberg_control_modulators_and_loop_snap() {
    // 1. Aliases in build_effect_layer
    for kind in ["lichtenberg", "lightning"] {
        let layer = build_effect_layer(kind, "fx_l".into(), None).unwrap();
        assert!(
            matches!(
                layer.params,
                EffectParams::Lichtenberg {
                    style: LichtenbergStyle::PlasmaArc,
                    ..
                }
            ),
            "Expected PlasmaArc Lichtenberg for alias '{kind}'"
        );
    }

    let wood = build_effect_layer("wood_burn", "fx_wb".into(), None).unwrap();
    assert!(
        matches!(
            wood.params,
            EffectParams::Lichtenberg {
                style: LichtenbergStyle::WoodBurn,
                ..
            }
        ),
        "Expected WoodBurn style for 'wood_burn'"
    );

    // 2. Modulators targeting Lichtenberg Scale / branching
    let mut mod_cfg = PipelineConfig::default();
    mod_cfg.timeline.total_frames = 24;
    mod_cfg.effect_stack = vec![build_effect_layer("lichtenberg", "fx_0".into(), None).unwrap()];
    mod_cfg.timeline.modulators = vec![Modulator {
        id: "mod_lich".into(),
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
            param: EffectModParam::Scale,
        },
        depth: 0.5,
        bias: 0.0,
    }];

    let mut modulated = mod_cfg.clone();
    apply_modulators_to_config(&mut modulated, 0, None);

    match (&mod_cfg.effect_stack[0].params, &modulated.effect_stack[0].params) {
        (
            EffectParams::Lichtenberg { branching: b0, .. },
            EffectParams::Lichtenberg { branching: b1, .. },
        ) => assert!(
            (b1 - b0).abs() > 0.1,
            "Lichtenberg branching should be modulated"
        ),
        other => panic!("Unexpected Lichtenberg variants: {other:?}"),
    }

    // 3. snap_config_to_seamless_loop snaps fractional speed 1.4 -> 1.0 on Lichtenberg
    let mut snap_cfg = PipelineConfig::default();
    snap_cfg.timeline.total_frames = 24;
    snap_cfg.effect_stack = vec![
        build_effect_layer("lichtenberg", "s_0".into(), Some(&json!({ "speed": 1.4 }))).unwrap(),
    ];
    let changes = snap_config_to_seamless_loop(&mut snap_cfg);
    assert!(changes >= 1, "Expected at least 1 snapped speed, got {changes}");
    match snap_cfg.effect_stack[0].params {
        EffectParams::Lichtenberg { speed, .. } => {
            assert!(
                (speed - 1.0).abs() < 1e-5,
                "Expected snapped speed 1.0, got {speed}"
            );
        }
        ref other => panic!("Unexpected effect variant: {other:?}"),
    }
}

