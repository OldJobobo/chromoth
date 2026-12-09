use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::thread::JoinHandle;

use chromoth_core::{
    build_rawvideo_mp4_ffmpeg_command, encode_png_bytes, AudioFrameEnvelope, HwEncodeMode,
    ImageFrame,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone)]
pub struct DecodedVideo {
    pub fps: f32,
    pub frames: Vec<ImageFrame>,
    pub truncated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimationExportFormat {
    Mp4,
    Webm,
    Gif,
    PngSequence,
}

#[derive(Debug, Deserialize)]
struct FfprobeOutput {
    streams: Option<Vec<FfprobeStream>>,
}

#[derive(Debug, Deserialize)]
struct FfprobeStream {
    width: Option<u32>,
    height: Option<u32>,
    r_frame_rate: Option<String>,
    avg_frame_rate: Option<String>,
    tags: Option<FfprobeTags>,
    side_data_list: Option<Vec<FfprobeSideData>>,
}

#[derive(Debug, Deserialize)]
struct FfprobeTags {
    rotate: Option<String>,
}

#[derive(Debug, Deserialize)]
struct FfprobeSideData {
    rotation: Option<f64>,
}

fn ffmpeg_file_arg(path: &Path) -> OsString {
    let mut arg = OsString::from("file:");
    arg.push(path.as_os_str());
    arg
}

fn spawn_stderr_drain(stderr: Option<std::process::ChildStderr>) -> JoinHandle<String> {
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(s) = stderr {
            let _ = s.take(256 * 1024).read_to_end(&mut buf);
        }
        String::from_utf8_lossy(&buf).trim().to_string()
    })
}

fn parse_rate(s: &str) -> Option<f32> {
    let (num, den) = s.split_once('/')?;
    let n: f32 = num.parse().ok()?;
    let d: f32 = den.parse().ok()?;
    if d > 0.0 && n > 0.0 {
        Some((n / d).clamp(1.0, 120.0))
    } else {
        None
    }
}

fn probe_video_stream(path: &Path) -> Result<(u32, u32, f32), String> {
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height,r_frame_rate,avg_frame_rate:stream_tags=rotate:stream_side_data=rotation",
            "-of",
            "json",
        ])
        .arg(ffmpeg_file_arg(path))
        .output()
        .map_err(|e| format!("ffprobe not available ({e}). Install ffmpeg to import videos."))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("ffprobe failed: {stderr}"));
    }

    let parsed: FfprobeOutput = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("Failed to parse ffprobe output: {e}"))?;
    let stream = parsed
        .streams
        .and_then(|s| s.into_iter().next())
        .ok_or_else(|| "No video stream found in file".to_string())?;

    let mut width = stream.width.ok_or("Missing video width")?;
    let mut height = stream.height.ok_or("Missing video height")?;

    // Respect display-matrix / metadata rotation so portrait phone videos aren't squashed
    let rot_deg = stream
        .side_data_list
        .as_deref()
        .and_then(|list| list.iter().find_map(|sd| sd.rotation))
        .or_else(|| {
            stream
                .tags
                .as_ref()
                .and_then(|t| t.rotate.as_deref())
                .and_then(|r| r.parse::<f64>().ok())
        })
        .unwrap_or(0.0);
    let quarter_turns = (rot_deg.round() as i64).rem_euclid(180);
    if quarter_turns == 90 {
        std::mem::swap(&mut width, &mut height);
    }

    let fps = stream
        .avg_frame_rate
        .as_deref()
        .and_then(parse_rate)
        .or_else(|| stream.r_frame_rate.as_deref().and_then(parse_rate))
        .unwrap_or(24.0);

    Ok((width, height, fps))
}

/// Maximum resident decoded RGBA bytes for video imports (prevents OOM on huge clips).
const MAX_VIDEO_DECODE_BYTES_DEFAULT: usize = 512 * 1024 * 1024; // 512 MiB
const MAX_VIDEO_DECODE_BYTES_EXPERT: usize = 1536 * 1024 * 1024; // 1.5 GiB

pub fn decode_video_frames(path: &Path, expert_mode: bool) -> Result<DecodedVideo, String> {
    let probed = probe_video_stream(path)?;
    match decode_video_frames_inner(path, probed, expert_mode, true) {
        Ok(v) => Ok(v),
        Err(_hw_err) => decode_video_frames_inner(path, probed, expert_mode, false),
    }
}

fn decode_video_frames_inner(
    path: &Path,
    (src_w, src_h, fps): (u32, u32, f32),
    expert_mode: bool,
    try_hwaccel: bool,
) -> Result<DecodedVideo, String> {
    let max_dim: u32 = if expert_mode { 1920 } else { 960 };
    let max_frames_cfg: usize = if expert_mode { 1200 } else { 240 };
    let byte_budget: usize = if expert_mode {
        MAX_VIDEO_DECODE_BYTES_EXPERT
    } else {
        MAX_VIDEO_DECODE_BYTES_DEFAULT
    };

    let (out_w, out_h) = if src_w.max(src_h) > max_dim {
        let ratio = max_dim as f32 / src_w.max(src_h) as f32;
        let nw = (((src_w as f32 * ratio).round() as u32) / 2 * 2).max(2);
        let nh = (((src_h as f32 * ratio).round() as u32) / 2 * 2).max(2);
        (nw, nh)
    } else {
        (src_w, src_h)
    };

    let frame_bytes = (out_w as usize)
        .checked_mul(out_h as usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| format!("Video dimensions {out_w}x{out_h} overflow buffer size"))?;
    if frame_bytes == 0 || frame_bytes > byte_budget {
        return Err(format!(
            "Single decoded frame ({out_w}x{out_h}, {:.1} MiB) exceeds memory budget ({:.0} MiB)",
            frame_bytes as f64 / (1024.0 * 1024.0),
            byte_budget as f64 / (1024.0 * 1024.0),
        ));
    }
    let max_frames = (byte_budget / frame_bytes).max(1).min(max_frames_cfg);

    let vf = format!("scale={out_w}:{out_h}:flags=bilinear");
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-v", "error"]);
    if try_hwaccel {
        cmd.args(["-hwaccel", "auto"]);
    }
    let mut child = cmd
        .arg("-i")
        .arg(ffmpeg_file_arg(path))
        .args([
            "-vf",
            &vf,
            "-frames:v",
            &(max_frames + 1).to_string(),
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn ffmpeg: {e}"))?;

    let stderr_handle = spawn_stderr_drain(child.stderr.take());
    let mut stdout = match child.stdout.take() {
        Some(s) => s,
        None => {
            let _ = child.kill();
            let _ = child.wait();
            let _ = stderr_handle.join();
            return Err("Failed to capture ffmpeg stdout".into());
        }
    };

    let mut frames = Vec::new();
    let mut truncated = false;
    let mut read_err: Option<String> = None;
    let mut partial_trailing_bytes = 0usize;

    loop {
        let mut buf = vec![0u8; frame_bytes];
        let mut read_so_far = 0usize;
        while read_so_far < frame_bytes {
            match stdout.read(&mut buf[read_so_far..]) {
                Ok(0) => break,
                Ok(n) => read_so_far += n,
                Err(e) => {
                    read_err = Some(format!("Error reading video frame: {e}"));
                    break;
                }
            }
        }
        if read_err.is_some() {
            break;
        }
        if read_so_far < frame_bytes {
            partial_trailing_bytes = read_so_far;
            break;
        }
        if frames.len() >= max_frames {
            truncated = true;
            break;
        }
        match ImageFrame::new(out_w, out_h, buf) {
            Ok(frame) => frames.push(frame),
            Err(e) => {
                read_err = Some(e.to_string());
                break;
            }
        }
    }

    drop(stdout);
    if truncated || read_err.is_some() {
        let _ = child.kill();
    }
    let exit_status = child.wait().ok();
    let stderr_msg = stderr_handle.join().unwrap_or_default();

    if let Some(err) = read_err {
        return Err(if stderr_msg.is_empty() {
            err
        } else {
            format!("{err} (ffmpeg: {stderr_msg})")
        });
    }

    // When we did not intentionally stop at the frame/memory cap, verify clean EOF & exit status
    if !truncated {
        if partial_trailing_bytes > 0 {
            return Err(format!(
                "Video stream ended mid-frame after {} frame(s) ({partial_trailing_bytes}/{frame_bytes} bytes){}",
                frames.len(),
                if stderr_msg.is_empty() {
                    String::new()
                } else {
                    format!(": {stderr_msg}")
                }
            ));
        }
        if !exit_status.is_some_and(|s| s.success()) {
            return Err(if stderr_msg.is_empty() {
                format!(
                    "Video decoder exited with error after {} frame(s)",
                    frames.len()
                )
            } else {
                format!("Video decode failed: {stderr_msg}")
            });
        }
    }

    if frames.is_empty() {
        return Err(if stderr_msg.is_empty() {
            "No frames could be decoded from video".into()
        } else {
            format!("Video decode failed: {stderr_msg}")
        });
    }

    Ok(DecodedVideo {
        fps,
        frames,
        truncated,
    })
}

/// Extracts per-frame `{ bass, mid, treble, rms }` audio reactivity envelopes via piped `ffmpeg` PCM.
pub fn extract_audio_envelopes(
    path: &Path,
    fps: f32,
    max_frames: usize,
) -> Result<Vec<AudioFrameEnvelope>, String> {
    let sample_rate = 22050.0f32;
    let fps_safe = fps.clamp(1.0, 120.0);
    let max_secs = ((max_frames.max(24) as f32 / fps_safe) + 1.0).min(120.0);
    let dur_str = format!("{max_secs:.2}");

    let output = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(ffmpeg_file_arg(path))
        .args([
            "-vn",
            "-t",
            &dur_str,
            "-ac",
            "1",
            "-ar",
            "22050",
            "-f",
            "f32le",
            "-",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("Failed to spawn ffmpeg for audio extraction: {e}"))?;

    if !output.status.success() || output.stdout.len() < 16 {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(if stderr.trim().is_empty() {
            "No audio stream found in media file".into()
        } else {
            format!("Audio extraction failed: {}", stderr.trim())
        });
    }

    let samples: Vec<f32> = output
        .stdout
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect();

    let spf = ((sample_rate / fps_safe).round() as usize).max(64);
    let num_frames = (samples.len() / spf).min(max_frames.max(1));
    if num_frames == 0 {
        return Err("Audio stream too short".into());
    }

    let dt = 1.0 / sample_rate;
    let rc_low = 1.0 / (std::f32::consts::TAU * 220.0);
    let a_low = dt / (rc_low + dt);
    let rc_mid = 1.0 / (std::f32::consts::TAU * 2400.0);
    let a_mid = dt / (rc_mid + dt);

    let mut lp_low = 0.0f32;
    let mut lp_mid = 0.0f32;
    let mut envs = Vec::with_capacity(num_frames);

    let mut max_b = 1e-5f32;
    let mut max_m = 1e-5f32;
    let mut max_t = 1e-5f32;
    let mut max_r = 1e-5f32;

    for f in 0..num_frames {
        let start = f * spf;
        let end = (start + spf).min(samples.len());
        let mut sb = 0.0f64;
        let mut sm = 0.0f64;
        let mut st = 0.0f64;
        let mut sr = 0.0f64;
        let count = (end - start).max(1) as f64;

        for &x in &samples[start..end] {
            lp_low += a_low * (x - lp_low);
            lp_mid += a_mid * (x - lp_mid);
            let bass = lp_low;
            let mid = lp_mid - lp_low;
            let treble = x - lp_mid;
            sb += (bass * bass) as f64;
            sm += (mid * mid) as f64;
            st += (treble * treble) as f64;
            sr += (x * x) as f64;
        }

        let b = (sb / count).sqrt() as f32;
        let m = (sm / count).sqrt() as f32;
        let t = (st / count).sqrt() as f32;
        let r = (sr / count).sqrt() as f32;

        max_b = max_b.max(b);
        max_m = max_m.max(m);
        max_t = max_t.max(t);
        max_r = max_r.max(r);
        envs.push(AudioFrameEnvelope {
            bass: b,
            mid: m,
            treble: t,
            rms: r,
        });
    }

    for e in &mut envs {
        e.bass = (e.bass / max_b).clamp(0.0, 1.0);
        e.mid = (e.mid / max_m).clamp(0.0, 1.0);
        e.treble = (e.treble / max_t).clamp(0.0, 1.0);
        e.rms = (e.rms / max_r).clamp(0.0, 1.0);
    }

    Ok(envs)
}

/// Streaming animation encoder that pipes rendered RGBA frames directly into ffmpeg or a staged PNG sequence
/// without buffering the entire clip in RAM, with concurrent stderr draining, unrelated-file preservation,
/// and zombie-free cleanup on abort or drop.
pub enum AnimationStreamEncoder {
    PngSequence {
        out_dir: PathBuf,
        staging_dir: PathBuf,
        staged_names: Vec<String>,
        next_idx: usize,
        total_bytes: u64,
        committed: bool,
    },
    Ffmpeg {
        out_path: PathBuf,
        temp_path: PathBuf,
        child: Child,
        stdin: Option<ChildStdin>,
        stderr_handle: Option<JoinHandle<String>>,
        committed: bool,
    },
}

fn is_chromoth_sequence_frame_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("frame_") else {
        return false;
    };
    let Some(digits) = rest.strip_suffix(".png") else {
        return false;
    };
    if digits.len() < 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    // Exact bijection with `format!("frame_{:04}.png", 1..)`:
    // - 4 digits: 0001..=9999 (never 0000)
    // - 5+ digits: 10000+ (no leading zero, so unrelated frame_00001.png is untouched)
    if digits.len() == 4 {
        digits != "0000"
    } else {
        !digits.starts_with('0')
    }
}

impl AnimationStreamEncoder {
    #[allow(dead_code)]
    pub fn start(
        width: u32,
        height: u32,
        fps: f32,
        out_path: &Path,
        format: AnimationExportFormat,
    ) -> Result<Self, String> {
        Self::start_with_hw(width, height, fps, out_path, format, HwEncodeMode::Auto)
    }

    pub fn start_with_hw(
        width: u32,
        height: u32,
        fps: f32,
        out_path: &Path,
        format: AnimationExportFormat,
        hw_encode: HwEncodeMode,
    ) -> Result<Self, String> {
        if format == AnimationExportFormat::PngSequence {
            std::fs::create_dir_all(out_path)
                .map_err(|e| format!("Failed to create PNG sequence folder: {e}"))?;
            // Stage frames inside a unique temporary subfolder so unrelated files (e.g. frame_reference.png)
            // are NEVER deleted and cancelling mid-export leaves the destination folder completely untouched.
            let ts = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let staging_dir = out_path.join(format!(
                ".chromoth_seq_{}_{}",
                std::process::id(),
                ts
            ));
            std::fs::create_dir_all(&staging_dir)
                .map_err(|e| format!("Failed to create PNG staging folder: {e}"))?;
            return Ok(Self::PngSequence {
                out_dir: out_path.to_path_buf(),
                staging_dir,
                staged_names: Vec::new(),
                next_idx: 1,
                total_bytes: 0,
                committed: false,
            });
        }

        let fps_str = format!("{:.3}", fps.clamp(1.0, 120.0));
        let even_w = width + (width % 2);
        let even_h = height + (height % 2);
        let size_arg = format!("{width}x{height}");

        // Encode into a sibling temporary file (preserving extension for FFmpeg muxer selection)
        // and atomically rename onto `out_path` only after FFmpeg succeeds, so cancelling or failing
        // a re-export never corrupts an existing finished video.
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let ext = out_path
            .extension()
            .and_then(|e| e.to_str())
            .filter(|e| !e.is_empty())
            .unwrap_or(match format {
                AnimationExportFormat::Mp4 => "mp4",
                AnimationExportFormat::Webm => "webm",
                AnimationExportFormat::Gif => "gif",
                AnimationExportFormat::PngSequence => "png",
            });
        let parent_dir = out_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let temp_path = parent_dir.join(format!(
            ".chromoth_tmp_{}_{}.{}",
            std::process::id(),
            ts,
            ext
        ));

        // Pre-create the temporary sibling with restrictive/matching permissions BEFORE spawning
        // FFmpeg so a private destination (e.g. 0600) is never staged with wider umask permissions.
        #[cfg(unix)]
        {
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            let existing_mode = std::fs::metadata(out_path)
                .ok()
                .map(|m| m.permissions().mode() & 0o777);
            let mut opts = std::fs::OpenOptions::new();
            opts.write(true).create_new(true);
            if let Some(mode) = existing_mode {
                opts.mode(mode);
            }
            let f = opts
                .open(&temp_path)
                .map_err(|e| format!("Failed to create temporary video staging file: {e}"))?;
            if let Some(mode) = existing_mode {
                f.set_permissions(std::fs::Permissions::from_mode(mode))
                    .map_err(|e| {
                        let _ = std::fs::remove_file(&temp_path);
                        format!("Failed to preserve staging file permissions: {e}")
                    })?;
            }
        }

        let mut cmd = match format {
            AnimationExportFormat::Mp4 => {
                let vf = format!("pad={even_w}:{even_h}:0:0:black");
                let (c, _enc) = build_rawvideo_mp4_ffmpeg_command(
                    width,
                    height,
                    even_w,
                    even_h,
                    &fps_str,
                    &vf,
                    16,
                    "medium",
                    None,
                    hw_encode,
                    &temp_path,
                );
                c
            }
            AnimationExportFormat::Webm => {
                let mut c = Command::new("ffmpeg");
                let vf = format!("pad={even_w}:{even_h}:0:0:black");
                c.args([
                    "-y",
                    "-v",
                    "error",
                    "-f",
                    "rawvideo",
                    "-pix_fmt",
                    "rgba",
                    "-s",
                    &size_arg,
                    "-r",
                    &fps_str,
                    "-i",
                    "-",
                    "-vf",
                    &vf,
                    "-c:v",
                    "libvpx-vp9",
                    "-crf",
                    "24",
                    "-b:v",
                    "0",
                    "-pix_fmt",
                    "yuv420p",
                ])
                .arg(&temp_path);
                c
            }
            AnimationExportFormat::Gif => {
                let mut c = Command::new("ffmpeg");
                c.args([
                    "-y",
                    "-v",
                    "error",
                    "-f",
                    "rawvideo",
                    "-pix_fmt",
                    "rgba",
                    "-s",
                    &size_arg,
                    "-r",
                    &fps_str,
                    "-i",
                    "-",
                    "-filter_complex",
                    "[0:v] split [a][b];[a] palettegen=stats_mode=diff [p];[b][p] paletteuse=dither=none",
                ])
                .arg(&temp_path);
                c
            }
            AnimationExportFormat::PngSequence => unreachable!(),
        };

        let mut child = cmd
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| {
                let _ = std::fs::remove_file(&temp_path);
                format!("Failed to spawn ffmpeg encoder: {e}")
            })?;

        let stdin = child.stdin.take();
        let stderr_handle = Some(spawn_stderr_drain(child.stderr.take()));

        Ok(Self::Ffmpeg {
            out_path: out_path.to_path_buf(),
            temp_path,
            child,
            stdin,
            stderr_handle,
            committed: false,
        })
    }

    pub fn write_frame(&mut self, frame: &ImageFrame) -> Result<(), String> {
        match self {
            Self::PngSequence {
                staging_dir,
                staged_names,
                next_idx,
                total_bytes,
                ..
            } => {
                let png = encode_png_bytes(frame).map_err(|e| e.to_string())?;
                let file_name = format!("frame_{:04}.png", *next_idx);
                let file_path = staging_dir.join(&file_name);
                let mut f = std::fs::File::create(&file_path)
                    .map_err(|e| format!("Failed to create frame PNG: {e}"))?;
                f.write_all(&png)
                    .and_then(|()| f.flush())
                    .and_then(|()| f.sync_all())
                    .map_err(|e| format!("Failed to write frame PNG: {e}"))?;
                staged_names.push(file_name);
                *next_idx += 1;
                *total_bytes += png.len() as u64;
                Ok(())
            }
            Self::Ffmpeg {
                temp_path,
                child,
                stdin,
                stderr_handle,
                committed,
                ..
            } => {
                if let Some(pipe) = stdin.as_mut() {
                    if let Err(e) = pipe.write_all(&frame.rgba) {
                        drop(stdin.take());
                        let _ = child.kill();
                        let _ = child.wait();
                        let stderr = stderr_handle
                            .take()
                            .and_then(|h| h.join().ok())
                            .unwrap_or_default();
                        let _ = std::fs::remove_file(temp_path);
                        *committed = true;
                        return Err(if stderr.is_empty() {
                            format!("Failed writing frame to ffmpeg: {e}")
                        } else {
                            format!("ffmpeg export failed: {stderr}")
                        });
                    }
                }
                Ok(())
            }
        }
    }

    pub fn abort(mut self) {
        match &mut self {
            Self::PngSequence {
                staging_dir,
                committed,
                ..
            } => {
                *committed = true; // Handled here
                let _ = std::fs::remove_dir_all(staging_dir);
            }
            Self::Ffmpeg {
                temp_path,
                child,
                stdin,
                stderr_handle,
                committed,
                ..
            } => {
                drop(stdin.take());
                let _ = child.kill();
                let _ = child.wait();
                if let Some(h) = stderr_handle.take() {
                    let _ = h.join();
                }
                let _ = std::fs::remove_file(temp_path);
                *committed = true;
            }
        }
    }

    pub fn finish(mut self) -> Result<u64, String> {
        match &mut self {
            Self::PngSequence {
                out_dir,
                staging_dir,
                staged_names,
                total_bytes,
                committed,
                ..
            } => {
                // Preflight: ensure no destination frame path is occupied by a non-file (e.g. directory)
                for name in staged_names.iter() {
                    let dst = out_dir.join(name);
                    if let Ok(meta) = std::fs::symlink_metadata(&dst) {
                        if !meta.file_type().is_file() {
                            let _ = std::fs::remove_dir_all(&*staging_dir);
                            *committed = true;
                            return Err(format!(
                                "Cannot overwrite non-file destination '{}' when finalizing PNG sequence",
                                dst.display()
                            ));
                        }
                    }
                }

                // Collect all existing Chromoth-numbered frames (both replaced and excess trailing frames)
                let mut existing_frames: Vec<String> = Vec::new();
                if let Ok(entries) = std::fs::read_dir(&*out_dir) {
                    for entry in entries.flatten() {
                        if let Ok(ft) = entry.file_type() {
                            if ft.is_file() {
                                if let Some(name) = entry.file_name().to_str() {
                                    if is_chromoth_sequence_frame_name(name) {
                                        existing_frames.push(name.to_string());
                                    }
                                }
                            }
                        }
                    }
                }

                // Move existing Chromoth frames into a sibling backup folder so commit is transactional
                // and any mid-commit failure rolls back completely without leaving a half-replaced sequence.
                static BACKUP_SEQ_COUNTER: std::sync::atomic::AtomicU64 =
                    std::sync::atomic::AtomicU64::new(0);
                let backup_dir = out_dir.join(format!(
                    ".chromoth_backup_{}_{}",
                    std::process::id(),
                    BACKUP_SEQ_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                ));
                let mut backed_up: Vec<String> = Vec::new();
                let mut moved_new: Vec<String> = Vec::new();

                let rollback = |out_dir: &Path,
                                backup_dir: &Path,
                                moved_new: &[String],
                                backed_up: &[String]|
                 -> Vec<String> {
                    let mut rollback_errors = Vec::new();
                    for name in moved_new {
                        let p = out_dir.join(name);
                        if let Err(err) = std::fs::remove_file(&p) {
                            rollback_errors.push(format!(
                                "failed to remove staged frame '{}': {err}",
                                p.display()
                            ));
                        }
                    }
                    for name in backed_up {
                        let src = backup_dir.join(name);
                        let dst = out_dir.join(name);
                        if let Err(err) = std::fs::rename(&src, &dst) {
                            rollback_errors.push(format!(
                                "failed to restore '{}' from surviving backup '{}': {err}",
                                dst.display(),
                                src.display()
                            ));
                        }
                    }
                    if rollback_errors.is_empty() {
                        let _ = std::fs::remove_dir(backup_dir);
                    }
                    rollback_errors
                };

                if !existing_frames.is_empty() {
                    if let Err(e) = std::fs::create_dir(&backup_dir) {
                        let _ = std::fs::remove_dir_all(&*staging_dir);
                        *committed = true;
                        return Err(format!("Failed to prepare PNG sequence backup dir: {e}"));
                    }
                    for name in &existing_frames {
                        if let Err(e) =
                            std::fs::rename(out_dir.join(name), backup_dir.join(name))
                        {
                            let rb_errs = rollback(out_dir, &backup_dir, &moved_new, &backed_up);
                            let _ = std::fs::remove_dir_all(&*staging_dir);
                            *committed = true;
                            let mut msg = format!(
                                "Failed to stage replacement of existing frame {name}: {e}"
                            );
                            if !rb_errs.is_empty() {
                                msg.push_str("; rollback incomplete: ");
                                msg.push_str(&rb_errs.join("; "));
                            }
                            return Err(msg);
                        }
                        backed_up.push(name.clone());
                    }
                }

                for name in staged_names.iter() {
                    let src = staging_dir.join(name);
                    let dst = out_dir.join(name);
                    if let Err(e) = std::fs::rename(&src, &dst) {
                        let rb_errs = rollback(out_dir, &backup_dir, &moved_new, &backed_up);
                        let _ = std::fs::remove_dir_all(&*staging_dir);
                        *committed = true;
                        let mut msg = format!("Failed to commit staged frame {name}: {e}");
                        if !rb_errs.is_empty() {
                            msg.push_str("; rollback incomplete: ");
                            msg.push_str(&rb_errs.join("; "));
                        }
                        return Err(msg);
                    }
                    moved_new.push(name.clone());
                }

                if !backed_up.is_empty() {
                    let _ = std::fs::remove_dir_all(&backup_dir);
                }
                let _ = std::fs::remove_dir_all(&*staging_dir);
                *committed = true;
                Ok(*total_bytes)
            }
            Self::Ffmpeg {
                out_path,
                temp_path,
                child,
                stdin,
                stderr_handle,
                committed,
            } => {
                drop(stdin.take());
                let status = child
                    .wait()
                    .map_err(|e| format!("ffmpeg wait error: {e}"))?;
                let stderr = stderr_handle
                    .take()
                    .and_then(|h| h.join().ok())
                    .unwrap_or_default();
                if !status.success() {
                    let _ = std::fs::remove_file(&*temp_path);
                    *committed = true;
                    return Err(if stderr.is_empty() {
                        format!("ffmpeg export exited with status {status}")
                    } else {
                        format!("ffmpeg export failed: {stderr}")
                    });
                }
                std::fs::File::open(&*temp_path)
                    .and_then(|f| f.sync_all())
                    .map_err(|e| {
                        let _ = std::fs::remove_file(&*temp_path);
                        format!("Failed to sync video export to disk: {e}")
                    })?;
                if let Ok(existing_meta) = std::fs::metadata(&*out_path) {
                    std::fs::set_permissions(&*temp_path, existing_meta.permissions()).map_err(
                        |e| {
                            let _ = std::fs::remove_file(&*temp_path);
                            format!("Failed to preserve destination file permissions: {e}")
                        },
                    )?;
                }
                std::fs::rename(&*temp_path, &*out_path).map_err(|e| {
                    let _ = std::fs::remove_file(&*temp_path);
                    format!("Failed to finalize video export: {e}")
                })?;
                *committed = true;
                let meta = std::fs::metadata(out_path).map_err(|e| e.to_string())?;
                Ok(meta.len())
            }
        }
    }
}

impl Drop for AnimationStreamEncoder {
    fn drop(&mut self) {
        match self {
            Self::PngSequence {
                staging_dir,
                committed,
                ..
            } => {
                if !*committed {
                    let _ = std::fs::remove_dir_all(staging_dir);
                }
            }
            Self::Ffmpeg {
                temp_path,
                child,
                stdin,
                stderr_handle,
                committed,
                ..
            } => {
                drop(stdin.take());
                if child.try_wait().ok().flatten().is_none() {
                    let _ = child.kill();
                    let _ = child.wait();
                }
                if let Some(h) = stderr_handle.take() {
                    let _ = h.join();
                }
                if !*committed {
                    let _ = std::fs::remove_file(temp_path);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromoth_core::generate_sample_image;

    #[test]
    fn png_sequence_preserves_unrelated_files_and_stages_cleanly_on_abort() {
        let dir = std::env::temp_dir().join(format!(
            "chromoth_png_seq_safety_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // Seed an unrelated file that matches `frame_*.png` plus frame_0000.png & frame_00001.png (never generated)
        let ref_file = dir.join("frame_reference.png");
        let zero_file = dir.join("frame_0000.png");
        let five_digit_leading_zero = dir.join("frame_00001.png");
        let existing_f1 = dir.join("frame_0001.png");
        std::fs::write(&ref_file, b"USER_REFERENCE_BYTES").unwrap();
        std::fs::write(&zero_file, b"USER_ZERO_FRAME").unwrap();
        std::fs::write(&five_digit_leading_zero, b"USER_FIVE_DIGIT_ZERO").unwrap();
        std::fs::write(&existing_f1, b"PRIOR_FRAME_ONE").unwrap();

        let frame = generate_sample_image(32, 24);

        // 1. Start and ABORT after writing frame 1 -> prior files AND frame_reference.png stay untouched
        let mut enc = AnimationStreamEncoder::start(
            32,
            24,
            24.0,
            &dir,
            AnimationExportFormat::PngSequence,
        )
        .unwrap();
        enc.write_frame(&frame).unwrap();
        enc.abort();

        assert_eq!(std::fs::read(&ref_file).unwrap(), b"USER_REFERENCE_BYTES");
        assert_eq!(std::fs::read(&existing_f1).unwrap(), b"PRIOR_FRAME_ONE");
        let leftover_staging = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .any(|e| e.file_name().to_string_lossy().starts_with(".chromoth_seq_"));
        assert!(!leftover_staging, "staging directory must be cleaned up on abort");

        // 2. Start and FINISH -> frame_0001.png committed, frame_reference.png STILL preserved!
        let mut enc2 = AnimationStreamEncoder::start(
            32,
            24,
            24.0,
            &dir,
            AnimationExportFormat::PngSequence,
        )
        .unwrap();
        enc2.write_frame(&frame).unwrap();
        enc2.write_frame(&frame).unwrap();
        let bytes = enc2.finish().unwrap();
        assert!(bytes > 0);
        assert_eq!(std::fs::read(&ref_file).unwrap(), b"USER_REFERENCE_BYTES");
        assert!(dir.join("frame_0001.png").exists());
        assert!(dir.join("frame_0002.png").exists());
        assert_ne!(std::fs::read(&existing_f1).unwrap(), b"PRIOR_FRAME_ONE");

        // 3. Re-export a shorter 1-frame sequence -> stale frame_0002.png is removed, frame_reference.png kept!
        let mut enc3 = AnimationStreamEncoder::start(
            32,
            24,
            24.0,
            &dir,
            AnimationExportFormat::PngSequence,
        )
        .unwrap();
        enc3.write_frame(&frame).unwrap();
        enc3.finish().unwrap();
        assert!(dir.join("frame_0001.png").exists());
        assert!(
            !dir.join("frame_0002.png").exists(),
            "stale trailing frame_0002.png must be removed on shorter re-export"
        );
        assert_eq!(std::fs::read(&ref_file).unwrap(), b"USER_REFERENCE_BYTES");
        assert_eq!(std::fs::read(&zero_file).unwrap(), b"USER_ZERO_FRAME");
        assert_eq!(
            std::fs::read(&five_digit_leading_zero).unwrap(),
            b"USER_FIVE_DIGIT_ZERO"
        );

        // 4. Occupied target (directory at frame_0002.png) -> fails cleanly without replacing frame_0001.png!
        let prior_f1_bytes = std::fs::read(dir.join("frame_0001.png")).unwrap();
        std::fs::create_dir(dir.join("frame_0002.png")).unwrap();
        let mut enc4 = AnimationStreamEncoder::start(
            32,
            24,
            24.0,
            &dir,
            AnimationExportFormat::PngSequence,
        )
        .unwrap();
        enc4.write_frame(&frame).unwrap();
        enc4.write_frame(&frame).unwrap();
        assert!(enc4.finish().is_err(), "finish must fail when frame_0002.png is a directory");
        assert_eq!(
            std::fs::read(dir.join("frame_0001.png")).unwrap(),
            prior_f1_bytes,
            "failed commit must not modify existing frame_0001.png"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ffmpeg_mp4_preserves_existing_file_on_abort_and_replaces_on_finish() {
        if Command::new("ffmpeg")
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| !s.success())
            .unwrap_or(true)
        {
            return;
        }
        let dir = std::env::temp_dir().join(format!(
            "chromoth_ffmpeg_atomic_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let dest = dir.join("loop.mp4");
        std::fs::write(&dest, b"PRIOR_GOOD_MP4_BYTES").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o600)).unwrap();
        }

        let frame = generate_sample_image(32, 24);

        // 1. Start re-export and ABORT mid-stream -> prior file untouched, no temp sibling left behind
        let mut enc = AnimationStreamEncoder::start(
            32,
            24,
            24.0,
            &dest,
            AnimationExportFormat::Mp4,
        )
        .unwrap();
        enc.write_frame(&frame).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let staged_mode = std::fs::read_dir(&dir)
                .unwrap()
                .filter_map(|e| e.ok())
                .find(|e| e.file_name().to_string_lossy().starts_with(".chromoth_tmp_"))
                .map(|e| std::fs::metadata(e.path()).unwrap().permissions().mode() & 0o777);
            assert_eq!(
                staged_mode,
                Some(0o600),
                "temp staging file must match 0600 permissions while encoding"
            );
        }
        enc.abort();

        assert_eq!(std::fs::read(&dest).unwrap(), b"PRIOR_GOOD_MP4_BYTES");
        let leftover_tmp = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .any(|e| e.file_name().to_string_lossy().starts_with(".chromoth_tmp_"));
        assert!(!leftover_tmp, "temp video sibling must be cleaned up on abort");

        // 2. Start and FINISH -> destination atomically replaced with valid encoded MP4
        let mut enc2 = AnimationStreamEncoder::start(
            32,
            24,
            24.0,
            &dest,
            AnimationExportFormat::Mp4,
        )
        .unwrap();
        enc2.write_frame(&frame).unwrap();
        enc2.write_frame(&frame).unwrap();
        let bytes = enc2.finish().unwrap();
        assert!(bytes > 0);
        assert_ne!(std::fs::read(&dest).unwrap(), b"PRIOR_GOOD_MP4_BYTES");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&dest).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "re-export must preserve existing destination file mode");
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ffmpeg_mp4_hardware_auto_and_software_fallback_both_encode_and_decode() {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "chromoth_video_hw_test_{}_{}",
            std::process::id(),
            ts
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let frame = ImageFrame::new(256, 144, vec![120u8; 256 * 144 * 4]).unwrap();

        for (label, mode) in [("auto", HwEncodeMode::Auto), ("off", HwEncodeMode::Off)] {
            let dest = dir.join(format!("clip_{label}.mp4"));
            let mut enc = AnimationStreamEncoder::start_with_hw(
                256,
                144,
                24.0,
                &dest,
                AnimationExportFormat::Mp4,
                mode,
            )
            .unwrap();
            for _ in 0..4 {
                enc.write_frame(&frame).unwrap();
            }
            let bytes = enc.finish().unwrap();
            assert!(bytes > 0, "expected non-empty MP4 for mode={label}");
            let decoded = decode_video_frames(&dest, false).unwrap();
            assert_eq!(decoded.frames.len(), 4);
            assert_eq!(decoded.frames[0].width, 256);
            assert_eq!(decoded.frames[0].height, 144);
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
