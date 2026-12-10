mod control_server;
mod palette_store;
mod preset_store;
mod video;

use std::borrow::Cow;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use chromoth_core::{
    algorithm_registry, ascii_charsets, blend_frames_rgba, config_needs_sequential_frames,
    cv_models_status, decode_image_bytes, download_cv_model, effective_loop_blend,
    encode_png_bytes, export_frame_to_svg, export_image_to_path_with_marks, export_mosaic_to_svg,
    export_palette_bytes, export_palettes_zip_bytes,
    export_plotter_to_svg_with_context,
    export_preset_bytes, export_riso_plates_to_svg_with_print_marks, extract_palette,
    generate_sample_image, import_palette_bytes, import_preset_bytes,
    import_shape_mask_from_image, load_project_file, ping_pong_sequence, probe_hw_h264_encoder,
    render_ascii_text, render_frame_deterministic, render_frame_with_context, riso_ink_catalog,
    run_batch_processing, save_project_bytes, seamless_blend_weight,
    validate_export_memory_budget as core_validate_export_memory_budget, write_bytes_atomic,
    AlgorithmDescriptor, AsciiCharset, AudioFrameEnvelope, BatchOutputFormat, BatchReport,
    BatchResizeMode, CropMarkStyle, CustomShape, CvModelId, CvModelInfo, ExportFormat,
    HwEncodeMode, HwVideoProbe, ImageFrame, LoopMode, Palette, PaletteExtractionMethod,
    PaletteFileFormat, PipelineConfig, Preset, PrintMarksConfig, RenderMode, RenderOutput,
    RisoInkSpec, SvgExportMode, VideoFrameContext,
};
use palette_store::PaletteStore;
use preset_store::PresetStore;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use video::{
    decode_video_frames, extract_audio_envelopes, AnimationExportFormat, AnimationStreamEncoder,
};

#[derive(Clone)]
pub(crate) struct PinnedSource {
    pub(crate) name: String,
    pub(crate) frames: Arc<Vec<ImageFrame>>,
    pub(crate) is_video: bool,
    pub(crate) video_fps: f32,
    pub(crate) truncated: bool,
    pub(crate) audio_envelopes: Vec<AudioFrameEnvelope>,
    pub(crate) audio_name: Option<String>,
}

pub(crate) struct SessionState {
    pub(crate) source_id: u64,
    pub(crate) source_name: String,
    pub(crate) frames: Arc<Vec<ImageFrame>>,
    pub(crate) is_video: bool,
    pub(crate) video_fps: f32,
    pub(crate) truncated: bool,
    pub(crate) audio_envelopes: Vec<AudioFrameEnvelope>,
    pub(crate) audio_name: Option<String>,
    pub(crate) audio_revision: u64,
    pub(crate) pinned_source: Option<PinnedSource>,
    /// `(frame_index, config_sig, rendered_frame)` for sequential preview feedback continuity.
    pub(crate) last_rendered: Option<(u32, u64, ImageFrame)>,
    pub(crate) latest_generation: u64,
    pub(crate) live_config: PipelineConfig,
    pub(crate) current_frame: u32,
    pub(crate) split_compare: bool,
    pub(crate) show_timeline: bool,
}

pub(crate) struct SessionRenderInputs {
    pub(crate) frames: Arc<Vec<ImageFrame>>,
    pub(crate) is_video: bool,
    pub(crate) audio_envs: Option<Vec<AudioFrameEnvelope>>,
}

impl SessionRenderInputs {
    pub(crate) fn frame_for(&self, frame_index: u32) -> Result<&ImageFrame, String> {
        if self.frames.is_empty() {
            return Err("No source image loaded".to_string());
        }
        let idx = if self.is_video {
            (frame_index as usize).min(self.frames.len() - 1)
        } else {
            0
        };
        Ok(&self.frames[idx])
    }
}

pub(crate) fn snapshot_session_render_inputs(
    guard: &SessionState,
    _frame_index: u32,
) -> Result<SessionRenderInputs, String> {
    if guard.frames.is_empty() {
        return Err("No source image loaded".to_string());
    }
    let audio_envs = if !guard.audio_envelopes.is_empty() {
        Some(guard.audio_envelopes.clone())
    } else {
        None
    };
    Ok(SessionRenderInputs {
        frames: Arc::clone(&guard.frames),
        is_video: guard.is_video,
        audio_envs,
    })
}

pub(crate) fn validate_export_memory_budget(
    width: u32,
    height: u32,
    upscale_factor: u32,
) -> Result<(), String> {
    core_validate_export_memory_budget(width, height, upscale_factor)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Renders a single session frame deterministically with full video-history, audio-envelope,
/// and bounded sequential feedback replay so still export, clipboard copy, SVG export, and
/// Live Control snapshots always match sequential playback.
pub(crate) fn render_session_frame_deterministic(
    inputs: &SessionRenderInputs,
    config: &PipelineConfig,
    user_palettes: &[Palette],
    frame_index: u32,
    max_dim: Option<u32>,
) -> Result<RenderOutput, String> {
    render_frame_deterministic(
        inputs.frames.as_slice(),
        inputs.is_video,
        config,
        user_palettes,
        inputs.audio_envs.as_deref(),
        frame_index,
        max_dim,
    )
    .map_err(|e| e.to_string())
}

fn compute_render_sig(
    config: &PipelineConfig,
    user_palettes: &[Palette],
    max_dim: Option<u32>,
    audio_rev: u64,
) -> u64 {
    let mut hasher = DefaultHasher::new();
    if let Ok(json) = serde_json::to_string(config) {
        json.hash(&mut hasher);
    }
    if let Some(active_pal) = user_palettes.iter().find(|p| p.id == config.color.palette_id) {
        active_pal.colors.hash(&mut hasher);
    }
    max_dim.hash(&mut hasher);
    audio_rev.hash(&mut hasher);
    hasher.finish()
}

pub(crate) fn restore_embedded_palette(
    store: &mut PaletteStore,
    config: &mut PipelineConfig,
    embedded: Option<Palette>,
) -> Result<(), String> {
    let Some(mut emb) = embedded else {
        return Ok(());
    };
    if let Some(existing) = store.find(&emb.id) {
        if existing.colors == emb.colors {
            return Ok(());
        }
        // Preserve archived project colors under a unique project-scoped ID rather than silently
        // substituting a modified local palette with the same ID.
        let mut hasher = DefaultHasher::new();
        emb.colors.hash(&mut hasher);
        let suffix = format!("{:06x}", hasher.finish() & 0x00ff_ffff);
        let new_id = format!("{}__proj_{suffix}", emb.id);
        emb.id = new_id.clone();
        emb.name = format!("{} (Project)", emb.name);
        emb.builtin = false;
        config.color.palette_id = new_id;
    } else {
        emb.builtin = false;
    }
    store.upsert(emb)?;
    Ok(())
}

impl SessionState {
    pub(crate) fn frame_for_index(&self, frame_index: u32) -> Option<ImageFrame> {
        if self.frames.is_empty() {
            return None;
        }
        let idx = if self.is_video {
            (frame_index as usize).min(self.frames.len() - 1)
        } else {
            0
        };
        Some(self.frames[idx].clone())
    }
}

pub(crate) struct AppState {
    pub(crate) session: Mutex<SessionState>,
    pub(crate) palettes: Mutex<PaletteStore>,
    pub(crate) presets: Mutex<PresetStore>,
    pub(crate) control_socket: PathBuf,
    pub(crate) export_cancel: Arc<AtomicBool>,
    pub(crate) startup_file: Mutex<Option<String>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AnimationExportProgress {
    phase: String,
    completed: u32,
    total: u32,
    percent: f32,
    path: String,
    format: AnimationExportFormat,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct EngineMetadata {
    algorithms: Vec<AlgorithmDescriptor>,
    ascii_charsets: Vec<AsciiCharset>,
    riso_inks: Vec<RisoInkSpec>,
    palettes: Vec<Palette>,
    presets: Vec<Preset>,
    default_config: PipelineConfig,
    control_socket: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SourceInfo {
    pub(crate) source_id: u64,
    pub(crate) name: String,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) original_data_url: String,
    pub(crate) is_video: bool,
    pub(crate) frame_count: u32,
    pub(crate) fps: f32,
    pub(crate) truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) audio_track: Option<AudioTrackInfo>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RenderPreviewRequest {
    source_id: u64,
    generation: u64,
    config: PipelineConfig,
    frame_index: Option<u32>,
    max_preview_dim: Option<u32>,
    #[serde(default)]
    include_original: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AnimationExportRequest {
    source_id: u64,
    path: String,
    config: PipelineConfig,
    format: AnimationExportFormat,
    fps: f32,
    start_frame: u32,
    end_frame: u32,
    #[serde(default)]
    hw_encode: HwEncodeMode,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AnimationExportResponse {
    path: String,
    bytes_written: u64,
    frames_exported: u32,
    width: u32,
    height: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RenderPreviewResponse {
    source_id: u64,
    generation: u64,
    stale: bool,
    data_url: String,
    width: u32,
    height: u32,
    grid_width: u32,
    grid_height: u32,
    render_ms: f64,
    is_approximate_feedback: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    original_data_url: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportRequest {
    source_id: u64,
    path: String,
    config: PipelineConfig,
    format: ExportFormat,
    upscale_factor: u32,
    #[serde(default)]
    frame_index: Option<u32>,
    #[serde(default)]
    print_marks: Option<PrintMarksConfig>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ExportResponse {
    path: String,
    bytes_written: u64,
    width: u32,
    height: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ClipboardCopyResponse {
    width: u32,
    height: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SavePaletteResponse {
    saved: Palette,
    palettes: Vec<Palette>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ImportPalettesResponse {
    imported: Vec<Palette>,
    skipped: Vec<String>,
    palettes: Vec<Palette>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ExtractPaletteResponse {
    colors: Vec<[u8; 3]>,
    source_label: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SavePresetResponse {
    saved: Preset,
    presets: Vec<Preset>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AudioTrackInfo {
    pub(crate) name: String,
    pub(crate) frame_count: u32,
    pub(crate) envelopes: Vec<AudioFrameEnvelope>,
    pub(crate) audio_revision: u64,
}

fn frame_to_data_url(frame: &ImageFrame, max_dim: Option<u32>) -> Result<String, String> {
    let preview = match max_dim {
        Some(limit) if limit > 0 => chromoth_core::adjust::resize_frame_if_needed(frame, limit),
        _ => frame.clone(),
    };
    let png = encode_png_bytes(&preview).map_err(|e| e.to_string())?;
    Ok(format!("data:image/png;base64,{}", BASE64.encode(&png)))
}

fn commit_source(
    state: &State<'_, AppState>,
    frame: ImageFrame,
    name: String,
) -> Result<SourceInfo, String> {
    commit_frames_with_audio(state, vec![frame], name, false, 24.0, false, None)
}

pub(crate) fn commit_frames_with_audio(
    state: &State<'_, AppState>,
    frames: Vec<ImageFrame>,
    name: String,
    is_video: bool,
    fps: f32,
    truncated: bool,
    embedded_audio: Option<(String, Vec<AudioFrameEnvelope>)>,
) -> Result<SourceInfo, String> {
    commit_frames_inner_with_audio(
        state,
        frames,
        name,
        is_video,
        fps,
        truncated,
        embedded_audio,
    )
}

pub(crate) fn commit_frames_inner(
    state: &AppState,
    frames: Vec<ImageFrame>,
    name: String,
    is_video: bool,
    fps: f32,
    truncated: bool,
) -> Result<SourceInfo, String> {
    commit_frames_inner_with_audio(state, frames, name, is_video, fps, truncated, None)
}

pub(crate) fn commit_frames_inner_with_audio(
    state: &AppState,
    frames: Vec<ImageFrame>,
    name: String,
    is_video: bool,
    fps: f32,
    truncated: bool,
    embedded_audio: Option<(String, Vec<AudioFrameEnvelope>)>,
) -> Result<SourceInfo, String> {
    let first = frames
        .first()
        .ok_or_else(|| "Empty frame buffer".to_string())?;
    let original_data_url = frame_to_data_url(first, Some(1600))?;
    let width = first.width;
    let height = first.height;
    let frame_count = frames.len() as u32;

    let mut guard = state
        .session
        .lock()
        .map_err(|_| "Session state lock poisoned".to_string())?;
    guard.source_id = guard.source_id.saturating_add(1);
    guard.audio_revision = guard.audio_revision.saturating_add(1);
    guard.latest_generation = 0;
    guard.current_frame = 0;
    guard.source_name = name.clone();
    guard.frames = Arc::new(frames);
    guard.is_video = is_video;
    guard.video_fps = fps;
    guard.truncated = truncated;
    guard.last_rendered = None;

    let audio_track = match embedded_audio {
        Some((aname, envs)) if !envs.is_empty() => {
            let fc = envs.len() as u32;
            guard.audio_envelopes = envs.clone();
            guard.audio_name = Some(aname.clone());
            Some(AudioTrackInfo {
                name: aname,
                frame_count: fc,
                envelopes: envs,
                audio_revision: guard.audio_revision,
            })
        }
        _ => {
            guard.audio_envelopes.clear();
            guard.audio_name = None;
            None
        }
    };

    Ok(SourceInfo {
        source_id: guard.source_id,
        name,
        width,
        height,
        original_data_url,
        is_video,
        frame_count,
        fps,
        truncated,
        audio_track,
    })
}

fn snapshot_user_palettes(state: &State<'_, AppState>) -> Result<Vec<Palette>, String> {
    let guard = state
        .palettes
        .lock()
        .map_err(|_| "Palette store lock poisoned".to_string())?;
    Ok(guard.user_palettes().to_vec())
}

#[tauri::command]
fn get_metadata(state: State<'_, AppState>) -> Result<EngineMetadata, String> {
    let palettes = state
        .palettes
        .lock()
        .map_err(|_| "Palette store lock poisoned".to_string())?
        .all_palettes();
    let presets = state
        .presets
        .lock()
        .map_err(|_| "Preset store lock poisoned".to_string())?
        .all_presets();
    Ok(EngineMetadata {
        algorithms: algorithm_registry(),
        ascii_charsets: ascii_charsets(),
        riso_inks: riso_ink_catalog(),
        palettes,
        presets,
        default_config: PipelineConfig::default(),
        control_socket: state.control_socket.display().to_string(),
    })
}

#[tauri::command]
fn get_startup_file(state: State<'_, AppState>) -> Result<Option<String>, String> {
    let guard = state
        .startup_file
        .lock()
        .map_err(|_| "Startup file lock poisoned".to_string())?;
    Ok(guard.clone())
}

#[tauri::command]
fn clear_startup_file(state: State<'_, AppState>) -> Result<(), String> {
    let mut guard = state
        .startup_file
        .lock()
        .map_err(|_| "Startup file lock poisoned".to_string())?;
    *guard = None;
    Ok(())
}

#[tauri::command]
fn sync_ui_state(
    split_compare: bool,
    show_timeline: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let mut guard = state
        .session
        .lock()
        .map_err(|_| "Session state lock poisoned".to_string())?;
    guard.split_compare = split_compare;
    guard.show_timeline = show_timeline;
    Ok(())
}

#[tauri::command]
fn export_ascii_txt(
    source_id: u64,
    path: String,
    config: PipelineConfig,
    frame_index: Option<u32>,
    state: State<'_, AppState>,
) -> Result<u64, String> {
    let fidx = frame_index.unwrap_or(0);
    let source = {
        let guard = state
            .session
            .lock()
            .map_err(|_| "Session state lock poisoned".to_string())?;
        if guard.source_id != source_id {
            return Err("Source changed before TXT export".into());
        }
        guard
            .frame_for_index(fidx)
            .ok_or_else(|| "No source loaded".to_string())?
    };
    let text = render_ascii_text(&source, &config, fidx).map_err(|e| e.to_string())?;
    write_bytes_atomic(Path::new(&path), text.as_bytes())
        .map_err(|e| format!("Failed to write TXT: {e}"))?;
    Ok(text.len() as u64)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SvgExportResponse {
    path: String,
    bytes_written: u64,
    layer_count: usize,
    contour_count: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct OpenProjectResponse {
    source: SourceInfo,
    config: PipelineConfig,
    palettes: Vec<Palette>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BatchJobRequest {
    input_paths: Vec<String>,
    output_dir: String,
    config: PipelineConfig,
    resize_mode: BatchResizeMode,
    output_format: BatchOutputFormat,
    upscale_factor: u32,
}

#[tauri::command]
async fn export_svg_file(
    source_id: u64,
    path: String,
    config: PipelineConfig,
    mode: SvgExportMode,
    frame_index: Option<u32>,
    state: State<'_, AppState>,
) -> Result<SvgExportResponse, String> {
    let fidx = frame_index.unwrap_or(0);
    let inputs = {
        let guard = state
            .session
            .lock()
            .map_err(|_| "Session state lock poisoned".to_string())?;
        if guard.source_id != source_id {
            return Err("Source changed before SVG export".into());
        }
        snapshot_session_render_inputs(&guard, fidx)?
    };
    let user_palettes = snapshot_user_palettes(&state)?;

    tokio::task::spawn_blocking(move || {
        let res = match mode {
            SvgExportMode::RisoPlates {
                registration_marks,
                crop_marks,
                bleed_mm,
                dpi,
                show_trim_box,
            } => {
                let source = inputs.frame_for(fidx)?;
                let marks = PrintMarksConfig {
                    crop_marks: crop_marks.unwrap_or(if registration_marks {
                        CropMarkStyle::Standard
                    } else {
                        CropMarkStyle::None
                    }),
                    bleed_mm,
                    dpi,
                    registration_marks,
                    show_trim_box,
                    paper_color: None,
                };
                export_riso_plates_to_svg_with_print_marks(
                    source,
                    &config,
                    &user_palettes,
                    fidx,
                    inputs.audio_envs.as_deref(),
                    &marks,
                    1,
                )
                .map_err(|e| e.to_string())?
            }
            SvgExportMode::PlotterStrokes => {
                let source = inputs.frame_for(fidx)?;
                export_plotter_to_svg_with_context(
                    source,
                    &config,
                    &user_palettes,
                    fidx,
                    inputs.audio_envs.as_deref(),
                )
            }
            SvgExportMode::MosaicPolygons => {
                let source = inputs.frame_for(fidx)?;
                export_mosaic_to_svg(source, &config, &user_palettes)
                    .map_err(|e| e.to_string())?
            }
            other if config.mode == RenderMode::Plotter => {
                let _ = other;
                let source = inputs.frame_for(fidx)?;
                export_plotter_to_svg_with_context(
                    source,
                    &config,
                    &user_palettes,
                    fidx,
                    inputs.audio_envs.as_deref(),
                )
            }
            other if config.mode == RenderMode::Mosaic => {
                let _ = other;
                let source = inputs.frame_for(fidx)?;
                export_mosaic_to_svg(source, &config, &user_palettes)
                    .map_err(|e| e.to_string())?
            }
            other => {
                let out = render_session_frame_deterministic(
                    &inputs,
                    &config,
                    &user_palettes,
                    fidx,
                    None,
                )?;
                let stride = if config.mode == RenderMode::Dither && config.effect_stack.is_empty()
                {
                    config.algorithm.scale.clamp(1, 32)
                } else {
                    1
                };
                export_frame_to_svg(&out.frame, other, stride)
            }
        };
        write_bytes_atomic(Path::new(&path), res.svg.as_bytes())
            .map_err(|e| format!("Failed to write SVG: {e}"))?;
        Ok(SvgExportResponse {
            path,
            bytes_written: res.svg.len() as u64,
            layer_count: res.layer_count,
            contour_count: res.contour_count,
        })
    })
    .await
    .map_err(|e| format!("SVG worker failed: {e}"))?
}

#[tauri::command]
fn save_project_file(
    source_id: u64,
    path: String,
    config: PipelineConfig,
    state: State<'_, AppState>,
) -> Result<u64, String> {
    let (source, source_name) = {
        let guard = state
            .session
            .lock()
            .map_err(|_| "Session state lock poisoned".to_string())?;
        if guard.source_id != source_id {
            return Err("Source changed before saving project".into());
        }
        (
            guard
                .frame_for_index(0)
                .ok_or_else(|| "No source loaded".to_string())?,
            guard.source_name.clone(),
        )
    };
    let embedded_palette = {
        let guard = state
            .palettes
            .lock()
            .map_err(|_| "Palette store lock poisoned".to_string())?;
        guard.find(&config.color.palette_id).filter(|p| !p.builtin)
    };

    let bytes = save_project_bytes(&source, &source_name, &config, embedded_palette)
        .map_err(|e| e.to_string())?;
    write_bytes_atomic(Path::new(&path), &bytes)
        .map_err(|e| format!("Failed to write project file: {e}"))?;
    Ok(bytes.len() as u64)
}

#[tauri::command]
fn open_project_file(
    path: String,
    state: State<'_, AppState>,
) -> Result<OpenProjectResponse, String> {
    let mut loaded = load_project_file(Path::new(&path)).map_err(|e| e.to_string())?;

    let palettes = {
        let mut guard = state
            .palettes
            .lock()
            .map_err(|_| "Palette store lock poisoned".to_string())?;
        restore_embedded_palette(&mut guard, &mut loaded.config, loaded.embedded_palette)?;
        guard.all_palettes()
    };

    let source = commit_source(&state, loaded.source, loaded.source_name)?;
    let _ = stash_current_as_pinned(&state);
    Ok(OpenProjectResponse {
        source,
        config: loaded.config,
        palettes,
    })
}

#[tauri::command]
async fn run_batch_job(
    request: BatchJobRequest,
    state: State<'_, AppState>,
) -> Result<BatchReport, String> {
    let user_palettes = snapshot_user_palettes(&state)?;
    let paths: Vec<PathBuf> = request.input_paths.into_iter().map(PathBuf::from).collect();
    let out_dir = PathBuf::from(&request.output_dir);

    tokio::task::spawn_blocking(move || {
        run_batch_processing(
            &paths,
            &out_dir,
            &request.config,
            &user_palettes,
            request.resize_mode,
            request.output_format,
            request.upscale_factor,
        )
    })
    .await
    .map_err(|e| format!("Batch worker failed: {e}"))?
}

#[tauri::command]
fn import_custom_shape(path: String) -> Result<CustomShape, String> {
    let pb = PathBuf::from(&path);
    let bytes = std::fs::read(&pb).map_err(|e| format!("Failed to read shape file: {e}"))?;
    let frame = decode_image_bytes(&bytes).map_err(|e| e.to_string())?;
    let name = pb
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Custom Shape");
    Ok(import_shape_mask_from_image(&frame, name))
}

#[tauri::command]
fn save_user_preset(
    preset: Preset,
    state: State<'_, AppState>,
) -> Result<SavePresetResponse, String> {
    let mut guard = state
        .presets
        .lock()
        .map_err(|_| "Preset store lock poisoned".to_string())?;
    let saved = guard.upsert(preset)?;
    let presets = guard.all_presets();
    Ok(SavePresetResponse { saved, presets })
}

#[tauri::command]
fn delete_user_preset(
    preset_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<Preset>, String> {
    let mut guard = state
        .presets
        .lock()
        .map_err(|_| "Preset store lock poisoned".to_string())?;
    guard.delete(&preset_id)?;
    Ok(guard.all_presets())
}

#[tauri::command]
fn import_preset_file(
    path: String,
    state: State<'_, AppState>,
) -> Result<SavePresetResponse, String> {
    let bytes = chromoth_core::read_regular_file_bounded(
        &PathBuf::from(&path),
        chromoth_core::MAX_PRESET_FILE_BYTES as u64,
    )
        .map_err(|e| format!("Failed to read preset file: {e}"))?;
    let parsed = import_preset_bytes(&path, &bytes).map_err(|e| e.to_string())?;
    let mut guard = state
        .presets
        .lock()
        .map_err(|_| "Preset store lock poisoned".to_string())?;
    let saved = guard.upsert(parsed)?;
    let presets = guard.all_presets();
    Ok(SavePresetResponse { saved, presets })
}

#[tauri::command]
fn export_preset_file(
    preset_id: String,
    path: String,
    state: State<'_, AppState>,
) -> Result<u64, String> {
    let preset = {
        let guard = state
            .presets
            .lock()
            .map_err(|_| "Preset store lock poisoned".to_string())?;
        guard
            .find(&preset_id)
            .ok_or_else(|| format!("Preset '{preset_id}' not found"))?
    };
    let bytes = export_preset_bytes(&preset).map_err(|e| e.to_string())?;
    write_bytes_atomic(Path::new(&path), &bytes)
        .map_err(|e| format!("Failed to write preset file: {e}"))?;
    Ok(bytes.len() as u64)
}

#[tauri::command]
fn list_palettes(state: State<'_, AppState>) -> Result<Vec<Palette>, String> {
    let guard = state
        .palettes
        .lock()
        .map_err(|_| "Palette store lock poisoned".to_string())?;
    Ok(guard.all_palettes())
}

#[tauri::command]
fn save_user_palette(
    palette: Palette,
    state: State<'_, AppState>,
) -> Result<SavePaletteResponse, String> {
    let mut guard = state
        .palettes
        .lock()
        .map_err(|_| "Palette store lock poisoned".to_string())?;
    let saved = guard.upsert(palette)?;
    let palettes = guard.all_palettes();
    Ok(SavePaletteResponse { saved, palettes })
}

#[tauri::command]
fn delete_user_palette(
    palette_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<Palette>, String> {
    let mut guard = state
        .palettes
        .lock()
        .map_err(|_| "Palette store lock poisoned".to_string())?;
    guard.delete(&palette_id)?;
    Ok(guard.all_palettes())
}

#[tauri::command]
fn import_palette_file(
    path: String,
    state: State<'_, AppState>,
) -> Result<ImportPalettesResponse, String> {
    let pb = PathBuf::from(&path);
    let bytes = std::fs::read(&pb).map_err(|e| format!("Failed to read palette file: {e}"))?;
    let report = import_palette_bytes(&path, &bytes).map_err(|e| e.to_string())?;

    let mut guard = state
        .palettes
        .lock()
        .map_err(|_| "Palette store lock poisoned".to_string())?;
    let imported = guard.import_many(report.palettes)?;
    let palettes = guard.all_palettes();

    Ok(ImportPalettesResponse {
        imported,
        skipped: report.skipped,
        palettes,
    })
}

#[tauri::command]
fn export_palette_file(
    palette_id: Option<String>,
    palette: Option<Palette>,
    path: String,
    format: PaletteFileFormat,
    state: State<'_, AppState>,
) -> Result<u64, String> {
    let resolved = if let Some(draft) = palette.filter(|p| !p.colors.is_empty()) {
        draft
    } else {
        let id = palette_id.ok_or_else(|| "Missing palette or paletteId".to_string())?;
        let guard = state
            .palettes
            .lock()
            .map_err(|_| "Palette store lock poisoned".to_string())?;
        guard
            .find(&id)
            .ok_or_else(|| format!("Palette '{id}' not found"))?
    };
    let bytes = export_palette_bytes(&resolved, format).map_err(|e| e.to_string())?;
    write_bytes_atomic(Path::new(&path), &bytes)
        .map_err(|e| format!("Failed to write palette file: {e}"))?;
    Ok(bytes.len() as u64)
}

#[tauri::command]
fn export_user_palettes_zip(path: String, state: State<'_, AppState>) -> Result<u64, String> {
    let user = snapshot_user_palettes(&state)?;
    if user.is_empty() {
        return Err("No custom user palettes to export yet".into());
    }
    let bytes = export_palettes_zip_bytes(&user).map_err(|e| e.to_string())?;
    write_bytes_atomic(Path::new(&path), &bytes)
        .map_err(|e| format!("Failed to write ZIP pack: {e}"))?;
    Ok(bytes.len() as u64)
}

#[tauri::command]
async fn extract_palette_from_active(
    source_id: u64,
    count: u32,
    method: PaletteExtractionMethod,
    state: State<'_, AppState>,
) -> Result<ExtractPaletteResponse, String> {
    let (source, source_name) = {
        let guard = state
            .session
            .lock()
            .map_err(|_| "Session state lock poisoned".to_string())?;
        if guard.source_id != source_id {
            return Err("Active image changed before palette extraction".into());
        }
        let active_frame = guard.current_frame;
        (
            guard
                .frame_for_index(active_frame)
                .ok_or_else(|| "No source image loaded".to_string())?,
            guard.source_name.clone(),
        )
    };

    tokio::task::spawn_blocking(move || {
        let colors = extract_palette(&source, count, method).map_err(|e| e.to_string())?;
        Ok(ExtractPaletteResponse {
            colors,
            source_label: source_name,
        })
    })
    .await
    .map_err(|e| format!("Extractor worker failed: {e}"))?
}

#[tauri::command]
async fn extract_palette_from_path(
    path: String,
    count: u32,
    method: PaletteExtractionMethod,
) -> Result<ExtractPaletteResponse, String> {
    tokio::task::spawn_blocking(move || {
        let pb = PathBuf::from(&path);
        let bytes = std::fs::read(&pb).map_err(|e| format!("Failed to read reference image: {e}"))?;
        let frame = decode_image_bytes(&bytes).map_err(|e| e.to_string())?;
        let colors = extract_palette(&frame, count, method).map_err(|e| e.to_string())?;
        let label = pb
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("Reference Image")
            .to_string();
        Ok(ExtractPaletteResponse {
            colors,
            source_label: label,
        })
    })
    .await
    .map_err(|e| format!("Extractor worker failed: {e}"))?
}

#[tauri::command]
async fn extract_palette_from_clipboard(
    count: u32,
    method: PaletteExtractionMethod,
) -> Result<ExtractPaletteResponse, String> {
    tokio::task::spawn_blocking(move || {
        let mut clipboard =
            arboard::Clipboard::new().map_err(|e| format!("Clipboard unavailable: {e}"))?;
        let img = clipboard
            .get_image()
            .map_err(|e| format!("No image found on clipboard: {e}"))?;
        let frame = ImageFrame::new(
            img.width as u32,
            img.height as u32,
            img.bytes.into_owned(),
        )
        .map_err(|e| e.to_string())?;
        let colors = extract_palette(&frame, count, method).map_err(|e| e.to_string())?;
        Ok(ExtractPaletteResponse {
            colors,
            source_label: "Clipboard Screenshot".to_string(),
        })
    })
    .await
    .map_err(|e| format!("Extractor worker failed: {e}"))?
}

#[tauri::command]
fn load_sample_image(
    width: Option<u32>,
    height: Option<u32>,
    state: State<'_, AppState>,
) -> Result<SourceInfo, String> {
    let w = width.unwrap_or(960).clamp(128, 2048);
    let h = height.unwrap_or(680).clamp(128, 2048);
    let frame = generate_sample_image(w, h);
    commit_source(&state, frame, "Optical Calibration Card".to_string())
}

#[tauri::command]
fn list_sample_footage() -> Vec<chromoth_core::SampleFootageDescriptor> {
    chromoth_core::sample_footage_catalog()
}

pub(crate) fn stash_current_as_pinned(state: &AppState) -> Result<String, String> {
    let mut guard = state
        .session
        .lock()
        .map_err(|_| "Session state lock poisoned".to_string())?;
    if guard.frames.is_empty() {
        return Err("No source media loaded to pin".to_string());
    }
    let label = guard.source_name.clone();
    guard.pinned_source = Some(PinnedSource {
        name: label.clone(),
        frames: Arc::clone(&guard.frames),
        is_video: guard.is_video,
        video_fps: guard.video_fps,
        truncated: guard.truncated,
        audio_envelopes: guard.audio_envelopes.clone(),
        audio_name: guard.audio_name.clone(),
    });
    Ok(label)
}

#[tauri::command]
fn pin_current_source(state: State<'_, AppState>) -> Result<String, String> {
    stash_current_as_pinned(&state)
}

#[tauri::command]
fn restore_pinned_source(state: State<'_, AppState>) -> Result<SourceInfo, String> {
    let pinned = {
        let guard = state
            .session
            .lock()
            .map_err(|_| "Session state lock poisoned".to_string())?;
        guard
            .pinned_source
            .clone()
            .ok_or_else(|| "No pinned user media available".to_string())?
    };
    let first = pinned
        .frames
        .first()
        .ok_or_else(|| "Pinned frame buffer is empty".to_string())?;
    let original_data_url = frame_to_data_url(first, Some(1600))?;
    let width = first.width;
    let height = first.height;
    let frame_count = pinned.frames.len() as u32;

    let mut guard = state
        .session
        .lock()
        .map_err(|_| "Session state lock poisoned".to_string())?;
    guard.source_id = guard.source_id.saturating_add(1);
    guard.audio_revision = guard.audio_revision.saturating_add(1);
    guard.latest_generation = 0;
    guard.current_frame = 0;
    guard.source_name = pinned.name.clone();
    guard.frames = Arc::clone(&pinned.frames);
    guard.is_video = pinned.is_video;
    guard.video_fps = pinned.video_fps;
    guard.truncated = pinned.truncated;
    guard.last_rendered = None;

    let audio_track = match (pinned.audio_name, pinned.audio_envelopes) {
        (Some(aname), envs) if !envs.is_empty() => {
            let fc = envs.len() as u32;
            guard.audio_envelopes = envs.clone();
            guard.audio_name = Some(aname.clone());
            Some(AudioTrackInfo {
                name: aname,
                frame_count: fc,
                envelopes: envs,
                audio_revision: guard.audio_revision,
            })
        }
        _ => {
            guard.audio_envelopes.clear();
            guard.audio_name = None;
            None
        }
    };

    Ok(SourceInfo {
        source_id: guard.source_id,
        name: pinned.name,
        width,
        height,
        original_data_url,
        is_video: pinned.is_video,
        frame_count,
        fps: pinned.video_fps,
        truncated: pinned.truncated,
        audio_track,
    })
}

#[tauri::command]
async fn load_sample_footage(
    id: String,
    width: Option<u32>,
    height: Option<u32>,
    state: State<'_, AppState>,
) -> Result<SourceInfo, String> {
    let catalog = chromoth_core::sample_footage_catalog();
    let desc = catalog
        .into_iter()
        .find(|d| d.id == id)
        .ok_or_else(|| format!("Unknown sample footage '{id}'"))?;
    let (def_w, def_h) = if desc.animated {
        (768, 512)
    } else if matches!(
        desc.id,
        "chiaroscuro_bust" | "neon_skyline" | "fiery_coast" | "macro_typography"
    ) {
        (1440, 1020)
    } else {
        (960, 680)
    };
    let w = width.unwrap_or(def_w).clamp(128, 2048);
    let h = height.unwrap_or(def_h).clamp(128, 2048);
    let id_owned = desc.id.to_string();
    let name_owned = desc.name.to_string();
    let animated = desc.animated;
    let total = desc.frame_count.max(1);

    let frames = tauri::async_runtime::spawn_blocking(move || {
        if animated {
            (0..total)
                .into_par_iter()
                .map(|fi| chromoth_core::generate_sample_footage_frame(&id_owned, w, h, fi, total))
                .collect::<Vec<_>>()
        } else {
            vec![chromoth_core::generate_sample_footage_frame(&id_owned, w, h, 0, 1)]
        }
    })
    .await
    .map_err(|e| format!("Sample footage synthesis failed: {e}"))?;

    commit_frames_with_audio(&state, frames, name_owned, animated, 24.0, false, None)
}

#[tauri::command]
fn get_gpu_backend_info() -> chromoth_core::GpuBackendInfo {
    chromoth_core::probe_gpu_backend()
}

#[tauri::command]
fn set_compute_backend_pref(
    backend: String,
    state: State<'_, AppState>,
) -> Result<chromoth_core::GpuBackendInfo, String> {
    let parsed = chromoth_core::ComputeBackend::parse_str(&backend)?;
    chromoth_core::set_compute_backend(parsed);
    if let Ok(mut guard) = state.session.lock() {
        guard.last_rendered = None;
    }
    Ok(chromoth_core::probe_gpu_backend())
}

#[tauri::command]
fn clear_gpu_vram_pools() {
    chromoth_core::clear_gpu_pools();
}

#[tauri::command]
fn load_generator_canvas(
    width: Option<u32>,
    height: Option<u32>,
    state: State<'_, AppState>,
) -> Result<SourceInfo, String> {
    let w = width.unwrap_or(1024).clamp(128, 2048);
    let h = height.unwrap_or(1024).clamp(128, 2048);
    let gen_cfg = chromoth_core::GeneratorConfig {
        enabled: true,
        ..Default::default()
    };
    let frame = chromoth_core::render_generator_frame(w, h, &gen_cfg, 0, 48);
    commit_source(&state, frame, format!("Generator Canvas ({w}×{h})"))
}

#[tauri::command]
fn load_image_path(path: String, state: State<'_, AppState>) -> Result<SourceInfo, String> {
    let pb = PathBuf::from(&path);
    let bytes = std::fs::read(&pb).map_err(|e| format!("Failed to read file: {e}"))?;
    let frame = decode_image_bytes(&bytes).map_err(|e| e.to_string())?;
    let name = pb
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("Imported Image")
        .to_string();
    let info = commit_source(&state, frame, name)?;
    let _ = stash_current_as_pinned(&state);
    Ok(info)
}

#[tauri::command]
fn load_image_bytes(
    bytes: Vec<u8>,
    name: String,
    state: State<'_, AppState>,
) -> Result<SourceInfo, String> {
    let frame = decode_image_bytes(&bytes).map_err(|e| e.to_string())?;
    let clean_name = if name.trim().is_empty() {
        "Dropped Image".to_string()
    } else {
        name
    };
    let info = commit_source(&state, frame, clean_name)?;
    let _ = stash_current_as_pinned(&state);
    Ok(info)
}

#[tauri::command]
fn paste_clipboard_image(state: State<'_, AppState>) -> Result<SourceInfo, String> {
    let mut clipboard =
        arboard::Clipboard::new().map_err(|e| format!("Clipboard unavailable: {e}"))?;
    let img = clipboard
        .get_image()
        .map_err(|e| format!("No image found on clipboard: {e}"))?;
    let frame = ImageFrame::new(
        img.width as u32,
        img.height as u32,
        img.bytes.into_owned(),
    )
    .map_err(|e| e.to_string())?;
    let info = commit_source(&state, frame, "Clipboard Paste".to_string())?;
    let _ = stash_current_as_pinned(&state);
    Ok(info)
}

#[tauri::command]
async fn load_video_path(
    path: String,
    expert_mode: Option<bool>,
    state: State<'_, AppState>,
) -> Result<SourceInfo, String> {
    let pb = PathBuf::from(&path);
    let pb_audio = pb.clone();
    let name = pb
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("Imported Video")
        .to_string();
    let expert = expert_mode.unwrap_or(false);
    let (decoded, audio_envs) = tokio::task::spawn_blocking(move || {
        let dec = decode_video_frames(&pb, expert)?;
        let envs = extract_audio_envelopes(&pb_audio, dec.fps, dec.frames.len()).ok();
        Ok::<_, String>((dec, envs))
    })
    .await
    .map_err(|e| format!("Video decode worker failed: {e}"))??;

    let embedded_audio = audio_envs.map(|envs| (format!("{name} (Audio)"), envs));
    let info = commit_frames_with_audio(
        &state,
        decoded.frames,
        name,
        true,
        decoded.fps,
        decoded.truncated,
        embedded_audio,
    )?;
    let _ = stash_current_as_pinned(&state);
    Ok(info)
}

#[tauri::command]
async fn load_audio_path(
    path: String,
    fps: Option<f32>,
    total_frames: Option<u32>,
    expected_source_id: Option<u64>,
    state: State<'_, AppState>,
) -> Result<AudioTrackInfo, String> {
    let pb = PathBuf::from(&path);
    let name = pb
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("Audio Track")
        .to_string();
    let use_fps = fps.unwrap_or(24.0).clamp(1.0, 120.0);
    let max_f = (total_frames.unwrap_or(240) as usize).clamp(24, 1200);

    let envs = tokio::task::spawn_blocking(move || extract_audio_envelopes(&pb, use_fps, max_f))
        .await
        .map_err(|e| format!("Audio worker failed: {e}"))??;

    let frame_count = envs.len() as u32;
    let audio_revision = {
        let mut guard = state
            .session
            .lock()
            .map_err(|_| "Session state lock poisoned".to_string())?;
        if let Some(exp) = expected_source_id
            && guard.source_id != exp
        {
            return Err("Source changed before audio import finished".to_string());
        }
        guard.audio_revision = guard.audio_revision.saturating_add(1);
        guard.audio_envelopes = envs.clone();
        guard.audio_name = Some(name.clone());
        guard.last_rendered = None;
        let frames_ref = Arc::clone(&guard.frames);
        if let Some(ref mut pinned) = guard.pinned_source
            && Arc::ptr_eq(&pinned.frames, &frames_ref)
        {
            pinned.audio_envelopes = envs.clone();
            pinned.audio_name = Some(name.clone());
        }
        guard.audio_revision
    };

    Ok(AudioTrackInfo {
        name,
        frame_count,
        envelopes: envs,
        audio_revision,
    })
}

#[tauri::command]
fn clear_audio_track(state: State<'_, AppState>) -> Result<(), String> {
    let mut guard = state
        .session
        .lock()
        .map_err(|_| "Session state lock poisoned".to_string())?;
    guard.audio_revision = guard.audio_revision.saturating_add(1);
    guard.audio_envelopes.clear();
    guard.audio_name = None;
    guard.last_rendered = None;
    let frames_ref = Arc::clone(&guard.frames);
    if let Some(ref mut pinned) = guard.pinned_source
        && Arc::ptr_eq(&pinned.frames, &frames_ref)
    {
        pinned.audio_envelopes.clear();
        pinned.audio_name = None;
    }
    Ok(())
}

#[tauri::command]
fn sync_playhead(
    source_id: u64,
    frame_index: u32,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let mut guard = state
        .session
        .lock()
        .map_err(|_| "Session state lock poisoned".to_string())?;
    if guard.source_id == source_id {
        let max_f = guard.live_config.timeline.total_frames.saturating_sub(1);
        guard.current_frame = frame_index.min(max_f);
    }
    Ok(())
}

fn config_needs_video_history(config: &PipelineConfig) -> bool {
    config.effect_stack.iter().any(|l| {
        l.enabled
            && matches!(
                l.params,
                chromoth_core::EffectParams::SlitScan { .. }
                    | chromoth_core::EffectParams::Datamosh { .. }
                    | chromoth_core::EffectParams::BlobTrack {
                        detect_mode: chromoth_core::HudDetectMode::Motion,
                        ..
                    }
            )
    })
}

struct RawPreviewResult {
    source_id: u64,
    generation: u64,
    stale: bool,
    frame: Option<ImageFrame>,
    original_frame: Option<ImageFrame>,
    grid_width: u32,
    grid_height: u32,
    render_ms: f64,
    is_approximate_feedback: bool,
}

const RAW_PREVIEW_MAGIC: [u8; 4] = *b"CRPR";
const RAW_PREVIEW_VERSION: u32 = 1;
const RAW_PREVIEW_HEADER_LEN: usize = 64;
const RAW_FLAG_STALE: u32 = 1 << 0;
const RAW_FLAG_APPROX_FEEDBACK: u32 = 1 << 1;
const RAW_FLAG_HAS_ORIGINAL: u32 = 1 << 2;

fn encode_raw_preview_packet(res: &RawPreviewResult) -> Vec<u8> {
    let (w, h, out_bytes): (u32, u32, &[u8]) = if res.stale {
        (0, 0, &[])
    } else if let Some(f) = res.frame.as_ref() {
        (f.width, f.height, f.rgba.as_slice())
    } else {
        (0, 0, &[])
    };
    let (ow, oh, orig_bytes): (u32, u32, &[u8]) = if res.stale {
        (0, 0, &[])
    } else if let Some(of) = res.original_frame.as_ref() {
        (of.width, of.height, of.rgba.as_slice())
    } else {
        (0, 0, &[])
    };

    let mut flags = 0u32;
    if res.stale {
        flags |= RAW_FLAG_STALE;
    }
    if res.is_approximate_feedback {
        flags |= RAW_FLAG_APPROX_FEEDBACK;
    }
    if !orig_bytes.is_empty() {
        flags |= RAW_FLAG_HAS_ORIGINAL;
    }

    let mut buf = Vec::with_capacity(RAW_PREVIEW_HEADER_LEN + out_bytes.len() + orig_bytes.len());
    buf.extend_from_slice(&RAW_PREVIEW_MAGIC);
    buf.extend_from_slice(&RAW_PREVIEW_VERSION.to_le_bytes());
    buf.extend_from_slice(&flags.to_le_bytes());
    buf.extend_from_slice(&w.to_le_bytes());
    buf.extend_from_slice(&h.to_le_bytes());
    buf.extend_from_slice(&res.grid_width.to_le_bytes());
    buf.extend_from_slice(&res.grid_height.to_le_bytes());
    buf.extend_from_slice(&ow.to_le_bytes());
    buf.extend_from_slice(&oh.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&res.source_id.to_le_bytes());
    buf.extend_from_slice(&res.generation.to_le_bytes());
    buf.extend_from_slice(&res.render_ms.to_le_bytes());
    debug_assert_eq!(buf.len(), RAW_PREVIEW_HEADER_LEN);
    buf.extend_from_slice(out_bytes);
    buf.extend_from_slice(orig_bytes);
    buf
}

async fn render_preview_core(
    request: RenderPreviewRequest,
    state: &State<'_, AppState>,
) -> Result<RawPreviewResult, String> {
    let frame_idx = request.frame_index.unwrap_or(0);
    let max_dim = request.max_preview_dim.or(Some(1600));
    let keep_prev = config_needs_sequential_frames(&request.config);
    let include_original = request.include_original.unwrap_or(false);
    let user_palettes = snapshot_user_palettes(state)?;

    let (
        frames_arc,
        src_idx,
        tail_src_idx,
        pass_video_history,
        prev_rendered,
        audio_envs,
        render_sig,
        is_approx_fb,
        need_orig_frame,
        seamless_tail_info,
    ) = {
        let mut guard = state
            .session
            .lock()
            .map_err(|_| "Session state lock poisoned".to_string())?;
        if guard.source_id != request.source_id || request.generation < guard.latest_generation {
            return Ok(RawPreviewResult {
                source_id: request.source_id,
                generation: request.generation,
                stale: true,
                frame: None,
                original_frame: None,
                grid_width: 0,
                grid_height: 0,
                render_ms: 0.0,
                is_approximate_feedback: false,
            });
        }
        if guard.frames.is_empty() {
            return Err("No source image loaded".to_string());
        }
        guard.latest_generation = request.generation;
        guard.live_config = request.config.clone();
        guard.current_frame = frame_idx;
        let render_sig = compute_render_sig(
            &request.config,
            &user_palettes,
            max_dim,
            guard.audio_revision,
        );
        let frames_arc = Arc::clone(&guard.frames);
        let src_idx = if guard.is_video {
            (frame_idx as usize).min(frames_arc.len() - 1)
        } else {
            0
        };
        let pass_video_history = guard.is_video && config_needs_video_history(&request.config);
        let prev = if keep_prev {
            guard.last_rendered.as_ref().and_then(|(pidx, psig, pf)| {
                if *pidx + 1 == frame_idx && *psig == render_sig {
                    Some(pf.clone())
                } else {
                    None
                }
            })
        } else {
            None
        };
        let is_approx_fb = keep_prev && frame_idx > 0 && prev.is_none();
        let audio = if !guard.audio_envelopes.is_empty() {
            Some(guard.audio_envelopes.clone())
        } else {
            None
        };
        let need_orig_frame = include_original && guard.is_video;

        // Live preview of Seamless Crossfade head frames (0..blend) when non-sequential
        let (tail_src_idx, seamless_info) = if !keep_prev
            && request.config.timeline.loop_mode == LoopMode::SeamlessCrossfade
        {
            let t_start = request.config.timeline.trim_start;
            let t_end = request.config.timeline.trim_end.max(t_start);
            let span = t_end - t_start + 1;
            let blend = effective_loop_blend(
                span,
                request.config.timeline.loop_blend_frames,
                guard.is_video,
            );
            if blend > 0 && frame_idx >= t_start && frame_idx < t_start + blend {
                let idx_in_blend = frame_idx - t_start;
                let tail_idx = if guard.is_video {
                    t_start + (span - blend) + idx_in_blend
                } else {
                    t_end + 1 + idx_in_blend
                };
                let t_idx = if guard.is_video {
                    (tail_idx as usize).min(frames_arc.len() - 1)
                } else {
                    0
                };
                (Some(t_idx), Some((tail_idx, idx_in_blend, blend)))
            } else {
                (None, None)
            }
        } else {
            (None, None)
        };

        (
            frames_arc,
            src_idx,
            tail_src_idx,
            pass_video_history,
            prev,
            audio,
            render_sig,
            is_approx_fb,
            need_orig_frame,
            seamless_info,
        )
    };

    let config = request.config;

    let (out, original_frame) = tokio::task::spawn_blocking(move || {
        let source = &frames_arc[src_idx];
        let empty_frames: &[ImageFrame] = &[];
        let vctx = VideoFrameContext {
            video_frames: if pass_video_history {
                frames_arc.as_slice()
            } else {
                empty_frames
            },
            prev_rendered: prev_rendered.as_ref(),
            audio: audio_envs.as_deref(),
        };
        let mut out = render_frame_with_context(
            source,
            &config,
            &user_palettes,
            frame_idx,
            max_dim,
            Some(&vctx),
        )
        .map_err(|e| e.to_string())?;
        if let (Some(t_idx), Some((tail_idx, idx_in_blend, blend))) =
            (tail_src_idx, seamless_tail_info)
        {
            let tsrc = &frames_arc[t_idx];
            if let Ok(tail_out) = render_frame_with_context(
                tsrc,
                &config,
                &user_palettes,
                tail_idx,
                max_dim,
                Some(&vctx),
            ) {
                let w_to = seamless_blend_weight(idx_in_blend, blend);
                out.frame = blend_frames_rgba(&tail_out.frame, &out.frame, w_to);
            }
        }
        let orig = if need_orig_frame {
            Some(match max_dim {
                Some(limit) if limit > 0 => {
                    chromoth_core::adjust::resize_frame_if_needed(source, limit)
                }
                _ => source.clone(),
            })
        } else {
            None
        };
        Ok::<_, String>((out, orig))
    })
    .await
    .map_err(|e| format!("Render worker failed: {e}"))??;

    let stale = {
        let mut guard = state
            .session
            .lock()
            .map_err(|_| "Session state lock poisoned".to_string())?;
        let is_stale =
            guard.source_id != request.source_id || request.generation < guard.latest_generation;
        if !is_stale && keep_prev {
            guard.last_rendered = Some((frame_idx, render_sig, out.frame.clone()));
        }
        is_stale
    };

    Ok(RawPreviewResult {
        source_id: request.source_id,
        generation: request.generation,
        stale,
        frame: if stale { None } else { Some(out.frame) },
        original_frame: if stale { None } else { original_frame },
        grid_width: out.grid_width,
        grid_height: out.grid_height,
        render_ms: out.render_ms,
        is_approximate_feedback: is_approx_fb,
    })
}

#[tauri::command]
async fn render_preview_raw(
    request: RenderPreviewRequest,
    state: State<'_, AppState>,
) -> Result<tauri::ipc::Response, String> {
    let res = render_preview_core(request, &state).await?;
    let packet = tokio::task::spawn_blocking(move || encode_raw_preview_packet(&res))
        .await
        .map_err(|e| format!("Raw preview packet encoder failed: {e}"))?;
    Ok(tauri::ipc::Response::new(packet))
}

#[tauri::command]
async fn render_preview(
    request: RenderPreviewRequest,
    state: State<'_, AppState>,
) -> Result<RenderPreviewResponse, String> {
    let res = render_preview_core(request, &state).await?;
    if res.stale {
        return Ok(RenderPreviewResponse {
            source_id: res.source_id,
            generation: res.generation,
            stale: true,
            data_url: String::new(),
            width: 0,
            height: 0,
            grid_width: res.grid_width,
            grid_height: res.grid_height,
            render_ms: res.render_ms,
            is_approximate_feedback: res.is_approximate_feedback,
            original_data_url: None,
        });
    }
    let frame = res.frame.ok_or_else(|| "Missing rendered frame".to_string())?;
    let w = frame.width;
    let h = frame.height;
    let orig_frame = res.original_frame;
    let (data_url, original_data_url) = tokio::task::spawn_blocking(move || {
        let png = encode_png_bytes(&frame).map_err(|e| e.to_string())?;
        let data_url = format!("data:image/png;base64,{}", BASE64.encode(&png));
        let original_data_url = match orig_frame {
            Some(of) => {
                let opng = encode_png_bytes(&of).map_err(|e| e.to_string())?;
                Some(format!("data:image/png;base64,{}", BASE64.encode(&opng)))
            }
            None => None,
        };
        Ok::<_, String>((data_url, original_data_url))
    })
    .await
    .map_err(|e| format!("PNG encode worker failed: {e}"))??;

    Ok(RenderPreviewResponse {
        source_id: res.source_id,
        generation: res.generation,
        stale: false,
        data_url,
        width: w,
        height: h,
        grid_width: res.grid_width,
        grid_height: res.grid_height,
        render_ms: res.render_ms,
        is_approximate_feedback: res.is_approximate_feedback,
        original_data_url,
    })
}

#[tauri::command]
async fn copy_rendered_to_clipboard(
    source_id: u64,
    config: PipelineConfig,
    frame_index: Option<u32>,
    state: State<'_, AppState>,
) -> Result<ClipboardCopyResponse, String> {
    let (inputs, fidx) = {
        let guard = state
            .session
            .lock()
            .map_err(|_| "Session state lock poisoned".to_string())?;
        if guard.source_id != source_id {
            return Err("Source image changed before clipboard copy".to_string());
        }
        let f = frame_index.unwrap_or(guard.current_frame);
        let inp = snapshot_session_render_inputs(&guard, f)?;
        (inp, f)
    };

    let user_palettes = snapshot_user_palettes(&state)?;

    tokio::task::spawn_blocking(move || {
        let out = render_session_frame_deterministic(&inputs, &config, &user_palettes, fidx, None)?;
        let mut clipboard =
            arboard::Clipboard::new().map_err(|e| format!("Clipboard unavailable: {e}"))?;
        let img_data = arboard::ImageData {
            width: out.frame.width as usize,
            height: out.frame.height as usize,
            bytes: Cow::Owned(out.frame.rgba),
        };
        clipboard
            .set_image(img_data)
            .map_err(|e| format!("Failed to write clipboard image: {e}"))?;
        Ok(ClipboardCopyResponse {
            width: out.frame.width,
            height: out.frame.height,
        })
    })
    .await
    .map_err(|e| format!("Clipboard worker failed: {e}"))?
}

#[tauri::command]
async fn export_rendered_image(
    request: ExportRequest,
    state: State<'_, AppState>,
) -> Result<ExportResponse, String> {
    let factor = request.upscale_factor.clamp(1, 8);
    let (inputs, fidx) = {
        let guard = state
            .session
            .lock()
            .map_err(|_| "Session state lock poisoned".to_string())?;
        if guard.source_id != request.source_id {
            return Err("Source image changed before export".to_string());
        }
        let f = request.frame_index.unwrap_or(guard.current_frame);
        let inp = snapshot_session_render_inputs(&guard, f)?;
        let src = inp.frame_for(f)?;
        validate_export_memory_budget(src.width, src.height, factor)?;
        (inp, f)
    };

    let user_palettes = snapshot_user_palettes(&state)?;

    let print_marks = request.print_marks;
    tokio::task::spawn_blocking(move || {
        let out =
            render_session_frame_deterministic(&inputs, &request.config, &user_palettes, fidx, None)?;
        validate_export_memory_budget(out.frame.width, out.frame.height, factor)?;
        let (bytes_written, final_w, final_h) = export_image_to_path_with_marks(
            &out.frame,
            &PathBuf::from(&request.path),
            request.format,
            factor,
            print_marks.as_ref(),
        )
        .map_err(|e| e.to_string())?;
        Ok(ExportResponse {
            path: request.path,
            bytes_written,
            width: final_w,
            height: final_h,
        })
    })
    .await
    .map_err(|e| format!("Export worker failed: {e}"))?
}

#[tauri::command]
fn get_hw_video_probe() -> HwVideoProbe {
    probe_hw_h264_encoder().clone()
}

#[tauri::command]
fn cancel_animation_export(state: State<'_, AppState>) {
    state.export_cancel.store(true, Ordering::SeqCst);
}

#[tauri::command]
async fn export_animation(
    app: AppHandle,
    request: AnimationExportRequest,
    state: State<'_, AppState>,
) -> Result<AnimationExportResponse, String> {
    let (frames_src, is_video, audio_envs) = {
        let guard = state
            .session
            .lock()
            .map_err(|_| "Session state lock poisoned".to_string())?;
        if guard.source_id != request.source_id {
            return Err("Source changed before animation export".into());
        }
        if guard.frames.is_empty() {
            return Err("No source loaded".into());
        }
        let audio = if !guard.audio_envelopes.is_empty() {
            Some(guard.audio_envelopes.clone())
        } else {
            None
        };
        (Arc::clone(&guard.frames), guard.is_video, audio)
    };

    let user_palettes = snapshot_user_palettes(&state)?;
    let cancel_flag = state.export_cancel.clone();
    cancel_flag.store(false, Ordering::SeqCst);

    tokio::task::spawn_blocking(move || {
        let start = request.start_frame;
        let end = request.end_frame.max(start);
        let span = (end - start + 1).min(1200);
        let loop_mode = request.config.timeline.loop_mode;
        let blend = if loop_mode == LoopMode::SeamlessCrossfade {
            effective_loop_blend(span, request.config.timeline.loop_blend_frames, is_video)
        } else {
            0
        };

        // Build exact frame schedule according to loop_mode:
        // - Normal: [start .. start + span - 1]
        // - PingPong: [start ..= end, (end-1) ..= (start+1)] (capped at 1200)
        // - SeamlessCrossfade (video): output_len = span - blend; head [0..blend] blends tail [output_len..span]
        // - SeamlessCrossfade (still): output_len = span; head [0..blend] blends tail [span..span+blend]
        let frame_indices: Vec<u32> = match loop_mode {
            LoopMode::PingPong => ping_pong_sequence(start, start + span - 1)
                .into_iter()
                .take(1200)
                .collect(),
            LoopMode::SeamlessCrossfade if is_video && blend > 0 => {
                let out_len = span.saturating_sub(blend).max(1);
                (0..out_len).map(|i| start + i).collect()
            }
            _ => (0..span).map(|i| start + i).collect(),
        };
        let total = frame_indices.len() as u32;
        let path_for_ev = request.path.clone();
        let fmt = request.format;
        let out_path = PathBuf::from(&request.path);

        let _ = app.emit(
            "chromoth://export-progress",
            AnimationExportProgress {
                phase: "rendering".into(),
                completed: 0,
                total,
                percent: 0.0,
                path: path_for_ev.clone(),
                format: fmt,
            },
        );

        let sequential = config_needs_sequential_frames(&request.config);
        let mut encoder: Option<AnimationStreamEncoder> = None;
        let mut out_w = 0u32;
        let mut out_h = 0u32;
        let mut exported = 0u32;

        let src_for = |fidx: u32| -> &ImageFrame {
            if is_video {
                &frames_src[(fidx as usize).min(frames_src.len() - 1)]
            } else {
                &frames_src[0]
            }
        };

        if sequential {
            // For SeamlessCrossfade + sequential feedback (FeedbackLoop/Datamosh), warm up feedback
            // over the end of the loop and capture only the `blend` tail frames so memory stays O(blend).
            let mut tail_frames: Vec<ImageFrame> = Vec::new();
            if blend > 0 {
                let tail_start = if is_video {
                    start + total
                } else {
                    start + span
                };
                let warm_len = blend.min(24);
                let warm_start = tail_start.saturating_sub(warm_len);
                let mut warm_prev: Option<ImageFrame> = None;
                for wf in warm_start..tail_start {
                    if cancel_flag.load(Ordering::Relaxed) {
                        return Err("Export cancelled".into());
                    }
                    let vctx = VideoFrameContext {
                        video_frames: if is_video { &frames_src } else { &[] },
                        prev_rendered: warm_prev.as_ref(),
                        audio: audio_envs.as_deref(),
                    };
                    let out = render_frame_with_context(
                        src_for(wf),
                        &request.config,
                        &user_palettes,
                        wf,
                        None,
                        Some(&vctx),
                    )
                    .map_err(|e| e.to_string())?;
                    warm_prev = Some(out.frame);
                }
                for bi in 0..blend {
                    if cancel_flag.load(Ordering::Relaxed) {
                        return Err("Export cancelled".into());
                    }
                    let tf = tail_start + bi;
                    let vctx = VideoFrameContext {
                        video_frames: if is_video { &frames_src } else { &[] },
                        prev_rendered: warm_prev.as_ref(),
                        audio: audio_envs.as_deref(),
                    };
                    let out = render_frame_with_context(
                        src_for(tf),
                        &request.config,
                        &user_palettes,
                        tf,
                        None,
                        Some(&vctx),
                    )
                    .map_err(|e| e.to_string())?;
                    warm_prev = Some(out.frame.clone());
                    tail_frames.push(out.frame);
                }
            }

            let mut prev_frame: Option<ImageFrame> = None;
            for (idx, &fidx) in frame_indices.iter().enumerate() {
                if cancel_flag.load(Ordering::Relaxed) {
                    if let Some(enc) = encoder.take() {
                        enc.abort();
                    }
                    return Err("Export cancelled".into());
                }
                let vctx = VideoFrameContext {
                    video_frames: if is_video { &frames_src } else { &[] },
                    prev_rendered: prev_frame.as_ref(),
                    audio: audio_envs.as_deref(),
                };
                let out = render_frame_with_context(
                    src_for(fidx),
                    &request.config,
                    &user_palettes,
                    fidx,
                    None,
                    Some(&vctx),
                )
                .map_err(|e| e.to_string())?;

                let frame_to_write = if idx < tail_frames.len() {
                    let w_to = seamless_blend_weight(idx as u32, blend);
                    blend_frames_rgba(&tail_frames[idx], &out.frame, w_to)
                } else {
                    out.frame.clone()
                };

                if encoder.is_none() {
                    out_w = frame_to_write.width;
                    out_h = frame_to_write.height;
                    encoder = Some(AnimationStreamEncoder::start_with_hw(
                        out_w,
                        out_h,
                        request.fps,
                        &out_path,
                        fmt,
                        request.hw_encode,
                    )?);
                }
                if let Some(enc) = encoder.as_mut() {
                    enc.write_frame(&frame_to_write)?;
                }
                prev_frame = Some(out.frame);
                exported += 1;

                if exported == total || exported % 2 == 0 || total <= 24 {
                    let _ = app.emit(
                        "chromoth://export-progress",
                        AnimationExportProgress {
                            phase: "rendering".into(),
                            completed: exported,
                            total,
                            percent: (exported as f32 / total.max(1) as f32) * 100.0,
                            path: path_for_ev.clone(),
                            format: fmt,
                        },
                    );
                }
            }
        } else {
            // Render in bounded parallel chunks (16 frames at a time) and stream straight to encoder
            // so memory stays flat even on 1200-frame 1080p clips.
            let tail_start = if is_video {
                start + total
            } else {
                start + span
            };
            let chunk_size: usize = 16;
            let mut chunk_start = 0usize;
            while chunk_start < frame_indices.len() {
                if cancel_flag.load(Ordering::Relaxed) {
                    if let Some(enc) = encoder.take() {
                        enc.abort();
                    }
                    return Err("Export cancelled".into());
                }
                let chunk_end = (chunk_start + chunk_size).min(frame_indices.len());
                let chunk_frames: Result<Vec<ImageFrame>, String> = (chunk_start..chunk_end)
                    .into_par_iter()
                    .map(|idx| {
                        if cancel_flag.load(Ordering::Relaxed) {
                            return Err("Export cancelled".into());
                        }
                        let fidx = frame_indices[idx];
                        let vctx = VideoFrameContext {
                            video_frames: if is_video { &frames_src } else { &[] },
                            prev_rendered: None,
                            audio: audio_envs.as_deref(),
                        };
                        let mut out = render_frame_with_context(
                            src_for(fidx),
                            &request.config,
                            &user_palettes,
                            fidx,
                            None,
                            Some(&vctx),
                        )
                        .map_err(|e| e.to_string())?;
                        if blend > 0 && (idx as u32) < blend {
                            let tf = tail_start + idx as u32;
                            let tail_out = render_frame_with_context(
                                src_for(tf),
                                &request.config,
                                &user_palettes,
                                tf,
                                None,
                                Some(&vctx),
                            )
                            .map_err(|e| e.to_string())?;
                            let w_to = seamless_blend_weight(idx as u32, blend);
                            out.frame = blend_frames_rgba(&tail_out.frame, &out.frame, w_to);
                        }
                        Ok(out.frame)
                    })
                    .collect();
                let chunk_frames = match chunk_frames {
                    Ok(v) => v,
                    Err(e) => {
                        if let Some(enc) = encoder.take() {
                            enc.abort();
                        }
                        return Err(e);
                    }
                };
                for frame in &chunk_frames {
                    if cancel_flag.load(Ordering::Relaxed) {
                        if let Some(enc) = encoder.take() {
                            enc.abort();
                        }
                        return Err("Export cancelled".into());
                    }
                    if encoder.is_none() {
                        out_w = frame.width;
                        out_h = frame.height;
                        encoder = Some(AnimationStreamEncoder::start_with_hw(
                            out_w,
                            out_h,
                            request.fps,
                            &out_path,
                            fmt,
                            request.hw_encode,
                        )?);
                    }
                    if let Some(enc) = encoder.as_mut() {
                        enc.write_frame(frame)?;
                    }
                    exported += 1;
                }
                let _ = app.emit(
                    "chromoth://export-progress",
                    AnimationExportProgress {
                        phase: "rendering".into(),
                        completed: exported,
                        total,
                        percent: (exported as f32 / total.max(1) as f32) * 100.0,
                        path: path_for_ev.clone(),
                        format: fmt,
                    },
                );
                chunk_start = chunk_end;
            }
        }

        if cancel_flag.load(Ordering::Relaxed) {
            if let Some(enc) = encoder.take() {
                enc.abort();
            }
            return Err("Export cancelled".into());
        }

        let _ = app.emit(
            "chromoth://export-progress",
            AnimationExportProgress {
                phase: "encoding".into(),
                completed: total,
                total,
                percent: 100.0,
                path: path_for_ev.clone(),
                format: fmt,
            },
        );

        let bytes_written = match encoder.take() {
            Some(enc) => enc.finish()?,
            None => return Err("No frames rendered".into()),
        };

        Ok(AnimationExportResponse {
            path: request.path,
            bytes_written,
            frames_exported: exported,
            width: out_w,
            height: out_h,
        })
    })
    .await
    .map_err(|e| format!("Animation export worker failed: {e}"))?
}

fn decode_file_uri_to_local_path(raw: &str) -> Option<String> {
    let rest = raw.strip_prefix("file://")?;
    let path_part = if let Some(after_localhost) = rest.strip_prefix("localhost/") {
        format!("/{after_localhost}")
    } else if rest.starts_with('/') {
        rest.to_string()
    } else {
        // Non-local file URI authority (e.g. file://remotehost/...) is rejected
        return None;
    };
    let mut out = Vec::with_capacity(path_part.len());
    let bytes = path_part.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(v) = u8::from_str_radix(hex_str, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).ok()
}

fn parse_startup_file_arg() -> Option<String> {
    let mut after_double_dash = false;
    for arg in std::env::args_os().skip(1) {
        let Some(raw) = arg.to_str() else {
            continue;
        };
        if !after_double_dash {
            if raw == "--" {
                after_double_dash = true;
                continue;
            }
            if raw.starts_with('-') {
                continue;
            }
        }
        let path_str = if raw.starts_with("file://") {
            match decode_file_uri_to_local_path(raw) {
                Some(p) => p,
                None => continue,
            }
        } else {
            raw.to_string()
        };
        let pb = PathBuf::from(&path_str);
        if pb.is_file() {
            let resolved = pb.canonicalize().unwrap_or(pb);
            if let Some(s) = resolved.to_str() {
                return Some(s.to_string());
            }
        }
    }
    None
}

#[tauri::command]
fn get_cv_models_status() -> Vec<CvModelInfo> {
    cv_models_status()
}

#[tauri::command]
async fn install_cv_model(model: CvModelId) -> Result<CvModelInfo, String> {
    tauri::async_runtime::spawn_blocking(move || download_cv_model(model))
        .await
        .map_err(|e| format!("Model download task failed: {e}"))?
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct LoadedCubeLut {
    name: String,
    size: usize,
    cube: String,
}

#[tauri::command]
fn read_lut_cube_file(path: String) -> Result<LoadedCubeLut, String> {
    let pb = PathBuf::from(&path);
    let (parsed, text) = chromoth_core::Lut3D::read_cube_file(&pb)?;
    let name = pb
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Custom LUT")
        .to_string();
    Ok(LoadedCubeLut {
        name,
        size: parsed.size,
        cube: text,
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let initial_startup_file = parse_startup_file_arg();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            let config_dir = app
                .path()
                .app_config_dir()
                .unwrap_or_else(|_| PathBuf::from(".chromoth"));
            let store = PaletteStore::load(config_dir.clone());
            let preset_store = PresetStore::load(config_dir);
            let control_socket = chromoth_core::default_control_socket_path();
            app.manage(AppState {
                session: Mutex::new(SessionState {
                    source_id: 0,
                    source_name: String::new(),
                    frames: Arc::new(Vec::new()),
                    is_video: false,
                    video_fps: 24.0,
                    truncated: false,
                    audio_envelopes: Vec::new(),
                    audio_name: None,
                    audio_revision: 0,
                    pinned_source: None,
                    last_rendered: None,
                    latest_generation: 0,
                    live_config: PipelineConfig::default(),
                    current_frame: 0,
                    split_compare: false,
                    show_timeline: false,
                }),
                palettes: Mutex::new(store),
                presets: Mutex::new(preset_store),
                control_socket: control_socket.clone(),
                export_cancel: Arc::new(AtomicBool::new(false)),
                startup_file: Mutex::new(initial_startup_file),
            });
            control_server::spawn_control_server(app.handle().clone(), control_socket);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_metadata,
            get_startup_file,
            clear_startup_file,
            sync_ui_state,
            save_user_preset,
            delete_user_preset,
            import_preset_file,
            export_preset_file,
            list_palettes,
            save_user_palette,
            delete_user_palette,
            import_palette_file,
            export_palette_file,
            export_user_palettes_zip,
            extract_palette_from_active,
            extract_palette_from_path,
            extract_palette_from_clipboard,
            load_sample_image,
            list_sample_footage,
            load_sample_footage,
            pin_current_source,
            restore_pinned_source,
            get_gpu_backend_info,
            set_compute_backend_pref,
            clear_gpu_vram_pools,
            load_generator_canvas,
            load_image_path,
            load_image_bytes,
            load_video_path,
            load_audio_path,
            clear_audio_track,
            sync_playhead,
            paste_clipboard_image,
            render_preview,
            render_preview_raw,
            copy_rendered_to_clipboard,
            export_rendered_image,
            export_animation,
            cancel_animation_export,
            get_hw_video_probe,
            export_ascii_txt,
            export_svg_file,
            save_project_file,
            open_project_file,
            run_batch_job,
            import_custom_shape,
            get_cv_models_status,
            install_cv_model,
            read_lut_cube_file,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Chromoth");
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromoth_core::{EffectLayer, EffectParams, SlitScanMode};

    #[test]
    fn export_memory_budget_rejects_huge_upscales_cleanly() {
        // 6000x4000 @ 8x = 48000x32000 RGBA = ~5.72 GiB -> must fail preflight cleanly
        let err = validate_export_memory_budget(6000, 4000, 8).unwrap_err();
        assert!(err.contains("safety budget"), "unexpected error: {err}");
        // 1920x1080 @ 2x = 3840x2160 RGBA = ~31.6 MiB -> must pass
        assert!(validate_export_memory_budget(1920, 1080, 2).is_ok());
    }

    #[test]
    fn restore_embedded_palette_preserves_archived_colors_on_id_conflict() {
        let dir = std::env::temp_dir().join(format!(
            "chromoth_pal_conflict_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut store = PaletteStore::load(dir.clone());
        let local_edited = Palette {
            id: "studio_ink".into(),
            name: "Studio Ink".into(),
            category: "Custom".into(),
            colors: vec![[0, 0, 0], [255, 0, 0]],
            builtin: false,
        };
        store.upsert(local_edited).unwrap();

        let archived = Palette {
            id: "studio_ink".into(),
            name: "Studio Ink".into(),
            category: "Custom".into(),
            colors: vec![[0, 0, 0], [0, 255, 180]],
            builtin: false,
        };
        let mut cfg = PipelineConfig::default();
        cfg.color.palette_id = "studio_ink".into();

        restore_embedded_palette(&mut store, &mut cfg, Some(archived.clone())).unwrap();
        assert_ne!(
            cfg.color.palette_id, "studio_ink",
            "conflicting embedded palette must be scoped to a new ID"
        );
        let restored = store.find(&cfg.color.palette_id).unwrap();
        assert_eq!(restored.colors, archived.colors);
        // Original local palette remains intact
        assert_eq!(store.find("studio_ink").unwrap().colors, vec![[0, 0, 0], [255, 0, 0]]);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn deterministic_session_render_uses_video_history_for_slit_scan() {
        let f0 = ImageFrame::new(32, 24, vec![20; 32 * 24 * 4]).unwrap();
        let mut f1_rgba = vec![240u8; 32 * 24 * 4];
        for px in f1_rgba.chunks_exact_mut(4) {
            px[3] = 255;
        }
        let f1 = ImageFrame::new(32, 24, f1_rgba).unwrap();
        let inputs = SessionRenderInputs {
            frames: Arc::new(vec![f0.clone(), f1.clone()]),
            is_video: true,
            audio_envs: None,
        };

        let mut cfg = PipelineConfig::default();
        cfg.effect_stack.push(EffectLayer {
            id: "slit1".into(),
            enabled: true,
            mix: 1.0,
            params: EffectParams::SlitScan {
                mode: SlitScanMode::LinearX,
                time_depth: 1.0,
                frequency: 1.0,
                speed: 0.0,
                mix: 1.0,
            },
        });

        let with_ctx = render_session_frame_deterministic(&inputs, &cfg, &[], 1, None).unwrap();
        let without_ctx =
            chromoth_core::render_frame_at_time(&f1, &cfg, &[], 1, None).unwrap();
        assert_ne!(
            with_ctx.frame.rgba, without_ctx.frame.rgba,
            "session render path must feed video history into SlitScan instead of falling back to single-frame shear"
        );
    }

    #[test]
    fn preview_video_history_predicate_includes_motion_hud_only_when_enabled() {
        let mut cfg = PipelineConfig::default();
        assert!(!config_needs_video_history(&cfg));

        cfg.effect_stack.push(EffectLayer {
            id: "hud_motion".into(),
            enabled: false,
            mix: 1.0,
            params: EffectParams::BlobTrack {
                threshold: 0.25,
                min_area: 0.004,
                max_blobs: 6,
                show_boxes: true,
                show_labels: true,
                connect_lines: false,
                color: [255, 40, 40],
                opacity: 1.0,
                detect_mode: chromoth_core::HudDetectMode::Motion,
                hud_profile: chromoth_core::HudProfile::Tactical,
                box_style: chromoth_core::HudBoxStyle::FullBox,
                fill_mode: chromoth_core::HudFillMode::None,
                use_raw_source: true,
                target_color: [255, 0, 0],
                custom_labels: String::new(),
                geo_lat: 0.0,
                geo_lon: 0.0,
                accent_color: None,
            },
        });
        assert!(!config_needs_video_history(&cfg), "Disabled Motion HUD should not request video history");
        cfg.effect_stack[0].enabled = true;
        assert!(config_needs_video_history(&cfg), "Enabled Motion HUD must request video history in Studio preview");

        // Non-Motion HUD detectors do not require video history
        if let EffectParams::BlobTrack { ref mut detect_mode, .. } = cfg.effect_stack[0].params {
            *detect_mode = chromoth_core::HudDetectMode::Luminance;
        }
        assert!(!config_needs_video_history(&cfg), "Enabled Luminance HUD should not request video history");

        // Temporal video FX (SlitScan / Datamosh) continue to request video history when enabled
        cfg.effect_stack.push(EffectLayer {
            id: "slit".into(),
            enabled: true,
            mix: 1.0,
            params: EffectParams::SlitScan {
                mode: SlitScanMode::LinearX,
                time_depth: 0.6,
                frequency: 1.0,
                speed: 0.0,
                mix: 1.0,
            },
        });
        assert!(config_needs_video_history(&cfg), "Enabled SlitScan must request video history");
    }
}
