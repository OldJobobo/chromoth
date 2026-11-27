use chromoth_core::{
    builtin_palettes, export_palette_bytes, export_palettes_zip_bytes, extract_palette,
    generate_sample_image, import_palette_bytes, render_frame_with_palettes, ImageFrame, Palette,
    PaletteExtractionMethod, PaletteFileFormat, PipelineConfig, QuantizeMode, RampBehavior,
};

#[test]
fn palette_io_roundtrips_json_hex_gpl_and_zip() {
    let original = Palette {
        id: "user_neon_test".into(),
        name: "Neon Test".into(),
        category: "Custom".into(),
        colors: vec![[10, 12, 16], [200, 255, 61], [255, 92, 108], [244, 245, 242]],
        builtin: false,
    };

    for (fmt, filename) in [
        (PaletteFileFormat::Json, "neon-test.json"),
        (PaletteFileFormat::Hex, "neon-test.hex"),
        (PaletteFileFormat::Gpl, "neon-test.gpl"),
    ] {
        let bytes = export_palette_bytes(&original, fmt).unwrap();
        let report = import_palette_bytes(filename, &bytes).unwrap();
        assert_eq!(report.palettes.len(), 1);
        assert_eq!(report.palettes[0].colors, original.colors);
        assert!(!report.palettes[0].builtin);
    }

    // Bulk ZIP export & re-import
    let second = builtin_palettes()[3].clone();
    let zip_bytes = export_palettes_zip_bytes(&[original.clone(), second.clone()]).unwrap();
    let zip_report = import_palette_bytes("pack.zip", &zip_bytes).unwrap();
    assert_eq!(zip_report.palettes.len(), 2);
    assert_eq!(zip_report.palettes[0].colors, original.colors);
    assert_eq!(zip_report.palettes[1].colors, second.colors);
}

#[test]
fn palette_json_accepts_bare_hex_array_and_rgb_triples() {
    let bare = br##"["#000000", "#ff004d", "#fff1e8"]"##;
    let rep = import_palette_bytes("lospec.json", bare).unwrap();
    assert_eq!(rep.palettes.len(), 1);
    assert_eq!(rep.palettes[0].colors, vec![[0, 0, 0], [255, 0, 77], [255, 241, 232]]);

    let rgb_obj = br#"{"name":"Triples","colors":[[1,2,3],[250,240,230]]}"#;
    let rep2 = import_palette_bytes("triples.json", rgb_obj).unwrap();
    assert_eq!(rep2.palettes[0].name, "Triples");
    assert_eq!(rep2.palettes[0].colors, vec![[1, 2, 3], [250, 240, 230]]);
}

#[test]
fn extractors_produce_sorted_palettes_for_all_methods() {
    let sample = generate_sample_image(160, 120);
    for method in [
        PaletteExtractionMethod::OklabKMeans,
        PaletteExtractionMethod::MedianCut,
        PaletteExtractionMethod::RetroContrast,
    ] {
        let colors = extract_palette(&sample, 6, method).unwrap();
        assert_eq!(colors.len(), 6, "method {:?} count mismatch", method);
        // Verify sorted dark-to-light
        for win in colors.windows(2) {
            let l0 = 0.2126 * win[0][0] as f32 + 0.7152 * win[0][1] as f32 + 0.0722 * win[0][2] as f32;
            let l1 = 0.2126 * win[1][0] as f32 + 0.7152 * win[1][1] as f32 + 0.0722 * win[1][2] as f32;
            assert!(l0 <= l1 + 0.01, "Colors not sorted by luminance for {:?}", method);
        }
    }
}

#[test]
fn cycle_mismatch_and_reverse_ramp_work_with_custom_palettes() {
    // 4-pixel horizontal gradient from black to white
    let frame = ImageFrame::new(
        4,
        1,
        vec![
            0, 0, 0, 255,
            85, 85, 85, 255,
            170, 170, 170, 255,
            255, 255, 255, 255,
        ],
    )
    .unwrap();

    let custom = Palette {
        id: "user_duo".into(),
        name: "Duo".into(),
        category: "User".into(),
        colors: vec![[10, 20, 30], [200, 210, 220]],
        builtin: false,
    };

    let mut cfg = PipelineConfig::default();
    cfg.algorithm.scale = 1;
    cfg.algorithm.diffusion_strength = 0.0;
    cfg.color.palette_id = custom.id.clone();
    cfg.color.mode = QuantizeMode::LuminanceRamp;
    cfg.color.depth = 4;
    cfg.color.ramp_behavior = RampBehavior::CycleMismatch;

    let out = render_frame_with_palettes(&frame, &cfg, &[custom.clone()], None).unwrap();
    // With CycleMismatch on a 2-color palette at depth 4, ramp is [c0, c1, c0, c1]
    assert_eq!(&out.frame.rgba[0..3], &[10, 20, 30]);
    assert_eq!(&out.frame.rgba[4..7], &[200, 210, 220]);
    assert_eq!(&out.frame.rgba[8..11], &[10, 20, 30]);
    assert_eq!(&out.frame.rgba[12..15], &[200, 210, 220]);

    // Reverse ramp flips it to [c1, c0, c1, c0]
    cfg.color.reverse_ramp = true;
    let out_rev = render_frame_with_palettes(&frame, &cfg, &[custom], None).unwrap();
    assert_eq!(&out_rev.frame.rgba[0..3], &[200, 210, 220]);
    assert_eq!(&out_rev.frame.rgba[4..7], &[10, 20, 30]);
}

#[test]
fn imports_omarchy_colors_toml_with_parent_dir_name_and_dedup() {
    let toml = r##"
accent = "#7B534E"
cursor = "#FF6B4A"
foreground = "#D9AFA7"
background = "#000000"
selection_foreground = "#000000"
selection_background = "#4A2C2C"

color0 = "#000000"
color1 = "#E07B5F"
color2 = "#7B534E"
color3 = "#C45A3F"
color7 = "#D9AFA7"
color8 = "#4A2C2C"
color9 = "#FF6B4A"
"##;
    let rep = import_palette_bytes("/themes/blood-moon/colors.toml", toml.as_bytes()).unwrap();
    assert_eq!(rep.palettes.len(), 1);
    let p = &rep.palettes[0];
    assert_eq!(p.name, "Blood Moon");
    assert_eq!(p.category, "Omarchy");
    // Exact duplicates removed: 7 distinct colors sorted dark-to-light
    assert_eq!(p.colors.len(), 7);
    assert_eq!(p.colors[0], [0, 0, 0]);
    assert_eq!(*p.colors.last().unwrap(), [0xD9, 0xAF, 0xA7]);
}

#[test]
fn imports_base16_and_base24_yaml_in_tinted_and_legacy_formats() {
    let tinted_b24 = r##"
system: "base24"
name: "0x96f"
author: "Test"
variant: "dark"
palette:
  base00: "#262427"
  base01: "#3b393c"
  base05: "#fcfcfc"
  base08: "#ff7272"
  base10: "#1e1d1f"
  base11: "#0f0e10"
  base17: "#aea3e6"
"##;
    let rep24 = import_palette_bytes("0x96f.yaml", tinted_b24.as_bytes()).unwrap();
    assert_eq!(rep24.palettes[0].name, "0x96f");
    assert_eq!(rep24.palettes[0].category, "Base24");
    assert_eq!(rep24.palettes[0].colors.len(), 7);
    assert_eq!(rep24.palettes[0].colors[0], [0x0f, 0x0e, 0x10]);

    let legacy_b16 = r##"
scheme: "Ammo Crate"
author: "OldJobobo"
# comment
base00: "#10130e" # Ammo Night
base03: "3b4134"  # unprefixed hex with inline comment
base07: "#f1efe3"
base0B: "#7b8d52"
"##;
    let rep16 = import_palette_bytes("base16-ammo-crate.yml", legacy_b16.as_bytes()).unwrap();
    assert_eq!(rep16.palettes[0].name, "Ammo Crate");
    assert_eq!(rep16.palettes[0].category, "Base16");
    assert_eq!(rep16.palettes[0].colors.len(), 4);
    assert_eq!(rep16.palettes[0].colors[0], [0x10, 0x13, 0x0e]);
    assert_eq!(rep16.palettes[0].colors[3], [0xf1, 0xef, 0xe3]);
}
