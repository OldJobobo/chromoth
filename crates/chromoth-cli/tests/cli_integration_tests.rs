use std::path::PathBuf;
use std::process::Command;

fn cli_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_chromoth"))
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "chromoth_cli_test_{}_{}",
        name,
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn cli_rejects_unknown_palette_and_unknown_format() {
    let dir = temp_dir("invalid_args");
    let out = dir.join("out.png");

    let bad_pal = Command::new(cli_bin())
        .args([
            "render",
            "sample",
            "--palette",
            "definitely_not_a_real_palette_xyz",
            "-o",
        ])
        .arg(&out)
        .output()
        .expect("run chromoth");
    assert!(
        !bad_pal.status.success(),
        "unknown palette must exit non-zero"
    );

    let bad_fmt = Command::new(cli_bin())
        .args(["render", "sample", "--format", "tiff", "-o"])
        .arg(dir.join("out.tiff"))
        .output()
        .expect("run chromoth");
    assert!(
        !bad_fmt.status.success(),
        "unknown output format must exit non-zero"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cli_batch_disambiguates_colliding_names_and_exits_nonzero_on_failure() {
    let dir = temp_dir("batch");
    let sub_a = dir.join("a");
    let sub_b = dir.join("b");
    let out_dir = dir.join("out");
    std::fs::create_dir_all(&sub_a).unwrap();
    std::fs::create_dir_all(&sub_b).unwrap();

    // Generate three inputs: two identical "hero.png" plus an existing "hero-2.png"
    let sub_c = dir.join("c");
    std::fs::create_dir_all(&sub_c).unwrap();
    let img_a = sub_a.join("hero.png");
    let img_b = sub_b.join("hero.png");
    let img_c = sub_c.join("hero-2.png");
    for dst in [&img_a, &img_b, &img_c] {
        let st = Command::new(cli_bin())
            .args(["render", "sample", "-o"])
            .arg(dst)
            .status()
            .expect("render sample");
        assert!(st.success());
    }

    let ok_batch = Command::new(cli_bin())
        .arg("batch")
        .arg("--out-dir")
        .arg(&out_dir)
        .arg(&img_a)
        .arg(&img_b)
        .arg(&img_c)
        .output()
        .expect("run batch");
    assert!(
        ok_batch.status.success(),
        "valid batch should succeed: {}",
        String::from_utf8_lossy(&ok_batch.stderr)
    );
    let png_outputs: Vec<_> = std::fs::read_dir(&out_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("png"))
        .collect();
    assert_eq!(
        png_outputs.len(),
        3,
        "all 3 batch inputs (hero, hero, hero-2) must produce 3 distinct output files"
    );
    assert!(out_dir.join("hero-chromoth.png").exists());
    assert!(out_dir.join("hero-2-chromoth.png").exists());
    assert!(out_dir.join("hero-2-2-chromoth.png").exists());

    let fail_batch = Command::new(cli_bin())
        .arg("batch")
        .arg("--out-dir")
        .arg(&out_dir)
        .arg(dir.join("does-not-exist.png"))
        .output()
        .expect("run failing batch");
    assert!(
        !fail_batch.status.success(),
        "batch with failed inputs must exit non-zero"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cli_svg_output_is_deterministic_and_list_presets_filters_category() {
    let dir = temp_dir("svg_det");
    let s1 = dir.join("a.svg");
    let s2 = dir.join("b.svg");

    for dst in [&s1, &s2] {
        let st = Command::new(cli_bin())
            .args(["render", "sample", "--format", "svg-black", "-o"])
            .arg(dst)
            .status()
            .expect("render svg");
        assert!(st.success());
    }
    let b1 = std::fs::read(&s1).unwrap();
    let b2 = std::fs::read(&s2).unwrap();
    assert_eq!(b1, b2, "SVG trace output must be byte-reproducible");

    let list_out = Command::new(cli_bin())
        .args(["list", "presets", "--category", "Print", "--json"])
        .output()
        .expect("list presets");
    assert!(list_out.status.success());
    let arr: Vec<serde_json::Value> = serde_json::from_slice(&list_out.stdout).unwrap();
    assert!(!arr.is_empty());
    assert!(arr.iter().all(|v| v["category"]
        .as_str()
        .unwrap_or("")
        .to_ascii_lowercase()
        .contains("print")));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cli_batch_supports_palette_flag_for_riso_svg_plates() {
    let dir = temp_dir("batch_riso_palette");
    let img = dir.join("sample.png");
    let pal = dir.join("custom.hex");
    let out_dir = dir.join("out");

    std::fs::write(&pal, "000000\n14dc78\n288cff\nffd228\n").unwrap();
    let mk = Command::new(cli_bin())
        .args(["render", "sample", "-o"])
        .arg(&img)
        .status()
        .expect("render sample");
    assert!(mk.success());

    let batch = Command::new(cli_bin())
        .env("XDG_CONFIG_HOME", dir.join("xdg_empty"))
        .arg("batch")
        .arg("--out-dir")
        .arg(&out_dir)
        .arg("--format")
        .arg("svg-riso")
        .arg("--palette")
        .arg(&pal)
        .arg("--patch")
        .arg(r#"{"mode":"risograph","riso":{"paperStock":"obsidian","syncPalette":true}}"#)
        .arg(&img)
        .output()
        .expect("run batch with palette");
    assert!(
        batch.status.success(),
        "batch --palette svg-riso failed: {}",
        String::from_utf8_lossy(&batch.stderr)
    );
    let svg = std::fs::read_to_string(out_dir.join("sample-riso-plates.svg")).unwrap();
    assert!(
        svg.contains("#14dc78") || svg.contains("#288cff") || svg.contains("#ffd228"),
        "expected custom palette hex in batch Riso SVG plates"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cli_batch_never_overwrites_input_file_and_explicit_palette_file_beats_saved_id() {
    let dir = temp_dir("batch_safe_and_pal_precedence");
    let xdg = dir.join("xdg");
    let store_dir = xdg.join("studio.chromoth.app");
    std::fs::create_dir_all(&store_dir).unwrap();

    // 1. Seed a saved desktop palette with ID "user_custom" using bright red
    std::fs::write(
        store_dir.join("palettes.json"),
        r#"[{"id":"user_custom","name":"Custom","category":"User","colors":[[0,0,0],[255,0,0]],"builtin":false}]"#,
    )
    .unwrap();

    // Create an explicit palette file named "custom.hex" (same generated ID "user_custom") with bright green
    let pal_file = dir.join("custom.hex");
    std::fs::write(&pal_file, "000000\n00ff88\n").unwrap();

    let svg_out = dir.join("override.svg");
    let render = Command::new(cli_bin())
        .env("XDG_CONFIG_HOME", &xdg)
        .args([
            "render",
            "sample",
            "--format",
            "svg-riso",
            "--palette",
        ])
        .arg(&pal_file)
        .args([
            "--patch",
            r#"{"mode":"risograph","riso":{"paperStock":"obsidian","syncPalette":true}}"#,
            "-o",
        ])
        .arg(&svg_out)
        .output()
        .expect("render with explicit file palette");
    assert!(render.status.success(), "{}", String::from_utf8_lossy(&render.stderr));
    let svg_text = std::fs::read_to_string(&svg_out).unwrap();
    assert!(
        svg_text.contains("#00ff88"),
        "explicit --palette FILE must override saved desktop palette with same ID"
    );
    assert!(!svg_text.contains("#ff0000"));

    // 2. Batch exporting into input directory with `photo.png` and `photo-chromoth.png` must NOT overwrite either input
    let work_dir = dir.join("inplace");
    std::fs::create_dir_all(&work_dir).unwrap();
    let p1 = work_dir.join("photo.png");
    let p2 = work_dir.join("photo-chromoth.png");
    for dst in [&p1, &p2] {
        assert!(Command::new(cli_bin())
            .env("XDG_CONFIG_HOME", &xdg)
            .args(["render", "sample", "-o"])
            .arg(dst)
            .status()
            .unwrap()
            .success());
    }
    let orig_p2_bytes = std::fs::read(&p2).unwrap();
    let batch = Command::new(cli_bin())
        .env("XDG_CONFIG_HOME", &xdg)
        .arg("batch")
        .arg("--out-dir")
        .arg(&work_dir)
        .arg("--palette")
        .arg("pico_studio")
        .arg(&p1)
        .arg(&p2)
        .output()
        .expect("run in-place batch");
    assert!(batch.status.success(), "{}", String::from_utf8_lossy(&batch.stderr));
    assert_eq!(
        std::fs::read(&p2).unwrap(),
        orig_p2_bytes,
        "batch must never overwrite an existing input file"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cli_rejects_path_collisions_nan_flags_and_preserves_existing_mp4_and_feedback_parity() {
    let dir = std::env::temp_dir().join(format!("chromoth_cli_v020_hardening_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // Seed a real PNG source
    let src_png = dir.join("input.png");
    assert!(Command::new(cli_bin())
        .args(["render", "sample", "-o"])
        .arg(&src_png)
        .status()
        .unwrap()
        .success());
    let orig_src_bytes = std::fs::read(&src_png).unwrap();

    // 1. `render` refusing to overwrite its own input file
    let self_ow = Command::new(cli_bin())
        .arg("render")
        .arg(&src_png)
        .arg("-o")
        .arg(&src_png)
        .output()
        .unwrap();
    assert!(!self_ow.status.success(), "render must refuse overwriting input");
    assert_eq!(std::fs::read(&src_png).unwrap(), orig_src_bytes);

    // 2. Non-finite `--brightness NaN` must fail cleanly
    let nan_out = dir.join("nan.png");
    let nan_cmd = Command::new(cli_bin())
        .args(["render", "sample", "--brightness=NaN", "-o"])
        .arg(&nan_out)
        .output()
        .unwrap();
    assert!(!nan_cmd.status.success(), "--brightness NaN must be rejected");
    assert!(!nan_out.exists());

    // 3. `render-loop` rejects colliding --output and --project-out
    let collide_mp4 = dir.join("collide.mp4");
    std::fs::write(&collide_mp4, b"EXISTING_MP4_DATA").unwrap();
    let collide_cmd = Command::new(cli_bin())
        .args(["render-loop", "sample", "--frames", "2", "-o"])
        .arg(&collide_mp4)
        .arg("--project-out")
        .arg(&collide_mp4)
        .output()
        .unwrap();
    assert!(!collide_cmd.status.success(), "colliding video/project paths must fail");
    assert_eq!(std::fs::read(&collide_mp4).unwrap(), b"EXISTING_MP4_DATA");

    // 4. Failed `render-loop` (invalid x264 preset) must NOT truncate existing MP4
    let fail_cmd = Command::new(cli_bin())
        .args([
            "render-loop",
            "sample",
            "--frames",
            "2",
            "--max-dim",
            "64",
            "--x264-preset",
            "totally_invalid_preset_name",
            "-o",
        ])
        .arg(&collide_mp4)
        .output()
        .unwrap();
    assert!(!fail_cmd.status.success());
    assert_eq!(
        std::fs::read(&collide_mp4).unwrap(),
        b"EXISTING_MP4_DATA",
        "failed render-loop must preserve pre-existing MP4 bytes"
    );

    // 4b. `render-loop` with occupied directory at --project-out must fail WITHOUT replacing existing MP4
    let occupied_proj_dir = dir.join("occupied.chromoth");
    std::fs::create_dir_all(&occupied_proj_dir).unwrap();
    let occ_cmd = Command::new(cli_bin())
        .args(["render-loop", "sample", "--frames", "1", "--max-dim", "64", "-o"])
        .arg(&collide_mp4)
        .arg("--project-out")
        .arg(&occupied_proj_dir)
        .output()
        .unwrap();
    assert!(!occ_cmd.status.success());
    assert_eq!(
        std::fs::read(&collide_mp4).unwrap(),
        b"EXISTING_MP4_DATA",
        "failed --project-out sidecar must not overwrite pre-existing MP4"
    );

    // 4c. Expanded ping-pong schedule exceeding 18,000 frames must be rejected before encoding
    let huge_pp = Command::new(cli_bin())
        .args([
            "render-loop",
            "sample",
            "--frames",
            "9002",
            "--loop-mode",
            "ping_pong",
            "-o",
        ])
        .arg(dir.join("huge_pp.mp4"))
        .output()
        .unwrap();
    assert!(!huge_pp.status.success(), "18,002-frame ping-pong schedule must be rejected");

    // 4d. `batch` with non-finite 1e100 brightness in config file must be rejected cleanly
    let bad_cfg_path = dir.join("bad_1e100.json");
    let mut cfg_json = serde_json::to_value(chromoth_core::PipelineConfig::default()).unwrap();
    cfg_json["preAdjust"]["brightness"] = serde_json::json!(1e100);
    std::fs::write(&bad_cfg_path, cfg_json.to_string()).unwrap();
    let bad_batch = Command::new(cli_bin())
        .args(["batch", "--out-dir"])
        .arg(dir.join("bad_batch_out"))
        .arg("--config")
        .arg(&bad_cfg_path)
        .arg(&src_png)
        .output()
        .unwrap();
    assert!(!bad_batch.status.success(), "batch must reject non-finite 1e100 config");

    // 5. `project render --frame 5` replays feedback history identically to `render_frame_deterministic`
    let fb_proj = dir.join("feedback.chromoth");
    let sample = chromoth_core::generate_sample_image(64, 48);
    let mut fb_cfg = chromoth_core::PipelineConfig::default();
    fb_cfg.effect_stack.push(
        chromoth_core::build_effect_layer("feedback_loop", "fb1".into(), None).unwrap(),
    );
    let pbytes = chromoth_core::save_project_bytes(&sample, "sample.png", &fb_cfg, None).unwrap();
    std::fs::write(&fb_proj, pbytes).unwrap();

    let rendered_cli = dir.join("fb_f5.png");
    let proj_res = Command::new(cli_bin())
        .args(["project", "render"])
        .arg(&fb_proj)
        .args(["--frame", "5", "-o"])
        .arg(&rendered_cli)
        .output()
        .unwrap();
    assert!(proj_res.status.success(), "{}", String::from_utf8_lossy(&proj_res.stderr));
    let cli_img = chromoth_core::decode_image_bytes(&std::fs::read(&rendered_cli).unwrap()).unwrap();
    let expected = chromoth_core::render_frame_deterministic(
        std::slice::from_ref(&sample),
        false,
        &fb_cfg,
        &[],
        None,
        5,
        None,
    )
    .unwrap();
    assert_eq!(
        cli_img.rgba, expected.frame.rgba,
        "CLI project render --frame 5 must match deterministic feedback replay pixel-for-pixel"
    );

    // 6. Ping-pong `render-loop --json` reports both sourceFrames and encodedFrames
    if Command::new("ffmpeg")
        .arg("-version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        let pp_mp4 = dir.join("pingpong.mp4");
        let pp_cmd = Command::new(cli_bin())
            .args([
                "render-loop",
                "sample",
                "--frames",
                "4",
                "--max-dim",
                "64",
                "--loop-mode",
                "ping_pong",
                "--json",
                "-o",
            ])
            .arg(&pp_mp4)
            .output()
            .unwrap();
        assert!(pp_cmd.status.success(), "{}", String::from_utf8_lossy(&pp_cmd.stderr));
        let json: serde_json::Value = serde_json::from_slice(&pp_cmd.stdout).unwrap();
        assert_eq!(json["sourceFrames"], 4);
        assert_eq!(json["encodedFrames"], 6);
        assert_eq!(json["frames"], 6);
    }

    let _ = std::fs::remove_dir_all(&dir);
}
