use chromoth_core::{
    apply_config_patch, apply_print_marks_to_frame, build_effect_layer, builtin_presets,
    compute_print_sheet_layout, decode_image_bytes, engine_schema_json,
    export_image_to_path_with_marks, export_riso_plates_to_svg,
    export_riso_plates_to_svg_with_print_marks, generate_sample_image, load_project_bytes,
    render_frame, render_frame_at_time, riso_ink_catalog, save_project_bytes, CompositorBlend,
    CompositorConfig, CompositorMask, CropMarkStyle, EffectLayer, EffectParams, ExportFormat,
    ImageFrame, PipelineConfig, PrintMarksConfig, RenderMode, RisoPaperStock, RisoScreenMode,
    RisoSeparationMode,
};
use serde_json::json;

#[test]
fn risograph_engine_renders_all_separation_and_screen_modes() {
    let sample = generate_sample_image(128, 96);
    assert!(riso_ink_catalog().len() >= 18);

    let separations = [
        RisoSeparationMode::AutoSpot,
        RisoSeparationMode::LuminanceBands,
        RisoSeparationMode::ChannelRgb,
    ];
    let screens = [
        RisoScreenMode::StochasticGrain,
        RisoScreenMode::HalftoneDot,
        RisoScreenMode::HalftoneLine,
    ];

    for (sep, scr) in separations.into_iter().zip(screens.into_iter()) {
        let mut cfg = PipelineConfig::default();
        cfg.mode = RenderMode::Risograph;
        cfg.riso.separation = sep;
        for d in &mut cfg.riso.drums {
            d.screen = scr;
        }
        let out = render_frame(&sample, &cfg, None).expect("risograph render");
        assert_eq!(out.frame.width, 128);
        assert_eq!(out.frame.height, 96);
        assert_eq!(out.frame.rgba.len(), 128 * 96 * 4);
    }

    // Obsidian dark paper stock switches cleanly to light-over-dark overprint
    let mut dark_cfg = PipelineConfig::default();
    dark_cfg.mode = RenderMode::Risograph;
    dark_cfg.riso.paper_stock = RisoPaperStock::Obsidian;
    let dark_out = render_frame(&sample, &dark_cfg, None).expect("dark stock render");
    assert_eq!(dark_out.frame.rgba.len(), 128 * 96 * 4);

    // Physical misregistration offset changes output pixels deterministically
    let mut aligned = PipelineConfig::default();
    aligned.mode = RenderMode::Risograph;
    for d in &mut aligned.riso.drums {
        d.offset_x = 0.0;
        d.offset_y = 0.0;
    }
    let mut shifted = aligned.clone();
    shifted.riso.drums[0].offset_x = 8.0;
    shifted.riso.drums[0].offset_y = -6.0;

    let out_a = render_frame(&sample, &aligned, None).unwrap();
    let out_b = render_frame(&sample, &shifted, None).unwrap();
    assert_ne!(out_a.frame.rgba, out_b.frame.rgba);
}

#[test]
fn ink_bleed_and_copyscan_effects_modify_frame_and_build_via_control() {
    let sample = generate_sample_image(96, 72);
    let base_cfg = PipelineConfig::default();
    let base_out = render_frame(&sample, &base_cfg, None).unwrap();

    let ink_layer = build_effect_layer("ink_bleed", "fx_1".into(), None).expect("ink_bleed layer");
    let copy_layer = build_effect_layer("copyscan", "fx_2".into(), None).expect("copyscan layer");

    let mut ink_cfg = base_cfg.clone();
    ink_cfg.effect_stack = vec![ink_layer];
    let ink_out = render_frame(&sample, &ink_cfg, None).unwrap();
    assert_ne!(base_out.frame.rgba, ink_out.frame.rgba);

    let mut copy_cfg = base_cfg.clone();
    copy_cfg.effect_stack = vec![copy_layer];
    let copy_out = render_frame(&sample, &copy_cfg, None).unwrap();
    assert_ne!(base_out.frame.rgba, copy_out.frame.rgba);

    // Determinism check
    let copy_out_2 = render_frame(&sample, &copy_cfg, None).unwrap();
    assert_eq!(copy_out.frame.rgba, copy_out_2.frame.rgba);
}

#[test]
fn compositor_blends_and_masks_work_and_preserve_identity_when_default() {
    let sample = generate_sample_image(96, 72);
    let mut cfg = PipelineConfig::default();
    let default_out = render_frame(&sample, &cfg, None).unwrap();

    // Opacity 0.0 restores exact original source pixels
    cfg.compositor = CompositorConfig {
        blend: CompositorBlend::Normal,
        opacity: 0.0,
        mask: CompositorMask::None,
        ..CompositorConfig::default()
    };
    let zero_out = render_frame(&sample, &cfg, None).unwrap();
    assert_eq!(zero_out.frame.rgba, sample.rgba);

    // Edge mask blends effect strongly on contours while preserving flat regions
    cfg.compositor = CompositorConfig {
        blend: CompositorBlend::Multiply,
        opacity: 0.85,
        mask: CompositorMask::Edges,
        mask_threshold: 0.35,
        mask_softness: 0.15,
        invert_mask: false,
    };
    let edge_out = render_frame(&sample, &cfg, None).unwrap();
    assert_ne!(edge_out.frame.rgba, default_out.frame.rgba);
    assert_ne!(edge_out.frame.rgba, sample.rgba);
}

#[test]
fn riso_plate_svg_export_emits_drum_layers_and_optional_registration_marks() {
    let sample = generate_sample_image(96, 72);
    let mut cfg = PipelineConfig::default();
    cfg.mode = RenderMode::Risograph;

    let with_marks = export_riso_plates_to_svg(&sample, &cfg, true, 1).expect("riso svg");
    assert!(with_marks.layer_count >= 1);
    assert!(with_marks.contour_count >= 1);
    assert!(with_marks.svg.contains(r#"id="drum_1_"#));
    assert!(with_marks.svg.contains(r#"id="registration_marks""#));
    assert!(with_marks.svg.contains("mix-blend-mode:multiply"));

    let without_marks = export_riso_plates_to_svg(&sample, &cfg, false, 1).expect("riso svg");
    assert!(!without_marks.svg.contains(r#"id="registration_marks""#));

    // Default monochrome_1bit on WarmCream should deduplicate to 1 distinct black ink drum (not 3 duplicates)
    let mono_resolved = chromoth_core::resolve_riso_drums(
        &cfg.riso,
        &[[10, 11, 14], [245, 245, 242]],
    );
    let active_mono: Vec<_> = mono_resolved.iter().filter(|d| d.enabled).collect();
    assert_eq!(active_mono.len(), 1);
    assert_eq!(active_mono[0].color, [10, 11, 14]);
    assert_eq!(with_marks.layer_count, 1);
}

#[test]
fn risograph_sync_palette_drives_drum_inks_and_svg_plates() {
    let sample = generate_sample_image(96, 72);
    let mut cfg = PipelineConfig::default();
    cfg.mode = RenderMode::Risograph;
    cfg.riso.paper_stock = RisoPaperStock::Obsidian;
    cfg.riso.sync_palette = true;
    cfg.color.custom_colors = Some(vec![
        [0, 0, 0],       // matches Obsidian paper -> should be skipped!
        [20, 220, 120],  // vibrant emerald
        [40, 140, 255],  // electric azure
        [255, 210, 40],  // solar gold
    ]);
    cfg.color.depth = 4;

    let resolved = chromoth_core::resolve_riso_drums(
        &cfg.riso,
        cfg.color.custom_colors.as_deref().unwrap(),
    );
    assert_eq!(resolved.len(), 3);
    assert_eq!(resolved[0].color, [20, 220, 120]);
    assert_eq!(resolved[0].name, "Swatch 2 (#14DC78)");
    assert_eq!(resolved[1].color, [40, 140, 255]);
    assert_eq!(resolved[2].color, [255, 210, 40]);

    // Explicit per-drum palette_slot pins any exact palette swatch while remaining synced
    let mut pinned_cfg = cfg.clone();
    pinned_cfg.riso.drums[0].palette_slot = Some(3); // gold on D1
    pinned_cfg.riso.drums[1].palette_slot = Some(1); // emerald on D2
    let pinned_resolved = chromoth_core::resolve_riso_drums(
        &pinned_cfg.riso,
        pinned_cfg.color.custom_colors.as_deref().unwrap(),
    );
    assert_eq!(pinned_resolved[0].color, [255, 210, 40]);
    assert_eq!(pinned_resolved[0].ink_id, "palette_slot_3");
    assert_eq!(pinned_resolved[1].color, [20, 220, 120]);
    // Unpinned D3 automatically takes the remaining distinct contrasting swatch (azure)
    assert_eq!(pinned_resolved[2].color, [40, 140, 255]);

    let out_a = render_frame(&sample, &cfg, None).unwrap();

    // Switching palette immediately changes rendered Risograph output when synced
    let mut cfg_b = cfg.clone();
    cfg_b.color.custom_colors = Some(vec![
        [0, 0, 0],
        [255, 40, 80],
        [255, 120, 220],
        [240, 240, 255],
    ]);
    let out_b = render_frame(&sample, &cfg_b, None).unwrap();
    assert_ne!(out_a.frame.rgba, out_b.frame.rgba);

    // SVG plates reflect the synced palette hex colors & include hex in data-ink
    let svg = export_riso_plates_to_svg(&sample, &cfg, false, 2).expect("synced riso svg");
    assert!(svg.svg.contains("#14dc78") || svg.svg.contains("#288cff") || svg.svg.contains("#ffd228"));
    assert!(svg.svg.contains("Swatch 2 (#14DC78)"));

    // SVG export respects nonzero frame drift & rejects empty custom palette instead of silently falling back
    let mut drift_cfg = cfg.clone();
    drift_cfg.riso.misreg_drift = 4.0;
    let svg_f0 = chromoth_core::export_riso_plates_to_svg_with_palettes(
        &sample,
        &drift_cfg,
        &[],
        0,
        false,
        2,
    )
    .expect("f0 svg");
    let svg_f12 = chromoth_core::export_riso_plates_to_svg_with_palettes(
        &sample,
        &drift_cfg,
        &[],
        12,
        false,
        2,
    )
    .expect("f12 svg");
    assert_ne!(svg_f0.svg, svg_f12.svg);

    let mut empty_cfg = cfg.clone();
    empty_cfg.color.custom_colors = Some(vec![]);
    assert!(export_riso_plates_to_svg(&sample, &empty_cfg, false, 2).is_err());

    // Unlinking returns to custom spot drums
    cfg.riso.sync_palette = false;
    let out_unlinked = render_frame(&sample, &cfg, None).unwrap();
    assert_ne!(out_a.frame.rgba, out_unlinked.frame.rgba);
}

#[test]
fn riso_palette_ramp_and_drum_resolution_parity_fixture() {
    use chromoth_core::palette::PaletteSampler;
    use chromoth_core::{QuantizeMode, RampBehavior};

    // Unsorted custom colors, depth != palette len, reverse_ramp, cycle_mismatch, and disabled middle drum
    let mut cfg = PipelineConfig::default();
    cfg.mode = RenderMode::Risograph;
    cfg.riso.paper_stock = RisoPaperStock::Obsidian;
    cfg.riso.sync_palette = true;
    cfg.riso.drums[1].enabled = false; // D1 & D3 active, D2 disabled

    cfg.color.custom_colors = Some(vec![
        [250, 200, 30], // bright gold (intentionally first — unsorted!)
        [10, 12, 14],   // near Obsidian paper -> filtered out
        [220, 40, 120], // magenta
        [30, 190, 240], // cyan
    ]);
    cfg.color.depth = 5;
    cfg.color.mode = QuantizeMode::LuminanceRamp;
    cfg.color.ramp_behavior = RampBehavior::Interpolate;
    cfg.color.reverse_ramp = true;

    let sampler = PaletteSampler::from_config(&cfg.color).expect("sampler");
    let resolved = chromoth_core::resolve_riso_drums(&cfg.riso, &sampler.ramp_u8);
    assert!(resolved[0].enabled);
    assert!(!resolved[1].enabled);
    assert!(resolved[2].enabled);
    assert_eq!(resolved[0].color, [30, 190, 240]);
    assert_eq!(resolved[2].color, [250, 200, 30]);
    assert_eq!(resolved[0].name, "Swatch 1 (#1EBEF0)");
    assert_eq!(resolved[2].name, "Swatch 5 (#FAC81E)");

    // CycleMismatch with depth=5 wraps base colors after reverse
    cfg.color.ramp_behavior = RampBehavior::CycleMismatch;
    let sampler_cyc = PaletteSampler::from_config(&cfg.color).expect("cycle sampler");
    assert_eq!(sampler_cyc.ramp_u8.len(), 5);
    assert_eq!(sampler_cyc.ramp_u8[0], [30, 190, 240]);
    assert_eq!(sampler_cyc.ramp_u8[4], [30, 190, 240]);

    // Exact integer rational interpolation parity (3 -> 0 across depth 7 at index 5: 3*1/6 = 0.5 -> rounds half up to 1)
    let mut rational_cfg = PipelineConfig::default();
    rational_cfg.color.custom_colors = Some(vec![[3, 0, 0], [0, 0, 0]]);
    rational_cfg.color.depth = 7;
    rational_cfg.color.mode = QuantizeMode::LuminanceRamp;
    rational_cfg.color.ramp_behavior = RampBehavior::Interpolate;
    let sampler_rat = PaletteSampler::from_config(&rational_cfg.color).expect("rational sampler");
    assert_eq!(
        sampler_rat.ramp_u8,
        vec![[3, 0, 0], [3, 0, 0], [2, 0, 0], [2, 0, 0], [1, 0, 0], [1, 0, 0], [0, 0, 0]]
    );

    // Equal-contrast tie on Obsidian with 1 auto drum deterministically picks FIRST candidate (red)
    let mut tie_cfg = PipelineConfig::default();
    tie_cfg.mode = RenderMode::Risograph;
    tie_cfg.riso.paper_stock = RisoPaperStock::Obsidian;
    tie_cfg.riso.sync_palette = true;
    tie_cfg.riso.drums[1].enabled = false;
    tie_cfg.riso.drums[2].enabled = false;
    let tie_res = chromoth_core::resolve_riso_drums(
        &tie_cfg.riso,
        &[[255, 0, 0], [0, 255, 0], [0, 0, 255]],
    );
    assert_eq!(tie_res[0].color, [255, 0, 0]);

    // Duplicate pinned RGBs are muted & 5th+ overflow drums are explicitly muted
    let mut dup_cfg = PipelineConfig::default();
    dup_cfg.mode = RenderMode::Risograph;
    dup_cfg.riso.paper_stock = RisoPaperStock::Obsidian;
    dup_cfg.riso.sync_palette = true;
    dup_cfg.riso.drums.push(dup_cfg.riso.drums[0].clone());
    dup_cfg.riso.drums[3].id = "drum_4".into();
    dup_cfg.riso.drums.push(dup_cfg.riso.drums[0].clone());
    dup_cfg.riso.drums[4].id = "drum_5".into();
    dup_cfg.riso.drums[0].palette_slot = Some(1);
    dup_cfg.riso.drums[1].palette_slot = Some(1); // duplicate pin -> must mute!
    let dup_res = chromoth_core::resolve_riso_drums(
        &dup_cfg.riso,
        &[[0, 0, 0], [20, 220, 120], [40, 140, 255], [255, 210, 40]],
    );
    assert!(dup_res[0].enabled);
    assert!(!dup_res[1].enabled, "duplicate pinned RGB must be muted");
    assert!(dup_res[2].enabled);
    assert!(dup_res[3].enabled);
    assert!(!dup_res[4].enabled, "5th enabled drum must not bypass palette sync");
}

#[test]
fn riso_short_and_odd_loops_close_and_svg_honors_audio_and_dark_blend() {
    use chromoth_core::{
        export_riso_plates_to_svg_with_context, AnimatableParam, AudioBand, AudioFrameEnvelope,
        Modulator, ModulatorSource, ModulatorTarget,
    };

    let sample = generate_sample_image(64, 48);

    // 1. Short (12f) and odd (25f) loops close seamlessly at f and f + total_frames
    for total in [12u32, 25u32] {
        let mut cfg = PipelineConfig::default();
        cfg.mode = RenderMode::Risograph;
        cfg.timeline.total_frames = total;
        cfg.riso.misreg_drift = 3.5;
        cfg.riso.step_frames = 2;
        cfg.temporal.enabled = true;
        let f0 = render_frame_at_time(&sample, &cfg, &[], 0, None).unwrap();
        let f_wrap = render_frame_at_time(&sample, &cfg, &[], total, None).unwrap();
        assert_eq!(f0.frame.rgba, f_wrap.frame.rgba, "loop len {total} must wrap cleanly");
    }

    // 2. Audio-reactive modulator changes Riso SVG plates & dark paper emits screen blend mode
    let mut audio_cfg = PipelineConfig::default();
    audio_cfg.mode = RenderMode::Risograph;
    audio_cfg.riso.paper_stock = RisoPaperStock::Obsidian;
    audio_cfg.riso.sync_palette = true;
    audio_cfg.color.custom_colors = Some(vec![[0, 0, 0], [30, 220, 140], [255, 190, 40]]);
    audio_cfg.color.depth = 3;
    audio_cfg.timeline.modulators = vec![Modulator {
        id: "m_bright".into(),
        enabled: true,
        source: ModulatorSource::Audio {
            band: AudioBand::Bass,
            gain: 2.0,
            smooth: 0.0,
        },
        target: ModulatorTarget::Param {
            param: AnimatableParam::Brightness,
        },
        depth: 0.5,
        bias: 0.0,
    }];
    let quiet = vec![AudioFrameEnvelope { rms: 0.0, bass: 0.0, mid: 0.0, treble: 0.0 }; 4];
    let loud = vec![AudioFrameEnvelope { rms: 1.0, bass: 1.0, mid: 1.0, treble: 1.0 }; 4];
    let svg_quiet = export_riso_plates_to_svg_with_context(
        &sample,
        &audio_cfg,
        &[],
        1,
        Some(&quiet),
        false,
        2,
    )
    .expect("quiet svg");
    let svg_loud = export_riso_plates_to_svg_with_context(
        &sample,
        &audio_cfg,
        &[],
        1,
        Some(&loud),
        false,
        2,
    )
    .expect("loud svg");
    assert!(svg_quiet.svg.contains("mix-blend-mode:screen"));
    assert_ne!(svg_quiet.svg, svg_loud.svg);
}

#[test]
fn chromoth_schema_presets_and_v1_config_backwards_compatibility() {
    let schema = engine_schema_json();
    assert_eq!(schema["app"], "Chromoth");
    assert!(schema["renderModes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m == "risograph"));
    assert!(schema["effectKinds"]
        .as_array()
        .unwrap()
        .iter()
        .any(|k| k == "ink_bleed"));
    assert!(schema["effectKinds"]
        .as_array()
        .unwrap()
        .iter()
        .any(|k| k == "copyscan"));

    // Verify all built-in presets (including new Phase 1 presets) render cleanly
    let sample = generate_sample_image(64, 48);
    let presets = builtin_presets();
    assert!(presets.iter().any(|p| p.id == "builtin_chromoth_riso_3drum"));
    for preset in &presets {
        let out = render_frame(&sample, &preset.config, None).expect("preset render");
        assert_eq!(out.frame.width, 64);
    }

    // Legacy v1 config JSON lacking `riso` and `compositor` fields deserializes cleanly
    let legacy_json = json!({
        "version": 1,
        "mode": "dither",
        "preAdjust": { "brightness": 0.0, "contrast": 0.0, "gamma": 1.0, "saturation": 0.0, "invert": false },
        "algorithm": {
            "id": "atkinson", "scale": 2, "cellSize": 4.0, "threshold": 0.0,
            "diffusionStrength": 1.0, "serpentine": true, "patternSpread": 0.85
        },
        "color": {
            "paletteId": "monochrome_1bit", "customColors": null, "depth": 2,
            "mode": "luminance_ramp", "preserveAlpha": true
        }
    });
    let parsed: PipelineConfig =
        serde_json::from_value(legacy_json).expect("v1 config backwards compat");
    assert_eq!(parsed.riso.drums.len(), 3);
    assert_eq!(parsed.compositor.opacity, 1.0);

    // Patching riso + compositor via RFC 7396 merge patch works cleanly
    let patched = apply_config_patch(
        &parsed,
        &json!({
            "mode": "risograph",
            "riso": { "paperStock": "newsprint", "paperGrain": 0.5 },
            "compositor": { "blend": "overlay", "opacity": 0.8, "mask": "highlights" }
        }),
    )
    .expect("patch riso + compositor");
    assert_eq!(patched.mode, RenderMode::Risograph);
    assert_eq!(patched.riso.paper_stock, RisoPaperStock::Newsprint);
    assert_eq!(patched.compositor.blend, CompositorBlend::Overlay);
    assert_eq!(patched.compositor.mask, CompositorMask::Highlights);

    // Project save/load roundtrip preserves riso & compositor
    let bytes = save_project_bytes(&sample, "test.png", &patched, None).unwrap();
    let loaded = load_project_bytes(&bytes).unwrap();
    assert_eq!(loaded.config.mode, RenderMode::Risograph);
    assert_eq!(loaded.config.compositor.blend, CompositorBlend::Overlay);
    let _ = EffectLayer {
        id: "ok".into(),
        enabled: true,
                        mix: 1.0,
        params: EffectParams::Copyscan {
            contrast: 0.5,
            toner_noise: 0.4,
            streaks: 0.3,
            vignette: 0.2,
            speckle: 0.2,
            flicker: 0.4,
            step_frames: 2,
        },
    };
}

#[test]
fn print_boil_and_riso_drum_drift_animate_and_loop_over_48_frames() {
    let sample = generate_sample_image(96, 72);
    let mut cfg = PipelineConfig::default();
    cfg.mode = RenderMode::Risograph;
    cfg.riso.misreg_drift = 3.0;
    cfg.riso.step_frames = 2;
    cfg.effect_stack = vec![
        build_effect_layer("ink_bleed", "fx_b".into(), None).unwrap(),
        build_effect_layer("copyscan", "fx_c".into(), None).unwrap(),
    ];

    let f0 = render_frame_at_time(&sample, &cfg, &[], 0, None).unwrap();
    let f1 = render_frame_at_time(&sample, &cfg, &[], 1, None).unwrap();
    let f2 = render_frame_at_time(&sample, &cfg, &[], 2, None).unwrap();
    let f48 = render_frame_at_time(&sample, &cfg, &[], 48, None).unwrap();

    // On-2s cadence: frame 0 and 1 match, frame 2 steps, frame 48 loops back to frame 0
    assert_eq!(f0.frame.rgba, f1.frame.rgba);
    assert_ne!(f0.frame.rgba, f2.frame.rgba);
    assert_eq!(f0.frame.rgba, f48.frame.rgba);
}

#[test]
fn print_marks_bleed_and_japanese_tonbo_raster_and_svg() {
    let trim_w = 120u32;
    let trim_h = 80u32;

    // 1. compute_print_sheet_layout exact math at 300 DPI, 3mm bleed
    for style in [CropMarkStyle::Standard, CropMarkStyle::JapaneseTonbo] {
        let marks = PrintMarksConfig {
            crop_marks: style,
            bleed_mm: 3.0,
            dpi: 300.0,
            registration_marks: true,
            show_trim_box: true,
            paper_color: None,
        };
        let layout = compute_print_sheet_layout(trim_w, trim_h, &marks);
        assert_eq!(layout.bleed_px, 35);
        assert_eq!(layout.slug_px, 118);
        assert_eq!(layout.total_w, trim_w as usize + 2 * (35 + 118));
        assert_eq!(layout.total_h, trim_h as usize + 2 * (35 + 118));
        assert_eq!(layout.trim_x0, 35 + 118);
        assert_eq!(layout.trim_y0, 35 + 118);
    }

    // 2. Raster apply_print_marks_to_frame + export_image_to_path_with_marks
    // Use distinct solid border colors so edge mirroring into bleed is unmistakable
    let mut artwork = ImageFrame::new(trim_w, trim_h, vec![0u8; (trim_w * trim_h * 4) as usize]).unwrap();
    for y in 0..trim_h {
        for x in 0..trim_w {
            let i = ((y * trim_w + x) * 4) as usize;
            let rgb = if x < 16 {
                [215, 45, 55]
            } else if x >= trim_w - 16 {
                [35, 110, 220]
            } else {
                [235, 210, 90]
            };
            artwork.rgba[i] = rgb[0];
            artwork.rgba[i + 1] = rgb[1];
            artwork.rgba[i + 2] = rgb[2];
            artwork.rgba[i + 3] = 255;
        }
    }

    let tonbo_marks = PrintMarksConfig {
        crop_marks: CropMarkStyle::JapaneseTonbo,
        bleed_mm: 3.0,
        dpi: 300.0,
        registration_marks: true,
        show_trim_box: true,
        paper_color: None,
    };
    let layout = compute_print_sheet_layout(trim_w, trim_h, &tonbo_marks);
    let sheet = apply_print_marks_to_frame(&artwork, &tonbo_marks).unwrap();
    assert_eq!(sheet.width as usize, layout.total_w);
    assert_eq!(sheet.height as usize, layout.total_h);

    // Check left bleed zone mirrors the left red border (16px wide) and yellow interior beyond 16px,
    // and right bleed mirrors the right blue border
    let mid_y = layout.trim_y0 + (trim_h as usize) / 2;
    let left_bleed_near = layout.trim_x0 - 4; // mirrors to x=3 (red border)
    let left_bleed_far = layout.trim_x0 - 20; // mirrors to x=19 (yellow interior)
    let right_bleed_near = layout.trim_x0 + trim_w as usize + 4; // mirrors to x=trim_w-5 (blue border)
    let lb_i = (mid_y * sheet.width as usize + left_bleed_near) * 4;
    let lbf_i = (mid_y * sheet.width as usize + left_bleed_far) * 4;
    let rb_i = (mid_y * sheet.width as usize + right_bleed_near) * 4;
    assert_eq!(
        &sheet.rgba[lb_i..lb_i + 3],
        &[215, 45, 55],
        "Near left bleed zone should mirror left edge color"
    );
    assert_eq!(
        &sheet.rgba[lbf_i..lbf_i + 3],
        &[235, 210, 90],
        "Outer left bleed zone should mirror interior color beyond border width"
    );
    assert_eq!(
        &sheet.rgba[rb_i..rb_i + 3],
        &[35, 110, 220],
        "Near right bleed zone should mirror right edge color"
    );

    // Check dark crop marks exist in the slug margin (outside the bleed box)
    let mut dark_slug_pixels = 0usize;
    for y in 0..sheet.height as usize {
        for x in 0..sheet.width as usize {
            let in_bleed = x >= layout.bleed_x0
                && x < layout.bleed_x0 + layout.bleed_w
                && y >= layout.bleed_y0
                && y < layout.bleed_y0 + layout.bleed_h;
            if !in_bleed {
                let i = (y * sheet.width as usize + x) * 4;
                if sheet.rgba[i] < 40 && sheet.rgba[i + 1] < 40 && sheet.rgba[i + 2] < 40 {
                    dark_slug_pixels += 1;
                }
            }
        }
    }
    assert!(
        dark_slug_pixels > 200,
        "Expected dark tonbo/registration marks in slug margin, found {dark_slug_pixels}"
    );

    // Export PNG with print marks and verify decoded dimensions match sheet
    let tmp_png = std::env::temp_dir().join(format!(
        "chromoth_print_marks_{}.png",
        std::process::id()
    ));
    let (bytes_written, final_w, final_h) =
        export_image_to_path_with_marks(&artwork, &tmp_png, ExportFormat::Png, 1, Some(&tonbo_marks))
            .unwrap();
    assert!(bytes_written > 0);
    assert_eq!(final_w as usize, layout.total_w);
    assert_eq!(final_h as usize, layout.total_h);
    let png_bytes = std::fs::read(&tmp_png).unwrap();
    let _ = std::fs::remove_file(&tmp_png);
    let decoded = decode_image_bytes(&png_bytes).unwrap();
    assert_eq!(decoded.width, final_w);
    assert_eq!(decoded.height, final_h);

    // 3. SVG Risograph export with JapaneseTonbo + Standard + legacy compatibility
    let riso_src = generate_sample_image(80, 60);
    let mut riso_cfg = PipelineConfig::default();
    riso_cfg.mode = RenderMode::Risograph;

    let svg_tonbo = export_riso_plates_to_svg_with_print_marks(
        &riso_src,
        &riso_cfg,
        &[],
        0,
        None,
        &tonbo_marks,
        2,
    )
    .unwrap();
    assert!(svg_tonbo.layer_count >= 1);
    assert!(svg_tonbo.svg.contains(r#"data-bleed-mm="3.00""#));
    assert!(svg_tonbo.svg.contains(r#"data-dpi="300""#));
    assert!(svg_tonbo.svg.contains(r#"data-trim-box="#));
    assert!(svg_tonbo.svg.contains(r#"data-style="japanese_tonbo""#));
    assert!(svg_tonbo.svg.contains(r#"<g id="crop_marks""#));
    assert!(svg_tonbo.svg.contains(r#"<g id="registration_marks""#));
    assert!(svg_tonbo.svg.contains(r#"<g id="trim_box""#));
    assert!(svg_tonbo.svg.contains(r#"<g id="drum_"#));

    let std_marks = PrintMarksConfig {
        crop_marks: CropMarkStyle::Standard,
        bleed_mm: 5.0,
        dpi: 150.0,
        registration_marks: true,
        show_trim_box: false,
        paper_color: None,
    };
    let std_layout = compute_print_sheet_layout(riso_src.width, riso_src.height, &std_marks);
    let svg_std = export_riso_plates_to_svg_with_print_marks(
        &riso_src,
        &riso_cfg,
        &[],
        0,
        None,
        &std_marks,
        2,
    )
    .unwrap();
    assert!(svg_std
        .svg
        .contains(&format!(r#"width="{}" height="{}""#, std_layout.total_w, std_layout.total_h)));
    assert!(svg_std.svg.contains(r#"data-bleed-mm="5.00""#));
    assert!(svg_std.svg.contains(r#"data-dpi="150""#));
    assert!(svg_std.svg.contains(r#"data-style="standard""#));

    // Legacy export_riso_plates_to_svg compatibility
    let legacy_svg = export_riso_plates_to_svg(&riso_src, &riso_cfg, true, 2).unwrap();
    assert!(legacy_svg.svg.contains(r#"<g id="registration_marks""#));
}
