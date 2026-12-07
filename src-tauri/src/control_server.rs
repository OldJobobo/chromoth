use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

static AGENT_FX_COUNTER: AtomicU64 = AtomicU64::new(1);
const MAX_CONTROL_LINE_BYTES: usize = 16 * 1024 * 1024;
const MAX_CONCURRENT_CLIENTS: usize = 32;
const CLIENT_IDLE_READ_TIMEOUT: Duration = Duration::from_secs(60);
const CLIENT_WRITE_TIMEOUT: Duration = Duration::from_secs(30);

use chromoth_core::{
    algorithm_registry, apply_config_patch, ascii_charsets, build_effect_layer,
    decode_image_bytes, encode_png_bytes, engine_schema_json, export_frame_to_svg,
    export_image_to_path_with_marks, export_plotter_to_svg_with_context,
    export_riso_plates_to_svg_with_print_marks,
    extract_palette, generate_sample_image, import_palette_bytes, load_project_file,
    render_ascii_text, save_project_bytes, validate_pipeline_config, write_bytes_atomic,
    ControlRequest, ControlResponse, CropMarkStyle, ExportFormat, Palette,
    PaletteExtractionMethod, PipelineConfig, PrintMarksConfig, RenderMode, SvgExportMode,
};
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

use crate::video::{decode_video_frames, extract_audio_envelopes};
use crate::{commit_frames_inner, commit_frames_with_audio, AppState, SourceInfo};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSyncPayload {
    pub action: String,
    pub source: Option<SourceInfo>,
    pub config: PipelineConfig,
    pub current_frame: u32,
    pub split_compare: bool,
    pub show_timeline: bool,
    pub palettes: Vec<Palette>,
    pub presets: Vec<chromoth_core::Preset>,
}

/// Spawns the local Unix-domain-socket Live Desktop Control server on a background Tokio task.
#[cfg(unix)]
pub fn spawn_control_server(app: AppHandle, sock_path: PathBuf) {
    let bind_path = sock_path;

    tauri::async_runtime::spawn(async move {
        use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, PermissionsExt};

        if let Some(parent) = bind_path.parent() {
            if !parent.as_os_str().is_empty() {
                match std::fs::symlink_metadata(parent) {
                    Ok(meta) => {
                        if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
                            eprintln!(
                                "[chromoth-control] refusing to bind socket under non-directory/symlink {}",
                                parent.display()
                            );
                            return;
                        }
                        if let Ok(self_meta) = std::fs::metadata("/proc/self") {
                            let my_uid = self_meta.uid();
                            if meta.uid() != my_uid && meta.uid() != 0 {
                                eprintln!(
                                    "[chromoth-control] refusing to bind socket under foreign-owned dir {}",
                                    parent.display()
                                );
                                return;
                            }
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        let mut builder = std::fs::DirBuilder::new();
                        builder.recursive(true).mode(0o700);
                        if let Err(err) = builder.create(parent) {
                            eprintln!(
                                "[chromoth-control] failed to create dir {}: {err}",
                                parent.display()
                            );
                            return;
                        }
                    }
                    Err(e) => {
                        eprintln!(
                            "[chromoth-control] failed to stat dir {}: {e}",
                            parent.display()
                        );
                        return;
                    }
                }
            }
        }

        // Only unlink an existing path if it is a CONFIRMED stale Unix socket
        // (ConnectionRefused/NotFound). Never delete regular files, live instances, or sockets
        // whose connect failed with PermissionDenied / WouldBlock / other unexpected errors.
        if let Ok(meta) = std::fs::symlink_metadata(&bind_path) {
            if meta.file_type().is_socket() {
                match std::os::unix::net::UnixStream::connect(&bind_path) {
                    Ok(_) => {
                        eprintln!(
                            "[chromoth-control] another live Chromoth instance already owns {}; skipping control takeover",
                            bind_path.display()
                        );
                        return;
                    }
                    Err(e)
                        if matches!(
                            e.kind(),
                            std::io::ErrorKind::ConnectionRefused | std::io::ErrorKind::NotFound
                        ) =>
                    {
                        if let Err(rem_err) = std::fs::remove_file(&bind_path) {
                            eprintln!(
                                "[chromoth-control] failed to remove stale socket {}: {rem_err}",
                                bind_path.display()
                            );
                            return;
                        }
                    }
                    Err(e) => {
                        eprintln!(
                            "[chromoth-control] refusing to unlink socket {} after unexpected connect error: {e}",
                            bind_path.display()
                        );
                        return;
                    }
                }
            } else {
                eprintln!(
                    "[chromoth-control] refusing to unlink non-socket path {}",
                    bind_path.display()
                );
                return;
            }
        }

        let listener = match tokio::net::UnixListener::bind(&bind_path) {
            Ok(l) => l,
            Err(e) => {
                eprintln!("[chromoth-control] failed to bind {}: {e}", bind_path.display());
                return;
            }
        };

        if let Err(e) =
            std::fs::set_permissions(&bind_path, std::fs::Permissions::from_mode(0o600))
        {
            eprintln!(
                "[chromoth-control] failed to chmod 0600 {}: {e}",
                bind_path.display()
            );
            let _ = std::fs::remove_file(&bind_path);
            return;
        }

        let sem = Arc::new(tokio::sync::Semaphore::new(MAX_CONCURRENT_CLIENTS));
        loop {
            match listener.accept().await {
                Ok((stream, _)) => {
                    // Reject connections from other local UIDs via SO_PEERCRED
                    let my_uid = unsafe { libc_getuid() };
                    match stream.peer_cred() {
                        Ok(cred) if cred.uid() == my_uid => {}
                        _ => {
                            eprintln!("[chromoth-control] rejected peer with mismatched UID");
                            continue;
                        }
                    }
                    let Ok(permit) = sem.clone().try_acquire_owned() else {
                        eprintln!("[chromoth-control] max concurrent clients reached");
                        continue;
                    };
                    let app_clone = app.clone();
                    tauri::async_runtime::spawn(async move {
                        let _permit = permit;
                        handle_client(stream, app_clone).await;
                    });
                }
                Err(e) => {
                    eprintln!("[chromoth-control] transient accept error: {e}");
                    let _ = tokio::task::spawn_blocking(|| {
                        std::thread::sleep(std::time::Duration::from_millis(50));
                    })
                    .await;
                }
            }
        }
    });
}

#[cfg(unix)]
unsafe fn libc_getuid() -> u32 {
    unsafe extern "C" {
        fn getuid() -> u32;
    }
    unsafe { getuid() }
}

#[cfg(not(unix))]
pub fn spawn_control_server(_app: AppHandle, _sock_path: PathBuf) {}

#[cfg(unix)]
async fn handle_client(stream: tokio::net::UnixStream, app: AppHandle) {
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

    let (reader, mut writer) = stream.into_split();
    let mut reader = BufReader::new(reader);
    let mut raw_buf = Vec::new();

    loop {
        raw_buf.clear();
        let read_res = tokio::time::timeout(
            CLIENT_IDLE_READ_TIMEOUT,
            (&mut reader)
                .take((MAX_CONTROL_LINE_BYTES + 1) as u64)
                .read_until(b'\n', &mut raw_buf),
        )
        .await;
        let n = match read_res {
            Ok(Ok(0)) => break,
            Ok(Ok(n)) => n,
            Ok(Err(_)) | Err(_) => break,
        };
        if n > MAX_CONTROL_LINE_BYTES {
            let err_json = "{\"ok\":false,\"error\":\"Request exceeds 16 MiB limit\"}\n";
            let _ = tokio::time::timeout(CLIENT_WRITE_TIMEOUT, writer.write_all(err_json.as_bytes())).await;
            break;
        }
        let line = String::from_utf8_lossy(&raw_buf);
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let resp = match serde_json::from_str::<ControlRequest>(trimmed) {
            Ok(req) => dispatch_control_request(&app, req).await,
            Err(e) => ControlResponse::failure(format!("Invalid request JSON: {e}")),
        };
        let encoded = match serde_json::to_string(&resp) {
            Ok(s) => format!("{s}\n"),
            Err(e) => format!(
                "{{\"ok\":false,\"error\":\"Serialization failure: {}\"}}\n",
                e
            ),
        };
        let write_ok = tokio::time::timeout(CLIENT_WRITE_TIMEOUT, async {
            writer.write_all(encoded.as_bytes()).await?;
            writer.flush().await
        })
        .await;
        if !matches!(write_ok, Ok(Ok(()))) {
            break;
        }
    }
}

fn emit_agent_sync(app: &AppHandle, action: &str, updated_source: Option<SourceInfo>) {
    let state = app.state::<AppState>();
    let (config, current_frame, split_compare, show_timeline) = {
        let Ok(guard) = state.session.lock() else {
            return;
        };
        (
            guard.live_config.clone(),
            guard.current_frame,
            guard.split_compare,
            guard.show_timeline,
        )
    };
    let palettes = state
        .palettes
        .lock()
        .map(|g| g.all_palettes())
        .unwrap_or_default();
    let presets = state
        .presets
        .lock()
        .map(|g| g.all_presets())
        .unwrap_or_default();

    let payload = AgentSyncPayload {
        action: action.to_string(),
        source: updated_source,
        config,
        current_frame,
        split_compare,
        show_timeline,
        palettes,
        presets,
    };
    let _ = app.emit("chromoth://agent-sync", payload);
}

async fn dispatch_control_request(app: &AppHandle, req: ControlRequest) -> ControlResponse {
    let state = app.state::<AppState>();
    let args = req.args;

    match req.command.as_str() {
        "ping" => {
            let info = {
                let Ok(g) = state.session.lock() else {
                    return ControlResponse::failure("Session lock poisoned");
                };
                json!({
                    "app": "Chromoth",
                    "version": env!("CARGO_PKG_VERSION"),
                    "socket": state.control_socket.display().to_string(),
                    "sourceId": g.source_id,
                    "sourceName": g.source_name,
                    "isVideo": g.is_video,
                    "frameCount": g.frames.len(),
                    "mode": g.live_config.mode,
                    "algorithm": g.live_config.algorithm.id,
                })
            };
            ControlResponse::success(info)
        }

        "schema" => ControlResponse::success(engine_schema_json()),

        "list_algorithms" => ControlResponse::success(json!(algorithm_registry())),
        "list_charsets" => ControlResponse::success(json!(ascii_charsets())),
        "list_palettes" => {
            let Ok(g) = state.palettes.lock() else {
                return ControlResponse::failure("Palette store lock poisoned");
            };
            ControlResponse::success(json!(g.all_palettes()))
        }
        "list_presets" => {
            let Ok(g) = state.presets.lock() else {
                return ControlResponse::failure("Preset store lock poisoned");
            };
            ControlResponse::success(json!(g.all_presets()))
        }

        "get_state" => {
            let Ok(g) = state.session.lock() else {
                return ControlResponse::failure("Session lock poisoned");
            };
            let dims = g.frames.first().map(|f| (f.width, f.height));
            ControlResponse::success(json!({
                "sourceId": g.source_id,
                "sourceName": g.source_name,
                "width": dims.map(|d| d.0),
                "height": dims.map(|d| d.1),
                "isVideo": g.is_video,
                "frameCount": g.frames.len(),
                "currentFrame": g.current_frame,
                "splitCompare": g.split_compare,
                "showTimeline": g.show_timeline,
                "config": g.live_config,
            }))
        }

        "list_sample_footage" => {
            ControlResponse::success(json!({ "footage": chromoth_core::sample_footage_catalog() }))
        }

        "get_gpu_info" => ControlResponse::success(json!(chromoth_core::probe_gpu_backend())),

        "set_compute_backend" => {
            let Some(pref) = args.get("backend").and_then(|v| v.as_str()) else {
                return ControlResponse::failure("Missing required argument 'backend'");
            };
            match chromoth_core::ComputeBackend::parse_str(pref) {
                Ok(parsed) => {
                    chromoth_core::set_compute_backend(parsed);
                    if let Ok(mut g) = state.session.lock() {
                        g.last_rendered = None;
                    }
                    ControlResponse::success(json!(chromoth_core::probe_gpu_backend()))
                }
                Err(e) => ControlResponse::failure(e),
            }
        }

        "clear_gpu_pools" => {
            chromoth_core::clear_gpu_pools();
            ControlResponse::success(json!({ "cleared": true }))
        }

        "load_sample" | "load_sample_footage" => {
            if let Some(sample_id) = args.get("id").and_then(|v| v.as_str()) {
                let catalog = chromoth_core::sample_footage_catalog();
                let Some(desc) = catalog.into_iter().find(|d| d.id == sample_id) else {
                    return ControlResponse::failure(format!("Unknown sample footage '{sample_id}'"));
                };
                let (def_w, def_h) = if desc.animated {
                    (768, 512)
                } else {
                    (1440, 1020)
                };
                let w = args.get("width").and_then(|v| v.as_u64()).unwrap_or(def_w) as u32;
                let h = args.get("height").and_then(|v| v.as_u64()).unwrap_or(def_h) as u32;
                let w = w.clamp(128, 2048);
                let h = h.clamp(128, 2048);
                let id_owned = desc.id.to_string();
                let name_owned = desc.name.to_string();
                let animated = desc.animated;
                let total = desc.frame_count.max(1);
                let frames = match tokio::task::spawn_blocking(move || {
                    use rayon::prelude::*;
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
                {
                    Ok(f) => f,
                    Err(e) => return ControlResponse::failure(format!("Sample synthesis failed: {e}")),
                };
                return match commit_frames_with_audio(&state, frames, name_owned, animated, 24.0, false, None) {
                    Ok(info) => {
                        emit_agent_sync(app, "load_sample", Some(info.clone()));
                        ControlResponse::success(json!({
                            "sourceId": info.source_id,
                            "name": info.name,
                            "width": info.width,
                            "height": info.height,
                            "frameCount": info.frame_count,
                        }))
                    }
                    Err(e) => ControlResponse::failure(e),
                };
            }
            let w = args.get("width").and_then(|v| v.as_u64()).unwrap_or(960) as u32;
            let h = args.get("height").and_then(|v| v.as_u64()).unwrap_or(680) as u32;
            let frame = generate_sample_image(w.clamp(128, 2048), h.clamp(128, 2048));
            match commit_frames_inner(&state, vec![frame], "Optical Calibration Card".into(), false, 24.0, false) {
                Ok(info) => {
                    emit_agent_sync(app, "load_sample", Some(info.clone()));
                    ControlResponse::success(json!({
                        "sourceId": info.source_id,
                        "name": info.name,
                        "width": info.width,
                        "height": info.height,
                    }))
                }
                Err(e) => ControlResponse::failure(e),
            }
        }

        "load_image" => {
            let Some(path) = args.get("path").and_then(|v| v.as_str()) else {
                return ControlResponse::failure("Missing required argument 'path'");
            };
            let pb = PathBuf::from(path);
            let bytes = match std::fs::read(&pb) {
                Ok(b) => b,
                Err(e) => return ControlResponse::failure(format!("Failed to read image: {e}")),
            };
            let frame = match decode_image_bytes(&bytes) {
                Ok(f) => f,
                Err(e) => return ControlResponse::failure(e.to_string()),
            };
            let name = pb
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("Imported Image")
                .to_string();
            match commit_frames_inner(&state, vec![frame], name, false, 24.0, false) {
                Ok(info) => {
                    let _ = crate::stash_current_as_pinned(&state);
                    emit_agent_sync(app, "load_image", Some(info.clone()));
                    ControlResponse::success(json!({
                        "sourceId": info.source_id,
                        "name": info.name,
                        "width": info.width,
                        "height": info.height,
                    }))
                }
                Err(e) => ControlResponse::failure(e),
            }
        }

        "load_video" => {
            let Some(path) = args.get("path").and_then(|v| v.as_str()) else {
                return ControlResponse::failure("Missing required argument 'path'");
            };
            let expert = args.get("expertMode").and_then(|v| v.as_bool()).unwrap_or(false);
            let pb = PathBuf::from(path);
            let pb_audio = pb.clone();
            let name = pb
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("Imported Video")
                .to_string();
            let (decoded, audio_envs) = match tokio::task::spawn_blocking(move || {
                let dec = decode_video_frames(&pb, expert)?;
                let envs = extract_audio_envelopes(&pb_audio, dec.fps, dec.frames.len()).ok();
                Ok::<_, String>((dec, envs))
            })
            .await
            {
                Ok(Ok(d)) => d,
                Ok(Err(e)) => return ControlResponse::failure(e),
                Err(e) => return ControlResponse::failure(format!("Video worker failed: {e}")),
            };
            let embedded_audio = audio_envs.map(|envs| (format!("{name} (Audio)"), envs));
            match commit_frames_with_audio(
                &state,
                decoded.frames,
                name,
                true,
                decoded.fps,
                decoded.truncated,
                embedded_audio,
            ) {
                Ok(info) => {
                    let _ = crate::stash_current_as_pinned(&state);
                    let preserved_fps = (info.fps * 1000.0).round() / 1000.0;
                    if let Ok(mut g) = state.session.lock() {
                        g.show_timeline = true;
                        g.live_config.timeline.fps = preserved_fps;
                        g.live_config.timeline.total_frames = info.frame_count;
                        g.live_config.timeline.trim_start = 0;
                        g.live_config.timeline.trim_end = info.frame_count.saturating_sub(1);
                    }
                    emit_agent_sync(app, "load_video", Some(info.clone()));
                    ControlResponse::success(json!({
                        "sourceId": info.source_id,
                        "name": info.name,
                        "width": info.width,
                        "height": info.height,
                        "frameCount": info.frame_count,
                        "fps": preserved_fps,
                        "hasAudio": info.audio_track.is_some(),
                    }))
                }
                Err(e) => ControlResponse::failure(e),
            }
        }

        "patch_config" => {
            let patch = args.get("patch").unwrap_or(&args);
            let updated = {
                let Ok(mut g) = state.session.lock() else {
                    return ControlResponse::failure("Session lock poisoned");
                };
                match apply_config_patch(&g.live_config, patch) {
                    Ok(next) => {
                        g.live_config = next.clone();
                        next
                    }
                    Err(e) => return ControlResponse::failure(e.to_string()),
                }
            };
            emit_agent_sync(app, "patch_config", None);
            ControlResponse::success(json!({ "config": updated }))
        }

        "set_config" => {
            let cfg_val = args.get("config").unwrap_or(&args);
            let next: PipelineConfig = match serde_json::from_value(cfg_val.clone()) {
                Ok(c) => c,
                Err(e) => return ControlResponse::failure(format!("Invalid PipelineConfig: {e}")),
            };
            if let Err(e) = validate_pipeline_config(&next) {
                return ControlResponse::failure(e.to_string());
            }
            {
                let Ok(mut g) = state.session.lock() else {
                    return ControlResponse::failure("Session lock poisoned");
                };
                g.live_config = next.clone();
            }
            emit_agent_sync(app, "set_config", None);
            ControlResponse::success(json!({ "config": next }))
        }

        "apply_preset" => {
            let Some(preset_id) = args.get("presetId").and_then(|v| v.as_str()) else {
                return ControlResponse::failure("Missing required argument 'presetId'");
            };
            let preset = {
                let Ok(g) = state.presets.lock() else {
                    return ControlResponse::failure("Preset store lock poisoned");
                };
                match g.find(preset_id) {
                    Some(p) => p,
                    None => return ControlResponse::failure(format!("Preset '{preset_id}' not found")),
                }
            };
            {
                let Ok(mut g) = state.session.lock() else {
                    return ControlResponse::failure("Session lock poisoned");
                };
                g.live_config = preset.config.clone();
            }
            emit_agent_sync(app, "apply_preset", None);
            ControlResponse::success(json!({ "applied": preset.name, "config": preset.config }))
        }

        "add_effect" => {
            let Some(kind) = args.get("kind").and_then(|v| v.as_str()) else {
                return ControlResponse::failure("Missing required argument 'kind'");
            };
            let seq = AGENT_FX_COUNTER.fetch_add(1, Ordering::Relaxed);
            let id = format!(
                "fx_agent_{}_{seq}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis())
                    .unwrap_or(0)
            );
            let params_arg = args.get("params").filter(|v| !v.is_null());
            let layer = match build_effect_layer(kind, id, params_arg) {
                Ok(l) => l,
                Err(e) => return ControlResponse::failure(e.to_string()),
            };
            let stack_len = {
                let Ok(mut g) = state.session.lock() else {
                    return ControlResponse::failure("Session lock poisoned");
                };
                g.live_config.effect_stack.push(layer.clone());
                g.live_config.effect_stack.len()
            };
            emit_agent_sync(app, "add_effect", None);
            ControlResponse::success(json!({ "layer": layer, "stackLength": stack_len }))
        }

        "remove_effect" => {
            let Some(id) = args.get("id").and_then(|v| v.as_str()) else {
                return ControlResponse::failure("Missing required argument 'id'");
            };
            let removed = {
                let Ok(mut g) = state.session.lock() else {
                    return ControlResponse::failure("Session lock poisoned");
                };
                if let Some(removed_idx) = g.live_config.effect_stack.iter().position(|l| l.id == id) {
                    g.live_config.effect_stack.remove(removed_idx);
                    chromoth_core::remap_timeline_on_fx_remove(
                        &mut g.live_config.timeline,
                        removed_idx,
                        id,
                    );
                    true
                } else {
                    false
                }
            };
            if !removed {
                return ControlResponse::failure(format!("Effect layer '{id}' not found"));
            }
            emit_agent_sync(app, "remove_effect", None);
            ControlResponse::success(json!({ "removedId": id }))
        }

        "reorder_effect" => {
            let Some(id) = args.get("id").and_then(|v| v.as_str()) else {
                return ControlResponse::failure("Missing required argument 'id'");
            };
            let Some(to_idx) = args.get("index").and_then(|v| v.as_u64()) else {
                return ControlResponse::failure("Missing required argument 'index'");
            };
            let clamped = {
                let Ok(mut g) = state.session.lock() else {
                    return ControlResponse::failure("Session lock poisoned");
                };
                let Some(pos) = g.live_config.effect_stack.iter().position(|l| l.id == id) else {
                    return ControlResponse::failure(format!("Effect layer '{id}' not found"));
                };
                let item = g.live_config.effect_stack.remove(pos);
                let clamped = (to_idx as usize).min(g.live_config.effect_stack.len());
                g.live_config.effect_stack.insert(clamped, item);
                chromoth_core::remap_timeline_on_fx_move(&mut g.live_config.timeline, pos, clamped);
                clamped
            };
            emit_agent_sync(app, "reorder_effect", None);
            ControlResponse::success(json!({ "movedId": id, "index": clamped }))
        }

        "clear_effects" => {
            {
                let Ok(mut g) = state.session.lock() else {
                    return ControlResponse::failure("Session lock poisoned");
                };
                g.live_config.effect_stack.clear();
                chromoth_core::clear_fx_timeline_targets(&mut g.live_config.timeline);
            }
            emit_agent_sync(app, "clear_effects", None);
            ControlResponse::success(json!({ "cleared": true }))
        }

        "import_palette" => {
            let Some(path) = args.get("path").and_then(|v| v.as_str()) else {
                return ControlResponse::failure("Missing required argument 'path'");
            };
            let select = args.get("select").and_then(|v| v.as_bool()).unwrap_or(true);
            let bytes = match std::fs::read(path) {
                Ok(b) => b,
                Err(e) => return ControlResponse::failure(format!("Failed to read palette: {e}")),
            };
            let report = match import_palette_bytes(path, &bytes) {
                Ok(r) => r,
                Err(e) => return ControlResponse::failure(e.to_string()),
            };
            let imported = {
                let Ok(mut g) = state.palettes.lock() else {
                    return ControlResponse::failure("Palette store lock poisoned");
                };
                match g.import_many(report.palettes) {
                    Ok(list) => list,
                    Err(e) => return ControlResponse::failure(e),
                }
            };
            if select {
                if let Some(first) = imported.first() {
                    if let Ok(mut g) = state.session.lock() {
                        g.live_config.color.palette_id = first.id.clone();
                        g.live_config.color.custom_colors = None;
                        g.live_config.color.depth = (first.colors.len() as u32).clamp(2, 32);
                    }
                }
            }
            emit_agent_sync(app, "import_palette", None);
            ControlResponse::success(json!({
                "imported": imported,
                "skipped": report.skipped,
            }))
        }

        "extract_palette" => {
            let count = args.get("count").and_then(|v| v.as_u64()).unwrap_or(5) as u32;
            let method_str = args
                .get("method")
                .and_then(|v| v.as_str())
                .unwrap_or("retro_contrast");
            let method: PaletteExtractionMethod =
                match serde_json::from_value(Value::String(method_str.to_string())) {
                    Ok(m) => m,
                    Err(_) => {
                        return ControlResponse::failure(
                            "Invalid method (expected retro_contrast, oklab_k_means, or median_cut)",
                        )
                    }
                };
            let apply = args.get("apply").and_then(|v| v.as_bool()).unwrap_or(true);
            let save_name = args.get("saveName").and_then(|v| v.as_str()).map(str::to_string);

            let source = {
                let Ok(g) = state.session.lock() else {
                    return ControlResponse::failure("Session lock poisoned");
                };
                match g.frame_for_index(g.current_frame) {
                    Some(f) => f,
                    None => return ControlResponse::failure("No active image loaded"),
                }
            };

            let colors = match tokio::task::spawn_blocking(move || extract_palette(&source, count, method)).await {
                Ok(Ok(c)) => c,
                Ok(Err(e)) => return ControlResponse::failure(e.to_string()),
                Err(e) => return ControlResponse::failure(format!("Extractor failed: {e}")),
            };

            let mut saved_palette = None;
            if let Some(name) = save_name {
                if let Ok(mut pg) = state.palettes.lock() {
                    if let Ok(saved) = pg.upsert(Palette {
                        id: String::new(),
                        name,
                        category: "Extracted".into(),
                        colors: colors.clone(),
                        builtin: false,
                    }) {
                        saved_palette = Some(saved);
                    }
                }
            }

            if apply {
                if let Ok(mut sg) = state.session.lock() {
                    if let Some(ref sp) = saved_palette {
                        sg.live_config.color.palette_id = sp.id.clone();
                        sg.live_config.color.custom_colors = None;
                    } else {
                        sg.live_config.color.custom_colors = Some(colors.clone());
                    }
                    sg.live_config.color.depth = (colors.len() as u32).clamp(2, 32);
                }
                emit_agent_sync(app, "extract_palette", None);
            }

            ControlResponse::success(json!({
                "colors": colors,
                "saved": saved_palette,
                "applied": apply,
            }))
        }

        "set_frame" => {
            let Some(frame) = args.get("frame").and_then(|v| v.as_u64()) else {
                return ControlResponse::failure("Missing required argument 'frame'");
            };
            let clamped = {
                let Ok(mut g) = state.session.lock() else {
                    return ControlResponse::failure("Session lock poisoned");
                };
                let max_f = g.live_config.timeline.total_frames.saturating_sub(1);
                g.current_frame = (frame as u32).min(max_f);
                g.current_frame
            };
            emit_agent_sync(app, "set_frame", None);
            ControlResponse::success(json!({ "currentFrame": clamped }))
        }

        "set_ui" => {
            {
                let Ok(mut g) = state.session.lock() else {
                    return ControlResponse::failure("Session lock poisoned");
                };
                if let Some(s) = args.get("splitCompare").and_then(|v| v.as_bool()) {
                    g.split_compare = s;
                }
                if let Some(t) = args.get("showTimeline").and_then(|v| v.as_bool()) {
                    g.show_timeline = t;
                }
            }
            emit_agent_sync(app, "set_ui", None);
            ControlResponse::success(json!({ "updated": true }))
        }

        "snapshot" | "export" => {
            let Some(out_path) = args.get("path").and_then(|v| v.as_str()) else {
                return ControlResponse::failure("Missing required argument 'path'");
            };
            let format = args.get("format").and_then(|v| v.as_str()).unwrap_or("png");
            let upscale = args.get("upscale").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
            let max_dim = if req.command == "snapshot" {
                args.get("maxDim").and_then(|v| v.as_u64()).map(|n| n as u32)
            } else {
                None
            };

            let (inputs, config, fidx) = {
                let Ok(g) = state.session.lock() else {
                    return ControlResponse::failure("Session lock poisoned");
                };
                let fidx = g.current_frame;
                let cfg = g.live_config.clone();
                let inputs = match crate::snapshot_session_render_inputs(&g, fidx) {
                    Ok(i) => i,
                    Err(e) => return ControlResponse::failure(e),
                };
                (inputs, cfg, fidx)
            };
            let user_palettes = state
                .palettes
                .lock()
                .map(|g| g.user_palettes().to_vec())
                .unwrap_or_default();

            let out_pb = PathBuf::from(out_path);
            let fmt_owned = format.trim().to_ascii_lowercase();
            let reg_marks = args
                .get("registrationMarks")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let crop_marks_opt: Option<CropMarkStyle> = match args.get("cropMarks") {
                Some(v) if !v.is_null() => match serde_json::from_value(v.clone()) {
                    Ok(cm) => Some(cm),
                    Err(e) => return ControlResponse::failure(format!("Invalid cropMarks: {e}")),
                },
                _ => None,
            };
            let bleed_mm = args.get("bleedMm").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
            let dpi = args.get("dpi").and_then(|v| v.as_f64()).unwrap_or(300.0) as f32;
            let show_trim_box = args.get("showTrimBox").and_then(|v| v.as_bool()).unwrap_or(false);
            if !bleed_mm.is_finite() || !dpi.is_finite() {
                return ControlResponse::failure("bleedMm and dpi must be finite numbers");
            }

            let res = tokio::task::spawn_blocking(move || match fmt_owned.as_str() {
                "txt" | "ascii-txt" | "ascii_txt" => {
                    let source = inputs.frame_for(fidx)?;
                    let txt = render_ascii_text(source, &config, fidx).map_err(|e| e.to_string())?;
                    write_bytes_atomic(&out_pb, txt.as_bytes()).map_err(|e| e.to_string())?;
                    Ok::<_, String>(json!({ "path": out_pb, "bytesWritten": txt.len(), "format": "txt" }))
                }
                "svg-riso" | "svg_riso" | "svg-riso-plates" | "svg_riso_plates" => {
                    let source = inputs.frame_for(fidx)?;
                    let marks = PrintMarksConfig {
                        crop_marks: crop_marks_opt.unwrap_or(if reg_marks {
                            CropMarkStyle::Standard
                        } else {
                            CropMarkStyle::None
                        }),
                        bleed_mm,
                        dpi,
                        registration_marks: reg_marks,
                        show_trim_box,
                        paper_color: None,
                    };
                    let svg = export_riso_plates_to_svg_with_print_marks(
                        source,
                        &config,
                        &user_palettes,
                        fidx,
                        inputs.audio_envs.as_deref(),
                        &marks,
                        1,
                    )
                    .map_err(|e| e.to_string())?;
                    write_bytes_atomic(&out_pb, svg.svg.as_bytes()).map_err(|e| e.to_string())?;
                    Ok(json!({
                        "path": out_pb,
                        "bytesWritten": svg.svg.len(),
                        "layerCount": svg.layer_count,
                        "contourCount": svg.contour_count,
                    }))
                }
                "svg-plotter" | "svg_plotter" | "svg-strokes" | "svg_strokes" => {
                    let source = inputs.frame_for(fidx)?;
                    let svg = export_plotter_to_svg_with_context(
                        source,
                        &config,
                        &user_palettes,
                        fidx,
                        inputs.audio_envs.as_deref(),
                    );
                    write_bytes_atomic(&out_pb, svg.svg.as_bytes()).map_err(|e| e.to_string())?;
                    Ok(json!({
                        "path": out_pb,
                        "bytesWritten": svg.svg.len(),
                        "layerCount": svg.layer_count,
                        "contourCount": svg.contour_count,
                    }))
                }
                "svg-mosaic" | "svg_mosaic" | "svg-mosaic-polygons" | "svg_mosaic_polygons" => {
                    let source = inputs.frame_for(fidx)?;
                    let svg = chromoth_core::export_mosaic_to_svg(
                        source,
                        &config,
                        &user_palettes,
                    )
                    .map_err(|e| e.to_string())?;
                    write_bytes_atomic(&out_pb, svg.svg.as_bytes()).map_err(|e| e.to_string())?;
                    Ok(json!({
                        "path": out_pb,
                        "bytesWritten": svg.svg.len(),
                        "layerCount": svg.layer_count,
                        "contourCount": svg.contour_count,
                    }))
                }
                "svg-black" | "svg_black" | "svg-color" | "svg_color" => {
                    if config.mode == RenderMode::Mosaic {
                        let source = inputs.frame_for(fidx)?;
                        let svg = chromoth_core::export_mosaic_to_svg(
                            source,
                            &config,
                            &user_palettes,
                        )
                        .map_err(|e| e.to_string())?;
                        write_bytes_atomic(&out_pb, svg.svg.as_bytes()).map_err(|e| e.to_string())?;
                        return Ok(json!({
                            "path": out_pb,
                            "bytesWritten": svg.svg.len(),
                            "layerCount": svg.layer_count,
                            "contourCount": svg.contour_count,
                        }));
                    }
                    if config.mode == RenderMode::Plotter {
                        let source = inputs.frame_for(fidx)?;
                        let svg = export_plotter_to_svg_with_context(
                            source,
                            &config,
                            &user_palettes,
                            fidx,
                            inputs.audio_envs.as_deref(),
                        );
                        write_bytes_atomic(&out_pb, svg.svg.as_bytes()).map_err(|e| e.to_string())?;
                        return Ok(json!({
                            "path": out_pb,
                            "bytesWritten": svg.svg.len(),
                            "layerCount": svg.layer_count,
                            "contourCount": svg.contour_count,
                        }));
                    }
                    let rendered = crate::render_session_frame_deterministic(
                        &inputs,
                        &config,
                        &user_palettes,
                        fidx,
                        max_dim,
                    )?;
                    let stride = if config.mode == RenderMode::Dither && config.effect_stack.is_empty() {
                        config.algorithm.scale.clamp(1, 32)
                    } else {
                        1
                    };
                    let mode = if fmt_owned.contains("black") {
                        SvgExportMode::BlackEmbroidery {
                            threshold: 0.5,
                            invert: false,
                        }
                    } else {
                        SvgExportMode::ColorLayers
                    };
                    let svg = export_frame_to_svg(&rendered.frame, mode, stride);
                    write_bytes_atomic(&out_pb, svg.svg.as_bytes()).map_err(|e| e.to_string())?;
                    Ok(json!({
                        "path": out_pb,
                        "bytesWritten": svg.svg.len(),
                        "layerCount": svg.layer_count,
                        "contourCount": svg.contour_count,
                        "renderMs": rendered.render_ms,
                    }))
                }
                "png" | "jpg" | "jpeg" | "webp" => {
                    let factor = upscale.clamp(1, 8);
                    let src_preview = inputs.frame_for(fidx)?;
                    let est_w = max_dim.map(|m| src_preview.width.min(m)).unwrap_or(src_preview.width);
                    let est_h = max_dim.map(|m| src_preview.height.min(m)).unwrap_or(src_preview.height);
                    crate::validate_export_memory_budget(est_w, est_h, factor)?;
                    let rendered = crate::render_session_frame_deterministic(
                        &inputs,
                        &config,
                        &user_palettes,
                        fidx,
                        max_dim,
                    )?;
                    crate::validate_export_memory_budget(
                        rendered.frame.width,
                        rendered.frame.height,
                        factor,
                    )?;
                    let exp_fmt = match fmt_owned.as_str() {
                        "jpg" | "jpeg" => ExportFormat::Jpg { quality: 92 },
                        "webp" => ExportFormat::Webp,
                        "png" => ExportFormat::Png,
                        _ => unreachable!(),
                    };
                    let raster_marks = PrintMarksConfig {
                        crop_marks: crop_marks_opt.unwrap_or(CropMarkStyle::None),
                        bleed_mm,
                        dpi,
                        registration_marks: reg_marks,
                        show_trim_box,
                        paper_color: None,
                    };
                    let (written, final_w, final_h) =
                        if fmt_owned == "png" && factor <= 1 && !raster_marks.is_active() {
                            let png = encode_png_bytes(&rendered.frame).map_err(|e| e.to_string())?;
                            write_bytes_atomic(&out_pb, &png).map_err(|e| e.to_string())?;
                            (png.len() as u64, rendered.frame.width, rendered.frame.height)
                        } else {
                            export_image_to_path_with_marks(
                                &rendered.frame,
                                &out_pb,
                                exp_fmt,
                                factor,
                                if raster_marks.is_active() {
                                    Some(&raster_marks)
                                } else {
                                    None
                                },
                            )
                            .map_err(|e| e.to_string())?
                        };
                    Ok(json!({
                        "path": out_pb,
                        "bytesWritten": written,
                        "width": final_w,
                        "height": final_h,
                        "renderMs": rendered.render_ms,
                    }))
                }
                other => Err(format!(
                    "Unsupported export format '{other}' (expected png, jpg, webp, svg-black, svg-color, svg-riso, svg-plotter, svg-mosaic, or txt)"
                )),
            })
            .await;

            match res {
                Ok(Ok(val)) => ControlResponse::success(val),
                Ok(Err(e)) => ControlResponse::failure(e),
                Err(e) => ControlResponse::failure(format!("Export worker failed: {e}")),
            }
        }

        "save_project" => {
            let Some(path) = args.get("path").and_then(|v| v.as_str()) else {
                return ControlResponse::failure("Missing required argument 'path'");
            };
            let allow_lossy = args
                .get("allowLossy")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let (source, name, config, saved_frame, omitted_video_frames, omitted_audio) = {
                let Ok(g) = state.session.lock() else {
                    return ControlResponse::failure("Session lock poisoned");
                };
                let saved_frame = g.current_frame;
                let Some(f) = g.frame_for_index(saved_frame) else {
                    return ControlResponse::failure("No source loaded");
                };
                let omitted_video_frames = if g.is_video && g.frames.len() > 1 {
                    g.frames.len().saturating_sub(1)
                } else {
                    0
                };
                let omitted_audio = !g.audio_envelopes.is_empty();
                (
                    f,
                    g.source_name.clone(),
                    g.live_config.clone(),
                    saved_frame,
                    omitted_video_frames,
                    omitted_audio,
                )
            };
            let is_lossy = omitted_video_frames > 0 || omitted_audio;
            if is_lossy && !allow_lossy {
                let mut details = Vec::new();
                if omitted_video_frames > 0 {
                    details.push(format!(
                        "multi-frame video ({} extra frames will not be embedded)",
                        omitted_video_frames
                    ));
                }
                if omitted_audio {
                    details.push("imported audio track (audio will not be embedded)".into());
                }
                return ControlResponse::failure(format!(
                    "Refusing lossy .chromoth save: session has {}. Pass allowLossy=true (or --allow-lossy) to save only frame {saved_frame} and pipeline settings.",
                    details.join(" and ")
                ));
            }
            let embedded = state
                .palettes
                .lock()
                .ok()
                .and_then(|g| g.find(&config.color.palette_id))
                .filter(|p| !p.builtin);
            match save_project_bytes(&source, &name, &config, embedded) {
                Ok(bytes) => {
                    if let Err(e) = write_bytes_atomic(Path::new(path), &bytes) {
                        return ControlResponse::failure(format!("Failed to write project file: {e}"));
                    }
                    ControlResponse::success(json!({
                        "path": path,
                        "bytesWritten": bytes.len(),
                        "lossy": is_lossy,
                        "savedFrameIndex": saved_frame,
                        "omittedVideoFrames": omitted_video_frames,
                        "omittedAudio": omitted_audio,
                    }))
                }
                Err(e) => ControlResponse::failure(e.to_string()),
            }
        }

        "open_project" => {
            let Some(path) = args.get("path").and_then(|v| v.as_str()) else {
                return ControlResponse::failure("Missing required argument 'path'");
            };
            let mut loaded = match load_project_file(Path::new(path)) {
                Ok(l) => l,
                Err(e) => return ControlResponse::failure(e.to_string()),
            };
            if let Ok(mut pg) = state.palettes.lock() {
                if let Err(e) = crate::restore_embedded_palette(
                    &mut pg,
                    &mut loaded.config,
                    loaded.embedded_palette,
                ) {
                    return ControlResponse::failure(format!(
                        "Failed to restore embedded project palette: {e}"
                    ));
                }
            }
            match commit_frames_inner(&state, vec![loaded.source], loaded.source_name, false, 24.0, false) {
                Ok(info) => {
                    let _ = crate::stash_current_as_pinned(&state);
                    if let Ok(mut sg) = state.session.lock() {
                        sg.live_config = loaded.config.clone();
                    }
                    emit_agent_sync(app, "open_project", Some(info.clone()));
                    ControlResponse::success(json!({
                        "sourceId": info.source_id,
                        "name": info.name,
                        "config": loaded.config,
                    }))
                }
                Err(e) => ControlResponse::failure(e),
            }
        }

        other => ControlResponse::failure(format!(
            "Unknown command '{other}'. Valid commands: ping, schema, get_state, list_algorithms, list_palettes, list_presets, list_charsets, list_sample_footage, get_gpu_info, set_compute_backend, clear_gpu_pools, load_sample, load_sample_footage, load_image, load_video, patch_config, set_config, apply_preset, add_effect, remove_effect, reorder_effect, clear_effects, import_palette, extract_palette, set_frame, set_ui, snapshot, export, save_project, open_project"
        )),
    }
}
