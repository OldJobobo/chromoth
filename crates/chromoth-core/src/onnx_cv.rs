use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tract_onnx::prelude::*;

use crate::pipeline::{read_regular_file_bounded, write_bytes_atomic};
use crate::types::ImageFrame;

pub const YUNET_FILENAME: &str = "face_detection_yunet_2023mar.onnx";
pub const YUNET_URL: &str = "https://huggingface.co/opencv/face_detection_yunet/resolve/main/face_detection_yunet_2023mar.onnx";
pub const YUNET_SHA256: &str = "8f2383e4dd3cfbb4553ea8718107fc0423210dc964f9f4280604804ed2552fa4";
pub const YUNET_EXPECTED_BYTES: u64 = 232_589;

pub const NANODET_FILENAME: &str = "object_detection_nanodet_2022nov.onnx";
pub const NANODET_URL: &str = "https://huggingface.co/opencv/object_detection_nanodet/resolve/main/object_detection_nanodet_2022nov.onnx";
pub const NANODET_SHA256: &str = "4b82da9944b88577175ee23a459dce2e26e6e4be573def65b1055dc2d9720186";
pub const NANODET_EXPECTED_BYTES: u64 = 3_800_954;

const MAX_MODEL_OVERHEAD_BYTES: u64 = 65_536;
static DL_COUNTER: AtomicU64 = AtomicU64::new(1);

const YUNET_SIZE: usize = 640;
const NANODET_SIZE: usize = 416;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CvModelId {
    Yunet,
    Nanodet,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CvModelInfo {
    pub id: CvModelId,
    pub name: String,
    pub task: String,
    pub license: String,
    pub filename: String,
    pub path: String,
    pub installed: bool,
    #[serde(default)]
    pub verified: bool,
    #[serde(default)]
    pub status: String,
    pub size_bytes: u64,
    pub expected_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct NeuralDetection {
    pub min_x: f32,
    pub min_y: f32,
    pub max_x: f32,
    pub max_y: f32,
    pub score: f32,
    pub label: String,
    /// Optional 5-point facial landmarks in frame coordinates:
    /// `[right_eye, left_eye, nose_tip, right_mouth, left_mouth]`.
    pub landmarks: Option<[[f32; 2]; 5]>,
}

type RunnableOnnx = Arc<TypedRunnableModel>;

struct CachedModel {
    path: PathBuf,
    modified: Option<std::time::SystemTime>,
    plan: RunnableOnnx,
}

static YUNET_CACHE: OnceLock<Mutex<Option<CachedModel>>> = OnceLock::new();
static NANODET_CACHE: OnceLock<Mutex<Option<CachedModel>>> = OnceLock::new();

pub const COCO_80_CLASSES: [&str; 80] = [
    "PERSON", "BICYCLE", "CAR", "MOTO", "AIRPLANE", "BUS", "TRAIN", "TRUCK", "BOAT", "SIGNAL",
    "HYDRANT", "STOP SIGN", "METER", "BENCH", "BIRD", "CAT", "DOG", "HORSE", "SHEEP", "COW",
    "ELEPHANT", "BEAR", "ZEBRA", "GIRAFFE", "BACKPACK", "UMBRELLA", "HANDBAG", "TIE", "SUITCASE",
    "FRISBEE", "SKIS", "SNOWBOARD", "BALL", "KITE", "BAT", "GLOVE", "SKATEBOARD", "SURFBOARD",
    "RACKET", "BOTTLE", "WINEGLASS", "CUP", "FORK", "KNIFE", "SPOON", "BOWL", "BANANA", "APPLE",
    "SANDWICH", "ORANGE", "BROCCOLI", "CARROT", "HOTDOG", "PIZZA", "DONUT", "CAKE", "CHAIR",
    "COUCH", "PLANT", "BED", "TABLE", "TOILET", "DISPLAY", "LAPTOP", "MOUSE", "REMOTE",
    "KEYBOARD", "PHONE", "MICROWAVE", "OVEN", "TOASTER", "SINK", "FRIDGE", "BOOK", "CLOCK",
    "VASE", "SCISSORS", "TEDDY", "DRYER", "BRUSH",
];

pub fn cv_models_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("CHROMOTH_MODELS_DIR") {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        let trimmed = xdg.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join("chromoth").join("models");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("chromoth")
            .join("models");
    }
    PathBuf::from(".chromoth_models")
}

pub fn model_path(id: CvModelId) -> PathBuf {
    let dir = cv_models_dir();
    match id {
        CvModelId::Yunet => dir.join(YUNET_FILENAME),
        CvModelId::Nanodet => dir.join(NANODET_FILENAME),
    }
}

fn model_spec(id: CvModelId) -> (&'static str, &'static str, &'static str, u64) {
    match id {
        CvModelId::Yunet => (YUNET_URL, YUNET_SHA256, YUNET_FILENAME, YUNET_EXPECTED_BYTES),
        CvModelId::Nanodet => (
            NANODET_URL,
            NANODET_SHA256,
            NANODET_FILENAME,
            NANODET_EXPECTED_BYTES,
        ),
    }
}

enum ModelFileCheck {
    Absent,
    Valid { bytes: Vec<u8>, size: u64 },
    Invalid { size: u64, reason: String },
}

fn verify_model_on_disk(id: CvModelId, path: &Path) -> ModelFileCheck {
    let (_, expected_sha, filename, expected_bytes) = model_spec(id);
    if !path.exists() {
        return ModelFileCheck::Absent;
    }
    let max_bytes = expected_bytes + MAX_MODEL_OVERHEAD_BYTES;
    match read_regular_file_bounded(path, max_bytes) {
        Ok(bytes) => {
            let size = bytes.len() as u64;
            let actual_sha = sha256_hex(&bytes);
            if actual_sha == expected_sha {
                ModelFileCheck::Valid { bytes, size }
            } else {
                ModelFileCheck::Invalid {
                    size,
                    reason: format!(
                        "SHA-256 mismatch for {filename}: expected {expected_sha}, got {actual_sha}"
                    ),
                }
            }
        }
        Err(reason) => {
            let size = std::fs::symlink_metadata(path).map(|m| m.len()).unwrap_or(0);
            ModelFileCheck::Invalid { size, reason }
        }
    }
}

pub fn cv_models_status() -> Vec<CvModelInfo> {
    [CvModelId::Yunet, CvModelId::Nanodet]
        .into_iter()
        .map(|id| {
            let path = model_path(id);
            let (installed, verified, status, size_bytes) = match verify_model_on_disk(id, &path) {
                ModelFileCheck::Valid { size, .. } => (true, true, "ready".to_string(), size),
                ModelFileCheck::Absent => (false, false, "missing".to_string(), 0),
                ModelFileCheck::Invalid { size, .. } => (false, false, "invalid".to_string(), size),
            };
            match id {
                CvModelId::Yunet => CvModelInfo {
                    id,
                    name: "YuNet Face + 5pt Landmarks".into(),
                    task: "faces".into(),
                    license: "MIT (OpenCV Zoo)".into(),
                    filename: YUNET_FILENAME.into(),
                    path: path.display().to_string(),
                    installed,
                    verified,
                    status,
                    size_bytes,
                    expected_bytes: YUNET_EXPECTED_BYTES,
                },
                CvModelId::Nanodet => CvModelInfo {
                    id,
                    name: "NanoDet-Plus 80-Class Objects".into(),
                    task: "objects".into(),
                    license: "Apache-2.0 (OpenCV Zoo)".into(),
                    filename: NANODET_FILENAME.into(),
                    path: path.display().to_string(),
                    installed,
                    verified,
                    status,
                    size_bytes,
                    expected_bytes: NANODET_EXPECTED_BYTES,
                },
            }
        })
        .collect()
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut s = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(s, "{b:02x}");
    }
    s
}

/// Downloads and SHA-256 verifies an ONNX CV model into `cv_models_dir()` atomically.
pub fn download_cv_model(id: CvModelId) -> Result<CvModelInfo, String> {
    let (url, expected_sha, filename, expected_bytes) = model_spec(id);
    let max_bytes = expected_bytes + MAX_MODEL_OVERHEAD_BYTES;
    let dest = model_path(id);
    if matches!(verify_model_on_disk(id, &dest), ModelFileCheck::Valid { .. }) {
        return Ok(cv_models_status()
            .into_iter()
            .find(|m| m.id == id)
            .unwrap());
    }

    let dir = cv_models_dir();
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Failed creating model directory '{}': {e}", dir.display()))?;

    let seq = DL_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_dl = dir.join(format!(
        ".chromoth_dl_{}_{}_{filename}",
        std::process::id(),
        seq
    ));
    let max_size_arg = max_bytes.to_string();
    let status = Command::new("curl")
        .args([
            "-fsSL",
            "--connect-timeout",
            "15",
            "--max-time",
            "180",
            "--max-filesize",
            &max_size_arg,
            "-o",
        ])
        .arg(&tmp_dl)
        .arg(url)
        .status()
        .map_err(|e| format!("Failed invoking curl to download {filename}: {e}"))?;

    if !status.success() {
        let _ = std::fs::remove_file(&tmp_dl);
        return Err(format!(
            "Failed downloading {filename} from {url} (curl exited with {status})"
        ));
    }

    let bytes = read_regular_file_bounded(&tmp_dl, max_bytes).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp_dl);
    })?;
    let _ = std::fs::remove_file(&tmp_dl);

    let actual_sha = sha256_hex(&bytes);
    if actual_sha != expected_sha {
        return Err(format!(
            "SHA-256 mismatch for {filename}: expected {expected_sha}, got {actual_sha}"
        ));
    }

    write_bytes_atomic(&dest, &bytes)
        .map_err(|e| format!("Failed saving verified model '{}': {e}", dest.display()))?;

    // Clear cached model slot so next inference loads the fresh file
    match id {
        CvModelId::Yunet => {
            if let Some(m) = YUNET_CACHE.get() {
                if let Ok(mut g) = m.lock() {
                    *g = None;
                }
            }
        }
        CvModelId::Nanodet => {
            if let Some(m) = NANODET_CACHE.get() {
                if let Ok(mut g) = m.lock() {
                    *g = None;
                }
            }
        }
    }

    Ok(cv_models_status()
        .into_iter()
        .find(|m| m.id == id)
        .unwrap())
}

fn load_yunet_plan_from_bytes(bytes: &[u8]) -> Result<RunnableOnnx, String> {
    let mut reader = std::io::Cursor::new(bytes);
    tract_onnx::onnx()
        .model_for_read(&mut reader)
        .map_err(|e| format!("YuNet load failed: {e}"))?
        .with_input_fact(0, f32::fact([1, 3, YUNET_SIZE, YUNET_SIZE]).into())
        .map_err(|e| format!("YuNet input fact failed: {e}"))?
        .into_optimized()
        .map_err(|e| format!("YuNet optimize failed: {e}"))?
        .into_runnable()
        .map_err(|e| format!("YuNet runnable failed: {e}"))
}

fn load_nanodet_plan_from_bytes(bytes: &[u8]) -> Result<RunnableOnnx, String> {
    let mut reader = std::io::Cursor::new(bytes);
    tract_onnx::onnx()
        .model_for_read(&mut reader)
        .map_err(|e| format!("NanoDet load failed: {e}"))?
        .with_input_fact(0, f32::fact([1, 3, NANODET_SIZE, NANODET_SIZE]).into())
        .map_err(|e| format!("NanoDet input fact failed: {e}"))?
        .into_optimized()
        .map_err(|e| format!("NanoDet optimize failed: {e}"))?
        .into_runnable()
        .map_err(|e| format!("NanoDet runnable failed: {e}"))
}

fn iou(a: &NeuralDetection, b: &NeuralDetection) -> f32 {
    let x0 = a.min_x.max(b.min_x);
    let y0 = a.min_y.max(b.min_y);
    let x1 = a.max_x.min(b.max_x);
    let y1 = a.max_y.min(b.max_y);
    let iw = (x1 - x0).max(0.0);
    let ih = (y1 - y0).max(0.0);
    let inter = iw * ih;
    if inter <= 0.0 {
        return 0.0;
    }
    let area_a = (a.max_x - a.min_x).max(0.0) * (a.max_y - a.min_y).max(0.0);
    let area_b = (b.max_x - b.min_x).max(0.0) * (b.max_y - b.min_y).max(0.0);
    inter / (area_a + area_b - inter).max(1e-6)
}

fn nms(mut dets: Vec<NeuralDetection>, iou_thresh: f32, max_dets: usize) -> Vec<NeuralDetection> {
    dets.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut kept: Vec<NeuralDetection> = Vec::with_capacity(max_dets.min(dets.len()));
    for d in dets {
        if kept.iter().any(|k| iou(k, &d) > iou_thresh) {
            continue;
        }
        kept.push(d);
        if kept.len() >= max_dets {
            break;
        }
    }
    kept
}

/// Runs YuNet face + 5-point landmark detection if `face_detection_yunet_2023mar.onnx` is installed.
/// Returns `Ok(None)` when the model file is not present so callers can seamlessly fall back.
pub fn detect_faces_yunet(
    frame: &ImageFrame,
    score_threshold: f32,
    max_dets: usize,
) -> Result<Option<Vec<NeuralDetection>>, String> {
    let path = model_path(CvModelId::Yunet);
    let meta = match std::fs::metadata(&path) {
        Ok(m) if m.is_file() => m,
        _ => return Ok(None),
    };
    let modified = meta.modified().ok();

    let cache = YUNET_CACHE.get_or_init(|| Mutex::new(None));
    let plan = {
        let mut guard = cache.lock().map_err(|_| "YuNet cache lock poisoned".to_string())?;
        let needs_reload = guard
            .as_ref()
            .is_none_or(|c| c.path != path || c.modified != modified);
        if needs_reload {
            let bytes = match verify_model_on_disk(CvModelId::Yunet, &path) {
                ModelFileCheck::Valid { bytes, .. } => bytes,
                ModelFileCheck::Absent => return Ok(None),
                ModelFileCheck::Invalid { reason, .. } => return Err(reason),
            };
            let plan = load_yunet_plan_from_bytes(&bytes)?;
            *guard = Some(CachedModel {
                path: path.clone(),
                modified,
                plan,
            });
        }
        Arc::clone(&guard.as_ref().unwrap().plan)
    };

    let w = frame.width as usize;
    let h = frame.height as usize;
    if w == 0 || h == 0 {
        return Ok(Some(Vec::new()));
    }

    // Letterbox into 640x640 BGR float32 (0..255) preserving aspect ratio & weighting by alpha
    let scale = (YUNET_SIZE as f32 / w as f32).min(YUNET_SIZE as f32 / h as f32);
    let new_w = ((w as f32 * scale).round() as usize).clamp(1, YUNET_SIZE);
    let new_h = ((h as f32 * scale).round() as usize).clamp(1, YUNET_SIZE);
    let pad_x = (YUNET_SIZE - new_w) / 2;
    let pad_y = (YUNET_SIZE - new_h) / 2;

    let plane = YUNET_SIZE * YUNET_SIZE;
    let mut input_data = vec![0.0f32; 3 * plane];
    for dy in 0..new_h {
        let sy = ((dy as f32 + 0.5) / scale).floor().clamp(0.0, (h - 1) as f32) as usize;
        let out_y = dy + pad_y;
        for dx in 0..new_w {
            let sx = ((dx as f32 + 0.5) / scale).floor().clamp(0.0, (w - 1) as f32) as usize;
            let idx = (sy * w + sx) * 4;
            let a = frame.rgba[idx + 3] as f32 / 255.0;
            let out_idx = out_y * YUNET_SIZE + (dx + pad_x);
            // OpenCV YuNet expects BGR in 0..255
            input_data[out_idx] = frame.rgba[idx + 2] as f32 * a;
            input_data[plane + out_idx] = frame.rgba[idx + 1] as f32 * a;
            input_data[2 * plane + out_idx] = frame.rgba[idx] as f32 * a;
        }
    }

    let tensor = Tensor::from_shape(&[1, 3, YUNET_SIZE, YUNET_SIZE], &input_data)
        .map_err(|e| format!("YuNet tensor failed: {e}"))?;
    let outputs = plan
        .run(tvec!(tensor.into()))
        .map_err(|e| format!("YuNet inference failed: {e}"))?;

    if outputs.len() < 12 {
        return Err(format!("Unexpected YuNet output count: {}", outputs.len()));
    }

    // YuNet outputs: cls_8/16/32 (0..3), obj_8/16/32 (3..6), bbox_8/16/32 (6..9), kps_8/16/32 (9..12)
    let strides = [8usize, 16, 32];
    let thresh = score_threshold.clamp(0.15, 0.95);
    let mut dets = Vec::new();
    let wf = frame.width as f32;
    let hf = frame.height as f32;

    for (si, &stride) in strides.iter().enumerate() {
        let cols = YUNET_SIZE / stride;
        let rows = YUNET_SIZE / stride;
        let cls = outputs[si]
            .to_plain_array_view::<f32>()
            .map_err(|e| format!("YuNet cls view failed: {e}"))?;
        let obj = outputs[si + 3]
            .to_plain_array_view::<f32>()
            .map_err(|e| format!("YuNet obj view failed: {e}"))?;
        let bbox = outputs[si + 6]
            .to_plain_array_view::<f32>()
            .map_err(|e| format!("YuNet bbox view failed: {e}"))?;
        let kps = outputs[si + 9]
            .to_plain_array_view::<f32>()
            .map_err(|e| format!("YuNet kps view failed: {e}"))?;

        let cls_s = cls.as_slice().unwrap_or(&[]);
        let obj_s = obj.as_slice().unwrap_or(&[]);
        let bbox_s = bbox.as_slice().unwrap_or(&[]);
        let kps_s = kps.as_slice().unwrap_or(&[]);

        for r in 0..rows {
            for c in 0..cols {
                let idx = r * cols + c;
                if idx >= cls_s.len() || idx >= obj_s.len() {
                    continue;
                }
                let score = (cls_s[idx].clamp(0.0, 1.0) * obj_s[idx].clamp(0.0, 1.0)).sqrt();
                if score < thresh {
                    continue;
                }
                let bi = idx * 4;
                if bi + 3 >= bbox_s.len() {
                    continue;
                }
                let cx = (c as f32 + bbox_s[bi]) * stride as f32;
                let cy = (r as f32 + bbox_s[bi + 1]) * stride as f32;
                let bw = bbox_s[bi + 2].clamp(-6.0, 6.0).exp() * stride as f32;
                let bh = bbox_s[bi + 3].clamp(-6.0, 6.0).exp() * stride as f32;

                let x0 = ((cx - bw * 0.5 - pad_x as f32) / scale).clamp(0.0, wf - 1.0);
                let y0 = ((cy - bh * 0.5 - pad_y as f32) / scale).clamp(0.0, hf - 1.0);
                let x1 = ((cx + bw * 0.5 - pad_x as f32) / scale).clamp(0.0, wf - 1.0);
                let y1 = ((cy + bh * 0.5 - pad_y as f32) / scale).clamp(0.0, hf - 1.0);
                if x1 - x0 < 4.0 || y1 - y0 < 4.0 {
                    continue;
                }

                let ki = idx * 10;
                let landmarks = if ki + 9 < kps_s.len() {
                    let mut pts = [[0.0f32; 2]; 5];
                    for p in 0..5 {
                        let lx = (c as f32 + kps_s[ki + p * 2]) * stride as f32;
                        let ly = (r as f32 + kps_s[ki + p * 2 + 1]) * stride as f32;
                        pts[p] = [
                            ((lx - pad_x as f32) / scale).clamp(0.0, wf - 1.0),
                            ((ly - pad_y as f32) / scale).clamp(0.0, hf - 1.0),
                        ];
                    }
                    Some(pts)
                } else {
                    None
                };

                dets.push(NeuralDetection {
                    min_x: x0,
                    min_y: y0,
                    max_x: x1,
                    max_y: y1,
                    score,
                    label: "FACE".into(),
                    landmarks,
                });
            }
        }
    }

    Ok(Some(nms(dets, 0.35, max_dets)))
}

/// Runs NanoDet-Plus 80-class COCO object detection if `object_detection_nanodet_2022nov.onnx` is installed.
/// Returns `Ok(None)` when the model file is not present so callers can seamlessly fall back.
pub fn detect_objects_nanodet(
    frame: &ImageFrame,
    score_threshold: f32,
    max_dets: usize,
) -> Result<Option<Vec<NeuralDetection>>, String> {
    let path = model_path(CvModelId::Nanodet);
    let meta = match std::fs::metadata(&path) {
        Ok(m) if m.is_file() => m,
        _ => return Ok(None),
    };
    let modified = meta.modified().ok();

    let cache = NANODET_CACHE.get_or_init(|| Mutex::new(None));
    let plan = {
        let mut guard = cache
            .lock()
            .map_err(|_| "NanoDet cache lock poisoned".to_string())?;
        let needs_reload = guard
            .as_ref()
            .is_none_or(|c| c.path != path || c.modified != modified);
        if needs_reload {
            let bytes = match verify_model_on_disk(CvModelId::Nanodet, &path) {
                ModelFileCheck::Valid { bytes, .. } => bytes,
                ModelFileCheck::Absent => return Ok(None),
                ModelFileCheck::Invalid { reason, .. } => return Err(reason),
            };
            let plan = load_nanodet_plan_from_bytes(&bytes)?;
            *guard = Some(CachedModel {
                path: path.clone(),
                modified,
                plan,
            });
        }
        Arc::clone(&guard.as_ref().unwrap().plan)
    };

    let w = frame.width as usize;
    let h = frame.height as usize;
    if w == 0 || h == 0 {
        return Ok(Some(Vec::new()));
    }

    // Letterbox into 416x416 BGR normalized with OpenCV Zoo NanoDet ImageNet mean/std (alpha-weighted)
    let scale = (NANODET_SIZE as f32 / w as f32).min(NANODET_SIZE as f32 / h as f32);
    let new_w = ((w as f32 * scale).round() as usize).clamp(1, NANODET_SIZE);
    let new_h = ((h as f32 * scale).round() as usize).clamp(1, NANODET_SIZE);
    let pad_x = (NANODET_SIZE - new_w) / 2;
    let pad_y = (NANODET_SIZE - new_h) / 2;

    const MEAN: [f32; 3] = [103.53, 116.28, 123.675]; // B, G, R
    const STD: [f32; 3] = [57.375, 57.12, 58.395];

    let plane = NANODET_SIZE * NANODET_SIZE;
    let mut input_data = vec![0.0f32; 3 * plane];
    for dy in 0..new_h {
        let sy = ((dy as f32 + 0.5) / scale).floor().clamp(0.0, (h - 1) as f32) as usize;
        let out_y = dy + pad_y;
        for dx in 0..new_w {
            let sx = ((dx as f32 + 0.5) / scale).floor().clamp(0.0, (w - 1) as f32) as usize;
            let idx = (sy * w + sx) * 4;
            let a = frame.rgba[idx + 3] as f32 / 255.0;
            let out_idx = out_y * NANODET_SIZE + (dx + pad_x);
            let b = frame.rgba[idx + 2] as f32 * a;
            let g = frame.rgba[idx + 1] as f32 * a;
            let r = frame.rgba[idx] as f32 * a;
            input_data[out_idx] = (b - MEAN[0]) / STD[0];
            input_data[plane + out_idx] = (g - MEAN[1]) / STD[1];
            input_data[2 * plane + out_idx] = (r - MEAN[2]) / STD[2];
        }
    }

    let tensor = Tensor::from_shape(&[1, 3, NANODET_SIZE, NANODET_SIZE], &input_data)
        .map_err(|e| format!("NanoDet tensor failed: {e}"))?;
    let outputs = plan
        .run(tvec!(tensor.into()))
        .map_err(|e| format!("NanoDet inference failed: {e}"))?;

    if outputs.len() < 6 {
        return Err(format!("Unexpected NanoDet output count: {}", outputs.len()));
    }

    // Outputs: cls_8/16/32 (0..3, shape [1, N, 80]), bbox_8/16/32 (3..6, shape [1, N, 32])
    let strides = [8usize, 16, 32];
    let thresh = score_threshold.clamp(0.15, 0.95);
    let mut dets = Vec::new();
    let wf = frame.width as f32;
    let hf = frame.height as f32;

    for (si, &stride) in strides.iter().enumerate() {
        let cols = NANODET_SIZE / stride;
        let rows = NANODET_SIZE / stride;
        let cls = outputs[si]
            .to_plain_array_view::<f32>()
            .map_err(|e| format!("NanoDet cls view failed: {e}"))?;
        let bbox = outputs[si + 3]
            .to_plain_array_view::<f32>()
            .map_err(|e| format!("NanoDet bbox view failed: {e}"))?;
        let cls_s = cls.as_slice().unwrap_or(&[]);
        let bbox_s = bbox.as_slice().unwrap_or(&[]);

        for r in 0..rows {
            for c in 0..cols {
                let idx = r * cols + c;
                let ci = idx * 80;
                if ci + 79 >= cls_s.len() {
                    continue;
                }
                let mut best_cls = 0usize;
                let mut best_score = 0.0f32;
                for k in 0..80 {
                    let s = cls_s[ci + k];
                    if s > best_score {
                        best_score = s;
                        best_cls = k;
                    }
                }
                if best_score < thresh {
                    continue;
                }

                // Decode 4-side DFL distribution (8 bins 0..=7 per side: left, top, right, bottom)
                let bi = idx * 32;
                if bi + 31 >= bbox_s.len() {
                    continue;
                }
                let mut dists = [0.0f32; 4];
                for side in 0..4 {
                    let slice = &bbox_s[bi + side * 8..bi + (side + 1) * 8];
                    let max_v = slice.iter().copied().fold(f32::NEG_INFINITY, f32::max);
                    let mut sum_exp = 0.0f32;
                    let mut weighted = 0.0f32;
                    for (bin, &v) in slice.iter().enumerate() {
                        let e = (v - max_v).exp();
                        sum_exp += e;
                        weighted += e * bin as f32;
                    }
                    dists[side] = (weighted / sum_exp.max(1e-6)) * stride as f32;
                }

                let cx = (c as f32 + 0.5) * stride as f32;
                let cy = (r as f32 + 0.5) * stride as f32;
                let x0 = ((cx - dists[0] - pad_x as f32) / scale).clamp(0.0, wf - 1.0);
                let y0 = ((cy - dists[1] - pad_y as f32) / scale).clamp(0.0, hf - 1.0);
                let x1 = ((cx + dists[2] - pad_x as f32) / scale).clamp(0.0, wf - 1.0);
                let y1 = ((cy + dists[3] - pad_y as f32) / scale).clamp(0.0, hf - 1.0);
                if x1 - x0 < 6.0 || y1 - y0 < 6.0 {
                    continue;
                }

                dets.push(NeuralDetection {
                    min_x: x0,
                    min_y: y0,
                    max_x: x1,
                    max_y: y1,
                    score: best_score.clamp(0.0, 1.0),
                    label: COCO_80_CLASSES[best_cls].to_string(),
                    landmarks: None,
                });
            }
        }
    }

    Ok(Some(nms(dets, 0.45, max_dets)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::generate_sample_image;

    #[test]
    fn missing_and_corrupt_models_are_classified_distinctly() {
        let dir = std::env::temp_dir().join(format!("chromoth_empty_models_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        let sample = generate_sample_image(128, 96);
        assert_eq!(sample.width, 128);
        assert_eq!(NANODET_EXPECTED_BYTES, 3_800_954);

        // Absent file -> ModelFileCheck::Absent
        let yunet_path = dir.join(YUNET_FILENAME);
        assert!(matches!(
            verify_model_on_disk(CvModelId::Yunet, &yunet_path),
            ModelFileCheck::Absent
        ));

        // Corrupt file > 1 KiB with wrong SHA -> ModelFileCheck::Invalid (never reported valid)
        std::fs::write(&yunet_path, vec![0xAAu8; 4096]).unwrap();
        assert!(matches!(
            verify_model_on_disk(CvModelId::Yunet, &yunet_path),
            ModelFileCheck::Invalid { .. }
        ));
        assert!(load_yunet_plan_from_bytes(&[0xAAu8; 64]).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tract_onnx_runs_real_yunet_and_nanodet_when_present_in_tmp() {
        let yunet_tmp = Path::new("/tmp/chromoth-onnx-check/yunet.onnx");
        let nanodet_tmp = Path::new("/tmp/chromoth-onnx-check/nanodet.onnx");
        if yunet_tmp.is_file() {
            let bytes = std::fs::read(yunet_tmp).unwrap();
            let plan = load_yunet_plan_from_bytes(&bytes)
                .expect("YuNet should load & optimize in tract-onnx");
            let input = Tensor::zero::<f32>(&[1, 3, YUNET_SIZE, YUNET_SIZE]).unwrap();
            let outs = plan.run(tvec!(input.into())).expect("YuNet inference should succeed");
            assert_eq!(outs.len(), 12);
        }
        if nanodet_tmp.is_file() {
            let bytes = std::fs::read(nanodet_tmp).unwrap();
            let plan = load_nanodet_plan_from_bytes(&bytes)
                .expect("NanoDet should load & optimize in tract-onnx");
            let input = Tensor::zero::<f32>(&[1, 3, NANODET_SIZE, NANODET_SIZE]).unwrap();
            let outs = plan.run(tvec!(input.into())).expect("NanoDet inference should succeed");
            assert_eq!(outs.len(), 6);
        }
    }
}
