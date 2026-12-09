use chromoth_core::{
    builtin_presets, generate_sample_image, probe_gpu_backend, render_frame_at_time,
    render_generator_frame, set_compute_backend, AlgorithmId, AnamorphicFlareTint, CameraConfig,
    CompositorBlend, ComputeBackend, DiffractionMode, DisplacementMode, DisplayOpticsMode,
    EffectLayer, EffectParams, FilmGateFormat, FilmStockLook, GeneratorConfig, GeneratorKind,
    HeatFractureMode, ImageFrame, LenticularMode, NoirAtmosphereMode, PipelineConfig,
    PlotterAlgorithm, PrintWearMode, QuantizeMode, RenderMode, ScanAxis, ScanColorMode,
    SignalFaultMode, StrataLayout, ThermalPalette, TintBlendMode,
};

use std::sync::Mutex;

static PARITY_LOCK: Mutex<()> = Mutex::new(());

fn mean_abs_diff_u8(a: &[u8], b: &[u8]) -> f64 {
    assert_eq!(a.len(), b.len());
    let sum: u64 = a
        .iter()
        .zip(b.iter())
        .map(|(&x, &y)| x.abs_diff(y) as u64)
        .sum();
    sum as f64 / (a.len().max(1) as f64)
}

fn require_or_skip_gpu() -> bool {
    let info = probe_gpu_backend();
    if info.available {
        eprintln!(
            "[GPU PARITY] Adapter: {} ({} / {})",
            info.name, info.backend, info.driver
        );
        return true;
    }
    if std::env::var("CHROMOTH_REQUIRE_GPU").as_deref() == Ok("1") {
        panic!("CHROMOTH_REQUIRE_GPU=1 set, but no hardware GPU adapter available: {:?}", info.error);
    }
    eprintln!(
        "[GPU PARITY] Skipping GPU parity check (no hardware adapter: {:?})",
        info.error
    );
    false
}

fn assert_gpu_cpu_parity(label: &str, src: &ImageFrame, cfg: &PipelineConfig, frame_index: u32, max_mad: f64) {
    let _guard = PARITY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    set_compute_backend(ComputeBackend::Cpu);
    let cpu = render_frame_at_time(src, cfg, &[], frame_index, None).expect("cpu render");

    set_compute_backend(ComputeBackend::Gpu);
    let gpu = render_frame_at_time(src, cfg, &[], frame_index, None).expect("gpu render");
    set_compute_backend(ComputeBackend::Auto);

    let mad = mean_abs_diff_u8(&cpu.frame.rgba, &gpu.frame.rgba);
    eprintln!("  [{label}] mean_abs_diff = {mad:.3}/255 (budget <= {max_mad:.2}/255)");
    assert!(
        mad <= max_mad,
        "GPU-vs-CPU parity drift on '{label}': mean_abs_diff={mad:.3}/255 > {max_mad:.2}/255"
    );
}

#[test]
fn cinema_lab_all_six_stages_match_cpu_reference() {
    if !require_or_skip_gpu() {
        return;
    }
    let src = generate_sample_image(512, 320);

    // 1. Camera Motion Stage (tested directly so post-stage 1-bit error diffusion doesn't amplify 1-LSB float rounding)
    let cam = CameraConfig {
        enabled: true,
        zoom: 1.15,
        zoom_delta: 0.12,
        pan_x: 0.04,
        pan_y: -0.03,
        pan_delta_x: 0.05,
        pan_delta_y: 0.04,
        rotation: 4.5,
        handheld: 0.35,
        speed: 1.0,
        seamless_loop: true,
    };
    let _cam_guard = PARITY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    set_compute_backend(ComputeBackend::Cpu);
    let cam_cpu = chromoth_core::apply_camera_motion(&src, &cam, 12, 48);
    set_compute_backend(ComputeBackend::Gpu);
    let cam_gpu = chromoth_core::apply_camera_motion(&src, &cam, 12, 48);
    set_compute_backend(ComputeBackend::Auto);
    drop(_cam_guard);
    let cam_mad = mean_abs_diff_u8(&cam_cpu.rgba, &cam_gpu.rgba);
    eprintln!("  [CameraMotion] mean_abs_diff = {cam_mad:.3}/255 (budget <= 1.50/255)");
    assert!(cam_mad <= 1.5, "CameraMotion drift {cam_mad:.3}");

    // 2. FilmStock (grade + halation + grain + weave + gate + partial mix)
    let mut fs_cfg = PipelineConfig::default();
    fs_cfg.effect_stack.push(EffectLayer {
        id: "fs".into(),
        enabled: true,
        mix: 0.8,
        params: EffectParams::FilmStock {
            stock: FilmStockLook::Kodak2383,
            halation: 0.65,
            grain: 0.35,
            gate_weave: 0.4,
            gate: FilmGateFormat::Scope239,
            shadow_tint: Some([20, 40, 70]),
            highlight_tint: Some([255, 220, 180]),
            split_balance: 0.5,
            lut_cube: None,
            lut_name: None,
        },
    });
    assert_gpu_cpu_parity("FilmStock_Kodak2383_PartialMix_Gate", &src, &fs_cfg, 5, 1.5);

    // 3. AnamorphicLens (flare + mist + tilt-shift + iris)
    let mut ana_cfg = PipelineConfig::default();
    ana_cfg.effect_stack.push(EffectLayer {
        id: "ana".into(),
        enabled: true,
        mix: 1.0,
        params: EffectParams::AnamorphicLens {
            flare_intensity: 0.8,
            flare_threshold: 0.65,
            flare_tint: AnamorphicFlareTint::CobaltBlue,
            pro_mist: 0.55,
            tilt_shift: 0.5,
            focus_y: 0.5,
            iris_open: 0.72,
        },
    });
    assert_gpu_cpu_parity("AnamorphicLens_Full", &src, &ana_cfg, 0, 2.0);

    // 4. NoirAtmosphere — all 5 modes
    for mode in [
        NoirAtmosphereMode::VenetianBlinds,
        NoirAtmosphereMode::Searchlight,
        NoirAtmosphereMode::LightPillars,
        NoirAtmosphereMode::RainLens,
        NoirAtmosphereMode::LightLeak,
    ] {
        let mut cfg = PipelineConfig::default();
        cfg.effect_stack.push(EffectLayer {
            id: "noir".into(),
            enabled: true,
            mix: 1.0,
            params: EffectParams::NoirAtmosphere {
                mode,
                intensity: 0.72,
                scale: 1.1,
                angle: 18.0,
                warmth: 0.45,
                speed: 1.0,
                seed: 42,
            },
        });
        assert_gpu_cpu_parity(&format!("Noir_{mode:?}"), &src, &cfg, 7, 2.0);
    }

    // 5. HeatFracture — all 3 v0.3.1 modes
    for mode in [
        HeatFractureMode::SchlierenHaze,
        HeatFractureMode::ShatteredGlass,
        HeatFractureMode::KintsugiGold,
    ] {
        let mut cfg = PipelineConfig::default();
        cfg.effect_stack.push(EffectLayer {
            id: "hf".into(),
            enabled: true,
            mix: 1.0,
            params: EffectParams::HeatFracture {
                mode,
                amount: 0.7,
                scale: 1.0,
                speed: 1.0,
                seed: 99,
            },
        });
        assert_gpu_cpu_parity(&format!("HeatFracture_{mode:?}"), &src, &cfg, 9, 1.5);
    }

    // 6. DisplayOptics — all 5 modes
    for mode in [
        DisplayOpticsMode::FiberOptic,
        DisplayOpticsMode::TrinitronGrille,
        DisplayOpticsMode::OledPentile,
        DisplayOpticsMode::EInkStipple,
        DisplayOpticsMode::DichroicGlass,
    ] {
        let mut cfg = PipelineConfig::default();
        cfg.effect_stack.push(EffectLayer {
            id: "do".into(),
            enabled: true,
            mix: 1.0,
            params: EffectParams::DisplayOptics {
                mode,
                pitch: 10.0,
                intensity: 0.85,
                angle: 25.0,
            },
        });
        assert_gpu_cpu_parity(&format!("DisplayOptics_{mode:?}"), &src, &cfg, 0, 1.5);
    }

    // 7. FilmStock with custom .cube 3D LUT
    let mut cube = String::from("TITLE \"WarmTeal\"\nLUT_3D_SIZE 4\n");
    for b in 0..4 {
        for g in 0..4 {
            for r in 0..4 {
                let rf = (r as f32 / 3.0).powf(0.85);
                let gf = (g as f32 / 3.0) * 0.92 + 0.04;
                let bf = (b as f32 / 3.0).powf(1.15);
                cube.push_str(&format!("{rf:.6} {gf:.6} {bf:.6}\n"));
            }
        }
    }
    let mut lut_cfg = PipelineConfig::default();
    lut_cfg.effect_stack.push(EffectLayer {
        id: "fs-lut".into(),
        enabled: true,
        mix: 0.9,
        params: EffectParams::FilmStock {
            stock: FilmStockLook::Cinestill800T,
            halation: 0.4,
            grain: 0.2,
            gate_weave: 0.15,
            gate: FilmGateFormat::None,
            shadow_tint: None,
            highlight_tint: None,
            split_balance: 0.5,
            lut_cube: Some(cube),
            lut_name: Some("WarmTeal.cube".into()),
        },
    });
    assert_gpu_cpu_parity("FilmStock_CustomCubeLut", &src, &lut_cfg, 2, 1.5);

    // 8. Semi-transparent alpha handling across Cinema Lab GPU passes
    let mut alpha_src = src.clone();
    for y in 0..alpha_src.height {
        for x in 0..alpha_src.width {
            let idx = ((y * alpha_src.width + x) * 4) as usize;
            let dx = x as f32 - alpha_src.width as f32 * 0.5;
            let dy = y as f32 - alpha_src.height as f32 * 0.5;
            let dist = (dx * dx + dy * dy).sqrt();
            let a = if dist < 90.0 {
                255
            } else if dist < 140.0 {
                ((1.0 - (dist - 90.0) / 50.0) * 255.0) as u8
            } else {
                0
            };
            alpha_src.rgba[idx + 3] = a;
        }
    }
    assert_gpu_cpu_parity("Alpha_Anamorphic", &alpha_src, &ana_cfg, 0, 2.0);
    assert_gpu_cpu_parity("Alpha_FilmStock", &alpha_src, &fs_cfg, 0, 1.5);

    // 9. Stacked Cinema Lab built-in presets
    let presets = builtin_presets();
    for pid in [
        "builtin_cinestill_anamorphic",
        "builtin_rain_noir_lens",
        "builtin_kintsugi_gold_press",
        "builtin_trinitron_macro_dichroic",
    ] {
        let p = presets.iter().find(|p| p.id == pid).unwrap();
        assert_gpu_cpu_parity(pid, &src, &p.config, 3, 2.0);
    }
}

#[test]
fn m4a_classic_fx_wear_optics_generators_and_dither_match_cpu_reference() {
    if !require_or_skip_gpu() {
        return;
    }
    let src = generate_sample_image(512, 320);

    // 1. Classic Post-FX
    let fx_cases: Vec<(&str, EffectParams, f64)> = vec![
        (
            "EpsilonGlow",
            EffectParams::EpsilonGlow {
                threshold: 0.55,
                intensity: 1.1,
                radius: 14.0,
                soft_knee: 0.15,
                tint: None,
            },
            2.5,
        ),
        (
            "ChromaticAberration",
            EffectParams::ChromaticAberration {
                offset_x: 3.0,
                offset_y: -1.5,
                radial: 0.45,
                mix: 0.85,
            },
            1.5,
        ),
        (
            "Sharpen",
            EffectParams::Sharpen {
                amount: 0.85,
                radius: 2.0,
            },
            2.5,
        ),
        (
            "Tint_Overlay",
            EffectParams::Tint {
                color: [220, 120, 40],
                opacity: 0.6,
                blend: TintBlendMode::Overlay,
            },
            1.5,
        ),
        (
            "Thermal_Flir",
            EffectParams::Thermal {
                palette: ThermalPalette::FlirIron,
                shift: 0.05,
                contrast: 1.2,
                contours: 0.4,
                mix: 0.9,
                preserve_black: true,
            },
            1.5,
        ),
        (
            "Displacement_Liquid",
            EffectParams::Displacement {
                mode: DisplacementMode::Liquid,
                strength: 0.5,
                scale: 24.0,
                angle: 30.0,
                speed: 1.0,
                refract_chroma: 0.4,
            },
            1.5,
        ),
        (
            "NtscVhs_Comets_Crt",
            EffectParams::NtscVhs {
                chroma_bleed: 0.55,
                luma_ring: 0.4,
                dot_crawl: 0.35,
                tape_jitter: 0.3,
                head_switch: 0.4,
                snow: 0.2,
                crt_curve: 0.3,
                step_frames: 1,
                carrier_comets: 0.7,
            },
            2.5,
        ),
        (
            "FeedbackLoop_SingleFrame",
            EffectParams::FeedbackLoop {
                decay: 0.65,
                zoom: 0.04,
                rotation: 3.0,
                hue_drift: 0.25,
                blend: CompositorBlend::Screen,
            },
            1.5,
        ),
    ];

    for (label, params, budget) in fx_cases {
        let mut cfg = PipelineConfig::default();
        cfg.effect_stack.push(EffectLayer {
            id: label.into(),
            enabled: true,
            mix: 1.0,
            params,
        });
        assert_gpu_cpu_parity(label, &src, &cfg, 4, budget);
    }

    // 2. Wear & Optics
    let wo_cases: Vec<(&str, EffectParams, f64)> = vec![
        (
            "Lenticular_Rib",
            EffectParams::Lenticular {
                mode: LenticularMode::Lenticular,
                pitch: 18.0,
                refraction: 0.65,
                angle: 12.0,
                sheen: 0.5,
            },
            1.5,
        ),
        (
            "Lenticular_Fresnel",
            EffectParams::Lenticular {
                mode: LenticularMode::Fresnel,
                pitch: 18.0,
                refraction: 0.65,
                angle: 0.0,
                sheen: 0.5,
            },
            1.5,
        ),
        (
            "Diffraction_Grating",
            EffectParams::Diffraction {
                mode: DiffractionMode::Grating,
                pitch: 1.2,
                intensity: 0.75,
                angle: 20.0,
                phase: 0.2,
                speed: 1.0,
            },
            1.5,
        ),
        (
            "Diffraction_PolarizerStress",
            EffectParams::Diffraction {
                mode: DiffractionMode::PolarizerStress,
                pitch: 1.2,
                intensity: 0.75,
                angle: 20.0,
                phase: 0.2,
                speed: 1.0,
            },
            1.5,
        ),
        (
            "CalciteSplit",
            EffectParams::CalciteSplit {
                separation: 12.0,
                angle: 35.0,
                balance: 0.5,
                dispersion: 0.65,
            },
            1.5,
        ),
        (
            "ScuffScratches",
            EffectParams::ScuffScratches {
                density: 0.6,
                depth: 0.7,
                angle: 22.0,
                curvature: 0.4,
                burr_sheen: 0.6,
                seed: 17,
            },
            1.5,
        ),
        (
            "PrintWear_WaterStain",
            EffectParams::PrintWear {
                mode: PrintWearMode::WaterStain,
                amount: 0.65,
                scale: 1.0,
                warmth: 0.55,
                seed: 11,
            },
            1.5,
        ),
        (
            "PrintWear_WaterRings",
            EffectParams::PrintWear {
                mode: PrintWearMode::WaterRings,
                amount: 0.7,
                scale: 1.0,
                warmth: 0.5,
                seed: 12,
            },
            1.5,
        ),
        (
            "PrintWear_CharFront",
            EffectParams::PrintWear {
                mode: PrintWearMode::CharFront,
                amount: 0.55,
                scale: 1.0,
                warmth: 0.8,
                seed: 13,
            },
            1.5,
        ),
        (
            "PrintWear_Fingerprint",
            EffectParams::PrintWear {
                mode: PrintWearMode::Fingerprint,
                amount: 0.7,
                scale: 1.0,
                warmth: 0.5,
                seed: 14,
            },
            1.5,
        ),
    ];

    for (label, params, budget) in wo_cases {
        let mut cfg = PipelineConfig::default();
        cfg.effect_stack.push(EffectLayer {
            id: label.into(),
            enabled: true,
            mix: 1.0,
            params,
        });
        assert_gpu_cpu_parity(label, &src, &cfg, 4, budget);
    }

    // 3. Procedural Generators (0-upload GPU path)
    let gen_cases = [
        ("Gen_MeshGradient", GeneratorKind::MeshGradient, StrataLayout::Damascus),
        ("Gen_SimplexNoise", GeneratorKind::SimplexNoise, StrataLayout::Damascus),
        ("Gen_OpticalMoire", GeneratorKind::OpticalMoire, StrataLayout::Damascus),
        ("Gen_CombedMarbling", GeneratorKind::CombedMarbling, StrataLayout::Damascus),
        ("Gen_Damascus", GeneratorKind::ContourStrata, StrataLayout::Damascus),
        ("Gen_AgateCavity", GeneratorKind::ContourStrata, StrataLayout::AgateCavity),
    ];
    for (label, kind, strata_layout) in gen_cases {
        let mut gcfg = GeneratorConfig::default();
        gcfg.enabled = true;
        gcfg.kind = kind;
        gcfg.strata_layout = strata_layout;
        let _g = PARITY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_compute_backend(ComputeBackend::Cpu);
        let cpu = render_generator_frame(512, 320, &gcfg, 5, 48);
        set_compute_backend(ComputeBackend::Gpu);
        let gpu = render_generator_frame(512, 320, &gcfg, 5, 48);
        set_compute_backend(ComputeBackend::Auto);
        drop(_g);
        let mad = mean_abs_diff_u8(&cpu.rgba, &gpu.rgba);
        eprintln!("  [{label}] mean_abs_diff = {mad:.3}/255 (budget <= 1.50/255)");
        assert!(mad <= 1.5, "{label} drift {mad:.3}");
    }

    // 4. Parallel Dither (Ordered + Pattern + OKLab/LuminanceRamp)
    for (label, algo, qmode) in [
        ("Dither_Bayer4x4_Lum", AlgorithmId::Bayer4x4, QuantizeMode::LuminanceRamp),
        ("Dither_Bayer8x8_Oklab", AlgorithmId::Bayer8x8, QuantizeMode::NearestOklab),
        ("Dither_Beehive_Rgb", AlgorithmId::Beehive, QuantizeMode::NearestRgb),
        ("Dither_HalftoneDots", AlgorithmId::HalftoneDots, QuantizeMode::LuminanceRamp),
        ("Dither_Stipple", AlgorithmId::Stipple, QuantizeMode::LuminanceRamp),
        ("Dither_BlueNoise", AlgorithmId::BlueNoise, QuantizeMode::NearestOklab),
    ] {
        let mut cfg = PipelineConfig::default();
        cfg.algorithm.id = algo;
        cfg.color.mode = qmode;
        assert_gpu_cpu_parity(label, &src, &cfg, 0, 1.5);
    }
}

#[test]
fn m4b_surface_and_optical_pack_matches_cpu_reference() {
    if !require_or_skip_gpu() {
        return;
    }
    let src = generate_sample_image(512, 320);

    let cases: Vec<(&str, EffectParams)> = vec![
        (
            "Lenticular_FlutedGlass",
            EffectParams::Lenticular {
                mode: LenticularMode::FlutedGlass,
                pitch: 20.0,
                refraction: 0.72,
                angle: 15.0,
                sheen: 0.6,
            },
        ),
        (
            "WaterCaustics",
            EffectParams::WaterCaustics {
                intensity: 0.7,
                scale: 1.1,
                chromatic: 0.55,
                speed: 1.0,
                seed: 42,
            },
        ),
        (
            "LiquidChrome",
            EffectParams::LiquidChrome {
                amount: 0.78,
                scale: 1.0,
                specular: 0.9,
                tint: Some([210, 230, 255]),
                speed: 1.0,
                seed: 42,
            },
        ),
        (
            "TopographicIsolines",
            EffectParams::TopographicIsolines {
                levels: 12,
                line_width: 1.3,
                elevation_warp: 0.4,
                color: None,
                speed: 1.0,
                mix: 0.9,
            },
        ),
        (
            "DomainWarpedSmoke",
            EffectParams::DomainWarpedSmoke {
                density: 0.6,
                scale: 1.0,
                turbulence: 0.65,
                tint: None,
                speed: 1.0,
                seed: 42,
            },
        ),
        (
            "CrumpledPaper",
            EffectParams::CrumpledPaper {
                depth: 0.65,
                scale: 1.0,
                light_angle: 315.0,
                sheen: 0.5,
                seed: 42,
            },
        ),
        (
            "DitheredPosterize",
            EffectParams::DitheredPosterize {
                levels: 6,
                dither_strength: 0.7,
                contour_bias: 0.35,
                mix: 0.95,
            },
        ),
    ];

    for (label, params) in cases {
        let mut cfg = PipelineConfig::default();
        cfg.effect_stack.push(EffectLayer {
            id: label.into(),
            enabled: true,
            mix: 1.0,
            params,
        });
        assert_gpu_cpu_parity(label, &src, &cfg, 6, 1.5);
    }
}

#[test]
fn m4c_analog_video_synth_suite_and_scanlines_plotter_match_cpu_reference() {
    let src = generate_sample_image(512, 320);

    // 1. Verify PlotterAlgorithm::ScanLines emits true AxiDraw vector polylines & valid SVG
    let mut plot_cfg = PipelineConfig::default();
    plot_cfg.mode = RenderMode::Plotter;
    plot_cfg.plotter.algorithm = PlotterAlgorithm::ScanLines;
    plot_cfg.plotter.spacing = 10.0;
    let svg = chromoth_core::export_plotter_to_svg(&src, &plot_cfg, 0).svg;
    assert!(svg.contains("<polyline") || svg.contains("<path"), "ScanLines SVG must contain vector strokes");

    if !require_or_skip_gpu() {
        return;
    }

    // 2. ScanProcessor (Horizontal Cyan, Vertical Source, Horizontal PaletteRamp)
    let cases: Vec<(&str, EffectParams, f64)> = vec![
        (
            "ScanProcessor_Horiz_Cyan",
            EffectParams::ScanProcessor {
                axis: ScanAxis::Horizontal,
                lines: 96,
                elevation: 0.85,
                tilt_x: -10.0,
                tilt_y: 14.0,
                line_width: 1.35,
                beam_glow: 0.95,
                occlusion: 0.8,
                color_mode: ScanColorMode::PhosphorCyan,
                bg_dim: 0.1,
            },
            1.5,
        ),
        (
            "ScanProcessor_Vert_Source",
            EffectParams::ScanProcessor {
                axis: ScanAxis::Vertical,
                lines: 96,
                elevation: 0.8,
                tilt_x: 12.0,
                tilt_y: -6.0,
                line_width: 1.4,
                beam_glow: 1.1,
                occlusion: 0.7,
                color_mode: ScanColorMode::Source,
                bg_dim: 0.0,
            },
            1.5,
        ),
        (
            "ScanProcessor_PaletteRamp",
            EffectParams::ScanProcessor {
                axis: ScanAxis::Horizontal,
                lines: 88,
                elevation: 0.75,
                tilt_x: 0.0,
                tilt_y: 12.0,
                line_width: 1.3,
                beam_glow: 0.85,
                occlusion: 0.75,
                color_mode: ScanColorMode::PaletteRamp,
                bg_dim: 0.05,
            },
            1.5,
        ),
        (
            "CrtMonitor_OffAxis_HumBar",
            EffectParams::CrtMonitor {
                bulge: 0.36,
                tilt_x: -12.0,
                tilt_y: 7.0,
                screen_size: 0.9,
                phosphor: 0.68,
                colour_fringe: 0.52,
                scanline_count: 260,
                roll_bar: 0.4,
                roll_speed: 1.0,
            },
            1.5,
        ),
        (
            "AnalogStudioChain_FullBokeh",
            EffectParams::AnalogStudioChain {
                tube_light: 1.65,
                tube_lag: 0.62,
                delay_outline: 0.5,
                colourizer: 0.78,
                sync_palette: true,
                tape_copies: 4,
                carrier_comets: 0.68,
                tube_lines: 110,
                refilm_exposure: 7.5,
                lens_aperture: 0.38,
            },
            1.5,
        ),
        (
            "SignalFaults_Degauss",
            EffectParams::SignalFaults {
                mode: SignalFaultMode::Degauss,
                amount: 0.7,
                scale: 1.2,
                angle: 0.0,
                speed: 1.0,
                seed: 42,
            },
            1.5,
        ),
        (
            "SignalFaults_SwitchOn",
            EffectParams::SignalFaults {
                mode: SignalFaultMode::SwitchOn,
                amount: 0.55,
                scale: 1.0,
                angle: 0.0,
                speed: 1.0,
                seed: 42,
            },
            1.5,
        ),
        (
            "SignalFaults_VerticalHoldRoll",
            EffectParams::SignalFaults {
                mode: SignalFaultMode::VerticalHoldRoll,
                amount: 0.65,
                scale: 1.0,
                angle: 0.0,
                speed: 1.0,
                seed: 42,
            },
            1.5,
        ),
        (
            "SignalFaults_HorizontalHoldSlip",
            EffectParams::SignalFaults {
                mode: SignalFaultMode::HorizontalHoldSlip,
                amount: 0.6,
                scale: 1.2,
                angle: 0.0,
                speed: 1.0,
                seed: 42,
            },
            1.5,
        ),
        (
            "SignalFaults_RfGhost",
            EffectParams::SignalFaults {
                mode: SignalFaultMode::RfGhost,
                amount: 0.7,
                scale: 1.0,
                angle: 15.0,
                speed: 1.0,
                seed: 42,
            },
            1.5,
        ),
        (
            "SignalFaults_ColourLockBands",
            EffectParams::SignalFaults {
                mode: SignalFaultMode::ColourLockBands,
                amount: 0.75,
                scale: 1.3,
                angle: 20.0,
                speed: 1.0,
                seed: 42,
            },
            1.5,
        ),
        (
            "SignalFaults_PictureWall",
            EffectParams::SignalFaults {
                mode: SignalFaultMode::PictureWall,
                amount: 0.7,
                scale: 1.2,
                angle: 0.0,
                speed: 1.0,
                seed: 88,
            },
            1.5,
        ),
    ];

    for (label, params, budget) in cases {
        let mut cfg = PipelineConfig::default();
        cfg.algorithm.id = AlgorithmId::Bayer8x8;
        cfg.effect_stack.push(EffectLayer {
            id: label.into(),
            enabled: true,
            mix: 1.0,
            params,
        });
        assert_gpu_cpu_parity(label, &src, &cfg, 5, budget);
    }

    // 3. Verify stacked M4c built-in presets run end-to-end on GPU matching CPU
    let presets = builtin_presets();
    for pid in [
        "builtin_rutt_etra_cyan_scope",
        "builtin_overdriven_studio_chain",
        "builtin_filmed_pvm_off_axis",
        "builtin_degauss_bass_hit",
        "builtin_cctv_monitor_wall",
    ] {
        let p = presets.iter().find(|p| p.id == pid).expect("M4c preset");
        assert_gpu_cpu_parity(pid, &src, &p.config, 3, 2.0);
    }
}

#[test]
fn multi_engine_modules_and_stackable_engine_layers_work() {
    use chromoth_core::{
        export_mosaic_to_svg, render_frame_at_time, AnalogSynthMode, CmykScreenMode,
        CompositorBlend, CompositorMask, EngineTrackSource, MosaicStyle, RenderMode,
    };

    let src = chromoth_core::generate_sample_image(320, 240);

    // 1. Direct passthrough preserves continuous tones cleanly & applies smooth palette grading
    let mut direct_cfg = PipelineConfig::default();
    direct_cfg.mode = RenderMode::Direct;
    let out_raw = render_frame_at_time(&src, &direct_cfg, &[], 0, None).unwrap();
    assert_eq!(out_raw.frame.rgba, src.rgba, "Neutral Direct engine must be lossless passthrough");

    direct_cfg.direct.palette_grade = 0.75;
    let out_graded = render_frame_at_time(&src, &direct_cfg, &[], 0, None).unwrap();
    assert_ne!(out_graded.frame.rgba, src.rgba, "Palette-graded Direct must transform frame");

    // 2. Dedicated AnalogSynth Engine (all 4 modes + GPU parity)
    for mode in [
        AnalogSynthMode::RuttEtra,
        AnalogSynthMode::PaikAbe,
        AnalogSynthMode::StudioChain,
        AnalogSynthMode::Oscillator,
    ] {
        let mut cfg = PipelineConfig::default();
        cfg.mode = RenderMode::AnalogSynth;
        cfg.analog_synth.mode = mode;
        assert_gpu_cpu_parity(&format!("AnalogSynthEngine_{mode:?}"), &src, &cfg, 4, 2.0);
    }

    // 3. CMYK Press Engine (all 4 screen modes)
    for screen in [
        CmykScreenMode::Rosette,
        CmykScreenMode::Stochastic,
        CmykScreenMode::Engraving,
        CmykScreenMode::CrossEngrave,
    ] {
        let mut cfg = PipelineConfig::default();
        cfg.mode = RenderMode::CmykPress;
        cfg.cmyk_press.screen = screen;
        let out = render_frame_at_time(&src, &cfg, &[], 0, None).unwrap();
        assert_ne!(out.frame.rgba, src.rgba, "CmykPress {screen:?} must transform frame");
    }

    // 4. Mosaic Engine (all 4 styles + vector SVG export)
    for style in [
        MosaicStyle::Voronoi,
        MosaicStyle::Delaunay,
        MosaicStyle::StainedGlass,
        MosaicStyle::Isometric,
    ] {
        let mut cfg = PipelineConfig::default();
        cfg.mode = RenderMode::Mosaic;
        cfg.mosaic.style = style;
        let out = render_frame_at_time(&src, &cfg, &[], 0, None).unwrap();
        assert_ne!(out.frame.rgba, src.rgba, "Mosaic {style:?} must transform frame");
    }
    let mut svg_cfg = PipelineConfig::default();
    svg_cfg.mode = RenderMode::Mosaic;
    let svg = export_mosaic_to_svg(&src, &svg_cfg, &[]).unwrap();
    assert!(svg.svg.contains("<polygon") && svg.contour_count > 20);

    // 5. Stackable EngineLayer mixing (parallel Original + serial Chain)
    let mut mix_cfg = PipelineConfig::default();
    mix_cfg.mode = RenderMode::Direct;
    mix_cfg.effect_stack = vec![
        EffectLayer {
            id: "mix_synth".into(),
            enabled: true,
            mix: 0.75,
            params: EffectParams::EngineLayer {
                engine: RenderMode::AnalogSynth,
                source: EngineTrackSource::Original,
                blend: CompositorBlend::Screen,
                mask: CompositorMask::None,
                mask_threshold: 0.45,
                invert_mask: false,
                settings: Some(Box::new(chromoth_core::EngineLayerSettings {
                    analog_synth: Some(chromoth_core::AnalogSynthConfig {
                        scan_lines: 64,
                        elevation: 1.2,
                        ..chromoth_core::AnalogSynthConfig::default()
                    }),
                    ..chromoth_core::EngineLayerSettings::default()
                })),
            },
        },
        EffectLayer {
            id: "mix_cmyk".into(),
            enabled: true,
            mix: 0.45,
            params: EffectParams::EngineLayer {
                engine: RenderMode::CmykPress,
                source: EngineTrackSource::Chain,
                blend: CompositorBlend::Multiply,
                mask: CompositorMask::Highlights,
                mask_threshold: 0.4,
                invert_mask: false,
                settings: Some(Box::new(chromoth_core::EngineLayerSettings {
                    cmyk_press: Some(chromoth_core::CmykPressConfig {
                        lpi: 40.0,
                        ..chromoth_core::CmykPressConfig::default()
                    }),
                    ..chromoth_core::EngineLayerSettings::default()
                })),
            },
        },
    ];
    let mixed = render_frame_at_time(&src, &mix_cfg, &[], 2, None).unwrap();
    assert_ne!(mixed.frame.rgba, src.rgba, "Stacked EngineLayer tracks must visibly mix engines");
}
