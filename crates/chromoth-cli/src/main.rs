use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::Instant;

use clap::{Parser, Subcommand};
use chromoth_core::{
    algorithm_registry, apply_config_patch, ascii_charsets, blend_frames_rgba, build_effect_layer,
    build_rawvideo_mp4_ffmpeg_command, builtin_palettes, builtin_presets,
    config_needs_sequential_frames, cv_models_status, decode_image_bytes,
    default_control_socket_path, download_cv_model, effective_loop_blend, encode_png_bytes,
    engine_schema_json, export_frame_to_svg, export_image_to_path,
    export_image_to_path_with_marks, export_palette_bytes, export_plotter_to_svg_with_palettes,
    export_riso_plates_to_svg_with_palettes, export_riso_plates_to_svg_with_print_marks,
    extract_palette, generate_sample_image, get_compute_backend, import_palette_bytes,
    import_preset_bytes, load_project_file, ping_pong_sequence, probe_gpu_backend,
    probe_hw_h264_encoder, read_regular_file_bounded, render_ascii_text, render_frame_at_time,
    render_frame_deterministic, render_frame_profiled, render_frame_with_context,
    render_generator_frame, run_batch_processing, save_project_bytes, seamless_blend_weight,
    set_compute_backend, snap_config_to_seamless_loop, validate_pipeline_config,
    write_bytes_atomic, BatchOutputFormat, BatchResizeMode, ComputeBackend, ControlRequest,
    ControlResponse, CropMarkStyle, CvModelId, ExportFormat, HwEncodeMode, ImageFrame, LoopMode,
    Palette, PaletteExtractionMethod, PaletteFileFormat, PipelineConfig, PrintMarksConfig,
    QuantizeMode, RenderMode, SvgExportMode, VideoFrameContext, MAX_PRESET_FILE_BYTES,
};

const MAX_CLI_ANIM_FRAMES: u32 = 18_000;

fn normalize_path_for_compare(path: &Path) -> PathBuf {
    if let Ok(canon) = std::fs::canonicalize(path) {
        return canon;
    }
    let abs = absolutize_output(path);
    if let (Some(parent), Some(name)) = (abs.parent(), abs.file_name()) {
        if let Ok(canon_parent) = std::fs::canonicalize(parent) {
            return canon_parent.join(name);
        }
    }
    let mut normalized = PathBuf::new();
    for comp in abs.components() {
        match comp {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

fn paths_collide(a: &Path, b: &Path) -> bool {
    normalize_path_for_compare(a) == normalize_path_for_compare(b)
}

fn has_trailing_path_separator(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        path.as_os_str().as_bytes().ends_with(b"/")
    }
    #[cfg(not(unix))]
    {
        let s = path.as_os_str().to_string_lossy();
        s.ends_with('/') || s.ends_with('\\')
    }
}

fn validate_output_file_path(label: &str, path: &Path) -> Result<(), String> {
    if has_trailing_path_separator(path) || path.file_name().is_none() {
        return Err(format!(
            "Invalid {label} path '{}': must be a file path, not a directory",
            path.display()
        ));
    }
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_dir() => Err(format!(
            "Cannot write {label} '{}': destination is a directory",
            path.display()
        )),
        Ok(meta) => {
            if meta.file_type().is_file() {
                if meta.permissions().readonly() {
                    return Err(format!(
                        "Cannot overwrite read-only {label} '{}': permission denied",
                        path.display()
                    ));
                }
                if let Err(e) = std::fs::OpenOptions::new().write(true).open(path) {
                    return Err(format!("Cannot overwrite {label} '{}': {e}", path.display()));
                }
            }
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("Cannot write {label} '{}': {e}", path.display())),
    }
}

/// Stages an output file at a unique sibling path preserving extension and existing Unix
/// permissions, atomically replacing the destination on commit and cleaning up on `Drop`.
struct StagedTempFile {
    dest: PathBuf,
    temp: PathBuf,
    existing_perms: Option<std::fs::Permissions>,
    committed: bool,
}

impl StagedTempFile {
    fn new(dest: &Path) -> Result<Self, String> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);

        validate_output_file_path("output", dest)?;

        let parent = dest
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;

        let existing_perms = std::fs::metadata(dest).ok().map(|m| m.permissions());
        let file_name = dest
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("output.bin");
        let pid = std::process::id();

        for _ in 0..32 {
            let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
            let candidate = parent.join(format!(".chromoth_tmp_{pid}_{seq}_{file_name}"));
            let mut open_opts = std::fs::OpenOptions::new();
            open_opts.write(true).create_new(true);
            #[cfg(unix)]
            if existing_perms.is_some() {
                use std::os::unix::fs::OpenOptionsExt;
                // Stage overwrites privately (0600) so private destinations are never world-readable
                // during export, while still allowing owner write + fsync before final permissions apply.
                open_opts.mode(0o600);
            }
            match open_opts.open(&candidate) {
                Ok(f) => {
                    drop(f);
                    return Ok(Self {
                        dest: dest.to_path_buf(),
                        temp: candidate,
                        existing_perms,
                        committed: false,
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("Failed to stage temporary output file: {e}")),
            }
        }
        Err("Failed to allocate unique temporary output file".into())
    }

    fn temp_path(&self) -> &Path {
        &self.temp
    }

    fn write_bytes(&self, bytes: &[u8]) -> Result<(), String> {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(&self.temp)
            .map_err(|e| format!("Failed to open staged file for {}: {e}", self.dest.display()))?;
        f.write_all(bytes)
            .and_then(|()| f.flush())
            .and_then(|()| f.sync_all())
            .map_err(|e| format!("Failed writing staged file for {}: {e}", self.dest.display()))
    }

    fn sync_and_len(&self) -> Result<u64, String> {
        let f = std::fs::File::open(&self.temp)
            .map_err(|e| format!("Staged output missing for {}: {e}", self.dest.display()))?;
        f.sync_all()
            .map_err(|e| format!("Failed syncing staged output for {}: {e}", self.dest.display()))?;
        let len = f
            .metadata()
            .map_err(|e| format!("Failed reading staged output metadata for {}: {e}", self.dest.display()))?
            .len();
        Ok(len)
    }

    fn apply_existing_permissions(&self) -> Result<(), String> {
        if let Some(perms) = &self.existing_perms {
            std::fs::set_permissions(&self.temp, perms.clone()).map_err(|e| {
                format!(
                    "Failed to preserve permissions on staged output for {}: {e}",
                    self.dest.display()
                )
            })?;
        }
        Ok(())
    }
}

impl Drop for StagedTempFile {
    fn drop(&mut self) {
        if !self.committed {
            let _ = std::fs::remove_file(&self.temp);
        }
    }
}

enum BackupRecord {
    File(PathBuf),
    #[cfg(unix)]
    Symlink(PathBuf),
}

impl BackupRecord {
    fn cleanup(self) {
        match self {
            BackupRecord::File(path) => {
                let _ = std::fs::remove_file(path);
            }
            #[cfg(unix)]
            BackupRecord::Symlink(_) => {}
        }
    }

    fn restore_with<F>(&self, dest: &Path, rename_fn: &mut F) -> Result<(), String>
    where
        F: FnMut(&Path, &Path) -> std::io::Result<()>,
    {
        match self {
            BackupRecord::File(path) => rename_fn(path, dest).map_err(|err| {
                format!(
                    "failed to restore '{}' from surviving backup '{}': {err}",
                    dest.display(),
                    path.display()
                )
            }),
            #[cfg(unix)]
            BackupRecord::Symlink(target) => {
                if let Err(err) = std::fs::remove_file(dest) {
                    return Err(format!(
                        "failed to remove replacement at '{}' while restoring symlink -> '{}': {err}",
                        dest.display(),
                        target.display()
                    ));
                }
                std::os::unix::fs::symlink(target, dest).map_err(|err| {
                    format!(
                        "failed to restore symlink '{}' -> '{}': {err}",
                        dest.display(),
                        target.display()
                    )
                })
            }
        }
    }
}

fn create_sibling_backup(dest: &Path) -> Result<Option<BackupRecord>, String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static BACKUP_COUNTER: AtomicU64 = AtomicU64::new(0);

    let meta = match std::fs::symlink_metadata(dest) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("Cannot inspect '{}': {e}", dest.display())),
    };
    if meta.file_type().is_dir() {
        return Err(format!(
            "Cannot overwrite '{}': destination is a directory",
            dest.display()
        ));
    }

    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = dest
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("output.bin");
    let pid = std::process::id();

    for _ in 0..32 {
        let seq = BACKUP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate = parent.join(format!(".chromoth_bak_{pid}_{seq}_{file_name}"));
        match std::fs::hard_link(dest, &candidate) {
            Ok(()) => return Ok(Some(BackupRecord::File(candidate))),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => {
                #[cfg(unix)]
                if meta.file_type().is_symlink() {
                    let target = std::fs::read_link(dest).map_err(|err| {
                        format!("Failed to read symlink '{}': {err}", dest.display())
                    })?;
                    return Ok(Some(BackupRecord::Symlink(target)));
                }
                if !meta.file_type().is_file() {
                    return Err(format!(
                        "Cannot safely back up non-regular file '{}'",
                        dest.display()
                    ));
                }
                // Fallback when hard_link fails (e.g. EXDEV on bind-mounted file or FAT32): copy bytes privately.
                let mut bak_opts = std::fs::OpenOptions::new();
                bak_opts.write(true).create_new(true);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::OpenOptionsExt;
                    bak_opts.mode(0o600);
                }
                match bak_opts.open(&candidate) {
                    Ok(mut dst) => {
                        let copy_res = (|| -> std::io::Result<()> {
                            let mut src = std::fs::File::open(dest)?;
                            std::io::copy(&mut src, &mut dst)?;
                            dst.flush()?;
                            dst.sync_all()?;
                            dst.set_permissions(meta.permissions())?;
                            Ok(())
                        })();
                        if let Err(err) = copy_res {
                            drop(dst);
                            let _ = std::fs::remove_file(&candidate);
                            return Err(format!(
                                "Failed to back up existing '{}': {err}",
                                dest.display()
                            ));
                        }
                        return Ok(Some(BackupRecord::File(candidate)));
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(e) => {
                        return Err(format!(
                            "Failed to allocate backup file for '{}': {e}",
                            dest.display()
                        ));
                    }
                }
            }
        }
    }
    Err(format!(
        "Failed to allocate unique backup file for '{}'",
        dest.display()
    ))
}

/// Atomically commits a set of staged files with full rollback if any rename fails, so multi-file
/// exports (`render-loop` + `--still-out` + `--project-out`) never leave partial replacements behind.
fn commit_staged_files(staged_files: Vec<StagedTempFile>) -> Result<Vec<u64>, String> {
    commit_staged_files_with_rename(staged_files, |src, dst| std::fs::rename(src, dst))
}

fn commit_staged_files_with_rename<F>(
    staged_files: Vec<StagedTempFile>,
    mut rename_fn: F,
) -> Result<Vec<u64>, String>
where
    F: FnMut(&Path, &Path) -> std::io::Result<()>,
{
    // 1. Preflight every destination and fsync every staged file before touching any destination
    //    (before applying restrictive destination permissions such as 0200 or 0444).
    let mut prepared_sizes = Vec::with_capacity(staged_files.len());
    for staged in &staged_files {
        validate_output_file_path("output", &staged.dest)?;
        prepared_sizes.push(staged.sync_and_len()?);
    }
    for staged in &staged_files {
        staged.apply_existing_permissions()?;
    }

    // 2. Snapshot backups of any pre-existing destinations before moving anything into place.
    let mut backups: Vec<Option<BackupRecord>> = Vec::with_capacity(staged_files.len());
    for staged in &staged_files {
        match create_sibling_backup(&staged.dest) {
            Ok(bak) => backups.push(bak),
            Err(e) => {
                for b in backups.into_iter().flatten() {
                    b.cleanup();
                }
                return Err(e);
            }
        }
    }

    // 3. Commit renames sequentially; if any fails, roll back all earlier committed destinations
    //    and report any failed restoration along with its surviving backup path.
    let mut committed: Vec<(PathBuf, Option<BackupRecord>)> = Vec::with_capacity(staged_files.len());
    let mut iter = staged_files
        .into_iter()
        .zip(backups)
        .zip(prepared_sizes);

    let mut sizes = Vec::with_capacity(committed.capacity());
    while let Some(((mut staged, backup), size)) = iter.next() {
        match rename_fn(&staged.temp, &staged.dest) {
            Ok(()) => {
                staged.committed = true;
                committed.push((staged.dest.clone(), backup));
                sizes.push(size);
            }
            Err(e) => {
                let mut rollback_errors: Vec<String> = Vec::new();
                // Roll back every earlier destination in reverse order.
                for (prev_dest, prev_backup) in committed.into_iter().rev() {
                    if let Some(bak) = prev_backup {
                        if let Err(rerr) = bak.restore_with(&prev_dest, &mut rename_fn) {
                            rollback_errors.push(rerr);
                        }
                    } else if let Err(rerr) = std::fs::remove_file(&prev_dest) {
                        rollback_errors.push(format!(
                            "failed to remove newly written '{}': {rerr}",
                            prev_dest.display()
                        ));
                    }
                }
                // Clean up unused backups for the failed and remaining targets.
                if let Some(bak) = backup {
                    bak.cleanup();
                }
                for ((_, rem_bak), _) in iter {
                    if let Some(bak) = rem_bak {
                        bak.cleanup();
                    }
                }
                let mut msg = format!("Failed finalizing {}: {e}", staged.dest.display());
                if !rollback_errors.is_empty() {
                    msg.push_str("; rollback incomplete: ");
                    msg.push_str(&rollback_errors.join("; "));
                }
                return Err(msg);
            }
        }
    }

    // 4. All targets committed cleanly — remove temporary backup links/files.
    for (_, backup) in committed {
        if let Some(bak) = backup {
            bak.cleanup();
        }
    }
    Ok(sizes)
}
use rayon::prelude::*;
use serde_json::{json, Value};

#[derive(Parser)]
#[command(
    name = "chromoth",
    version,
    about = "Chromoth — Headless Print, Raster & Signal CLI & Live Agent Controller"
)]
struct Cli {
    /// Override Live Desktop Control socket path (defaults to $XDG_RUNTIME_DIR/chromoth-control.sock)
    #[arg(long, global = true)]
    socket: Option<PathBuf>,

    /// Compute backend preference: auto | gpu | cpu
    #[arg(long, global = true, default_value = "auto")]
    backend: String,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Print complete machine-readable JSON schema of algorithms, effects, palettes, and defaults
    Schema,

    /// List built-in algorithms, palettes, presets, or ASCII charsets (headless)
    List {
        /// What to list: algorithms | palettes | presets | charsets
        kind: String,
        #[arg(long)]
        category: Option<String>,
        #[arg(long)]
        json: bool,
    },

    /// Inspect or download optional local ONNX CV models (YuNet face + NanoDet objects)
    Models {
        #[command(subcommand)]
        action: ModelsAction,
    },

    /// Headless render of an image (or 'sample') to PNG, JPG, WebP, SVG, or ASCII TXT
    Render {
        /// Input image path, or 'sample' to use the built-in optical calibration card
        input: String,
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long)]
        preset: Option<String>,
        #[arg(long)]
        config: Option<PathBuf>,
        /// RFC 7396 JSON merge patch applied onto PipelineConfig
        #[arg(long)]
        patch: Option<String>,
        /// Render mode: direct | dither | analog_synth | cmyk_press | mosaic | ascii | shape_shifter | risograph | plotter
        #[arg(long)]
        mode: Option<String>,
        #[arg(long)]
        algorithm: Option<String>,
        #[arg(long)]
        scale: Option<u32>,
        #[arg(long)]
        cell_size: Option<f32>,
        /// Built-in palette ID OR path to colors.toml / Base16/24 .yaml / .json / .hex / .gpl
        #[arg(long)]
        palette: Option<String>,
        #[arg(long)]
        depth: Option<u32>,
        /// luminance_ramp | nearest_oklab | nearest_rgb
        #[arg(long)]
        quantize: Option<String>,
        #[arg(long)]
        brightness: Option<f32>,
        #[arg(long)]
        contrast: Option<f32>,
        #[arg(long)]
        gamma: Option<f32>,
        /// Append one or more post-FX layers by kind (e.g. --effect epsilon_glow --effect chromatic_aberration)
        #[arg(long = "effect")]
        effects: Vec<String>,
        /// Output format: png | jpg | webp | svg-black | svg-color | svg-riso | svg-plotter | svg-mosaic | txt (inferred from extension if omitted)
        #[arg(long)]
        format: Option<String>,
        #[arg(long, default_value_t = 1)]
        upscale: u32,
        #[arg(long, default_value_t = 0)]
        frame: u32,
        /// Crop mark style for raster & svg-riso: none | standard | japanese_tonbo
        #[arg(long)]
        crop_marks: Option<String>,
        /// Physical bleed allowance in millimeters (0.0..=15.0)
        #[arg(long)]
        bleed_mm: Option<f32>,
        /// Print resolution DPI used for bleed/marks (72..=1200)
        #[arg(long)]
        dpi: Option<f32>,
        /// Draw hairline trim-box guide on raster / svg-riso sheets
        #[arg(long)]
        trim_box: bool,
        #[arg(long)]
        json: bool,
    },

    /// Headless auto palette extraction (Color Cat) from any image
    ExtractPalette {
        input: String,
        #[arg(long, default_value_t = 5)]
        count: u32,
        /// retro_contrast | oklab_k_means | median_cut
        #[arg(long, default_value = "retro_contrast")]
        method: String,
        #[arg(long, default_value = "Extracted Palette")]
        name: String,
        #[arg(short, long)]
        output: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },

    /// Headless batch processing across multiple images
    Batch {
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        #[arg(long)]
        out_dir: PathBuf,
        #[arg(long)]
        preset: Option<String>,
        #[arg(long)]
        config: Option<PathBuf>,
        #[arg(long)]
        patch: Option<String>,
        /// Built-in/user palette ID OR path to colors.toml / Base16/24 .yaml / .json / .hex / .gpl
        #[arg(long)]
        palette: Option<String>,
        #[arg(long)]
        depth: Option<u32>,
        /// png | jpg | webp | svg-black | svg-color | svg-riso | svg-plotter | svg-mosaic | txt
        #[arg(long, default_value = "png")]
        format: String,
        #[arg(long)]
        max_dim: Option<u32>,
        #[arg(long, default_value_t = 1)]
        upscale: u32,
        #[arg(long)]
        json: bool,
    },

    /// Render a seamless looping MP4 video (plus optional matching still & .chromoth project) headlessly
    RenderLoop {
        /// Input image path
        input: PathBuf,
        /// Output MP4 video path
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long)]
        preset: Option<String>,
        #[arg(long)]
        config: Option<PathBuf>,
        #[arg(long)]
        patch: Option<String>,
        /// Built-in/user palette ID OR path to colors.toml / palette file
        #[arg(long)]
        palette: Option<String>,
        #[arg(long)]
        depth: Option<u32>,
        /// Number of frames to render (e.g. 96 for 4s @ 24fps, 192 for 8s @ 24fps)
        #[arg(long)]
        frames: Option<u32>,
        /// Output frame rate
        #[arg(long)]
        fps: Option<f32>,
        /// Optional internal max dimension before rendering
        #[arg(long)]
        max_dim: Option<u32>,
        /// Optional output video width (must be paired with --out-height)
        #[arg(long)]
        out_width: Option<u32>,
        /// Optional output video height (must be paired with --out-width)
        #[arg(long)]
        out_height: Option<u32>,
        /// FFmpeg scale flags (lanczos | neighbor | bicubic)
        #[arg(long, default_value = "lanczos")]
        scale_flags: String,
        /// x264 CRF quality (lower = sharper/larger, higher = smaller)
        #[arg(long, default_value_t = 24)]
        crf: u32,
        /// x264 preset (medium | slow | slower | veryslow)
        #[arg(long, default_value = "veryslow")]
        x264_preset: String,
        /// Hardware H.264 encode preference (auto | off)
        #[arg(long, default_value = "auto")]
        hw_encode: String,
        /// Loop mode: normal | seamless_crossfade | ping_pong
        #[arg(long)]
        loop_mode: Option<String>,
        /// Crossfade overlap frames when --loop-mode=seamless_crossfade
        #[arg(long)]
        loop_blend: Option<u32>,
        /// Quantize LFOs, FX speeds, and keyframe endpoints into a mathematically closed loop before rendering
        #[arg(long)]
        snap_loop: bool,
        /// Optional matching frame-0 still output path (.webp / .png / .jpg)
        #[arg(long)]
        still_out: Option<PathBuf>,
        /// Optional self-contained .chromoth project output path
        #[arg(long)]
        project_out: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },

    /// Inspect or render a self-contained .chromoth project file headlessly
    Project {
        #[command(subcommand)]
        action: ProjectAction,
    },

    /// Live Desktop Control — drive the running Chromoth desktop window in real time
    Live {
        #[command(subcommand)]
        action: LiveAction,
    },

    /// Benchmark per-stage render latency across resolutions and canonical presets
    Bench {
        /// Comma-separated resolution tiers (720p, 1080p, 4k, or WxH)
        #[arg(long, default_value = "720p,1080p,4k")]
        sizes: String,
        /// Optional comma-separated preset IDs (defaults to 6 canonical presets)
        #[arg(long)]
        presets: Option<String>,
        /// Measured iterations per (size, preset)
        #[arg(long, default_value_t = 3)]
        iterations: u32,
        /// Warmup iterations excluded from averages
        #[arg(long, default_value_t = 1)]
        warmup: u32,
        /// Measure fast lossless PNG encode time per frame alongside rendering
        #[arg(long)]
        include_encode: bool,
        /// Optional JSON output path for saving benchmark baseline reports
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Optional baseline JSON report path to compare against and print speedup multipliers
        #[arg(long)]
        compare: Option<PathBuf>,
        /// Print machine-readable JSON report to stdout
        #[arg(long)]
        json: bool,
    },

    /// Display engine, GPU Vulkan adapter, and hardware video encode telemetry
    Info {
        /// Focus output on GPU adapter & compute backend capabilities
        #[arg(long)]
        gpu: bool,
        /// Print machine-readable JSON
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum ProjectAction {
    Inspect {
        path: PathBuf,
        #[arg(long)]
        json: bool,
    },
    Render {
        path: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long, default_value_t = 1)]
        upscale: u32,
        #[arg(long, default_value_t = 0)]
        frame: u32,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum LiveAction {
    /// Check connection and print live desktop session summary
    Ping,
    /// Print full live desktop state (source, config, frame, UI flags)
    State,
    /// Print machine-readable engine schema from live desktop instance
    Schema,
    /// Load an image file into the running Chromoth window
    LoadImage { path: PathBuf },
    /// Load the optical calibration test card into the running window
    LoadSample {
        #[arg(long, default_value_t = 960)]
        width: u32,
        #[arg(long, default_value_t = 680)]
        height: u32,
    },
    /// Load a video file into the live timeline
    LoadVideo {
        path: PathBuf,
        #[arg(long)]
        expert: bool,
    },
    /// Apply a partial JSON merge patch to live PipelineConfig
    Patch { json: String },
    /// Replace full live PipelineConfig from a JSON file
    SetConfig { path: PathBuf },
    /// Apply a built-in or user preset by ID
    ApplyPreset { preset_id: String },
    /// Append a post-FX layer live (epsilon_glow, chromatic_aberration, jpeg_glitch, blur, sharpen, tint, lick, stress_relief)
    AddEffect {
        kind: String,
        #[arg(long)]
        params: Option<String>,
    },
    /// Remove a post-FX layer by ID
    RemoveEffect { id: String },
    /// Reorder a post-FX layer to target 0-based index
    ReorderEffect { id: String, index: usize },
    /// Clear all post-FX layers live
    ClearEffects,
    /// Import a palette file (colors.toml, Base16/24 .yaml, .json, .hex, .gpl, .zip) into the live app
    ImportPalette {
        path: PathBuf,
        #[arg(long)]
        no_select: bool,
    },
    /// Extract a palette from the active live image
    ExtractPalette {
        #[arg(long, default_value_t = 5)]
        count: u32,
        #[arg(long, default_value = "retro_contrast")]
        method: String,
        #[arg(long)]
        save: Option<String>,
        #[arg(long)]
        no_apply: bool,
    },
    /// Scrub the live timeline playhead to frame N
    Frame { index: u32 },
    /// Toggle live desktop UI flags (split wipe / timeline dock)
    Ui {
        #[arg(long)]
        split: Option<bool>,
        #[arg(long)]
        timeline: Option<bool>,
    },
    /// Render a snapshot PNG of the current live desktop output for visual inspection
    Snapshot {
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long)]
        max_dim: Option<u32>,
    },
    /// Export the current live desktop state (png, jpg, webp, svg-black, svg-color, svg-riso, svg-plotter, svg-mosaic, txt)
    Export {
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long, default_value = "png")]
        format: String,
        #[arg(long, default_value_t = 1)]
        upscale: u32,
    },
    /// Save the current live session to a .chromoth project bundle
    SaveProject {
        #[arg(short, long)]
        output: PathBuf,
        /// Explicitly allow saving only the current frame when video frames or audio are loaded
        #[arg(long)]
        allow_lossy: bool,
    },
    /// Open a .chromoth (or legacy .dproj) project bundle in the running window
    OpenProject { path: PathBuf },
    /// Send a raw control command and optional JSON args
    Raw {
        command: String,
        #[arg(long)]
        args: Option<String>,
    },
}

#[derive(Subcommand)]
enum ModelsAction {
    /// Show installation status and cache paths of local ONNX CV models
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Download and SHA-256 verify ONNX CV models (yunet | nanodet | all)
    Download {
        #[arg(long, default_value = "all")]
        model: String,
        #[arg(long)]
        json: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<(), String> {
    let backend = ComputeBackend::parse_str(&cli.backend)?;
    set_compute_backend(backend);
    let sock_path = cli.socket.unwrap_or_else(default_control_socket_path);

    match cli.command {
        Commands::Schema => {
            println!(
                "{}",
                serde_json::to_string_pretty(&engine_schema_json()).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        Commands::List {
            kind,
            category,
            json: as_json,
        } => cmd_list(&kind, category.as_deref(), as_json),
        Commands::Models { action } => match action {
            ModelsAction::Status { json: as_json } => {
                let status = cv_models_status();
                if as_json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&status).map_err(|e| e.to_string())?
                    );
                } else {
                    for m in &status {
                        let state = match m.status.as_str() {
                            "ready" => "VERIFIED",
                            "invalid" => "INVALID/SHA",
                            _ => "MISSING",
                        };
                        println!(
                            "{:<28} {:<14} {:.1} KiB  {}",
                            m.name,
                            state,
                            if m.size_bytes > 0 {
                                m.size_bytes as f64 / 1024.0
                            } else {
                                m.expected_bytes as f64 / 1024.0
                            },
                            m.path
                        );
                    }
                }
                Ok(())
            }
            ModelsAction::Download {
                model,
                json: as_json,
            } => {
                let ids: Vec<CvModelId> = match model.to_ascii_lowercase().as_str() {
                    "yunet" | "face" | "faces" => vec![CvModelId::Yunet],
                    "nanodet" | "object" | "objects" => vec![CvModelId::Nanodet],
                    "all" => vec![CvModelId::Yunet, CvModelId::Nanodet],
                    other => {
                        return Err(format!(
                            "Unknown model '{other}'. Valid values: yunet, nanodet, all"
                        ));
                    }
                };
                let mut results = Vec::new();
                for id in ids {
                    let info = download_cv_model(id)?;
                    if !as_json {
                        println!(
                            "Installed {} ({:.1} KiB) -> {}",
                            info.name,
                            info.size_bytes as f64 / 1024.0,
                            info.path
                        );
                    }
                    results.push(info);
                }
                if as_json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&results).map_err(|e| e.to_string())?
                    );
                }
                Ok(())
            }
        },
        Commands::Render {
            input,
            output,
            preset,
            config,
            patch,
            mode,
            algorithm,
            scale,
            cell_size,
            palette,
            depth,
            quantize,
            brightness,
            contrast,
            gamma,
            effects,
            format,
            upscale,
            frame,
            crop_marks,
            bleed_mm,
            dpi,
            trim_box,
            json: as_json,
        } => cmd_render(RenderArgs {
            input,
            output,
            preset,
            config,
            patch,
            mode,
            algorithm,
            scale,
            cell_size,
            palette,
            depth,
            quantize,
            brightness,
            contrast,
            gamma,
            effects,
            format,
            upscale,
            frame,
            crop_marks,
            bleed_mm,
            dpi,
            trim_box,
            as_json,
        }),
        Commands::ExtractPalette {
            input,
            count,
            method,
            name,
            output,
            json: as_json,
        } => cmd_extract_palette(&input, count, &method, &name, output.as_deref(), as_json),
        Commands::Batch {
            inputs,
            out_dir,
            preset,
            config,
            patch,
            palette,
            depth,
            format,
            max_dim,
            upscale,
            json: as_json,
        } => cmd_batch(
            &inputs,
            &out_dir,
            preset.as_deref(),
            config.as_deref(),
            patch.as_deref(),
            palette.as_deref(),
            depth,
            &format,
            max_dim,
            upscale,
            as_json,
        ),
        Commands::RenderLoop {
            input,
            output,
            preset,
            config,
            patch,
            palette,
            depth,
            frames,
            fps,
            max_dim,
            out_width,
            out_height,
            scale_flags,
            crf,
            x264_preset,
            hw_encode,
            loop_mode,
            loop_blend,
            snap_loop,
            still_out,
            project_out,
            json: as_json,
        } => cmd_render_loop(RenderLoopArgs {
            input,
            output,
            preset,
            config,
            patch,
            palette,
            depth,
            frames,
            fps,
            max_dim,
            out_width,
            out_height,
            scale_flags,
            crf,
            x264_preset,
            hw_encode: HwEncodeMode::parse_str(&hw_encode)?,
            loop_mode,
            loop_blend,
            snap_loop,
            still_out,
            project_out,
            as_json,
        }),
        Commands::Project { action } => match action {
            ProjectAction::Inspect {
                path,
                json: as_json,
            } => {
                let proj = load_project_file(&path).map_err(|e| e.to_string())?;
                if as_json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&json!({
                            "sourceName": proj.source_name,
                            "width": proj.source.width,
                            "height": proj.source.height,
                            "config": proj.config,
                            "embeddedPalette": proj.embedded_palette,
                        }))
                        .map_err(|e| e.to_string())?
                    );
                } else {
                    println!(
                        "Project: {} ({}x{}) | mode={:?} | algo={:?} | effects={}",
                        proj.source_name,
                        proj.source.width,
                        proj.source.height,
                        proj.config.mode,
                        proj.config.algorithm.id,
                        proj.config.effect_stack.len()
                    );
                }
                Ok(())
            }
            ProjectAction::Render {
                path,
                output,
                upscale,
                frame,
                json: as_json,
            } => {
                if paths_collide(&path, &output) {
                    return Err(format!(
                        "Refusing to overwrite input project '{}'",
                        path.display()
                    ));
                }
                let proj = load_project_file(&path).map_err(|e| e.to_string())?;
                let mut extras: Vec<Palette> = proj.embedded_palette.into_iter().collect();
                extras.extend(load_desktop_user_palettes());
                let out = render_frame_deterministic(
                    std::slice::from_ref(&proj.source),
                    false,
                    &proj.config,
                    &extras,
                    None,
                    frame,
                    None,
                )
                .map_err(|e| e.to_string())?;
                let fmt = infer_export_format(&output, None)?;
                let written = export_image_to_path(&out.frame, &output, fmt, upscale)
                    .map_err(|e| e.to_string())?;
                if as_json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&json!({
                            "path": output,
                            "bytesWritten": written,
                            "width": out.frame.width * upscale.clamp(1, 8),
                            "height": out.frame.height * upscale.clamp(1, 8),
                            "renderMs": out.render_ms,
                        }))
                        .map_err(|e| e.to_string())?
                    );
                } else {
                    println!(
                        "Rendered {} ({} bytes, {:.1} ms)",
                        output.display(),
                        written,
                        out.render_ms
                    );
                }
                Ok(())
            }
        },
        Commands::Live { action } => cmd_live(&sock_path, action),
        Commands::Bench {
            sizes,
            presets,
            iterations,
            warmup,
            include_encode,
            output,
            compare,
            json: as_json,
        } => cmd_bench(
            &sizes,
            presets.as_deref(),
            iterations,
            warmup,
            include_encode,
            output.as_deref(),
            compare.as_deref(),
            as_json,
        ),
        Commands::Info { gpu, json: as_json } => cmd_info(gpu, as_json),
    }
}

fn cmd_list(kind: &str, category: Option<&str>, as_json: bool) -> Result<(), String> {
    let cat_l = category.map(|c| c.to_ascii_lowercase());
    match kind {
        "algorithms" | "algos" => {
            let items: Vec<_> = algorithm_registry()
                .into_iter()
                .filter(|a| {
                    cat_l.as_ref().is_none_or(|c| {
                        format!("{:?}", a.category).to_ascii_lowercase().contains(c)
                    })
                })
                .collect();
            if as_json {
                println!("{}", serde_json::to_string_pretty(&items).unwrap());
            } else {
                for a in items {
                    let id = serde_json::to_value(a.id).unwrap();
                    println!(
                        "{:<24} [{:?}] {}",
                        id.as_str().unwrap_or(""),
                        a.category,
                        a.name
                    );
                }
            }
            Ok(())
        }
        "palettes" => {
            let mut all_palettes = load_desktop_user_palettes();
            all_palettes.extend(builtin_palettes());
            let items: Vec<_> = all_palettes
                .into_iter()
                .filter(|p| {
                    cat_l
                        .as_ref()
                        .is_none_or(|c| p.category.to_ascii_lowercase().contains(c))
                })
                .collect();
            if as_json {
                println!("{}", serde_json::to_string_pretty(&items).unwrap());
            } else {
                for p in items {
                    println!("{:<22} [{}] {} ({} colors)", p.id, p.category, p.name, p.colors.len());
                }
            }
            Ok(())
        }
        "presets" => {
            let items: Vec<_> = builtin_presets()
                .into_iter()
                .filter(|p| {
                    cat_l
                        .as_ref()
                        .is_none_or(|c| p.category.to_ascii_lowercase().contains(c))
                })
                .collect();
            if as_json {
                println!("{}", serde_json::to_string_pretty(&items).unwrap());
            } else {
                for p in items {
                    println!("{:<28} [{}] {}", p.id, p.category, p.name);
                }
            }
            Ok(())
        }
        "charsets" | "ascii" => {
            let items: Vec<_> = ascii_charsets()
                .into_iter()
                .filter(|c| {
                    cat_l
                        .as_ref()
                        .is_none_or(|cat| c.category.to_ascii_lowercase().contains(cat))
                })
                .collect();
            if as_json {
                println!("{}", serde_json::to_string_pretty(&items).unwrap());
            } else {
                for c in items {
                    println!("{:<22} [{}] {}  {}", c.id, c.category, c.name, c.chars);
                }
            }
            Ok(())
        }
        other => Err(format!(
            "Unknown list target '{other}' (expected algorithms, palettes, presets, or charsets)"
        )),
    }
}

struct RenderArgs {
    input: String,
    output: PathBuf,
    preset: Option<String>,
    config: Option<PathBuf>,
    patch: Option<String>,
    mode: Option<String>,
    algorithm: Option<String>,
    scale: Option<u32>,
    cell_size: Option<f32>,
    palette: Option<String>,
    depth: Option<u32>,
    quantize: Option<String>,
    brightness: Option<f32>,
    contrast: Option<f32>,
    gamma: Option<f32>,
    effects: Vec<String>,
    format: Option<String>,
    upscale: u32,
    frame: u32,
    crop_marks: Option<String>,
    bleed_mm: Option<f32>,
    dpi: Option<f32>,
    trim_box: bool,
    as_json: bool,
}

/// Loads saved user palettes from Chromoth's desktop config directory (falling back to legacy DitherLab
/// only when Chromoth's store file does not exist). Uses entry-by-entry recovery matching PaletteStore.
fn load_desktop_user_palettes() -> Vec<Palette> {
    let config_root = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|h| PathBuf::from(h).join(".config"))
        });
    let Some(root) = config_root else {
        return Vec::new();
    };
    let primary = root.join("studio.chromoth.app").join("palettes.json");
    let legacy = root.join("studio.ditherlab.app").join("palettes.json");
    let path = if primary.exists() {
        primary
    } else if legacy.exists() {
        legacy
    } else {
        return Vec::new();
    };
    let raw = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("[chromoth-cli] failed to read {}: {e}", path.display());
            return Vec::new();
        }
    };
    if let Ok(mut parsed) = serde_json::from_slice::<Vec<Palette>>(&raw) {
        for p in &mut parsed {
            p.builtin = false;
        }
        return parsed;
    }
    match serde_json::from_slice::<Vec<Value>>(&raw) {
        Ok(values) => {
            let mut recovered = Vec::new();
            for (idx, val) in values.into_iter().enumerate() {
                match serde_json::from_value::<Palette>(val) {
                    Ok(mut p) => {
                        p.builtin = false;
                        recovered.push(p);
                    }
                    Err(e) => {
                        eprintln!(
                            "[chromoth-cli] skipped incompatible palette entry #{idx} in {}: {e}",
                            path.display()
                        );
                    }
                }
            }
            recovered
        }
        Err(e) => {
            eprintln!("[chromoth-cli] failed to parse {}: {e}", path.display());
            Vec::new()
        }
    }
}

/// Applies `--palette` (either a palette file path, built-in ID, or desktop user palette ID).
/// Prepends imported file palettes so explicit files always win over same-ID desktop palettes,
/// and sets `cfg.color.depth` to the palette's color count across all three branches.
fn apply_cli_palette(
    cfg: &mut PipelineConfig,
    pal_arg: &str,
    extra_palettes: &mut Vec<Palette>,
) -> Result<Option<Palette>, String> {
    let pb = Path::new(pal_arg);
    if pb.exists() && pb.is_file() {
        let bytes = std::fs::read(pb).map_err(|e| format!("Failed to read palette: {e}"))?;
        let rep = import_palette_bytes(pal_arg, &bytes).map_err(|e| e.to_string())?;
        let mut embedded = None;
        if let Some(first) = rep.palettes.first() {
            cfg.color.palette_id = first.id.clone();
            cfg.color.custom_colors = None;
            cfg.color.depth = (first.colors.len() as u32).clamp(2, 32);
            embedded = Some(first.clone());
        }
        // Prepend imported file palettes so explicit --palette FILE takes precedence over saved IDs
        extra_palettes.splice(0..0, rep.palettes);
        return Ok(embedded);
    }
    if let Some(user_pal) = extra_palettes.iter().find(|p| p.id == pal_arg).cloned() {
        cfg.color.palette_id = user_pal.id.clone();
        cfg.color.custom_colors = None;
        cfg.color.depth = (user_pal.colors.len() as u32).clamp(2, 32);
        return Ok(Some(user_pal));
    }
    if let Some(builtin_pal) = builtin_palettes().into_iter().find(|p| p.id == pal_arg) {
        cfg.color.palette_id = builtin_pal.id;
        cfg.color.custom_colors = None;
        cfg.color.depth = (builtin_pal.colors.len() as u32).clamp(2, 32);
        return Ok(None);
    }
    Err(format!(
        "Palette '{pal_arg}' not found (neither a built-in/user palette ID nor an existing palette file; run `chromoth list palettes`)"
    ))
}

fn load_base_config_unpatched(
    preset: Option<&str>,
    config_path: Option<&Path>,
) -> Result<PipelineConfig, String> {
    let cfg: PipelineConfig = if let Some(path) = config_path {
        let bytes = read_regular_file_bounded(path, MAX_PRESET_FILE_BYTES as u64)
            .map_err(|e| format!("Failed to read config: {e}"))?;
        import_preset_bytes(&path.to_string_lossy(), &bytes)
            .map_err(|e| format!("Invalid config JSON: {e}"))?
            .config
    } else if let Some(pid) = preset {
        builtin_presets()
            .into_iter()
            .find(|p| p.id == pid || p.name.eq_ignore_ascii_case(pid))
            .map(|p| p.config)
            .ok_or_else(|| format!("Preset '{pid}' not found"))?
    } else {
        PipelineConfig::default()
    };
    validate_pipeline_config(&cfg).map_err(|e| e.to_string())?;
    Ok(cfg)
}

fn apply_patch_str(cfg: &PipelineConfig, patch_str: Option<&str>) -> Result<PipelineConfig, String> {
    if let Some(p) = patch_str {
        let val: Value =
            serde_json::from_str(p).map_err(|e| format!("Invalid --patch JSON: {e}"))?;
        apply_config_patch(cfg, &val).map_err(|e| e.to_string())
    } else {
        Ok(cfg.clone())
    }
}

fn cmd_render(args: RenderArgs) -> Result<(), String> {
    let mut cfg = load_base_config_unpatched(args.preset.as_deref(), args.config.as_deref())?;
    let mut extra_palettes: Vec<Palette> = load_desktop_user_palettes();
    if let Some(pal_arg) = args.palette.as_deref() {
        apply_cli_palette(&mut cfg, pal_arg, &mut extra_palettes)?;
    }
    cfg = apply_patch_str(&cfg, args.patch.as_deref())?;

    let is_virtual_input = args.input.eq_ignore_ascii_case("sample")
        || args.input.eq_ignore_ascii_case("generator")
        || args.input.eq_ignore_ascii_case("gen");
    if !is_virtual_input && paths_collide(Path::new(&args.input), &args.output) {
        return Err(format!(
            "Refusing to overwrite input image '{}'",
            args.input
        ));
    }

    let source = if args.input.eq_ignore_ascii_case("sample") {
        generate_sample_image(960, 680)
    } else if args.input.eq_ignore_ascii_case("generator") || args.input.eq_ignore_ascii_case("gen") {
        cfg.generator.enabled = true;
        render_generator_frame(1024, 1024, &cfg.generator, args.frame, cfg.timeline.total_frames)
    } else {
        let bytes = std::fs::read(&args.input)
            .map_err(|e| format!("Failed to read '{}': {e}", args.input))?;
        decode_image_bytes(&bytes).map_err(|e| e.to_string())?
    };

    if let Some(m) = args.mode {
        cfg.mode = serde_json::from_value(Value::String(m))
            .map_err(|_| "Invalid --mode (expected direct, dither, analog_synth, cmyk_press, mosaic, ascii, shape_shifter, risograph, or plotter)")?;
    }
    if let Some(a) = args.algorithm {
        cfg.algorithm.id = serde_json::from_value(Value::String(a.clone()))
            .map_err(|_| format!("Unknown algorithm '{a}' (run `chromoth list algorithms`)"))?;
    }
    if let Some(s) = args.scale {
        cfg.algorithm.scale = s.clamp(1, 32);
    }
    if let Some(cs) = args.cell_size {
        if !cs.is_finite() {
            return Err(format!("Invalid --cell-size '{cs}' (must be finite)"));
        }
        cfg.algorithm.cell_size = cs.clamp(1.0, 32.0);
    }
    if let Some(d) = args.depth {
        cfg.color.depth = d.clamp(2, 32);
    }
    if let Some(q) = args.quantize {
        cfg.color.mode = serde_json::from_value::<QuantizeMode>(Value::String(q))
            .map_err(|_| "Invalid --quantize (expected luminance_ramp, nearest_oklab, or nearest_rgb)")?;
    }
    if let Some(b) = args.brightness {
        if !b.is_finite() {
            return Err(format!("Invalid --brightness '{b}' (must be finite)"));
        }
        cfg.pre_adjust.brightness = b;
    }
    if let Some(c) = args.contrast {
        if !c.is_finite() {
            return Err(format!("Invalid --contrast '{c}' (must be finite)"));
        }
        cfg.pre_adjust.contrast = c;
    }
    if let Some(g) = args.gamma {
        if !g.is_finite() {
            return Err(format!("Invalid --gamma '{g}' (must be finite)"));
        }
        cfg.pre_adjust.gamma = g;
    }
    for (i, fx_kind) in args.effects.iter().enumerate() {
        let layer = build_effect_layer(fx_kind, format!("cli_fx_{i}"), None)
            .map_err(|e| e.to_string())?;
        cfg.effect_stack.push(layer);
    }
    validate_pipeline_config(&cfg).map_err(|e| e.to_string())?;

    let parsed_crop_marks: Option<CropMarkStyle> = match args.crop_marks.as_deref() {
        Some(raw) => Some(
            serde_json::from_value(Value::String(raw.trim().to_ascii_lowercase()))
                .map_err(|_| format!("Invalid --crop-marks '{raw}' (expected none, standard, or japanese_tonbo)"))?,
        ),
        None => None,
    };
    let bleed_mm = args.bleed_mm.unwrap_or(0.0);
    if !bleed_mm.is_finite() {
        return Err(format!("Invalid --bleed-mm '{bleed_mm}' (must be finite)"));
    }
    let dpi = args.dpi.unwrap_or(300.0);
    if !dpi.is_finite() {
        return Err(format!("Invalid --dpi '{dpi}' (must be finite)"));
    }

    let fmt_str = args
        .format
        .as_deref()
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| {
            args.output
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_else(|| "png".into())
        });

    match fmt_str.as_str() {
        "txt" | "ascii-txt" | "ascii_txt" => {
            let txt = render_ascii_text(&source, &cfg, args.frame).map_err(|e| e.to_string())?;
            write_bytes_atomic(&args.output, txt.as_bytes()).map_err(|e| e.to_string())?;
            if args.as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "output": args.output,
                        "format": "txt",
                        "bytesWritten": txt.len(),
                    }))
                    .unwrap()
                );
            } else {
                println!("Wrote ASCII grid to {} ({} bytes)", args.output.display(), txt.len());
            }
        }
        "svg-riso" | "svg_riso" | "svg-riso-plates" | "svg_riso_plates" => {
            let crop_marks = parsed_crop_marks.unwrap_or(CropMarkStyle::Standard);
            let marks = PrintMarksConfig {
                crop_marks,
                bleed_mm,
                dpi,
                registration_marks: crop_marks != CropMarkStyle::None || parsed_crop_marks.is_none(),
                show_trim_box: args.trim_box,
                paper_color: None,
            };
            let svg = export_riso_plates_to_svg_with_print_marks(
                &source,
                &cfg,
                &extra_palettes,
                args.frame,
                None,
                &marks,
                1,
            )
            .map_err(|e| e.to_string())?;
            write_bytes_atomic(&args.output, svg.svg.as_bytes()).map_err(|e| e.to_string())?;
            if args.as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "output": args.output,
                        "format": "svg_riso_plates",
                        "bytesWritten": svg.svg.len(),
                        "layerCount": svg.layer_count,
                        "contourCount": svg.contour_count,
                    }))
                    .unwrap()
                );
            } else {
                println!(
                    "Wrote Risograph Plate SVG {} ({} plates, {} contours, {} bytes)",
                    args.output.display(),
                    svg.layer_count,
                    svg.contour_count,
                    svg.svg.len(),
                );
            }
        }
        "svg-plotter" | "svg_plotter" | "svg-strokes" | "svg_strokes" => {
            let svg = export_plotter_to_svg_with_palettes(&source, &cfg, &extra_palettes, args.frame);
            write_bytes_atomic(&args.output, svg.svg.as_bytes()).map_err(|e| e.to_string())?;
            if args.as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "output": args.output,
                        "format": "svg_plotter",
                        "bytesWritten": svg.svg.len(),
                        "layerCount": svg.layer_count,
                        "contourCount": svg.contour_count,
                    }))
                    .unwrap()
                );
            } else {
                println!(
                    "Wrote Plotter Stroke SVG {} ({} pen layers, {} strokes, {} bytes)",
                    args.output.display(),
                    svg.layer_count,
                    svg.contour_count,
                    svg.svg.len(),
                );
            }
        }
        "svg-mosaic" | "svg_mosaic" | "svg-mosaic-polygons" | "svg_mosaic_polygons" => {
            let svg = chromoth_core::export_mosaic_to_svg(&source, &cfg, &extra_palettes)
                .map_err(|e| e.to_string())?;
            write_bytes_atomic(&args.output, svg.svg.as_bytes()).map_err(|e| e.to_string())?;
            if args.as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "output": args.output,
                        "format": "svg-mosaic",
                        "bytesWritten": svg.svg.len(),
                        "layerCount": svg.layer_count,
                        "contourCount": svg.contour_count,
                    }))
                    .map_err(|e| e.to_string())?
                );
            } else {
                println!(
                    "Wrote Mosaic SVG {} ({} layers, {} polygons, {} bytes)",
                    args.output.display(),
                    svg.layer_count,
                    svg.contour_count,
                    svg.svg.len(),
                );
            }
        }
        "svg" | "svg-black" | "svg_black" | "svg-color" | "svg_color" => {
            if cfg.mode == RenderMode::Mosaic {
                let svg = chromoth_core::export_mosaic_to_svg(&source, &cfg, &extra_palettes)
                    .map_err(|e| e.to_string())?;
                write_bytes_atomic(&args.output, svg.svg.as_bytes()).map_err(|e| e.to_string())?;
                if args.as_json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&serde_json::json!({
                            "output": args.output,
                            "format": "svg-mosaic",
                            "bytesWritten": svg.svg.len(),
                            "layerCount": svg.layer_count,
                            "contourCount": svg.contour_count,
                        }))
                        .map_err(|e| e.to_string())?
                    );
                } else {
                    println!(
                        "Wrote Mosaic SVG {} ({} layers, {} polygons, {} bytes)",
                        args.output.display(),
                        svg.layer_count,
                        svg.contour_count,
                        svg.svg.len(),
                    );
                }
                return Ok(());
            }
            if cfg.mode == RenderMode::Plotter {
                let svg = export_plotter_to_svg_with_palettes(
                    &source,
                    &cfg,
                    &extra_palettes,
                    args.frame,
                );
                write_bytes_atomic(&args.output, svg.svg.as_bytes()).map_err(|e| e.to_string())?;
                if args.as_json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&json!({
                            "output": args.output,
                            "format": "svg_plotter",
                            "bytesWritten": svg.svg.len(),
                            "layerCount": svg.layer_count,
                            "contourCount": svg.contour_count,
                        }))
                        .unwrap()
                    );
                } else {
                    println!(
                        "Wrote Plotter Stroke SVG {} ({} pen layers, {} strokes, {} bytes)",
                        args.output.display(),
                        svg.layer_count,
                        svg.contour_count,
                        svg.svg.len(),
                    );
                }
                return Ok(());
            }
            let out = render_frame_deterministic(
                std::slice::from_ref(&source),
                false,
                &cfg,
                &extra_palettes,
                None,
                args.frame,
                None,
            )
            .map_err(|e| e.to_string())?;
            let stride = if cfg.mode == RenderMode::Dither && cfg.effect_stack.is_empty() {
                cfg.algorithm.scale.clamp(1, 32)
            } else {
                1
            };
            let mode = if fmt_str.contains("color") {
                SvgExportMode::ColorLayers
            } else {
                SvgExportMode::BlackEmbroidery {
                    threshold: 0.5,
                    invert: false,
                }
            };
            let svg = export_frame_to_svg(&out.frame, mode, stride);
            write_bytes_atomic(&args.output, svg.svg.as_bytes()).map_err(|e| e.to_string())?;
            if args.as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "output": args.output,
                        "format": fmt_str,
                        "bytesWritten": svg.svg.len(),
                        "layerCount": svg.layer_count,
                        "contourCount": svg.contour_count,
                        "renderMs": out.render_ms,
                    }))
                    .unwrap()
                );
            } else {
                println!(
                    "Wrote SVG {} ({} layers, {} contours, {} bytes, {:.1} ms)",
                    args.output.display(),
                    svg.layer_count,
                    svg.contour_count,
                    svg.svg.len(),
                    out.render_ms
                );
            }
        }
        "png" | "jpg" | "jpeg" | "webp" => {
            let out = render_frame_deterministic(
                std::slice::from_ref(&source),
                false,
                &cfg,
                &extra_palettes,
                None,
                args.frame,
                None,
            )
            .map_err(|e| e.to_string())?;
            let fmt = infer_export_format(&args.output, Some(&fmt_str))?;
            let raster_marks = PrintMarksConfig {
                crop_marks: parsed_crop_marks.unwrap_or(CropMarkStyle::None),
                bleed_mm,
                dpi,
                registration_marks: true,
                show_trim_box: args.trim_box,
                paper_color: None,
            };
            let (written, final_w, final_h) = export_image_to_path_with_marks(
                &out.frame,
                &args.output,
                fmt,
                args.upscale,
                if raster_marks.is_active() {
                    Some(&raster_marks)
                } else {
                    None
                },
            )
            .map_err(|e| e.to_string())?;
            if args.as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "output": args.output,
                        "bytesWritten": written,
                        "width": final_w,
                        "height": final_h,
                        "gridWidth": out.grid_width,
                        "gridHeight": out.grid_height,
                        "renderMs": out.render_ms,
                    }))
                    .unwrap()
                );
            } else {
                println!(
                    "Rendered {} ({}x{}, {} bytes, {:.1} ms)",
                    args.output.display(),
                    final_w,
                    final_h,
                    written,
                    out.render_ms
                );
            }
        }
        other => {
            return Err(format!(
                "Unsupported output format '{other}' (expected png, jpg, webp, svg, svg-black, svg-color, svg-riso, svg-plotter, svg-mosaic, or txt)"
            ));
        }
    }

    Ok(())
}

struct RenderLoopArgs {
    input: PathBuf,
    output: PathBuf,
    preset: Option<String>,
    config: Option<PathBuf>,
    patch: Option<String>,
    palette: Option<String>,
    depth: Option<u32>,
    frames: Option<u32>,
    fps: Option<f32>,
    max_dim: Option<u32>,
    out_width: Option<u32>,
    out_height: Option<u32>,
    scale_flags: String,
    crf: u32,
    x264_preset: String,
    hw_encode: HwEncodeMode,
    loop_mode: Option<String>,
    loop_blend: Option<u32>,
    snap_loop: bool,
    still_out: Option<PathBuf>,
    project_out: Option<PathBuf>,
    as_json: bool,
}

fn cmd_render_loop(args: RenderLoopArgs) -> Result<(), String> {
    let t0 = Instant::now();
    if args.out_width.is_some() ^ args.out_height.is_some() {
        return Err("--out-width and --out-height must be specified together".to_string());
    }
    let mut cfg = load_base_config_unpatched(args.preset.as_deref(), args.config.as_deref())?;
    let mut extra_palettes: Vec<Palette> = load_desktop_user_palettes();
    let mut embedded_palette: Option<Palette> = None;

    if let Some(pal_arg) = args.palette.as_deref() {
        embedded_palette = apply_cli_palette(&mut cfg, pal_arg, &mut extra_palettes)?;
    }
    cfg = apply_patch_str(&cfg, args.patch.as_deref())?;
    if let Some(d) = args.depth {
        cfg.color.depth = d.clamp(2, 32);
    }
    if embedded_palette.is_none() {
        embedded_palette = extra_palettes
            .iter()
            .find(|p| p.id == cfg.color.palette_id)
            .cloned();
    }

    let input_str = args.input.to_string_lossy();
    let is_virtual_input = input_str.eq_ignore_ascii_case("generator")
        || input_str.eq_ignore_ascii_case("gen")
        || input_str.eq_ignore_ascii_case("sample");

    // Reject invalid, directory-occupied, or colliding input/output/sidecar paths before any work begins
    let mut outputs: Vec<(&str, &Path)> = vec![("--output", args.output.as_path())];
    if let Some(sp) = args.still_out.as_deref() {
        outputs.push(("--still-out", sp));
    }
    if let Some(pp) = args.project_out.as_deref() {
        outputs.push(("--project-out", pp));
    }
    for (label, path) in &outputs {
        validate_output_file_path(label, path)?;
    }
    for (i, (label_a, path_a)) in outputs.iter().enumerate() {
        if !is_virtual_input && paths_collide(&args.input, path_a) {
            return Err(format!(
                "Refusing to overwrite input file '{}' via {label_a}",
                args.input.display()
            ));
        }
        for (label_b, path_b) in outputs.iter().skip(i + 1) {
            if paths_collide(path_a, path_b) {
                return Err(format!(
                    "{label_a} and {label_b} resolve to the same path '{}'",
                    path_a.display()
                ));
            }
        }
    }

    let source = if input_str.eq_ignore_ascii_case("generator") || input_str.eq_ignore_ascii_case("gen") {
        cfg.generator.enabled = true;
        let w = args.out_width.unwrap_or(1024);
        let h = args.out_height.unwrap_or(1024);
        const MAX_GEN_DIM: u32 = 16_384;
        const MAX_GEN_RGBA_BYTES: usize = 256 * 1024 * 1024;
        if w == 0 || h == 0 || w > MAX_GEN_DIM || h > MAX_GEN_DIM {
            return Err(format!(
                "Generator dimensions {w}x{h} must be within 1..={MAX_GEN_DIM}"
            ));
        }
        let len = (w as usize)
            .checked_mul(h as usize)
            .and_then(|p| p.checked_mul(4))
            .ok_or_else(|| "Requested generator dimensions overflow memory".to_string())?;
        if len > MAX_GEN_RGBA_BYTES {
            return Err(format!(
                "Generator canvas {w}x{h} ({:.1} MiB RGBA) exceeds the 256 MiB safety budget",
                len as f64 / (1024.0 * 1024.0)
            ));
        }
        ImageFrame::new(w, h, vec![0u8; len]).map_err(|e| e.to_string())?
    } else if input_str.eq_ignore_ascii_case("sample") {
        generate_sample_image(960, 680)
    } else {
        let bytes = std::fs::read(&args.input)
            .map_err(|e| format!("Failed to read '{}': {e}", args.input.display()))?;
        decode_image_bytes(&bytes).map_err(|e| e.to_string())?
    };

    let default_frames = if cfg.timeline.total_frames > 0 {
        cfg.timeline.total_frames
    } else {
        48
    };
    let total_frames = args.frames.unwrap_or(default_frames).max(1);
    if total_frames > MAX_CLI_ANIM_FRAMES {
        return Err(format!(
            "Requested frame count {total_frames} exceeds the maximum safety limit of {MAX_CLI_ANIM_FRAMES} frames"
        ));
    }
    let fps = args.fps.unwrap_or(cfg.timeline.fps.max(1.0));
    if !fps.is_finite() || fps <= 0.0 || fps > 240.0 {
        return Err(format!(
            "Invalid --fps '{fps}' (must be a finite number in (0, 240])"
        ));
    }
    cfg.timeline.total_frames = total_frames;
    cfg.timeline.fps = fps;
    cfg.timeline.trim_start = 0;
    cfg.timeline.trim_end = total_frames.saturating_sub(1);
    validate_pipeline_config(&cfg).map_err(|e| e.to_string())?;

    if let Some(lm) = args.loop_mode.as_deref() {
        cfg.timeline.loop_mode = match lm.to_ascii_lowercase().as_str() {
            "normal" | "linear" => LoopMode::Normal,
            "seamless" | "crossfade" | "seamless_crossfade" => LoopMode::SeamlessCrossfade,
            "pingpong" | "ping_pong" | "boomerang" => LoopMode::PingPong,
            other => {
                return Err(format!(
                    "Unsupported --loop-mode '{other}'. Valid values: normal, seamless_crossfade, ping_pong"
                ));
            }
        };
    }
    if let Some(b) = args.loop_blend {
        cfg.timeline.loop_blend_frames = b.clamp(2, 120);
    }
    if args.snap_loop {
        let _ = snap_config_to_seamless_loop(&mut cfg);
    }

    if let Some(parent) = args.output.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }

    let loop_mode = cfg.timeline.loop_mode;
    let expected_out_frames: u64 = match loop_mode {
        LoopMode::PingPong if total_frames > 2 => (total_frames as u64) * 2 - 2,
        _ => total_frames as u64,
    };
    if expected_out_frames > MAX_CLI_ANIM_FRAMES as u64 {
        return Err(format!(
            "Expanded animation schedule ({expected_out_frames} encoded frames) exceeds the maximum safety limit of {MAX_CLI_ANIM_FRAMES} frames"
        ));
    }
    let blend = if loop_mode == LoopMode::SeamlessCrossfade {
        effective_loop_blend(total_frames, cfg.timeline.loop_blend_frames, false)
    } else {
        0
    };
    let frame_schedule: Vec<u32> = match loop_mode {
        LoopMode::PingPong => ping_pong_sequence(0, total_frames.saturating_sub(1)),
        _ => (0..total_frames).collect(),
    };
    let out_frame_count = frame_schedule.len() as u32;

    let sequential = config_needs_sequential_frames(&cfg);

    // Pre-capture `blend` tail frames when SeamlessCrossfade + sequential feedback is active
    let mut seq_tail_frames: Vec<ImageFrame> = Vec::new();
    if sequential && blend > 0 {
        let warm_len = blend.min(24);
        let warm_start = total_frames.saturating_sub(warm_len);
        let mut warm_prev: Option<ImageFrame> = None;
        for wf in warm_start..total_frames {
            let vctx = VideoFrameContext {
                video_frames: &[],
                prev_rendered: warm_prev.as_ref(),
                audio: None,
            };
            let out = render_frame_with_context(
                &source,
                &cfg,
                &extra_palettes,
                wf,
                args.max_dim,
                Some(&vctx),
            )
            .map_err(|e| e.to_string())?;
            warm_prev = Some(out.frame);
        }
        for bi in 0..blend {
            let tf = total_frames + bi;
            let vctx = VideoFrameContext {
                video_frames: &[],
                prev_rendered: warm_prev.as_ref(),
                audio: None,
            };
            let out = render_frame_with_context(
                &source,
                &cfg,
                &extra_palettes,
                tf,
                args.max_dim,
                Some(&vctx),
            )
            .map_err(|e| e.to_string())?;
            warm_prev = Some(out.frame.clone());
            seq_tail_frames.push(out.frame);
        }
    }

    // Render frame 0 first to determine exact output dimensions and optionally save still_out,
    // then stream all remaining frames directly to ffmpeg stdin without buffering the whole clip in RAM.
    let first_fidx = frame_schedule[0];
    let first_raw = if sequential {
        let vctx = VideoFrameContext {
            video_frames: &[],
            prev_rendered: None,
            audio: None,
        };
        render_frame_with_context(&source, &cfg, &extra_palettes, first_fidx, args.max_dim, Some(&vctx))
            .map_err(|e| e.to_string())?
            .frame
    } else {
        render_frame_at_time(&source, &cfg, &extra_palettes, first_fidx, args.max_dim)
            .map_err(|e| e.to_string())?
            .frame
    };
    let first_frame = if blend > 0 {
        let tail0 = if sequential {
            seq_tail_frames[0].clone()
        } else {
            render_frame_at_time(&source, &cfg, &extra_palettes, total_frames, args.max_dim)
                .map_err(|e| e.to_string())?
                .frame
        };
        blend_frames_rgba(&tail0, &first_raw, seamless_blend_weight(0, blend))
    } else {
        first_raw.clone()
    };

    let render_w = first_frame.width;
    let render_h = first_frame.height;
    let explicit_resize = matches!((args.out_width, args.out_height), (Some(_), Some(_)));
    let (target_w, target_h) = match (args.out_width, args.out_height) {
        (Some(w), Some(h)) => (w + (w % 2), h + (h % 2)),
        _ => (render_w + (render_w % 2), render_h + (render_h % 2)),
    };

    // Only resample when explicit out_width/out_height differs from render size;
    // for odd source dimensions with no explicit resize, pad cleanly instead of stretching 1px with lanczos.
    let vf = if explicit_resize && (target_w != render_w || target_h != render_h) {
        format!("scale={target_w}:{target_h}:flags={}", args.scale_flags)
    } else {
        format!("pad={target_w}:{target_h}:0:0:black")
    };

    let size_arg = format!("{render_w}x{render_h}");
    let fps_str = format!("{fps:.3}");
    let x264_params = format!(
        "keyint={out_frame_count}:min-keyint={out_frame_count}:scenecut=0:bframes=8:ref=6:aq-mode=2"
    );

    let staged_video = StagedTempFile::new(&args.output)?;
    let (mut cmd, active_encoder) = build_rawvideo_mp4_ffmpeg_command(
        render_w,
        render_h,
        target_w,
        target_h,
        &fps_str,
        &vf,
        args.crf,
        &args.x264_preset,
        Some(&x264_params),
        args.hw_encode,
        staged_video.temp_path(),
    );

    let mut child = cmd
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn ffmpeg: {e}"))?;

    let stderr_handle = {
        let stderr = child.stderr.take();
        std::thread::spawn(move || {
            use std::io::Read;
            let mut buf = Vec::new();
            if let Some(s) = stderr {
                let _ = s.take(256 * 1024).read_to_end(&mut buf);
            }
            String::from_utf8_lossy(&buf).trim().to_string()
        })
    };

    let mut write_err: Option<String> = None;
    let still_frame_rgba = if args.still_out.is_some() {
        Some(first_frame.rgba.clone())
    } else {
        None
    };

    if let Some(mut stdin) = child.stdin.take() {
        if let Err(e) = stdin.write_all(&first_frame.rgba) {
            write_err = Some(format!("Failed writing frame 0 to ffmpeg: {e}"));
        } else if sequential {
            let mut prev = first_raw;
            for (idx, &fidx) in frame_schedule.iter().enumerate().skip(1) {
                let vctx = VideoFrameContext {
                    video_frames: &[],
                    prev_rendered: Some(&prev),
                    audio: None,
                };
                let r = render_frame_with_context(
                    &source,
                    &cfg,
                    &extra_palettes,
                    fidx,
                    args.max_dim,
                    Some(&vctx),
                )
                .map_err(|e| e.to_string())?;
                let out_frame = if idx < seq_tail_frames.len() {
                    blend_frames_rgba(
                        &seq_tail_frames[idx],
                        &r.frame,
                        seamless_blend_weight(idx as u32, blend),
                    )
                } else {
                    r.frame.clone()
                };
                if let Err(e) = stdin.write_all(&out_frame.rgba) {
                    write_err = Some(format!("Failed writing frame {fidx} to ffmpeg: {e}"));
                    break;
                }
                prev = r.frame;
            }
        } else {
            let chunk_size: usize = 16;
            let mut next_idx = 1usize;
            while next_idx < frame_schedule.len() {
                let end_idx = (next_idx + chunk_size).min(frame_schedule.len());
                let chunk: Result<Vec<ImageFrame>, String> = (next_idx..end_idx)
                    .into_par_iter()
                    .map(|idx| {
                        let fidx = frame_schedule[idx];
                        let mut frame = render_frame_at_time(
                            &source,
                            &cfg,
                            &extra_palettes,
                            fidx,
                            args.max_dim,
                        )
                        .map(|r| r.frame)
                        .map_err(|e| e.to_string())?;
                        if blend > 0 && (idx as u32) < blend {
                            let tail_frame = render_frame_at_time(
                                &source,
                                &cfg,
                                &extra_palettes,
                                total_frames + idx as u32,
                                args.max_dim,
                            )
                            .map(|r| r.frame)
                            .map_err(|e| e.to_string())?;
                            frame = blend_frames_rgba(
                                &tail_frame,
                                &frame,
                                seamless_blend_weight(idx as u32, blend),
                            );
                        }
                        Ok(frame)
                    })
                    .collect();
                let chunk = chunk?;
                for frame in &chunk {
                    if let Err(e) = stdin.write_all(&frame.rgba) {
                        write_err = Some(format!("Failed writing frame to ffmpeg: {e}"));
                        break;
                    }
                }
                if write_err.is_some() {
                    break;
                }
                next_idx = end_idx;
            }
        }
    }

    if write_err.is_some() {
        let _ = child.kill();
    }
    let status = child
        .wait()
        .map_err(|e| format!("ffmpeg wait error: {e}"))?;
    let stderr_msg = stderr_handle.join().unwrap_or_default();
    if let Some(err) = write_err {
        return Err(if stderr_msg.is_empty() {
            err
        } else {
            format!("ffmpeg failed: {stderr_msg}")
        });
    }
    if !status.success() {
        return Err(format!("ffmpeg failed: {stderr_msg}"));
    }

    // Stage all requested outputs before committing any of them so a failed sidecar
    // (e.g. unwritable or directory-occupied --still-out / --project-out) never overwrites the prior MP4.
    let mut staged_still_opt: Option<StagedTempFile> = None;
    if let (Some(still_path), Some(frame0_rgba)) = (&args.still_out, still_frame_rgba) {
        if std::fs::symlink_metadata(still_path).is_ok_and(|m| m.file_type().is_dir()) {
            return Err(format!(
                "Cannot write still output '{}': destination is a directory",
                still_path.display()
            ));
        }
        let staged_still = StagedTempFile::new(still_path)?;
        // Extract frame 0 from the encoded target dimensions using ffmpeg so still & video match 1:1
        let mut scmd = Command::new("ffmpeg");
        scmd.args([
            "-y",
            "-v",
            "error",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-s",
            &size_arg,
            "-i",
            "-",
            "-vf",
            &vf,
            "-frames:v",
            "1",
        ]);
        if still_path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("webp"))
        {
            scmd.args(["-c:v", "libwebp", "-quality", "92"]);
        }
        scmd.arg(staged_still.temp_path());
        let mut schild = scmd
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Failed to spawn ffmpeg for still: {e}"))?;
        let s_stderr = {
            let se = schild.stderr.take();
            std::thread::spawn(move || {
                use std::io::Read;
                let mut buf = Vec::new();
                if let Some(s) = se {
                    let _ = s.take(64 * 1024).read_to_end(&mut buf);
                }
                String::from_utf8_lossy(&buf).trim().to_string()
            })
        };
        let mut sw_err = None;
        if let Some(mut stdin) = schild.stdin.take() {
            if let Err(e) = stdin.write_all(&frame0_rgba) {
                sw_err = Some(format!("Failed writing still frame: {e}"));
            }
        }
        let sstatus = schild.wait().map_err(|e| e.to_string())?;
        let sstderr_msg = s_stderr.join().unwrap_or_default();
        if let Some(err) = sw_err {
            return Err(if sstderr_msg.is_empty() {
                err
            } else {
                format!("ffmpeg still export failed: {sstderr_msg}")
            });
        }
        if !sstatus.success() {
            return Err(format!("ffmpeg still export failed: {sstderr_msg}"));
        }
        staged_still_opt = Some(staged_still);
    }

    let mut staged_project_opt: Option<StagedTempFile> = None;
    if let Some(proj_path) = &args.project_out {
        validate_output_file_path("--project-out", proj_path)?;
        let src_name = args
            .input
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("source.png");
        let pbytes = save_project_bytes(&source, src_name, &cfg, embedded_palette)
            .map_err(|e| e.to_string())?;
        let staged_proj = StagedTempFile::new(proj_path)?;
        staged_proj.write_bytes(&pbytes)?;
        staged_project_opt = Some(staged_proj);
    }

    // All outputs are fully staged and synced — commit them transactionally with rollback on error.
    let has_still = staged_still_opt.is_some();
    let mut staged_batch = Vec::with_capacity(3);
    staged_batch.push(staged_video);
    if let Some(s) = staged_still_opt {
        staged_batch.push(s);
    }
    if let Some(p) = staged_project_opt {
        staged_batch.push(p);
    }
    let committed_sizes = commit_staged_files(staged_batch)?;
    let video_bytes = committed_sizes[0];
    let still_bytes = if has_still { committed_sizes[1] } else { 0 };

    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    if args.as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "output": args.output,
                "videoBytes": video_bytes,
                "stillOut": args.still_out,
                "stillBytes": still_bytes,
                "projectOut": args.project_out,
                "renderWidth": render_w,
                "renderHeight": render_h,
                "outputWidth": target_w,
                "outputHeight": target_h,
                "sourceFrames": total_frames,
                "encodedFrames": out_frame_count,
                "frames": out_frame_count,
                "fps": fps,
                "crf": args.crf,
                "encoder": active_encoder.codec_name(),
                "hardwareEncode": active_encoder.is_hardware(),
                "elapsedMs": elapsed_ms,
            }))
            .unwrap()
        );
    } else {
        println!(
            "Rendered loop {} ({}x{} -> {}x{}, {}f encoded / {}f source @ {}fps, {}, {:.1} KiB, {:.1} s)",
            args.output.display(),
            render_w,
            render_h,
            target_w,
            target_h,
            out_frame_count,
            total_frames,
            fps,
            active_encoder.codec_name(),
            video_bytes as f64 / 1024.0,
            elapsed_ms / 1000.0,
        );
    }
    Ok(())
}

fn infer_export_format(path: &Path, override_fmt: Option<&str>) -> Result<ExportFormat, String> {
    let ext = override_fmt
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| {
            path.extension()
                .and_then(|s| s.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_else(|| "png".into())
        });
    match ext.as_str() {
        "png" => Ok(ExportFormat::Png),
        "jpg" | "jpeg" => Ok(ExportFormat::Jpg { quality: 92 }),
        "webp" => Ok(ExportFormat::Webp),
        other => Err(format!(
            "Unsupported raster export format '{other}' (expected png, jpg, or webp)"
        )),
    }
}

fn cmd_extract_palette(
    input: &str,
    count: u32,
    method_str: &str,
    name: &str,
    output: Option<&Path>,
    as_json: bool,
) -> Result<(), String> {
    let source = if input.eq_ignore_ascii_case("sample") {
        generate_sample_image(640, 480)
    } else {
        let bytes = std::fs::read(input).map_err(|e| format!("Failed to read '{input}': {e}"))?;
        decode_image_bytes(&bytes).map_err(|e| e.to_string())?
    };
    let method: PaletteExtractionMethod =
        serde_json::from_value(Value::String(method_str.to_string())).map_err(|_| {
            "Invalid --method (expected retro_contrast, oklab_k_means, or median_cut)"
        })?;

    let colors = extract_palette(&source, count, method).map_err(|e| e.to_string())?;
    let pal = Palette {
        id: "extracted".into(),
        name: name.to_string(),
        category: "Extracted".into(),
        colors: colors.clone(),
        builtin: false,
    };

    if let Some(out_p) = output {
        let ext = out_p
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_else(|| "json".into());
        let fmt = match ext.as_str() {
            "hex" => PaletteFileFormat::Hex,
            "gpl" => PaletteFileFormat::Gpl,
            _ => PaletteFileFormat::Json,
        };
        let bytes = export_palette_bytes(&pal, fmt).map_err(|e| e.to_string())?;
        write_bytes_atomic(out_p, &bytes).map_err(|e| e.to_string())?;
    }

    if as_json || output.is_none() {
        let hexes: Vec<String> = colors
            .iter()
            .map(|c| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]))
            .collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "name": pal.name,
                "method": method_str,
                "colors": hexes,
                "rgb": colors,
            }))
            .unwrap()
        );
    } else if let Some(out_p) = output {
        println!("Saved {} extracted colors to {}", colors.len(), out_p.display());
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn cmd_batch(
    inputs: &[PathBuf],
    out_dir: &Path,
    preset: Option<&str>,
    config: Option<&Path>,
    patch: Option<&str>,
    palette: Option<&str>,
    depth: Option<u32>,
    format: &str,
    max_dim: Option<u32>,
    upscale: u32,
    as_json: bool,
) -> Result<(), String> {
    let mut cfg = load_base_config_unpatched(preset, config)?;
    let mut extra_palettes = load_desktop_user_palettes();
    if let Some(pal_arg) = palette {
        apply_cli_palette(&mut cfg, pal_arg, &mut extra_palettes)?;
    }
    cfg = apply_patch_str(&cfg, patch)?;
    if let Some(d) = depth {
        cfg.color.depth = d.clamp(2, 32);
    }
    let resize_mode = match max_dim {
        Some(m) => BatchResizeMode::NormalizeMaxDim { max_dim: m },
        None => BatchResizeMode::KeepOriginal,
    };
    let output_format = match format.to_ascii_lowercase().as_str() {
        "png" => BatchOutputFormat::Png,
        "jpg" | "jpeg" => BatchOutputFormat::Jpg { quality: 92 },
        "webp" => BatchOutputFormat::Webp,
        "svg" | "svg-black" | "svg_black" => BatchOutputFormat::SvgBlack,
        "svg-color" | "svg_color" => BatchOutputFormat::SvgColor,
        "svg-riso" | "svg_riso" | "svg-riso-plates" | "svg_riso_plates" => {
            BatchOutputFormat::SvgRisoPlates
        }
        "svg-plotter" | "svg_plotter" | "svg-strokes" | "svg_strokes" => {
            BatchOutputFormat::SvgPlotter
        }
        "svg-mosaic" | "svg_mosaic" | "svg-mosaic-polygons" | "svg_mosaic_polygons" => {
            BatchOutputFormat::SvgMosaic
        }
        "txt" | "ascii-txt" | "ascii_txt" => BatchOutputFormat::AsciiTxt,
        other => {
            return Err(format!(
                "Unsupported batch format '{other}' (expected png, jpg, webp, svg-black, svg-color, svg-riso, svg-plotter, svg-mosaic, or txt)"
            ));
        }
    };
    let report = run_batch_processing(
        inputs,
        out_dir,
        &cfg,
        &extra_palettes,
        resize_mode,
        output_format,
        upscale,
    )?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&report).unwrap());
    } else {
        println!(
            "Batch complete: {} processed, {} failed ({} bytes)",
            report.processed, report.failed, report.total_bytes
        );
        for err in &report.errors {
            eprintln!("  ! {err}");
        }
    }
    if report.failed > 0 {
        return Err(format!(
            "Batch finished with {} failed file(s) out of {}",
            report.failed,
            report.processed + report.failed
        ));
    }
    Ok(())
}

fn cmd_live(sock_path: &Path, action: LiveAction) -> Result<(), String> {
    let req = match action {
        LiveAction::Ping => ControlRequest {
            command: "ping".into(),
            args: json!({}),
        },
        LiveAction::State => ControlRequest {
            command: "get_state".into(),
            args: json!({}),
        },
        LiveAction::Schema => ControlRequest {
            command: "schema".into(),
            args: json!({}),
        },
        LiveAction::LoadImage { path } => {
            let abs = std::fs::canonicalize(&path).unwrap_or(path);
            ControlRequest {
                command: "load_image".into(),
                args: json!({ "path": abs }),
            }
        }
        LiveAction::LoadSample { width, height } => ControlRequest {
            command: "load_sample".into(),
            args: json!({ "width": width, "height": height }),
        },
        LiveAction::LoadVideo { path, expert } => {
            let abs = std::fs::canonicalize(&path).unwrap_or(path);
            ControlRequest {
                command: "load_video".into(),
                args: json!({ "path": abs, "expertMode": expert }),
            }
        }
        LiveAction::Patch { json: raw } => {
            let val: Value =
                serde_json::from_str(&raw).map_err(|e| format!("Invalid patch JSON: {e}"))?;
            ControlRequest {
                command: "patch_config".into(),
                args: json!({ "patch": val }),
            }
        }
        LiveAction::SetConfig { path } => {
            let raw = std::fs::read_to_string(&path)
                .map_err(|e| format!("Failed to read config: {e}"))?;
            let val: Value =
                serde_json::from_str(&raw).map_err(|e| format!("Invalid JSON: {e}"))?;
            ControlRequest {
                command: "set_config".into(),
                args: json!({ "config": val }),
            }
        }
        LiveAction::ApplyPreset { preset_id } => ControlRequest {
            command: "apply_preset".into(),
            args: json!({ "presetId": preset_id }),
        },
        LiveAction::AddEffect { kind, params } => {
            let mut obj = serde_json::Map::new();
            obj.insert("kind".into(), Value::String(kind));
            if let Some(s) = params {
                let parsed = serde_json::from_str::<Value>(&s)
                    .map_err(|e| format!("Invalid --params JSON: {e}"))?;
                obj.insert("params".into(), parsed);
            }
            ControlRequest {
                command: "add_effect".into(),
                args: Value::Object(obj),
            }
        }
        LiveAction::RemoveEffect { id } => ControlRequest {
            command: "remove_effect".into(),
            args: json!({ "id": id }),
        },
        LiveAction::ReorderEffect { id, index } => ControlRequest {
            command: "reorder_effect".into(),
            args: json!({ "id": id, "index": index }),
        },
        LiveAction::ClearEffects => ControlRequest {
            command: "clear_effects".into(),
            args: json!({}),
        },
        LiveAction::ImportPalette { path, no_select } => {
            let abs = std::fs::canonicalize(&path).unwrap_or(path);
            ControlRequest {
                command: "import_palette".into(),
                args: json!({ "path": abs, "select": !no_select }),
            }
        }
        LiveAction::ExtractPalette {
            count,
            method,
            save,
            no_apply,
        } => ControlRequest {
            command: "extract_palette".into(),
            args: json!({
                "count": count,
                "method": method,
                "saveName": save,
                "apply": !no_apply,
            }),
        },
        LiveAction::Frame { index } => ControlRequest {
            command: "set_frame".into(),
            args: json!({ "frame": index }),
        },
        LiveAction::Ui { split, timeline } => ControlRequest {
            command: "set_ui".into(),
            args: json!({ "splitCompare": split, "showTimeline": timeline }),
        },
        LiveAction::Snapshot { output, max_dim } => {
            let abs = absolutize_output(&output);
            ControlRequest {
                command: "snapshot".into(),
                args: json!({ "path": abs, "format": "png", "maxDim": max_dim }),
            }
        }
        LiveAction::Export {
            output,
            format,
            upscale,
        } => {
            let abs = absolutize_output(&output);
            ControlRequest {
                command: "export".into(),
                args: json!({ "path": abs, "format": format, "upscale": upscale }),
            }
        }
        LiveAction::SaveProject {
            output,
            allow_lossy,
        } => {
            let abs = absolutize_output(&output);
            ControlRequest {
                command: "save_project".into(),
                args: json!({ "path": abs, "allowLossy": allow_lossy }),
            }
        }
        LiveAction::OpenProject { path } => {
            let abs = std::fs::canonicalize(&path).unwrap_or(path);
            ControlRequest {
                command: "open_project".into(),
                args: json!({ "path": abs }),
            }
        }
        LiveAction::Raw { command, args } => {
            let parsed = match args {
                Some(s) => serde_json::from_str::<Value>(&s)
                    .map_err(|e| format!("Invalid --args JSON: {e}"))?,
                None => json!({}),
            };
            ControlRequest {
                command,
                args: parsed,
            }
        }
    };

    let resp = send_unix_request(sock_path, &req)?;
    if resp.ok {
        if let Some(res) = resp.result {
            println!("{}", serde_json::to_string_pretty(&res).unwrap());
        } else {
            println!("{{\"ok\":true}}");
        }
        Ok(())
    } else {
        Err(resp
            .error
            .unwrap_or_else(|| "Unknown remote control error".into()))
    }
}

fn absolutize_output(p: &Path) -> PathBuf {
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(p))
            .unwrap_or_else(|_| p.to_path_buf())
    }
}

#[cfg(unix)]
fn send_unix_request(sock_path: &Path, req: &ControlRequest) -> Result<ControlResponse, String> {
    use std::io::Read;
    use std::os::unix::net::UnixStream;
    use std::time::Duration;

    let mut stream = UnixStream::connect(sock_path).map_err(|e| {
        format!(
            "Could not connect to running Chromoth desktop app at {} ({e}). Is Chromoth running?",
            sock_path.display()
        )
    })?;
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
    let mut payload = serde_json::to_string(req).map_err(|e| e.to_string())?;
    payload.push('\n');
    stream
        .write_all(payload.as_bytes())
        .map_err(|e| format!("Failed sending control request: {e}"))?;
    stream.flush().map_err(|e| e.to_string())?;

    const MAX_RESP_BYTES: u64 = 32 * 1024 * 1024;
    let mut reader = BufReader::new(stream).take(MAX_RESP_BYTES + 1);
    let mut line = String::new();
    let n = reader
        .read_line(&mut line)
        .map_err(|e| format!("Failed reading control response: {e}"))?;
    if n as u64 > MAX_RESP_BYTES {
        return Err("Control response exceeded 32 MiB limit".into());
    }
    serde_json::from_str(&line).map_err(|e| format!("Malformed control response: {e}"))
}

#[cfg(not(unix))]
fn send_unix_request(_sock_path: &Path, _req: &ControlRequest) -> Result<ControlResponse, String> {
    Err("Live Unix socket control is currently supported on Linux/macOS".into())
}

const DEFAULT_BENCH_PRESETS: &[&str] = &[
    "builtin_cinestill_anamorphic",
    "builtin_rain_noir_lens",
    "builtin_kintsugi_gold_press",
    "builtin_trinitron_macro_dichroic",
    "builtin_brutalist_cv_hud",
    "builtin_mac_1bit",
];

fn parse_bench_size(token: &str) -> Result<(String, u32, u32), String> {
    let t = token.trim().to_ascii_lowercase();
    match t.as_str() {
        "720p" => Ok(("720p".into(), 1280, 720)),
        "1080p" => Ok(("1080p".into(), 1920, 1080)),
        "4k" | "2160p" => Ok(("4k".into(), 3840, 2160)),
        _ => {
            let (ws, hs) = t
                .split_once('x')
                .ok_or_else(|| format!("Invalid bench size '{token}' (expected 720p, 1080p, 4k, or WxH)"))?;
            let w: u32 = ws
                .parse()
                .map_err(|_| format!("Invalid width in bench size '{token}'"))?;
            let h: u32 = hs
                .parse()
                .map_err(|_| format!("Invalid height in bench size '{token}'"))?;
            if w < 64 || h < 64 || w > 8192 || h > 8192 {
                return Err(format!("Bench size '{token}' out of range (64..=8192)"));
            }
            Ok((format!("{w}x{h}"), w, h))
        }
    }
}

fn cmd_info(gpu_only: bool, as_json: bool) -> Result<(), String> {
    let gpu = probe_gpu_backend();
    let hw_video = probe_hw_h264_encoder();
    if as_json {
        let payload = if gpu_only {
            serde_json::to_value(&gpu).map_err(|e| e.to_string())?
        } else {
            json!({
                "version": env!("CARGO_PKG_VERSION"),
                "backendPreference": get_compute_backend().as_str(),
                "gpu": gpu,
                "hwVideo": hw_video,
            })
        };
        println!(
            "{}",
            serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?
        );
        return Ok(());
    }
    println!("Chromoth v{}", env!("CARGO_PKG_VERSION"));
    println!("Compute Preference: {}", gpu.active_preference.as_str());
    println!(
        "GPU Adapter:        {} ({})",
        if gpu.available { &gpu.name } else { "Unavailable (CPU fallback)" },
        if gpu.available {
            format!("{} / {}, max_tex={}px", gpu.backend, gpu.driver, gpu.max_texture_dimension_2d)
        } else {
            gpu.error.clone().unwrap_or_else(|| "cpu".into())
        }
    );
    if !gpu_only {
        println!(
            "HW Video Encode:    {} ({})",
            hw_video.encoder.codec_name(),
            hw_video.label
        );
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn cmd_bench(
    sizes_arg: &str,
    presets_arg: Option<&str>,
    iterations: u32,
    warmup: u32,
    include_encode: bool,
    output_path: Option<&Path>,
    compare_path: Option<&Path>,
    as_json: bool,
) -> Result<(), String> {
    let iters = iterations.max(1);
    let sizes: Vec<(String, u32, u32)> = sizes_arg
        .split(',')
        .filter(|s| !s.trim().is_empty())
        .map(parse_bench_size)
        .collect::<Result<_, _>>()?;
    if sizes.is_empty() {
        return Err("At least one benchmark size is required".into());
    }

    let all_presets = builtin_presets();
    let preset_ids: Vec<String> = match presets_arg {
        Some(raw) => raw
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        None => DEFAULT_BENCH_PRESETS.iter().map(|s| (*s).to_string()).collect(),
    };
    if preset_ids.is_empty() {
        return Err("At least one preset ID is required".into());
    }

    let mut selected = Vec::with_capacity(preset_ids.len());
    for pid in &preset_ids {
        let p = all_presets
            .iter()
            .find(|p| p.id == *pid)
            .ok_or_else(|| format!("Unknown built-in preset '{pid}'"))?;
        selected.push(p);
    }

    let mut rows = Vec::new();
    for (label, w, h) in &sizes {
        let source = generate_sample_image(*w, *h);
        for preset in &selected {
            for _ in 0..warmup {
                let _ = render_frame_profiled(&source, &preset.config, &[], 0, None, None)
                    .map_err(|e| e.to_string())?;
            }

            let mut sum_prepare = 0.0;
            let mut sum_adjust = 0.0;
            let mut sum_mode = 0.0;
            let mut sum_effects = 0.0;
            let mut sum_comp = 0.0;
            let mut sum_total = 0.0;
            let mut sum_encode = 0.0;
            let mut primary_mode = String::new();
            let mut layer_sums: Vec<(usize, String, String, f64)> = Vec::new();

            for _ in 0..iters {
                let (out, prof) =
                    render_frame_profiled(&source, &preset.config, &[], 0, None, None)
                        .map_err(|e| e.to_string())?;
                sum_prepare += prof.prepare_ms;
                sum_adjust += prof.pre_adjust_ms;
                sum_mode += prof.primary_mode_ms;
                sum_effects += prof.effects_total_ms;
                sum_comp += prof.compositor_ms;
                sum_total += prof.total_ms;
                primary_mode = prof.primary_mode;

                if layer_sums.is_empty() {
                    for l in &prof.effect_layers {
                        layer_sums.push((
                            l.layer_index,
                            l.effect.clone(),
                            l.backend.clone(),
                            l.elapsed_ms,
                        ));
                    }
                } else {
                    for (acc, l) in layer_sums.iter_mut().zip(prof.effect_layers.iter()) {
                        acc.3 += l.elapsed_ms;
                    }
                }

                if include_encode {
                    let t_enc = Instant::now();
                    let _ = encode_png_bytes(&out.frame).map_err(|e| e.to_string())?;
                    sum_encode += t_enc.elapsed().as_secs_f64() * 1000.0;
                }
            }

            let n = iters as f64;
            let avg_total = sum_total / n;
            let avg_encode = if include_encode {
                Some(sum_encode / n)
            } else {
                None
            };
            let effect_breakdown: Vec<serde_json::Value> = layer_sums
                .into_iter()
                .map(|(idx, effect, backend, sum_ms)| {
                    json!({
                        "layerIndex": idx,
                        "effect": effect,
                        "backend": backend,
                        "elapsedMs": (sum_ms / n * 100.0).round() / 100.0,
                    })
                })
                .collect();

            let row_backend = if effect_breakdown
                .iter()
                .any(|e| e.get("backend").and_then(|v| v.as_str()) == Some("gpu"))
            {
                "gpu"
            } else {
                "cpu"
            };
            rows.push(json!({
                "size": label,
                "width": w,
                "height": h,
                "presetId": preset.id,
                "presetName": preset.name,
                "backend": row_backend,
                "iterations": iters,
                "prepareMs": (sum_prepare / n * 100.0).round() / 100.0,
                "preAdjustMs": (sum_adjust / n * 100.0).round() / 100.0,
                "primaryMode": primary_mode,
                "primaryModeMs": (sum_mode / n * 100.0).round() / 100.0,
                "effectsTotalMs": (sum_effects / n * 100.0).round() / 100.0,
                "compositorMs": (sum_comp / n * 100.0).round() / 100.0,
                "totalMs": (avg_total * 100.0).round() / 100.0,
                "fps": if avg_total > 0.0 { (1000.0 / avg_total * 10.0).round() / 10.0 } else { 0.0 },
                "pngEncodeMs": avg_encode.map(|ms| (ms * 100.0).round() / 100.0),
                "effectLayers": effect_breakdown,
            }));
        }
    }

    let gpu_info = probe_gpu_backend();
    let backend_label = match get_compute_backend() {
        ComputeBackend::Cpu => "cpu",
        _ if gpu_info.available => "gpu",
        _ => "cpu",
    };

    // Optional baseline comparison map keyed by (size, presetId) -> (totalMs, effectsTotalMs)
    let mut baseline_map: std::collections::HashMap<(String, String), (f64, f64)> =
        std::collections::HashMap::new();
    if let Some(cmp_path) = compare_path {
        let raw = std::fs::read_to_string(cmp_path)
            .map_err(|e| format!("Failed to read baseline '{}': {e}", cmp_path.display()))?;
        let val: serde_json::Value = serde_json::from_str(&raw)
            .map_err(|e| format!("Invalid baseline JSON '{}': {e}", cmp_path.display()))?;
        if let Some(arr) = val.get("results").and_then(|v| v.as_array()) {
            for item in arr {
                if let (Some(sz), Some(pid), Some(tot)) = (
                    item.get("size").and_then(|v| v.as_str()),
                    item.get("presetId").and_then(|v| v.as_str()),
                    item.get("totalMs").and_then(|v| v.as_f64()),
                ) {
                    let fx = item
                        .get("effectsTotalMs")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    baseline_map.insert((sz.to_string(), pid.to_string()), (tot, fx));
                }
            }
        }
    }

    let report = json!({
        "version": env!("CARGO_PKG_VERSION"),
        "backend": backend_label,
        "gpu": gpu_info,
        "iterations": iters,
        "warmup": warmup,
        "includeEncode": include_encode,
        "results": rows,
    });

    if let Some(out_path) = output_path {
        let bytes = serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?;
        write_bytes_atomic(out_path, &bytes).map_err(|e| e.to_string())?;
    }

    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
        );
    } else {
        let has_cmp = !baseline_map.is_empty();
        println!(
            "{:<7} {:<34} {:>8} {:>8} {:>9} {:>9} {:>7}{}{}",
            "SIZE",
            "PRESET",
            "PREP ms",
            "MODE ms",
            "FX ms",
            "TOTAL ms",
            "FPS",
            if include_encode { "  PNG ms" } else { "" },
            if has_cmp { "  BASE ms  SPEEDUP" } else { "" },
        );
        let width_line = 87 + if include_encode { 8 } else { 0 } + if has_cmp { 18 } else { 0 };
        println!("{}", "-".repeat(width_line));
        for r in report["results"].as_array().unwrap() {
            let sz = r["size"].as_str().unwrap_or("");
            let pid = r["presetId"].as_str().unwrap_or("");
            let tot = r["totalMs"].as_f64().unwrap_or(0.0);
            let png_col = if include_encode {
                format!("  {:>6.1}", r["pngEncodeMs"].as_f64().unwrap_or(0.0))
            } else {
                String::new()
            };
            let cmp_col = if has_cmp {
                if let Some(&(base_tot, _)) = baseline_map.get(&(sz.to_string(), pid.to_string())) {
                    let mult = if tot > 0.01 { base_tot / tot } else { 0.0 };
                    format!("  {:>7.1}  {:>6.2}x", base_tot, mult)
                } else {
                    "      n/a      n/a".to_string()
                }
            } else {
                String::new()
            };
            println!(
                "{:<7} {:<34} {:>8.1} {:>8.1} {:>9.1} {:>9.1} {:>7.1}{}{}",
                sz,
                pid,
                r["prepareMs"].as_f64().unwrap_or(0.0) + r["preAdjustMs"].as_f64().unwrap_or(0.0),
                r["primaryModeMs"].as_f64().unwrap_or(0.0),
                r["effectsTotalMs"].as_f64().unwrap_or(0.0),
                tot,
                r["fps"].as_f64().unwrap_or(0.0),
                png_col,
                cmp_col,
            );
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_test_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "chromoth_cli_test_{label}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn validate_output_file_path_rejects_trailing_slash_and_dirs() {
        let dir = unique_test_dir("trailing_slash");
        let existing = dir.join("saved.chromoth");
        std::fs::write(&existing, b"original-project").unwrap();
        let trailing = PathBuf::from(format!("{}/", existing.display()));
        assert!(validate_output_file_path("--project-out", &trailing).is_err());
        assert!(validate_output_file_path("--project-out", &dir).is_err());
        assert!(validate_output_file_path("--project-out", &existing).is_ok());
        assert_eq!(std::fs::read(&existing).unwrap(), b"original-project");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn commit_staged_files_rolls_back_earlier_targets_on_later_rename_failure() {
        let dir = unique_test_dir("tx_rollback");
        let movie = dir.join("movie.mp4");
        let cover = dir.join("cover.png");
        let new_sidecar = dir.join("brand_new.txt");
        let project = dir.join("saved.chromoth");

        std::fs::write(&movie, b"four-frame-movie").unwrap();
        std::fs::write(&cover, b"original-cover").unwrap();
        std::fs::write(&project, b"original-project").unwrap();

        let s_movie = StagedTempFile::new(&movie).unwrap();
        s_movie.write_bytes(b"one-frame-movie").unwrap();
        let s_cover = StagedTempFile::new(&cover).unwrap();
        s_cover.write_bytes(b"new-cover").unwrap();
        let s_new = StagedTempFile::new(&new_sidecar).unwrap();
        s_new.write_bytes(b"transient").unwrap();
        let s_proj = StagedTempFile::new(&project).unwrap();
        s_proj.write_bytes(b"new-project").unwrap();

        let err = commit_staged_files_with_rename(
            vec![s_movie, s_cover, s_new, s_proj],
            |src, dst| {
                if dst == project {
                    Err(std::io::Error::new(
                        std::io::ErrorKind::ResourceBusy,
                        "simulated EBUSY mountpoint",
                    ))
                } else {
                    std::fs::rename(src, dst)
                }
            },
        )
        .unwrap_err();
        assert!(err.contains("Failed finalizing"));

        // Existing targets restored byte-for-byte; newly created target removed; zero temp/bak files left.
        assert_eq!(std::fs::read(&movie).unwrap(), b"four-frame-movie");
        assert_eq!(std::fs::read(&cover).unwrap(), b"original-cover");
        assert_eq!(std::fs::read(&project).unwrap(), b"original-project");
        assert!(!new_sidecar.exists());
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(".chromoth_"))
            .collect();
        assert!(leftovers.is_empty(), "leftover temp/backup files: {leftovers:?}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn commit_staged_files_succeeds_and_cleans_up_backups() {
        let dir = unique_test_dir("tx_ok");
        let movie = dir.join("movie.mp4");
        let cover = dir.join("cover.png");
        std::fs::write(&movie, b"old-movie").unwrap();
        std::fs::write(&cover, b"old-cover").unwrap();

        let s_movie = StagedTempFile::new(&movie).unwrap();
        s_movie.write_bytes(b"new-movie-bytes").unwrap();
        let s_cover = StagedTempFile::new(&cover).unwrap();
        s_cover.write_bytes(b"new-cover-bytes").unwrap();

        let sizes = commit_staged_files(vec![s_movie, s_cover]).unwrap();
        assert_eq!(sizes, vec![15, 15]);
        assert_eq!(std::fs::read(&movie).unwrap(), b"new-movie-bytes");
        assert_eq!(std::fs::read(&cover).unwrap(), b"new-cover-bytes");

        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(".chromoth_"))
            .collect();
        assert!(leftovers.is_empty(), "leftover temp/backup files: {leftovers:?}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn commit_staged_files_preserves_write_only_0200_sidecars() {
        use std::os::unix::fs::PermissionsExt;

        let dir = unique_test_dir("mode_0200");
        let movie = dir.join("movie.mp4");
        let cover = dir.join("cover.png");
        let project = dir.join("saved.chromoth");
        std::fs::write(&movie, b"old-movie").unwrap();
        std::fs::write(&cover, b"old-cover").unwrap();
        std::fs::write(&project, b"old-project").unwrap();
        std::fs::set_permissions(&cover, std::fs::Permissions::from_mode(0o200)).unwrap();
        std::fs::set_permissions(&project, std::fs::Permissions::from_mode(0o200)).unwrap();

        let s_movie = StagedTempFile::new(&movie).unwrap();
        s_movie.write_bytes(b"new-movie").unwrap();
        let s_cover = StagedTempFile::new(&cover).unwrap();
        s_cover.write_bytes(b"new-cover").unwrap();
        let s_proj = StagedTempFile::new(&project).unwrap();
        s_proj.write_bytes(b"new-project").unwrap();

        commit_staged_files(vec![s_movie, s_cover, s_proj]).unwrap();

        assert_eq!(
            std::fs::metadata(&cover).unwrap().permissions().mode() & 0o777,
            0o200
        );
        assert_eq!(
            std::fs::metadata(&project).unwrap().permissions().mode() & 0o777,
            0o200
        );
        std::fs::set_permissions(&cover, std::fs::Permissions::from_mode(0o600)).unwrap();
        std::fs::set_permissions(&project, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(std::fs::read(&movie).unwrap(), b"new-movie");
        assert_eq!(std::fs::read(&cover).unwrap(), b"new-cover");
        assert_eq!(std::fs::read(&project).unwrap(), b"new-project");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn commit_staged_files_reports_failed_rollback_and_surviving_backup_path() {
        let dir = unique_test_dir("tx_rollback_err");
        let movie = dir.join("movie.mp4");
        let cover = dir.join("cover.png");
        let project = dir.join("saved.chromoth");

        std::fs::write(&movie, b"four-frame-movie").unwrap();
        std::fs::write(&cover, b"original-cover").unwrap();
        std::fs::write(&project, b"original-project").unwrap();

        let s_movie = StagedTempFile::new(&movie).unwrap();
        s_movie.write_bytes(b"one-frame-movie").unwrap();
        let s_cover = StagedTempFile::new(&cover).unwrap();
        s_cover.write_bytes(b"new-cover").unwrap();
        let s_proj = StagedTempFile::new(&project).unwrap();
        s_proj.write_bytes(b"new-project").unwrap();

        let err = commit_staged_files_with_rename(vec![s_movie, s_cover, s_proj], |src, dst| {
            if dst == project {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::ResourceBusy,
                    "simulated EBUSY mountpoint",
                ));
            }
            if dst == movie
                && src
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with(".chromoth_bak_"))
            {
                return Err(std::io::Error::other(
                    "simulated EIO restoring movie backup",
                ));
            }
            std::fs::rename(src, dst)
        })
        .unwrap_err();

        assert!(err.contains("Failed finalizing"));
        assert!(err.contains("rollback incomplete"));
        assert!(err.contains("movie.mp4"));
        assert!(err.contains(".chromoth_bak_"));
        assert_eq!(std::fs::read(&cover).unwrap(), b"original-cover");
        assert_eq!(std::fs::read(&project).unwrap(), b"original-project");

        // Surviving backup of movie.mp4 must still exist with the original 4-frame contents.
        let surviving_backups: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().starts_with(".chromoth_bak_"))
            .collect();
        assert_eq!(surviving_backups.len(), 1);
        assert_eq!(
            std::fs::read(surviving_backups[0].path()).unwrap(),
            b"four-frame-movie"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn staged_temp_file_keeps_0600_during_staging_and_rejects_readonly_0444() {
        use std::os::unix::fs::PermissionsExt;

        let dir = unique_test_dir("mode_0600_0444");
        let priv_file = dir.join("private.chromoth");
        std::fs::write(&priv_file, b"secret-old").unwrap();
        std::fs::set_permissions(&priv_file, std::fs::Permissions::from_mode(0o600)).unwrap();

        let staged = StagedTempFile::new(&priv_file).unwrap();
        assert_eq!(
            std::fs::metadata(staged.temp_path()).unwrap().permissions().mode() & 0o777,
            0o600
        );
        staged.write_bytes(b"secret-new").unwrap();
        assert_eq!(
            std::fs::metadata(staged.temp_path()).unwrap().permissions().mode() & 0o777,
            0o600
        );
        commit_staged_files(vec![staged]).unwrap();
        assert_eq!(
            std::fs::metadata(&priv_file).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(std::fs::read(&priv_file).unwrap(), b"secret-new");

        // Read-only 0444 destination must be rejected before staging or modifying anything.
        let ro_file = dir.join("readonly.png");
        std::fs::write(&ro_file, b"keep-readonly").unwrap();
        std::fs::set_permissions(&ro_file, std::fs::Permissions::from_mode(0o444)).unwrap();
        assert!(validate_output_file_path("--still-out", &ro_file).is_err());
        assert!(StagedTempFile::new(&ro_file).is_err());
        assert_eq!(std::fs::read(&ro_file).unwrap(), b"keep-readonly");
        std::fs::set_permissions(&ro_file, std::fs::Permissions::from_mode(0o600)).unwrap();

        let _ = std::fs::remove_dir_all(&dir);
    }
}
